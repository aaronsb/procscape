//! A synthetic machine of about 1,040 processes (the reference count) for previews without a
//! collector: `kthreadd` with its kernel workers, and `systemd` with services, a desktop
//! session, a browser and a few shells. Each user process gets a synthetic memory map shaped
//! like a real one, synthetic relations, and synthetic ends in every terminal class, so buses
//! and terminals show without a collector. It is laid out and fed like live data, and a
//! thread answers selections with each process's details as the link would.

use std::{
    collections::HashMap,
    sync::mpsc::{Receiver, Sender},
    thread,
};

use bevy::log::error;
use procscape_layout::{Node, Placement};
use procscape_protocol::{
    Ends, FdState, Listening, MapState, PathId, Perms, Port, PortProto, PortScope, ProcessId,
    ProcessInfo, ProcessRecord, ProcessStats, Region, Regions, Unpaired,
};

use crate::{
    cards::{self, Card},
    category,
    details::{Details, DetailsSlot, Sockets},
    link::LinkCommand,
    palette,
    routes::{Kind, Relation},
    slots::Layout,
    towers::{FeedEvent, TowerSpec},
};

/// The demo's user ids: the desktop session runs as [`SESSION_UID`], the rest as root.
const SESSION_UID: u32 = 1000;

/// Deterministic hash for demo content (the `SplitMix64` finalizer).
fn hash(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Uniform value in `[0, 1)` from a hash.
fn unit(h: u64) -> f32 {
    (h >> 40) as f32 / (1u64 << 24) as f32
}

/// Builds the process tree.
struct Machine {
    nodes: Vec<Node>,
}

impl Machine {
    fn add(&mut self, parent: Option<u32>, name: &str) -> u32 {
        let pid = u32::try_from(self.nodes.len() + 1).unwrap_or(u32::MAX);
        let id = |pid: u32| ProcessId {
            pid,
            start_ticks: u64::from(pid),
        };
        self.nodes.push(Node {
            id: id(pid),
            parent: parent.map(id),
            name: name.to_owned(),
            category: category::of(name),
            family: category::family(name),
            peers: 0,
        });
        pid
    }

    fn many(&mut self, parent: u32, name: &str, count: u32) {
        for i in 0..count {
            self.add(Some(parent), &format!("{name}/{i}"));
        }
    }
}

pub(crate) fn machine() -> Vec<Node> {
    let mut m = Machine { nodes: Vec::new() };
    let init = m.add(None, "systemd");
    let kthreadd = m.add(None, "kthreadd");
    for (name, count) in [
        ("kworker", 480),
        ("ksoftirqd", 32),
        ("migration", 32),
        ("cpuhp", 32),
        ("idle_inject", 32),
        ("irq", 90),
        ("kblockd", 4),
        ("btrfs-worker", 40),
        ("nvme-wq", 8),
        ("kswapd", 2),
        ("kcompactd", 2),
        ("amdgpu-ring", 24),
    ] {
        m.many(kthreadd, name, count);
    }
    for service in [
        "systemd-journald",
        "systemd-udevd",
        "dbus-broker",
        "NetworkManager",
        "polkitd",
        "udisksd",
        "upowerd",
        "bluetoothd",
        "avahi-daemon",
        "sshd",
        "cron",
        "containerd",
    ] {
        m.add(Some(init), service);
    }
    let sddm = m.add(Some(init), "sddm");
    let user = m.add(Some(init), "systemd");
    let kwin = m.add(Some(sddm), "kwin_wayland");
    m.add(Some(kwin), "Xwayland");
    for service in [
        "pipewire",
        "wireplumber",
        "dbus-broker",
        "kwalletd6",
        "baloo_file",
        "xdg-desktop-portal",
    ] {
        m.add(Some(user), service);
    }
    let shell = m.add(Some(user), "plasmashell");
    let chrome = m.add(Some(shell), "chrome");
    m.many(chrome, "chrome", 100);
    let zygote = m.add(Some(chrome), "chrome-zygote");
    m.many(zygote, "chrome", 40);
    for _ in 0..6 {
        let konsole = m.add(Some(shell), "konsole");
        let zsh = m.add(Some(konsole), "zsh");
        let tool = m.add(Some(zsh), "node");
        m.many(tool, "node", 4);
        m.add(Some(zsh), "cargo");
    }
    let code = m.add(Some(shell), "code");
    m.many(code, "code", 46);
    m.nodes
}

/// Paths the synthetic maps refer to; entry `i` is path id `i + 1`.
const PATHS: [&str; 15] = [
    "/usr/bin/demo",
    "[heap]",
    "[stack]",
    "[vvar]",
    "[vdso]",
    "/usr/lib/libc.so.6",
    "/usr/lib/libm.so.6",
    "/usr/lib/libstdc++.so.6",
    "/usr/lib/libssl.so.3",
    "/usr/lib/libQt6Core.so.6",
    "/usr/lib/libgtk-4.so.1",
    "/usr/lib/locale/locale-archive",
    "/usr/lib/libicu.so.74 (deleted)",
    "/dev/shm/demo-buffers",
    "/memfd:wayland-shm (deleted)",
];
const EXE: u32 = 1;
const HEAP: u32 = 2;
const STACK: u32 = 3;
const VVAR: u32 = 4;
const VDSO: u32 = 5;
const FIRST_LIBRARY: u32 = 6;
/// Libraries in [`PATHS`], from [`FIRST_LIBRARY`].
const LIBRARIES: u32 = 6;
const LOCALE: u32 = 12;
const DELETED_LIBRARY: u32 = 13;
const SHM: u32 = 14;
const MEMFD: u32 = 15;

/// What a demo process maps beyond its common shape, so every mark (SPEC §3.1) shows.
#[derive(Clone, Copy, Default)]
struct Extras {
    /// A JIT region, writable and executable.
    jit: bool,
    /// A shared-memory buffer.
    shared: bool,
    /// A library deleted since it was mapped (an upgrade under a running process).
    deleted: bool,
}

/// A demo process's extras, by name.
fn extras(name: &str) -> Extras {
    let program = name.split('/').next().unwrap_or(name);
    Extras {
        jit: matches!(program, "node" | "code" | "chrome"),
        shared: matches!(
            program,
            "pipewire" | "wireplumber" | "Xwayland" | "kwin_wayland" | "plasmashell"
        ),
        deleted: matches!(program, "NetworkManager" | "baloo_file"),
    }
}

fn path(id: PathId) -> &'static str {
    id.0.checked_sub(1).map_or("", |i| PATHS[i as usize])
}

