//! The inspector (ADR-309): each selected object's panel, standing beside the object in
//! screen space and joined to it by a hairline that ends where the object is drawn.
//!
//! Each [`Panel`] slot opens its own panel, and they stand open together. Selecting a tower
//! opens its process's panel, the details of SPEC §15; selecting a terminal opens that
//! terminal's panel and selects its process (ADR-303 decision 8 as ADR-309 amends it), and
//! selecting a beam opens its panel the same way (ADR-305 §4); selecting a bus opens the bus's
//! panel ([`bus`]) beside it, and selecting a piece of firmware or a core its own (ADR-305 §11,
//! §8), each standing alone; selecting an endpoint or a cloud opens its panel ([`sky`]) in a
//! slot of its own. The hairline's anchor is read every frame from the geometry as drawn: the
//! centre of the tower's lid, the top of the terminal's end-piece, the foot of the beam's riser,
//! the point on the bus's centreline where it was clicked, the centre of the firmware's top,
//! the core's apex, the endpoint's vertex, or the centre of the cloud's oldest square.
//! Firmware, cores and the sky's objects have no category, so their hairlines are steel. Each
//! panel floats beside its anchor ([`place`]), in slot order, keeping off the panels placed
//! before it; `I` or a panel's own button docks them all in one column at the window's top
//! right, in slot order, where they keep their hairlines.
//!
//! The panels are placed before any label, and labels give way to them ([`Reserved`]). Where a
//! tower, or the floor seen from above, stands between the camera and an anchor, its panel
//! stays and its hairline is dashed; where the anchor leaves the window or goes behind the
//! camera, the panel waits at the window edge toward it, its hairline ending in an arrowhead
//! that points where the object went.
//!
//! A panel shows only what the collector reported: the process's details, the terminal's
//! counts, ports and notes from the same read, the beam's off-host count, the bus's relation
//! and, where the clicked stretch carries several buses, which, what the collector read of the
//! firmware at its start, or the core's CPU, busy share and the processes last run on it ([`crate::cores::panel`]).

use std::collections::HashMap;

use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPrimaryContextPass, egui};
use procscape_protocol::ProcessId;

use crate::{
    beams::{DrawnBeam, DrawnBeams},
    buses::lines::{self, BusLine, BusLines},
    camera::{OrbitCamera, keyboard_free, not_flying},
    cores::{
        Cores, DrawnCores, Pyramid,
        panel::{self as core_panel, CorePanel},
    },
    details::{self, Part},
    firmware::{self, DrawnFirmware, FirmwareInfo, Piece, SelectedFirmware},
    link::Link,
    palette,
    routes::BusKey,
    scene::FloorBounds,
    select::{
        Focus, Panel, SelectRequest, Selected, SelectedBus, SelectedCore, SelectedSky, Selection,
        SelectionSettled, SkyPick, enter, tower_box,
    },
    sky::{CloudKey, DrawnSky, SkyTable},
    storage::{
        DiskRates, DrawnStorage, SelectedStorage, StorageKey, StorageScene,
        panel::{self as storage_panel, StoragePanel},
    },
    strata::hidden_by_floor,
    terminals::{Class, DrawnTerminal, DrawnTerminals},
    towers::{Extent, Tower},
};

pub mod bus;
mod place;
pub mod sky;
use place::{Side, Sight, Spot};

/// The key that docks the panel at the window's side, or floats it again.
pub const DOCK_KEY: KeyCode = KeyCode::KeyI;
/// How far below a panel's top its hairline lands, in points: level with its title.
const LAND_PT: f32 = 14.0;
/// The height of a panel's title bar, its dock button and its margins, in points, until egui
/// has drawn the panel once: an estimate, which the panel's own measure then replaces.
const CHROME_PT: f32 = 64.0;
/// A panel's size before egui has measured it, in points.
const FIRST_SIZE_PT: Vec2 = Vec2::new(316.0, 160.0);
/// The hairline's width, in points.
const LEADER_WIDTH: f32 = 1.5;
/// How opaque the hairline is.
const LEADER_ALPHA: f32 = 0.9;
/// The dot on the anchor, in points.
const DOT_RADIUS: f32 = 3.0;
/// A hidden hairline's dashes, in points.
const DASH_PT: f32 = 4.0;
/// The gaps between a hidden hairline's dashes, in points.
const DASH_GAP_PT: f32 = 3.0;
/// The arrowhead's length, in points.
const ARROW_PT: f32 = 9.0;
/// How far short of the anchor a ray may meet a tower for the anchor to count as hidden: a
/// tower's own lid holds its anchor.
const HIDDEN_SLACK: f32 = 0.05;

