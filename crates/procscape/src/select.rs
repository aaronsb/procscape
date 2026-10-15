//! Selecting a tower, a terminal or a bus (SPEC §15, ADR-309).
//!
//! A left click whose pointer stays within 5 pixels of where it was pressed selects the
//! nearest tower, terminal end-piece or bus under the pointer; a drag orbits instead. A
//! terminal selects its process with the terminal in [`Focus`], so its own panel opens
//! (ADR-309). A bus is selected in a slot of its own ([`SelectedBus`]), at the point on its
//! centreline the click was nearest, where its panel's hairline ends. Each [`Panel`] keeps its
//! own selection: selecting a bus leaves the selected process and its panel open, and
//! selecting a process leaves the bus, so their panels stand open together. This departs
//! from ADR-309's one panel at a time, at the operator's direction. A click on empty floor
//! clears every slot; `Esc` while orbiting closes one, the bus's before the process's; a
//! panel's close button closes its own. The selected process exiting, or the selected bus no
//! longer being routed, clears its slot. A press is dropped on any frame the camera flies or
//! the pointer is over an egui area, so a click never reaches the scene through a panel or
//! out of fly mode. Clicks, `Esc`, the panels and the dev socket all go through
//! [`SelectRequest`], so they share one path.
//!
//! Picking tests the pointer's ray against each tower's box: its footprint by its widest box,
//! from its floor to the top of its lid as drawn ([`Extent`]), wherever it stands now, so a
//! tower on an upper floor or mid-glide picks where it is drawn; against each terminal's
//! end-piece as drawn ([`DrawnTerminal::bounds`]); and against each bus's centreline as drawn,
//! within its band's half width and a few pixels ([`lines::hit`]). Whatever the ray meets
//! nearest the camera wins, so a tower standing in front of a bus is picked over it. A box
//! around the camera is skipped: the tower it belongs to is not drawn from inside. The ray
//! passes through the translucent slabs of upper floors.
//!
//! The selected tower is outlined by a wireframe box a little larger than the tower. The
//! outline is one retained gizmo built once; selecting moves and scales it. Retained gizmos
//! draw regardless of [`Visibility`], so the outline is hidden by removing its [`Gizmo`], which
//! happens only when the selection changes. The selected buses change colour along their
//! whole routes ([`crate::buses::highlight`]).

use bevy::{gizmos::retained::Gizmo, prelude::*};
use bevy_egui::input::EguiWantsInput;
use procscape_protocol::ProcessId;

use crate::{
    buses::{
        BusesRouted,
        lines::{self, BusKey, BusLine, BusLines},
    },
    camera::{CameraControl, FlyCamera, OrbitCamera, keyboard_free, not_flying},
    palette,
    routes::Kind,
    terminals::{Class, DrawnTerminal, DrawnTerminals},
    towers::{Extent, FeedApplied, Tower},
};

/// Farthest the pointer may stray from where it was pressed, in logical pixels, for the press
/// to count as a click rather than a drag.
const CLICK_SLOP: f32 = 5.0;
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

/// A selected process, the root entity of its tower, and what of it is inspected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    /// The process.
    pub id: ProcessId,
    /// Its tower's root.
    pub root: Entity,
    /// The object whose panel opens: the process's tower, or one of its terminals.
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
}

/// The selected bus, beside whatever process is selected.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct SelectedBus(pub Option<BusSelection>);

/// A panel slot: each holds its own selection, and its panel stands open beside the others'.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Panel {
    /// The selected process, or one of its terminals ([`Selected`]).
    Process,
    /// The selected bus ([`SelectedBus`]).
    Bus,
}

impl Panel {
    /// Every slot, in the order their panels are placed and docked.
    pub const ALL: [Self; 2] = [Self::Process, Self::Bus];
    /// Every slot, in the order `Esc` closes them.
    const ESCAPE: [Self; 2] = [Self::Bus, Self::Process];
}

/// A selected bus, and the point on it that its panel is tied to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BusSelection {
    /// The relation it draws.
    pub key: BusKey,
    /// The point on its centreline as drawn that the click was nearest: the hairline's end.
    pub at: Vec3,
    /// Whether this bus was chosen, by its ends or from a list, rather than met by a click.
    /// A click on a stretch carrying several buses selects them all until one is chosen.
    pub chosen: bool,
}

