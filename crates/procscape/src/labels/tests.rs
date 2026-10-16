//! Tests of [`super`].

use super::*;

fn slot(text: &str, x: f32, distance: f32) -> Slot {
    tiered(text, x, Tier::Landscape, distance)
}

fn tiered(text: &str, x: f32, tier: Tier, distance: f32) -> Slot {
    Slot::new(
        Vec2::new(x, 100.0),
        Vec2::new(40.0, 14.0),
        Depth { tier, distance },
        text_hash(text),
    )
}

fn placed(slots: &[Slot]) -> Vec<usize> {
    let (mut order, mut placed) = (Vec::new(), Vec::new());
    place(slots, &[], &mut order, &mut placed);
    placed
}

#[test]
fn should_keep_the_nearer_of_two_overlapping_labels() {
    assert_eq!(
        placed(&[slot("far", 10.0, 80.0), slot("near", 30.0, 20.0)]),
        [1]
    );
}

#[test]
fn should_draw_a_tower_label_a_nearer_stratum_label_overlaps() {
    let text = "machine · cores, memory, device nodes · not yet drawn";
    let stratum = tiered(text, 20.0, Tier::Frame, 5.0);
    let tower = slot("zsh", 30.0, 80.0);
    let terminal = tiered(":443", 400.0, Tier::Terminals, 90.0);
    assert_eq!(
        placed(&[stratum, tower, terminal]),
        [1, 2],
        "the frame gives way"
    );
    let clear = tiered(text, 700.0, Tier::Frame, 5.0);
    assert_eq!(
        placed(&[clear, tower, terminal]),
        [1, 2, 0],
        "and is drawn last"
    );
}

#[test]
fn should_stand_a_stratum_label_whole_inside_the_view_or_not_at_all() {
    let view = Rect::new(0.0, 0.0, 1600.0, 900.0);
    let label = Vec2::new(400.0, 17.0);
    let edge = STRATUM_EDGE_PX;
    assert_eq!(
        stratum_sight(view, label),
        Some(Rect::new(
            200.0 + edge,
            17.0 + edge,
            1400.0 - edge,
            900.0 - edge
        ))
    );
    // At twice the zoom the label is twice the size, and stands further in.
    assert_eq!(
        stratum_sight(view, label * 2.0),
        Some(Rect::new(
            400.0 + edge,
            34.0 + edge,
            1200.0 - edge,
            900.0 - edge
        ))
    );
    // A view narrower than the label, or too short for it, has no room for it.
    assert_eq!(
        stratum_sight(Rect::new(0.0, 0.0, 410.0, 900.0), label),
        None
    );
    assert_eq!(
        stratum_sight(Rect::new(0.0, 0.0, 1600.0, 30.0), label),
        None
    );
}

#[test]
fn should_draw_the_same_text_once_per_repeat_distance() {
    let s = [
        slot("kworker", 0.0, 10.0),
        slot("kworker", 60.0, 11.0),
        slot("kworker", 200.0, 12.0),
        slot("zsh", 60.0 + 50.0, 13.0),
    ];
    assert_eq!(placed(&s), [0, 2, 3]);
}

#[test]
fn should_fade_between_its_distances() {
    assert!((fade(80.0, TOWER_FADE) - 1.0).abs() < 1e-6);
    assert!((fade(115.0, TOWER_FADE) - 0.5).abs() < 1e-6);
    assert!(fade(150.0, TOWER_FADE).abs() < 1e-6);
}

#[test]
fn should_label_terminals_within_reach_after_others_and_the_selected_ones_anywhere() {
    // An end-piece 0.5 tall on the floor: its label's anchor stands 0.3 over its top.
    let terminal = crate::terminals::DrawnTerminal {
        id: procscape_protocol::ProcessId {
            pid: 7,
            start_ticks: 1,
        },
        class: crate::terminals::Class::Listening,
        count: 1,
        text: "tcp/22".into(),
        category: 3,
        base: Vec3::ZERO,
        size: Vec3::new(1.0, 0.5, 1.0),
    };
    let at =
        |x: f32, selected: bool| terminal_label(terminal.top(), Vec3::new(x, 0.8, 0.0), selected);
    let (anchor, depth) = at(44.0, false).expect("within reach");
    assert!(
        anchor.abs_diff_eq(Vec3::new(0.0, 0.8, 0.0), 1e-6),
        "{anchor}"
    );
    assert_eq!(depth.tier, Tier::Terminals);
    assert!((depth.distance - 44.0).abs() < 1e-4);
    assert_eq!(at(46.0, false), None);
    let (_, depth) = at(500.0, true).expect("the selected process's, anywhere");
    assert_eq!(depth.tier, Tier::SelectedTerminals);
    assert!((depth.distance - 500.0).abs() < 1e-3);
}

