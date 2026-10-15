//! A bus's panel (ADR-309): what the selected bus's relation is, and where the clicked
//! stretch carries several buses, which.
//!
//! A single bus's panel names its relation's two ends by process name and PID, its kind,
//! which way it runs, and whether the relation was confirmed or inferred (ADR-200's
//! candidate). Where the clicked stretch carries several buses, as a trunk does (ADR-301
//! decision 5), the panel says how many and lists them in sections that fold away, by kind
//! and then by the process most of them share, since a trunk's buses fan out from one
//! process; each section's header gives its count. A text box narrows the list to the buses
//! whose text holds what was typed, ignoring case, and each header then gives how many of its
//! buses match; a section with none is left out. Choosing a bus from the list selects it,
//! tied at the same point, and shows its details above the list.
//!
//! [`BusPanel`] is plain data, built each frame from the routed lines; [`sections`] groups
//! and filters its list; [`contents`] draws it.

use std::collections::HashMap;

use bevy::math::Vec3;
use bevy_egui::egui;
use procscape_protocol::ProcessId;

use crate::{
    buses::lines::{self, BusLine},
    legend,
    routes::BusKey,
    routes::Kind,
};

/// One end of a bus, as its panel names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct End {
    /// The process's name.
    pub name: String,
    /// Its PID.
    pub pid: u32,
}

impl End {
    fn of(id: ProcessId, name: &impl Fn(ProcessId) -> Option<String>) -> Self {
        Self {
            name: name(id).unwrap_or_else(|| "?".into()),
            pid: id.pid,
        }
    }

    fn label(&self) -> String {
        format!("{} · {}", self.name, self.pid)
    }
}

/// One bus's relation, as its details show it.
#[derive(Clone, Debug, PartialEq)]
pub struct Detail {
    /// What connects the ends.
    pub kind: Kind,
    /// Its two ends: for a pipe, the writer then the reader.
    pub ends: [End; 2],
    /// Whether the relation was inferred rather than confirmed.
    pub candidate: bool,
}

/// A bus the clicked stretch carries, as the panel's list shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// The relation it draws.
    pub key: BusKey,
    /// The end its section gathers it under.
    pub hub: End,
    /// What the list shows for it under that end: which way it runs, and its other end.
    pub label: String,
    /// Its whole text, kind and both ends, shown when the pointer rests on it.
    pub text: String,
    /// That text in lower case, which the filter matches against.
    pub needle: String,
    /// Whether it is the chosen bus.
    pub chosen: bool,
}

/// What the selected bus's panel holds.
#[derive(Clone, Debug, PartialEq)]
pub struct BusPanel {
    /// The chosen bus's relation; none where the clicked stretch carries several and none of
    /// them has been chosen.
    pub detail: Option<Detail>,
    /// Where the clicked stretch carries several buses: how many, and each of them.
    pub carried: Option<(usize, Vec<Entry>)>,
}

/// What joins a relation's ends in a title or a list: a pipe runs from one to the other,
/// every other kind both ways or none. A pipe says so in a word, as egui's fonts draw no
/// one-way arrow.
fn arrow(kind: Kind) -> &'static str {
    if kind == Kind::Pipe { "to" } else { "↔" }
}

/// The relation of `line`, its processes named by `name`.
fn detail(line: &BusLine, name: &impl Fn(ProcessId) -> Option<String>) -> Detail {
    Detail {
        kind: line.key.kind,
        ends: [End::of(line.key.a, name), End::of(line.key.b, name)],
        candidate: line.candidate,
    }
}

