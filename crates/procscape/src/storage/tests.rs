//! Tests of [`super`]: the layout, the links, the panels and the stratum's lifecycle.

use std::collections::HashMap;

use bevy::prelude::*;
use procscape_layout::{Point, Spot, Stratum};
use procscape_protocol::{
    DiskIo, FileLinks, FsKind, PathId, Perms, ProcessId, Region, Storage, SwapKind, encode_dev,
};

use super::{
    DiskRates, DrawnStorage, Glow, MappedCard, MappedCards, Rate, SelectedStorage, StorageKey,
    StorageLabels, StoragePart, StoragePlugin, StorageScene,
    layout::{self, Finish, Owner, PLATE, PartKey, Role, SIDE, SLAB, lay},
    links::links,
    looking_below,
    panel::{self, MAX_HOLDERS},
};
use crate::{camera::OrbitCamera, demo, towers::Tower};

fn id(pid: u32) -> ProcessId {
    ProcessId {
        pid,
        start_ticks: u64::from(pid),
    }
}

/// The demo's storage, which holds every form: disks, partitions, a LUKS holder, local,
/// memory, overlay, network and FUSE filesystems, and swap on a partition and on zram.
fn storage() -> Storage {
    demo::storage_fixture()
}

const LEVEL: f32 = -72.0;

fn laid() -> layout::Layout {
    lay(&storage(), Vec2::ZERO, LEVEL)
}

#[test]
fn should_stand_the_disks_in_a_row_on_the_slab_sized_by_capacity() {
    let l = laid();
    let disks: Vec<&layout::Placed> = l
        .placed
        .iter()
        .filter(|p| matches!(p.key, StorageKey::Disk(_)) && p.lo.y == LEVEL)
        .collect();
    assert_eq!(
        disks.len(),
        4,
        "sda, sdb, zram0 and nvme0n1; dm-0 stands on nvme0n1"
    );
    for pair in disks.windows(2) {
        assert!(
            pair[0].hi.x + layout::GAP <= pair[1].lo.x + 1e-3,
            "a gap between disks"
        );
    }
    for d in &disks {
        let side = d.hi.x - d.lo.x;
        assert!((SIDE.0..=SIDE.1).contains(&side), "{side}");
        assert!((d.hi.y - d.lo.y - SLAB).abs() < 1e-4);
    }
    let nvme = l.find(StorageKey::Disk(encode_dev(259, 0))).unwrap();
    let sda = l.find(StorageKey::Disk(encode_dev(8, 0))).unwrap();
    assert!(
        nvme.hi.x - nvme.lo.x > sda.hi.x - sda.lo.x,
        "twice the size, a wider slab"
    );
    let usb = l.find(StorageKey::Disk(encode_dev(8, 16))).unwrap();
    assert!(
        (usb.hi.x - usb.lo.x - SIDE.0).abs() < 1e-4,
        "a small stick at the narrowest"
    );
}

#[test]
fn should_stand_a_holder_on_its_part_and_a_filesystem_on_the_holder() {
    let l = laid();
    let nvme = l.find(StorageKey::Disk(encode_dev(259, 0))).unwrap();
    let luks = l.find(StorageKey::Disk(encode_dev(254, 0))).unwrap();
    let home = l.find(StorageKey::Fs(encode_dev(0, 40))).unwrap();
    assert!(
        luks.lo.y > nvme.hi.y,
        "on the partition's stripe, over the disk"
    );
    assert!(luks.lo.x >= nvme.lo.x && luks.hi.x <= nvme.hi.x);
    assert!(
        (home.lo.y - luks.hi.y).abs() < 1e-4,
        "the plate on the holder"
    );
    assert!((home.hi.y - home.lo.y - PLATE).abs() < 1e-4);
    assert_eq!(luks.label, "home", "a holder by its device-mapper name");
    assert_eq!(home.label, "/home, /home/demo/.cache, /var/lib/flatpak +2");
}

