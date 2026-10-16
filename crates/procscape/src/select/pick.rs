//! What a click lands on: a press that stays in place becomes a click, and the click's ray
//! meets a tower, a terminal's end-piece, a beam, a piece of firmware, a core, a bus, an
//! endpoint or a cloud.
//!
//! Picking tests the pointer's ray against each tower's box: its footprint by its widest box,
//! from its floor to the top of its lid as drawn ([`Extent`]), wherever it stands now, so a
//! tower on an upper floor or mid-glide picks where it is drawn; against each terminal's
//! end-piece as drawn ([`DrawnTerminal::bounds`]); against each beam's collar
//! ([`DrawnBeam::collar`]) and, as a bus is picked, its line and fan curves within a few
//! pixels ([`lines::hit`]); against each piece of firmware the floor does not hide
//! ([`DrawnPiece::bounds`]); against each core's pyramid it does not hide
//! ([`Pyramid::bounds`]); against each bus's centreline as drawn; and in the sky against each
//! endpoint's box ([`DrawnEndpoint::bounds`]) and each cloud square's place on the deck. A box
//! around the camera is skipped: the tower it belongs to is not drawn from inside. The ray
//! passes through the translucent slabs of upper floors.

use bevy::prelude::*;
use bevy_egui::input::EguiWantsInput;
use procscape_protocol::ProcessId;

use super::{BusSelection, Focus, SelectRequest, Selection, SkyPick};
use crate::{
    beams::DrawnBeam,
    buses::lines::{self, BusLine},
    camera::FlyCamera,
    cores::Pyramid,
    firmware::Piece,
    sky::{DrawnEndpoint, DrawnSky},
    storage::{StorageKey, layout::Placed},
    terminals::{Class, DrawnTerminal},
    towers::Extent,
};

/// How thick a cloud square is taken to be for picking, about the deck.
const DECK_PICK: f32 = 0.05;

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
    /// An endpoint or a cloud.
    Sky(SkyPick),
}

/// A piece of firmware as picking reads it: what it is and its box, by its lowest and highest
/// corners.
pub(super) type Slab = (Piece, Vec3, Vec3);

/// What a click along `ray` selects: the tower, terminal end-piece, beam, piece of firmware,
/// core, bus, endpoint or cloud it meets first, a pixel reaching `per_px` at unit distance. A
/// terminal or a beam selects its process, with itself in focus. A beam's line, drawn a pixel
/// or two wide, is met within a bus's pixel reach of it, and wins over a box only where it is
/// nearer. `firmware` and `cores` are those the ray may meet: none the floor hides.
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
    sky: &DrawnSky,
) -> Option<Target> {
    #[derive(Clone, Copy)]
    enum Hit {
        Tower(Entity, ProcessId),
        Terminal(ProcessId, Class),
        Beam(ProcessId),
        Firmware(Piece),
        Core(u32),
        Endpoint(u32),
        Cloud(crate::sky::CloudKey),
    }
    let (deck, side) = (sky.deck, sky.square);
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
        .chain(beams.iter().map(|b| {
            let (lo, hi) = b.collar();
            (Hit::Beam(b.id), lo, hi)
        }))
        .chain(
            firmware
                .iter()
                .map(|&(piece, lo, hi)| (Hit::Firmware(piece), lo, hi)),
        )
        .chain(cores.iter().map(|p| {
            let (lo, hi) = p.bounds();
            (Hit::Core(p.number), lo, hi)
        }))
        .chain(sky.endpoints.iter().map(|e: &DrawnEndpoint| {
            // Raised a hair below the deck, so from beneath it wins over its own square.
            let (lo, hi) = e.bounds();
            (Hit::Endpoint(e.id), lo - Vec3::Y * DECK_PICK * 2.0, hi)
        }))
        .chain(sky.clouds.iter().flat_map(|c| {
            c.squares.iter().map(move |s| {
                let o = s.cell.as_vec2() * side;
                (
                    Hit::Cloud(c.key),
                    Vec3::new(o.x, deck - DECK_PICK, o.y),
                    Vec3::new(o.x + side, deck + DECK_PICK, o.y + side),
                )
            })
        }));
    let object = pick(ray, boxes);
    let bus = lines::hit(ray, per_px, buses);
    let owners: Vec<ProcessId> = beams
        .iter()
        .flat_map(|b| b.polylines().map(move |_| b.id))
        .collect();
    let paths: Vec<&[Vec3]> = beams.iter().flat_map(DrawnBeam::polylines).collect();
    let line = lines::hit(ray, per_px, &paths);
    let nearer_than_box = |depth: f32| object.is_none_or(|(t, _)| depth < t);
    // A band the ray meets wins if it is nearer than the box; a near miss beside a band
    // only where the ray meets no box at all. A beam's line, all near miss, is met as a band.
    let band = bus.filter(|b| match object {
        None => true,
        Some((t, _)) => b.on_band && b.depth < t,
    });
    let line = line.filter(|l| nearer_than_box(l.depth));
    match (band, line) {
        (Some(b), l) if l.is_none_or(|l| b.depth <= l.depth) => {
            return Some(Target::Bus(BusSelection::clicked(buses[b.line].key, b.at)));
        }
        (_, Some(l)) => return beam_selection(towers, owners[l.line]).map(Target::Object),
        _ => {}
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
        Hit::Endpoint(id) => Some(Target::Sky(SkyPick::Endpoint(id))),
        Hit::Cloud(key) => Some(Target::Sky(SkyPick::Cloud(key))),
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
