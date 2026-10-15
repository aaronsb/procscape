"""Guide sheets on buses, trunks and direction marks."""

import math
from .values import (
    ARROW_GAP, ARROW_LENGTH, ARROW_OFFSET, ARROW_PERIOD, ARROW_TINT, BAND_HEIGHT, BAND_WIDTH,
    BOX_MARGIN, BUS_TINT, CELL_X, CELL_Z, CLEAR, DIM, FLATWISE_RADIUS, KIND, LANE_GAP, LIFT, MUTE,
    PATTERN_NAMES, PERIOD, PITCH, SELECTION, STUB, TAPER, TRUNK_AT, TRUNK_HEIGHT, TRUNK_MAX_WIDTH,
    TURN_RADIUS,
)
from .colour import bus_colour, bus_ink, mix_linear
from .svg import Svg, View, callout, frame, g, header, num, pct, wrap
from .model import (
    Tower, at, hump, key, outline_edges, port_in, port_out, sample_map, scene, shared_pieces,
    trunk_width, via_trays,
)
from .draw import Route, band, bus_slab, draw_pieces, draw_scene, draw_tower, rails
from .legend import legend_groups, legend_strip
from .kit import REF, rows_layout


def bus_scene():
    """Six processes and four relations, one of each kind, routed through the trays."""
    ts = scene([
        Tower(*at(0, 0), "network", sample_map(31, 8), "systemd-resolved"),
        Tower(*at(1, 0), "message bus", sample_map(19, 6), "dbus-broker"),
        Tower(*at(2, 0), "media", sample_map(13, 12), "pipewire"),
        Tower(*at(0, 1), "shell & dev", sample_map(11, 5), "bash"),
        Tower(*at(1, 1), "other", sample_map(37, 4), "less"),
        Tower(*at(2, 1), "apps", sample_map(7, 18), "firefox"),
    ], REF)
    res, dbus, pw, sh, less, ff = ts
    lane = BAND_WIDTH + LANE_GAP
    shared = Route(via_trays(pw, less, [(24.0, 0), (24.0, 6.5 + lane / 2), (4.8 + lane / 2, 6.5 + lane / 2),
                                        (4.8 + lane / 2, 13 - PITCH)], 0, -PITCH), "media", "shared resource")
    net = Route(via_trays(res, ff, [(4.8 - lane / 2, 0), (4.8 - lane / 2, 6.5 - lane / 2),
                                    (14.4 + lane / 2, 6.5 - lane / 2), (14.4 + lane / 2, 13)]),
                "network", "network socket")
    pipe = Route(via_trays(sh, less, [], 0, 0), "shell & dev", "pipe")
    unix = Route(hump(via_trays(dbus, ff, [(14.4 - lane / 2, 0), (14.4 - lane / 2, 13 - PITCH)], 0, -PITCH),
                      6.5, lane + BAND_WIDTH / 2), "message bus", "unix socket")
    return ts, [shared, net, pipe, unix]