/// Builds a map region by region at rising addresses.
struct MapBuilder {
    regions: Vec<Region>,
    next: u64,
    seed: u64,
}

impl MapBuilder {
    fn region(&mut self, len: u64, perms: u8, inode: u64, path: u32) {
        let len = len.max(4096) & !4095;
        self.regions.push(Region {
            start: self.next,
            end: self.next + len,
            perms: Perms(perms),
            offset: 0,
            dev: if inode == 0 { 0 } else { 0x803 },
            inode,
            path: PathId(path),
        });
        self.next += len;
    }

    /// A size spread evenly in log between `lo` and `hi`.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn size(&mut self, lo: u64, hi: u64) -> u64 {
        self.seed = hash(self.seed);
        let (lo, hi) = ((lo as f64).ln(), (hi as f64).ln());
        (lo + (hi - lo) * f64::from(unit(self.seed))).exp() as u64
    }

    /// A file mapped the way the loader maps a library: read-only, code, a guard,
    /// read-only, writable.
    fn file(&mut self, inode: u64, path: u32, scale: u64) {
        const R: u8 = Perms::READ;
        let layout = [
            (self.size(4 << 10, 256 << 10), R),
            (self.size(16 << 10, scale << 20), R | Perms::EXEC),
            (self.size(4 << 10, 2 << 20), 0),
            (self.size(4 << 10, 1 << 20), R),
            (self.size(4 << 10, 64 << 10), R | Perms::WRITE),
        ];
        for (len, perms) in layout {
            self.region(len, perms, inode, path);
        }
    }
}