impl BusSelection {
    /// The buses this selection holds, by their index in `buses`: the chosen one, or every
    /// one the clicked stretch carries; none once its bus is no longer routed.
    #[must_use]
    pub fn held(&self, buses: &BusLines) -> Vec<usize> {
        let Some(i) = buses.find(self.key) else {
            return Vec::new();
        };
        if self.chosen {
            vec![i]
        } else {
            lines::carried(&buses.0, i, self.at).1
        }
    }
}

/// A change to the selection.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub enum SelectRequest {
    /// Select the tower, terminal or bus under this viewport point, in logical pixels, in its
    /// slot, or clear every slot when there is none.
    At(Vec2),
    /// Select the tower of the process with this PID; nothing changes when none stands.
    #[cfg_attr(not(feature = "dev"), allow(dead_code))] // only the dev socket selects by PID
    Pid(u32),
    /// Select the terminal of this class of the process with this PID; nothing changes when
    /// none is drawn.
    #[cfg_attr(not(feature = "dev"), allow(dead_code))] // only the dev socket selects by PID
    Terminal(u32, Class),
    /// Select the bus between the processes with these PIDs, in either order, of this kind or
    /// else the first routed, tied at the middle of its route; nothing changes when none is
    /// routed.
    #[cfg_attr(not(feature = "dev"), allow(dead_code))] // only the dev socket selects by PID
    Bus(u32, u32, Option<Kind>),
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

/// Selection by click, `Esc` or request, and the tower's outline.
pub struct SelectPlugin;

impl Plugin for SelectPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Selected>()
            .init_resource::<SelectedBus>()
            .init_resource::<DrawnTerminals>()
            .init_resource::<BusLines>()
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
                    // Towers spawned by this frame's feed have no transform to pick by yet.
                    .before(FeedApplied),
            )
            .add_systems(
                Update,
                follow_bus
                    .run_if(resource_changed::<BusLines>)
                    .after(BusesRouted)
                    .after(apply_requests),
            )
            .add_systems(
                PostUpdate,
                outline.before(bevy::transform::TransformSystems::Propagate),
            );
    }
}

/// A left press in progress: where it started, and whether the pointer has strayed past
/// [`CLICK_SLOP`] from there.
#[derive(Default, Debug, PartialEq)]
struct Press {
    start: Option<Vec2>,
    strayed: bool,
}

/// One frame of the left button and the pointer, as [`Press::step`] reads it.
struct PointerFrame {
    pressed: bool,
    released: bool,
    cursor: Option<Vec2>,
    /// The camera flies, or the pointer is over egui.
    blocked: bool,
}

impl Press {
    /// Advances the press by one frame, returning where a click landed when this frame ends
    /// one. A blocked frame drops the press, so its release clicks nothing.
    fn step(&mut self, frame: &PointerFrame) -> Option<Vec2> {
        if frame.blocked {
            *self = Self::default();
            return None;
        }
        if frame.pressed {
            *self = Self {
                start: frame.cursor,
                strayed: false,
            };
        }
        let start = self.start?;
        // A pointer gone from the window has left the slop too.
        if frame
            .cursor
            .is_none_or(|at| at.distance(start) > CLICK_SLOP)
        {
            self.strayed = true;
        }
        if frame.released {
            let strayed = self.strayed;
            *self = Self::default();
            return (!strayed).then_some(start);
        }
        None
    }
}

/// Turns a left press and release that stayed in place into a [`SelectRequest::At`].
fn click(
    buttons: Res<ButtonInput<MouseButton>>,
    windows: Query<&Window>,
    flying: Query<(), With<FlyCamera>>,
    egui: Res<EguiWantsInput>,
    mut press: Local<Press>,
    mut requests: MessageWriter<SelectRequest>,
) {
    let frame = PointerFrame {
        pressed: buttons.just_pressed(MouseButton::Left),
        released: buttons.just_released(MouseButton::Left),
        cursor: windows.iter().find_map(Window::cursor_position),
        blocked: !flying.is_empty() || egui.wants_any_pointer_input(),
    };
    if let Some(at) = press.step(&frame) {
        requests.write(SelectRequest::At(at));
    }
}

