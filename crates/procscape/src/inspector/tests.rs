//! Tests of [`super`].

use super::{
    place::{EDGE_PX, Spot, beside, dock_column, inside, landing, leader, place},
    *,
};
use bevy::camera::{
    CameraProjection, ComputedCameraValues, PerspectiveProjection, RenderTargetInfo,
};

const ID: ProcessId = ProcessId {
    pid: 7,
    start_ticks: 1,
};
const VIEW: Rect = Rect {
    min: Vec2::ZERO,
    max: Vec2::new(1600.0, 900.0),
};
const PANEL: Vec2 = Vec2::new(320.0, 240.0);
const LAND: f32 = 14.0;

fn selection(focus: Focus) -> Selection {
    Selection {
        id: ID,
        root: Entity::from_bits(42),
        focus,
    }
}

/// Process 7's listening terminal, its end-piece 1 on a side at (0, 0, 2.5), drawn at 3.
fn listening() -> DrawnTerminal {
    DrawnTerminal {
        id: ID,
        class: Class::Listening,
        count: 3,
        text: "tcp/22".into(),
        category: 3,
        base: Vec3::new(0.0, 0.0, 2.5),
        size: Vec3::splat(1.0),
    }
}

#[test]
fn should_anchor_a_tower_at_its_lid_and_a_terminal_at_its_end_pieces_top() {
    let tower = Extent {
        width: 2.0,
        height: 8.0,
    };
    let ground = Vec3::new(10.0, 18.0, 4.0);
    let terminals = [listening()];
    assert_eq!(
        inspected(selection(Focus::Process), ground, tower, 5, &terminals, &[]),
        Inspected {
            subject: Subject::Process,
            anchor: Vec3::new(10.0, 26.0, 4.0),
            bounds: (Vec3::new(9.0, 18.0, 3.0), Vec3::new(11.0, 26.0, 5.0)),
            category: Some(5),
        }
    );
    assert_eq!(
        inspected(
            selection(Focus::Terminal(Class::Listening)),
            ground,
            tower,
            5,
            &terminals,
            &[]
        ),
        Inspected {
            subject: Subject::Terminal {
                class: Class::Listening,
                count: 3
            },
            anchor: Vec3::new(0.0, 1.0, 2.5),
            bounds: (Vec3::new(-0.5, 0.0, 2.0), Vec3::new(11.0, 26.0, 5.0)),
            category: Some(3),
        },
        "the terminal's panel opens, its hairline on the end-piece's top"
    );
    assert_eq!(
        inspected(
            selection(Focus::Terminal(Class::Unpaired)),
            ground,
            tower,
            5,
            &terminals,
            &[]
        )
        .subject,
        Subject::Process,
        "a terminal no longer drawn gives way to its process's panel"
    );
}

#[test]
fn should_anchor_a_beam_at_the_foot_of_its_riser() {
    let tower = Extent {
        width: 2.0,
        height: 8.0,
    };
    let ground = Vec3::new(10.0, 18.0, 4.0);
    let beam = crate::beams::DrawnBeam {
        id: selection(Focus::Beam).id,
        count: 37,
        text: "off host ×37".into(),
        category: 3,
        line: vec![
            Vec3::new(10.0, 22.0, 5.3),
            Vec3::new(10.0, 22.0, 9.65),
            Vec3::new(10.0, 90.15, 9.65),
        ],
        width_px: 3.0,
        fans: Vec::new(),
    };
    let shown = inspected(
        selection(Focus::Beam),
        ground,
        tower,
        5,
        &[],
        std::slice::from_ref(&beam),
    );
    assert_eq!(shown.subject, Subject::Beam { count: 37 });
    assert_eq!(shown.anchor, Vec3::new(10.0, 22.0, 9.65));
    assert_eq!(shown.category, Some(3));
    // It keeps off the tower, the stub, the riser and the collar.
    assert!(shown.bounds.0.abs_diff_eq(Vec3::new(9.0, 18.0, 3.0), 1e-4));
    assert!(
        shown
            .bounds
            .1
            .abs_diff_eq(Vec3::new(11.0, 90.15, 10.25), 1e-4)
    );
    assert_eq!(
        inspected(selection(Focus::Beam), ground, tower, 5, &[], &[]).subject,
        Subject::Process,
        "a beam no longer drawn gives way to its process's panel"
    );
}