#[test]
fn should_draw_a_plates_used_share_solid_and_the_rest_clear() {
    let l = laid();
    let root = l.find(StorageKey::Fs(demo::ROOT)).unwrap();
    let on_root: Vec<&layout::Part> = l
        .parts
        .iter()
        .filter(|p| (p.centre.y - p.size.y * 0.5 - root.lo.y).abs() < 1e-4)
        .filter(|p| p.centre.x > root.lo.x && p.centre.x < root.hi.x)
        .filter(|p| p.centre.z > root.lo.z && p.centre.z < root.hi.z)
        .collect();
    let solid: f32 = on_root
        .iter()
        .filter(|p| p.finish == Finish::Solid)
        .map(|p| p.size.x)
        .sum();
    let clear: f32 = on_root
        .iter()
        .filter(|p| p.finish == Finish::Clear)
        .map(|p| p.size.x)
        .sum();
    let share = solid / (solid + clear);
    assert!((share - 412.0 / 914.0).abs() < 0.01, "{share}");
    let (core, sheet): (Vec<&layout::Part>, Vec<&layout::Part>) =
        on_root.iter().partition(|p| p.finish == Finish::Solid);
    assert!(
        sheet.iter().all(|s| s.size.y < core[0].size.y),
        "the free share is a thinner sheet than the used core"
    );
}

#[test]
fn should_put_what_stands_on_nothing_named_in_rows_beside_the_disks() {
    let l = laid();
    let disk_z = l.find(StorageKey::Disk(encode_dev(8, 0))).unwrap();
    let nas = l.find(StorageKey::Fs(encode_dev(0, 60))).unwrap();
    let sshfs = l.find(StorageKey::Fs(encode_dev(0, 61))).unwrap();
    let tmp = l.find(StorageKey::Fs(encode_dev(0, 38))).unwrap();
    assert!(
        nas.lo.z > disk_z.hi.z && sshfs.lo.z > disk_z.hi.z,
        "behind the disks"
    );
    assert!(tmp.hi.z < disk_z.lo.z, "memory in front of them");
    assert_eq!((nas.lo.y, tmp.lo.y), (LEVEL, LEVEL));
    assert_eq!(
        l.dashed.len(),
        2,
        "the network share and the sshfs mount are dashed"
    );
    assert!(nas.label.ends_with("· nas.lan:/export/media"));
    // Overlays stand on the root's plate, side by side.
    let root = l.find(StorageKey::Fs(demo::ROOT)).unwrap();
    for minor in [97, 98] {
        let o = l.find(StorageKey::Fs(encode_dev(0, minor))).unwrap();
        assert!((o.lo.y - root.hi.y).abs() < 1e-4);
        assert!(o.lo.x >= root.lo.x && o.hi.x <= root.hi.x);
        assert_eq!(o.label, "overlay");
    }
}

#[test]
fn should_lay_swap_on_its_partition_and_its_used_share_solid() {
    let s = storage();
    let l = lay(&s, Vec2::ZERO, LEVEL);
    let sda = l.find(StorageKey::Disk(encode_dev(8, 0))).unwrap();
    let swap_parts: Vec<&layout::Part> = l
        .parts
        .iter()
        .filter(|p| p.color == layout::swap_color())
        .collect();
    assert_eq!(swap_parts.len(), 4, "two areas, each used and free");
    assert!(
        swap_parts
            .iter()
            .any(|p| p.centre.x > sda.lo.x && p.centre.x < sda.hi.x),
        "one on sda2"
    );
    assert!(s.swaps.iter().all(|w| w.kind == SwapKind::Partition));
}

#[test]
fn should_lay_nothing_for_no_storage_and_skip_a_holder_whose_parts_are_unknown() {
    assert_eq!(
        lay(&Storage::default(), Vec2::ZERO, LEVEL),
        layout::Layout::default()
    );
    let mut s = storage();
    s.devices.retain(|d| d.dev != encode_dev(259, 0));
    let l = lay(&s, Vec2::ZERO, LEVEL);
    assert!(l.find(StorageKey::Disk(encode_dev(254, 0))).is_none());
    assert!(
        l.find(StorageKey::Fs(encode_dev(0, 40))).is_some(),
        "its filesystem moves to the row of those standing on nothing named"
    );
}

