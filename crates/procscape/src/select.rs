//! Selecting a tower, a terminal, a beam, a disk or filesystem, a piece of firmware, a core, a
//! bus, an endpoint or a cloud (SPEC §15, ADR-309, ADR-311, ADR-307 decision 1).
//!
//! A left click whose pointer stays within 5 pixels of where it was pressed selects the nearest
//! tower, terminal end-piece, beam, piece of firmware, core, bus, endpoint or cloud under the
//! pointer ([`pick`]); a drag orbits instead. Objects below the floor (the cores, the storage
//! stratum's disks and filesystems, the firmware) are picked only where the floor does not hide
//! them: from below, as in fly mode, or past the floor's edges. A disk or filesystem is what a
//! click from below the floor meets first, and from above what a click that meets nothing else
//! lands on. Each is selected in a slot of its own ([`SelectedCore`], [`SelectedStorage`],
//! [`SelectedFirmware`]), an object independent of the process selection. A terminal or a beam
//! selects its process with itself in [`Focus`], so its own panel opens (ADR-309). A bus is
//! selected in a slot of its own ([`SelectedBus`], [`bus`]), at the point on its centreline the
//! click was nearest, where its panel's hairline ends. An endpoint or a cloud is selected in the
//! sky's slot ([`SelectedSky`]). Each [`Panel`] keeps its own selection, so the panels stand open
//! together (ADR-311, which amends ADR-309's one panel at a time). A click on empty floor clears
//! every slot; `Esc` while orbiting closes one, the sky's, then the firmware's, then the core's,
//! then the storage object's, then the bus's, then the process's; a panel's close button closes
//! its own. The selected process exiting, the selected bus's stretch no longer being routed, or
//! the selected core, storage object, endpoint or cloud no longer being drawn, clears its slot.
//! A press is dropped on any frame the camera flies or the pointer is over an egui area, so a
//! click never reaches the scene through a panel or out of fly mode, and `Esc` is left alone
//! while a panel has the keyboard. Clicks, `Esc`, the panels and the dev socket all go through
//! [`SelectRequest`], so they share one path.
//!
//! The selected tower is outlined by a wireframe box a little larger than the tower. The
//! outline is one retained gizmo built once; selecting moves and scales it. Retained gizmos
//! draw regardless of [`Visibility`], so the outline is hidden by removing its [`Gizmo`], which
//! happens only when the selection changes. The selected buses change colour along their
//! whole routes ([`highlight`]).

use bevy::{gizmos::retained::Gizmo, prelude::*};
use procscape_protocol::ProcessId;

use crate::{
    beams::{DrawnBeam, DrawnBeams},
    buses::{
        BusesRouted,
        lines::{self, BusLines},
    },
    camera::{CameraControl, OrbitCamera, keyboard_free, not_flying},
    cores::{CoresDrawn, DrawnCores},
    firmware::{DrawnFirmware, Piece, SelectedFirmware},
    palette,
    routes::{BusKey, Kind},
    scene::FloorBounds,
    sky::{CloudKey, DrawnSky},
    storage::{DrawnStorage, SelectedStorage, StorageKey},
    strata::{hidden_by_floor, ray_crosses_floor},
    terminals::{Class, DrawnTerminal, DrawnTerminals},
    towers::{Extent, FeedApplied, Tower},
};

pub mod bus;
pub mod highlight;
mod pick;

use bus::HeldBuses;
pub(crate) use bus::bus_between;
pub use bus::{BusSelection, SelectedBus};
use pick::{
    Slab, Standing, Target, beam_selection, click, pixel_reach, storage_at, target_at,
    terminal_selection,
};
pub(crate) use pick::{enter, tower_box};

/// How far the outline stands off the tower on every side.
const OUTLINE_MARGIN: f32 = 0.3;
/// How far the outline's base hovers above the tower's floor, so its bottom edges are never
/// buried in it.
const OUTLINE_LIFT: f32 = 0.1;
/// Outline line width, in pixels.
const OUTLINE_WIDTH: f32 = 2.0;

