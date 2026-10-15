"""ADR-304's concept sheet (the strata in section, and how relations cross between them) and
ADR-307's (the inspector panel and its callouts)."""

from .values import (
    CAT, DIM, EDGE_SHADE, GRID, LIFT, PITCH, ROLE, STUB, TEXT, TOP_LIGHT, Z_LIGHT, X_LIGHT,
)
from .colour import bus_colour, card_colour, lit
from .svg import Svg, View, callout, frame, header, num
from .model import Tower, port_out, sample_map, scene, trunk_width
from .draw import band, draw_tower
from .kit import REF, card_point
from .adr_sheets import ball as listening_ball, dashed_box
from .solids import (
    SPOT_DX, SPOT_X0, SPOT_Z, beam_path, beam_width, riser_spot, BEDROCK, MACHINE, OBJECT_BAND, STEEL, STORAGE, Elev, ball, bracket, callout40, cloud, cup, deck,
    frame as square_frame, ground_top, hairline, horizon, octahedron, panel, plate, pyramid, stratum_slab,
    vertex,
)

F = 1  # the section shows one stacked block, so the ground has floors 0 and 1


def section_towers():
    return scene([
        Tower(0.0, 0, "shell & dev", sample_map(11, 6), "claude"),
        Tower(9.6, 0, "apps", sample_map(5, 9), "konsole"),
        Tower(19.2, 0, "graphics", sample_map(3, 14), "kwin"),
        Tower(28.8, 0, "media", sample_map(13, 8), "pipewire"),
        Tower(40.8, 0, "apps", sample_map(7, 5), "worker"),
        Tower(40.8, 0, "apps", sample_map(17, 4), "worker"),
    ], REF)