fn clear_on_escape(keys: Res<ButtonInput<KeyCode>>, mut requests: MessageWriter<SelectRequest>) {
    if keys.just_pressed(KeyCode::Escape) {
        requests.write(SelectRequest::Escape);
    }
}

/// Where `ray` enters the box `lo..hi`, as a distance along it; `None` when it misses, or
/// starts inside.
pub(crate) fn enter(ray: Ray3d, lo: Vec3, hi: Vec3) -> Option<f32> {
    let inverse = ray.direction.recip();
    let a = (lo - ray.origin) * inverse;
    let b = (hi - ray.origin) * inverse;
    let near = a.min(b).max_element();
    let far = a.max(b).min_element();
    (near <= far && near >= 0.0).then_some(near)
}

/// A tower's box standing at `ground`: its footprint by its widest box, from its floor to the
/// top of its lid, as its lowest and highest corners.
pub(crate) fn tower_box(ground: Vec3, size: Extent) -> (Vec3, Vec3) {
    let half = Vec3::new(size.width * 0.5, 0.0, size.width * 0.5);
    (ground - half, ground + half + Vec3::Y * size.height)
}

/// The box `ray` enters first, each given by its key and its lowest and highest corners, with
/// how far along the ray it enters.
fn pick<K>(ray: Ray3d, boxes: impl IntoIterator<Item = (K, Vec3, Vec3)>) -> Option<(f32, K)> {
    boxes
        .into_iter()
        .filter_map(|(key, lo, hi)| enter(ray, lo, hi).map(|t| (t, key)))
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

/// A tower as picking reads it: its root, its process, its ground point and its size.
type Standing = (Entity, ProcessId, Vec3, Extent);

/// What a click selects.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Target {
    /// A tower, or a terminal with its process.
    Object(Selection),
    /// A bus.
    Bus(BusSelection),
}

/// What a click along `ray` selects: the tower, terminal end-piece or bus it meets first, a
/// pixel reaching `per_px` at unit distance. A terminal selects its process, with the
/// terminal in focus.
fn target_at(
    ray: Ray3d,
    per_px: f32,
    towers: &[Standing],
    terminals: &[DrawnTerminal],
    buses: &[BusLine],
) -> Option<Target> {
    #[derive(Clone, Copy)]
    enum Hit {
        Tower(Entity, ProcessId),
        Terminal(ProcessId, Class),
    }
    let boxes = towers
        .iter()
        .map(|&(root, id, ground, size)| {
            let (lo, hi) = tower_box(ground, size);
            (Hit::Tower(root, id), lo, hi)
        })
        .chain(terminals.iter().map(|t| {
            let (lo, hi) = t.bounds();
            (Hit::Terminal(t.id, t.class), lo, hi)
        }));
    let object = pick(ray, boxes);
    let bus = lines::hit(ray, per_px, buses);
    if let Some(bus) = bus.filter(|b| object.is_none_or(|(t, _)| b.depth < t)) {
        return Some(Target::Bus(BusSelection {
            key: buses[bus.line].key,
            at: bus.at,
            chosen: false,
        }));
    }
    match object?.1 {
        Hit::Tower(root, id) => Some(Target::Object(Selection {
            id,
            root,
            focus: Focus::Process,
        })),
        Hit::Terminal(id, class) => terminal_selection(towers, id, class).map(Target::Object),
    }
}

/// `id`'s selection with its terminal of `class` in focus, when its tower stands.
fn terminal_selection(towers: &[Standing], id: ProcessId, class: Class) -> Option<Selection> {
    let &(root, ..) = towers.iter().find(|t| t.1 == id)?;
    Some(Selection {
        id,
        root,
        focus: Focus::Terminal(class),
    })
}