/// The selected tower.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selected(pub Option<Selection>);

/// The selected core, by its CPU's number.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectedCore(pub Option<u32>);

/// A selected process, the root entity of its tower, and what of it is inspected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    /// The process.
    pub id: ProcessId,
    /// Its tower's root.
    pub root: Entity,
    /// The object whose panel opens: the process's tower, one of its terminals, or its beam.
    pub focus: Focus,
}

/// What the click that made a selection landed on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Focus {
    /// The tower: the process's own panel.
    #[default]
    Process,
    /// The process's terminal of this class: that terminal's panel.
    Terminal(Class),
    /// The process's beam: its off-host connections' panel.
    Beam,
}

/// A panel slot: each holds its own selection, and its panel stands open beside the others'.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Panel {
    /// The selected process, one of its terminals or its beam ([`Selected`]).
    Process,
    /// The selected bus ([`SelectedBus`]).
    Bus,
    /// The selected disk or filesystem ([`SelectedStorage`]).
    Storage,
    /// The selected piece of firmware ([`SelectedFirmware`]).
    Firmware,
    /// The selected core ([`SelectedCore`]).
    Core,
    /// The selected endpoint or cloud ([`SelectedSky`]).
    Sky,
}

impl Panel {
    /// Every slot, in the order their panels are placed and docked.
    pub const ALL: [Self; 6] = [
        Self::Process,
        Self::Bus,
        Self::Storage,
        Self::Firmware,
        Self::Core,
        Self::Sky,
    ];
    /// Every slot, in the order `Esc` closes them: the independent objects' before the
    /// process's.
    const ESCAPE: [Self; 6] = [
        Self::Sky,
        Self::Firmware,
        Self::Core,
        Self::Storage,
        Self::Bus,
        Self::Process,
    ];
}

/// What of the sky is selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkyPick {
    /// An endpoint, by its id in the table.
    Endpoint(u32),
    /// A cloud, by its key.
    Cloud(CloudKey),
}

/// The selected endpoint or cloud.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectedSky(pub Option<SkyPick>);

/// A change to the selection.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub enum SelectRequest {
    /// Select the tower, terminal, beam, disk or filesystem, piece of firmware, core or bus
    /// under this viewport point, in logical pixels, in its slot, or clear every slot when there
    /// is none.
    At(Vec2),
    /// Select the tower of the process with this PID; nothing changes when none stands.
    #[cfg_attr(not(feature = "dev"), allow(dead_code))] // only the dev socket selects by PID
    Pid(u32),
    /// Select the terminal of this class of the process with this PID; nothing changes when
    /// none is drawn.
    #[cfg_attr(not(feature = "dev"), allow(dead_code))] // only the dev socket selects by PID
    Terminal(u32, Class),
    /// Select the beam of the process with this PID; nothing changes when none is drawn.
    #[cfg_attr(not(feature = "dev"), allow(dead_code))] // only the dev socket selects by PID
    Beam(u32),
    /// Select the bus between the processes with these PIDs, in either order, of this kind or
    /// else the first routed, tied at the middle of its route; nothing changes when none is
    /// routed.
    #[cfg_attr(not(feature = "dev"), allow(dead_code))] // only the dev socket selects by PID
    Bus(u32, u32, Option<Kind>),
    /// Select this disk or filesystem; nothing changes when it is not drawn.
    #[cfg_attr(not(feature = "dev"), allow(dead_code))] // only the dev socket selects by key
    Storage(StorageKey),
    /// Select this piece of firmware; nothing changes when it is not drawn.
    #[cfg_attr(not(feature = "dev"), allow(dead_code))] // only the dev socket names a piece
    Firmware(Piece),
    /// Select the core of the CPU with this number; nothing changes when none is drawn.
    #[cfg_attr(not(feature = "dev"), allow(dead_code))] // only the dev socket names a CPU
    Core(u32),
    /// Select this endpoint or cloud; nothing changes when it is not drawn.
    #[cfg_attr(not(feature = "dev"), allow(dead_code))] // only the dev socket selects by id
    Sky(SkyPick),
    /// Select this bus where the selected bus is tied, as a trunk's list in the bus's panel
    /// does: the buses a trunk carries share its centreline there. Nothing changes when no
    /// bus is selected or this one is not routed.
    Carried(BusKey),
    /// Close this panel, clearing its slot.
    Close(Panel),
    /// Close the first open panel in `Esc`'s order: the bus's before the process's.
    Escape,
    /// Clear every slot.
    #[cfg_attr(not(feature = "dev"), allow(dead_code))]
    // a click on empty floor clears directly
    Clear,
}

