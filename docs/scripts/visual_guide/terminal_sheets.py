"""The guide's sheet on terminals (ADR-303): sockets that form no bus, as the viewer draws them.

Adapted from ADR-303's concept sheet (adr_sheets.py) to show only what the viewer builds: the
three local classes in front of the tower's +z face, their counts and labels, and off-host
connections as a count in the details panel and the legend rather than a shape.
"""

import math
from .values import (
    CAT, DIM, EDGE_SHADE, EPHEMERAL, LIFT, PANEL_EDGE, PITCH,
    TERM_BALL, TERM_BOX_D, TERM_BOX_H, TERM_BOX_W, TERM_CLOUD_D, TERM_CLOUD_GREY, TERM_CLOUD_H,
    TERM_CLOUD_W, TERM_DASH, TERM_DASH_GAP, TERM_DASH_WIDTH, TERM_GAP, TERM_LABEL_FONT,
    TERM_LABEL_REACH, TERM_LINGER, TERM_REACH, TERM_REACH_MAX, TERM_SCALE_MAX, TERM_SCALE_STEP, TERM_SPACING,
    TERM_STUB, TERM_UNPLACED_STUB, TEXT, TOP_LIGHT, Z_LIGHT,
)
from .colour import bus_colour, bus_ink, lit
from .svg import Svg, View, callout, frame, g, header, num, wrap
from .model import Tower, port_out, sample_map, scene
from .draw import band, draw_tower
from .legend import legend_groups, legend_row, legend_strip
from .kit import REF, rows_layout

KIND_PATTERN = {"unix": "solid", "pipe": "diagonal", "inet": "dots", None: "solid"}
SHAPE_SIZE = {
    "listening": (TERM_BALL, TERM_BALL, TERM_BALL),
    "unpaired": (TERM_BOX_W, TERM_BOX_H, TERM_BOX_D),
    "unplaced": (TERM_CLOUD_W, TERM_CLOUD_H, TERM_CLOUD_D),
}
# The cloud's three flattened spheres at one socket (terminals/draw.rs CLOUD_LOBES and
# CLOUD_SQUASH): centre from the base centre and radius.
CLOUD_LOBES = [((-0.3, 0.24, 0.05), 0.32), ((0.3, 0.26, -0.08), 0.32), ((0.0, 0.34, 0.12), 0.36)]
CLOUD_SQUASH = 0.75


def scale(n):
    """An end-piece's scale for n sockets (terminals/class.rs `scale`)."""
    return min(1 + TERM_SCALE_STEP * math.floor(math.log2(max(n, 1))), TERM_SCALE_MAX)


def term_tower_at(x, z, category="network"):
    return scene([Tower(x, z, category, sample_map(5, 4))], REF)[0]


def ball(v, x, z, d, colour):
    """A faceted ball of diameter d resting on the floor: a listening port."""
    r = d / 2
    cx, cy = v.p(x, r, z)
    big = r * v.s * 1.05
    edge = lit(colour, EDGE_SHADE)
    v.svg.add(f'<circle cx="{num(cx, 1)}" cy="{num(cy, 1)}" r="{num(big, 1)}" fill="{lit(colour, Z_LIGHT)}" '
              f'stroke="{edge}" stroke-width="1"/>')
    v.svg.add(f'<circle cx="{num(cx - big * 0.25, 1)}" cy="{num(cy - big * 0.25, 1)}" r="{num(big * 0.62, 1)}" '
              f'fill="{lit(colour, TOP_LIGHT)}"/>')
    pts = [(cx + big * 0.55 * math.cos(math.radians(30 + 60 * k)),
            cy + big * 0.55 * math.sin(math.radians(30 + 60 * k))) for k in range(6)]
    v.svg.add(f'<polygon points="{" ".join(f"{num(a, 1)},{num(b, 1)}" for a, b in pts)}" fill="none" '
              f'stroke="{edge}" stroke-width="0.8" opacity="0.7"/>')
    d_ = " ".join(f"M{num(a, 1)},{num(b, 1)}L{num(cx + big * (a - cx) / (big * 0.55), 1)},"
                  f"{num(cy + big * (b - cy) / (big * 0.55), 1)}" for a, b in pts)
    v.svg.add(f'<path d="{d_}" stroke="{edge}" stroke-width="0.8" opacity="0.7"/>')