/// Opens the selected object's panel and keeps it beside the object.
pub struct InspectorPlugin;

impl Plugin for InspectorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Docked>()
            .init_resource::<Reserved>()
            .init_resource::<DrawnSky>()
            .init_resource::<SkyTable>()
            .init_resource::<SelectedSky>()
            .init_resource::<BusFilter>()
            .init_resource::<BusPanelCache>()
            .init_resource::<StoragePanelCache>()
            .init_resource::<StorageScene>()
            .init_resource::<DiskRates>()
            .init_resource::<DrawnStorage>()
            .init_resource::<SelectedStorage>()
            .add_systems(
                Update,
                (
                    toggle_dock.run_if(not_flying).run_if(keyboard_free),
                    clear_filter
                        .run_if(resource_changed::<SelectedBus>)
                        .after(SelectionSettled),
                    cache_bus_panel
                        .run_if(
                            resource_changed::<SelectedBus>
                                .or_else(resource_changed::<BusLines>)
                                .or_else(tower_renamed),
                        )
                        .after(SelectionSettled),
                    cache_storage_panel
                        .run_if(
                            resource_changed::<SelectedStorage>
                                .or_else(resource_changed::<StorageScene>)
                                .or_else(resource_changed::<DiskRates>)
                                .or_else(resource_changed::<DrawnStorage>)
                                .or_else(tower_renamed),
                        )
                        .after(SelectionSettled)
                        .after(crate::storage::StorageDrawn),
                ),
            )
            .add_systems(EguiPrimaryContextPass, show.in_set(InspectorPass));
    }
}

/// The text the bus panel's list is narrowed to: empty shows every bus.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct BusFilter(pub String);

/// The inspector's egui pass, which labels follow so they give way to its panel.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct InspectorPass;

/// Whether the panels are docked in a column at the window's top right rather than floating
/// beside their objects.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Docked(pub bool);

/// Where the open panels stand this frame, in logical pixels, in the order they were placed:
/// no label is drawn over them, and each panel keeps off those placed before it.
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct Reserved(pub Vec<Rect>);

/// What the open panel is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subject {
    /// The selected process: its details.
    Process,
    /// One of its terminals, drawn at this count.
    Terminal { class: Class, count: u32 },
    /// Its beam, drawn at this count.
    Beam { count: u32 },
    /// The selected bus.
    Bus(BusKey),
    /// The selected disk or filesystem.
    Storage(StorageKey),
    /// The selected piece of firmware.
    Firmware(Piece),
    /// The selected core, by its CPU's number.
    Core(u32),
    /// The selected endpoint, by its id.
    Endpoint(u32),
    /// The selected cloud.
    Cloud(CloudKey),
}

impl Subject {
    /// Which of the panel's kinds this is, for its window's identity: each kind keeps its
    /// own measured size.
    fn kind(self) -> u8 {
        match self {
            Self::Process => 0,
            Self::Terminal { .. } => 1,
            Self::Bus(_) => 2,
            Self::Beam { .. } => 3,
            Self::Storage(_) => 4,
            Self::Firmware(_) => 5,
            Self::Core(_) => 6,
            Self::Endpoint(_) => 7,
            Self::Cloud(_) => 8,
        }
    }
}

/// The panel a selection opens: what it is about, the point its hairline ends on, the
/// object's box, and the category that colours the hairline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Inspected {
    /// What the panel is about.
    pub subject: Subject,
    /// Where the object is drawn: the centre of the tower's lid, the top of the terminal's
    /// end-piece, the foot of the beam's riser, or the point on the bus's centreline it was
    /// clicked at.
    pub anchor: Vec3,
    /// The box the panel keeps off, by its lowest and highest corners: the tower as drawn,
    /// for a terminal its end-piece with it, for a beam its stub and riser up to the collar
    /// with it, for a bus its band around the anchor, and for firmware its tablet or cube.
    pub bounds: (Vec3, Vec3),
    /// The process's category, or the bus's; `None` for a neutral object such as firmware or
    /// a core, or the sky's endpoints and clouds, whose hairline is steel.
    pub category: Option<usize>,
}

impl Inspected {
    /// The colour of its hairline: its category's, or steel.
    fn color(&self) -> Color {
        self.category
            .map_or(palette::STEEL, |c| palette::CATEGORIES[c])
    }
}

/// The panel the piece of firmware `drawn` opens: its anchor the centre of its top.
#[must_use]
pub fn inspected_firmware(drawn: &firmware::DrawnPiece) -> Inspected {
    Inspected {
        subject: Subject::Firmware(drawn.piece),
        anchor: drawn.top(),
        bounds: drawn.bounds(),
        category: None,
    }
}