/// The tower outline: a unit wireframe cube, drawn while its entity carries a [`Gizmo`].
#[derive(Component)]
struct Outline(Handle<GizmoAsset>);

/// The systems that settle each frame's selection: whatever reads the selection as settled
/// for the frame runs after them.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct SelectionSettled;

/// Selection by click, `Esc` or request, and the tower's outline.
pub struct SelectPlugin;

impl Plugin for SelectPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Selected>()
            .init_resource::<SelectedBus>()
            .init_resource::<SelectedFirmware>()
            .init_resource::<SelectedCore>()
            .init_resource::<SelectedStorage>()
            .init_resource::<DrawnStorage>()
            .init_resource::<DrawnFirmware>()
            .init_resource::<SelectedSky>()
            .init_resource::<DrawnSky>()
            .init_resource::<HeldBuses>()
            .init_resource::<DrawnTerminals>()
            .init_resource::<DrawnBeams>()
            .init_resource::<DrawnCores>()
            .init_resource::<FloorBounds>()
            .add_message::<SelectRequest>()
            .add_systems(Startup, spawn_outline)
            .add_systems(
                Update,
                (
                    // `Esc` while flying is the camera's: it leaves fly mode.
                    clear_on_escape.run_if(not_flying).run_if(keyboard_free),
                    click,
                    apply_requests,
                )
                    .chain()
                    .before(CameraControl)
                    .before(CoresDrawn)
                    // Towers spawned by this frame's feed have no transform to pick by yet.
                    .before(FeedApplied),
            )
            .add_systems(
                Update,
                (
                    bus::follow_bus.run_if(
                        resource_changed::<SelectedBus>.or_else(resource_changed::<BusLines>),
                    ),
                    // In the update that changes them, before bounds and visibility are
                    // computed, so the highlight never misses a frame.
                    highlight::highlight.run_if(
                        resource_changed::<SelectedBus>.or_else(resource_changed::<BusLines>),
                    ),
                    forget_sky.run_if(resource_changed::<DrawnSky>),
                )
                    .chain()
                    .after(BusesRouted)
                    .after(apply_requests)
                    .in_set(SelectionSettled),
            )
            .add_systems(Update, forget_core.after(CoresDrawn))
            .add_systems(
                PostUpdate,
                outline.before(bevy::transform::TransformSystems::Propagate),
            );
    }
}