/// A camera 10 from the origin on +z looking at it, with a 90° vertical field of view on a
/// 1600 × 900 window, as the renderer would compute it.
fn camera() -> (Camera, GlobalTransform) {
    let camera = Camera {
        computed: ComputedCameraValues {
            clip_from_view: PerspectiveProjection {
                fov: std::f32::consts::FRAC_PI_2,
                aspect_ratio: 16.0 / 9.0,
                ..default()
            }
            .get_clip_from_view(),
            target_info: Some(RenderTargetInfo {
                physical_size: UVec2::new(1600, 900),
                scale_factor: 1.0,
            }),
            ..default()
        },
        ..default()
    };
    let view =
        GlobalTransform::from(Transform::from_xyz(0.0, 0.0, 10.0).looking_at(Vec3::ZERO, Vec3::Y));
    (camera, view)
}

#[test]
fn should_project_the_anchor_into_the_window_or_to_its_edge_toward_it() {
    let (camera, view) = camera();
    let near = |a: Sight, b: Sight| match (a, b) {
        (Sight::In(a), Sight::In(b)) => a.abs_diff_eq(b, 1e-2),
        (Sight::Out { at: a, toward: s }, Sight::Out { at: b, toward: t }) => {
            a.abs_diff_eq(b, 1e-2) && s.abs_diff_eq(t, 1e-4)
        }
        _ => false,
    };
    let at = |p: Vec3| sight_of(&camera, &view, p, VIEW);
    // 5 up at 10 away: half way from the centre to the top of a 90° view.
    let lid = at(Vec3::new(0.0, 5.0, 0.0));
    assert!(near(lid, Sight::In(Vec2::new(800.0, 225.0))), "{lid:?}");
    // 40 right of the view's centre at 10 away is off the window's right side.
    let right = at(Vec3::new(40.0, 0.0, 0.0));
    let edge = Sight::Out {
        at: Vec2::new(1600.0 - EDGE_PX, 450.0),
        toward: Vec2::X,
    };
    assert!(near(right, edge), "{right:?}");
    // A 2 × 2 × 2 box on the floor at the origin, its near face 9 away and its far face 11.
    let drawn = outline(
        &camera,
        &view,
        (Vec3::new(-1.0, 0.0, -1.0), Vec3::new(1.0, 2.0, 1.0)),
    );
    let drawn = drawn.expect("before the camera");
    assert!(
        drawn.min.abs_diff_eq(Vec2::new(750.0, 350.0), 1e-2),
        "{drawn:?}"
    );
    assert!(
        drawn.max.abs_diff_eq(Vec2::new(850.0, 450.0), 1e-2),
        "{drawn:?}"
    );
    // Behind the camera and to its left: the left edge, though it has no projection.
    let behind = at(Vec3::new(-5.0, 0.0, 20.0));
    let edge = Sight::Out {
        at: Vec2::new(EDGE_PX, 450.0),
        toward: Vec2::NEG_X,
    };
    assert!(near(behind, edge), "{behind:?}");
}

#[test]
fn should_move_the_panel_on_without_a_jump_as_its_anchor_leaves_the_window() {
    let (camera, view) = camera();
    // An 8 × 2 × 2 box on the floor, slid right in 0.02 steps until it has left the window.
    let (mut held, mut last, mut crossed) = (None, None::<Rect>, (false, false));
    for step in 0..=550 {
        #[allow(clippy::cast_precision_loss)]
        let x = 15.0 + step as f32 * 0.02;
        let bounds = (Vec3::new(x - 4.0, 0.0, -1.0), Vec3::new(x + 4.0, 2.0, 1.0));
        let sight = sight_of(&camera, &view, Vec3::new(x, 2.0, 0.0), VIEW);
        match sight {
            Sight::In(_) => crossed.0 = true,
            Sight::Out { .. } => crossed.1 = true,
        }
        let spot = spot_of(&camera, &view, sight, bounds, VIEW);
        let (rect, side) = place(spot, PANEL, VIEW, LAND, held, &[]);
        if let Some(last) = last {
            let moved = (rect.min - last.min).abs().max_element();
            assert!(moved < 16.0, "at {x}: {last:?} to {rect:?}, {moved} px");
        }
        (held, last) = (Some(side), Some(rect));
    }
    assert_eq!(
        crossed,
        (true, true),
        "the anchor crossed the window's edge"
    );
    // Gone from the window, its lid at (1970, 360): left of the point 12 inside the right edge
    // toward it, 788 right of the centre and 90 × 788 / 1170 up, its header level with that.
    let last = last.expect("placed");
    assert!(
        last.min
            .abs_diff_eq(Vec2::new(1228.0, 450.0 - 60.615_38 - 14.0), 1e-3),
        "{last:?}"
    );
}