def dashed_box(v, x, z_near, size, ink):
    """A box drawn only in dashed edges from its near face back: a peer out of sight."""
    w, h, d = size
    x0, x1, z0, z1 = x - w / 2, x + w / 2, z_near, z_near + d
    c = [(a, b, e) for a in (x0, x1) for b in (0, h) for e in (z0, z1)]
    segs = [(c[i], c[j]) for i in range(8) for j in range(i + 1, 8)
            if sum(1 for k in range(3) if c[i][k] != c[j][k]) == 1]
    v.segments(segs, ink, TERM_DASH_WIDTH)
    v.svg.items[-1] = v.svg.items[-1].replace("/>", f' stroke-dasharray="{g(TERM_DASH)} {g(TERM_DASH_GAP)}"/>')


def cloud(v, x, z, k):
    """Three flattened translucent grey spheres: sockets in a network not seen into."""
    for (dx, dy, dz), r in CLOUD_LOBES:
        cx, cy = v.p(x + dx * k, dy * k, z + dz * k)
        rr = r * k * v.s
        v.svg.add(f'<ellipse cx="{num(cx, 1)}" cy="{num(cy, 1)}" rx="{num(rr * 1.1, 1)}" '
                  f'ry="{num(rr * CLOUD_SQUASH, 1)}" fill="{TERM_CLOUD_GREY}" fill-opacity="0.45" '
                  f'stroke="{lit(TERM_CLOUD_GREY, EDGE_SHADE)}" stroke-opacity="0.6" stroke-width="0.8"/>')


def stubs_span(n):
    return (n - 1) * PITCH + 0.3


def place_row(t, specs, reach=TERM_REACH):
    """Where each terminal of `specs` stands in front of `t` (terminals/place.rs `place`), with
    nothing in the way: (spec, x, size, far side)."""
    widths = []
    for cls, n, kinds in specs:
        sx = SHAPE_SIZE[cls][0] * scale(n)
        widths.append(max(sx, stubs_span(len(kinds))))
    row = sum(widths) + TERM_SPACING * (len(widths) - 1)
    front = t.z + t.half
    left = t.x - row / 2
    out = []
    for spec, w in zip(specs, widths):
        cls, n, _ = spec
        size = tuple(s * scale(n) for s in SHAPE_SIZE[cls])
        near_wanted = front + TERM_STUB + 0.3
        far = max(front + reach, near_wanted + size[2])
        out.append((spec, left + w / 2, size, far))
        left += w + TERM_SPACING
    return out


def draw_terminals(v, t, specs, labels=True, category="network", texts=None):
    """A tower's terminals: stubs out of its +z face at mid-height, down to the floor and out to
    each end-piece, then the end-pieces, and their labels."""
    colour = bus_colour(category)
    front = t.z + t.half
    placed = place_row(t, specs)
    for (cls, n, kinds), x, size, far in placed:
        base_z = far - size[2] / 2
        end = far - size[2] if cls == "unpaired" else base_z
        for i, kind in enumerate(kinds):
            sx = x + (i - (len(kinds) - 1) / 2) * PITCH
            pts = [(sx, t.port_y, front), (sx, t.port_y, front + TERM_STUB), (sx, LIFT, front + TERM_STUB),
                   (sx, LIFT, end)]
            band(v, pts, colour if kind else TERM_UNPLACED_STUB, KIND_PATTERN[kind], rounded=False)
    for i, ((cls, n, kinds), x, size, far) in enumerate(placed):
        base_z = far - size[2] / 2
        if cls == "listening":
            ball(v, x, base_z, size[0], colour)
        elif cls == "unpaired":
            dashed_box(v, x, far - size[2], size, bus_ink(colour))
        else:
            cloud(v, x, base_z, size[0] / TERM_CLOUD_W)
        if labels:
            text = texts[i] if texts else None
            if text:
                lx, ly = v.p(x, size[1] + 0.3, base_z)
                v.svg.text(lx, ly, text, round(TERM_LABEL_FONT * 1.1, 1), CAT[category], anchor="middle")
    return placed


def closeup(svg, ox, oy, s, cls, kinds, n=1, label=None):
    """One end-piece close up on its stubs' floor run."""
    v = View(svg, ox, oy, s)
    v.floor(-1.2, -0.6, 1.2, 2.4, 0.5)
    size = tuple(d * scale(n) for d in SHAPE_SIZE[cls])
    z_end = 1.4
    colour = bus_colour("network")
    end = z_end - size[2] / 2 if cls == "unpaired" else z_end
    for i, kind in enumerate(kinds):
        off = (i - (len(kinds) - 1) / 2) * PITCH
        band(v, [(off, LIFT, -0.6), (off, LIFT, end)], colour if kind else TERM_UNPLACED_STUB,
             KIND_PATTERN[kind], rounded=False)
    if cls == "listening":
        ball(v, 0.0, z_end, size[0], colour)
    elif cls == "unpaired":
        dashed_box(v, 0.0, z_end - size[2] / 2, size, bus_ink(colour))
    else:
        cloud(v, 0.0, z_end, size[0] / TERM_CLOUD_W)
    if label:
        lx, ly = v.p(0.0, size[1] + 0.3, z_end)
        svg.text(lx, ly, label, 12, CAT["network"], anchor="middle")
    return v


