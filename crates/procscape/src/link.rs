//! The link to `procscape-collector` (SPEC §3.3) and the floor plan it feeds (SPEC §5).
//!
//! A background thread connects to the collector socket, checks the protocol version, and
//! mirrors its state from a snapshot and the deltas that follow. It asks for a resync when
//! a delta's base is not the current sequence or a map splice does not fit. The same thread
//! keeps the [`Placement`]: a full layout on a connection's first snapshot and on Rearrange,
//! and between those, exited processes leave and newcomers join their own groups. Each
//! applied frame becomes [`FeedEvent`]s for the tower system; the main thread never decodes
//! protocol data or lays anything out. When the collector is unreachable the thread retries.
//!
//! Relations and ends (ADR-200) are mirrored too, from the snapshot and each delta's new,
//! changed and ended relations and changed ends. The scene gets every relation as a bus,
//! through the same [`FeedEvent::Relations`] the demo sends, only when what routing sees
//! changes: a relation's object count moves the details panel and nothing else, so it never
//! reroutes the landscape. The ends go to the terminals ([`FeedEvent::Ends`]) when any change.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io::{self, BufReader},
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Duration,
};

use bevy::prelude::*;
use procscape_layout::{Family, Node, Placement, UpperFloor};
use procscape_protocol::{
    ClientFrame, Delta, Ends, MapState, PROTOCOL_VERSION, PathId, ProcessId, ProcessRecord,
    Relation, RelationKey, RelationKind, ServerFrame, Snapshot,
    framing::{self, MAX_FRAME},
    local_socket,
};

use crate::{
    cards::{self, Card},
    category,
    details::{self, Details, DetailsSlot, Sockets},
    palette,
    routes::{self, Kind},
    slots::{Layout, Stacked},
    towers::{FeedEvent, TowerSpec},
};

/// How long to wait before reconnecting.
const RETRY: Duration = Duration::from_secs(2);

/// What the viewer knows about the collector, for the status line and the dev socket.
#[derive(Clone, Debug, Default)]
pub enum LinkStatus {
    /// Not yet tried.
    #[default]
    Starting,
    /// Connected and current at `seq`.
    Live {
        /// Collector process id.
        collector_pid: u32,
        /// Sequence of the applied state.
        seq: u64,
        /// Processes mirrored.
        processes: usize,
        /// Processes placed outside their own block since the last full layout.
        outside: usize,
    },
    /// Not connected; retrying.
    Down(String),
}

/// Requests from the main thread to the link thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkCommand {
    /// Lay everything out afresh.
    Rearrange,
    /// Keep [`Link::details`] on this process, or empty it.
    Select(Option<ProcessId>),
}

/// Shared link status and details, and the way to ask the link for a Rearrange or a
/// selection.
#[derive(Resource, Clone)]
pub struct Link {
    /// Latest status.
    pub status: Arc<Mutex<LinkStatus>>,
    /// The selected process's details, rewritten after each frame the link applies.
    pub details: DetailsSlot,
    /// Commands to the link thread, or to the demo's.
    pub commands: Sender<LinkCommand>,
}

/// The collector's state as mirrored here, and where each process stands.
#[derive(Default)]
struct Mirror {
    seq: u64,
    paths: Vec<String>,
    processes: HashMap<ProcessId, ProcessRecord>,
    /// The volume rule's reference size, set at each full layout (SPEC §7); `None` while
    /// no process has a readable map.
    reference: Option<f64>,
    /// Each tower's slots, kept until it is laid out afresh (ADR-300).
    layouts: HashMap<ProcessId, Layout>,
    placement: Placement,
    /// Upper floors last sent to the tower system.
    floors: Vec<UpperFloor>,
    /// Families last sent to the tower system.
    families: Vec<Family>,
    /// Each family member's brightness, from `families` (SPEC §8).
    shades: HashMap<ProcessId, f32>,
    /// Membership may have changed since `families` was computed: a process arrived,
    /// exited, was renamed or was reparented.
    families_stale: bool,
    /// Relations as they stand, by key.
    relations: BTreeMap<RelationKey, Relation>,
    /// Each process's ends that have something to say.
    ends: HashMap<ProcessId, Ends>,
    /// Buses last sent to the scene.
    buses: Vec<routes::Relation>,
    /// The ends changed since they were last sent.
    ends_stale: bool,
}

/// The bus kind a relation's kind is drawn as.
fn kind(kind: RelationKind) -> Kind {
    match kind {
        RelationKind::Unix => Kind::Unix,
        RelationKind::Pipe => Kind::Pipe,
        RelationKind::Inet => Kind::Inet,
        RelationKind::Shared => Kind::Shared,
    }
}

/// A relation as routing sees it: its ends in the collector's order, so a pipe's writer is
/// `a` (ADR-302), its kind, and whether it was inferred.
fn bus(relation: &Relation) -> routes::Relation {
    routes::Relation {
        a: relation.a,
        b: relation.b,
        kind: kind(relation.kind),
        candidate: relation.candidate,
    }
}

impl Mirror {
    fn path(&self, id: PathId) -> &str {
        id.0.checked_sub(1)
            .and_then(|i| self.paths.get(i as usize))
            .map_or("", String::as_str)
    }

    /// The details of the selected process; none when nothing is selected or it has gone.
    fn details(
        &self,
        selected: Option<ProcessId>,
        users: &HashMap<u32, String>,
    ) -> Option<Details> {
        let id = selected?;
        let record = self.processes.get(&id)?;
        let mut details = Details::new(record, |id| self.path(id), users);
        details.sockets = Sockets::new(
            self.ends.get(&id).cloned().unwrap_or_default(),
            self.relations
                .values()
                .filter(|r| r.a == id || r.b == id)
                .map(|r| (kind(r.kind), r.count, r.candidate)),
        );
        Some(details)
    }

