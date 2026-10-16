//! The details panel (SPEC §15): what is known about the selected process, shown in its
//! inspector (ADR-309).
//!
//! [`Details`] is plain data, built on the link thread (or the demo's) from the mirrored
//! record of the one selected process and rewritten in a shared slot after each frame it
//! applies; the main thread only draws it, through [`contents`]. Until the slot holds the
//! selected process, the panel says it is reading, or that the collector is unavailable.
//!
//! The memory section shows the totals by role as one stacked bar with a legend. Each role's
//! figure is its virtual size; in the bar a guard region counts as one page, as it does in the
//! tower (SPEC §7), so a multi-gigabyte cage reads as present without hiding the rest.
//!
//! The sockets section is [`sockets`].

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use bevy::prelude::*;
use bevy_egui::egui;
use procscape_protocol::{
    MapState, PathId, ProcessId, ProcessRecord,
    classify::{Role, classify},
};

use crate::{
    cards::{GUARD_BYTES, Mark},
    faceted::Pattern,
    legend,
    link::{Link, LinkCommand, LinkStatus},
    palette,
    select::Selected,
    terminals::Class,
};

/// Width of the panel's contents, in points.
pub(crate) const PANEL_WIDTH: f32 = 300.0;
/// Height of the role bar, in points.
const BAR_HEIGHT: f32 = 14.0;
/// Tallest the command line grows before it scrolls, in points.
const CMDLINE_HEIGHT: f32 = 72.0;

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
    /// The CPU its main thread last ran on (ADR-305 §8).
    pub processor: u32,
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
    /// Its open regular files per filesystem (ADR-203), when the collector counted any.
    pub files: Option<OpenFiles>,
}

/// A process's open regular files, counted per filesystem.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenFiles {
    /// Each filesystem's label with the count of files open on it, most first.
    pub on: Vec<(String, u32)>,
    /// Files on no filesystem sent: memfds, another mount namespace's own filesystems, or
    /// those the collector has not placed yet.
    pub elsewhere: u32,
}

impl OpenFiles {
    /// The counts of `links`, each filesystem named by `label`.
    #[must_use]
    pub fn of(links: &procscape_protocol::FileLinks, label: impl Fn(u32) -> String) -> Self {
        Self {
            on: links
                .files
                .iter()
                .map(|&(dev, n)| (label(dev), n))
                .collect(),
            elsewhere: links.elsewhere,
        }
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
            processor: stats.processor,
            rss_bytes: stats.rss_bytes,
            minor_faults: stats.minor_faults,
            major_faults: stats.major_faults,
            memory: match &record.maps {
                MapState::Empty => Memory::None,
                MapState::Unreadable(reason) => Memory::Unreadable(reason.clone()),
                MapState::Regions(regions) => Memory::Mapped(usage(&regions.0, path)),
            },
            sockets: Sockets::default(),
            files: None,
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

/// The viewer's own user id: the owner of its `/proc` entry, which is its effective user.
pub fn own_uid() -> Option<u32> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self").ok().map(|m| m.uid())
}

/// User names by id, read once from `/etc/passwd`; empty when it cannot be read, and ids
/// then show as numbers.
pub fn users() -> HashMap<u32, String> {
    std::fs::read_to_string("/etc/passwd")
        .map(|text| parse_passwd(&text))
        .unwrap_or_default()
}

/// A size in binary units: `512 B`, `4.0 KiB`, `1.5 MiB`.
pub(crate) fn binary(bytes: u64) -> String {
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

/// Keeps the link reading the selected process's details.
pub struct DetailsPlugin;

impl Plugin for DetailsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, follow.run_if(resource_changed::<Selected>));
    }
}

/// Tells the link which process the inspector shows.
fn follow(selected: Res<Selected>, link: Res<Link>) {
    let _ = link
        .commands
        .send(LinkCommand::Select(selected.0.map(|s| s.id)));
}

/// A part of a process with an inspector panel of its own, and the count it is drawn at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    /// One of its terminals, by class.
    Terminal(Class, u32),
    /// Its beam.
    Beam(u32),
}

/// What the inspector's panel holds for process `id`: its facts, or with `part` that part's
/// section. Until `id`'s details arrive it says they are being read, or that the collector is
/// unavailable.
pub(crate) fn contents(
    ui: &mut egui::Ui,
    link: &Link,
    id: ProcessId,
    part: Option<Part>,
    sky: &crate::sky::SkyTable,
) {
    // The status lock is taken and released before the slot's, so the panel never holds both.
    let unavailable = match &*link.status.lock().unwrap_or_else(PoisonError::into_inner) {
        LinkStatus::Down(reason) => Some(format!("Collector unavailable: {reason}")),
        _ => None,
    };
    let slot = link.details.lock();
    ui.set_width(PANEL_WIDTH);
    match (shown(slot.as_ref(), id), part) {
        (Some(details), None) => facts(ui, details),
        (Some(details), Some(Part::Terminal(class, drawn))) => {
            sockets::terminal(ui, &details.sockets, class, drawn);
        }
        (Some(details), Some(Part::Beam(drawn))) => sockets::beam(ui, &details.sockets, drawn, sky),
        (None, _) => {
            ui.weak(unavailable.as_deref().unwrap_or("Reading…"));
        }
    }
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
        row("Last CPU", format!("cpu {}", d.processor));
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
    if let Some(files) = &d.files {
        ui.add_space(6.0);
        open_files(ui, files);
    }
}

/// A process's open files per filesystem, as its file links in the storage stratum count
/// them (ADR-203).
fn open_files(ui: &mut egui::Ui, files: &OpenFiles) {
    let total: u32 = files.on.iter().map(|f| f.1).sum::<u32>() + files.elsewhere;
    ui.strong(format!("Open files · {total}"));
    egui::Grid::new("open-files").num_columns(2).show(ui, |ui| {
        for (label, n) in &files.on {
            ui.label(label);
            ui.label(format!("×{n}"));
            ui.end_row();
        }
        if files.elsewhere > 0 {
            ui.weak("elsewhere");
            ui.label(format!("×{}", files.elsewhere));
            ui.end_row();
        }
    });
    if files.elsewhere > 0 {
        ui.weak("Elsewhere: memfds, or files on another mount namespace's own filesystems.");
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

mod sockets;
pub use sockets::Sockets;
use sockets::sockets;

#[cfg(test)]
mod tests;
