use std::net::{IpAddr, Ipv4Addr};

use procscape_protocol::{Role, Transport};

use super::*;

fn key(a: u8, b: u8, c: u8, d: u8, port: u16) -> EndpointKey {
    EndpointKey {
        role: Role::Service,
        transport: Transport::Tcp,
        addr: IpAddr::V4(Ipv4Addr::new(a, b, c, d)),
        port,
    }
}

fn table(entries: &[(u32, EndpointKey)]) -> BTreeMap<u32, EndpointKey> {
    entries.iter().copied().collect()
}

/// A book whose footprint's middle lies in cell (0, 0).
fn book() -> Book {
    let mut book = Book::default();
    book.set_area(Vec2::splat(-2.0), Vec2::splat(6.0));
    book
}

fn cells(book: &Book, ck: CloudKey) -> Vec<IVec2> {
    book.cloud(ck)
        .map(|c| c.squares.iter().map(|s| s.cell).collect())
        .unwrap_or_default()
}

#[test]
fn should_key_a_cloud_by_port_and_gather_the_ephemeral_range() {
    assert_eq!(CloudKey::of(&key(1, 2, 3, 4, 443)), CloudKey::Port(443));
    assert_eq!(CloudKey::of(&key(1, 2, 3, 4, 40_000)), CloudKey::Ephemeral);
    assert_eq!(
        CloudKey::of(&key(1, 2, 3, 4, 32_767)),
        CloudKey::Port(32_767)
    );
    let client = EndpointKey {
        role: Role::Client,
        port: 22,
        ..key(198, 51, 100, 20, 22)
    };
    assert_eq!(
        CloudKey::of(&client),
        CloudKey::Port(22),
        "the port reached"
    );
    assert_eq!(
        Block::of(key(203, 0, 113, 7, 1).addr).to_string(),
        "203.0.113.0/24"
    );
    let v6 = IpAddr::V6("2001:db8:1:2::9".parse().unwrap());
    assert_eq!(Block::of(v6).to_string(), "2001:db8:1::/48");
}

#[test]
fn should_seat_one_block_on_one_square_and_a_tenth_endpoint_on_a_second() {
    let mut book = book();
    let ten: Vec<(u32, EndpointKey)> = (0..10u8)
        .map(|i| (u32::from(i), key(203, 0, 113, i, 443)))
        .collect();
    assert!(book.update(&table(&ten[..9]), 0.0));
    assert_eq!(
        cells(&book, CloudKey::Port(443)).len(),
        1,
        "nine fit one square"
    );
    let slots: Vec<usize> = (0..9).map(|i| book.seat(i).unwrap().slot).collect();
    assert_eq!(slots, (0..9).collect::<Vec<_>>(), "in address order");
    book.update(&table(&ten), 1.0);
    let squares = cells(&book, CloudKey::Port(443));
    assert_eq!(squares.len(), 2);
    assert_eq!(squares[1] - squares[0], IVec2::X, "grown toward +x first");
    // Every vertex is an interior vertex of the floor grid ruled at 1.2.
    let v = vertex(squares[0], 4, 100.0, GRID_CELL);
    let corner = squares[0].as_vec2() * GRID_CELL;
    assert!((v.x - corner.x - 2.4).abs() < 1e-4 && (v.z - corner.y - 2.4).abs() < 1e-4);
    assert!((v.y - 100.0).abs() < 1e-6);
}

#[test]
fn should_grow_at_the_edge_in_the_fixed_order_and_keep_clear_of_other_clouds() {
    let mut book = book();
    // Three blocks of port 443 in one update, and a port 22 cloud.
    let entries = [
        (1, key(10, 0, 1, 1, 443)),
        (2, key(10, 0, 2, 1, 443)),
        (3, key(10, 0, 3, 1, 443)),
        (4, key(10, 0, 4, 1, 443)),
        (5, key(10, 0, 9, 1, 443)),
        (9, key(192, 0, 2, 1, 22)),
    ];
    book.update(&table(&entries), 0.0);
    let ssh = cells(&book, CloudKey::Port(22));
    let web = cells(&book, CloudKey::Port(443));
    let first = ssh[0];
    assert_eq!(
        first,
        IVec2::ZERO,
        "the lowest key takes the footprint's middle"
    );
    // 443's first square keeps one empty cell from port 22's.
    assert!((web[0] - first).abs().max_element() >= 2, "{web:?}");
    // Each later square sits beside the oldest square, in +x, +z, -x, -z order.
    assert_eq!(web[1], web[0] + IVec2::X);
    assert_eq!(web[2], web[0] + IVec2::Y);
    assert!(
        web.iter()
            .all(|c| ssh.iter().all(|s| (*c - *s).abs().max_element() >= 2))
    );
}