    /// Takes a snapshot's relations and ends in place of the mirrored ones.
    fn take_relations(&mut self, relations: Vec<Relation>, ends: Vec<(ProcessId, Ends)>) {
        self.relations = relations.into_iter().map(|r| (r.key(), r)).collect();
        self.ends = ends.into_iter().filter(|(_, e)| !e.is_empty()).collect();
        self.ends_stale = true;
    }

    /// The buses and the ends, each when it differs from what was last sent. A relation
    /// whose end the mirror no longer holds is left out: the collector ends it in the same
    /// delta, so this only guards a stream that broke that promise.
    fn relations_changed(&mut self) -> [Option<FeedEvent>; 2] {
        let buses: Vec<routes::Relation> = self
            .relations
            .values()
            .filter(|r| self.processes.contains_key(&r.a) && self.processes.contains_key(&r.b))
            .map(bus)
            .collect();
        let buses = (buses != self.buses).then(|| {
            self.buses.clone_from(&buses);
            FeedEvent::Relations(buses)
        });
        let ends = std::mem::take(&mut self.ends_stale).then(|| {
            let mut ends: Vec<(ProcessId, Ends)> = self
                .ends
                .iter()
                .filter(|(id, _)| self.processes.contains_key(id))
                .map(|(id, e)| (*id, e.clone()))
                .collect();
            ends.sort_unstable_by_key(|(id, _)| *id);
            FeedEvent::Ends(ends)
        });
        [buses, ends]
    }

    /// A process's memory cards; none when its map is empty or unreadable.
    fn cards(&self, record: &ProcessRecord) -> Vec<Card> {
        match &record.maps {
            MapState::Regions(regions) => cards::cards(&regions.0, |id| self.path(id)),
            _ => Vec::new(),
        }
    }

    /// How the layout sees a process.
    fn node(record: &ProcessRecord) -> Node {
        Node {
            id: record.info.id,
            parent: record.info.parent,
            name: record.info.name.clone(),
            category: category::of(&record.info.name),
            family: category::family(&record.info.name),
            peers: 0,
        }
    }

    /// The tower for one process: its spot, and its cards under the volume rule (SPEC §7).
    /// The first process with a readable map calibrates the reference when no full layout
    /// could, because every map then was empty or unreadable.
    fn spec(&mut self, id: ProcessId) -> Option<TowerSpec> {
        let cards = self.cards(self.processes.get(&id)?);
        if self.reference.is_none() && !cards.is_empty() {
            self.calibrate();
        }
        self.spec_with(id, cards)
    }

    /// The tower for one process whose cards are already built.
    fn spec_with(&mut self, id: ProcessId, cards: Vec<Card>) -> Option<TowerSpec> {
        let node = Self::node(self.processes.get(&id)?);
        let stacked = self.stacked(id, cards);
        Some(TowerSpec {
            id,
            name: node.name.clone(),
            category: node.category,
            cards: stacked.cards,
            stack: stacked.stack,
            at: self.placement.place(&node),
            shade: self.shade(id),
        })
    }

    /// A tower's cards in its kept slots, or laid out afresh when it has none or they no
    /// longer fit (ADR-300).
    fn stacked(&mut self, id: ProcessId, cards: Vec<Card>) -> Stacked {
        if cards.is_empty() {
            self.layouts.remove(&id);
        } else if let Some(stacked) = self.layouts.get_mut(&id).and_then(|l| l.restack(&cards)) {
            return stacked;
        }
        // Without a reference no process has cards, and an empty stack ignores it.
        let (layout, stacked) = Layout::new(cards, self.reference.unwrap_or(1.0));
        if !stacked.cards.is_empty() {
            self.layouts.insert(id, layout);
        }
        stacked
    }

    /// Sets the volume rule's reference size so the median tower stands at the nominal
    /// height; it then holds until the next full layout so sizes stay comparable.
    fn calibrate(&mut self) {
        let cards: Vec<Vec<Card>> = self.processes.values().map(|p| self.cards(p)).collect();
        let towers: Vec<&[Card]> = cards.iter().map(Vec::as_slice).collect();
        self.reference = cards::calibrate(&towers);
        // Kept slots were sized under the old reference.
        self.layouts.clear();
    }

    /// A process's place in its family's brightness ramp; 0 outside a family.
    fn shade(&self, id: ProcessId) -> f32 {
        self.shades.get(&id).copied().unwrap_or(0.0)
    }

    /// Takes new families: keeps them and their shades, and returns the processes whose
    /// shade changed. Shades come from one deterministic computation, so an unchanged
    /// shade compares exactly equal.
    #[allow(clippy::float_cmp)]
    fn set_families(&mut self, families: Vec<Family>) -> Vec<ProcessId> {
        let old = std::mem::replace(&mut self.shades, palette::family_shades(&families));
        let mut changed: Vec<ProcessId> = old
            .keys()
            .chain(self.shades.keys())
            .copied()
            .filter(|id| old.get(id).copied().unwrap_or(0.0) != self.shade(*id))
            .collect();
        changed.sort_unstable();
        changed.dedup();
        self.families = families;
        changed
    }