def sheet_buses():
    svg = Svg(1000, 2000)
    header(svg, "Buses", [
        "Every relation between two processes is a bus: one flat band swept from port to port, "
        "running in trays along the gaps between cells. Its colour is the category of the process "
        "it leaves from, drawn toward the floor; its kind is a pattern along it in a lighter tone "
        "of that colour.",
        "The viewer draws the relations the collector reports; procscape --demo draws synthetic ones."])
    frame(svg, 16, 120, 968, 520, "Buses in the trays",
          "Four relations, one of each kind. Tray edges are drawn as faint rails.")
    ts, routes = bus_scene()
    v = View(svg, 470, 330, 14)
    v.floor(-4.8, -6.5, 26.4, 17.0)
    lane = BAND_WIDTH + LANE_GAP
    for a, b in (((4.8, 0), (4.8, 13)), ((14.4, 0), (14.4, 13)), ((24, 0), (24, 6.5)), ((4.8, 6.5), (24, 6.5))):
        rails(v, (a[0], 0.02, a[1]), (b[0], 0.02, b[1]), lane + 0.1)
    draw_scene(v, ts, routes)
    res, dbus, pw, sh, less, ff = ts
    shared, net, pipe, unix = routes
    callout(svg, v.p(*port_out(res)[1]), (40, 200), ["port: the +x face of the", "process with the lower", "process ID, at mid-height"])
    callout(svg, v.p(4.8 - lane / 2, LIFT, 2.5), (40, 300), ["column tray beside", "the first process"])
    callout(svg, v.p(*port_in(less, -PITCH)[0]), (40, 560), ["enters the other process's", "−x face"])
    callout(svg, v.p(12, LIFT, 6.5 - lane / 2), (350, 620), ["row tray: lanes ordered by kind, then category"])
    callout(svg, v.p(14.4 - lane / 2, 0.4, 6.5), (800, 560), ["a band running in depth", "hops over the bands", f"it crosses, {g(CLEAR)} clear"])
    callout(svg, v.p(24.0 + lane + 0.1, 0.02, 3.0), (820, 330), ["tray rails"])

    rows = rows_layout(svg, 652, [
        ("unix socket: plain", "A unix socket pair. The band carries no pattern."),
        ("pipe: diagonal stripes", "A pipe or FIFO between a writer and a reader."),
        ("network socket: dots", "A TCP or UDP socket pair whose two ends are both on this host."),
        ("shared resource: crosshatch", "Shared memory or a shared file held by both processes."),
        ("Ports and bends",
         "A bus plugs into the face of its tower's selection box, at mid-height, and bends flatwise "
         f"down to the floor; turns on the floor are in-plane bends of radius {g(TURN_RADIUS)}."),
    ])
    examples = [("unix socket", "message bus", "dbus-broker", "media", "pipewire"),
                ("pipe", "shell & dev", "bash", "other", "less"),
                ("network socket", "network", "systemd-resolved", "apps", "firefox"),
                ("shared resource", "media", "pipewire", "apps", "firefox")]
    for kind, cat_a, name_a, cat_b, name_b in examples:
        y = next(rows)
        a, b = scene([Tower(0, 0, cat_a, sample_map(41, 5), name_a),
                      Tower(9.6, 0, cat_b, sample_map(43, 4), name_b)], REF)
        v = View(svg, 150, y + 156, 12)
        v.floor(-3.5, -3.5, 13.1, 3.5, 4.8)
        r = Route(via_trays(a, b, []), cat_a, kind, arrows=None)
        draw_scene(v, [a, b], [r])
        v = View(svg, 540, y + 140, 70)
        bus_slab(v, -0.2, 2.2, 0, cat_a, kind, 0.6)
        colour = bus_colour(cat_a)
        callout(svg, v.p(1.6, LIFT + BAND_HEIGHT / 2, -0.05), (800, y + 98),
                [f"band {colour}: {cat_a},", f"muted {pct(MUTE)} toward the floor"])
        if KIND[kind][0] != "solid":
            callout(svg, v.p(0.9, LIFT + BAND_HEIGHT / 2, 0.06), (800, y + 152),
                    [f"{PATTERN_NAMES[KIND[kind][0]]} in {bus_ink(colour)},",
                     f"{pct(BUS_TINT)} toward white; one repeat", "across the band's width"])
        callout(svg, v.p(0.2, LIFT, BAND_WIDTH / 2), (560, y + 226), f"{g(BAND_WIDTH)} wide, {g(BAND_HEIGHT)} thick", anchor="start")

    # -- ports and bends
    y = next(rows)
    a, b = scene([Tower(0, 0, "network", sample_map(41, 5), "sshd"),
                  Tower(9.6, 6.5, "network", sample_map(43, 4), "sshd-session")], REF)
    r = Route(via_trays(a, b, [(4.8, 0), (4.8, 6.5)]), "network", "network socket", arrows=None)
    v = View(svg, 200, y + 140, 9)
    v.floor(-3.5, -3.5, 13.1, 10.0, 4.8)
    draw_scene(v, [a, b], [r])
    svg.clip(420, y + 64, 560, 178)
    v = View(svg, 560, y + 186, 20)
    v.floor(-2.0, -3.0, 7.2, 3.6, 1.2)
    r.draw(v, 2, 4)
    back, front = outline_edges(a)
    for p, q in back:
        v.line(p, q, SELECTION, 1, ' stroke-dasharray="4 3" opacity="0.6"')
    draw_tower(v, a, label=False)
    for p, q in front:
        v.line(p, q, SELECTION, 1, ' stroke-dasharray="4 3" opacity="0.6"')
    r.draw(v, 0, 2)
    svg.unclip()
    callout(svg, v.p(a.half, a.port_y, 0), (760, y + 84),
            wrap(f"port on the selection box (dashed), {g(BOX_MARGIN)} clear of the widest box, lid "
                 "included, at mid-height", 200, 12))
    callout(svg, v.p(a.half + STUB, a.port_y * 0.5, 0), (760, y + 164),
            wrap(f"out {g(STUB)}, then a flatwise bend (radius {g(FLATWISE_RADIUS)}) down to the floor", 200, 12))
    callout(svg, v.p(4.8 - 0.2, LIFT, 0.3), (760, y + 222), [f"in-plane bend, radius {g(TURN_RADIUS)}"])

    y += 246 + 12
    end = legend_strip(svg, y, "In the legend: Buses",
                       [(1, "Buses", [r for r in legend_groups()[3][2] if r[0] == "swatch"])], k=1.6,
                       note="The legend draws each kind's pattern on a neutral ground. Where a pattern's "
                            "repeat would be too small to see, a band fades to its plain colour.")
    svg.h = end + 16
    return svg


