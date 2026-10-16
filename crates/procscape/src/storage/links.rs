//! The selected process's links into the storage stratum (ADR-304 decision 7, ADR-305 §10):
//! a hairline from its tower's riser spot to each filesystem holding its open files, down
//! to the ground plane first when the tower stands on an upper floor, labelled with the
//! count; and a fainter hairline from each of its file-backed cards to the filesystem
//! holding the file. Both are lines of one retained gizmo, built again only when the
//! selection, the counts, the cards, the stratum or the tower moves. The dashed outlines of
//! filesystems on a server or behind a process are another gizmo's lines.

use bevy::{
    gizmos::{config::GizmoLineStyle, retained::Gizmo},
    prelude::*,
};
use procscape_layout::FLOOR_HEIGHT;
use procscape_protocol::ProcessId;

use super::{DrawnStorage, MappedCards, StorageKey, StorageLabels, StorageScene, layout::Layout};
use crate::{beams::shape::riser_spot, palette, select::Selected, towers::Tower};

/// A hairline's width, in pixels (ADR-305's common rules).
const HAIRLINE_PX: f32 = 1.5;
/// A mapped-file link's opacity: fainter than a file link, as there may be tens of them.
const MAPPED_ALPHA: f32 = 0.45;
/// A dashed outline's dash and gap, in pixels.
const DASH_PX: f32 = 6.0;
const DASH_GAP_PX: f32 = 4.0;
/// How far over a plate a count's label stands.
const COUNT_LIFT: f32 = 0.6;

/// The gizmos the stratum draws its lines with.
#[derive(Resource)]
pub(super) struct Lines {
    hairlines: Handle<GizmoAsset>,
    dashes: Handle<GizmoAsset>,
}

/// Spawns the two gizmos, drawn from the start: empty until there is something to draw.
pub(super) fn spawn_lines(mut commands: Commands, mut assets: ResMut<Assets<GizmoAsset>>) {
    let lines = Lines {
        hairlines: assets.add(GizmoAsset::default()),
        dashes: assets.add(GizmoAsset::default()),
    };
    commands.spawn(Gizmo {
        handle: lines.hairlines.clone(),
        line_config: GizmoLineConfig {
            width: HAIRLINE_PX,
            ..default()
        },
        ..default()
    });
    commands.spawn(Gizmo {
        handle: lines.dashes.clone(),
        line_config: GizmoLineConfig {
            width: HAIRLINE_PX,
            style: GizmoLineStyle::Dashed {
                gap_scale: DASH_GAP_PX / HAIRLINE_PX,
                line_scale: DASH_PX / HAIRLINE_PX,
            },
            ..default()
        },
        ..default()
    });
    commands.insert_resource(lines);
}

/// Outlines, dashed, each filesystem the layout marks so.
pub(super) fn outline(assets: &mut Assets<GizmoAsset>, lines: &Lines, layout: &Layout) {
    let mut dashes = GizmoAsset::default();
    for &(lo, hi, [r, g, b]) in &layout.dashed {
        dashes.cube(
            Transform::from_translation((lo + hi) * 0.5).with_scale(hi - lo + Vec3::splat(0.04)),
            Color::srgb_u8(r, g, b),
        );
    }
    let _ = assets.insert(&lines.dashes, dashes);
}

/// One link to draw: its path, whether it is a mapped-file link, and the filesystem it ends
/// on.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    /// Its points, from the process to the filesystem's plate.
    pub path: Vec<Vec3>,
    /// A file-backed card's link rather than an open file's.
    pub mapped: bool,
    /// The filesystem.
    pub dev: u32,
}

/// The selected process's links, standing at `tower`: one from its riser spot to each
/// filesystem its open files are on, with the count; one from each file-backed card to the
/// filesystem its file is on. A filesystem not drawn takes no link.
#[must_use]
pub fn links(
    tower: &Tower,
    files: &[(u32, u32)],
    cards: &[super::MappedCard],
    layout: &Layout,
) -> Vec<(Link, Option<u32>)> {
    let floor_y = tower.at.floor as f32 * FLOOR_HEIGHT;
    let spot = riser_spot(Vec2::new(tower.at.at.x, tower.at.at.y), tower.at.floor);
    let start = Vec3::new(spot.x, floor_y, spot.y);
    let mut out = Vec::new();
    for &(dev, count) in files {
        let Some(plate) = layout.find(StorageKey::Fs(dev)) else {
            continue;
        };
        let mut path = vec![start];
        if tower.at.floor > 0 {
            path.push(Vec3::new(spot.x, 0.0, spot.y));
        }
        path.push(plate.top());
        out.push((
            Link {
                path,
                mapped: false,
                dev,
            },
            Some(count),
        ));
    }
    let base = Vec3::new(tower.at.at.x, floor_y, tower.at.at.y);
    for card in cards {
        let Some(plate) = layout.find(StorageKey::Fs(card.dev)) else {
            continue;
        };
        let side = base + Vec3::new(card.half_width, card.mid, 0.0);
        out.push((
            Link {
                path: vec![side, plate.top()],
                mapped: true,
                dev: card.dev,
            },
            None,
        ));
    }
    out
}

/// Draws the selected process's links again when what places them changed, and sets the
/// counts' labels.
#[allow(clippy::too_many_arguments)]
pub(super) fn follow(
    selected: Res<Selected>,
    scene: Res<StorageScene>,
    mapped: Res<MappedCards>,
    drawn: Res<DrawnStorage>,
    towers: Query<&Tower>,
    moved: Query<(), Changed<Tower>>,
    lines: Res<Lines>,
    mut assets: ResMut<Assets<GizmoAsset>>,
    mut labels: ResMut<StorageLabels>,
) {
    let changed = selected.is_changed()
        || scene.is_changed()
        || mapped.is_changed()
        || drawn.is_changed()
        || !moved.is_empty();
    if !changed {
        return;
    }
    let id: Option<ProcessId> = selected.0.map(|s| s.id);
    let tower = id.and_then(|id| towers.iter().find(|t| t.id == id));
    let mut hairlines = GizmoAsset::default();
    let mut counts = Vec::new();
    if let Some(tower) = tower {
        let files = scene
            .files
            .get(&tower.id)
            .map_or(&[][..], |l| l.files.as_slice());
        let cards = match &mapped.0 {
            Some((owner, cards)) if *owner == tower.id => cards.as_slice(),
            _ => &[],
        };
        let color = palette::CATEGORIES[tower.category % palette::CATEGORIES.len()];
        for (link, count) in links(tower, files, cards, &drawn.0) {
            let alpha = if link.mapped { MAPPED_ALPHA } else { 1.0 };
            hairlines.linestrip(link.path.iter().copied(), color.with_alpha(alpha));
            if let (Some(n), Some(end)) = (count, link.path.last()) {
                counts.push((format!("×{n}"), *end + Vec3::Y * COUNT_LIFT, tower.category));
            }
        }
    }
    let _ = assets.insert(&lines.hairlines, hairlines);
    if labels.counts != counts {
        labels.counts = counts;
    }
}
