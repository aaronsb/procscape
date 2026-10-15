//! The details panel (SPEC §15): what is known about the selected process.
//!
//! [`Details`] is plain data, built on the link thread (or the demo's) from the mirrored
//! record of the one selected process and rewritten in a shared slot after each frame it
//! applies; the main thread only draws it. Until the slot holds the selected process, the
//! panel says it is reading, or that the collector is unavailable.
//!
//! The memory section shows the totals by role as one stacked bar with a legend. Each role's
//! figure is its virtual size; in the bar a guard region counts as one page, as it does in the
//! tower (SPEC §7), so a multi-gigabyte cage reads as present without hiding the rest.
//!
//! The sockets section (ADR-303 decision 9) shows the process's buses by kind, inferred ones
//! named, its terminals by class with their counts by kind, its off-host connections, its
//! listening ports with their scope, and how far the collector got: whether its descriptors
//! were read, cut, unreadable or not yet read, relations the collector's caps left out, and
//! whether its namespace's tables were cut.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, egui};
use procscape_protocol::{
    Ends, FdState, MapState, PathId, PortScope, ProcessId, ProcessRecord,
    classify::{Role, classify},
};

use crate::{
    cards::{GUARD_BYTES, Mark},
    faceted::Pattern,
    legend,
    link::{Link, LinkCommand, LinkStatus},
    palette,
    routes::Kind,
    select::{SelectRequest, Selected},
    terminals::Class,
};

/// Width of the panel's contents, in points.
const PANEL_WIDTH: f32 = 300.0;
/// Height of the role bar, in points.
const BAR_HEIGHT: f32 = 14.0;
/// Tallest the command line grows before it scrolls, in points.
const CMDLINE_HEIGHT: f32 = 72.0;
/// Tallest the listening ports grow before they scroll, in points.
const PORTS_HEIGHT: f32 = 96.0;

/// The shared slot holding the selected process's details: written by the link thread (or
/// the demo's), read by the panel.
#[derive(Clone, Debug, Default)]
pub struct DetailsSlot(Arc<Mutex<Option<Details>>>);

impl DetailsSlot {
    /// Replaces the details the panel shows.
    pub fn publish(&self, details: Option<Details>) {
        *self.lock() = details;
    }

    /// How many handles share the slot.
    #[cfg(test)]
    pub fn holders(&self) -> usize {
        Arc::strong_count(&self.0)
    }

    /// The slot's contents. A writer that panicked leaves a whole value or none, so a
    /// poisoned lock is read as it stands.
    pub fn lock(&self) -> MutexGuard<'_, Option<Details>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The details in `slot` if they are `id`'s; a slot still holding an earlier selection, or a
/// process that has since exited, shows nothing.
fn shown(slot: Option<&Details>, id: ProcessId) -> Option<&Details> {
    slot.filter(|d| d.id == id)
}

/// What the panel shows about one process.
#[derive(Clone, Debug, PartialEq)]
pub struct Details {
    /// The process.
    pub id: ProcessId,
    /// Its parent's PID.
    pub parent: Option<u32>,
    /// Its `comm` name.
    pub name: String,
    /// Its arguments joined by spaces; empty for kernel threads.
    pub cmdline: String,
    /// Its real user, named where `/etc/passwd` names it.
    pub user: String,
    /// Its effective user, when it differs from the real one.
    pub effective_user: Option<String>,
    /// `stat` state letter.
    pub state: u8,
    /// Thread count.
    pub threads: u32,
    /// Resident set size.
    pub rss_bytes: u64,
    /// Minor page faults since start.
    pub minor_faults: u64,
    /// Major page faults since start.
    pub major_faults: u64,
    /// Its memory map, summarized.
    pub memory: Memory,
    /// Its sockets and buses.
    pub sockets: Sockets,
}

/// A process's sockets as the panel shows them: its ends, and its buses by kind.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sockets {
    /// Its sockets that form no bus, and how far the collector read them.
    pub ends: Ends,
    /// Its buses, one entry per kind present, in tray order.
    pub buses: Vec<BusCount>,
}