#[test]
fn should_rate_a_disk_by_its_moved_totals_and_glow_by_the_decade() {
    let io = |r, w, ms| DiskIo {
        dev: 1,
        sectors_read: r,
        sectors_written: w,
        io_ms: ms,
    };
    let rate = Rate::between(&io(0, 0, 0), &io(2048, 0, 500), 1000).unwrap();
    assert!(
        (rate.read - 1_048_576.0).abs() < 1e-6,
        "2048 sectors a second"
    );
    assert!((rate.busy - 0.5).abs() < 1e-9);
    assert_eq!(Rate::between(&io(0, 0, 0), &io(1, 1, 1), 0), None);
    assert!(Rate::default().glow().abs() < f32::EPSILON);
    let gig = Rate {
        read: 1e9,
        ..Rate::default()
    };
    assert!((gig.glow() - 1.0).abs() < 1e-6);
    let meg = Rate {
        write: 1e6,
        ..Rate::default()
    };
    assert!((meg.glow() - 0.5).abs() < 1e-6);
    // Totals that go backwards (a counter reset) read as nothing moved.
    assert!(
        Rate::between(&io(9, 9, 9), &io(0, 0, 0), 1000)
            .unwrap()
            .read
            .abs()
            < f64::EPSILON
    );
}

fn tower(floor: u32) -> Tower {
    Tower {
        id: id(7),
        at: Spot {
            at: Point { x: 10.0, y: 4.0 },
            floor,
        },
        category: 10,
        width: 2.0,
        height: 6.0,
    }
}

#[test]
fn should_link_from_the_riser_spot_down_to_the_ground_and_on_to_each_plate() {
    let l = laid();
    let root = l.find(StorageKey::Fs(demo::ROOT)).unwrap().top();
    let files = [(demo::ROOT, 9), (encode_dev(0, 99), 4)];
    let ground = links(&tower(0), &files, &[], &l);
    assert_eq!(ground.len(), 1, "a filesystem not drawn takes no link");
    let (link, count) = &ground[0];
    assert_eq!(*count, Some(9));
    assert_eq!(link.path.len(), 2);
    let spot = crate::beams::shape::riser_spot(Vec2::new(10.0, 4.0), 0);
    assert_eq!(link.path[0], Vec3::new(spot.x, 0.0, spot.y));
    assert_eq!(link.path[1], root);
    let upper = links(&tower(2), &files, &[], &l);
    let path = &upper[0].0.path;
    assert_eq!(path.len(), 3, "down to the ground plane first");
    assert!((path[0].y - 36.0).abs() < f32::EPSILON);
    assert!(path[1].y.abs() < f32::EPSILON);
    assert_eq!(path[1].xz(), path[0].xz());
}

#[test]
fn should_link_each_file_backed_card_from_its_side_to_its_filesystem() {
    let l = laid();
    let cards = [
        MappedCard {
            dev: demo::ROOT,
            mid: 3.0,
            half_width: 1.1,
        },
        MappedCard {
            dev: encode_dev(0, 99),
            mid: 4.0,
            half_width: 1.1,
        },
    ];
    let mapped = links(&tower(0), &[], &cards, &l);
    assert_eq!(mapped.len(), 1);
    let (link, count) = &mapped[0];
    assert!(link.mapped && count.is_none());
    assert_eq!(link.path[0], Vec3::new(11.1, 3.0, 4.0));
}

fn region(start: u64, len: u64, dev: u32, inode: u64) -> Region {
    Region {
        start,
        end: start + len,
        perms: Perms(Perms::READ),
        offset: 0,
        dev,
        inode,
        path: PathId(u32::try_from(inode).unwrap_or(0)),
    }
}