/// The bus between the processes `p` and `q` in either order, of `kind` or else the first,
/// tied at the middle of its route.
pub(crate) fn bus_between(
    buses: &[BusLine],
    p: u32,
    q: u32,
    kind: Option<Kind>,
) -> Option<BusSelection> {
    let line = buses.iter().find(|l| {
        let (a, b) = (l.key.a.pid, l.key.b.pid);
        ((a, b) == (p, q) || (a, b) == (q, p)) && kind.is_none_or(|k| k == l.key.kind)
    })?;
    Some(BusSelection {
        key: line.key,
        at: lines::middle(line),
        chosen: true,
    })
}

/// How far one logical pixel reaches at unit distance from `camera` around `at`.
fn pixel_reach(camera: &Camera, view: &GlobalTransform, at: Vec2, ray: Ray3d) -> f32 {
    camera
        .viewport_to_world(view, at + Vec2::X)
        .map_or(1e-3, |next| ray.direction.angle_between(*next.direction))
}

#[allow(clippy::too_many_arguments)]
fn apply_requests(
    mut requests: MessageReader<SelectRequest>,
    mut selected: ResMut<Selected>,
    mut selected_bus: ResMut<SelectedBus>,
    cameras: Query<(&Camera, &GlobalTransform), With<OrbitCamera>>,
    towers: Query<(Entity, &Tower, &Extent, &GlobalTransform)>,
    terminals: Res<DrawnTerminals>,
    buses: Res<BusLines>,
) {
    let standing = || -> Vec<Standing> {
        towers
            .iter()
            .map(|(root, tower, size, t)| (root, tower.id, t.translation(), *size))
            .collect()
    };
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
                target_at(ray, per_px, &standing(), &terminals.0, &buses.0)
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
            SelectRequest::Terminal(pid, class) => {
                let drawn = terminals
                    .0
                    .iter()
                    .find(|t| t.id.pid == pid && t.class == class);
                let Some(next) = drawn.and_then(|t| terminal_selection(&standing(), t.id, class))
                else {
                    continue;
                };
                Some(Target::Object(next))
            }
            SelectRequest::Bus(p, q, kind) => {
                let Some(next) = bus_between(&buses.0, p, q, kind) else {
                    continue;
                };
                Some(Target::Bus(next))
            }
            SelectRequest::Carried(key) => {
                let (Some(current), Some(i)) = (selected_bus.0, buses.find(key)) else {
                    continue;
                };
                Some(Target::Bus(BusSelection {
                    key,
                    at: lines::nearest(&buses.0[i], current.at),
                    chosen: true,
                }))
            }
            SelectRequest::Close(panel) => {
                close(panel, &mut selected, &mut selected_bus);
                continue;
            }
            SelectRequest::Escape => {
                let open = |panel: &Panel| match panel {
                    Panel::Process => selected.0.is_some(),
                    Panel::Bus => selected_bus.0.is_some(),
                };
                if let Some(panel) = Panel::ESCAPE.into_iter().find(open) {
                    close(panel, &mut selected, &mut selected_bus);
                }
                continue;
            }
            SelectRequest::Clear => None,
        };
        match next {
            Some(Target::Object(s)) => {
                selected.set_if_neq(Selected(Some(s)));
            }
            Some(Target::Bus(b)) => {
                selected_bus.set_if_neq(SelectedBus(Some(b)));
            }
            None => {
                for panel in Panel::ALL {
                    close(panel, &mut selected, &mut selected_bus);
                }
            }
        }
    }
}

/// Clears `panel`'s slot.
fn close(panel: Panel, selected: &mut ResMut<Selected>, bus: &mut ResMut<SelectedBus>) {
    match panel {
        Panel::Process => {
            selected.set_if_neq(Selected(None));
        }
        Panel::Bus => {
            bus.set_if_neq(SelectedBus(None));
        }
    }
}

/// Keeps the selected bus on its route as the buses are routed again: its tie moves to the
/// nearest point of its new centreline, and the selection clears once it is no longer routed.
fn follow_bus(mut selected: ResMut<SelectedBus>, buses: Res<BusLines>) {
    let Some(current) = selected.0 else {
        return;
    };
    let next = buses.find(current.key).map(|i| BusSelection {
        at: lines::nearest(&buses.0[i], current.at),
        ..current
    });
    selected.set_if_neq(SelectedBus(next));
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