/// A process's buses of one kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BusCount {
    /// The kind.
    pub kind: Kind,
    /// Buses: one per other process.
    pub count: u32,
    /// Kernel objects they stand for.
    pub objects: u64,
    /// Buses inferred rather than confirmed.
    pub inferred: u32,
}

impl Sockets {
    /// The section for a process with these ends and relations, each relation given by its
    /// kind, how many objects it stands for, and whether it was inferred.
    pub fn new(ends: Ends, relations: impl IntoIterator<Item = (Kind, u32, bool)>) -> Self {
        let mut by_kind = [(0_u32, 0_u64, 0_u32); Kind::ALL.len()];
        for (kind, objects, inferred) in relations {
            let Some(i) = Kind::ALL.iter().position(|&k| k == kind) else {
                continue;
            };
            let slot = &mut by_kind[i];
            slot.0 += 1;
            slot.1 += u64::from(objects);
            slot.2 += u32::from(inferred);
        }
        let buses = Kind::ALL
            .iter()
            .zip(by_kind)
            .filter(|(_, (n, _, _))| *n > 0)
            .map(|(&kind, (count, objects, inferred))| BusCount {
                kind,
                count,
                objects,
                inferred,
            })
            .collect();
        Self { ends, buses }
    }
}

/// A process's map as the panel summarizes it.
#[derive(Clone, Debug, PartialEq)]
pub enum Memory {
    /// No map: a kernel thread.
    None,
    /// The collector could not read it, for this reason.
    Unreadable(String),
    /// Totals by role.
    Mapped(Usage),
}

/// Totals by role over a map, and by mark.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Usage {
    /// The roles present, in [`Role::ALL`] order.
    pub roles: Vec<RoleUsage>,
    /// The marks present, in [`Mark::ALL`] order.
    pub marks: Vec<MarkUsage>,
    /// Regions in the map.
    pub regions: usize,
    /// Virtual size of the whole map.
    pub bytes: u64,
}

/// One role's share of a map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoleUsage {
    /// The role.
    pub role: Role,
    /// Its virtual size.
    pub bytes: u64,
    /// Its regions.
    pub regions: u32,
}

/// Memory carrying one mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MarkUsage {
    /// The mark.
    pub mark: Mark,
    /// Its virtual size.
    pub bytes: u64,
    /// Its regions.
    pub regions: u32,
}

impl RoleUsage {
    /// Its weight in the bar: guard regions count one page each.
    fn bar_bytes(self) -> u64 {
        if self.role == Role::Guard {
            u64::from(self.regions) * GUARD_BYTES
        } else {
            self.bytes
        }
    }
}

impl Details {
    /// The details of `record`, with paths resolved by `path` and user names from `users`.
    pub fn new<'a>(
        record: &ProcessRecord,
        path: impl Fn(PathId) -> &'a str,
        users: &HashMap<u32, String>,
    ) -> Self {
        let (info, stats) = (&record.info, &record.stats);
        Self {
            id: info.id,
            parent: info.parent.map(|p| p.pid),
            name: info.name.clone(),
            cmdline: info.cmdline.join(" "),
            user: user(info.uid, users),
            effective_user: (info.euid != info.uid).then(|| user(info.euid, users)),
            state: stats.state,
            threads: stats.threads,
            rss_bytes: stats.rss_bytes,
            minor_faults: stats.minor_faults,
            major_faults: stats.major_faults,
            memory: match &record.maps {
                MapState::Empty => Memory::None,
                MapState::Unreadable(reason) => Memory::Unreadable(reason.clone()),
                MapState::Regions(regions) => Memory::Mapped(usage(&regions.0, path)),
            },
            sockets: Sockets::default(),
        }
    }
}