def strata_section(svg, top):
    """The side cut, to scale: bedrock to sky for a ground of two floors."""
    s = 3.2
    e = Elev(svg, 92, top + 46 + (deck(F) + 6) * s, s)
    x0, x1 = -8.0, 66.0
    bands = [(deck(F), deck(F) + 4, "#16303c"), (horizon(F) - 0.5, horizon(F) + 0.5, "#16303c"),
             (0, ground_top(F), "#0c2230"), (MACHINE, MACHINE + OBJECT_BAND, "#0c2230"),
             (STORAGE, STORAGE + OBJECT_BAND, "#0c2230"), (BEDROCK, BEDROCK + OBJECT_BAND, "#0c2230")]
    for y0, y1, fill in bands:
        e.rect(x0, y0, x1, y1, fill, extra=' fill-opacity="0.55"')
    # bedrock: firmware tablets, each device's firmware beneath it
    e.rect(-2, BEDROCK - 0.3, 56, BEDROCK, "#3a5868", extra=' fill-opacity="0.6"')
    for a, b, h, label in ((1, 13, 0.3, "microcode"), (20, 24, 0.3, "nvme fw"), (29.8, 32.2, 0.3, "VBIOS"),
                           (36, 44, 0.3, "system firmware"), (46, 50, 0.6, "EFI vars"), (52, 53.2, 1.2, "TPM")):
        e.rect(a, BEDROCK, b, BEDROCK + h, lit(STEEL, Z_LIGHT), lit(STEEL, EDGE_SHADE))
    # storage: disks with partitions, a LUKS holder and filesystems
    e.rect(-2, STORAGE - 0.3, 56, STORAGE, "#3a5868", extra=' fill-opacity="0.6"')
    disk = bus_colour("storage")
    for a, b in ((2, 12), (16, 28)):
        e.rect(a, STORAGE, b, STORAGE + 0.6, lit(disk, Z_LIGHT), lit(disk, EDGE_SHADE))
    e.rect(2, STORAGE + 0.6, 5, STORAGE + 1.2, lit(disk, TOP_LIGHT), lit(disk, EDGE_SHADE))
    e.rect(17, STORAGE + 0.6, 27, STORAGE + 1.2, lit(disk, X_LIGHT), lit(disk, EDGE_SHADE))
    e.rect(17.5, STORAGE + 1.2, 26.5, STORAGE + 1.5, lit(disk, TOP_LIGHT), lit(disk, EDGE_SHADE))
    # machine: cores, the memory card, device nodes, kernel modules
    e.rect(-2, MACHINE - 0.3, 56, MACHINE, "#3a5868", extra=' fill-opacity="0.6"')
    e.rect(0, MACHINE, 13.5, MACHINE + 0.3, lit(STEEL, X_LIGHT))
    for i in range(4):
        cx = 1.8 + i * 3.2
        e.poly([(cx - 1.2, MACHINE + 0.3), (cx + 1.2, MACHINE + 0.3), (cx, MACHINE + 2.7)],
               lit(STEEL, Z_LIGHT + 0.12 * i), lit(STEEL, EDGE_SHADE))
    y = MACHINE
    x = 16.0
    for role, w in (("writable", 1.67), ("read-only", 4.18), ("shared", 0.32), ("kernel", 0.44), ("zswap", 1.40),
                    ("guard", 1.36), ("unaccounted", 0.23)):
        fill = STEEL if role == "zswap" else ROLE.get(role, STEEL)
        e.rect(x, MACHINE, x + w, MACHINE + 1.2, fill, extra=' fill-opacity="0.25"' if role == "unaccounted" else "")
        x += w
    for cx, cat, label in ((31, "graphics", "GPU"), (35, "media", "sound"), (39, "services", "kvm")):
        e.poly([(cx, MACHINE), (cx + 0.7, MACHINE + 0.7), (cx, MACHINE + 1.4), (cx - 0.7, MACHINE + 0.7)],
               lit(CAT[cat], Z_LIGHT), lit(CAT[cat], EDGE_SHADE))
    mods = scene([Tower(47, 0, "kernel core", sample_map(21, 10), "modules")], REF)[0]
    e.tower(mods, floor=MACHINE)
    # ground: the floor, a stacked floor, towers, a dais, a bus and a gate beyond the edge
    towers = section_towers()
    e.line((-6, 0), (54, 0), lit(GRID, 1.6), 1.4)
    e.rect(36, 18 - 0.3, 46, 18, "#3a5868", extra=' fill-opacity="0.6"')
    e.rect(36, 0, 46, 0.05 * 8, STEEL, extra=' fill-opacity="0.35"')
    e.line((0, LIFT + 0.05), (19.2, LIFT + 0.05), bus_colour("apps"), 2.2)
    tops = []
    for i, t in enumerate(towers):
        tops.append(e.tower(t, floor=18.0 if i == 5 else 0.0))
    for t, top_y in zip(towers[:4], tops):
        e.text(t.x, top_y, t.label, 9, CAT[t.category], dy=-4)
    for gx in (58.0,):
        e.rect(gx, 0, gx + 0.6, 8, lit(STEEL, Z_LIGHT))
        e.rect(gx, 7.4, gx + 6, 8, lit(STEEL, TOP_LIGHT))
        e.rect(gx + 5.4, 0, gx + 6, 8, lit(STEEL, Z_LIGHT))
        e.text(gx + 3, 8, "gate: docker0", 9, dy=-4)
    # horizon: the ground's outline, collars, an uplink above the gates
    e.line((-6, horizon(F)), (54, horizon(F)), lit(GRID, 1.6), 1.0, ' stroke-dasharray="5 4"')
    e.rect(58.2, horizon(F), 63, horizon(F) + 0.4, lit(STEEL, TOP_LIGHT))
    e.text(60.6, horizon(F), "uplink: enp9s0", 9, dy=-5)
    # beams up and their fans to the deck's clouds
    clouds = [(-2.4, 2), (12.0, 3), (31.2, 1)]
    for cx, n in clouds:
        for k in range(n):
            a = cx + k * 4.8
            e.rect(a, deck(F), a + 4.8, deck(F) + 0.25, STEEL, lit(STEEL, EDGE_SHADE), extra=' fill-opacity="0.25"')
            for q in (1, 2, 3):
                e.line((a + q * 1.2, deck(F)), (a + q * 1.2, deck(F) + 0.25), lit(STEEL, 0.5), 0.6)
    ends = {"claude": [-1.2, 1.2, 14.4], "worker": [33.6, 34.8], "kwin": [16.8]}
    for t, label in ((towers[0], "claude"), (towers[2], "kwin"), (towers[5], "worker")):
        fl = 18.0 if label == "worker" else 0.0
        bx, w = t.x + SPOT_X0 + SPOT_DX * (fl / 18), beam_width(len(ends[label])) / 2
        colour = bus_colour(t.category)
        e.rect(bx - w, fl + t.port_y, bx + w, horizon(F), colour, lit(colour, EDGE_SHADE))
        e.rect(bx - 0.6, horizon(F), bx + 0.6, horizon(F) + 0.3, lit(STEEL, TOP_LIGHT))
        for x in ends[label]:
            e.line((bx, horizon(F) + 0.3), (x, deck(F) + 0.3), CAT[t.category], 0.9, ' stroke-opacity="0.75"')
            px, py = e.p(x, deck(F) + 0.25)
            svg.add(f'<circle cx="{num(px, 1)}" cy="{num(py - 2, 1)}" r="2.6" fill="{lit(STEEL, TOP_LIGHT)}" '
                    f'stroke="{lit(STEEL, EDGE_SHADE)}"/>')
    e.text(13.2, deck(F) + 0.3, "tcp 203.0.113.7:443", 9, TEXT, dy=-8)
    # hairlines down: a running process to its core, kwin to the GPU, claude's files when selected
    for (sx, sy), (tx, ty), cat in (((0.4, 0), (5.0, MACHINE + 2.7), "shell & dev"),
                                    ((19.6, 0), (31, MACHINE + 1.4), "graphics"),
                                    ((28.8, 0), (35, MACHINE + 1.4), "media"),
                                    ((0.4, 0), (22, STORAGE + 1.5), "shell & dev")):
        e.line((sx, sy), (tx, ty), CAT[cat], 0.9, ' stroke-opacity="0.7"')
    # the bands, bracketed
    bx = e.p(x1, 0)[0] + 18
    rows = [
        (deck(F) + 4, deck(F) - 2, "Sky", f"deck at 18·(F+5) = {deck(F):g}",
         "remote endpoints at the vertices of still clouds of grid squares"),
        (horizon(F) + 3, horizon(F) - 3, "Horizon", f"18·(F+3) = {horizon(F):g}, 38 above the ground's top",
         "the ground's outline, a collar per beam, physical interfaces as uplinks"),
        (ground_top(F), 0, "Ground", f"0 to 18·F + 16 = {ground_top(F):g}",
         "processes, buses, terminals, daises; gates for local networks at the +x edge"),
        (MACHINE + OBJECT_BAND, MACHINE, "Machine", "−36 to −20, clear to 0",
         "cores, the memory card, device nodes, kernel modules"),
        (STORAGE + OBJECT_BAND, STORAGE, "Storage", "−72 to −56, clear to −36",
         "disks, partitions, holder stacks, filesystems, swap"),
        (BEDROCK + OBJECT_BAND, BEDROCK, "Bedrock", "−108 to −92, clear to −72",
         "firmware identity, EFI variables, TPM, microcode, device firmware"),
    ]
    for (y1, y0, name, dims, holds), draw in zip(rows, VIGNETTES):
        a, b = e.p(0, y1)[1], e.p(0, y0)[1]
        bracket(svg, bx, a, b, name, dims)
        svg.text(bx + 8, (a + b) / 2 + 20, holds, 11, DIM)
        draw(View(svg, 1010, (a + b) / 2 + 14, 6.2))
        svg.text(1250, (a + b) / 2 + 4, CAPTIONS[name], 10, DIM)
    return e