def trunk_scene():
    """A hub with eight relations of one kind and category: they share its port as a trunk."""
    hub = Tower(0, 0, "message bus", sample_map(19, 6), "dbus-broker")
    names = [("avahi-daemon", "network"), ("polkitd", "security"), ("upowerd", "devices"),
             ("NetworkManager", "network"), ("bluetoothd", "devices"), ("udisksd", "storage"),
             ("kwin_wayland", "graphics"), ("plasmashell", "graphics")]
    spots = [(1, 0), (1, 1), (1, 2), (2, 0), (2, 1), (2, 2), (3, 1), (3, 2)]
    clients = [Tower(c * CELL_X, r * CELL_Z, cat, sample_map(50 + i, 3 + i % 4), name)
               for i, ((c, r), (name, cat)) in enumerate(zip(spots, names))]
    scene([hub, *clients], REF)
    paths = []
    for t in clients:
        x_in, z = t.x - t.half - STUB, t.z
        p = [(hub.x + hub.half, hub.port_y, 0), (hub.x + hub.half + STUB, hub.port_y, 0),
             (hub.x + hub.half + STUB, LIFT, 0), (4.8, LIFT, 0)]
        if t.x < 10:
            p += [(4.8, LIFT, z), (x_in, LIFT, z)]
        else:
            row = z - 6.5 if z > 0 else 6.5
            col = t.x - CELL_X / 2
            p += [(4.8, LIFT, row), (col, LIFT, row), (col, LIFT, z), (x_in, LIFT, z)]
        paths.append([q for i, q in enumerate(p) if i == 0 or key(q) != key(p[i - 1])])
    return hub, clients, paths


