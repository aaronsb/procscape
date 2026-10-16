//! A core's inspector panel (ADR-305 §8, ADR-307): its CPU number, its SMT siblings and
//! package, its busy share, how many processes last ran on it, and which of them run there now.
//! It shows only what the collector reported.

use bevy_egui::egui;
use procscape_protocol::ProcessId;

use super::Cores;
use crate::details::PANEL_WIDTH;

/// Most running processes listed by name; the rest are counted.
const LISTED: usize = 12;

/// What a core's panel says, built from the feed: kept apart from drawing so it can be tested.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CorePanel {
    /// The CPU's number.
    pub number: u32,
    /// The other CPUs on its core, by number.
    pub siblings: Vec<u32>,
    /// Its package.
    pub package: u32,
    /// Its busy share over the last tick, in percent.
    pub busy: u8,
    /// Processes whose main thread last ran on it.
    pub last: u32,
    /// The processes running on it now, by name and PID, at most [`LISTED`].
    pub running: Vec<(String, u32)>,
    /// Running processes past [`LISTED`].
    pub more: usize,
}

impl CorePanel {
    /// The panel of CPU `number`, naming processes by `name`; `None` while the feed does not
    /// report it.
    #[must_use]
    pub fn of(
        cores: &Cores,
        number: u32,
        name: impl Fn(ProcessId) -> Option<String>,
    ) -> Option<Self> {
        let spec = cores.spec(number)?;
        let siblings = cores
            .cpus
            .iter()
            .filter(|c| {
                c.cpu.package == spec.cpu.package
                    && c.cpu.core == spec.cpu.core
                    && c.cpu.number != number
            })
            .map(|c| c.cpu.number)
            .collect();
        let mut running: Vec<(String, u32)> = cores
            .lines
            .iter()
            .filter(|l| l.running && l.cpu == number)
            .map(|l| (name(l.id).unwrap_or_else(|| "?".into()), l.id.pid))
            .collect();
        running.sort();
        let more = running.len().saturating_sub(LISTED);
        running.truncate(LISTED);
        Some(Self {
            number,
            siblings,
            package: spec.cpu.package,
            busy: spec.cpu.busy,
            last: spec.last,
            running,
            more,
        })
    }

    /// The panel's title.
    #[must_use]
    pub fn title(number: u32) -> String {
        format!("core · cpu {number}")
    }
}

/// Draws a core's panel.
pub fn contents(ui: &mut egui::Ui, panel: Option<&CorePanel>) {
    ui.set_width(PANEL_WIDTH);
    let Some(p) = panel else {
        ui.weak("The collector no longer reports this CPU.");
        return;
    };
    egui::Grid::new("core").num_columns(2).show(ui, |ui| {
        let mut row = |label: &str, value: String| {
            ui.weak(label);
            ui.label(value);
            ui.end_row();
        };
        row("CPU", p.number.to_string());
        row(
            "Siblings",
            if p.siblings.is_empty() {
                "none: alone on its core".into()
            } else {
                p.siblings
                    .iter()
                    .map(|n| format!("cpu {n}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            },
        );
        row("Package", p.package.to_string());
        row("Busy", format!("{}% of the last tick", p.busy));
        row("Last ran here", format!("{} processes", p.last));
    });
    ui.add_space(4.0);
    ui.label(egui::RichText::new("Running here now").strong());
    if p.running.is_empty() {
        ui.weak("none: no process's main thread is running here");
    }
    for (name, pid) in &p.running {
        ui.label(format!("{name} · {pid}"));
    }
    if p.more > 0 {
        ui.weak(format!("+{} more", p.more));
    }
    ui.add_space(4.0);
    ui.weak("A process counts here by its main thread's last CPU (stat field 39).");
}