def v_sky(v):
    origin = (-7.2, -4.8)
    cells = [(0, 0), (1, 0), (2, 0), (1, 1)]
    cloud(v, cells, 0, origin=origin)
    for cell, a, b in (((0, 0), 2, 2), ((1, 0), 1, 3), ((2, 0), 3, 1), ((1, 1), 2, 2)):
        x, z = vertex(cell, a, b, origin)
        ball(v, x, 0, z, 0.45, STEEL)
    x, z = vertex((2, 0), 1, 3, origin)
    cup(v, x, 0, z, 1.2, STEEL)


def v_horizon(v):
    v.polyline([(-12, 0, -3), (4, 0, -3)], lit(GRID, 1.8), 1.0, ' stroke-dasharray="5 4"')
    band(v, [(-6, -6, 0), (-6, 0.1, 0)], bus_colour("shell & dev"), "dots", trunk_width(3), lanes=3, rounded=False)
    square_frame(v, -6, 0, 0, 1.2, 0.25, STEEL)
    square_frame(v, 6, 0, -2, 4.8, 0.3, STEEL)


def v_ground(v):
    v.floor(-14, -4, 6, 6, 2.4)
    plate(v, -13.2, -3.2, -2.4, 3.2, 0, 0.05, STEEL, alpha=0.3)
    ts = scene([Tower(-10.8, 0, "apps", sample_map(5, 6)), Tower(-4.8, 0, "apps", sample_map(7, 5)),
                Tower(1.6, 0, "media", sample_map(13, 6))], REF)
    band(v, [(-2.4, LIFT, 2.6), (8.6, LIFT, 2.6)], bus_colour("services"), "dots", rounded=False)
    for t in ts:
        draw_tower(v, t, label=False)
    from .adr_sheets import portal
    v.svg.begin_edges()
    portal(v, 8.6, 2.6, 4.0, 5.0, 0.4)
    v.svg.end_edges()