def sheet_trunks():
    svg = Svg(1000, 2000)
    header(svg, "Trunks", [
        "Buses of one kind and category that share a port or a stretch of tray run together. "
        f"Below the trunk threshold ({TRUNK_AT} by default, --trunk-at N) they lie side by side; at "
        "or above it they collapse into a trunk: one band, twice as thick, ruled into one lane per bus."])
    frame(svg, 16, 102, 968, 470, "A hub and its trunk",
          "dbus-broker holds a unix socket with each of eight services and has the lowest process ID, so "
          "all eight leave its +x face together, in its colour.")
    hub, clients, paths = trunk_scene()
    pieces = shared_pieces(paths)
    v = View(svg, 400, 250, 10)
    v.floor(-4.8, -6.5, 33.6, 32.5)
    floor_pieces = [p for p in pieces if p[0][1] <= LIFT + 1e-6 and p[1][1] <= LIFT + 1e-6]
    port_pieces = [p for p in pieces if p not in floor_pieces]
    draw_pieces(v, floor_pieces, "message bus", "unix socket")
    for t in sorted([hub, *clients], key=lambda t: (t.x + t.z, t.x)):
        draw_tower(v, t, label_size=11)
        if t is hub:
            draw_pieces(v, port_pieces, "message bus", "unix socket")
    callout(svg, v.p(hub.x + hub.half + STUB, hub.port_y * 0.6, 0), (40, 200),
            [f"{len(clients)} buses share one port", "as a trunk"])
    callout(svg, v.p(4.8, LIFT, 3.2), (40, 330), ["the trunk narrows behind", "each bus that leaves it"])
    callout(svg, v.p(7.0, LIFT, 0), (720, 160), ["a bus leaves where its", "way parts, as a single band"])
    callout(svg, v.p(10.0, LIFT, 6.5), (760, 300), ["buses still sharing a row", "tray run on as a trunk"])

    rows = rows_layout(svg, 584, [
        ("Below the threshold: side by side",
         f"Fewer buses than the threshold lie side by side, {g(PITCH)} apart, each its own band with its "
         "own pattern and direction marks."),
        ("At the threshold: one trunk",
         f"One centreline, {g(TRUNK_HEIGHT)} thick, {g(BAND_WIDTH)} × (1 + ½·log₂ n) wide and at most "
         f"{g(TRUNK_MAX_WIDTH)}, ruled by lines like "
         "its edges into one lane per bus at any distance. A trunk carries no direction marks."),
        ("Where buses part",
         f"A bus leaves the trunk where its way parts; the trunk narrows over {g(TAPER)} behind it. The bus "
         "continues as a single band, its pattern changing phase where it leaves."),
    ])
    # -- side by side
    y = next(rows)
    v = View(svg, 330, y + 120, 60)
    colour = bus_colour("shell & dev")
    for i in range(5):
        z = (i - 2) * PITCH
        band(v, [(-0.6, LIFT, z), (3.4, LIFT, z)], colour, "diagonal", arrows="one", along0=0.0)
    callout(svg, v.p(3.4, LIFT, 2 * PITCH + BAND_WIDTH / 2), (700, y + 150), ["five pipes of one category:", f"five bands, {g(PITCH)} apart"])
    callout(svg, v.p(0.6, LIFT, -2 * PITCH), (700, y + 96), ["each band shows its own", "direction marks"])

    # -- one trunk
    y = next(rows)
    v = View(svg, 290, y + 140, 50)
    colour = bus_colour("network")
    n = 8
    w = trunk_width(n)
    v.box((1.6, LIFT, 0), (4.4, TRUNK_HEIGHT, w), colour)
    band(v, [(-0.6, LIFT + TRUNK_HEIGHT / 2, 0), (3.8, LIFT + TRUNK_HEIGHT / 2, 0)], colour, "dots", w,
         lanes=n, world=True, edges=False)
    callout(svg, v.p(3.8, LIFT, w / 2), (640, y + 214), [f"{n} network sockets: {w:.2f} wide, {g(TRUNK_HEIGHT)} thick"])
    callout(svg, v.p(2.2, LIFT + TRUNK_HEIGHT, -w / 2 + w / n * 1.0), (640, y + 98), ["lane lines: one lane per bus"])
    callout(svg, v.p(1.0, LIFT + TRUNK_HEIGHT, 0.12), (640, y + 140),
            ["pattern laid in world units on the", f"trunk's faces ({g(PERIOD)} repeat), shared", "by every bus in it"])
    widest = 2 ** math.ceil(2 * (TRUNK_MAX_WIDTH / BAND_WIDTH - 1))
    counts = [TRUNK_AT * 2 ** i for i in range(8) if TRUNK_AT * 2 ** i < widest]
    svg.lines(40, y + 100, ["width by count:"] + [f"{k} buses: {trunk_width(k):.2f}" for k in counts]
              + [f"{widest} or more: {trunk_width(widest):.2f}"], 11.5, DIM, lead=16)

    # -- where buses part
    y = next(rows)
    v = View(svg, 300, y + 120, 46)
    colour = bus_colour("network")
    w8, w7 = trunk_width(8), trunk_width(7)
    leave = 1.6
    band(v, [(-0.8, LIFT, 0), (leave - TAPER / 2, LIFT, 0)], colour, "dots", w8, lanes=8, world=True, rounded=False)
    taper = [(leave - TAPER / 2, w8), (leave + TAPER / 2, w7)]
    (x0, a0), (x1, a1) = taper
    v.poly([(x0, LIFT, -a0 / 2), (x1, LIFT, -a1 / 2), (x1, LIFT, a1 / 2), (x0, LIFT, a0 / 2)], colour)
    band(v, [(leave + TAPER / 2, LIFT, 0), (4.4, LIFT, 0)], colour, "dots", w7, lanes=7, world=True, rounded=False)
    off = w8 / 2 - BAND_WIDTH / 2
    band(v, [(leave, LIFT, off), (leave, LIFT, 2.6)], colour, "dots", along0=0.0, arrows="two")
    callout(svg, v.p(leave, LIFT, 2.6), (640, y + 214), ["the leaving bus: a single band,", "with its own marks"])
    callout(svg, v.p(x1, LIFT, -a1 / 2), (640, y + 104), ["the trunk narrows from 8 lanes", f"to 7 over {g(TAPER)}"])

    y += 246 + 12
    frame(svg, 16, y, 968, 76, "In the legend",
          "The legend has no row for trunks: a trunk carries the pattern of its kind, as listed "
          "under Buses, and its lane lines count the buses in it.")
    svg.h = y + 76 + 16
    return svg