    /// The upper floors, the families, and the towers whose shade the families changed,
    /// each when it differs from what was last sent. Specs built earlier in the same tick
    /// used the old shades; the restyled towers sent here correct them. A process the
    /// layout has not placed yet is left out: placing it here would skip the parents-first
    /// order, and after a delta that did not fit it would be placed before the resync.
    fn layers_changed(&mut self) -> [Option<FeedEvent>; 3] {
        let floors = self.placement.upper_floors();
        let floors = (floors != self.floors).then(|| {
            self.floors.clone_from(&floors);
            FeedEvent::Floors(floors)
        });
        let mut shaded = None;
        let families = if self.families_stale {
            self.families_stale = false;
            let nodes: Vec<Node> = self.processes.values().map(Self::node).collect();
            let families = procscape_layout::families(&nodes);
            (families != self.families).then(|| {
                let changed = self.set_families(families.clone());
                let placed: Vec<ProcessId> = changed
                    .into_iter()
                    .filter(|&id| self.placement.spot(id).is_some())
                    .collect();
                let specs: Vec<TowerSpec> =
                    placed.into_iter().filter_map(|id| self.spec(id)).collect();
                shaded = Some(FeedEvent::Upsert(specs));
                FeedEvent::Families(families)
            })
        } else {
            None
        };
        [floors, families, shaded]
    }

    /// Lays everything out afresh and returns every tower, the upper floors and the
    /// families. The last two are always sent, so a viewer that kept another connection's
    /// slabs and hulls drops them.
    fn relayout(&mut self) -> [FeedEvent; 3] {
        let mut cards: HashMap<ProcessId, Vec<Card>> = self
            .processes
            .iter()
            .map(|(&id, p)| (id, self.cards(p)))
            .collect();
        let towers: Vec<&[Card]> = cards.values().map(Vec::as_slice).collect();
        self.reference = cards::calibrate(&towers);
        self.layouts.clear();
        let nodes: Vec<Node> = self.processes.values().map(Self::node).collect();
        self.placement = Placement::full(&nodes);
        self.set_families(procscape_layout::families(&nodes));
        self.families_stale = false;
        let mut ids: Vec<ProcessId> = self.processes.keys().copied().collect();
        ids.sort_unstable();
        let towers = ids
            .into_iter()
            .filter_map(|id| {
                let cards = cards.remove(&id)?;
                self.spec_with(id, cards)
            })
            .collect();
        self.floors = self.placement.upper_floors();
        [
            FeedEvent::Reset(towers),
            FeedEvent::Floors(self.floors.clone()),
            FeedEvent::Families(self.families.clone()),
        ]
    }

    /// Places newcomers parents first: a parent always started before its children.
    fn settle(&mut self, mut added: Vec<ProcessId>) -> Vec<TowerSpec> {
        added.sort_unstable_by_key(|id| (id.start_ticks, id.pid));
        added.into_iter().filter_map(|id| self.spec(id)).collect()
    }

    /// Takes a resync snapshot without moving survivors: who left leaves, who arrived joins.
    fn adopt(&mut self, snapshot: Snapshot) -> (Vec<TowerSpec>, Vec<ProcessId>) {
        let fresh: HashMap<ProcessId, ProcessRecord> = snapshot
            .processes
            .into_iter()
            .map(|p| (p.info.id, p))
            .collect();
        let gone: Vec<ProcessId> = self
            .processes
            .keys()
            .filter(|id| !fresh.contains_key(id))
            .copied()
            .collect();
        for id in &gone {
            self.placement.remove(*id);
            self.layouts.remove(id);
        }
        // Anything without a spot is new, including processes a failed delta added just
        // before this resync; they are placed parents first like any newcomer.
        let (survivors, added): (Vec<ProcessId>, Vec<ProcessId>) = fresh
            .keys()
            .copied()
            .partition(|&id| self.placement.spot(id).is_some());
        self.seq = snapshot.seq;
        self.paths = snapshot.paths;
        self.processes = fresh;
        self.take_relations(snapshot.relations, snapshot.ends);
        self.families_stale = true;
        let mut specs = self.settle(added);
        specs.extend(survivors.into_iter().filter_map(|id| self.spec(id)));
        (specs, gone)
    }
}

/// What applying a delta changed, for the tower feed.
struct Applied {
    /// Processes that appeared.
    added: Vec<ProcessId>,
    /// Existing processes whose tower may look different, each once.
    touched: HashSet<ProcessId>,
    /// Processes that exited.
    exited: Vec<ProcessId>,
    /// Every map splice fitted; when false the mirror is stale and must resync.
    fits: bool,
}

impl Mirror {
    /// Applies a delta whose base is this mirror's sequence; exited processes leave the
    /// placement, newcomers are placed by [`Mirror::settle`].
    fn apply(&mut self, delta: Delta) -> Applied {
        self.paths.extend(delta.new_paths);
        self.families_stale |=
            !delta.added.is_empty() || !delta.info.is_empty() || !delta.exited.is_empty();
        let mut added = Vec::new();
        for record in delta.added {
            added.push(record.info.id);
            self.processes.insert(record.info.id, record);
        }
        let mut touched = HashSet::new();
        for info in delta.info {
            if let Some(p) = self.processes.get_mut(&info.id) {
                touched.insert(info.id);
                p.info = info;
            }
        }
        for (id, stats) in delta.stats {
            if let Some(p) = self.processes.get_mut(&id) {
                p.stats = stats;
            }
        }
        let mut fits = true;
        for (id, change) in delta.maps {
            if let Some(p) = self.processes.get_mut(&id) {
                touched.insert(id);
                fits &= change.apply(&mut p.maps).is_ok();
            }
        }
        for id in &delta.exited {
            self.processes.remove(id);
            self.placement.remove(*id);
            self.layouts.remove(id);
            self.ends_stale |= self.ends.remove(id).is_some();
        }
        // Processes before relations, so every relation joins two processes held here.
        for relation in delta.relations {
            self.relations.insert(relation.key(), relation);
        }
        for key in &delta.relations_ended {
            self.relations.remove(key);
        }
        for (id, ends) in delta.ends {
            self.ends_stale = true;
            if ends.is_empty() {
                self.ends.remove(&id);
            } else {
                self.ends.insert(id, ends);
            }
        }
        self.seq = delta.seq;
        Applied {
            added,
            touched,
            exited: delta.exited,
            fits,
        }
    }
}