/// The panel core `pyramid` opens: tied at its apex, keeping off its pyramid.
#[must_use]
pub fn inspected_core(pyramid: &Pyramid) -> Inspected {
    Inspected {
        subject: Subject::Core(pyramid.number),
        anchor: pyramid.apex(),
        bounds: pyramid.bounds(),
        category: None,
    }
}

/// The panel bus `line` opens, tied at `at`: its anchor the point of its centreline nearest
/// `at`, and the band there the box the panel keeps off, so the panel stands beside the point
/// that was clicked rather than the whole route.
#[must_use]
pub fn inspected_bus(line: &BusLine, at: Vec3) -> Inspected {
    let anchor = lines::nearest(line, at);
    let half = line
        .drawn
        .iter()
        .zip(&line.half_widths)
        .min_by(|a, b| {
            a.0.distance_squared(anchor)
                .total_cmp(&b.0.distance_squared(anchor))
        })
        .map_or(0.0, |(_, &h)| h);
    Inspected {
        subject: Subject::Bus(line.key),
        anchor,
        bounds: (anchor - Vec3::splat(half), anchor + Vec3::splat(half)),
        category: Some(line.group.1),
    }
}

/// The panel `selection` opens, its tower standing at `ground` with `size`: the terminal or
/// the beam in focus while it is drawn, else the process's own.
#[must_use]
pub fn inspected(
    selection: Selection,
    ground: Vec3,
    size: Extent,
    category: usize,
    terminals: &[DrawnTerminal],
    beams: &[DrawnBeam],
) -> Inspected {
    let tower = tower_box(ground, size);
    let around = |(lo, hi): (Vec3, Vec3)| (lo.min(tower.0), hi.max(tower.1));
    let terminal = match selection.focus {
        Focus::Terminal(class) => terminals
            .iter()
            .find(|t| t.id == selection.id && t.class == class),
        Focus::Process | Focus::Beam => None,
    };
    let beam = match selection.focus {
        Focus::Beam => beams.iter().find(|b| b.id == selection.id),
        Focus::Process | Focus::Terminal(_) => None,
    };
    match (terminal, beam) {
        (Some(t), _) => Inspected {
            subject: Subject::Terminal {
                class: t.class,
                count: t.count,
            },
            anchor: t.top(),
            bounds: around(t.bounds()),
            category: Some(t.category),
        },
        (None, Some(b)) => Inspected {
            subject: Subject::Beam { count: b.count },
            anchor: b.foot(),
            bounds: around(b.bounds()),
            category: Some(b.category),
        },
        (None, None) => Inspected {
            subject: Subject::Process,
            anchor: ground + Vec3::Y * size.height,
            bounds: tower,
            category: Some(category),
        },
    }
}

/// Whether a box stands between `eye` and `anchor`, each box given by its lowest and highest
/// corners.
#[must_use]
pub fn hidden(eye: Vec3, anchor: Vec3, boxes: impl IntoIterator<Item = (Vec3, Vec3)>) -> bool {
    let Ok(direction) = Dir3::new(anchor - eye) else {
        return false;
    };
    let ray = Ray3d::new(eye, direction);
    let reach = eye.distance(anchor) - HIDDEN_SLACK;
    boxes
        .into_iter()
        .any(|(lo, hi)| enter(ray, lo, hi).is_some_and(|t| t < reach))
}

/// Each open panel's window and its size as egui last drew it, in logical pixels.
fn measured(ctx: &egui::Context, opened: &[(Panel, Opened)], zoom: f32) -> Vec<(egui::Id, Vec2)> {
    opened
        .iter()
        .map(|(panel, opened)| {
            let id = egui::Id::new(("inspector", *panel, opened.shown.subject.kind()));
            let size = ctx
                .memory(|m| m.area_rect(id))
                .map_or(FIRST_SIZE_PT, |r| Vec2::new(r.width(), r.height()));
            (id, size * zoom)
        })
        .collect()
}

/// Whether a tower's box, or the floor seen from above, stands between `eye` and `anchor`.
fn blocked(eye: Vec3, anchor: Vec3, boxes: &[(Vec3, Vec3)], bounds: &FloorBounds) -> bool {
    let (centre, half) = bounds.floor();
    hidden(eye, anchor, boxes.iter().copied()) || hidden_by_floor(eye, anchor, centre, half)
}

/// The outline on screen of the box `lo..hi` seen by `camera` from `view`: the bounds of its
/// corners that lie before the camera, or `None` when none do.
#[must_use]
pub fn outline(camera: &Camera, view: &GlobalTransform, (lo, hi): (Vec3, Vec3)) -> Option<Rect> {
    (0..8)
        .filter_map(|i| {
            let corner = Vec3::new(
                if i & 1 == 0 { lo.x } else { hi.x },
                if i & 2 == 0 { lo.y } else { hi.y },
                if i & 4 == 0 { lo.z } else { hi.z },
            );
            camera.world_to_viewport(view, corner).ok()
        })
        .map(|p| Rect::from_center_size(p, Vec2::ZERO))
        .reduce(|a, b| a.union(b))
}