/// A tower on screen whose lid's centre is `anchor`: 40 wide, from 10 above the anchor to 90
/// below it.
fn tower_at(x: f32, y: f32) -> Spot {
    Spot {
        anchor: Vec2::new(x, y),
        object: Rect::new(x - 20.0, y - 10.0, x + 20.0, y + 90.0),
    }
}

#[test]
fn should_place_the_panel_beside_its_object_inside_the_window_and_off_it() {
    let at = |spot: Spot, held: Option<Side>| place(spot, PANEL, VIEW, LAND, held, &[]);
    // Room on every side: right of the tower's outline by 40, its header level with the lid.
    assert_eq!(
        at(tower_at(400.0, 300.0), None),
        (Rect::new(460.0, 286.0, 780.0, 526.0), Side::Right)
    );
    // Near the right edge: to the left.
    assert_eq!(
        at(tower_at(1500.0, 300.0), None),
        (Rect::new(1120.0, 286.0, 1440.0, 526.0), Side::Left)
    );
    // Low in the window: moved up to stay 12 inside, still off the tower.
    assert_eq!(
        at(tower_at(400.0, 860.0), None),
        (Rect::new(460.0, 648.0, 780.0, 888.0), Side::Right)
    );
    // A held side is kept while it still keeps off the tower, though the left has more room.
    assert_eq!(
        at(tower_at(900.0, 300.0), Some(Side::Right)),
        (Rect::new(960.0, 286.0, 1280.0, 526.0), Side::Right)
    );
    assert_eq!(at(tower_at(900.0, 300.0), None).1, Side::Left);
    // Held to the right with no room there: it moves to the side that keeps off the tower.
    assert_eq!(
        at(tower_at(1500.0, 300.0), Some(Side::Right)),
        (Rect::new(1120.0, 286.0, 1440.0, 526.0), Side::Left)
    );
    // A tower filling the view: off its anchor at least, below it, kept inside.
    let close = Spot {
        anchor: Vec2::new(800.0, 450.0),
        object: VIEW.inflate(100.0),
    };
    assert_eq!(
        at(close, None),
        (Rect::new(640.0, 648.0, 960.0, 888.0), Side::Below)
    );
    // Wherever the tower stands, the panel lies inside the window and off the tower.
    for x in (0..=1600).step_by(100) {
        for y in (0..=900).step_by(100) {
            #[allow(clippy::cast_precision_loss)]
            let spot = tower_at(x as f32, y as f32);
            let (rect, _) = at(spot, None);
            let inner = VIEW.inflate(-EDGE_PX);
            assert!(
                inner.contains(rect.min) && inner.contains(rect.max),
                "{spot:?} {rect:?}"
            );
            assert!(rect.intersect(spot.object).is_empty(), "{spot:?} {rect:?}");
        }
    }
}

#[test]
fn should_hold_its_side_when_a_close_object_is_nudged() {
    // A tower close up, wider and taller than the window, its lid at the window's centre: no
    // side keeps the panel off it, so the panel keeps off the anchor.
    let close = |dx: f32| Spot {
        anchor: Vec2::new(800.0 + dx, 450.0),
        object: Rect::new(-100.0 + dx, -400.0, 1700.0 + dx, 1300.0),
    };
    // Nudged 5 px right, the left has 10 px more room than the right; 5 px left, the right
    // has. Unheld, each nudge picks the other side, 1,256 px across.
    assert_eq!(
        place(close(5.0), PANEL, VIEW, LAND, None, &[]),
        (Rect::new(12.0, 436.0, 332.0, 676.0), Side::Left)
    );
    assert_eq!(
        place(close(-5.0), PANEL, VIEW, LAND, None, &[]),
        (Rect::new(1268.0, 436.0, 1588.0, 676.0), Side::Right)
    );
    // Held, the side that first kept off the anchor stays through every nudge.
    let mut held = None;
    for dx in [-5.0, 5.0, -5.0, 5.0, -3.0, 3.0] {
        let (rect, side) = place(close(dx), PANEL, VIEW, LAND, held, &[]);
        assert_eq!(side, Side::Right, "nudged {dx}");
        assert_eq!(rect, Rect::new(1268.0, 436.0, 1588.0, 676.0), "nudged {dx}");
        held = Some(side);
    }
}