#[test]
fn should_hold_an_endpoints_vertex_five_seconds_and_a_square_sixty() {
    let mut book = book();
    // a's block sorts first, so its square is the oldest.
    let a = (1, key(198, 51, 100, 9, 443));
    let b = (2, key(203, 0, 113, 7, 443));
    book.update(&table(&[a, b]), 0.0);
    let before = cells(&book, CloudKey::Port(443));
    assert_eq!(before.len(), 2);
    // b leaves the table: it holds its vertex for 5 s.
    book.update(&table(&[a]), 10.0);
    assert!(book.seat(2).is_some_and(|s| s.gone == Some(10.0)));
    book.update(&table(&[a]), 14.9);
    assert!(book.seat(2).is_some());
    book.update(&table(&[a]), 15.0);
    assert!(book.seat(2).is_none(), "freed after the hold");
    // Its square stays, empty, for 60 s of idleness.
    book.update(&table(&[a]), 74.9);
    assert_eq!(cells(&book, CloudKey::Port(443)), before);
    assert!(book.cloud(CloudKey::Port(443)).unwrap().squares[1].is_empty());
    book.update(&table(&[a]), 75.0);
    assert_eq!(cells(&book, CloudKey::Port(443)), before[..1]);
}

#[test]
fn should_reuse_an_idle_square_when_its_block_returns() {
    let mut book = book();
    let a = (1, key(198, 51, 100, 9, 443));
    let b = (2, key(203, 0, 113, 7, 443));
    book.update(&table(&[a, b]), 0.0);
    book.update(&table(&[a]), 1.0);
    book.update(&table(&[a]), 7.0);
    let c = (3, key(203, 0, 113, 200, 443));
    book.update(&table(&[a, c]), 30.0);
    let squares = &book.cloud(CloudKey::Port(443)).unwrap().squares;
    assert_eq!(squares.len(), 2, "back in its own square");
    assert_eq!(book.seat(3).unwrap().cell, squares[1].cell);
    book.update(&table(&[a, c]), 200.0);
    assert_eq!(book.cloud(CloudKey::Port(443)).unwrap().squares.len(), 2);
}

#[test]
fn should_never_split_a_cloud_keeping_the_middle_square_as_an_outline() {
    let mut book = book();
    // Six blocks: the oldest square A, then its four sides in growth order, then a square
    // beyond A's +x neighbour, since growth searches outward from the oldest square.
    let mut entries: Vec<(u32, EndpointKey)> = Vec::new();
    for (n, block) in (0u32..).zip([1u8, 2, 3, 4, 5, 6]) {
        entries.push((n, key(10, 0, block, 1, 443)));
    }
    book.update(&table(&entries), 0.0);
    let squares = cells(&book, CloudKey::Port(443));
    assert_eq!(squares.len(), 6);
    // Squares of A (oldest) then +x, +z, -x, -z of it, then +x of the second.
    let a = squares[0];
    assert_eq!(
        squares[1..5],
        [a + IVec2::X, a + IVec2::Y, a - IVec2::X, a - IVec2::Y]
    );
    assert_eq!(squares[5], a + IVec2::new(2, 0), "beyond the second square");
    // Keep A's +x neighbour and the square beyond it; every other square idles, A's
    // included, and each leaves the two kept squares joined, so all of them go.
    let keep = [entries[1], entries[5]];
    book.update(&table(&keep), 1.0);
    book.update(&table(&keep), 7.0);
    book.update(&table(&keep), 100.0);
    let after = cells(&book, CloudKey::Port(443));
    assert!(after.contains(&(a + IVec2::X)) && after.contains(&(a + IVec2::new(2, 0))));
    assert_eq!(
        after.len(),
        2,
        "the idle arms go, the cloud stays whole: {after:?}"
    );

    // Now keep the two ends of a chain and idle its middle: the middle stays as an outline.
    let mut book = self::book();
    book.update(&table(&entries), 0.0);
    let ends = [entries[3], entries[1]]; // -x of A and +x of A, joined only through A
    book.update(&table(&ends), 1.0);
    book.update(&table(&ends), 7.0);
    book.update(&table(&ends), 100.0);
    let cloud = book.cloud(CloudKey::Port(443)).unwrap();
    let left: Vec<IVec2> = cloud.squares.iter().map(|s| s.cell).collect();
    assert!(
        left.contains(&a),
        "the middle keeps the cloud whole: {left:?}"
    );
    assert!(
        cloud
            .squares
            .iter()
            .find(|s| s.cell == a)
            .unwrap()
            .is_empty()
    );
    assert!(joined(&left));
}