/// Where `anchor` stands in `viewport` seen by `camera` from `view`: its projection when it is
/// in the window; otherwise the window's edge toward it, found from where it lies before or
/// behind the camera.
#[must_use]
pub fn sight_of(camera: &Camera, view: &GlobalTransform, anchor: Vec3, viewport: Rect) -> Sight {
    let local = view.affine().inverse().transform_point3(anchor);
    place::sight(
        camera.world_to_viewport(view, anchor).ok(),
        Vec2::new(local.x, -local.y),
        viewport,
    )
}

fn toggle_dock(keys: Res<ButtonInput<KeyCode>>, mut docked: ResMut<Docked>) {
    if keys.just_pressed(DOCK_KEY) {
        docked.0 = !docked.0;
    }
}

fn color32(color: Color, alpha: f32) -> egui::Color32 {
    let [r, g, b, _] = color.to_srgba().to_u8_array();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    egui::Color32::from_rgba_unmultiplied(r, g, b, (alpha * 255.0) as u8)
}

/// A process panel's title.
fn title(subject: Subject, name: &str, pid: u32) -> String {
    match subject {
        Subject::Terminal { class, .. } => format!("{} · {name} · {pid}", class.label()),
        Subject::Beam { .. } => format!("off host · {name} · {pid}"),
        Subject::Process
        | Subject::Bus(_)
        | Subject::Storage(_)
        | Subject::Firmware(_)
        | Subject::Core(_)
        | Subject::Endpoint(_)
        | Subject::Cloud(_) => format!("{name} · {pid}"),
    }
}

/// What the open panel is tied to, for holding its side as the camera moves: the selected
/// process, the click that selected a bus, which choosing another bus from its list and
/// the bus moving with the routing both keep, the selected piece of firmware, or the
/// selected endpoint or cloud.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tie {
    Object(Selection),
    Bus(u32),
    Storage(StorageKey),
    Firmware(Piece),
    Core(u32),
    Sky(SkyPick),
}

/// What the panel's body draws.
enum Body {
    /// The process's details, or with a terminal or its beam that part's section.
    Process(ProcessId, Option<Part>),
    /// The bus's panel, as [`BusPanelCache`] holds it.
    Bus,
    /// The disk's or filesystem's panel, as [`StoragePanelCache`] holds it.
    Storage,
    /// The firmware's panel.
    Firmware(Piece),
    /// A core's panel.
    Core(Option<CorePanel>),
    /// An endpoint's or a cloud's panel.
    Sky(SkyPick),
}

/// The open panel: what it shows, its title, its body, and what it is tied to.
struct Opened {
    shown: Inspected,
    title: String,
    body: Body,
    tie: Tie,
}

/// The selected process's panel, while its tower stands.
fn opened_process(
    selection: Selection,
    towers: &Query<(&Tower, &Extent, &Name, &GlobalTransform)>,
    (terminals, beams): (&[DrawnTerminal], &[DrawnBeam]),
) -> Option<Opened> {
    let (tower, extent, name, at) = towers.get(selection.root).ok()?;
    let shown = inspected(
        selection,
        at.translation(),
        *extent,
        tower.category,
        terminals,
        beams,
    );
    let part = match shown.subject {
        Subject::Terminal { class, count } => Some(Part::Terminal(class, count)),
        Subject::Beam { count } => Some(Part::Beam(count)),
        Subject::Process
        | Subject::Bus(_)
        | Subject::Storage(_)
        | Subject::Firmware(_)
        | Subject::Core(_)
        | Subject::Endpoint(_)
        | Subject::Cloud(_) => None,
    };
    Some(Opened {
        title: title(shown.subject, name.as_str(), selection.id.pid),
        shown,
        body: Body::Process(selection.id, part),
        tie: Tie::Object(selection),
    })
}

/// The selected bus's panel, built when the selection, the routing or a tower's name changes
/// rather than every frame: its contents, and the panel it opens.
#[derive(Resource, Default)]
pub(crate) struct BusPanelCache(Option<(bus::BusPanel, Inspected, String, Tie)>);

impl BusPanelCache {
    /// The cached panel's title, while a bus panel is open.
    #[cfg(test)]
    pub(crate) fn title(&self) -> Option<&str> {
        self.0.as_ref().map(|(_, _, title, _)| title.as_str())
    }