/// Starts the link thread.
pub fn spawn(feed: Sender<FeedEvent>, link: Link, commands: Receiver<LinkCommand>) {
    let spawned = thread::Builder::new()
        .name("collector-link".into())
        .spawn(move || {
            // The selection outlives a connection; its details do not.
            let mut selected = None;
            loop {
                let reason = match stream(&feed, &link, &commands, &mut selected) {
                    Ok(()) => "collector closed the connection".to_owned(),
                    Err(e) => e.to_string(),
                };
                link.details.publish(None);
                if let Ok(mut status) = link.status.lock() {
                    *status = LinkStatus::Down(reason);
                }
                thread::sleep(RETRY);
            }
        });
    if let Err(e) = spawned {
        error!("cannot start the collector link: {e}");
    }
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_owned())
}

/// Sends feed events; `false` once the viewer has gone.
fn send_all(feed: &Sender<FeedEvent>, events: impl IntoIterator<Item = FeedEvent>) -> bool {
    events.into_iter().all(|event| match &event {
        FeedEvent::Upsert(v) if v.is_empty() => true,
        FeedEvent::Remove(v) if v.is_empty() => true,
        _ => feed.send(event).is_ok(),
    })
}

/// Refuses a collector that speaks another protocol: postcard is not self-describing, so
/// any other version's frames would decode wrongly or not at all.
fn check_version(version: u32) -> io::Result<()> {
    if version == PROTOCOL_VERSION {
        Ok(())
    } else {
        Err(invalid(&format!(
            "collector speaks protocol {version}, this viewer {PROTOCOL_VERSION}"
        )))
    }
}

/// Connects once and mirrors until the connection ends.
fn stream(
    feed: &Sender<FeedEvent>,
    link: &Link,
    commands: &Receiver<LinkCommand>,
    selected: &mut Option<ProcessId>,
) -> io::Result<()> {
    let path = local_socket::default_path("PROCSCAPE_SOCKET", "collector.sock")?;
    let mut writer = local_socket::connect(&path)?;
    let mut reader = BufReader::new(writer.try_clone()?);
    let mut buf = Vec::new();
    let mut out = Vec::new();

    // Whether other users' addresses are absolute matters once the details panel shows them.
    let ServerFrame::Hello {
        version,
        collector_pid,
        raw_addresses: _,
    } = framing::read_frame(&mut reader, &mut buf, MAX_FRAME)?
    else {
        return Err(invalid("collector did not say hello"));
    };
    check_version(version)?;

    let users = details::users();
    let mut mirror = Mirror::default();
    let mut laid_out = false;
    let mut synced = false;
    loop {
        let frame: ServerFrame = framing::read_frame(&mut reader, &mut buf, MAX_FRAME)?;
        let alive = match frame {
            ServerFrame::Snapshot(snapshot) if !laid_out => {
                mirror.seq = snapshot.seq;
                mirror.paths = snapshot.paths;
                mirror.processes = snapshot
                    .processes
                    .into_iter()
                    .map(|p| (p.info.id, p))
                    .collect();
                mirror.take_relations(snapshot.relations, snapshot.ends);
                laid_out = true;
                synced = true;
                send_all(feed, mirror.relayout())
            }
            ServerFrame::Snapshot(snapshot) => {
                synced = true;
                let (specs, gone) = mirror.adopt(snapshot);
                send_all(feed, [FeedEvent::Upsert(specs), FeedEvent::Remove(gone)])
            }
            ServerFrame::Delta(delta) if synced && delta.base == mirror.seq => {
                let applied = mirror.apply(delta);
                if applied.fits {
                    let mut specs = mirror.settle(applied.added);
                    specs.extend(applied.touched.iter().filter_map(|&id| mirror.spec(id)));
                    send_all(
                        feed,
                        [FeedEvent::Upsert(specs), FeedEvent::Remove(applied.exited)],
                    )
                } else {
                    synced = false;
                    framing::write_frame(&mut writer, &ClientFrame::Resync, &mut out)?;
                    send_all(feed, [FeedEvent::Remove(applied.exited)])
                }
            }
            ServerFrame::Delta(_) => {
                // Out of sequence: ask once, then ignore deltas until the snapshot arrives.
                if synced {
                    synced = false;
                    framing::write_frame(&mut writer, &ClientFrame::Resync, &mut out)?;
                }
                true
            }
            ServerFrame::Hello { .. } | ServerFrame::Focus(_) => true,
        };
        let rearrange = drain(commands, selected) && laid_out;
        link.details.publish(mirror.details(*selected, &users));
        if !alive
            || (rearrange && !send_all(feed, mirror.relayout()))
            || !send_all(feed, mirror.layers_changed().into_iter().flatten())
            || !send_all(feed, mirror.relations_changed().into_iter().flatten())
        {
            return Ok(());
        }
        if let Ok(mut status) = link.status.lock() {
            *status = LinkStatus::Live {
                collector_pid,
                seq: mirror.seq,
                processes: mirror.processes.len(),
                outside: mirror.placement.outside(),
            };
        }
    }
}

/// Takes every queued command, keeping the last selection in `selected`; whether any asked
/// for a Rearrange, since several presses ask for one.
fn drain(commands: &Receiver<LinkCommand>, selected: &mut Option<ProcessId>) -> bool {
    let mut rearrange = false;
    for command in commands.try_iter() {
        match command {
            LinkCommand::Rearrange => rearrange = true,
            LinkCommand::Select(id) => *selected = id,
        }
    }
    rearrange
}