fn clear_on_escape(keys: Res<ButtonInput<KeyCode>>, mut requests: MessageWriter<SelectRequest>) {
    if keys.just_pressed(KeyCode::Escape) {
        requests.write(SelectRequest::Escape);
    }
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)] // one arm per request
fn apply_requests(
    mut requests: MessageReader<SelectRequest>,
    mut slots: Slots,
    cameras: Query<(&Camera, &GlobalTransform), With<OrbitCamera>>,
    towers: Query<(Entity, &Tower, &Extent, &GlobalTransform)>,
    (terminals, beams, sky): (Res<DrawnTerminals>, Res<DrawnBeams>, Res<DrawnSky>),
    below: (Res<DrawnStorage>, Res<DrawnFirmware>, Res<DrawnCores>),
    bounds: Res<FloorBounds>,
    buses: Res<BusLines>,
    mut clicks: Local<u32>,
    mut held: ResMut<HeldBuses>,
) {
    let standing = || -> Vec<Standing> {
        towers
            .iter()
            .map(|(root, tower, size, t)| (root, tower.id, t.translation(), *size))
            .collect()
    };
    let (storage, firmware, cores) = below;
    for request in requests.read() {
        let next = match *request {
            SelectRequest::At(at) => {
                let Ok((camera, view)) = cameras.single() else {
                    continue;
                };
                let Ok(ray) = camera.viewport_to_world(view, at) else {
                    continue;
                };
                let per_px = pixel_reach(camera, view, at, ray);
                let drawn = (&terminals.0[..], &beams.0[..], &buses.0[..]);
                let below = (&*storage, &*firmware, &*cores, &*bounds);
                match clicked(ray, per_px, &standing(), drawn, below, &sky) {
                    Some(Target::Bus(bus)) => {
                        *clicks = clicks.wrapping_add(1);
                        Some(Target::Bus(BusSelection {
                            click: *clicks,
                            ..bus
                        }))
                    }
                    other => other,
                }
            }
            SelectRequest::Pid(pid) => {
                let Some((root, tower, ..)) = towers.iter().find(|(_, t, ..)| t.id.pid == pid)
                else {
                    continue;
                };
                Some(Target::Object(Selection {
                    id: tower.id,
                    root,
                    focus: Focus::Process,
                }))
            }
            SelectRequest::Terminal(..) | SelectRequest::Beam(_) => {
                let Some(next) = part_selection(*request, &standing(), &terminals.0, &beams.0)
                else {
                    continue;
                };
                Some(Target::Object(next))
            }
            SelectRequest::Bus(p, q, kind) => {
                let Some(next) = bus_between(&buses.0, p, q, kind) else {
                    continue;
                };
                *clicks = clicks.wrapping_add(1);
                Some(Target::Bus(BusSelection {
                    click: *clicks,
                    ..next
                }))
            }
            SelectRequest::Storage(key) if storage.0.find(key).is_some() => {
                Some(Target::Storage(key))
            }
            SelectRequest::Firmware(piece) if firmware.find(piece).is_some() => {
                Some(Target::Firmware(piece))
            }
            SelectRequest::Core(n) if cores.get(n).is_some() => Some(Target::Core(n)),
            SelectRequest::Storage(_) | SelectRequest::Firmware(_) | SelectRequest::Core(_) => {
                continue;
            }
            SelectRequest::Carried(key) => {
                let (Some(current), Some(i)) = (slots.bus.0, buses.find(key)) else {
                    continue;
                };
                Some(Target::Bus(BusSelection {
                    key,
                    at: lines::nearest(&buses.0[i], current.at),
                    chosen: true,
                    ..current
                }))
            }
            SelectRequest::Sky(pick) => {
                let drawn = match pick {
                    SkyPick::Endpoint(id) => sky.endpoint(id).is_some(),
                    SkyPick::Cloud(key) => sky.cloud(key).is_some(),
                };
                if !drawn {
                    continue;
                }
                Some(Target::Sky(pick))
            }
            SelectRequest::Close(panel) => {
                slots.close(panel);
                continue;
            }
            SelectRequest::Escape => {
                slots.escape();
                continue;
            }
            SelectRequest::Clear => None,
        };
        if let Some(Target::Bus(b)) = next {
            // What it holds on the routing the click was made on, before this frame's routing
            // pass can move it.
            held.set_if_neq(HeldBuses::of(Some(b), &buses));
        }
        slots.take(next);
    }
}