/// A synthetic memory map; `weight` scales how much a process maps (1 for a daemon, more
/// for a browser or an editor).
fn map(pid: u32, weight: u64, extras: Extras) -> Vec<Region> {
    const RW: u8 = Perms::READ | Perms::WRITE;
    let mut m = MapBuilder {
        regions: Vec::new(),
        next: 0x5555_0000_0000,
        seed: hash(u64::from(pid)),
    };
    m.file(1, EXE, 2 * weight);
    let heap = m.size(132 << 10, weight << 24);
    m.region(heap, RW, 0, HEAP);
    m.next = 0x7f00_0000_0000;
    for _ in 0..m.size(2, 8 * weight) {
        let len = m.size(4 << 10, weight << 26);
        m.region(len, RW, 0, 0);
    }
    // Thread stacks, each under its guard page.
    for _ in 0..m.size(1, 4 * weight) {
        m.region(4096, 0, 0, 0);
        m.region(8 << 20, RW, 0, 0);
    }
    if weight > 4 {
        // A runtime's address-space cage.
        m.region(16 << 30, 0, 0, 0);
    }
    let libraries = u32::try_from(m.size(4, 6 * weight)).map_or(LIBRARIES, |n| n.min(LIBRARIES));
    for i in 0..libraries {
        m.file(100 + u64::from(i), FIRST_LIBRARY + i, weight.min(8));
    }
    if extras.jit {
        let len = m.size(1 << 20, 16 << 20);
        m.region(len, RW | Perms::EXEC, 0, 0);
    }
    if extras.shared {
        let len = m.size(2 << 20, 32 << 20);
        m.region(len, RW | Perms::SHARED, 77, SHM);
        // A compositor buffer: shared, and named deleted by the kernel as every memfd is.
        let len = m.size(1 << 20, 8 << 20);
        m.region(len, RW | Perms::SHARED, 78, MEMFD);
    }
    if extras.deleted {
        m.file(300, DELETED_LIBRARY, 2);
    }
    let locale = m.size(1 << 20, 4 << 20);
    m.region(locale, Perms::READ, 99, LOCALE);
    m.region(132 << 10, RW, 0, STACK);
    m.region(16 << 10, Perms::READ, 0, VVAR);
    m.region(8 << 10, Perms::READ | Perms::EXEC, 0, VDSO);
    m.regions
}

/// How much a demo process maps, by name.
fn weight(name: &str) -> u64 {
    match name.split('/').next().unwrap_or(name) {
        "chrome" | "code" => 6,
        "plasmashell" | "kwin_wayland" | "Xwayland" => 8,
        "node" | "cargo" => 3,
        _ => 1,
    }
}

/// What the collector would report for a demo process with this map.
fn record(node: &Node, session: bool, regions: Option<Vec<Region>>) -> ProcessRecord {
    let h = hash(u64::from(node.id.pid) ^ 0x5eed);
    let resident: u64 = regions
        .iter()
        .flatten()
        .filter(|r| r.perms.read())
        .map(|r| r.len() / 4)
        .sum();
    let program = node.name.split('/').next().unwrap_or(&node.name);
    let uid = if session { SESSION_UID } else { 0 };
    ProcessRecord {
        info: ProcessInfo {
            id: node.id,
            parent: node.parent,
            name: node.name.clone(),
            cmdline: regions
                .as_ref()
                .map(|_| {
                    vec![
                        format!("/usr/bin/{program}"),
                        format!("--instance={}", node.id.pid),
                    ]
                })
                .unwrap_or_default(),
            uid,
            euid: uid,
        },
        stats: ProcessStats {
            state: if h.is_multiple_of(7) { b'R' } else { b'S' },
            threads: 1 + u32::try_from(h % 24).unwrap_or(0),
            rss_bytes: resident & !4095,
            minor_faults: h % 200_000,
            major_faults: (h >> 20) % 300,
        },
        maps: regions.map_or(MapState::Empty, |r| MapState::Regions(Regions(r))),
    }
}