/// Shows the link status in the window title.
pub fn show_status(link: Res<Link>, mut windows: Query<&mut Window>, mut last: Local<String>) {
    let Ok(status) = link.status.lock().map(|s| s.clone()) else {
        return;
    };
    let title = match status {
        LinkStatus::Starting => "procscape".to_owned(),
        LinkStatus::Live {
            collector_pid,
            seq,
            processes,
            outside,
        } => format!(
            "procscape · {processes} processes · {outside} outside their block (R to rearrange) · seq {seq} · collector {collector_pid}"
        ),
        LinkStatus::Down(reason) => format!("procscape · collector unavailable: {reason}"),
    };
    if *last != title {
        for mut window in &mut windows {
            window.title.clone_from(&title);
        }
        *last = title;
    }
}

/// The feed channel for the tower system, wired to the collector or the demo field.
pub fn start(demo: bool) -> (Receiver<FeedEvent>, Link) {
    let (tx, rx) = mpsc::channel();
    let (commands, commands_rx) = mpsc::channel();
    let link = Link {
        status: Arc::default(),
        details: DetailsSlot::default(),
        commands,
    };
    if demo {
        crate::demo::feed(&tx, link.details.clone(), commands_rx);
    } else {
        spawn(tx, link.clone(), commands_rx);
    }
    (rx, link)
}