/// What a click along `ray` selects among what is drawn; the floor hides the cores, the
/// storage stratum and the firmware below it from a ray that crosses it. From below the floor
/// looking down, the storage stratum is nearest; from above, a click that meets nothing over
/// the floor lands on it only where the floor does not hide it.
fn clicked(
    ray: Ray3d,
    per_px: f32,
    towers: &[Standing],
    (terminals, beams, buses): (&[DrawnTerminal], &[DrawnBeam], &[lines::BusLine]),
    (storage, firmware, cores, bounds): (&DrawnStorage, &DrawnFirmware, &DrawnCores, &FloorBounds),
    sky: &DrawnSky,
) -> Option<Target> {
    let slabs = seen_firmware(firmware, ray.origin, bounds);
    let hidden = ray_crosses_floor(ray, bounds);
    let cores = if hidden { &[][..] } else { &cores.0[..] };
    let object = target_at(
        ray, per_px, towers, terminals, beams, &slabs, buses, cores, sky,
    );
    let below = ray.origin.y < 0.0 && ray.direction.y < 0.0;
    match (object, storage_at(ray, &storage.0.placed)) {
        (_, Some(key)) if below => Some(Target::Storage(key)),
        (None, Some(key)) if !hidden => Some(Target::Storage(key)),
        (object, _) => object,
    }
}

/// The pieces of firmware a click from `eye` may pick: those the floor does not hide.
fn seen_firmware(firmware: &DrawnFirmware, eye: Vec3, bounds: &FloorBounds) -> Vec<Slab> {
    let (centre, half) = bounds.floor();
    firmware
        .0
        .iter()
        .filter(|p| !hidden_by_floor(eye, p.top(), centre, half))
        .map(|p| {
            let (lo, hi) = p.bounds();
            (p.piece, lo, hi)
        })
        .collect()
}

/// Every panel slot's selection.
#[derive(bevy::ecs::system::SystemParam)]
struct Slots<'w> {
    process: ResMut<'w, Selected>,
    bus: ResMut<'w, SelectedBus>,
    storage: ResMut<'w, SelectedStorage>,
    firmware: ResMut<'w, SelectedFirmware>,
    core: ResMut<'w, SelectedCore>,
    sky: ResMut<'w, SelectedSky>,
}

impl Slots<'_> {
    /// Puts `target` in its slot, or clears every slot when there is none.
    fn take(&mut self, target: Option<Target>) {
        match target {
            Some(Target::Object(s)) => {
                self.process.set_if_neq(Selected(Some(s)));
            }
            Some(Target::Bus(b)) => {
                self.bus.set_if_neq(SelectedBus(Some(b)));
            }
            Some(Target::Storage(key)) => {
                self.storage.set_if_neq(SelectedStorage(Some(key)));
            }
            Some(Target::Firmware(piece)) => {
                self.firmware.set_if_neq(SelectedFirmware(Some(piece)));
            }
            Some(Target::Core(number)) => {
                self.core.set_if_neq(SelectedCore(Some(number)));
            }
            Some(Target::Sky(pick)) => {
                self.sky.set_if_neq(SelectedSky(Some(pick)));
            }
            None => {
                for panel in Panel::ALL {
                    self.close(panel);
                }
            }
        }
    }

    /// Whether `panel`'s slot holds a selection.
    fn open(&self, panel: Panel) -> bool {
        match panel {
            Panel::Process => self.process.0.is_some(),
            Panel::Bus => self.bus.0.is_some(),
            Panel::Storage => self.storage.0.is_some(),
            Panel::Firmware => self.firmware.0.is_some(),
            Panel::Core => self.core.0.is_some(),
            Panel::Sky => self.sky.0.is_some(),
        }
    }

    /// Closes the first open panel in `Esc`'s order.
    fn escape(&mut self) {
        if let Some(panel) = Panel::ESCAPE.into_iter().find(|&p| self.open(p)) {
            self.close(panel);
        }
    }

    /// Clears `panel`'s slot.
    fn close(&mut self, panel: Panel) {
        match panel {
            Panel::Process => {
                self.process.set_if_neq(Selected(None));
            }
            Panel::Bus => {
                self.bus.set_if_neq(SelectedBus(None));
            }
            Panel::Storage => {
                self.storage.set_if_neq(SelectedStorage(None));
            }
            Panel::Firmware => {
                self.firmware.set_if_neq(SelectedFirmware(None));
            }
            Panel::Core => {
                self.core.set_if_neq(SelectedCore(None));
            }
            Panel::Sky => {
                self.sky.set_if_neq(SelectedSky(None));
            }
        }
    }
}