def v_machine(v):
    plate(v, -14, -3, -3.2, 3, 0, 0.3, STEEL, alpha=0.6)
    for i, (dx, dz) in enumerate(((-12, -1.4), (-9, -1.4), (-12, 1.4), (-9, 1.4), (-6, -1.4), (-6, 1.4))):
        pyramid(v, dx + 0.6, 0.3, dz, 2.0, 2.0, lit(STEEL, 0.8 + 0.12 * i))
    from .catalog_deep import memory_card
    memory_card(v, -1.6, 0)
    octahedron(v, 9.5, 0, -1.2, 0.8, CAT["graphics"])
    octahedron(v, 12, 0, 1.2, 0.8, CAT["media"])


def v_storage(v):
    disk = bus_colour("storage")
    v.box((-6, 0.3, 0), (14, 0.6, 7), disk)
    for x0, w, k in ((-13, 3, 1.25), (-10, 11, 0.9)):
        v.box((x0 + w / 2, 0.75, 0), (w, 0.3, 7), lit(disk, k))
    v.box((-4.5, 1.2, 0), (10, 0.6, 6), lit(disk, 1.1))
    plate(v, -9.3, -2.8, 0.3, 2.8, 1.5, 0.3, "#c9b27a", alpha=0.35)
    v.box((-6.5, 1.65, 0), (5.6, 0.3, 5.4), "#c9b27a")


def v_bedrock(v):
    for x0, x1, h in ((-14, -6, 0.3), (-4, 0, 0.6), (2, 8, 0.3)):
        plate(v, x0, -3, x1, 3, 0, h, STEEL)
    v.box((11, 0.6, 0), (1.2, 1.2, 1.2), STEEL)


CAPTIONS = {"Sky": "a cloud: balls for services, a cup for a client", "Horizon": "a collar on a beam; an uplink",
            "Ground": "towers on a dais, a bus to a gate", "Machine": "cores, the memory card, device nodes",
            "Storage": "a disk, partitions, a holder, a filesystem", "Bedrock": "firmware tablets, a TPM"}
VIGNETTES = [v_sky, v_horizon, v_ground, v_machine, v_storage, v_bedrock]