/// Asks for a Rearrange when `R` is pressed.
pub fn rearrange_on_key(keys: Res<ButtonInput<KeyCode>>, link: Res<Link>) {
    if keys.just_pressed(KeyCode::KeyR) {
        let _ = link.commands.send(LinkCommand::Rearrange);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use procscape_protocol::{MapChange, ProcessInfo, ProcessStats};

    fn pid(n: u32) -> ProcessId {
        ProcessId {
            pid: n,
            start_ticks: u64::from(n),
        }
    }

    fn record(n: u32, parent: Option<u32>, name: &str) -> ProcessRecord {
        ProcessRecord {
            info: ProcessInfo {
                id: pid(n),
                parent: parent.map(pid),
                name: name.to_owned(),
                cmdline: Vec::new(),
                uid: 1000,
                euid: 1000,
            },
            stats: ProcessStats::default(),
            maps: MapState::Empty,
        }
    }

    #[test]
    fn should_place_a_new_parent_and_child_from_a_resync_without_moving_survivors() {
        let mut mirror = Mirror::default();
        for r in [record(1, None, "systemd"), record(10, Some(1), "zsh")] {
            mirror.processes.insert(r.info.id, r);
        }
        mirror.relayout();
        let zsh = mirror.placement.spot(pid(10));

        // The resync brings a new shell and its child, listed child first.
        let (specs, gone) = mirror.adopt(Snapshot {
            seq: 5,
            captured_at_ms: 0,
            paths: Vec::new(),
            processes: vec![
                record(31, Some(30), "node"),
                record(30, Some(1), "bash"),
                record(1, None, "systemd"),
                record(10, Some(1), "zsh"),
            ],
            relations: Vec::new(),
            ends: Vec::new(),
        });
        assert!(gone.is_empty());
        assert_eq!(specs.len(), 4);
        assert_eq!(
            mirror.placement.spot(pid(10)),
            zsh,
            "a survivor never moves"
        );
        let child = mirror.placement.spot(pid(31)).unwrap();
        let parent = mirror.placement.spot(pid(30)).unwrap();
        assert!(
            child.at.y > parent.at.y,
            "the child stands behind its new parent"
        );
    }

    #[test]
    fn should_calibrate_on_the_first_readable_map_when_the_layout_had_none() {
        use procscape_protocol::{Perms, Region, Regions};
        let mut mirror = Mirror::default();
        for r in [record(1, None, "systemd"), record(2, Some(1), "zsh")] {
            mirror.processes.insert(r.info.id, r);
        }
        mirror.relayout();
        assert_eq!(mirror.reference, None);

        // A delta then brings a readable map of a few modest regions.
        let mut zsh = record(2, Some(1), "zsh");
        zsh.maps = MapState::Regions(Regions(
            (0..20u64)
                .map(|i| Region {
                    start: i << 20,
                    end: (i << 20) + (256 << 10),
                    perms: Perms(Perms::READ | Perms::WRITE),
                    offset: 0,
                    dev: 0,
                    inode: 0,
                    path: PathId::NONE,
                })
                .collect(),
        ));
        mirror.processes.insert(zsh.info.id, zsh);
        let spec = mirror.spec(pid(2)).unwrap();
        assert!(mirror.reference.is_some());
        assert!(!spec.stack.clipped);
        assert!(
            spec.stack.slots.iter().all(|s| !s.broken),
            "{:?}",
            spec.stack
        );
    }

    /// A map of one-page anonymous regions at these page numbers.
    fn pages(pages: &[u64]) -> MapState {
        use procscape_protocol::{Perms, Region, Regions};
        MapState::Regions(Regions(
            pages
                .iter()
                .map(|&p| Region {
                    start: p << 12,
                    end: (p + 1) << 12,
                    perms: Perms(Perms::READ | Perms::WRITE),
                    offset: 0,
                    dev: 0,
                    inode: 0,
                    path: PathId::NONE,
                })
                .collect(),
        ))
    }

    fn slots(spec: &TowerSpec) -> Vec<Option<u64>> {
        spec.cards
            .iter()
            .map(|c| c.as_ref().map(|c| c.start))
            .collect()
    }

    #[test]
    fn should_keep_a_towers_slots_across_map_changes_until_rearrange() {
        let mut mirror = Mirror::default();
        let mut zsh = record(2, None, "zsh");
        zsh.maps = pages(&[1, 3, 5]);
        mirror.processes.insert(zsh.info.id, zsh.clone());
        mirror.relayout();

        zsh.maps = pages(&[1, 5]);
        mirror.processes.insert(zsh.info.id, zsh.clone());
        let spec = mirror.spec(pid(2)).unwrap();
        assert_eq!(slots(&spec), [Some(0x1000), None, Some(0x5000)]);

        let [FeedEvent::Reset(towers), _, _] = mirror.relayout() else {
            panic!("a full layout resets every tower");
        };
        assert_eq!(
            slots(&towers[0]),
            [Some(0x1000), Some(0x5000)],
            "R closes holes"
        );

        // An exited process takes its slots with it.
        mirror.apply(Delta {
            exited: vec![pid(2)],
            ..Delta::empty(0, 0)
        });
        assert!(mirror.layouts.is_empty());
    }

    #[test]
    fn should_lay_a_tower_out_afresh_when_its_map_returns_after_going_empty() {
        let mut mirror = Mirror::default();
        let mut zsh = record(2, None, "zsh");
        zsh.maps = pages(&[1, 3, 5]);
        mirror.processes.insert(zsh.info.id, zsh.clone());
        mirror.relayout();

        zsh.maps = MapState::Empty;
        mirror.processes.insert(zsh.info.id, zsh.clone());
        assert!(mirror.spec(pid(2)).unwrap().cards.is_empty());
        zsh.maps = pages(&[1, 5]);
        mirror.processes.insert(zsh.info.id, zsh);
        let spec = mirror.spec(pid(2)).unwrap();
        assert_eq!(slots(&spec), [Some(0x1000), Some(0x5000)], "no hole kept");
    }

    #[test]
    fn should_drop_the_slots_of_processes_a_resync_no_longer_lists() {
        let mut mirror = Mirror::default();
        for n in [2, 3] {
            let mut r = record(n, None, "zsh");
            r.maps = pages(&[1, 3]);
            mirror.processes.insert(r.info.id, r);
        }
        mirror.relayout();
        let mut kept = record(2, None, "zsh");
        kept.maps = pages(&[1, 3]);
        mirror.adopt(Snapshot {
            seq: 9,
            captured_at_ms: 0,
            paths: Vec::new(),
            processes: vec![kept],
            relations: Vec::new(),
            ends: Vec::new(),
        });
        let mut ids: Vec<ProcessId> = mirror.layouts.keys().copied().collect();
        ids.sort_unstable();
        assert_eq!(ids, [pid(2)]);
    }

    #[test]
    fn should_send_floors_and_families_with_every_full_layout_even_when_there_are_none() {
        let mut mirror = Mirror::default();
        let r = record(1, None, "systemd");
        mirror.processes.insert(r.info.id, r);
        let [reset, floors, families] = mirror.relayout();
        assert!(matches!(reset, FeedEvent::Reset(ref t) if t.len() == 1));
        assert!(matches!(floors, FeedEvent::Floors(ref f) if f.is_empty()));
        assert!(matches!(families, FeedEvent::Families(ref f) if f.is_empty()));
    }

    #[test]
    fn should_resend_families_and_restyle_their_members_only_after_membership_changes() {
        let mut mirror = Mirror::default();
        mirror.processes.insert(pid(1), record(1, None, "systemd"));
        for n in 10..13 {
            let r = record(n, Some(1), &format!("agetty/{n}"));
            mirror.processes.insert(r.info.id, r);
        }
        let [FeedEvent::Reset(towers), _, FeedEvent::Families(families)] = mirror.relayout() else {
            panic!("a full layout sends the towers and the families");
        };
        assert_eq!(families.len(), 1);
        let shade =
            |towers: &[TowerSpec], n: u32| towers.iter().find(|t| t.id == pid(n)).map(|t| t.shade);
        // Members step through the ramp in PID order; others keep the base brightness.
        assert_eq!(shade(&towers, 10), Some(-1.0 / 6.0));
        assert_eq!(shade(&towers, 11), Some(0.0));
        assert_eq!(shade(&towers, 12), Some(1.0 / 6.0));
        assert_eq!(shade(&towers, 1), Some(0.0));
        let unchanged = mirror.layers_changed();
        assert!(unchanged.iter().all(Option::is_none), "nothing changed");

        // One agetty exits: the family falls below three and goes.
        mirror.apply(Delta {
            exited: vec![pid(12)],
            ..Delta::empty(0, 0)
        });
        let [_, families, shaded] = mirror.layers_changed();
        assert!(matches!(families, Some(FeedEvent::Families(ref f)) if f.is_empty()));
        // Of the two left, only the one whose shade moved returns to the base, and is sent.
        let Some(FeedEvent::Upsert(towers)) = shaded else {
            panic!("former members are restyled: {shaded:?}");
        };
        let ids: Vec<(ProcessId, f32)> = towers.iter().map(|t| (t.id, t.shade)).collect();
        assert_eq!(ids, [(pid(10), 0.0)]);
    }

    #[test]
    fn should_accept_protocol_3_and_refuse_2() {
        assert!(check_version(3).is_ok());
        assert!(check_version(2).is_err());
    }

    fn relation(a: u32, b: u32, kind: RelationKind, count: u32, candidate: bool) -> Relation {
        Relation {
            a: pid(a),
            b: pid(b),
            kind,
            count,
            candidate,
        }
    }

    fn route(a: u32, b: u32, kind: Kind, candidate: bool) -> routes::Relation {
        routes::Relation {
            a: pid(a),
            b: pid(b),
            kind,
            candidate,
        }
    }

    /// A mirror of init, a shell, the shell's two tools and a browser, laid out.
    fn desktop() -> Mirror {
        let mut mirror = Mirror::default();
        for r in [
            record(1, None, "systemd"),
            record(2, Some(1), "zsh"),
            record(3, Some(2), "cat"),
            record(4, Some(2), "grep"),
            record(5, Some(1), "firefox"),
        ] {
            mirror.processes.insert(r.info.id, r);
        }
        mirror.relayout();
        mirror
    }

    /// The relations of [`desktop`]: the shell writes to cat, grep writes to the shell, the
    /// browser talks to init over a unix socket and to the shell over an inferred UDP pair.
    fn desktop_relations() -> Vec<Relation> {
        vec![
            relation(1, 5, RelationKind::Unix, 2, false),
            relation(2, 3, RelationKind::Pipe, 1, false),
            relation(2, 5, RelationKind::Inet, 1, true),
            relation(4, 2, RelationKind::Pipe, 1, false),
        ]
    }

    fn listening(unix: u32, inet: u32) -> Ends {
        Ends {
            listening: procscape_protocol::Listening { unix, inet },
            ..Ends::default()
        }
    }

    #[test]
    fn should_send_a_snapshots_relations_as_buses_and_its_ends_to_the_terminals() {
        let mut mirror = desktop();
        mirror.take_relations(
            desktop_relations(),
            vec![
                (pid(1), listening(3, 0)),
                (pid(3), Ends::default()),
                (pid(5), Ends::not_yet_read()),
            ],
        );
        let [
            Some(FeedEvent::Relations(buses)),
            Some(FeedEvent::Ends(ends)),
        ] = mirror.relations_changed()
        else {
            panic!("a snapshot sends its relations and ends");
        };
        assert_eq!(
            buses,
            [
                route(1, 5, Kind::Unix, false),
                route(2, 3, Kind::Pipe, false),
                route(2, 5, Kind::Inet, true),
                route(4, 2, Kind::Pipe, false),
            ],
            "every kind maps to its bus, in key order"
        );
        assert_eq!(
            ends,
            [(pid(1), listening(3, 0)), (pid(5), Ends::not_yet_read())],
            "ends with nothing to say are left out"
        );
        assert!(
            mirror.relations_changed().iter().all(Option::is_none),
            "nothing changed since"
        );
    }

    #[test]
    fn should_add_and_end_buses_from_a_delta_and_take_its_ends_whole() {
        let mut mirror = desktop();
        mirror.take_relations(desktop_relations(), vec![(pid(1), listening(3, 0))]);
        mirror.relations_changed();
        mirror.apply(Delta {
            added: vec![record(6, Some(2), "less")],
            relations: vec![relation(2, 6, RelationKind::Pipe, 1, false)],
            relations_ended: vec![relation(2, 3, RelationKind::Pipe, 1, false).key()],
            ends: vec![(pid(1), Ends::default()), (pid(6), listening(0, 1))],
            ..Delta::empty(0, 0)
        });
        let [
            Some(FeedEvent::Relations(buses)),
            Some(FeedEvent::Ends(ends)),
        ] = mirror.relations_changed()
        else {
            panic!("the delta changed both");
        };
        assert_eq!(
            buses,
            [
                route(1, 5, Kind::Unix, false),
                route(2, 5, Kind::Inet, true),
                route(2, 6, Kind::Pipe, false),
                route(4, 2, Kind::Pipe, false),
            ],
            "the shell's pipe to cat ended and one to less began"
        );
        assert_eq!(ends, [(pid(6), listening(0, 1))], "init's ends emptied");
    }

    #[test]
    fn should_not_reroute_when_only_a_count_moves_but_should_show_it_in_details() {
        let mut mirror = desktop();
        mirror.take_relations(desktop_relations(), Vec::new());
        mirror.relations_changed();
        mirror.apply(Delta {
            relations: vec![relation(1, 5, RelationKind::Unix, 7, false)],
            ..Delta::empty(0, 0)
        });
        assert!(
            mirror.relations_changed().iter().all(Option::is_none),
            "routing sees no change"
        );
        let users = HashMap::new();
        let details = mirror.details(Some(pid(5)), &users).expect("selected");
        let buses: Vec<(Kind, u32, u64, u32)> = details
            .sockets
            .buses
            .iter()
            .map(|b| (b.kind, b.count, b.objects, b.inferred))
            .collect();
        assert_eq!(
            buses,
            [(Kind::Unix, 1, 7, 0), (Kind::Inet, 1, 1, 1)],
            "the new count, and the inferred UDP pair named"
        );
    }

    #[test]
    fn should_route_a_pipe_from_its_writer_as_the_collector_sends_it() {
        let mut mirror = desktop();
        // grep (4) writes into the shell (2): the writer is the higher identity.
        mirror.take_relations(
            vec![relation(4, 2, RelationKind::Pipe, 1, false)],
            Vec::new(),
        );
        let [Some(FeedEvent::Relations(buses)), _] = mirror.relations_changed() else {
            panic!("a bus");
        };
        assert_eq!(buses, [route(4, 2, Kind::Pipe, false)]);
        // The route leaves the lower identity, so the band runs against the data: the sweep
        // turns it round to run from the writer.
        let towers = HashMap::from([2, 4].map(|n| {
            (
                pid(n),
                routes::Endpoint {
                    at: bevy::math::Vec3::new(9.6 * n as f32, 0.0, 0.0),
                    floor: 0,
                    half: 1.4,
                    top: 8.3,
                    category: 0,
                },
            )
        }));
        let routing = routes::route(&towers, &buses, routes::TRUNK_AT);
        assert!(
            routing.strands[0].reversed,
            "4 writes, so the data runs 4 → 2"
        );
    }

    #[test]
    fn should_drop_an_exited_processs_ends_and_any_relation_it_left_behind() {
        let mut mirror = desktop();
        mirror.take_relations(desktop_relations(), vec![(pid(3), listening(1, 0))]);
        mirror.relations_changed();
        // cat exits; this delta forgets to end its relation, which must still not draw.
        mirror.apply(Delta {
            exited: vec![pid(3)],
            ..Delta::empty(0, 0)
        });
        let [
            Some(FeedEvent::Relations(buses)),
            Some(FeedEvent::Ends(ends)),
        ] = mirror.relations_changed()
        else {
            panic!("both change");
        };
        assert!(!buses.contains(&route(2, 3, Kind::Pipe, false)));
        assert_eq!(buses.len(), 3);
        assert!(ends.is_empty());
    }

    /// Relations and ends travel in protocol 3 and decode with a delta like any other part.
    #[test]
    fn should_decode_relations_and_ends_from_the_wire() {
        let mut mirror = desktop();
        let frame = ServerFrame::Delta(Delta {
            added: vec![record(6, Some(2), "cat")],
            relations: vec![relation(2, 6, RelationKind::Pipe, 1, false)],
            ends: vec![(pid(6), Ends::not_yet_read())],
            ..Delta::empty(0, 0)
        });
        let mut bytes = Vec::new();
        framing::write_frame(&mut bytes, &frame, &mut Vec::new()).unwrap();
        let ServerFrame::Delta(delta) =
            framing::read_frame(&mut bytes.as_slice(), &mut Vec::new(), MAX_FRAME).unwrap()
        else {
            panic!("a delta decodes as a delta");
        };
        let applied = mirror.apply(delta);
        assert!(applied.fits);
        assert_eq!(applied.added, [pid(6)]);
        let [
            Some(FeedEvent::Relations(buses)),
            Some(FeedEvent::Ends(ends)),
        ] = mirror.relations_changed()
        else {
            panic!("both arrive");
        };
        assert_eq!(buses, [route(2, 6, Kind::Pipe, false)]);
        assert_eq!(ends, [(pid(6), Ends::not_yet_read())]);
    }

    /// A delta adding these processes and changing no map.
    fn arrivals(records: Vec<ProcessRecord>, maps: Vec<(ProcessId, MapChange)>) -> Delta {
        Delta {
            added: records,
            maps,
            ..Delta::empty(0, 0)
        }
    }

    #[test]
    fn should_shift_every_members_shade_when_a_lower_pid_joins() {
        let mut mirror = Mirror::default();
        mirror.processes.insert(pid(1), record(1, None, "systemd"));
        for n in [20, 30, 40] {
            let r = record(n, Some(1), "worker");
            mirror.processes.insert(r.info.id, r);
        }
        mirror.relayout();
        let applied = mirror.apply(arrivals(vec![record(10, Some(1), "worker")], Vec::new()));
        mirror.settle(applied.added);
        let [_, _, Some(FeedEvent::Upsert(towers))] = mirror.layers_changed() else {
            panic!("the family's shades are sent again");
        };
        // 40 stays at the top of the ramp, so it alone is not sent again.
        let ids: Vec<u32> = towers.iter().map(|t| t.id.pid).collect();
        assert_eq!(ids, [10, 20, 30]);
        for (tower, eighteenths) in towers.iter().zip([-3.0, -1.0, 1.0]) {
            assert!((tower.shade - eighteenths / 18.0).abs() < 1e-6, "{tower:?}");
        }
        assert!((mirror.shade(pid(40)) - 3.0 / 18.0).abs() < 1e-6);
    }

    #[test]
    fn should_not_place_arrivals_from_a_delta_that_did_not_fit() {
        let mut mirror = Mirror::default();
        mirror.processes.insert(pid(1), record(1, None, "systemd"));
        mirror.relayout();
        // A parent and its three workers arrive with a splice onto a map that has no
        // regions, so the delta does not fit and a resync will follow.
        let mut records = vec![record(50, Some(1), "pool")];
        records.extend((51..54).map(|n| record(n, Some(50), "worker")));
        let broken = MapChange::Splice {
            keep_front: 1,
            keep_back: 0,
            middle: procscape_protocol::Regions(Vec::new()),
        };
        let applied = mirror.apply(arrivals(records, vec![(pid(1), broken)]));
        assert!(!applied.fits);
        let [_, _, shaded] = mirror.layers_changed();
        assert!(
            matches!(shaded, Some(FeedEvent::Upsert(ref t)) if t.is_empty()),
            "{shaded:?}"
        );
        assert_eq!(
            mirror.placement.spot(pid(51)),
            None,
            "placed by the resync instead"
        );
    }

    #[test]
    fn should_keep_the_last_selection_and_collapse_rearranges() {
        let (tx, rx) = mpsc::channel();
        let mut selected = Some(pid(1));
        assert!(!drain(&rx, &mut selected), "nothing queued");
        assert_eq!(selected, Some(pid(1)));
        for command in [
            LinkCommand::Select(Some(pid(2))),
            LinkCommand::Rearrange,
            LinkCommand::Select(Some(pid(3))),
            LinkCommand::Rearrange,
        ] {
            tx.send(command).unwrap();
        }
        assert!(drain(&rx, &mut selected));
        assert_eq!(selected, Some(pid(3)));
        tx.send(LinkCommand::Select(None)).unwrap();
        assert!(!drain(&rx, &mut selected));
        assert_eq!(selected, None);
    }

    #[test]
    fn should_detail_the_selected_process_until_it_exits() {
        let mut mirror = Mirror {
            processes: [record(1, None, "init"), record(2, Some(1), "shell")]
                .into_iter()
                .map(|r| (r.info.id, r))
                .collect(),
            ..Mirror::default()
        };
        let users = HashMap::new();
        assert_eq!(mirror.details(None, &users), None);
        let shell = mirror.details(Some(pid(2)), &users).expect("selected");
        assert_eq!((shell.id, shell.name.as_str()), (pid(2), "shell"));
        assert_eq!(
            mirror.details(Some(pid(1)), &users).map(|d| d.id),
            Some(pid(1)),
            "a new selection replaces the last"
        );
        mirror.processes.remove(&pid(2));
        assert_eq!(mirror.details(Some(pid(2)), &users), None, "exited");
    }
}