/// The list entries of the buses `keys`, each gathered under the end most of them share,
/// the lower PID on a tie, and the chosen one marked.
fn entries(
    keys: &[BusKey],
    chosen: Option<BusKey>,
    name: &impl Fn(ProcessId) -> Option<String>,
) -> Vec<Entry> {
    let mut shared: HashMap<ProcessId, usize> = HashMap::new();
    for key in keys {
        for end in [key.a, key.b] {
            *shared.entry(end).or_default() += 1;
        }
    }
    let rank = |id: ProcessId| (shared[&id], std::cmp::Reverse(id.pid));
    keys.iter()
        .map(|&key| {
            let (a, b) = (End::of(key.a, name), End::of(key.b, name));
            let hub_is_a = rank(key.a) >= rank(key.b);
            let label = match (key.kind, hub_is_a) {
                (Kind::Pipe, true) => format!("to {}", b.label()),
                (Kind::Pipe, false) => format!("from {}", a.label()),
                (_, true) => format!("↔ {}", b.label()),
                (_, false) => format!("↔ {}", a.label()),
            };
            let text = format!(
                "{} {} {} {}",
                key.kind.label(),
                a.label(),
                arrow(key.kind),
                b.label()
            );
            Entry {
                needle: text.to_lowercase(),
                key,
                hub: if hub_is_a { a } else { b },
                label,
                text,
                chosen: chosen == Some(key),
            }
        })
        .collect()
}

/// The panel of the bus at `i` of `lines`, tied at `at`, and `chosen` or met by a click
/// there; its processes named by `name`.
#[must_use]
pub fn panel(
    lines: &[BusLine],
    i: usize,
    at: Vec3,
    chosen: bool,
    name: impl Fn(ProcessId) -> Option<String>,
) -> BusPanel {
    let carried = lines::carried(lines, i, at);
    let single = carried.len() <= 1;
    let picked = (chosen || single).then(|| lines[i].key);
    BusPanel {
        detail: picked.map(|_| detail(&lines[i], &name)),
        carried: (!single).then(|| {
            let keys: Vec<BusKey> = carried.iter().map(|&j| lines[j].key).collect();
            (keys.len(), entries(&keys, picked, &name))
        }),
    }
}

/// The panel's title: the chosen bus's kind and its ends' PIDs, joined by which way it runs,
/// short enough to stay within the panel, whose rows name the ends; or how many buses run
/// where it was clicked.
#[must_use]
pub fn title(panel: &BusPanel) -> String {
    match (&panel.detail, &panel.carried) {
        (Some(d), _) => {
            let [a, b] = &d.ends;
            format!("{} · {} {} {}", d.kind.label(), a.pid, arrow(d.kind), b.pid)
        }
        (None, Some((count, _))) => format!("{count} buses"),
        (None, None) => "bus".into(),
    }
}

/// A section of the list: one hub's buses of one kind, those that match the filter.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// The end they share.
    pub hub: End,
    /// The matching entries, by their index in the panel's list.
    pub entries: Vec<usize>,
    /// How many entries it holds in all.
    pub total: usize,
}

/// The list's sections of one kind.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    /// Their kind.
    pub kind: Kind,
    /// Its hubs' sections, each with a match.
    pub groups: Vec<Group>,
    /// How many of its entries match.
    pub matched: usize,
    /// How many entries it holds in all.
    pub total: usize,
}

/// `entries` in sections by kind, in tray order, then by hub, each holding the entries whose
/// text holds `filter`, ignoring case; sections with no match are left out, and an empty
/// filter matches everything.
#[must_use]
pub fn sections(entries: &[Entry], filter: &str) -> Vec<Section> {
    let needle = filter.trim().to_lowercase();
    let found = |e: &Entry| e.needle.contains(&needle);
    let mut out: Vec<Section> = Vec::new();
    for kind in Kind::ALL {
        let mut groups: Vec<Group> = Vec::new();
        for (i, e) in entries
            .iter()
            .enumerate()
            .filter(|(_, e)| e.key.kind == kind)
        {
            if !groups.iter().any(|g| g.hub == e.hub) {
                groups.push(Group {
                    hub: e.hub.clone(),
                    entries: Vec::new(),
                    total: 0,
                });
            }
            if let Some(group) = groups.iter_mut().find(|g| g.hub == e.hub) {
                group.total += 1;
                if found(e) {
                    group.entries.push(i);
                }
            }
        }
        let total = groups.iter().map(|g| g.total).sum();
        groups.retain(|g| !g.entries.is_empty());
        let matched = groups.iter().map(|g| g.entries.len()).sum();
        if matched > 0 {
            out.push(Section {
                kind,
                groups,
                matched,
                total,
            });
        }
    }
    out
}