/// Totals by role over `regions`.
fn usage<'a>(regions: &[procscape_protocol::Region], path: impl Fn(PathId) -> &'a str) -> Usage {
    let mut totals = [(0_u64, 0_u32); Role::ALL.len()];
    let mut marked = [(0_u64, 0_u32); Mark::ALL.len()];
    for region in regions {
        let class = classify(region.perms, path(region.path), region.len());
        let slot = &mut totals[class.role.index()];
        slot.0 += region.len();
        slot.1 += 1;
        let mark = Mark::of(region.perms, class);
        if let Some(i) = Mark::ALL.iter().position(|&m| m == mark) {
            marked[i].0 += region.len();
            marked[i].1 += 1;
        }
    }
    Usage {
        roles: Role::ALL
            .iter()
            .zip(totals)
            .filter(|(_, (_, n))| *n > 0)
            .map(|(&role, (bytes, regions))| RoleUsage {
                role,
                bytes,
                regions,
            })
            .collect(),
        marks: Mark::ALL
            .iter()
            .zip(marked)
            .filter(|(_, (_, n))| *n > 0)
            .map(|(&mark, (bytes, regions))| MarkUsage {
                mark,
                bytes,
                regions,
            })
            .collect(),
        regions: regions.len(),
        bytes: regions.iter().map(procscape_protocol::Region::len).sum(),
    }
}

/// A user id with its name, where `users` has one.
fn user(uid: u32, users: &HashMap<u32, String>) -> String {
    users
        .get(&uid)
        .map_or_else(|| uid.to_string(), |name| format!("{name} ({uid})"))
}

/// User names by id from the text of `/etc/passwd`; malformed lines are skipped. Where two
/// names share an id the first wins, as it does for `getpwuid`.
fn parse_passwd(text: &str) -> HashMap<u32, String> {
    let mut users = HashMap::new();
    for line in text.lines() {
        let mut fields = line.split(':');
        let Some(name) = fields.next().filter(|n| !n.is_empty()) else {
            continue;
        };
        if let Some(uid) = fields.nth(1).and_then(|f| f.parse().ok()) {
            users.entry(uid).or_insert_with(|| name.to_owned());
        }
    }
    users
}

/// User names by id, read once from `/etc/passwd`; empty when it cannot be read, and ids
/// then show as numbers.
pub fn users() -> HashMap<u32, String> {
    std::fs::read_to_string("/etc/passwd")
        .map(|text| parse_passwd(&text))
        .unwrap_or_default()
}

/// A size in binary units: `512 B`, `4.0 KiB`, `1.5 MiB`.
fn binary(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["KiB", "MiB", "GiB", "TiB", "PiB", "EiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    #[allow(clippy::cast_precision_loss)]
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    // Step up before rounding to one decimal could print 1024.0.
    while value >= 1023.95 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// A region count: `1 region`, `3 regions`.
fn regions(n: usize) -> String {
    if n == 1 {
        "1 region".to_owned()
    } else {
        format!("{n} regions")
    }
}

/// A `stat` state letter with its meaning.
fn state(code: u8) -> String {
    let meaning = match code {
        b'R' => "running",
        b'S' => "sleeping",
        b'D' => "waiting on I/O",
        b'Z' => "zombie",
        b'T' => "stopped",
        b't' => "traced",
        b'X' => "dead",
        b'I' => "idle",
        b'P' => "parked",
        _ => "unknown",
    };
    format!("{} ({meaning})", char::from(code))
}

/// Draws the panel for the selected process.
pub struct DetailsPlugin;

impl Plugin for DetailsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, follow.run_if(resource_changed::<Selected>))
            .add_systems(EguiPrimaryContextPass, panel);
    }
}

/// Tells the link which process the panel shows.
fn follow(selected: Res<Selected>, link: Res<Link>) {
    let _ = link
        .commands
        .send(LinkCommand::Select(selected.0.map(|s| s.id)));
}

fn panel(
    mut contexts: EguiContexts,
    selected: Res<Selected>,
    link: Res<Link>,
    names: Query<&Name>,
    mut requests: MessageWriter<SelectRequest>,
) -> Result {
    let Some(selection) = selected.0 else {
        return Ok(());
    };
    let ctx = contexts.ctx_mut()?;
    // The status lock is taken and released before the slot's, so the panel never holds both.
    let unavailable = match &*link.status.lock().unwrap_or_else(PoisonError::into_inner) {
        LinkStatus::Down(reason) => Some(format!("Collector unavailable: {reason}")),
        _ => None,
    };
    let slot = link.details.lock();
    let details = shown(slot.as_ref(), selection.id);
    let name = names.get(selection.root).map_or("", Name::as_str);
    let mut open = true;
    egui::Window::new(format!("{name} · {}", selection.id.pid))
        .id(egui::Id::new("details"))
        .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-12.0, 12.0))
        .resizable(false)
        .collapsible(false)
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_width(PANEL_WIDTH);
            match details {
                Some(details) => facts(ui, details),
                None => {
                    ui.weak(unavailable.as_deref().unwrap_or("Reading…"));
                }
            }
        });
    if !open {
        requests.write(SelectRequest::Clear);
    }
    Ok(())
}