#[test]
fn should_never_move_a_cloud_until_rearranged_and_build_the_same_shape_every_time() {
    let run = || {
        let mut book = book();
        let steps: Vec<Vec<(u32, EndpointKey)>> = vec![
            vec![(5, key(10, 0, 1, 1, 443)), (2, key(10, 0, 2, 1, 80))],
            vec![
                (5, key(10, 0, 1, 1, 443)),
                (7, key(10, 0, 3, 1, 443)),
                (8, key(192, 0, 2, 1, 41_000)),
            ],
        ];
        let mut shapes = Vec::new();
        for (t, step) in steps.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            book.update(&table(step), t as f64);
            shapes.push(book.clone());
        }
        shapes
    };
    let (one, two) = (run(), run());
    assert_eq!(one, two, "the same updates build the same shape");
    // 443's first square did not move when the other clouds came and went.
    let first = |b: &Book| cells(b, CloudKey::Port(443))[0];
    assert_eq!(first(&one[0]), first(&one[1]));
    // Rearrange lays the clouds out again in key order, from the footprint's middle.
    let mut book = one[1].clone();
    let live = table(&[(5, key(10, 0, 1, 1, 443)), (8, key(192, 0, 2, 1, 41_000))]);
    book.rearrange(&live, 50.0);
    assert_eq!(cells(&book, CloudKey::Port(443))[0], IVec2::ZERO);
    assert!(book.cloud(CloudKey::Port(80)).is_none());
    assert!(book.cloud(CloudKey::Ephemeral).is_some());
    assert!(
        (book.seat(5).unwrap().since - 0.0).abs() < 1e-9,
        "first seen survives"
    );
}

#[test]
fn should_rule_a_larger_square_at_a_quarter_of_its_side_on_the_floor_grid() {
    let side = square_side(3);
    assert!((side - 14.4).abs() < 1e-4, "three grid cells");
    let v = vertex(IVec2::new(2, -1), 0, 0.0, side);
    assert!((v.x - (2.0 * 14.4 + 3.6)).abs() < 1e-4 && (v.z - (-14.4 + 3.6)).abs() < 1e-4);
    // A square's corners lie on the floor grid's lines.
    let corner = IVec2::new(2, -1).as_vec2() * side / GRID_CELL;
    assert!((corner - corner.round()).length() < 1e-4);
    // A new size lays the clouds out again, the same endpoints in the same order.
    let mut book = book();
    let live = table(&[
        (1, key(203, 0, 113, 7, 443)),
        (2, key(198, 51, 100, 9, 443)),
    ]);
    book.update(&live, 0.0);
    let before: Vec<usize> = (1..=2).map(|id| book.seat(id).unwrap().slot).collect();
    assert!(book.set_square(2, &live, 1.0));
    assert!((book.square() - 9.6).abs() < 1e-4);
    let after: Vec<usize> = (1..=2).map(|id| book.seat(id).unwrap().slot).collect();
    assert_eq!(before, after);
    assert!(
        !book.set_square(2, &live, 2.0),
        "the same size changes nothing"
    );
}