def direction_scene():
    ts = scene([
        Tower(*at(0, 0), "graphics", sample_map(13, 8), "Xwayland"),
        Tower(*at(1, 0), "apps", sample_map(7, 10), "firefox"),
        Tower(*at(2, 0), "shell & dev", sample_map(43, 4), "node"),
        Tower(*at(0, 1), "shell & dev", sample_map(37, 4), "make"),
        Tower(*at(1, 1), "other", sample_map(11, 3), "tee"),
        Tower(*at(2, 1), "message bus", sample_map(19, 4), "xdg-desktop-portal"),
    ], REF)
    xw, ff, node, mk, tee, portal = ts
    lane = BAND_WIDTH + LANE_GAP
    routes = [
        Route(via_trays(xw, ff, []), "graphics", "shared resource"),
        Route(via_trays(ff, node, [], -PITCH / 2, 0), "apps", "network socket"),
        Route(via_trays(mk, tee, []), "shell & dev", "pipe"),
        Route(via_trays(ff, portal, [(14.4 - lane / 2, PITCH / 2), (14.4 - lane / 2, 13)], PITCH / 2, 0),
              "apps", "unix socket"),
    ]
    return ts, routes


def sheet_direction():
    svg = Svg(1000, 2000)
    header(svg, "Direction marks", [
        "A single band shows which way its data runs with ArchiMate's arrowheads (ADR-302): filled, "
        "in a pale tone of the band's colour, on ground cleared of its pattern. A pipe points from "
        "writer to reader; a socket carries pairs pointing apart; a shared resource, an inferred relation "
        "and a trunk carry none."])
    frame(svg, 16, 120, 968, 470, "Marks along the buses",
          "Four relations; marks sit along each band from its origin and never past an end.")
    ts, routes = direction_scene()
    v = View(svg, 420, 300, 16)
    v.floor(-4.8, -6.5, 24.0, 17.0)
    draw_scene(v, ts, routes)
    callout(svg, v.p(4.8, LIFT, 13), (40, 520), ["pipe: make writes, tee reads;", "heads point from writer", "to reader"])
    callout(svg, v.p(15.2, LIFT, -PITCH / 2), (760, 200), ["network socket: pairs", "pointing apart"])
    callout(svg, v.p(4.0, LIFT, 0), (40, 200), ["shared resource: no marks"])
    callout(svg, v.p(14.4 - 0.2, LIFT, 8.0), (760, 470), ["unix socket: pairs every", f"{g(ARROW_PERIOD)} band widths along its route"])

    rows = rows_layout(svg, 602, [
        ("Pipe: one way",
         "ArchiMate's flow: filled arrowheads pointing from the writer to the reader, whichever end "
         "the route leaves from."),
        ("Unix and network sockets: both ways",
         "ArchiMate's two-way access: pairs of filled arrowheads pointing apart, on both socket kinds."),
        ("Shared resource: none",
         "Shared memory or a shared file has no direction, and its band carries no marks."),
        ("Where marks sit",
         "Each band has an origin: a pipe's writer end, otherwise the end its route starts from. "
         f"The first mark sits {g(ARROW_OFFSET)} band widths from it and the rest every {g(ARROW_PERIOD)}. A mark that would cross "
         "past an end or into a trunk is left out, never cut."),
    ])
    for kind, cat, a_name, b_cat, b_name, note in (
            ("pipe", "shell & dev", "make", "other", "tee", [f"filled head, {g(ARROW_LENGTH)} band widths long,", "pointing toward the reader"]),
            ("network socket", "apps", "firefox", "shell & dev", "node", [f"a pair: two heads {g(2 * ARROW_GAP)} band", "widths apart, pointing apart"]),
            ("shared resource", "media", "pipewire", "apps", "firefox", ["crosshatch only; no marks"])):
        y = next(rows)
        a, b = scene([Tower(0, 0, cat, sample_map(41, 5), a_name),
                      Tower(9.6, 0, b_cat, sample_map(43, 4), b_name)], REF)
        v = View(svg, 150, y + 156, 12)
        v.floor(-3.5, -3.5, 13.1, 3.5, 4.8)
        r = Route(via_trays(a, b, []), cat, kind)
        draw_scene(v, [a, b], [r])
        v = View(svg, 540, y + 150, 92)
        colour = bus_colour(cat)
        v.box((0.9, LIFT, 0), (2.2, BAND_HEIGHT, BAND_WIDTH), colour)
        band(v, [(-0.2, LIFT + BAND_HEIGHT / 2, 0), (2.0, LIFT + BAND_HEIGHT / 2, 0)], colour, KIND[kind][0],
             arrows=KIND[kind][1], along0=1.9, stretch=(0, 99), edges=False)
        callout(svg, v.p(0.9 + (0.12 if kind == "pipe" else 0.2), LIFT + BAND_HEIGHT / 2, 0), (800, y + 110), note)
        if kind != "shared resource":
            callout(svg, v.p(0.9, LIFT + BAND_HEIGHT / 2, -0.1), (800, y + 176),
                    ["in " + mix_linear(colour, "#ffffff", ARROW_TINT) + ", on ground", "cleared of the pattern"])

    # -- placement
    y = next(rows)
    a, b = scene([Tower(0, 0, "shell & dev", sample_map(37, 4), "make"),
                  Tower(9.6, 0, "other", sample_map(11, 3), "tee")], REF)
    v = View(svg, 150, y + 156, 12)
    v.floor(-3.5, -3.5, 13.1, 3.5, 4.8)
    pipe = Route(via_trays(a, b, []), "shell & dev", "pipe")
    draw_scene(v, [a, b], [pipe])
    w = BAND_WIDTH
    last = ARROW_OFFSET + 2 * ARROW_PERIOD
    end_w = last - ARROW_LENGTH / 2
    end = end_w * w
    v = View(svg, 430, y + 150, 44)
    colour = bus_colour("shell & dev")
    r2 = math.sqrt(0.5)

    def along(t, side=0.0, h=LIFT):
        return (t * r2 + side * r2, h, -t * r2 + side * r2)

    v.line(along(0, 0, 0), along(0, 0, 0.9), "#5b7383", 4)
    band(v, [along(0), along(end)], colour, "diagonal", arrows="one", rounded=False)
    ticks = [0.0, ARROW_OFFSET * w, (ARROW_OFFSET + ARROW_PERIOD) * w, last * w]
    p0, p1 = v.p(*along(0, 0.7, 0)), v.p(*along(ticks[-1], 0.7, 0))
    svg.add(f'<line x1="{num(p0[0], 1)}" y1="{num(p0[1], 1)}" x2="{num(p1[0], 1)}" y2="{num(p1[1], 1)}" '
            f'stroke="{DIM}" stroke-width="1"/>')
    for t in ticks:
        label = g(t / w)
        p0, p1 = v.p(*along(t, 0.55, 0)), v.p(*along(t, 0.85, 0))
        svg.add(f'<line x1="{num(p0[0], 1)}" y1="{num(p0[1], 1)}" x2="{num(p1[0], 1)}" y2="{num(p1[1], 1)}" '
                f'stroke="{DIM}" stroke-width="1"/>')
        svg.text(p1[0], p1[1] + 15, label, 11.5, DIM, anchor="middle")
    q = v.p(*along(0, 0.85, 0))
    svg.text(q[0], q[1] + 32, "distance from the origin, in band widths", 11, DIM)
    callout(svg, v.p(*along(0, 0, 0.7)), (740, y + 96), ["origin: the writer's port, on", "its tower's face"])
    callout(svg, v.p(*along(ticks[-1], -0.05)), (740, y + 150),
            [f"the mark at {g(last)} would cross the", f"band's end at {g(end_w)}: left out"])
    callout(svg, v.p(*along(end)), (740, y + 204), ["the reader's end"])

    y += 246 + 12
    end = legend_strip(svg, y, "In the legend: under Buses",
                       [(1, "Buses", [r for r in legend_groups()[3][2] if r[0] in ("arrow", "inferred")])], k=1.6, cols=2,
                       note="Two rows show the marks as they appear from the default view: one head for a pipe, "
                            "a pair for a socket.")
    svg.h = end + 16
    return svg
