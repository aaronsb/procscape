//! What a click lands on: a press that stays in place becomes a click, and the click's ray
//! meets a tower, a terminal's end-piece, a beam, a piece of firmware, a core or a bus.
//!
//! Picking tests the pointer's ray against each tower's box: its footprint by its widest box,
//! from its floor to the top of its lid as drawn ([`Extent`]), wherever it stands now, so a
//! tower on an upper floor or mid-glide picks where it is drawn; against each terminal's
//! end-piece as drawn ([`DrawnTerminal::bounds`]); against each beam's riser and collar
//! ([`DrawnBeam::riser`], [`DrawnBeam::collar`]); against each piece of firmware the floor does
//! not hide ([`DrawnPiece::bounds`]); against each core's pyramid it does not hide
//! ([`Pyramid::bounds`]); and against each bus's centreline as drawn ([`lines::hit`]). A box around the camera is skipped: the tower it belongs to is not drawn
//! from inside. The ray passes through the translucent slabs of upper floors.

use bevy::prelude::*;
use bevy_egui::input::EguiWantsInput;
use procscape_protocol::ProcessId;

use super::{BusSelection, Focus, SelectRequest, Selection};
use crate::{
    beams::DrawnBeam,
    buses::lines::{self, BusLine},
    camera::FlyCamera,
    cores::Pyramid,
    firmware::Piece,
    storage::{StorageKey, layout::Placed},
    terminals::{Class, DrawnTerminal},
    towers::Extent,
};

/// Farthest the pointer may stray from where it was pressed, in logical pixels, for the press
/// to count as a click rather than a drag.
const CLICK_SLOP: f32 = 5.0;

/// A left press in progress: where it started, and whether the pointer has strayed past
/// [`CLICK_SLOP`] from there.
#[derive(Default, Debug, PartialEq)]
pub(super) struct Press {
    start: Option<Vec2>,
    strayed: bool,
}

/// One frame of the left button and the pointer, as [`Press::step`] reads it.
pub(super) struct PointerFrame {
    pub(super) pressed: bool,
    pub(super) released: bool,
    pub(super) cursor: Option<Vec2>,
    /// The camera flies, or the pointer is over egui.
    pub(super) blocked: bool,
}

impl Press {
    /// Advances the press by one frame, returning where a click landed when this frame ends
    /// one. A blocked frame drops the press, so its release clicks nothing.
    pub(super) fn step(&mut self, frame: &PointerFrame) -> Option<Vec2> {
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
pub(super) fn click(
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
pub(super) fn pick<K>(
    ray: Ray3d,
    boxes: impl IntoIterator<Item = (K, Vec3, Vec3)>,
) -> Option<(f32, K)> {
    boxes
        .into_iter()
        .filter_map(|(key, lo, hi)| enter(ray, lo, hi).map(|t| (t, key)))
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

/// A tower as picking reads it: its root, its process, its ground point and its size.
pub(super) type Standing = (Entity, ProcessId, Vec3, Extent);

/// What a click selects.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Target {
    /// A tower, or a terminal or a beam with its process.
    Object(Selection),
    /// A bus.
    Bus(BusSelection),
    /// A disk or a filesystem on the storage stratum.
    Storage(StorageKey),
    /// A piece of firmware.
    Firmware(Piece),
    /// A core, by its CPU's number.
    Core(u32),
}

/// A piece of firmware as picking reads it: what it is and its box, by its lowest and highest
/// corners.
pub(super) type Slab = (Piece, Vec3, Vec3);

/// What a click along `ray` selects: the tower, terminal end-piece, beam, piece of firmware,
/// core or bus it meets first, a pixel reaching `per_px` at unit distance. A terminal or a
/// beam selects its process, with itself in focus. `firmware` and `cores` are those the ray
/// may meet: none the floor hides.
#[allow(clippy::too_many_arguments)]
pub(super) fn target_at(
    ray: Ray3d,
    per_px: f32,
    towers: &[Standing],
    terminals: &[DrawnTerminal],
    beams: &[DrawnBeam],
    firmware: &[Slab],
    buses: &[BusLine],
    cores: &[Pyramid],
) -> Option<Target> {
    #[derive(Clone, Copy)]
    enum Hit {
        Tower(Entity, ProcessId),
        Terminal(ProcessId, Class),
        Beam(ProcessId),
        Firmware(Piece),
        Core(u32),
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
        }))
        .chain(beams.iter().flat_map(|b| {
            let ((lo, hi), (low, high)) = (b.riser(), b.collar());
            [(Hit::Beam(b.id), lo, hi), (Hit::Beam(b.id), low, high)]
        }))
        .chain(
            firmware
                .iter()
                .map(|&(piece, lo, hi)| (Hit::Firmware(piece), lo, hi)),
        )
        .chain(cores.iter().map(|p| {
            let (lo, hi) = p.bounds();
            (Hit::Core(p.number), lo, hi)
        }));
    let object = pick(ray, boxes);
    let bus = lines::hit(ray, per_px, buses);
    // A band the ray meets wins if it is nearer than the box; a near miss beside a band
    // only where the ray meets no box at all.
    let nearer = |b: &lines::Hit| match object {
        None => true,
        Some((t, _)) => b.on_band && b.depth < t,
    };
    if let Some(bus) = bus.filter(nearer) {
        return Some(Target::Bus(BusSelection::clicked(
            buses[bus.line].key,
            bus.at,
        )));
    }
    match object?.1 {
        Hit::Tower(root, id) => Some(Target::Object(Selection {
            id,
            root,
            focus: Focus::Process,
        })),
        Hit::Terminal(id, class) => terminal_selection(towers, id, class).map(Target::Object),
        Hit::Beam(id) => beam_selection(towers, id).map(Target::Object),
        Hit::Firmware(piece) => Some(Target::Firmware(piece)),
        Hit::Core(number) => Some(Target::Core(number)),
    }
}

/// The disk or filesystem `ray` meets first on the storage stratum. A filesystem's plate
/// stands on its disk, so it is met before the disk below it.
pub(super) fn storage_at(ray: Ray3d, placed: &[Placed]) -> Option<StorageKey> {
    pick(ray, placed.iter().map(|p| (p.key, p.lo, p.hi))).map(|(_, key)| key)
}

/// `id`'s selection with its terminal of `class` in focus, when its tower stands.
pub(super) fn terminal_selection(
    towers: &[Standing],
    id: ProcessId,
    class: Class,
) -> Option<Selection> {
    let &(root, ..) = towers.iter().find(|t| t.1 == id)?;
    Some(Selection {
        id,
        root,
        focus: Focus::Terminal(class),
    })
}

/// `id`'s selection with its beam in focus, when its tower stands.
pub(super) fn beam_selection(towers: &[Standing], id: ProcessId) -> Option<Selection> {
    let &(root, ..) = towers.iter().find(|t| t.1 == id)?;
    Some(Selection {
        id,
        root,
        focus: Focus::Beam,
    })
}

/// How far one logical pixel reaches at unit distance from `camera` around `at`.
pub(super) fn pixel_reach(camera: &Camera, view: &GlobalTransform, at: Vec2, ray: Ray3d) -> f32 {
    camera
        .viewport_to_world(view, at + Vec2::X)
        .map_or(1e-3, |next| ray.direction.angle_between(*next.direction))
}