def riser_row(svg, y):
    """A tower's riser spot and its beam: fixed in the cell, clear of every tower and bus."""
    v = View(svg, 410, y + 215, 12)
    v.floor(-5.4, -6.5, 6.6, 6.5, 2.4)
    t = scene([Tower(0, 0, "shell & dev", sample_map(11, 6), "claude")], REF)[0]
    face = t.z + t.half
    for dz in (6.3, 6.6):
        v.line((-5.4, 0.02, dz), (6.6, 0.02, dz), lit(GRID, 1.8), 1.0)
    out = port_out(t) + [(t.x + t.half + STUB, LIFT, 6.45), (6.6, LIFT, 6.45)]
    band(v, out, bus_colour("shell & dev"), "solid", arrows="two", rounded=False)
    draw_tower(v, t)
    colour = bus_colour("shell & dev")
    listening_ball(v, -0.9, face + 0.9, 0.4)
    dashed_box(v, -0.1, face + 0.4)
    w = beam_width(3)
    path = beam_path(t, t.port_y + 8)
    band(v, path, colour, "dots", w, lanes=3, rounded=False)
    sx, sz = riser_spot(t.x, t.z)
    px, py = v.p(sx, t.port_y + 8, sz)
    svg.text(px, py - 8, "on up to the horizon", 11, DIM, anchor="middle")
    callout(svg, v.p(path[1][0], path[1][1], (face + sz) / 2), (500, y + 80),
            ["stub: out of the +z face at mid-height in the slot", "past the terminals, level over them"])
    callout(svg, v.p(sx, t.port_y + 5, sz), (40, y + 110),
            ["beam: at most 0.6 wide,", "a lane per endpoint"])
    callout(svg, v.p(sx, 0, sz), (40, y + 250), ["its riser spot, fixed in the cell,", "not measured from the tower"])
    callout(svg, v.p(-0.9, 0.4, face + 0.9), (500, y + 160), ["ADR-303's terminals stay in front of", "the face, at most 1.8 out"])
    callout(svg, v.p(4.5, LIFT, 6.45), (500, y + 240), ["buses leave the ±x faces and run in", "the trays; the spots' strip carries none"])
    # close-up: the front of one cell from above, in the cell's coordinates
    c = View(svg, 1010, y + 150, 21)
    c.floor(-4.8, 2.4, 4.8, 6.5, 0.8)
    for z0, z1, fill, op in ((2.4, 3.6, "#2b4a5a", 0.35), (3.6, 5.4, "#2b4a5a", 0.6), (5.5, 6.1, "#5a7a3a", 0.5)):
        c.poly([(-4.8, 0.01, z0), (4.8, 0.01, z0), (4.8, 0.01, z1), (-4.8, 0.01, z1)], fill, extra=f' fill-opacity="{op}"')
    c.line((-4.8, 0.02, 3.6), (4.8, 0.02, 3.6), TEXT, 1.4, ' stroke-dasharray="5 3"')
    c.line((-4.8, 0.02, 6.5), (4.8, 0.02, 6.5), lit(GRID, 1.8), 1.4)
    for k in range(24):
        x, z = riser_spot(0, 0, k)
        c.box((x, 0.06, z), (0.6, 0.12, 0.2), colour if k < 3 else lit(colour, 0.45))
    callout(svg, c.p(-4.4, 0, 3.6), (1180, y + 70), ["the widest possible selection", "box, 3.6 from the cell's centre"])
    callout(svg, c.p(-3.5, 0, 4.6), (1180, y + 125), "terminals: to 5.4")
    callout(svg, c.p(SPOT_X0 + SPOT_DX * 2, 0.12, SPOT_Z), (1180, y + 170),
            ["riser spots: two rows at 5.65 and 5.95,", "0.8 apart; floor k takes spot k"])
    callout(svg, c.p(3.6, 0, 6.5), (1180, y + 235), "the row tray on the cell's edge, 6.5")