def sockets_panel(svg, x, y):
    """The details panel's Sockets section for a process, as details.rs lays it out."""
    w, h = 330, 176
    svg.add(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="4" fill="#1b1b1b" stroke="{PANEL_EDGE}"/>')
    svg.text(x + 10, y + 20, "Sockets", 12, TEXT, weight="bold")
    groups = {gr[1]: gr[2] for gr in legend_groups()}
    k = 1.0
    rows = [
        (next(r for r in groups["Buses"] if r[4] == "unix socket"), "2 buses", "5 objects"),
        (next(r for r in groups["Buses"] if r[4] == "network socket"), "1 bus", "1 object · 1 inferred"),
        (groups["Terminals"][0], "3", "1 unix · 2 inet"),
        (groups["Terminals"][1], "2", "2 pipe"),
        (("blank", None, None, None, "off host"), "12", "to other machines"),
    ]
    ry = y + 32
    for row, count, more in rows:
        legend_row(svg, x + 10, ry, k, row, 11)
        svg.text(x + 140, ry + 9, count, 11, TEXT)
        svg.text(x + 200, ry + 9, more, 11, DIM)
        ry += 18
    for note in ("Descriptors read in the last scan.",):
        svg.text(x + 10, ry + 10, note, 10.5, DIM)
        ry += 16
    svg.text(x + 10, ry + 12, "Listening ports", 10.5, DIM)
    ry += 16
    for proto, port, scope in (("tcp", "22", "any address"), ("tcp", "631", "local")):
        svg.text(x + 10, ry + 12, proto, 11, TEXT)
        svg.text(x + 60, ry + 12, port, 11, TEXT)
        svg.text(x + 110, ry + 12, scope, 11, DIM)
        ry += 15
    return w, h


def sheet_terminals():
    svg = Svg(1000, 2400)
    header(svg, "Terminals", [
        "A socket that forms no bus ends in a terminal: one per process and class, standing on the floor "
        "in front of the tower's +z face, the face toward the default view that buses never use. Each class "
        "has its own end-piece, on one short stub per kind that carries that kind's bus pattern.",
        "Connections off the host have no shape yet: the details panel and the legend count them."])
    frame(svg, 16, 134, 968, 500, "In front of the tower",
          "A network process with a bus leaving its +x face, and sockets in each class: listening (unix and "
          "inet), unpaired (unix, pipe and inet) and unplaced. They stand left to right in that order.")
    t = term_tower_at(0.0, 0.0)
    v = View(svg, 500, 470, 38)
    v.floor(-3.0, -2.5, 5.5, 5.0, 1.0)
    band(v, port_out(t) + [(t.x + t.half + 2.4, LIFT, t.z)], bus_colour("network"), "dots", arrows="two",
         rounded=False)
    draw_tower(v, t, label=False)
    specs = [("listening", 3, ["unix", "inet"]), ("unpaired", 3, ["unix", "pipe", "inet"]),
             ("unplaced", 2, [None])]
    placed = draw_terminals(v, t, specs, labels=False)
    front = t.z + t.half
    x0 = placed[0][1]
    callout(svg, v.p(t.x - 0.9, t.port_y, front), (40, 250),
            wrap(f"stubs leave the +z face at mid-height, out {g(TERM_STUB)}, then down to the floor", 190, 12))
    callout(svg, v.p(x0, 0.0, front + 0.9), (40, 470),
            wrap(f"one stub per kind, {g(PITCH)} apart, in the kind's bus pattern; no direction marks", 190, 12))
    callout(svg, v.p(placed[2][1], 0.0, placed[2][3]), (40, 560),
            wrap(f"each end-piece's far side {g(TERM_REACH)} from the face, up to {g(TERM_REACH_MAX)} "
                 f"for a large one; terminals {g(TERM_SPACING)} apart", 230, 12))
    callout(svg, v.p(t.x + t.half + 1.8, LIFT, t.z), (790, 470),
            wrap("buses leave the ±x faces; terminals never enter the routing", 190, 12))
    callout(svg, v.p(t.x + 0.8, t.port_y, t.z + t.half), (790, 250),
            wrap(f"stubs keep {g(TERM_GAP)} from every band and rail: where one comes closer the floor run "
                 "shortens; with no room the end-piece sits on its stub against the face", 200, 12))

    rows = rows_layout(svg, 646, [
        ("Listening port: a faceted ball",
         "A port the process offers for connection, as UML draws a provided interface. Its label names up "
         "to three ports in the collector's order, then +N for the rest."),
        ("Peer unseen: a box of dashed edges",
         "Its peer exists, but no readable process holds it: unreadable, concealed, or in another network "
         "namespace. Drawn as drafting draws a hidden edge."),
        ("Unplaced socket: a grey cloud",
         "Sockets of a process whose network namespace, or that namespace's tables, could not be read: "
         "a network the viewer cannot see into. Their kind is unknown, so their stub is plain grey."),
        ("Counts and churn",
         "An end-piece grows a step with each doubling of its count; the exact count is on its label and in "
         "the details panel."),
        ("Off host: counted, not drawn",
         "Connections to other machines have no shape until a pending decision on where they rise to "
         "replaces ADR-303's gateway. The details panel's Sockets section counts each process's."),
    ])
    y = next(rows)
    closeup(svg, 250, y + 132, 62, "listening", ["unix", "inet"], label="tcp/22 tcp/631 local tcp6/22 +2")
    svg.lines(470, y + 90, [
        "tcp/22, tcp6/22: protocol and port, in the collector's order",
        "local: listening on loopback only",
        "+2: ports past the third, and those the collector left out",
        f"a UDP port in {EPHEMERAL[0]}–{EPHEMERAL[1]} is a client's: never named,",
        "only counted into +N, so a resolver's churn moves one number",
        "unix ×2: unix sockets listening",
    ], 12, TEXT, lead=18)

    y = next(rows)
    closeup(svg, 250, y + 132, 62, "unpaired", ["unix", "pipe", "inet"], label="unseen ×4")
    svg.lines(470, y + 100, [
        f"twelve edges, dashed {g(TERM_DASH)} px with {g(TERM_DASH_GAP)} px gaps, {g(TERM_DASH_WIDTH)} px wide",
        "at any distance, in the bus's pattern ink; no faces",
        f"{g(TERM_BOX_W)} wide, {g(TERM_BOX_H)} tall, {g(TERM_BOX_D)} deep at one socket",
        "the stubs run into its near face and stop",
    ], 12, TEXT, lead=18)

    y = next(rows)
    closeup(svg, 250, y + 132, 62, "unplaced", [None], label="unplaced ×2")
    svg.lines(470, y + 100, [
        f"three overlapping flattened spheres, about {g(TERM_CLOUD_W)} across",
        f"and {g(TERM_CLOUD_H)} tall, neutral grey ({TERM_CLOUD_GREY}) and translucent",
        f"on one plain stub in {TERM_UNPLACED_STUB}",
    ], 12, TEXT, lead=18)

    y = next(rows)
    for i, n in enumerate((1, 2, 4, 16)):
        cx = 110 + i * 110
        ball(View(svg, cx, y + 170, 40), 0, 0, TERM_BALL * scale(n), bus_colour("network"))
        svg.text(cx, y + 210, f"n = {n}{'+' if n == 16 else ''}", 11, DIM, anchor="middle")
        svg.text(cx, y + 226, f"× {g(scale(n))}", 11, DIM, anchor="middle")
    svg.lines(560, y + 100, [
        f"scale 1 + {g(TERM_SCALE_STEP)} × ⌊log₂ n⌋, at most {g(TERM_SCALE_MAX)}: a count",
        "that moves within a power of two leaves the shape still",
        f"a class that empties holds its last count for {g(TERM_LINGER)} s,",
        "so a socket gone for one scan does not blink",
        f"labelled within {g(TERM_LABEL_REACH)} of the camera; every terminal of",
        "the selected process at any distance",
    ], 12, TEXT, lead=18)

    y = next(rows)
    sockets_panel(svg, 40, y + 58)
    svg.lines(420, y + 100, [
        "the Sockets section: buses by kind, inferred ones named;",
        "terminals by class with counts by kind; connections",
        "off the host; how far the collector read the descriptors;",
        "listening ports with protocol, port and scope",
        "the legend counts the landscape's off-host connections",
    ], 12, TEXT, lead=18)

    y += 246 + 12
    end = legend_strip(svg, y, "In the legend: Terminals",
                       [(1, "Terminals", legend_groups()[4][2])], k=1.6, cols=2,
                       note="Each class's end-piece as the default view sees it, under the bus kinds, and the "
                            "landscape's off-host count; the number comes from the data.")
    svg.h = end + 16
    return svg