/// Which way the relation runs, as its direction marks show it (ADR-302).
fn direction(d: &Detail) -> String {
    let [a, b] = &d.ends;
    match d.kind {
        Kind::Pipe => format!("{} to {}, writer to reader", a.name, b.name),
        Kind::Unix | Kind::Inet => "both ways".into(),
        Kind::Shared => "none: both ends hold it".into(),
    }
}

/// What confirmed the relation, or that nothing did (ADR-200).
fn pairing(candidate: bool) -> &'static str {
    if candidate {
        "inferred: paired by address, not confirmed by the kernel"
    } else {
        "confirmed by the kernel"
    }
}

/// A header's count: how many of its buses match, of how many, or with no filter, how many.
fn count(matched: usize, total: usize, filtering: bool) -> String {
    if filtering {
        format!("{matched} of {total}")
    } else {
        total.to_string()
    }
}

/// The relation's rows.
fn details(ui: &mut egui::Ui, d: &Detail) {
    let [a, b] = &d.ends;
    let names = if d.kind == Kind::Pipe {
        ["Writer", "Reader"]
    } else {
        ["End", "End"]
    };
    egui::Grid::new("bus").num_columns(2).show(ui, |ui| {
        ui.weak("Kind");
        legend::bus_row(ui, d.kind);
        ui.end_row();
        for (label, end) in names.into_iter().zip([a, b]) {
            ui.weak(label);
            ui.label(end.label());
            ui.end_row();
        }
        ui.weak("Direction");
        ui.label(direction(d));
        ui.end_row();
        ui.weak("Relation");
        ui.add(egui::Label::new(pairing(d.candidate)).wrap());
        ui.end_row();
    });
}

/// Draws `panel`, its list narrowed to `filter`, which the panel's text box edits; returns
/// the bus chosen from the list this frame, if any.
pub fn contents(ui: &mut egui::Ui, panel: &BusPanel, filter: &mut String) -> Option<BusKey> {
    if let Some(d) = &panel.detail {
        details(ui, d);
    }
    let (count_here, entries) = panel.carried.as_ref()?;
    if panel.detail.is_some() {
        ui.add_space(6.0);
    }
    ui.strong(format!("{count_here} buses run here"));
    ui.add(egui::TextEdit::singleline(filter).hint_text("filter by name, pid or kind"));
    let filtering = !filter.trim().is_empty();
    let shown = sections(entries, filter);
    if shown.is_empty() {
        ui.weak("No bus matches.");
    }
    let mut chosen = None;
    for section in &shown {
        let header = format!(
            "{} · {}",
            section.kind.label(),
            count(section.matched, section.total, filtering)
        );
        egui::CollapsingHeader::new(header)
            .id_salt(("kind", section.kind))
            .default_open(true)
            .show(ui, |ui| {
                for group in &section.groups {
                    let header = format!(
                        "{} · {}",
                        group.hub.label(),
                        count(group.entries.len(), group.total, filtering)
                    );
                    egui::CollapsingHeader::new(header)
                        .id_salt(("hub", section.kind, group.hub.pid))
                        .default_open(true)
                        .show(ui, |ui| {
                            for &i in &group.entries {
                                let e = &entries[i];
                                let clicked = ui
                                    .selectable_label(e.chosen, &e.label)
                                    .on_hover_text(&e.text)
                                    .clicked();
                                if clicked && !e.chosen {
                                    chosen = Some(e.key);
                                }
                            }
                        });
                }
            });
    }
    chosen
}

#[cfg(test)]
mod tests;
