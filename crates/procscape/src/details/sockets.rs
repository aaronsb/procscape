//! The details panel's sockets section (ADR-303 decision 9): the process's buses by kind,
//! inferred ones named, its terminals by class with their counts by kind, its off-host
//! connections, its listening ports with their scope, and how far the collector got: whether
//! its descriptors were read, cut, unreadable or not yet read, or not read at all because it
//! is another user's process under `--conceal`; why an unpaired or unplaced count may stand
//! and whether it is the last complete scan's; relations the collector's caps left out; and
//! whether its namespace's tables were cut.
//!
//! A terminal's own inspector (ADR-309) shows the part of this section that is about its
//! class, [`terminal`]; a beam's shows the part about its off-host connections, [`beam`]:
//! their count, the endpoints they reach with the connections to each and how many more the
//! collector left out, and its connections on this host's bridges (ADR-202).

use bevy_egui::egui;
use procscape_protocol::{Ends, FdState, PortScope};

use crate::{
    legend,
    routes::Kind,
    sky::SkyTable,
    terminals::{Class, LINGER_SECONDS},
};

/// Tallest the listening ports grow before they scroll, in points.
const PORTS_HEIGHT: f32 = 96.0;

/// A process's sockets as the panel shows them: its ends, and its buses by kind.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sockets {
    /// Its sockets that form no bus, and how far the collector read them.
    pub ends: Ends,
    /// Its buses, one entry per kind present, in tray order.
    pub buses: Vec<BusCount>,
    /// It is another user's process and the collector runs under `--conceal`, which reads
    /// only the user's own descriptors: the collector sends it no ends, so its empty ends say
    /// nothing about whether they were read.
    pub concealed: bool,
    /// The collector runs under `--conceal` and sent this process no ends, though it is not
    /// caught by the uid rule: a sandbox, setgid or capabilities keep it from being wholly
    /// the user's, and its sockets are not read. No ends then is not "descriptors read".
    pub unreported: bool,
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
        Self {
            ends,
            buses,
            concealed: false,
            unreported: false,
        }
    }
}

/// How far the collector read a process's descriptors, in words.
fn descriptors(state: FdState) -> &'static str {
    match state {
        FdState::Read => "Descriptors read in the last scan.",
        FdState::Cut => "Descriptors cut at the collector's limit: counts may be short.",
        FdState::Unreadable => "Descriptors unreadable: none of its sockets are known.",
        FdState::NotYetRead => {
            "Descriptors not yet read: the collector has not scanned it since it started or changed."
        }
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

const PEER_UNSEEN: &str = "Peer unseen: unreadable, concealed, or in another namespace.";
const STALE: &str = "Unpaired counts are from the last complete scan.";
const UNPLACED: &str =
    "Unplaced: its network namespace, or that namespace's tables, could not be read.";
const TABLES_CUT: &str =
    "Its namespace's TCP and UDP tables were cut: network counts may be short.";
const ENDPOINTS: &str = "Which remote addresses and ports they reach was not sent.";

/// Whether the collector read the process's descriptors in its last scan: `Read` is complete,
/// and `Cut` is read up to its limit, so a class found empty there may hold sockets it never reached.
fn descriptors_read(s: &Sockets) -> bool {
    !s.concealed && !s.unreported && matches!(s.ends.fds, FdState::Read | FdState::Cut)
}

/// Whether, and how far, the collector read a process's sockets.
fn read(s: &Sockets) -> &'static str {
    if s.concealed {
        "Another user's process: its sockets are not read under --conceal."
    } else if s.unreported {
        "No sockets reported. Under --conceal that means either nothing to report, or a process that isn't wholly yours (another user, a sandbox, setgid or capabilities) whose sockets were not read."
    } else {
        descriptors(s.ends.fds)
    }
}

/// What the section says about a process's sockets beyond its rows, in order.
fn notes(s: &Sockets) -> Vec<String> {
    let e = &s.ends;
    let mut out = vec![read(s).to_owned()];
    let unpaired = e.unpaired.unix.saturating_add(e.unpaired.pipe);
    if unpaired.saturating_add(e.unpaired.inet) > 0 {
        out.push(PEER_UNSEEN.to_owned());
    }
    if e.unpaired_stale {
        out.push(STALE.to_owned());
    }
    if e.unplaced > 0 {
        out.push(UNPLACED.to_owned());
    }
    if e.tables_cut {
        out.push(TABLES_CUT.to_owned());
    }
    if e.relations_left > 0 {
        out.push(format!(
            "{} left out by the collector's caps.",
            counted(u64::from(e.relations_left), "relation", "relations")
        ));
    }
    out
}