    /// The cached panel, while a bus panel is open.
    #[cfg(test)]
    pub(crate) fn panel(&self) -> Option<&bus::BusPanel> {
        self.0.as_ref().map(|(panel, ..)| panel)
    }
}

/// Whether a tower's name changed, as when its process execs: the feed renames it in place,
/// and nothing is routed again, so the bus panel's names would go stale.
fn tower_renamed(renamed: Query<(), (Changed<Name>, With<Tower>)>) -> bool {
    !renamed.is_empty()
}

/// Rebuilds the bus panel's cache from the selected bus, once the frame's selection has
/// settled; empties it while no bus is selected or its bus is not routed.
fn cache_bus_panel(
    selected: Res<SelectedBus>,
    buses: Res<BusLines>,
    towers: Query<(&Tower, &Name)>,
    mut cache: ResMut<BusPanelCache>,
) {
    cache.0 = selected.0.and_then(|selection| {
        let i = buses.find(selection.key)?;
        let names: HashMap<ProcessId, &str> = towers
            .iter()
            .map(|(t, name)| (t.id, name.as_str()))
            .collect();
        let panel = bus::panel(&buses.0, i, selection.at, selection.chosen, |id| {
            names.get(&id).map(|n| (*n).to_owned())
        });
        let title = bus::title(&panel);
        Some((
            panel,
            inspected_bus(&buses.0[i], selection.at),
            title,
            Tie::Bus(selection.click),
        ))
    });
}

/// The selected disk's or filesystem's panel, built when the selection, storage, a disk's
/// rate or a tower's name changes: its contents and the panel it opens.
#[derive(Resource, Default)]
pub(crate) struct StoragePanelCache(Option<(StoragePanel, Inspected, StorageKey)>);

/// Rebuilds the storage panel's cache from the selected disk or filesystem; empties it while
/// none is selected or it is not drawn.
fn cache_storage_panel(
    selected: Res<SelectedStorage>,
    scene: Res<StorageScene>,
    rates: Res<DiskRates>,
    drawn: Res<DrawnStorage>,
    towers: Query<(&Tower, &Name)>,
    mut cache: ResMut<StoragePanelCache>,
) {
    cache.0 = selected.0.and_then(|key| {
        let placed = drawn.0.find(key)?;
        let names: HashMap<ProcessId, &str> = towers
            .iter()
            .map(|(t, name)| (t.id, name.as_str()))
            .collect();
        let panel = storage_panel::panel(&scene, &rates, key, |id| {
            names.get(&id).map(|n| (*n).to_owned())
        })?;
        let shown = Inspected {
            subject: Subject::Storage(key),
            anchor: placed.top(),
            bounds: (placed.lo, placed.hi),
            category: Some(STORAGE_CATEGORY),
        };
        Some((panel, shown, key))
    });
}

/// The storage category, which colours a storage object's hairline.
const STORAGE_CATEGORY: usize = 1;
/// The selected piece of firmware's panel, while it is drawn.
fn opened_firmware(piece: Piece, drawn: &DrawnFirmware) -> Option<Opened> {
    let shown = inspected_firmware(drawn.find(piece)?);
    Some(Opened {
        shown,
        title: firmware::panel::title(piece),
        body: Body::Firmware(piece),
        tie: Tie::Firmware(piece),
    })
}

/// The selected core's panel, while its core is drawn.
fn opened_core(
    number: u32,
    (cores, drawn): (&Cores, &DrawnCores),
    towers: &Query<(&Tower, &Extent, &Name, &GlobalTransform)>,
) -> Option<Opened> {
    let pyramid = drawn.get(number)?;
    let name = |id: ProcessId| {
        towers
            .iter()
            .find(|(t, ..)| t.id == id)
            .map(|(_, _, name, _)| name.as_str().to_owned())
    };
    Some(Opened {
        shown: inspected_core(pyramid),
        title: CorePanel::title(number),
        body: Body::Core(CorePanel::of(cores, number, name)),
        tie: Tie::Core(number),
    })
}

/// The selected endpoint's or cloud's panel, while it is drawn.
fn opened_sky(pick: SkyPick, sky: &DrawnSky) -> Option<Opened> {
    let (subject, anchor, bounds, title) = match pick {
        SkyPick::Endpoint(id) => {
            let e = sky.endpoint(id)?;
            (
                Subject::Endpoint(id),
                e.vertex,
                e.bounds(),
                sky::endpoint_title(e),
            )
        }
        SkyPick::Cloud(key) => {
            let c = sky.cloud(key)?;
            let anchor = c.anchor(sky.deck, sky.square);
            let (lo, hi) = c.squares.iter().fold((anchor, anchor), |(lo, hi), s| {
                let o = s.cell.as_vec2() * sky.square;
                let far = o + Vec2::splat(sky.square);
                (
                    lo.min(Vec3::new(o.x, sky.deck, o.y)),
                    hi.max(Vec3::new(far.x, sky.deck, far.y)),
                )
            });
            (Subject::Cloud(key), anchor, (lo, hi), sky::cloud_title(key))
        }
    };
    Some(Opened {
        shown: Inspected {
            subject,
            anchor,
            bounds,
            category: None,
        },
        title,
        body: Body::Sky(pick),
        tie: Tie::Sky(pick),
    })
}