def sky_row(svg, y):
    """A beam through its collar, its fan, and endpoints at a cloud's vertices."""
    v = View(svg, 270, y + 230, 9)
    rise = 14.0
    v.poly([(-6, 0, -4), (12, 0, -4), (12, 0, 8), (-6, 0, 8)], lit(GRID, 0.6), extra=' fill-opacity="0.25"')
    v.polyline([(-6, 0, -4), (12, 0, -4), (12, 0, 8), (-6, 0, 8), (-6, 0, -4)], lit(GRID, 1.6), 1.0,
               ' stroke-dasharray="5 4"')
    colour = bus_colour("shell & dev")
    band(v, [(0, -5, 2), (0, 0.2, 2)], colour, "dots", trunk_width(3), lanes=3, rounded=False)
    square_frame(v, 0, 0, 2, 1.2, 0.25, STEEL)
    origin = (-2.4, -4.8)
    cells = [(0, 0), (1, 0), (1, 1)]
    cloud(v, cells, rise, origin=origin)
    targets = [vertex((0, 0), 1, 2, origin), vertex((1, 0), 2, 1, origin), vertex((1, 1), 3, 3, origin)]
    for tx, tz in targets:
        hairline(v, (0, 0.3, 2), (tx, rise, tz), CAT["shell & dev"])
    for tx, tz in targets:
        ball(v, tx, rise, tz, 0.35, STEEL)
    cx, cz = vertex((1, 1), 1, 1, origin)
    cup(v, cx, rise, cz, 1.0, STEEL)
    callout(svg, v.p(0.6, -2, 2), (40, y + 250), ["beam from below,", "count on its collar"])
    callout(svg, v.p(0.6, 0.15, 2.6), (40, y + 196), ["collar: where the beam", "crosses the horizon"])
    callout(svg, v.p(3, 7, 0), (40, y + 120), ["fan: one hairline", "per endpoint"])
    callout(svg, v.p(*[targets[2][0], rise + 0.7, targets[2][1]]), (470, y + 70),
            ["service endpoint at a vertex:", "tcp 203.0.113.7:443"])
    callout(svg, v.p(cx, rise + 0.7, cz), (470, y + 140), ["client endpoint (a cup):", "client 198.51.100.20 → tcp/22"])
    svg.text(40, y + 286, "Heights compressed: the deck is 36 above the horizon.", 11, DIM)
    # close-up: one square, its ruling and nine vertices
    c = View(svg, 1000, y + 150, 27)
    cloud(c, [(0, 0)], 0)
    for a, b in ((1, 1), (2, 3), (3, 2)):
        x, z = vertex((0, 0), a, b)
        ball(c, x, 0, z, 0.3, STEEL)
    for a in (1, 2, 3):
        for b in (1, 2, 3):
            px, py = c.p(*vertex((0, 0), a, b)[:1], 0, vertex((0, 0), a, b)[1])
            svg.add(f'<circle cx="{num(px, 1)}" cy="{num(py, 1)}" r="1.6" fill="{TEXT}" fill-opacity="0.5"/>')
    callout(svg, c.p(4.8, 0, 2.4), (1200, y + 120), ["a grid square, 4.8, ruled at 1.2:", "nine interior vertices"])
    callout(svg, c.p(*vertex((0, 0), 2, 3)[:1], 0.6, vertex((0, 0), 2, 3)[1]), (1200, y + 200),
            ["endpoints sit on vertices", "in address order"])


def down_row(svg, y):
    """Hairlines from a riser spot down through the floor into the machine stratum."""
    v = View(svg, 300, y + 175, 8.5)
    below = -11.0
    stratum_slab(v, -8, 2, 12, 12, below)
    pyramid(v, -4, below, 6, 2.4, 2.4, STEEL)
    pyramid(v, -0.8, below, 6, 2.4, 2.4, lit(STEEL, 1.25))
    octahedron(v, 6, below, 7, 0.7, CAT["graphics"])
    octahedron(v, 9, below, 7, 0.7, CAT["media"])
    t = scene([Tower(0, -6, "graphics", sample_map(3, 14), "kwin_wayland")], REF)[0]
    sx, sz = riser_spot(t.x, t.z)
    spot = (sx, 0.0, sz)
    hairline(v, spot, (6, below + 1.4, 7), CAT["graphics"])
    hairline(v, spot, (-0.8, below + 2.4, 6), CAT["graphics"])
    v.poly([(-7, 0, -11), (8, 0, -11), (8, 0, 0.5), (-7, 0, 0.5)], "#08151d", extra=' fill-opacity="0.85"')
    v.floor(-7, -11, 8, 0.5, 2.4)
    draw_tower(v, t)
    callout(svg, v.p(*spot), (500, y + 80), ["hairlines leave the riser spot, down to", "the ground plane, then straight on"])
    callout(svg, v.p(6, below + 1.6, 7), (500, y + 160), ["a device the process holds", "(an octahedron, ADR-305 §7)"])
    callout(svg, v.p(-0.8, below + 2.6, 6), (40, y + 296), ["the core it last ran on,", "while running or selected"])
    svg.text(500, y + 300, "Heights compressed: the machine's slab is 36 below the ground.", 11, DIM)
    # close-up: an upper floor's hairline drops through the strip of the floor below
    c = View(svg, 1040, y + 175, 11)
    lower = scene([Tower(0, 0, "apps", sample_map(7, 5), "worker")], REF)[0]
    face = lower.z + lower.half
    up = lower.top + 2.0
    c.floor(-5, -4, 5, 6.6, 2.4)
    draw_tower(c, lower, label=False)
    sx, sz = riser_spot(0, 0, 1)
    hairline(c, (sx, up, sz), (sx, 0, sz), CAT["apps"])
    hairline(c, (sx, 0, sz), (sx + 2.2, -4, sz + 2.5), CAT["apps"], dashed=True)
    plate(c, -5, -4, 5, 6.6, up, 0.3, "#3a5868", alpha=0.3)
    callout(svg, c.p(sx, up, sz), (1210, y + 60), ["from the floor above:", "spot 1 of the same cell"])
    callout(svg, c.p(sx, 2.5, sz), (1210, y + 140), ["drops clear of every tower", "below, through the slab"])
    callout(svg, c.p(sx + 1.6, -3, sz + 1.8), (1210, y + 220), ["below the ground plane", "it runs straight to its target"])