/// A terminal's section: its count in the last scan and by kind, and what the section's notes
/// say about its class, in order. `drawn` is the count its end-piece stands for: a class that
/// empties holds its last count a while (ADR-303 decision 6), and the section says so rather
/// than show a count the collector no longer reports. It says the last scan found none only
/// where that scan read the descriptors; otherwise it says only that the count is held.
fn terminal_text(
    s: &Sockets,
    class: Class,
    drawn: u32,
) -> (Vec<(&'static str, String)>, Vec<String>) {
    let e = &s.ends;
    let mut rows = Vec::new();
    let mut out = vec![read(s).to_owned()];
    match classes(e).into_iter().find(|(c, ..)| *c == class) {
        Some((_, count, kinds)) => {
            rows.push(("Sockets", count.to_string()));
            if !kinds.is_empty() {
                rows.push(("By kind", kinds));
            }
        }
        None => out.push(held(s, "end-piece", drawn)),
    }
    let present = !rows.is_empty();
    match class {
        Class::Listening => {}
        Class::Unpaired => {
            if present {
                out.push(PEER_UNSEEN.to_owned());
            }
            if e.unpaired_stale {
                out.push(STALE.to_owned());
            }
        }
        Class::Unplaced => {
            if present {
                out.push(UNPLACED.to_owned());
            }
        }
    }
    if e.tables_cut && class != Class::Unplaced {
        out.push(TABLES_CUT.to_owned());
    }
    (rows, out)
}

/// What the section says of a drawn `piece` holding its last count, `drawn`, once the last
/// scan found none: that the scan found none only where it read the descriptors, and
/// otherwise only that the count is held.
fn held(s: &Sockets, piece: &str, drawn: u32) -> String {
    let holds = format!("holds its last count, {drawn}, for up to {LINGER_SECONDS} s.");
    if !descriptors_read(s) {
        return format!("Its {piece} {holds}");
    }
    let found = if s.ends.fds == FdState::Cut {
        "None found in the last scan, which stopped at the collector's limit"
    } else {
        "None in the last scan"
    };
    format!("{found}: its {piece} {holds}")
}

/// A beam's section: its off-host connections in the last scan, the endpoints they reach
/// with the connections to each, its connections on local bridges, and what the section's
/// notes say of them, in order. `drawn` is the count the beam stands for, which it holds a
/// while after the count falls to none; `sky` names the endpoints and bridges.
fn beam_text(
    s: &Sockets,
    drawn: u32,
    sky: &SkyTable,
) -> (Vec<(&'static str, String)>, Vec<String>, Vec<String>) {
    let e = &s.ends;
    let mut rows = Vec::new();
    let mut out = vec![read(s).to_owned()];
    if e.off_host > 0 {
        rows.push(("Connections", e.off_host.to_string()));
    } else {
        out.push(held(s, "beam", drawn));
    }
    let left = e.endpoints_left;
    if !e.endpoints.is_empty() || left > 0 {
        let reached = u32::try_from(e.endpoints.len()).unwrap_or(u32::MAX);
        rows.push(("Endpoints", reached.saturating_add(left).to_string()));
    }
    let mut list: Vec<String> = e
        .endpoints
        .iter()
        .map(|c| {
            let label = sky
                .label(c.id)
                .unwrap_or_else(|| format!("endpoint {}", c.id));
            format!("{label} ×{}", c.count)
        })
        .collect();
    if left > 0 {
        list.push(format!("+{left} more"));
    }
    for b in &e.bridged {
        let name = sky
            .bridge(b.bridge)
            .map_or("a bridge gone since", |b| &b.name);
        list.push(format!("{name} ×{} (a network on this host)", b.count));
    }
    if e.off_host > 0 && e.endpoints.is_empty() && left == 0 {
        out.push(ENDPOINTS.to_owned());
    }
    if e.tables_cut {
        out.push(TABLES_CUT.to_owned());
    }
    (rows, list, out)
}

/// A beam's section in its inspector: its count of connections off the host, the endpoints
/// they reach, and what the collector says of them.
pub(super) fn beam(ui: &mut egui::Ui, s: &Sockets, drawn: u32, sky: &SkyTable) {
    let (rows, list, notes) = beam_text(s, drawn, sky);
    egui::Grid::new("beam").num_columns(2).show(ui, |ui| {
        for (label, value) in rows {
            ui.weak(label);
            ui.label(value);
            ui.end_row();
        }
    });
    if !list.is_empty() {
        egui::ScrollArea::vertical()
            .id_salt("endpoints")
            .max_height(PORTS_HEIGHT * 2.0)
            .show(ui, |ui| {
                for line in list {
                    ui.label(line);
                }
            });
    }
    for note in notes {
        ui.weak(note);
    }
}

/// A terminal's section in its inspector: its count and counts by kind, its listening ports
/// for a listening terminal, and what the collector says of its class.
pub(super) fn terminal(ui: &mut egui::Ui, s: &Sockets, class: Class, drawn: u32) {
    let (rows, notes) = terminal_text(s, class, drawn);
    egui::Grid::new("terminal").num_columns(2).show(ui, |ui| {
        for (label, value) in rows {
            ui.weak(label);
            ui.label(value);
            ui.end_row();
        }
    });
    for note in notes {
        ui.weak(note);
    }
    if class == Class::Listening {
        ports(ui, &s.ends);
    }
}

/// The listening ports with protocol, port and scope, then how many more the collector left
/// out.
fn ports(ui: &mut egui::Ui, e: &Ends) {
    if e.ports.is_empty() && e.ports_left == 0 {
        return;
    }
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

/// Buses by kind, terminals by class, off-host connections, listening ports and how far the
/// collector got.
pub(super) fn sockets(ui: &mut egui::Ui, s: &Sockets) {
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
    for note in notes(s) {
        ui.weak(note);
    }
    ports(ui, e);
}

#[cfg(test)]
mod tests;
