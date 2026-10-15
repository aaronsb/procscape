//! Selecting a tower or a terminal (SPEC §15, ADR-309).
//!
//! A left click whose pointer stays within 5 pixels of where it was pressed selects the
//! nearest tower or terminal end-piece under the pointer; a drag orbits instead. A terminal
//! selects its process with the terminal in [`Focus`], so its own panel opens (ADR-309). A click on empty floor, or `Esc`
//! while orbiting, clears the selection, and so does the selected process exiting. A press is
//! dropped on any frame the camera flies or the pointer is over an egui area, so a click never
//! reaches the scene through a panel or out of fly mode. Clicks, `Esc` and the dev socket all
//! go through [`SelectRequest`], so they share one path.
//!
//! Picking tests the pointer's ray against each tower's box: its footprint by its widest box,
//! from its floor to the top of its lid as drawn ([`Extent`]), wherever it stands now, so a
//! tower on an upper floor or mid-glide picks where it is drawn; and against each terminal's
//! end-piece as drawn ([`DrawnTerminal::bounds`]). A box around the camera is
//! skipped: the tower it belongs to is not drawn from inside. The ray passes through the
//! translucent slabs of upper floors.
//!
//! The selected tower is outlined by a wireframe box a little larger than the tower. The
//! outline is one retained gizmo built once; selecting moves and scales it. Retained gizmos
//! draw regardless of [`Visibility`], so the outline is hidden by removing its [`Gizmo`],
//! which happens only when the selection changes.

use bevy::{gizmos::retained::Gizmo, prelude::*};
use bevy_egui::input::EguiWantsInput;
use procscape_protocol::ProcessId;

use crate::{
    camera::{CameraControl, FlyCamera, OrbitCamera, not_flying},
    palette,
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

/// A change to the selection.
#[derive(Message, Debug, Clone, Copy, PartialEq)]
pub enum SelectRequest {
    /// Select the tower under this viewport point, in logical pixels, or clear the selection
    /// when there is none.
    At(Vec2),
    /// Select the tower of the process with this PID; nothing changes when none stands.
    #[cfg_attr(not(feature = "dev"), allow(dead_code))] // only the dev socket selects by PID
    Pid(u32),
    /// Select the terminal of this class of the process with this PID; nothing changes when
    /// none is drawn.
    #[cfg_attr(not(feature = "dev"), allow(dead_code))] // only the dev socket selects by PID
    Terminal(u32, Class),
    /// Clear the selection.
    Clear,
}

/// The outline: a unit wireframe cube, drawn while its entity carries a [`Gizmo`].
#[derive(Component)]
struct Outline(Handle<GizmoAsset>);

/// Selection by click, `Esc` or request, and the outline.
pub struct SelectPlugin;

impl Plugin for SelectPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Selected>()
            .init_resource::<DrawnTerminals>()
            .add_message::<SelectRequest>()
            .add_systems(Startup, spawn_outline)
            .add_systems(
                Update,
                (
                    // `Esc` while flying is the camera's: it leaves fly mode.
                    clear_on_escape.run_if(not_flying),
                    click,
                    apply_requests,
                )
                    .chain()
                    .before(CameraControl)
                    // Towers spawned by this frame's feed have no transform to pick by yet.
                    .before(FeedApplied),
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
        requests.write(SelectRequest::Clear);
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

/// The box `ray` enters first, each given by its key and its lowest and highest corners.
fn pick<K>(ray: Ray3d, boxes: impl IntoIterator<Item = (K, Vec3, Vec3)>) -> Option<K> {
    boxes
        .into_iter()
        .filter_map(|(key, lo, hi)| enter(ray, lo, hi).map(|t| (t, key)))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, key)| key)
}

/// A tower as picking reads it: its root, its process, its ground point and its size.
type Standing = (Entity, ProcessId, Vec3, Extent);

/// What a click along `ray` selects: the tower or terminal end-piece it enters first. A
/// terminal selects its process, with the terminal in focus.
fn target_at(ray: Ray3d, towers: &[Standing], terminals: &[DrawnTerminal]) -> Option<Selection> {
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
    match pick(ray, boxes)? {
        Hit::Tower(root, id) => Some(Selection {
            id,
            root,
            focus: Focus::Process,
        }),
        Hit::Terminal(id, class) => terminal_selection(towers, id, class),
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

fn apply_requests(
    mut requests: MessageReader<SelectRequest>,
    mut selected: ResMut<Selected>,
    cameras: Query<(&Camera, &GlobalTransform), With<OrbitCamera>>,
    towers: Query<(Entity, &Tower, &Extent, &GlobalTransform)>,
    terminals: Res<DrawnTerminals>,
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
                target_at(ray, &standing(), &terminals.0)
            }
            SelectRequest::Pid(pid) => {
                let Some((root, tower, ..)) = towers.iter().find(|(_, t, ..)| t.id.pid == pid)
                else {
                    continue;
                };
                Some(Selection {
                    id: tower.id,
                    root,
                    focus: Focus::Process,
                })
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
                Some(next)
            }
            SelectRequest::Clear => None,
        };
        selected.set_if_neq(Selected(next));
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
