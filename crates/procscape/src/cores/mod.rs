//! Cores and core lines (ADR-305 §8, ADR-304 decisions 4 and 6): the machine's CPUs as square
//! pyramids in the machine stratum, and a hairline from each running process to the core its
//! main thread last ran on.
//!
//! Each online CPU is a pyramid, base 2.4 and height 2.4, apex up toward the processes it runs;
//! SMT siblings share a core plate and a package's cores a package plate, on the stratum's slab
//! under them ([`layout`]). A pyramid is steel, brighter with its busy share from `/proc/stat`,
//! the one thing here that moves. The layout is fixed by the CPUs' numbers and centred on the
//! ground's footprint at each full layout, so it holds until Rearrange.
//!
//! A core line runs from its process's riser spot straight down to the ground plane, then
//! straight to its core's apex: a 1.5 px hairline in the process's category colour at 40%, at
//! full strength for the selected process. A process draws one while its main thread is
//! running (state R) or it is selected; `/proc/PID/stat` field 39 names the CPU the main thread
//! last ran on, so a process whose main thread sleeps while its workers run draws none. The
//! lines are one retained gizmo, rebuilt at most once a tick (about every tick on a live host,
//! since the cores' load moves) and never per frame; like ADR-304's other hairlines they are
//! strings, not routed.
//!
//! Selecting a core opens its own panel (ADR-307, ADR-311): its CPU number, its siblings and
//! package, its busy share, and the processes last run on it.

use std::collections::HashMap;

use bevy::prelude::*;
use procscape_protocol::{Cpu, ProcessId, ProcessStats};

use crate::towers::FeedApplied;

mod draw;
pub mod layout;
mod lines;
mod mesh;
pub mod panel;

pub use draw::busy_rgb;
pub use layout::Pyramid;

/// One CPU as the feed reports it, with how many processes last ran on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CoreSpec {
    /// The CPU: its number, core, package and busy share.
    pub cpu: Cpu,
    /// Processes whose main thread last ran on it.
    pub last: u32,
}

/// A process's core line: the CPU its main thread last ran on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CoreLine {
    /// The process.
    pub id: ProcessId,
    /// The CPU.
    pub cpu: u32,
    /// Whether its main thread is running (state R); a line only for the selection is not.
    pub running: bool,
}

/// The machine's CPUs and the core lines, as the feed last sent them.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct Cores {
    /// Every online CPU, by number.
    pub cpus: Vec<CoreSpec>,
    /// Each process that draws a core line, by identity.
    pub lines: Vec<CoreLine>,
}

impl Cores {
    /// The cores of `cpus` and the lines of `processes`: one for each whose main thread is
    /// running, and one for `selected` whatever its state.
    #[must_use]
    pub fn of<'a>(
        cpus: &[Cpu],
        processes: impl IntoIterator<Item = (ProcessId, &'a ProcessStats)>,
        selected: Option<ProcessId>,
    ) -> Self {
        let mut last: HashMap<u32, u32> = HashMap::new();
        let mut lines = Vec::new();
        for (id, stats) in processes {
            *last.entry(stats.processor).or_default() += 1;
            let running = stats.state == b'R';
            if running || Some(id) == selected {
                lines.push(CoreLine {
                    id,
                    cpu: stats.processor,
                    running,
                });
            }
        }
        lines.sort_unstable();
        Self {
            cpus: cpus
                .iter()
                .map(|&cpu| CoreSpec {
                    cpu,
                    last: last.get(&cpu.number).copied().unwrap_or(0),
                })
                .collect(),
            lines,
        }
    }

    /// The CPU numbered `number`, while the feed reports it.
    #[must_use]
    pub fn spec(&self, number: u32) -> Option<&CoreSpec> {
        self.cpus
            .binary_search_by_key(&number, |c| c.cpu.number)
            .ok()
            .map(|i| &self.cpus[i])
    }
}

/// The cores as laid out and drawn, for picking ([`crate::select`]), the inspector and the
/// core lines. It changes only when the layout does, not with load.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct DrawnCores(pub Vec<Pyramid>);

impl DrawnCores {
    /// The pyramid of CPU `number`, while one is drawn.
    #[must_use]
    pub fn get(&self, number: u32) -> Option<&Pyramid> {
        self.0
            .binary_search_by_key(&number, |p| p.number)
            .ok()
            .map(|i| &self.0[i])
    }
}

/// The systems that draw the cores: whatever reads [`DrawnCores`] as settled runs after them.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CoresDrawn;

/// Lays out, shades and draws the cores and their lines.
pub struct CorePlugin;

impl Plugin for CorePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Cores>()
            .init_resource::<DrawnCores>()
            .add_systems(Startup, (draw::setup, lines::setup))
            .add_systems(
                Update,
                (draw::place, draw::shade, lines::follow)
                    .chain()
                    .in_set(CoresDrawn)
                    .after(FeedApplied),
            );
    }
}

#[cfg(test)]
mod tests;