/// Every slot's selection, as the inspector reads it.
type SlotsRead<'a> = (
    &'a Selected,
    &'a BusPanelCache,
    &'a StoragePanelCache,
    (&'a SelectedFirmware, &'a DrawnFirmware),
    (&'a SelectedCore, &'a Cores, &'a DrawnCores),
    (&'a SelectedSky, &'a DrawnSky),
);

/// The open panels, one for each slot that holds a selection, in [`Panel::ALL`]'s order.
fn opened(
    (selected, cache, stored, firmware, (core, cores, drawn_cores), sky): SlotsRead,
    towers: &Query<(&Tower, &Extent, &Name, &GlobalTransform)>,
    drawn: (&[DrawnTerminal], &[DrawnBeam]),
) -> Vec<(Panel, Opened)> {
    Panel::ALL
        .into_iter()
        .filter_map(|panel| {
            let opened = match panel {
                Panel::Process => selected.0.and_then(|s| opened_process(s, towers, drawn)),
                Panel::Bus => cache.0.as_ref().map(|(_, shown, title, tie)| Opened {
                    shown: *shown,
                    title: title.clone(),
                    body: Body::Bus,
                    tie: *tie,
                }),
                Panel::Storage => stored.0.as_ref().map(|(panel, shown, key)| Opened {
                    shown: *shown,
                    title: panel.title.clone(),
                    body: Body::Storage,
                    tie: Tie::Storage(*key),
                }),
                Panel::Firmware => firmware.0.0.and_then(|p| opened_firmware(p, firmware.1)),
                Panel::Core => core
                    .0
                    .and_then(|n| opened_core(n, (cores, drawn_cores), towers)),
                Panel::Sky => sky.0.0.and_then(|pick| opened_sky(pick, sky.1)),
            }?;
            Some((panel, opened))
        })
        .collect()
}

/// Empties the bus panel's filter when a different stretch is clicked; choosing a bus from
/// its list keeps the clicked point, and so the filter.
fn clear_filter(
    selected: Res<SelectedBus>,
    mut filter: ResMut<BusFilter>,
    mut last: Local<Option<u32>>,
) {
    let click = selected.0.map(|s| s.click);
    if click != *last && !filter.0.is_empty() {
        filter.0.clear();
    }
    *last = click;
}

/// What the firmware's panel reads: its selection, the pieces as drawn, what the collector
/// read, and the floor that may hide it.
type FirmwareView<'w> = (
    Res<'w, SelectedFirmware>,
    Res<'w, DrawnFirmware>,
    Res<'w, FirmwareInfo>,
    Res<'w, FloorBounds>,
);

/// What a core's panel reads: its selection, the cores the feed sent, and the cores as drawn.
type CoreView<'w> = (Res<'w, SelectedCore>, Res<'w, Cores>, Res<'w, DrawnCores>);

/// What the process's, bus's, storage object's and sky's panels read.
type PanelSlots<'w> = (
    Res<'w, Selected>,
    Res<'w, BusPanelCache>,
    Res<'w, StoragePanelCache>,
    Res<'w, SelectedSky>,
    Res<'w, DrawnSky>,
);