#[test]
fn should_label_a_collar_with_its_count_as_a_terminal_is_labelled() {
    // A beam rising to a horizon at 54, its collar's top at 54.15.
    let beam = crate::beams::DrawnBeam {
        id: procscape_protocol::ProcessId {
            pid: 7,
            start_ticks: 1,
        },
        count: 37,
        text: "off host ×37".into(),
        category: 3,
        line: vec![
            Vec3::new(0.0, 4.0, 2.0),
            Vec3::new(0.0, 4.0, 5.65),
            Vec3::new(0.0, 54.15, 5.65),
        ],
        width_px: 3.0,
        fans: Vec::new(),
    };
    assert_eq!(beam.text, "off host ×37");
    let eye = Vec3::new(44.0, 54.45, 5.65);
    let (anchor, depth) = terminal_label(beam.top(), eye, false).expect("within reach");
    assert!(
        anchor.abs_diff_eq(Vec3::new(0.0, 54.45, 5.65), 1e-4),
        "{anchor}"
    );
    assert_eq!(depth.tier, Tier::Terminals);
    assert_eq!(terminal_label(beam.top(), eye + Vec3::X * 2.0, false), None);
    let (_, depth) = terminal_label(beam.top(), eye * 10.0, true).expect("selected: anywhere");
    assert_eq!(depth.tier, Tier::SelectedTerminals);
}

#[test]
fn should_draw_the_selected_label_in_full_first_at_any_distance() {
    assert_eq!(
        tower_label(1_000.0, true, true),
        Some((
            Depth {
                tier: Tier::SelectedTower,
                distance: 1_000.0
            },
            1.0
        ))
    );
    assert_eq!(tower_label(1_000.0, false, false), None);
    assert_eq!(tower_label(60.0, false, true), None, "a hull names it");
    assert_eq!(
        tower_label(60.0, false, false),
        Some((
            Depth {
                tier: Tier::Landscape,
                distance: 60.0
            },
            1.0
        ))
    );
}

#[test]
fn should_label_firmware_as_a_tower_and_the_selected_piece_anywhere_after_the_tower() {
    assert_eq!(firmware_label(60.0, false), tower_label(60.0, false, false));
    assert_eq!(firmware_label(1_000.0, false), None, "faded out");
    assert_eq!(
        firmware_label(1_000.0, true),
        Some((
            Depth {
                tier: Tier::SelectedTerminals,
                distance: 1_000.0
            },
            1.0
        ))
    );
}

#[test]
fn should_place_by_tier_before_distance() {
    // Four overlapping labels: the far selected tower's wins, then its terminal's, then
    // the landscape's, then another terminal's, however near.
    let s = [
        tiered("terminal", 0.0, Tier::Terminals, 1.0),
        tiered("process", 2.0, Tier::Landscape, 30.0),
        tiered("selected terminal", 4.0, Tier::SelectedTerminals, 900.0),
        tiered("selected", 6.0, Tier::SelectedTower, 1_000.0),
    ];
    let (mut order, mut placed) = (Vec::new(), Vec::new());
    place(&s, &[], &mut order, &mut placed);
    assert_eq!(order, [3, 2, 1, 0]);
    assert_eq!(placed, [3], "they overlap, so only the first stands");
}

#[test]
fn should_draw_no_label_over_the_inspectors_panel() {
    // The panel covers x 0–50, y 60–120; the selected tower's label at x 30 spans 8–52.
    let panel = Rect::new(0.0, 60.0, 50.0, 120.0);
    let s = [
        tiered("selected", 30.0, Tier::SelectedTower, 10.0),
        slot("zsh", 300.0, 20.0),
        tiered("machine", 49.0, Tier::Frame, 5.0),
    ];
    let (mut order, mut placed) = (Vec::new(), Vec::new());
    place(&s, &[panel], &mut order, &mut placed);
    assert_eq!(
        placed,
        [1],
        "every label it overlaps gives way, the selected one's too"
    );
    place(&s, &[], &mut order, &mut placed);
    assert_eq!(
        placed,
        [0, 1],
        "without the panel the selected label stands"
    );
}