/// Clears the core's slot once its core is no longer drawn.
fn forget_core(cores: Res<DrawnCores>, mut selected: ResMut<SelectedCore>) {
    if selected.0.is_some_and(|n| cores.get(n).is_none()) {
        selected.0 = None;
    }
}

/// The selection a request for a process's terminal or beam names, while that part is drawn
/// and its tower stands.
fn part_selection(
    request: SelectRequest,
    towers: &[Standing],
    terminals: &[DrawnTerminal],
    beams: &[DrawnBeam],
) -> Option<Selection> {
    match request {
        SelectRequest::Terminal(pid, class) => {
            let t = terminals
                .iter()
                .find(|t| t.id.pid == pid && t.class == class)?;
            terminal_selection(towers, t.id, class)
        }
        SelectRequest::Beam(pid) => {
            let b = beams.iter().find(|b| b.id.pid == pid)?;
            beam_selection(towers, b.id)
        }
        _ => None,
    }
}

/// Clears the sky's slot once its endpoint or cloud is no longer drawn.
fn forget_sky(sky: Res<DrawnSky>, mut picked: ResMut<SelectedSky>) {
    let gone = match picked.0 {
        Some(SkyPick::Endpoint(id)) => sky.endpoint(id).is_none(),
        Some(SkyPick::Cloud(key)) => sky.cloud(key).is_none(),
        None => false,
    };
    if gone {
        picked.0 = None;
    }
}
fn spawn_outline(mut commands: Commands, mut assets: ResMut<Assets<GizmoAsset>>) {
    let mut cube = GizmoAsset::default();
    cube.cube(Transform::IDENTITY, palette::SELECTION);
    commands.spawn((Outline(assets.add(cube)), Transform::default()));
}

/// The outline's transform around a tower of `size` standing at `ground`: a unit cube scaled
/// to stand [`OUTLINE_MARGIN`] clear of the tower's sides and top, its base
/// [`OUTLINE_LIFT`] above the floor.
fn around(ground: Vec3, size: Extent) -> Transform {
    let (bottom, top) = (OUTLINE_LIFT, size.height + OUTLINE_MARGIN);
    let across = size.width + 2.0 * OUTLINE_MARGIN;
    Transform::from_translation(ground + Vec3::Y * (bottom + top) * 0.5).with_scale(Vec3::new(
        across,
        top - bottom,
        across,
    ))
}

/// Keeps the outline on the selected tower, and clears the selection once its tower is gone.
/// Tower roots have no parent, so their transform is where they stand.
fn outline(
    mut commands: Commands,
    mut selected: ResMut<Selected>,
    roots: Query<(&Extent, &Transform), Without<Outline>>,
    mut outlines: Query<(Entity, &Outline, &mut Transform, Has<Gizmo>)>,
) {
    let Ok((entity, outline, mut transform, drawn)) = outlines.single_mut() else {
        return;
    };
    let mut shown = false;
    if let Some(selection) = selected.0 {
        if let Ok((size, at)) = roots.get(selection.root) {
            transform.set_if_neq(around(at.translation, *size));
            shown = true;
        } else {
            selected.0 = None;
        }
    }
    if shown && !drawn {
        commands.entity(entity).insert(Gizmo {
            handle: outline.0.clone(),
            line_config: GizmoLineConfig {
                width: OUTLINE_WIDTH,
                ..default()
            },
            ..default()
        });
    } else if drawn && !shown {
        commands.entity(entity).remove::<Gizmo>();
    }
}

#[cfg(test)]
mod tests;