#[test]
fn should_find_the_file_backed_cards_of_a_stacked_tower() {
    let regions = vec![
        region(0x1000, 0x4000, demo::ROOT, 5),
        region(0x10000, 0x4000, 0, 0),
        region(0x20000, 0x4000, encode_dev(0, 1), 9),
        region(0x30000, 0x4000, demo::ROOT, 6),
    ];
    let cards = crate::cards::cards(&regions, |_| "/usr/lib/libx.so.1");
    let (_, stacked) = crate::slots::Layout::new(cards, 1.0);
    let mapped = MappedCard::of(&regions, &stacked, |dev| dev == demo::ROOT);
    assert_eq!(
        mapped.len(),
        2,
        "the anonymous card and the memfd's are not linked"
    );
    assert!(
        mapped[0].mid < mapped[1].mid,
        "bottom to top, in address order"
    );
    assert!(
        mapped
            .iter()
            .all(|c| c.dev == demo::ROOT && c.half_width > 0.0)
    );
}

fn scene() -> StorageScene {
    let mut s = storage();
    s.io = demo::storage_io(0);
    StorageScene {
        storage: s,
        files: HashMap::from([
            (id(1), FileLinks::from_counts([(demo::ROOT, 3)], 0)),
            (
                id(2),
                FileLinks::from_counts([(demo::ROOT, 9), (encode_dev(0, 40), 1)], 2),
            ),
            (id(3), FileLinks::from_counts([(encode_dev(0, 40), 4)], 0)),
        ]),
        at_ms: 0,
    }
}

#[test]
fn should_list_the_processes_holding_files_on_a_filesystem_most_first() {
    let names = |id: ProcessId| Some(format!("p{}", id.pid));
    let p = panel::panel(
        &scene(),
        &DiskRates::default(),
        StorageKey::Fs(demo::ROOT),
        names,
    )
    .unwrap();
    assert_eq!(p.title, "filesystem · /");
    assert_eq!(p.list, ["p2 · 2 · ×9", "p1 · 1 · ×3"]);
    assert_eq!(
        p.list_title.as_deref(),
        Some("2 processes hold 12 files open")
    );
    assert!(p.facts.iter().any(|(k, v)| k == "On" && v == "sda3"));
    assert!(
        p.facts
            .iter()
            .any(|(k, v)| k == "Used" && v.contains("(45%)"))
    );
    let nas = panel::panel(
        &scene(),
        &DiskRates::default(),
        StorageKey::Fs(encode_dev(0, 60)),
        names,
    )
    .unwrap();
    assert!(
        nas.facts
            .iter()
            .any(|(k, v)| k == "Usage" && v.contains("server"))
    );
    assert_eq!(
        nas.list_title.as_deref(),
        Some("No process holds a file open on it")
    );

    let mut crowded = scene();
    crowded.files = (1..=50)
        .map(|n| (id(n), FileLinks::from_counts([(demo::ROOT, 1)], 0)))
        .collect();
    let p = panel::panel(
        &crowded,
        &DiskRates::default(),
        StorageKey::Fs(demo::ROOT),
        names,
    )
    .unwrap();
    assert_eq!(p.list.len(), MAX_HOLDERS);
    assert!(
        p.note
            .unwrap()
            .starts_with("10 more processes; 50 files in all.")
    );
}

#[test]
fn should_show_a_disks_parts_what_it_holds_and_its_rates() {
    let rates = DiskRates(HashMap::from([(
        encode_dev(8, 0),
        Rate {
            read: 1024.0,
            write: 2.0 * 1_048_576.0,
            busy: 0.25,
        },
    )]));
    let p = panel::panel(&scene(), &rates, StorageKey::Disk(encode_dev(8, 0)), |_| {
        None
    })
    .unwrap();
    assert_eq!(p.title, "disk · sda");
    assert_eq!(
        p.list,
        [
            "sda1 · 1.0 GiB · vfat /efi",
            "sda2 · 16.0 GiB · swap",
            "sda3 · 914.0 GiB · ext4 /"
        ]
    );
    let fact = |k: &str| p.facts.iter().find(|f| f.0 == k).map(|f| f.1.as_str());
    assert_eq!(fact("Writes"), Some("2.0 MiB/s"));
    assert_eq!(fact("Busy"), Some("25%"));
    let luks = panel::panel(
        &scene(),
        &rates,
        StorageKey::Disk(encode_dev(254, 0)),
        |_| None,
    )
    .unwrap();
    assert_eq!(luks.title, "disk · home");
    assert_eq!(
        luks.facts
            .iter()
            .find(|f| f.0 == "Built from")
            .map(|f| f.1.as_str()),
        Some("nvme0n1p1")
    );
    assert!(panel::panel(&scene(), &rates, StorageKey::Disk(77), |_| None).is_none());
}