/// The process facts, its command line and its memory.
fn facts(ui: &mut egui::Ui, d: &Details) {
    egui::Grid::new("facts").num_columns(2).show(ui, |ui| {
        let mut row = |label: &str, value: String| {
            ui.weak(label);
            ui.label(value);
            ui.end_row();
        };
        row("PID", d.id.pid.to_string());
        row(
            "Parent",
            d.parent.map_or_else(|| "none".into(), |p| p.to_string()),
        );
        row("User", d.user.clone());
        if let Some(effective) = &d.effective_user {
            row("Effective user", effective.clone());
        }
        row("State", state(d.state));
        row("Threads", d.threads.to_string());
        row("Resident", binary(d.rss_bytes));
        row(
            "Page faults",
            format!("{} minor · {} major", d.minor_faults, d.major_faults),
        );
    });
    ui.add_space(6.0);
    ui.weak("Command line");
    if d.cmdline.is_empty() {
        ui.label(format!("[{}]", d.name));
    } else {
        egui::ScrollArea::vertical()
            .max_height(CMDLINE_HEIGHT)
            .show(ui, |ui| {
                ui.add(egui::Label::new(egui::RichText::new(&d.cmdline).monospace()).wrap());
            });
    }
    ui.add_space(6.0);
    ui.strong("Memory");
    match &d.memory {
        Memory::None => {
            ui.weak("No memory map: a kernel thread.");
        }
        Memory::Unreadable(reason) => {
            ui.weak(format!("Map unreadable: {reason}"));
        }
        Memory::Mapped(usage) => memory(ui, usage),
    }
    ui.add_space(6.0);
    ui.strong("Sockets");
    sockets(ui, &d.sockets);
}

/// How far the collector read a process's descriptors, in words.
fn descriptors(state: FdState) -> &'static str {
    match state {
        FdState::Read => "Descriptors read in the last scan.",
        FdState::Cut => "Descriptors cut at the collector's limit: counts may be short.",
        FdState::Unreadable => "Descriptors unreadable: none of its sockets are known.",
        FdState::NotYetRead => "Descriptors not yet read: it started after the last scan.",
    }
}

/// Where a listening port listens, in words.
fn scope(scope: PortScope) -> &'static str {
    match scope {
        PortScope::Loopback => "local",
        PortScope::Any => "any address",
        PortScope::Specific => "a specific address",
    }
}