#[allow(clippy::too_many_arguments, clippy::too_many_lines)] // places and draws every slot's panel
fn show(
    mut contexts: EguiContexts,
    (selected, cache, stored, picked, sky): PanelSlots,
    (time, table): (Res<Time>, Res<SkyTable>),
    (mut docked, mut reserved, mut filter): (ResMut<Docked>, ResMut<Reserved>, ResMut<BusFilter>),
    link: Res<Link>,
    cameras: Query<(&Camera, &GlobalTransform), With<OrbitCamera>>,
    towers: Query<(&Tower, &Extent, &Name, &GlobalTransform)>,
    (terminals, beams): (Res<DrawnTerminals>, Res<DrawnBeams>),
    (selected_firmware, firmware, info, bounds): FirmwareView,
    (core, cores, drawn_cores): CoreView,
    mut requests: MessageWriter<SelectRequest>,
    mut held: Local<HashMap<Panel, (Tie, Side)>>,
) -> Result {
    reserved.0.clear();
    let core_view = (&*core, &*cores, &*drawn_cores);
    let shown_firmware = (&*selected_firmware, &*firmware);
    let sky_view = (&*picked, &*sky);
    let slots = (
        &*selected,
        &*cache,
        &*stored,
        shown_firmware,
        core_view,
        sky_view,
    );
    let opened = opened(slots, &towers, (&terminals.0, &beams.0));
    held.retain(|panel, _| opened.iter().any(|(p, _)| p == panel));
    if opened.is_empty() {
        return Ok(());
    }
    let Ok((camera, view)) = cameras.single() else {
        return Ok(());
    };
    let Some(viewport) = camera.logical_viewport_rect() else {
        return Ok(());
    };
    let ctx = contexts.ctx_mut()?;
    // egui's points are logical pixels divided by its zoom factor.
    let zoom = ctx.zoom_factor();
    let boxes: Vec<(Vec3, Vec3)> = towers
        .iter()
        .map(|(_, size, _, t)| tower_box(t.translation(), *size))
        .collect();
    let measured = measured(ctx, &opened, zoom);
    let column = docked.0.then(|| {
        let sizes: Vec<Vec2> = measured.iter().map(|&(_, size)| size).collect();
        place::dock_column(&sizes, viewport)
    });
    let floating_tallest = viewport.height() - 2.0 * place::EDGE_PX;
    for (n, (panel, opened)) in opened.into_iter().enumerate() {
        let shown = opened.shown;
        let sight = sight_of(camera, view, shown.anchor, viewport);
        let hid = matches!(sight, Sight::In(_))
            && blocked(view.translation(), shown.anchor, &boxes, &bounds);
        let (id, size_px) = measured[n];
        let (rect, tallest) = if let Some(column) = &column {
            column[n]
        } else {
            let keep = held
                .get(&panel)
                .filter(|(tie, _)| *tie == opened.tie)
                .map(|&(_, side)| side);
            let spot = spot_of(camera, view, sight, shown.bounds, viewport);
            let land = LAND_PT * zoom;
            let (rect, side) = place::place(spot, size_px, viewport, land, keep, &reserved.0);
            held.insert(panel, (opened.tie, side));
            (rect, floating_tallest)
        };
        let frame = Frame {
            id,
            title: opened.title,
            at: egui::pos2(rect.min.x / zoom, rect.min.y / zoom),
            tallest: tallest / zoom,
            docked: docked.0,
        };
        let mut carried = None;
        let (response, open, toggle) = window(ctx, frame, |ui| match &opened.body {
            Body::Process(id, part) => details::contents(ui, &link, *id, *part, &table),
            Body::Bus => {
                if let Some((panel, ..)) = &cache.0 {
                    carried = bus::contents(ui, panel, &mut filter.0);
                }
            }
            Body::Storage => {
                if let Some((panel, ..)) = &stored.0 {
                    storage_panel::contents(ui, panel);
                }
            }
            Body::Firmware(piece) => firmware::panel::contents(ui, *piece, info.0.as_ref()),
            Body::Core(panel) => core_panel::contents(ui, panel.as_ref()),
            Body::Sky(pick) => sky_body(ui, *pick, &sky, &towers, time.elapsed_secs_f64()),
        });
        if toggle {
            docked.0 = !docked.0;
        }
        if let Some(key) = carried {
            requests.write(SelectRequest::Carried(key));
        }
        if !open {
            requests.write(SelectRequest::Close(panel));
        }
        let Some(response) = response else {
            continue;
        };
        let drawn = response.rect;
        let on = Rect::new(drawn.min.x, drawn.min.y, drawn.max.x, drawn.max.y);
        // Reserved even where egui drew it elsewhere than asked, so the next keeps off it.
        reserved
            .0
            .push(Rect::from_corners(on.min * zoom, on.max * zoom));
        ctx.layer_painter(response.layer_id).extend(hairline(
            on,
            sight.scaled(1.0 / zoom),
            hid,
            color32(shown.color(), LEADER_ALPHA),
        ));
    }
    Ok(())
}

/// An endpoint's or a cloud's panel body, at viewer time `now`.
fn sky_body(
    ui: &mut egui::Ui,
    pick: SkyPick,
    drawn: &DrawnSky,
    towers: &Query<(&Tower, &Extent, &Name, &GlobalTransform)>,
    now: f64,
) {
    match pick {
        SkyPick::Endpoint(id) => {
            if let Some(e) = drawn.endpoint(id) {
                let name = |p: ProcessId| {
                    towers
                        .iter()
                        .find(|(t, ..)| t.id == p)
                        .map(|(_, _, n, _)| n.as_str().to_owned())
                };
                sky::contents(ui, sky::endpoint_text(e, now, name), "Processes connected");
            }
        }
        SkyPick::Cloud(key) => {
            if let Some(c) = drawn.cloud(key) {
                sky::contents(ui, sky::cloud_text(c), "Squares by address block");
            }
        }
    }
}