/// Synthetic relations among the demo's processes, shaped like a desktop's: buses to the
/// message brokers, the compositor's clients, audio, a browser's children and shells' pipes.
pub(crate) fn relations(nodes: &[Node]) -> Vec<Relation> {
    let named = |name: &str| -> Vec<ProcessId> {
        nodes
            .iter()
            .filter(|n| n.name == name)
            .map(|n| n.id)
            .collect()
    };
    let first = |name: &str| named(name).first().copied();
    let children = |parent: ProcessId| {
        nodes
            .iter()
            .filter(move |n| n.parent == Some(parent))
            .map(|n| n.id)
    };
    let mut out = Vec::new();
    let mut link = |a: Option<ProcessId>, b: Option<ProcessId>, kind: Kind| {
        if let (Some(a), Some(b)) = (a, b) {
            out.push(Relation {
                a,
                b,
                kind,
                candidate: false,
            });
        }
    };
    let init = first("systemd");
    let brokers = named("dbus-broker");
    if let (Some(init), Some(&system_bus)) = (init, brokers.first()) {
        for service in children(init).filter(|&s| s != system_bus).take(10) {
            link(Some(system_bus), Some(service), Kind::Unix);
        }
    }
    let journald = first("systemd-journald");
    for name in [
        "NetworkManager",
        "sshd",
        "polkitd",
        "udisksd",
        "containerd",
        "sddm",
    ] {
        link(journald, first(name), Kind::Unix);
    }
    let user = named("systemd").get(1).copied();
    if let (Some(user), Some(&session_bus)) = (user, brokers.get(1)) {
        for service in children(user).filter(|&s| s != session_bus) {
            link(Some(session_bus), Some(service), Kind::Unix);
        }
    }
    let kwin = first("kwin_wayland");
    for name in ["Xwayland", "plasmashell", "chrome", "code"] {
        link(kwin, first(name), Kind::Unix);
        link(kwin, first(name), Kind::Shared);
    }
    for konsole in named("konsole") {
        link(kwin, Some(konsole), Kind::Unix);
        for zsh in children(konsole) {
            link(Some(konsole), Some(zsh), Kind::Pipe);
            // Made-up directions until the collector reports them: a shell feeds some of
            // its tools and reads from the others.
            for (i, tool) in children(zsh).enumerate() {
                if i % 2 == 0 {
                    link(Some(zsh), Some(tool), Kind::Pipe);
                } else {
                    link(Some(tool), Some(zsh), Kind::Pipe);
                }
            }
        }
    }
    let pipewire = first("pipewire");
    for name in ["wireplumber", "chrome", "kwin_wayland", "plasmashell"] {
        link(pipewire, first(name), Kind::Unix);
    }
    link(pipewire, first("chrome"), Kind::Shared);
    if let Some(chrome) = first("chrome") {
        for child in children(chrome).step_by(5) {
            link(Some(chrome), Some(child), Kind::Unix);
        }
        link(Some(chrome), first("NetworkManager"), Kind::Inet);
    }
    if let Some(code) = first("code") {
        for child in children(code).step_by(6) {
            link(Some(code), Some(child), Kind::Pipe);
        }
    }
    for cargo in named("cargo") {
        link(Some(cargo), first("containerd"), Kind::Inet);
    }
    link(first("sshd"), first("NetworkManager"), Kind::Inet);
    link(first("avahi-daemon"), first("NetworkManager"), Kind::Inet);
    // A UDP pair the collector would infer rather than confirm (ADR-200).
    if let Some(last) = out.last_mut() {
        last.candidate = true;
    }
    out
}

/// A listening port.
fn port(proto: PortProto, port: u16, scope: PortScope) -> Port {
    Port { proto, port, scope }
}

/// Synthetic ends shaped like a desktop's, so every terminal class shows: servers listening,
/// peers out of sight, sockets in a container's unread namespace, and connections off the
/// host; and every state of reading descriptors.
#[allow(clippy::too_many_lines)] // a table of synthetic ends, one entry per process
pub(crate) fn ends(nodes: &[Node]) -> Vec<(ProcessId, Ends)> {
    use PortProto::{Tcp, Tcp6, Udp, Udp6};
    use PortScope::{Any, Loopback};
    let nth = |name: &str, k: usize| nodes.iter().filter(|n| n.name == name).nth(k).map(|n| n.id);
    let first = |name: &str| nth(name, 0);
    let listening = |unix, inet| Listening { unix, inet };
    let unpaired = |unix, pipe, inet| Unpaired { unix, pipe, inet };
    let mut out = vec![
        (
            first("sshd"),
            Ends {
                listening: listening(0, 2),
                ports: vec![port(Tcp, 22, Any), port(Tcp6, 22, Any)],
                ..Ends::default()
            },
        ),
        (
            first("NetworkManager"),
            Ends {
                listening: listening(1, 0),
                unpaired: unpaired(2, 0, 1),
                off_host: 3,
                ..Ends::default()
            },
        ),
        (
            // A resolver's client port in the ephemeral range is never named on a label.
            first("avahi-daemon"),
            Ends {
                listening: listening(0, 3),
                ports: vec![
                    port(Udp, 5353, Any),
                    port(Udp, 45_811, Any),
                    port(Udp6, 5353, Any),
                ],
                ..Ends::default()
            },
        ),
        (
            first("containerd"),
            Ends {
                listening: listening(2, 0),
                unplaced: 6,
                tables_cut: true,
                ..Ends::default()
            },
        ),
        (
            first("kwin_wayland"),
            Ends {
                listening: listening(3, 0),
                unpaired: unpaired(5, 0, 0),
                ..Ends::default()
            },
        ),
        (
            // The second shell's terminal and shell, whose pids the guide's shots use.
            nth("konsole", 1),
            Ends {
                unpaired: unpaired(0, 2, 0),
                ..Ends::default()
            },
        ),
        (
            nth("zsh", 1),
            Ends {
                unpaired: unpaired(0, 1, 0),
                ..Ends::default()
            },
        ),
        (
            first("code"),
            Ends {
                listening: listening(0, 6),
                ports: vec![
                    port(Tcp, 3000, Loopback),
                    port(Tcp, 5173, Loopback),
                    port(Tcp, 8080, Any),
                    port(Tcp6, 9229, Loopback),
                ],
                ports_left: 2,
                unpaired: unpaired(0, 1, 2),
                unplaced: 3,
                off_host: 12,
                relations_left: 4,
                fds: FdState::Cut,
                ..Ends::default()
            },
        ),
        (
            first("chrome"),
            Ends {
                unpaired: unpaired(1, 0, 0),
                off_host: 37,
                ..Ends::default()
            },
        ),
        (first("chrome/3"), Ends::not_yet_read()),
        (
            first("baloo_file"),
            Ends {
                fds: FdState::Unreadable,
                ..Ends::default()
            },
        ),
    ]
    .into_iter()
    .filter_map(|(id, ends)| Some((id?, ends)))
    .collect::<Vec<_>>();
    out.sort_unstable_by_key(|(id, _)| *id);
    out
}