/// `n` of a noun, in the singular for one.
fn counted(n: u64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// A class's counts by kind, as `2 unix · 1 inet`.
fn by_kind(pairs: &[(&str, u32)]) -> String {
    pairs
        .iter()
        .filter(|(_, n)| *n > 0)
        .map(|(name, n)| format!("{n} {name}"))
        .collect::<Vec<_>>()
        .join(" · ")
}

/// Each terminal class present: its count and its counts by kind.
fn classes(e: &Ends) -> Vec<(Class, u32, String)> {
    let u = &e.unpaired;
    [
        (
            Class::Listening,
            e.listening.unix.saturating_add(e.listening.inet),
            by_kind(&[("unix", e.listening.unix), ("inet", e.listening.inet)]),
        ),
        (
            Class::Unpaired,
            u.unix.saturating_add(u.pipe).saturating_add(u.inet),
            by_kind(&[("unix", u.unix), ("pipe", u.pipe), ("inet", u.inet)]),
        ),
        (Class::Unplaced, e.unplaced, String::new()),
    ]
    .into_iter()
    .filter(|(_, n, _)| *n > 0)
    .collect()
}

/// What the section says about a process's sockets beyond its rows, in order.
fn notes(e: &Ends) -> Vec<String> {
    let mut out = vec![descriptors(e.fds).to_owned()];
    if e.unpaired
        .unix
        .saturating_add(e.unpaired.pipe)
        .saturating_add(e.unpaired.inet)
        > 0
    {
        out.push("Peer unseen: unreadable, concealed, or in another namespace.".to_owned());
    }
    if e.unplaced > 0 {
        out.push(
            "Unplaced: its network namespace, or that namespace's tables, could not be read."
                .to_owned(),
        );
    }
    if e.tables_cut {
        out.push(
            "Its namespace's TCP and UDP tables were cut: network counts may be short.".to_owned(),
        );
    }
    if e.relations_left > 0 {
        out.push(format!(
            "{} left out by the collector's caps.",
            counted(u64::from(e.relations_left), "relation", "relations")
        ));
    }
    out
}

/// Buses by kind, terminals by class, off-host connections, listening ports and how far the
/// collector got.
fn sockets(ui: &mut egui::Ui, s: &Sockets) {
    let e = &s.ends;
    egui::Grid::new("sockets").num_columns(3).show(ui, |ui| {
        for b in &s.buses {
            legend::bus_row(ui, b.kind);
            ui.label(counted(u64::from(b.count), "bus", "buses"));
            let objects = counted(b.objects, "object", "objects");
            if b.inferred > 0 {
                ui.weak(format!("{objects} · {} inferred", b.inferred));
            } else {
                ui.weak(objects);
            }
            ui.end_row();
        }
        for (class, count, kinds) in classes(e) {
            legend::terminal_row(ui, class);
            ui.label(count.to_string());
            ui.weak(kinds);
            ui.end_row();
        }
        if e.off_host > 0 {
            legend::off_host_row(ui, "off host");
            ui.label(e.off_host.to_string());
            ui.weak("to other machines");
            ui.end_row();
        }
    });
    for note in notes(e) {
        ui.weak(note);
    }
    if !e.ports.is_empty() || e.ports_left > 0 {
        ui.add_space(4.0);
        ui.weak("Listening ports");
        egui::ScrollArea::vertical()
            .id_salt("ports")
            .max_height(PORTS_HEIGHT)
            .show(ui, |ui| {
                egui::Grid::new("ports").num_columns(3).show(ui, |ui| {
                    for p in &e.ports {
                        ui.label(p.proto.label());
                        ui.label(p.port.to_string());
                        ui.weak(scope(p.scope));
                        ui.end_row();
                    }
                });
            });
        if e.ports_left > 0 {
            ui.weak(format!("and {} more", e.ports_left));
        }
    }
}

fn color(role: Role) -> egui::Color32 {
    let [r, g, b] = role.rgb();
    egui::Color32::from_rgb(r, g, b)
}

/// Totals by role: one stacked bar, then a row per role.
fn memory(ui: &mut egui::Ui, usage: &Usage) {
    ui.label(format!(
        "{} mapped in {}",
        binary(usage.bytes),
        regions(usage.regions)
    ));
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(PANEL_WIDTH, BAR_HEIGHT), egui::Sense::hover());
    let total: u64 = usage.roles.iter().map(|r| r.bar_bytes()).sum();
    let mut left = rect.left();
    for role in &usage.roles {
        #[allow(clippy::cast_precision_loss)]
        let width = rect.width() * (role.bar_bytes() as f32 / total.max(1) as f32);
        let piece = egui::Rect::from_min_max(
            egui::pos2(left, rect.top()),
            egui::pos2(left + width, rect.bottom()),
        );
        ui.painter().rect_filled(piece, 0.0, color(role.role));
        left += width;
    }
    ui.painter().rect_stroke(
        rect,
        0.0,
        egui::Stroke::new(1.0, egui::Color32::from_gray(90)),
        egui::StrokeKind::Inside,
    );
    egui::Grid::new("roles").num_columns(3).show(ui, |ui| {
        for role in &usage.roles {
            legend::row(ui, color(role.role), Pattern::Solid, role.role.label());
            ui.label(binary(role.bytes));
            ui.weak(regions(role.regions as usize));
            ui.end_row();
        }
        for mark in &usage.marks {
            let pattern = palette::mark_pattern(mark.mark);
            legend::row(ui, legend::MARK_GROUND, pattern, mark.mark.label());
            ui.label(binary(mark.bytes));
            ui.weak(regions(mark.regions as usize));
            ui.end_row();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use procscape_protocol::{Perms, ProcessInfo, ProcessStats, Region, Regions};

    fn region(start: u64, len: u64, perms: u8, path: u32) -> Region {
        Region {
            start,
            end: start + len,
            perms: Perms(perms),
            offset: 0,
            dev: 0,
            inode: 0,
            path: PathId(path),
        }
    }

    fn record(uid: u32, euid: u32, maps: MapState) -> ProcessRecord {
        ProcessRecord {
            info: ProcessInfo {
                id: ProcessId {
                    pid: 42,
                    start_ticks: 7,
                },
                parent: Some(ProcessId {
                    pid: 1,
                    start_ticks: 1,
                }),
                name: "demo".into(),
                cmdline: vec!["/usr/bin/demo".into(), "--flag".into()],
                uid,
                euid,
            },
            stats: ProcessStats {
                state: b'S',
                threads: 3,
                rss_bytes: 5 << 20,
                minor_faults: 10,
                major_faults: 1,
            },
            maps,
        }
    }

    #[test]
    fn should_total_each_role_and_weigh_guards_as_one_page_in_the_bar() {
        const RW: u8 = Perms::READ | Perms::WRITE;
        let paths = ["[heap]"];
        let path = |id: PathId| id.0.checked_sub(1).map_or("", |i| paths[i as usize]);
        let regions = vec![
            region(0x1000, 8 << 20, RW, 1),
            region(0x10_0000_0000, 16 << 30, 0, 0),
            region(0x20_0000_0000, 4096, 0, 0),
            region(0x30_0000_0000, 1 << 20, RW, 0),
        ];
        let users = HashMap::new();
        let d = Details::new(
            &record(0, 0, MapState::Regions(Regions(regions))),
            path,
            &users,
        );
        let Memory::Mapped(usage) = d.memory else {
            panic!("mapped: {:?}", d.memory);
        };
        let by = |role| usage.roles.iter().find(|r| r.role == role).copied();
        assert_eq!(
            by(Role::Guard),
            Some(RoleUsage {
                role: Role::Guard,
                bytes: (16 << 30) + 4096,
                regions: 2
            })
        );
        assert_eq!(by(Role::Guard).unwrap().bar_bytes(), 2 * 4096);
        assert_eq!(by(Role::Heap).map(|r| r.bytes), Some(8 << 20));
        assert_eq!(by(Role::Writable).map(|r| r.bytes), Some(1 << 20));
        assert_eq!(usage.regions, 4);
        assert_eq!(usage.bytes, (16 << 30) + 4096 + (8 << 20) + (1 << 20));
        let order: Vec<Role> = usage.roles.iter().map(|r| r.role).collect();
        assert_eq!(order, [Role::Guard, Role::Heap, Role::Writable]);
    }

    #[test]
    fn should_name_users_and_show_an_effective_user_only_when_it_differs() {
        let users =
            parse_passwd("root:x:0:0::/root:/bin/sh\naaron:x:1000:1000::/home/aaron:/bin/zsh\n");
        let same = Details::new(&record(1000, 1000, MapState::Empty), |_| "", &users);
        assert_eq!(same.user, "aaron (1000)");
        assert_eq!(same.effective_user, None);
        assert_eq!(same.memory, Memory::None);
        assert_eq!(same.cmdline, "/usr/bin/demo --flag");
        assert_eq!(same.parent, Some(1));
        let setuid = Details::new(&record(1000, 0, MapState::Empty), |_| "", &users);
        assert_eq!(setuid.effective_user.as_deref(), Some("root (0)"));
        let unknown = Details::new(&record(4242, 4242, MapState::Empty), |_| "", &users);
        assert_eq!(unknown.user, "4242");
    }

    #[test]
    fn should_skip_malformed_passwd_lines() {
        let users = parse_passwd(
            "good:x:5:5::/:/bin/sh\n:x:6:6::/:\nnouid:x:abc:1\nshort:x\n\nalias:x:5:5::/:\n",
        );
        assert_eq!(
            users,
            HashMap::from([(5, "good".to_owned())]),
            "the first name wins"
        );
    }

    #[test]
    fn should_write_sizes_in_binary_units() {
        assert_eq!(binary(0), "0 B");
        assert_eq!(binary(1023), "1023 B");
        assert_eq!(binary(1024), "1.0 KiB");
        assert_eq!(binary(1536 << 10), "1.5 MiB");
        assert_eq!(binary(16 << 30), "16.0 GiB");
        assert_eq!(binary((1 << 20) - 1), "1.0 MiB", "never 1024.0 KiB");
        assert_eq!(binary((1 << 30) - 1), "1.0 GiB");
        assert_eq!(binary(u64::MAX), "16.0 EiB");
    }

    #[test]
    fn should_count_regions_in_the_singular_and_plural() {
        assert_eq!(regions(0), "0 regions");
        assert_eq!(regions(1), "1 region");
        assert_eq!(regions(2), "2 regions");
    }

    #[test]
    fn should_spell_out_the_state() {
        assert_eq!(state(b'S'), "S (sleeping)");
        assert_eq!(state(b'D'), "D (waiting on I/O)");
        assert_eq!(state(b'?'), "? (unknown)");
    }

    #[test]
    fn should_tell_the_link_each_time_the_selection_changes() {
        use crate::{link::LinkStatus, select::Selection};
        use std::sync::mpsc;
        let (tx, rx) = mpsc::channel();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Selected>()
            .insert_resource(Link {
                status: Arc::new(Mutex::new(LinkStatus::Starting)),
                details: DetailsSlot::default(),
                commands: tx,
            })
            .add_message::<SelectRequest>()
            .add_plugins(DetailsPlugin);
        app.update();
        let pid = ProcessId {
            pid: 5,
            start_ticks: 5,
        };
        let root = app.world_mut().spawn_empty().id();
        app.world_mut().resource_mut::<Selected>().0 = Some(Selection { id: pid, root });
        app.update();
        app.update();
        let sent: Vec<LinkCommand> = rx.try_iter().collect();
        assert_eq!(
            sent,
            [LinkCommand::Select(None), LinkCommand::Select(Some(pid))],
            "once at start, once per change"
        );
    }

    #[test]
    fn should_show_only_the_selected_processs_details() {
        let d = Details::new(&record(0, 0, MapState::Empty), |_| "", &HashMap::new());
        let id = d.id;
        let reused = ProcessId {
            start_ticks: id.start_ticks + 1,
            ..id
        };
        let slot = Some(d);
        assert_eq!(shown(slot.as_ref(), id).map(|d| d.id), Some(id));
        assert!(
            shown(slot.as_ref(), reused).is_none(),
            "a recycled PID is another process"
        );
        assert!(shown(None, id).is_none());
    }

    #[test]
    fn should_tell_the_link_when_the_selected_tower_goes() {
        use crate::{
            link::LinkStatus,
            select::SelectPlugin,
            towers::{Extent, Tower},
        };
        use bevy::gizmos::GizmoAsset;
        use bevy_egui::input::EguiWantsInput;
        use procscape_layout::{Point, Spot};
        use std::sync::mpsc;
        let (tx, rx) = mpsc::channel();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, SelectPlugin, DetailsPlugin))
            .init_resource::<Assets<GizmoAsset>>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<EguiWantsInput>()
            .insert_resource(Link {
                status: Arc::new(Mutex::new(LinkStatus::Starting)),
                details: DetailsSlot::default(),
                commands: tx,
            });
        let id = ProcessId {
            pid: 9,
            start_ticks: 9,
        };
        let tower = Tower {
            id,
            at: Spot {
                at: Point { x: 0.0, y: 0.0 },
                floor: 0,
            },
            category: 0,
            width: 2.0,
            height: 8.0,
        };
        let root = app
            .world_mut()
            .spawn((
                tower,
                Extent::default(),
                Transform::default(),
                GlobalTransform::default(),
            ))
            .id();
        app.world_mut().write_message(SelectRequest::Pid(9));
        app.update();
        app.world_mut().despawn(root);
        app.update();
        app.update();
        let sent: Vec<LinkCommand> = rx.try_iter().collect();
        assert_eq!(
            sent.last(),
            Some(&LinkCommand::Select(None)),
            "the link stops reading a process whose tower is gone: {sent:?}"
        );
        assert!(sent.contains(&LinkCommand::Select(Some(id))));
    }

    #[test]
    fn should_keep_publishing_after_a_writer_panicked() {
        let slot = DetailsSlot::default();
        let writer = slot.clone();
        let _ = std::thread::spawn(move || {
            let _held = writer.lock();
            panic!("a writer panics holding the lock");
        })
        .join();
        let d = Details::new(&record(0, 0, MapState::Empty), |_| "", &HashMap::new());
        slot.publish(Some(d.clone()));
        assert_eq!(*slot.lock(), Some(d));
    }

    #[test]
    fn should_say_how_far_the_collector_read_a_processs_sockets() {
        use procscape_protocol::{Listening, Unpaired};
        let ends = Ends {
            listening: Listening { unix: 1, inet: 2 },
            unpaired: Unpaired {
                unix: 0,
                pipe: 3,
                inet: 1,
            },
            unplaced: 2,
            relations_left: 1,
            tables_cut: true,
            fds: FdState::Cut,
            ..Ends::default()
        };
        assert_eq!(
            classes(&ends),
            [
                (Class::Listening, 3, "1 unix · 2 inet".to_owned()),
                (Class::Unpaired, 4, "3 pipe · 1 inet".to_owned()),
                (Class::Unplaced, 2, String::new()),
            ]
        );
        assert_eq!(
            notes(&ends),
            [
                "Descriptors cut at the collector's limit: counts may be short.",
                "Peer unseen: unreadable, concealed, or in another namespace.",
                "Unplaced: its network namespace, or that namespace's tables, could not be read.",
                "Its namespace's TCP and UDP tables were cut: network counts may be short.",
                "1 relation left out by the collector's caps.",
            ]
        );
        assert_eq!(
            notes(&Ends::not_yet_read()),
            ["Descriptors not yet read: it started after the last scan."]
        );
        assert_eq!(
            notes(&Ends {
                fds: FdState::Unreadable,
                ..Ends::default()
            }),
            ["Descriptors unreadable: none of its sockets are known."]
        );
        assert_eq!(scope(PortScope::Loopback), "local");
        assert_eq!(scope(PortScope::Any), "any address");
    }

    #[test]
    fn should_count_a_processs_buses_by_kind_and_name_the_inferred() {
        let s = Sockets::new(
            Ends::default(),
            [
                (Kind::Inet, 1, true),
                (Kind::Unix, 2, false),
                (Kind::Inet, 3, false),
            ],
        );
        assert_eq!(
            s.buses,
            [
                BusCount {
                    kind: Kind::Unix,
                    count: 1,
                    objects: 2,
                    inferred: 0
                },
                BusCount {
                    kind: Kind::Inet,
                    count: 2,
                    objects: 4,
                    inferred: 1
                },
            ]
        );
    }

    #[test]
    fn should_total_each_mark() {
        const RW: u8 = Perms::READ | Perms::WRITE;
        let regions = vec![
            region(0x1000, 2 << 20, RW | Perms::EXEC, 0),
            region(0x10_0000_0000, 8 << 30, 0, 0),
            region(0x20_0000_0000, 1 << 20, RW, 0),
        ];
        let d = Details::new(
            &record(0, 0, MapState::Regions(Regions(regions))),
            |_| "",
            &HashMap::new(),
        );
        let Memory::Mapped(usage) = d.memory else {
            panic!("mapped");
        };
        assert_eq!(
            usage.marks,
            [
                MarkUsage {
                    mark: Mark::WriteExec,
                    bytes: 2 << 20,
                    regions: 1
                },
                MarkUsage {
                    mark: Mark::Cage,
                    bytes: 8 << 30,
                    regions: 1
                },
            ]
        );
    }
}