#[test]
fn should_keep_a_second_panel_off_the_first_by_the_same_room_finding_rule() {
    // A tower in the middle of the window, room on every side.
    let spot = Spot {
        anchor: Vec2::new(800.0, 300.0),
        object: Rect::new(760.0, 300.0, 840.0, 500.0),
    };
    let (first, side) = place(spot, PANEL, VIEW, LAND, None, &[]);
    assert_eq!(side, Side::Right);
    // The same spot again, the first panel standing: the next side with the most room.
    let (second, side) = place(spot, PANEL, VIEW, LAND, None, &[first]);
    assert_eq!(side, Side::Left);
    assert!(second.intersect(first).is_empty());
    // Held on the first's side, it moves off it all the same.
    assert_eq!(
        place(spot, PANEL, VIEW, LAND, Some(Side::Right), &[first]).1,
        Side::Left
    );
    // With no side clear of it, keeping off the object still comes first.
    let everywhere = [VIEW];
    assert_eq!(
        place(spot, PANEL, VIEW, LAND, None, &everywhere).1,
        Side::Right
    );
}

#[test]
fn should_keep_a_panel_larger_than_the_window_at_its_top_left() {
    let huge = Vec2::new(2000.0, 300.0);
    assert_eq!(
        inside(
            beside(tower_at(400.0, 300.0), huge, Side::Right, LAND),
            VIEW.inflate(-12.0)
        ),
        Rect::new(12.0, 286.0, 2012.0, 586.0)
    );
}

#[test]
fn should_dock_at_the_windows_top_right() {
    assert_eq!(
        dock_column(&[PANEL], VIEW),
        [(Rect::new(1268.0, 12.0, 1588.0, 252.0), 876.0)],
        "alone, the whole height inside the window"
    );
    assert_eq!(
        dock_column(&[PANEL, PANEL], VIEW),
        [
            (Rect::new(1268.0, 12.0, 1588.0, 252.0), 432.0),
            (Rect::new(1268.0, 264.0, 1588.0, 504.0), 624.0),
        ],
        "a second panel docks 12 below the first"
    );
}

#[test]
fn should_keep_two_tall_docked_panels_inside_the_window() {
    let tall = Vec2::new(320.0, 2000.0);
    let column = dock_column(&[tall, tall], VIEW);
    // The first takes half of what the window leaves between and around them, 432; the
    // second starts 12 below it and takes the rest, to 12 above the bottom.
    assert_eq!(column[0], (Rect::new(1268.0, 12.0, 1588.0, 444.0), 432.0));
    assert_eq!(column[1], (Rect::new(1268.0, 456.0, 1588.0, 888.0), 432.0));
    // A short first panel leaves the second all the room below it.
    let column = dock_column(&[PANEL, tall], VIEW);
    assert_eq!(column[1], (Rect::new(1268.0, 264.0, 1588.0, 888.0), 624.0));
}

#[test]
fn should_land_the_hairline_level_with_the_anchor_no_higher_than_the_header() {
    let rect = Rect::new(440.0, 286.0, 760.0, 526.0);
    assert_eq!(
        landing(rect, Vec2::new(400.0, 300.0), LAND),
        Vec2::new(440.0, 300.0)
    );
    assert_eq!(
        landing(rect, Vec2::new(800.0, 600.0), LAND),
        Vec2::new(760.0, 512.0)
    );
    assert_eq!(
        landing(rect, Vec2::new(400.0, 420.0), LAND),
        Vec2::new(440.0, 420.0),
        "level with an anchor beside it"
    );
    assert_eq!(
        landing(rect, Vec2::new(400.0, 100.0), LAND),
        Vec2::new(440.0, 300.0),
        "no higher than the header"
    );
    assert_eq!(
        landing(rect, Vec2::new(500.0, 200.0), LAND),
        Vec2::new(500.0, 286.0)
    );
    assert_eq!(
        landing(rect, Vec2::new(500.0, 700.0), LAND),
        Vec2::new(500.0, 526.0)
    );
}