def legend_rows(svg, y):
    frame(svg, 16, y, svg.w - 32, 70, "Legend: Strata, each row a live filter that hides or shows its stratum")
    icons = [("sky", "cloud"), ("horizon", "line"), ("ground", "grid"), ("machine", "pyramid"),
             ("storage", "slab"), ("bedrock", "tablet")]
    for i, (name, kind) in enumerate(icons):
        x, yy = 50 + i * 225, y + 50
        if kind == "cloud":
            svg.add(f'<path d="M{x - 7},{yy + 5} v-5 h5 v-5 h5 v5 h4 v5 z" fill="{STEEL}" fill-opacity="0.25" stroke="{STEEL}"/>')
        elif kind == "line":
            svg.add(f'<line x1="{x - 7}" y1="{yy}" x2="{x + 7}" y2="{yy}" stroke="{lit(GRID, 1.8)}" stroke-dasharray="3 2"/>'
                    f'<rect x="{x - 2}" y="{yy - 2}" width="4" height="4" fill="{STEEL}"/>')
        elif kind == "grid":
            svg.add(f'<rect x="{x - 6}" y="{yy - 6}" width="12" height="12" fill="none" stroke="{lit(GRID, 1.8)}"/>'
                    f'<line x1="{x}" y1="{yy - 6}" x2="{x}" y2="{yy + 6}" stroke="{lit(GRID, 1.8)}"/>')
        elif kind == "pyramid":
            svg.add(f'<polygon points="{x - 6},{yy + 5} {x + 6},{yy + 5} {x},{yy - 6}" fill="{STEEL}"/>')
        elif kind == "slab":
            svg.add(f'<rect x="{x - 7}" y="{yy - 2}" width="14" height="5" fill="{bus_colour("storage")}"/>')
        else:
            svg.add(f'<rect x="{x - 7}" y="{yy}" width="14" height="3" fill="{STEEL}"/>')
        svg.text(x + 16, yy + 4, name, 12)


def sheet_strata():
    svg = Svg(1440, 2010)
    header(svg, "ADR-304 concept sheet: the landscape's strata", [
        "Height between strata orders objects from data at rest (bottom) to leaving the host (top); inside an "
        "object height keeps its own measure. Today's floor, towers and buses stay as they are."])
    top = 84
    frame(svg, 16, top, 1408, 840, "Section, to scale: bedrock to sky, for a ground of two floors (F = 1)",
          "Each stratum has a band of 16 for its objects (one tower cap) and at least 18 of clear air above it. "
          "Relations cross between strata only vertically: beams up, hairlines down.")
    strata_section(svg, top + 40)
    y = top + 852
    frame(svg, 16, y, 1408, 300, "Up: the riser spot and the beam",
          "Every vertical leaves from a spot fixed in the front of the process's cell, beyond any tower and its terminals.")
    riser_row(svg, y)
    y += 312
    frame(svg, 16, y, 1408, 300, "Horizon and sky: the collar, the fan and endpoints at cloud vertices",
          "Endpoints are one per remote address and port (ADR-202), shared by every process connected to them.")
    sky_row(svg, y)
    y += 312
    frame(svg, 16, y, 1408, 330, "Down: hairlines into the machine and storage",
          "Strings, not routed: a core line while running, a holding per device node, files for the selected process.")
    down_row(svg, y)
    legend_rows(svg, y + 342)
    return svg