#[test]
fn should_keep_the_camera_under_the_floor_when_it_looks_below() {
    let orbit = OrbitCamera {
        target: Vec3::ZERO,
        yaw: 0.6,
        pitch: 1.2,
        distance: 300.0,
    };
    let l = laid();
    let looked = looking_below(orbit, l.bounds().unwrap());
    assert!(looked.transform().translation.y < 0.0, "{looked:?}");
    assert!(looked.target.y < -60.0);
    assert!((looked.yaw - 0.6).abs() < f32::EPSILON, "the same heading");
}

/// The storage plugin as the viewer wires it, with what it reads.
fn app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StoragePlugin))
        .init_resource::<Assets<GizmoAsset>>()
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .init_resource::<crate::scene::FloorBounds>()
        .init_resource::<crate::select::Selected>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<bevy_egui::input::EguiWantsInput>()
        .insert_resource(crate::faceted::Faceted {
            cube: Handle::default(),
            solid: Handle::default(),
            lid: Handle::default(),
            join: Handle::default(),
            slab: Handle::default(),
        });
    app
}

/// Every box and glow of the stratum standing in the world.
fn parts(app: &mut App) -> usize {
    entities(app).len()
}

/// The entities of every box and glow of the stratum.
fn entities(app: &mut App) -> std::collections::BTreeSet<Entity> {
    let world = app.world_mut();
    world
        .query_filtered::<Entity, Or<(With<StoragePart>, With<Glow>)>>()
        .iter(world)
        .collect()
}

/// The transform of the box with this key.
fn part_at(app: &mut App, key: PartKey) -> Transform {
    let world = app.world_mut();
    world
        .query::<(&StoragePart, &Transform)>()
        .iter(world)
        .find(|(p, _)| p.0 == key)
        .map(|(_, t)| *t)
        .unwrap()
}

#[test]
fn should_draw_storage_as_it_arrives_and_forget_a_selection_whose_object_went() {
    let mut app = app();
    app.update();
    assert_eq!(parts(&mut app), 0, "nothing before the feed sends storage");
    *app.world_mut().resource_mut::<StorageScene>() = scene();
    app.update();
    let drawn = app.world().resource::<DrawnStorage>().0.clone();
    assert_eq!(parts(&mut app), drawn.parts.len() + drawn.glows.len());
    assert!(
        drawn
            .placed
            .iter()
            .all(|p| p.lo.y >= Stratum::Storage.level(0) - 1e-4)
    );
    let labels = app.world().resource::<StorageLabels>().clone();
    assert_eq!(labels.objects.len(), drawn.placed.len());

    // The I/O moves: a rate, and nothing laid out again.
    let mut next = scene();
    next.storage.io = demo::storage_io(1);
    next.at_ms = 1000;
    *app.world_mut().resource_mut::<StorageScene>() = next.clone();
    app.update();
    let rates = app.world().resource::<DiskRates>().0.clone();
    assert!(rates[&encode_dev(8, 0)].write > 0.0);
    assert_eq!(app.world().resource::<DrawnStorage>().0, drawn);

    // A selected filesystem that is unmounted is forgotten.
    app.world_mut().resource_mut::<SelectedStorage>().0 = Some(StorageKey::Fs(encode_dev(0, 61)));
    next.storage
        .filesystems
        .retain(|f| f.dev != encode_dev(0, 61));
    *app.world_mut().resource_mut::<StorageScene>() = next;
    app.update();
    assert_eq!(app.world().resource::<SelectedStorage>().0, None);
    assert_eq!(parts(&mut app), {
        let d = &app.world().resource::<DrawnStorage>().0;
        d.parts.len() + d.glows.len()
    });
}