#[test]
fn should_run_the_leader_level_then_at_45_or_60_degrees() {
    let a = Vec2::new(100.0, 100.0);
    // Level: a straight run.
    assert_eq!(
        leader(a, Vec2::new(140.0, 100.0)),
        [
            a,
            Vec2::new(110.0, 100.0),
            Vec2::new(110.0, 100.0),
            Vec2::new(140.0, 100.0)
        ]
    );
    // 20 down over 60 across: a tail of 10, 20 across at 45°, then the landing.
    assert_eq!(
        leader(a, Vec2::new(160.0, 120.0)),
        [
            a,
            Vec2::new(110.0, 100.0),
            Vec2::new(130.0, 120.0),
            Vec2::new(160.0, 120.0)
        ]
    );
    // 40 up over 40 across, to the left: too steep for 45°, so 60°.
    let [_, bend, run, end] = leader(a, Vec2::new(60.0, 60.0));
    assert_eq!(bend, Vec2::new(90.0, 100.0));
    assert!(
        run.abs_diff_eq(Vec2::new(90.0 - 40.0 / 3_f32.sqrt(), 60.0), 1e-4),
        "{run}"
    );
    assert_eq!(end, Vec2::new(60.0, 60.0));
    // Straight above: no room for a tail, so straight.
    let up = Vec2::new(100.0, 40.0);
    assert_eq!(leader(a, up), [a, a, up, up]);
}

#[test]
fn should_hide_an_anchor_only_behind_another_box() {
    let eye = Vec3::new(0.0, 10.0, 40.0);
    let lid = Vec3::new(0.0, 8.0, 0.0);
    let own = (Vec3::new(-1.0, 0.0, -1.0), Vec3::new(1.0, 8.0, 1.0));
    assert!(!hidden(eye, lid, [own]), "its own lid holds it");
    let between = (Vec3::new(-1.0, 0.0, 19.0), Vec3::new(1.0, 12.0, 21.0));
    assert!(hidden(eye, lid, [own, between]));
    let behind = (Vec3::new(-1.0, 0.0, -21.0), Vec3::new(1.0, 12.0, -19.0));
    assert!(!hidden(eye, lid, [own, behind]));
}

fn press(app: &mut App, key: KeyCode) {
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.release(key);
    keys.clear();
    keys.press(key);
    app.update();
}

#[test]
fn should_dock_and_float_the_panel_on_its_key() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<Docked>()
        .add_systems(Update, toggle_dock);
    assert_eq!(
        *app.world().resource::<Docked>(),
        Docked(false),
        "floats at first"
    );
    press(&mut app, KeyCode::KeyI);
    assert_eq!(*app.world().resource::<Docked>(), Docked(true));
    press(&mut app, KeyCode::KeyF);
    assert_eq!(
        *app.world().resource::<Docked>(),
        Docked(true),
        "another key"
    );
    press(&mut app, KeyCode::KeyI);
    assert_eq!(*app.world().resource::<Docked>(), Docked(false));
}

/// The hairline's colour and stroke in these tests.
const INK: egui::Color32 = egui::Color32::from_rgb(10, 20, 30);

fn ink() -> egui::Stroke {
    egui::Stroke::new(1.5, INK)
}

/// A segment of a dashed hairline along y = 100, from `x0` to `x1`.
fn dash(x0: f32, x1: f32) -> egui::Shape {
    egui::Shape::line_segment([egui::pos2(x0, 100.0), egui::pos2(x1, 100.0)], ink())
}

#[test]
fn should_draw_the_hairline_solid_with_a_dot_to_an_anchor_in_view() {
    // The anchor 40 left of the panel and level with its header: a 10 tail, then level.
    let panel = Rect::new(140.0, 86.0, 460.0, 326.0);
    let anchor = egui::pos2(100.0, 100.0);
    assert_eq!(
        hairline(panel, Sight::In(Vec2::new(100.0, 100.0)), false, INK),
        [
            egui::Shape::line(
                vec![
                    anchor,
                    egui::pos2(110.0, 100.0),
                    egui::pos2(110.0, 100.0),
                    egui::pos2(140.0, 100.0)
                ],
                ink()
            ),
            egui::Shape::circle_filled(anchor, 3.0, INK),
        ]
    );
}

#[test]
fn should_dash_the_hairline_and_hollow_its_dot_when_the_anchor_is_hidden() {
    let panel = Rect::new(140.0, 86.0, 460.0, 326.0);
    // 4 on, 3 off from the anchor at 100 to the panel at 140, the dash under way at the bend
    // at 110 carried through it.
    assert_eq!(
        hairline(panel, Sight::In(Vec2::new(100.0, 100.0)), true, INK),
        [
            dash(100.0, 104.0),
            dash(107.0, 110.0),
            dash(110.0, 110.0),
            dash(110.0, 111.0),
            dash(114.0, 118.0),
            dash(121.0, 125.0),
            dash(128.0, 132.0),
            dash(135.0, 139.0),
            egui::Shape::circle_stroke(egui::pos2(100.0, 100.0), 3.0, ink()),
        ]
    );
}

