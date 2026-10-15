//! The details panel's sockets section (ADR-303 decision 9): the process's buses by kind,
//! inferred ones named, its terminals by class with their counts by kind, its off-host
//! connections, its listening ports with their scope, and how far the collector got: whether
//! its descriptors were read, cut, unreadable or not yet read, or not read at all because it
//! is another user's process under `--conceal`; why an unpaired or unplaced count may stand
//! and whether it is the last complete scan's; relations the collector's caps left out; and
//! whether its namespace's tables were cut.
//!
//! A terminal's own inspector (ADR-309) shows the part of this section that is about its
//! class: [`terminal`].

use bevy_egui::egui;
use procscape_protocol::{Ends, FdState, PortScope};

use crate::{
    legend,
    routes::Kind,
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
/// than show a count the collector no longer reports.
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
        None => out.push(format!(
            "None in the last scan: its end-piece holds its last count, {drawn}, for up to {LINGER_SECONDS} s."
        )),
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
mod tests {
    use super::*;

    /// The notes for a process of the user's own with these ends.
    fn notes_of(ends: Ends) -> Vec<String> {
        notes(&Sockets::new(ends, []))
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
            unpaired_stale: true,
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
            notes_of(ends),
            [
                "Descriptors cut at the collector's limit: counts may be short.",
                "Peer unseen: unreadable, concealed, or in another namespace.",
                "Unpaired counts are from the last complete scan.",
                "Unplaced: its network namespace, or that namespace's tables, could not be read.",
                "Its namespace's TCP and UDP tables were cut: network counts may be short.",
                "1 relation left out by the collector's caps.",
            ]
        );
        assert_eq!(
            notes_of(Ends::not_yet_read()),
            [
                "Descriptors not yet read: the collector has not scanned it since it started or changed."
            ]
        );
        // Not yet read keeps what the ends count.
        assert_eq!(
            notes_of(Ends {
                relations_left: 2,
                ..Ends::not_yet_read()
            }),
            [
                "Descriptors not yet read: the collector has not scanned it since it started or changed.",
                "2 relations left out by the collector's caps.",
            ]
        );
        assert_eq!(
            notes_of(Ends {
                fds: FdState::Unreadable,
                ..Ends::default()
            }),
            ["Descriptors unreadable: none of its sockets are known."]
        );
        assert_eq!(
            notes_of(Ends::default()),
            ["Descriptors read in the last scan."]
        );
        assert_eq!(scope(PortScope::Loopback), "local");
        assert_eq!(scope(PortScope::Any), "any address");
    }

    #[test]
    fn should_show_a_terminal_only_what_the_last_scan_read_of_its_class() {
        use procscape_protocol::{Listening, Unpaired};
        let s = Sockets::new(
            Ends {
                listening: Listening { unix: 1, inet: 2 },
                unpaired: Unpaired {
                    unix: 0,
                    pipe: 3,
                    inet: 1,
                },
                unpaired_stale: true,
                tables_cut: true,
                ..Ends::default()
            },
            [],
        );
        let read = "Descriptors read in the last scan.".to_owned();
        assert_eq!(
            terminal_text(&s, Class::Unpaired, 4),
            (
                vec![
                    ("Sockets", "4".to_owned()),
                    ("By kind", "3 pipe · 1 inet".to_owned())
                ],
                vec![
                    read.clone(),
                    PEER_UNSEEN.to_owned(),
                    STALE.to_owned(),
                    TABLES_CUT.to_owned()
                ]
            )
        );
        assert_eq!(
            terminal_text(&s, Class::Listening, 3).0,
            [
                ("Sockets", "3".to_owned()),
                ("By kind", "1 unix · 2 inet".to_owned())
            ]
        );
        // Drawn at its held count of 2 after the class emptied: no count is claimed.
        assert_eq!(
            terminal_text(&s, Class::Unplaced, 2),
            (
                vec![],
                vec![
                    read,
                    "None in the last scan: its end-piece holds its last count, 2, for up to 5 s."
                        .to_owned()
                ]
            )
        );
    }

    #[test]
    fn should_say_another_users_process_is_not_read_under_conceal() {
        let concealed = Sockets {
            concealed: true,
            ..Sockets::default()
        };
        assert_eq!(
            notes(&concealed),
            ["Another user's process: its sockets are not read under --conceal."],
            "not that its descriptors were read"
        );
    }

    #[test]
    fn should_not_claim_descriptors_were_read_when_conceal_sent_no_ends() {
        let unreported = Sockets {
            unreported: true,
            ..Sockets::default()
        };
        assert_eq!(
            notes(&unreported),
            [
                "No sockets reported. Under --conceal that means either nothing to report, or a process that isn't wholly yours (another user, a sandbox, setgid or capabilities) whose sockets were not read."
            ]
        );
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
}
