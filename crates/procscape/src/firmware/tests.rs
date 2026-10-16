//! Tests of [`super`].

use bevy::light::NotShadowCaster;
use procscape_protocol::{DeviceFirmware, SystemFirmware};

use super::*;

fn device(name: &str, version: &str) -> DeviceFirmware {
    DeviceFirmware {
        name: name.to_owned(),
        version: version.to_owned(),
    }
}

/// A desktop's firmware, every piece present.
fn desktop() -> Firmware {
    Firmware {
        system: Some(SystemFirmware {
            vendor: "Vendor Co.".into(),
            version: "2.A91".into(),
            date: "09/09/2025".into(),
            board: "BOARD-1".into(),
        }),
        efi: Efi::Variables(123),
        tpm: Some(2),
        microcode: vec!["0xb404035".into()],
        gpus: vec![device("card0", "102-A"), device("card1", "113-B")],
        disks: vec![device("nvme0", "0B2QNXH7")],
    }
}

#[test]
fn should_lay_each_piece_in_a_stable_order_with_its_label() {
    let laid: Vec<(Piece, String)> = pieces(&desktop())
        .into_iter()
        .map(|(piece, text, _)| (piece, text))
        .collect();
    assert_eq!(
        laid,
        [
            (Piece::Microcode, "microcode 0xb404035".to_owned()),
            (Piece::Disk(0), "nvme0 firmware 0B2QNXH7".to_owned()),
            (Piece::Gpu(0), "card0 VBIOS 102-A".to_owned()),
            (Piece::Gpu(1), "card1 VBIOS 113-B".to_owned()),
            (Piece::System, "Vendor Co. 2.A91 · 09/09/2025".to_owned()),
            (Piece::Efi, "EFI variables ×123".to_owned()),
            (Piece::Tpm, "TPM 2".to_owned()),
        ]
    );
}

#[test]
fn should_size_tablets_and_step_the_efi_tablet_with_its_count() {
    let side = |efi| {
        let firmware = Firmware {
            efi,
            ..Firmware::default()
        };
        pieces(&firmware).first().map(|(_, _, size)| size.x)
    };
    assert_eq!(side(Efi::Absent), None, "no EFI, no tablet");
    assert_eq!(side(Efi::Unlisted), Some(DEVICE_SIDE));
    assert_eq!(side(Efi::Variables(1)), Some(DEVICE_SIDE));
    assert_eq!(side(Efi::Variables(4)), Some(DEVICE_SIDE * 1.5));
    assert_eq!(side(Efi::Variables(16)), Some(DEVICE_SIDE * 2.0));
    assert_eq!(side(Efi::Variables(123)), Some(DEVICE_SIDE * 2.0), "capped");
    let sizes: Vec<Vec3> = pieces(&desktop()).into_iter().map(|p| p.2).collect();
    assert_eq!(sizes[0], Vec3::new(DEVICE_SIDE, THICKNESS, DEVICE_SIDE));
    assert_eq!(sizes[4], Vec3::new(SYSTEM_SIDE, THICKNESS, SYSTEM_SIDE));
    assert_eq!(sizes[6], Vec3::splat(TPM_SIDE));
}

#[test]
fn should_lay_one_row_on_bedrock_centred_on_the_floor() {
    let centre = Vec2::new(40.0, -12.0);
    let laid = lay(&desktop(), centre);
    let bedrock = Stratum::Bedrock.level(0);
    for (a, b) in laid.iter().zip(&laid[1..]) {
        let gap = b.bounds().0.x - a.bounds().1.x;
        assert!((gap - GAP).abs() < 1e-4, "{gap}");
    }
    let (lo, hi) = (laid[0].bounds().0.x, laid[laid.len() - 1].bounds().1.x);
    assert!(((lo + hi) * 0.5 - centre.x).abs() < 1e-4, "centred on x");
    for piece in &laid {
        assert!((piece.at.z - centre.y).abs() < 1e-6, "on the centre's z");
        let (low, high) = piece.bounds();
        assert!(low.y > bedrock && low.y - bedrock < 0.05, "on bedrock");
        assert!(
            high.y - bedrock <= procscape_layout::OBJECT_BAND,
            "within its band"
        );
        assert_eq!(piece.top(), piece.at + Vec3::Y * piece.size.y);
    }
}

#[test]
fn should_draw_nothing_for_a_host_without_firmware() {
    assert!(lay(&Firmware::default(), Vec2::ZERO).is_empty());
    let unlisted = Firmware {
        efi: Efi::Unlisted,
        ..Firmware::default()
    };
    assert_eq!(pieces(&unlisted)[0].1, "EFI variables · not listed");
}

#[test]
fn should_label_the_system_firmware_with_what_its_table_gave() {
    assert_eq!(
        system_text("AMI", "2.A91", "09/09/2025"),
        "AMI 2.A91 · 09/09/2025"
    );
    assert_eq!(system_text("SeaBIOS", "", ""), "SeaBIOS");
    assert_eq!(
        system_text("", "", "01/01/2011"),
        "system firmware · 01/01/2011"
    );
    assert_eq!(system_text("", "", ""), "system firmware");
}

