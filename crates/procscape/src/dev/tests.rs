//! Tests of [`super`].

use super::{
    FlyRequest, OrbitCamera, SelectRequest, json_string, parse_fly, parse_orbit, parse_select,
};
use crate::{routes::Kind, terminals::Class};
use bevy::math::{Vec2, Vec3};

const ORBIT: OrbitCamera = OrbitCamera {
    target: Vec3::ZERO,
    yaw: 0.0,
    pitch: 0.5,
    distance: 100.0,
};

#[test]
fn should_escape_quotes_backslashes_and_controls() {
    assert_eq!(json_string(r#"a"b\c"#), r#""a\"b\\c""#);
    assert_eq!(json_string("line\nbreak"), r#""line\u000abreak""#);
}

#[test]
fn should_pass_plain_text_through() {
    assert_eq!(json_string("/tmp/shot.png"), r#""/tmp/shot.png""#);
}

#[test]
fn should_set_orbit_with_and_without_target() {
    let o = parse_orbit("1 0.7 160", ORBIT).unwrap();
    assert_eq!(
        (o.yaw, o.pitch, o.distance, o.target),
        (1.0, 0.7, 160.0, Vec3::ZERO)
    );
    let o = parse_orbit("1 0.7 160 -60 0 40", ORBIT).unwrap();
    assert_eq!(o.target, Vec3::new(-60.0, 0.0, 40.0));
}

#[test]
fn should_refuse_non_finite_or_out_of_range_orbit() {
    for bad in [
        "NaN 0.5 100",
        "0 inf 100",
        "0 0.5 -1",
        "0 3 100",
        "0 0.5 100 1 2",
        "a b c",
        "",
    ] {
        assert!(
            parse_orbit(bad, ORBIT).is_err(),
            "{bad:?} should be refused"
        );
    }
}

#[test]
fn should_parse_a_fly_pose_or_off_and_refuse_the_rest() {
    assert_eq!(parse_fly("off"), Ok(FlyRequest::Exit));
    assert_eq!(parse_fly("on"), Ok(FlyRequest::Enter(None)));
    assert!(matches!(
        parse_fly("1 2 3 0.5 -0.3"),
        Ok(FlyRequest::Enter(Some(_)))
    ));
    for bad in [
        "",
        "1 2 3",
        "1 2 3 0 2",
        "1 2 NaN 0 0",
        "a b c d e",
        "1 2 3 4 5 6",
    ] {
        assert!(parse_fly(bad).is_err(), "{bad:?} should be refused");
    }
}

#[test]
fn should_set_the_bus_filter_only_with_a_bus_selected() {
    use crate::{
        inspector::BusFilter,
        routes::BusKey,
        select::{BusSelection, SelectedBus},
    };
    let mut filter = BusFilter::default();
    let none = SelectedBus(None);
    assert!(super::set_filter("dbus", &none, &mut filter).starts_with(r#"{"ok":false"#));
    assert_eq!(filter.0, "");
    let id = procscape_protocol::ProcessId {
        pid: 7,
        start_ticks: 1,
    };
    let bus = SelectedBus(Some(BusSelection {
        key: BusKey {
            a: id,
            b: id,
            kind: Kind::Unix,
        },
        at: Vec3::ZERO,
        chosen: false,
        click: 1,
    }));
    assert_eq!(
        super::set_filter("dbus", &bus, &mut filter),
        r#"{"ok":true}"#
    );
    assert_eq!(filter.0, "dbus");
    assert_eq!(super::set_filter("", &bus, &mut filter), r#"{"ok":true}"#);
    assert_eq!(filter.0, "", "no text shows every bus");
}

#[test]
fn should_parse_select_and_click_and_refuse_the_rest() {
    assert_eq!(parse_select("select", "42"), Ok(SelectRequest::Pid(42)));
    assert_eq!(
        parse_select("select", "42 listening"),
        Ok(SelectRequest::Terminal(42, Class::Listening))
    );
    assert_eq!(
        parse_select("select", "42 Unplaced"),
        Ok(SelectRequest::Terminal(42, Class::Unplaced))
    );
    assert_eq!(parse_select("select", "none"), Ok(SelectRequest::Clear));
    assert_eq!(
        parse_select("select", "bus 42 7"),
        Ok(SelectRequest::Bus(42, 7, None))
    );
    assert_eq!(
        parse_select("select", "bus 42 7 Pipe"),
        Ok(SelectRequest::Bus(42, 7, Some(Kind::Pipe)))
    );
    assert_eq!(
        parse_select("click", "800 450.5"),
        Ok(SelectRequest::At(Vec2::new(800.0, 450.5)))
    );
    for (verb, bad) in [
        ("select", ""),
        ("select", "-1"),
        ("select", "42 gateway"),
        ("select", "42 listening 1"),
        ("select", "1 2"),
        ("select", "bus 42"),
        ("select", "bus 42 7 tcp"),
        ("select", "bus 42 x"),
        ("select", "bus 42 7 pipe 1"),
        ("click", ""),
        ("click", "1"),
        ("click", "1 2 3"),
        ("click", "NaN 2"),
        ("click", "a b"),
    ] {
        assert!(
            parse_select(verb, bad).is_err(),
            "{verb} {bad:?} should be refused"
        );
    }
}