#[test]
fn should_label_the_selected_processs_counts_and_clear_them_with_the_selection() {
    let mut app = app();
    *app.world_mut().resource_mut::<StorageScene>() = scene();
    let root = app
        .world_mut()
        .spawn(Tower {
            id: id(2),
            ..tower(0)
        })
        .id();
    app.update();
    assert!(app.world().resource::<StorageLabels>().counts.is_empty());
    app.world_mut().resource_mut::<crate::select::Selected>().0 = Some(crate::select::Selection {
        id: id(2),
        root,
        focus: crate::select::Focus::Process,
    });
    *app.world_mut().resource_mut::<MappedCards>() = MappedCards(Some((
        id(2),
        vec![MappedCard {
            dev: demo::ROOT,
            mid: 1.0,
            half_width: 1.0,
        }],
    )));
    app.update();
    let counts: Vec<String> = app
        .world()
        .resource::<StorageLabels>()
        .counts
        .iter()
        .map(|c| c.0.clone())
        .collect();
    assert_eq!(counts, ["×9", "×1"], "the root's and /home's, most first");
    app.world_mut().resource_mut::<crate::select::Selected>().0 = None;
    app.update();
    assert!(app.world().resource::<StorageLabels>().counts.is_empty());
}

#[test]
fn should_tell_a_plate_of_every_kind_by_colour() {
    let kinds = [
        FsKind::Local,
        FsKind::Memory,
        FsKind::Overlay,
        FsKind::Network,
    ];
    let colours: std::collections::HashSet<[u8; 3]> =
        kinds.iter().map(|&k| layout::plate_color(k)).collect();
    assert_eq!(colours.len(), kinds.len());
    assert_ne!(layout::disk_color(), layout::holder_color());
}

#[test]
fn should_move_a_plate_in_place_when_only_its_usage_changes() {
    let mut app = app();
    *app.world_mut().resource_mut::<StorageScene>() = scene();
    app.update();
    let before = entities(&mut app);
    let core = PartKey {
        owner: Owner::Fs(demo::ROOT),
        role: Role::Core,
    };
    let was = part_at(&mut app, core);
    let labels_tick = app.world().resource_ref::<StorageLabels>().last_changed();

    // The root filesystem fills: its usage alone changes.
    let mut next = scene();
    let root = next
        .storage
        .filesystems
        .iter_mut()
        .find(|f| f.dev == demo::ROOT)
        .unwrap();
    let usage = root.usage.as_mut().unwrap();
    usage.used += usage.size / 4;
    *app.world_mut().resource_mut::<StorageScene>() = next;
    app.update();

    assert_eq!(entities(&mut app), before, "no box spawned or despawned");
    let now = part_at(&mut app, core);
    assert!(
        now.scale.x > was.scale.x + 1e-3,
        "the used core grew in place: {} to {}",
        was.scale.x,
        now.scale.x
    );
    assert_eq!(
        app.world().resource_ref::<StorageLabels>().last_changed(),
        labels_tick,
        "no label moved, so the labels are left unchanged"
    );
}

#[test]
fn should_keep_a_busy_disks_glow_lit_through_a_relayout() {
    let mut app = app();
    *app.world_mut().resource_mut::<StorageScene>() = scene();
    app.update();
    let mut next = scene();
    next.storage.io = demo::storage_io(1);
    next.at_ms = 1000;
    *app.world_mut().resource_mut::<StorageScene>() = next;
    app.update();
    let lit = |app: &mut App| -> f32 {
        let handle = {
            let world = app.world_mut();
            world
                .query::<(&Glow, &MeshMaterial3d<StandardMaterial>)>()
                .iter(world)
                .find(|(g, _)| g.0 == encode_dev(8, 0))
                .map(|(_, m)| m.0.clone())
                .unwrap()
        };
        app.world()
            .resource::<Assets<StandardMaterial>>()
            .get(&handle)
            .unwrap()
            .base_color
            .alpha()
    };
    let alpha = lit(&mut app);
    assert!(alpha > 0.0, "a busy disk glows");
    // The floor grows: the stratum is laid out again under its new centre, the rates as
    // they were.
    app.world_mut()
        .resource_mut::<crate::scene::FloorBounds>()
        .hi += Vec2::splat(96.0);
    app.update();
    assert!((lit(&mut app) - alpha).abs() < f32::EPSILON, "still lit");
}