/// Sends one reset holding the whole demo machine, then answers selections on `commands`
/// with details into `slot` until every sender of `commands` is gone.
pub fn feed(tx: &Sender<FeedEvent>, slot: DetailsSlot, commands: Receiver<LinkCommand>) {
    let nodes = machine();
    let placement = Placement::full(&nodes);
    let kthreadd = nodes.iter().find(|n| n.name == "kthreadd").map(|n| n.id);
    // The session's processes are the ones added after its user manager.
    let session = nodes
        .iter()
        .filter(|n| n.name == "systemd")
        .map(|n| n.id.pid)
        .max()
        .unwrap_or(u32::MAX);
    let maps: Vec<Option<Vec<Region>>> = nodes
        .iter()
        .map(|n| {
            let kernel = Some(n.id) == kthreadd || n.parent == kthreadd;
            (!kernel).then(|| map(n.id.pid, weight(&n.name), extras(&n.name)))
        })
        .collect();
    let cards: Vec<Vec<Card>> = maps
        .iter()
        .map(|m| m.as_ref().map_or_else(Vec::new, |m| cards::cards(m, path)))
        .collect();
    let towers: Vec<&[Card]> = cards.iter().map(Vec::as_slice).collect();
    // The demo always maps some processes, so it always has a reference.
    let reference = cards::calibrate(&towers).unwrap_or(1.0);
    let families = procscape_layout::families(&nodes);
    let shades = palette::family_shades(&families);
    let towers = nodes
        .iter()
        .zip(cards)
        .filter_map(|(n, cards)| {
            let (_, stacked) = Layout::new(cards, reference);
            Some(TowerSpec {
                id: n.id,
                name: n.name.clone(),
                category: n.category,
                cards: stacked.cards,
                stack: stacked.stack,
                at: placement.spot(n.id)?,
                shade: shades.get(&n.id).copied().unwrap_or(0.0),
            })
        })
        .collect();
    let _ = tx.send(FeedEvent::Reset(towers));
    let _ = tx.send(FeedEvent::Floors(placement.upper_floors()));
    let _ = tx.send(FeedEvent::Families(families));
    let relations = relations(&nodes);
    let ends = ends(&nodes);
    let _ = tx.send(FeedEvent::Relations(relations.clone()));
    let _ = tx.send(FeedEvent::Ends(ends.clone()));
    let ends: HashMap<ProcessId, Ends> = ends.into_iter().collect();

    let records: HashMap<ProcessId, ProcessRecord> = nodes
        .iter()
        .zip(maps)
        .map(|(n, m)| (n.id, record(n, n.id.pid >= session, m)))
        .collect();
    let users = HashMap::from([(0, "root".to_owned()), (SESSION_UID, "demo".to_owned())]);
    let answering = thread::Builder::new()
        .name("demo-details".into())
        .spawn(move || {
            for command in commands {
                if let LinkCommand::Select(id) = command {
                    slot.publish(id.and_then(|id| records.get(&id)).map(|r| {
                        let id = r.info.id;
                        let mut details = Details::new(r, path, &users);
                        details.sockets = Sockets::new(
                            ends.get(&id).cloned().unwrap_or_default(),
                            relations
                                .iter()
                                .filter(|b| b.a == id || b.b == id)
                                .map(|b| (b.kind, 1, b.candidate)),
                        );
                        details
                    }));
                }
            }
        });
    if let Err(e) = answering {
        error!("cannot start the demo's details: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::details::Memory;
    use std::{
        sync::mpsc,
        time::{Duration, Instant},
    };

    /// Waits up to a second for the demo to publish details meeting `done`.
    fn published(slot: &DetailsSlot, done: impl Fn(&Option<Details>) -> bool) -> Option<Details> {
        let until = Instant::now() + Duration::from_secs(1);
        loop {
            let details = slot.lock().clone();
            if done(&details) || Instant::now() > until {
                return details;
            }
            thread::yield_now();
        }
    }

    #[test]
    fn should_give_every_terminal_class_and_descriptor_state_a_demo_process() {
        use crate::terminals::{Class, terminals};
        let nodes = machine();
        let ends = ends(&nodes);
        let classes: std::collections::BTreeSet<Class> = ends
            .iter()
            .flat_map(|(_, e)| terminals(e))
            .map(|t| t.class)
            .collect();
        assert_eq!(classes.into_iter().collect::<Vec<_>>(), Class::ALL);
        let states: Vec<FdState> = [
            FdState::Read,
            FdState::Cut,
            FdState::Unreadable,
            FdState::NotYetRead,
        ]
        .into_iter()
        .filter(|s| ends.iter().any(|(_, e)| e.fds == *s))
        .collect();
        assert_eq!(states.len(), 4, "{states:?}");
        assert!(ends.iter().any(|(_, e)| e.off_host > 0 && !e.tables_cut));
        assert!(ends.iter().any(|(_, e)| e.tables_cut));
        assert!(ends.iter().any(|(_, e)| e.relations_left > 0));
        assert_eq!(
            relations(&nodes).iter().filter(|r| r.candidate).count(),
            1,
            "one inferred relation"
        );
    }

    #[test]
    fn should_answer_selections_with_details() {
        let (feed_tx, _feed_rx) = mpsc::channel();
        let (commands, commands_rx) = mpsc::channel();
        let slot = DetailsSlot::default();
        feed(&feed_tx, slot.clone(), commands_rx);
        let id = |pid| ProcessId {
            pid,
            start_ticks: u64::from(pid),
        };
        let nodes = machine();
        let kwin = nodes.iter().find(|n| n.name == "kwin_wayland").unwrap().id;
        let kworker = nodes.iter().find(|n| n.name == "kworker/0").unwrap().id;

        commands.send(LinkCommand::Select(Some(kwin))).unwrap();
        let d = published(&slot, Option::is_some).expect("details for kwin_wayland");
        assert_eq!((d.id, d.user.as_str()), (kwin, "demo (1000)"));
        assert!(matches!(d.memory, Memory::Mapped(_)));
        assert_eq!(
            (d.sockets.ends.listening.unix, d.sockets.ends.unpaired.unix),
            (3, 5),
            "its synthetic ends"
        );
        let kinds: Vec<Kind> = d.sockets.buses.iter().map(|b| b.kind).collect();
        assert_eq!(kinds, [Kind::Unix, Kind::Shared], "its buses by kind");

        commands.send(LinkCommand::Select(Some(kworker))).unwrap();
        let d = published(&slot, |d| d.as_ref().is_some_and(|d| d.id == kworker)).unwrap();
        assert_eq!((d.user.as_str(), d.memory), ("root (0)", Memory::None));

        commands
            .send(LinkCommand::Select(Some(id(999_999))))
            .unwrap();
        assert_eq!(published(&slot, Option::is_none), None, "no such process");

        // With its last sender gone the thread ends, dropping its hold on the slot.
        drop(commands);
        let until = Instant::now() + Duration::from_secs(1);
        while slot.holders() > 1 && Instant::now() < until {
            thread::yield_now();
        }
        assert_eq!(slot.holders(), 1, "the responder thread has exited");
    }
}