#[test]
fn should_end_the_hairline_in_an_arrowhead_at_the_edge_toward_an_anchor_out_of_view() {
    // The anchor gone off the right: the hairline runs from the panel's right side to the
    // point 12 inside the edge, where a 9 long arrowhead, 8.1 across, points right.
    let panel = Rect::new(1228.0, 286.0, 1548.0, 526.0);
    let edge = Sight::Out {
        at: Vec2::new(1588.0, 300.0),
        toward: Vec2::X,
    };
    let tip = egui::pos2(1588.0, 300.0);
    assert_eq!(
        hairline(panel, edge, false, INK),
        [
            egui::Shape::line(
                vec![
                    tip,
                    egui::pos2(1578.0, 300.0),
                    egui::pos2(1578.0, 300.0),
                    egui::pos2(1548.0, 300.0)
                ],
                ink()
            ),
            egui::Shape::convex_polygon(
                vec![tip, egui::pos2(1579.0, 304.05), egui::pos2(1579.0, 295.95)],
                INK,
                egui::Stroke::NONE
            ),
        ]
    );
    assert_eq!(
        hairline(panel, edge, true, INK),
        hairline(panel, edge, false, INK),
        "an anchor out of view is never dashed"
    );
}

#[test]
fn should_keep_a_tall_panel_inside_the_window_by_its_measured_chrome() {
    // A 1600 × 900 window and a panel at its top left, 12 in, with far more rows than fit.
    let ctx = egui::Context::default();
    let input = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1600.0, 900.0),
        )),
        ..default()
    };
    let mut bottom = None;
    for _ in 0..3 {
        ctx.begin_pass(input());
        let frame = Frame {
            id: egui::Id::new("tall"),
            title: "tall".into(),
            at: egui::pos2(12.0, 12.0),
            tallest: 900.0 - 2.0 * EDGE_PX,
            docked: false,
        };
        let (response, ..) = window(&ctx, frame, |ui| {
            for row in 0..200 {
                ui.label(format!("row {row}"));
            }
        });
        bottom = response.map(|r| r.rect.bottom());
        ctx.end_pass().textures_delta.clear();
    }
    let bottom = bottom.expect("drawn");
    assert!(
        (887.0..=888.5).contains(&bottom),
        "its bottom 12 inside the window's, at 888: {bottom}"
    );
}

#[test]
fn should_keep_two_tall_docked_windows_inside_the_window_as_show_draws_them() {
    // Two docked panels with far more rows than fit, placed and drawn as `show` does: each
    // frame the column is laid out from the sizes egui measured the frame before.
    let ctx = egui::Context::default();
    let input = || egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1600.0, 900.0),
        )),
        ..default()
    };
    let ids = [egui::Id::new("process"), egui::Id::new("bus")];
    let mut drawn = Vec::new();
    for _ in 0..4 {
        ctx.begin_pass(input());
        let sizes: Vec<Vec2> = ids
            .iter()
            .map(|&id| {
                ctx.memory(|m| m.area_rect(id))
                    .map_or(FIRST_SIZE_PT, |r| Vec2::new(r.width(), r.height()))
            })
            .collect();
        drawn.clear();
        for (&id, (rect, tallest)) in ids.iter().zip(dock_column(&sizes, VIEW)) {
            let frame = Frame {
                id,
                title: "tall".into(),
                at: egui::pos2(rect.min.x, rect.min.y),
                tallest,
                docked: true,
            };
            let (response, ..) = window(&ctx, frame, |ui| {
                for row in 0..200 {
                    ui.label(format!("row {row}"));
                }
            });
            drawn.extend(response.map(|r| r.rect));
        }
        ctx.end_pass().textures_delta.clear();
    }
    let [first, second] = drawn[..] else {
        panic!("both drawn: {drawn:?}");
    };
    assert!(first.bottom() <= second.top(), "{first:?} over {second:?}");
    assert!(
        second.bottom() <= 888.5,
        "the second's bottom 12 inside the window's: {second:?}"
    );
    assert!(
        (440.0..=446.0).contains(&first.bottom()),
        "the first takes about half: {first:?}"
    );
}