/// What the floating panel stands beside in `viewport`: the anchor where it is seen, or the
/// window's edge toward it, and the part in the window of the outline on screen of the box
/// `bounds` around it. The outline is clipped rather than dropped as the anchor crosses the
/// edge, so the panel moves on without a jump; with none of it in the window, the anchor
/// stands for it.
fn spot_of(
    camera: &Camera,
    view: &GlobalTransform,
    sight: Sight,
    bounds: (Vec3, Vec3),
    viewport: Rect,
) -> Spot {
    let at = sight.point();
    let seen = outline(camera, view, bounds)
        .map(|o| o.intersect(viewport))
        .filter(|o| !o.is_empty());
    Spot {
        anchor: at,
        object: seen.map_or(Rect::from_center_size(at, Vec2::ZERO), |o| {
            o.union_point(at)
        }),
    }
}

/// The panel's window as this frame draws it, in egui's points.
struct Frame {
    id: egui::Id,
    title: String,
    /// Its top left corner.
    at: egui::Pos2,
    /// The most the whole window may take in height; its contents scroll past what that
    /// leaves beside the title and dock button.
    tallest: f32,
    docked: bool,
}

/// Draws the panel's window: its title and close button, its dock button, and `body` in a
/// scroll area. Returns its response, whether it is still open, and whether its dock button
/// was clicked.
///
/// The scroll area takes what `frame.tallest` leaves past the window's chrome, its title bar,
/// dock button and margins, as measured when the window was last drawn, or [`CHROME_PT`]
/// before then.
fn window(
    ctx: &egui::Context,
    frame: Frame,
    body: impl FnOnce(&mut egui::Ui),
) -> (Option<egui::Response>, bool, bool) {
    let chrome_id = frame.id.with("chrome");
    let chrome = ctx
        .data(|d| d.get_temp::<f32>(chrome_id))
        .unwrap_or(CHROME_PT);
    let (mut open, mut toggle, mut contents) = (true, false, None);
    let shown = egui::Window::new(frame.title)
        .id(frame.id)
        .fixed_pos(frame.at)
        .auto_sized()
        .collapsible(false)
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_width(details::PANEL_WIDTH);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if frame.docked { "float" } else { "dock" };
                    toggle = ui
                        .small_button(label)
                        .on_hover_text(format!("{label} the panel ({DOCK_KEY:?})"))
                        .clicked();
                });
            });
            let scrolled = egui::ScrollArea::vertical()
                .max_height((frame.tallest - chrome).max(0.0))
                .show(ui, body);
            contents = Some(scrolled.inner_rect.height());
        });
    if let (Some(shown), Some(contents)) = (&shown, contents) {
        let measured = shown.response.rect.height() - contents;
        ctx.data_mut(|d| d.insert_temp(chrome_id, measured));
    }
    (shown.map(|r| r.response), open, toggle)
}

/// The hairline from `panel` to `sight`, all in points: #40's leader and a dot to an anchor
/// in view, dashed with the dot hollow when it is `hidden`; to the window's edge with an
/// arrowhead when the anchor is out of view.
fn hairline(panel: Rect, sight: Sight, hidden: bool, color: egui::Color32) -> Vec<egui::Shape> {
    let stroke = egui::Stroke::new(LEADER_WIDTH, color);
    let pos = |v: Vec2| egui::pos2(v.x, v.y);
    let at = sight.point();
    let path = place::leader(at, place::landing(panel, at, LAND_PT)).map(pos);
    match sight {
        Sight::In(_) if hidden => {
            let mut shapes = egui::Shape::dashed_line(&path, stroke, DASH_PT, DASH_GAP_PT);
            shapes.push(egui::Shape::circle_stroke(pos(at), DOT_RADIUS, stroke));
            shapes
        }
        Sight::In(_) => vec![
            egui::Shape::line(path.to_vec(), stroke),
            egui::Shape::circle_filled(pos(at), DOT_RADIUS, color),
        ],
        Sight::Out { toward, .. } => {
            let side = toward.perp() * ARROW_PT * 0.45;
            let base = at - toward * ARROW_PT;
            vec![
                egui::Shape::line(path.to_vec(), stroke),
                egui::Shape::convex_polygon(
                    vec![pos(at), pos(base + side), pos(base - side)],
                    color,
                    egui::Stroke::NONE,
                ),
            ]
        }
    }
}

#[cfg(test)]
mod tests;