#[test]
fn should_name_each_piece_as_the_dev_socket_does() {
    for piece in [
        Piece::Microcode,
        Piece::Disk(3),
        Piece::Gpu(1),
        Piece::System,
        Piece::Efi,
        Piece::Tpm,
    ] {
        assert_eq!(Piece::named(&piece.name()), Some(piece), "{piece:?}");
    }
    assert_eq!(Piece::Gpu(1).name(), "card1");
    assert_eq!(Piece::named("card1-DP-1"), None);
    assert_eq!(Piece::named("bios"), None);
    assert_eq!(Piece::Disk(0).beneath(), Some(Device::DiskSlab(0)));
    assert_eq!(Piece::System.beneath(), None);
}

/// An app with the firmware drawn over boxes that are stored but never rendered.
fn app() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(Faceted {
            cube: Handle::default(),
            solid: Handle::default(),
            lid: Handle::default(),
            join: Handle::default(),
            slab: Handle::default(),
        })
        .init_resource::<FloorBounds>()
        .add_plugins(FirmwarePlugin);
    app
}

/// Each box drawn: its entity, its translation and its tag.
fn boxes(app: &mut App) -> Vec<(Entity, Vec3, MeshTag, bool)> {
    let world = app.world_mut();
    let mut boxes: Vec<_> = world
        .query::<(
            Entity,
            &FirmwarePart,
            &Transform,
            &MeshTag,
            Has<NotShadowCaster>,
        )>()
        .iter(world)
        .map(|(e, part, t, tag, shadowless)| (part.0, e, t.translation, tag.clone(), shadowless))
        .collect();
    boxes.sort_by_key(|b| b.0);
    boxes
        .into_iter()
        .map(|(_, e, at, tag, s)| (e, at, tag, s))
        .collect()
}

#[test]
fn should_spawn_one_shared_steel_box_per_piece_once_and_move_it_with_the_floor() {
    let mut app = app();
    app.update();
    assert!(
        boxes(&mut app).is_empty(),
        "nothing before the feed sends any"
    );
    app.insert_resource(FirmwareInfo(Some(desktop())));
    app.update();
    let first = boxes(&mut app);
    assert_eq!(first.len(), 7);
    assert!(
        first.iter().all(|b| b.2 == tag(false) && b.3),
        "steel, no shadow"
    );

    // The floor grows: the same boxes move.
    app.insert_resource(FloorBounds {
        lo: Vec2::new(100.0, 0.0),
        hi: Vec2::new(300.0, 50.0),
    });
    app.update();
    let moved = boxes(&mut app);
    assert_eq!(
        moved.iter().map(|b| b.0).collect::<Vec<_>>(),
        first.iter().map(|b| b.0).collect::<Vec<_>>(),
        "moved in place, not spawned again"
    );
    let centre = app.world().resource::<FloorBounds>().floor().0;
    let drawn = &app.world().resource::<DrawnFirmware>().0;
    let span = (drawn[0].bounds().0.x + drawn[6].bounds().1.x) * 0.5;
    assert!((span - centre.x).abs() < 1e-3);
    assert_eq!(moved[0].1, drawn[0].transform().translation);

    // The same firmware again, as a resync sends it, changes nothing.
    app.world_mut()
        .resource_mut::<FirmwareInfo>()
        .set_if_neq(FirmwareInfo(Some(desktop())));
    app.update();
    assert_eq!(boxes(&mut app)[0].0, first[0].0);
}

#[test]
fn should_mark_the_selected_piece_and_drop_a_selection_no_longer_drawn() {
    let mut app = app();
    app.insert_resource(FirmwareInfo(Some(desktop())));
    app.update();
    app.insert_resource(SelectedFirmware(Some(Piece::Tpm)));
    app.update();
    let tags: Vec<MeshTag> = boxes(&mut app).into_iter().map(|b| b.2).collect();
    assert_eq!(tags[6], tag(true), "the TPM, selected");
    assert!(tags[..6].iter().all(|t| *t == tag(false)));

    // Another collector, on a host with no TPM: the selection goes with the cube.
    app.insert_resource(FirmwareInfo(Some(Firmware {
        tpm: None,
        ..desktop()
    })));
    app.update();
    assert_eq!(app.world().resource::<SelectedFirmware>().0, None);
    assert_eq!(boxes(&mut app).len(), 6);
}

#[test]
fn should_list_what_was_read_and_what_was_not_in_each_panel() {
    let firmware = desktop();
    let (rows, note) = panel::rows(Piece::System, &firmware);
    assert_eq!(
        rows,
        [
            ("Vendor", "Vendor Co.".to_owned()),
            ("Version", "2.A91".to_owned()),
            ("Date", "09/09/2025".to_owned()),
            ("Board", "BOARD-1".to_owned()),
        ]
    );
    assert!(note.contains("Serial numbers"), "{note}");
    let (rows, _) = panel::rows(Piece::Gpu(1), &firmware);
    assert_eq!(
        rows[..2],
        [
            ("Device", "card1".to_owned()),
            ("Revision", "113-B".to_owned())
        ]
    );
    let (rows, note) = panel::rows(Piece::Efi, &firmware);
    assert_eq!(rows, [("Variables", "123".to_owned())]);
    assert!(note.contains("no variable's contents"), "{note}");
    assert_eq!(panel::title(Piece::Disk(0)), "nvme0 firmware · bedrock");
}
