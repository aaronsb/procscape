"""Sheets drawn for decision records: ADR-303's concept sheet for socket terminals."""

import math
from .values import (
    CAT, DIM, EDGE_SHADE, LIFT, PANEL, PANEL_EDGE, PITCH, STUB, TEXT, TOP_LIGHT, X_LIGHT, Z_LIGHT,
)
from .colour import bus_colour, bus_ink, lit
from .svg import Svg, View, num
from .model import Tower, port_out, sample_map, scene
from .draw import band, draw_tower
from .kit import REF


UNPLACED_STUB = "#5d6873"
STEEL = "#9aa6b2"
CLOUD = "#8a95a0"


def term_ink():
    return bus_ink(bus_colour("network"))


def ball(v, x, z, r):
    """A faceted ball resting on the floor: a listening port."""
    cx, cy = v.p(x, r, z)
    big = r * v.s * 1.05
    base = bus_colour("network")
    v.svg.add(f'<circle cx="{num(cx, 1)}" cy="{num(cy, 1)}" r="{num(big, 1)}" fill="{lit(base, Z_LIGHT)}" '
              f'stroke="{lit(base, EDGE_SHADE)}" stroke-width="1"/>')
    v.svg.add(f'<circle cx="{num(cx - big * 0.25, 1)}" cy="{num(cy - big * 0.25, 1)}" r="{num(big * 0.62, 1)}" '
              f'fill="{lit(base, TOP_LIGHT)}"/>')
    pts = [(cx + big * 0.55 * math.cos(math.radians(30 + 60 * k)),
            cy + big * 0.55 * math.sin(math.radians(30 + 60 * k))) for k in range(6)]
    edge = lit(base, EDGE_SHADE)
    v.svg.add(f'<polygon points="{" ".join(f"{num(a, 1)},{num(b, 1)}" for a, b in pts)}" fill="none" '
              f'stroke="{edge}" stroke-width="0.8" opacity="0.7"/>')
    d = " ".join(f"M{num(a, 1)},{num(b, 1)}L{num(cx + big * (a - cx) / (big * 0.55), 1)},"
                 f"{num(cy + big * (b - cy) / (big * 0.55), 1)}" for a, b in pts)
    v.svg.add(f'<path d="{d}" stroke="{edge}" stroke-width="0.8" opacity="0.7"/>')


def dashed_box(v, x, z, w=0.8, h=1.2, d=0.8):
    """A box drawn only in dashed edges: a peer that exists out of sight."""
    x0, x1, z0, z1 = x - w / 2, x + w / 2, z, z + d
    c = [(a, b, e) for a in (x0, x1) for b in (0, h) for e in (z0, z1)]
    segs = [(c[i], c[j]) for i in range(8) for j in range(i + 1, 8)
            if sum(1 for k in range(3) if c[i][k] != c[j][k]) == 1]
    v.segments(segs, term_ink(), 1.6)
    v.svg.items[-1] = v.svg.items[-1].replace("/>", ' stroke-dasharray="6 4"/>')


def cloud(v, x, z, k=1.0):
    """A low translucent grey cloud: sockets in a network the viewer cannot see into."""
    for dx, dy, dz, r in ((-0.35, 0.3, 0.1, 0.38), (0.3, 0.32, -0.05, 0.4), (0.0, 0.5, 0.15, 0.42), (0.05, 0.25, 0.4, 0.32)):
        cx, cy = v.p(x + dx * k, dy * k, z + dz * k)
        big = r * k * v.s
        v.svg.add(f'<ellipse cx="{num(cx, 1)}" cy="{num(cy, 1)}" rx="{num(big * 1.15, 1)}" ry="{num(big, 1)}" '
                  f'fill="{CLOUD}" fill-opacity="0.45" stroke="#c7d0d8" stroke-opacity="0.6" stroke-width="0.8"/>')


def cup(v, x, z):
    """An open cup, mouth up: the listening alternative."""
    b, t, h = 0.25, 0.55, 0.8
    base = bus_colour("network")
    edge = lit(base, EDGE_SHADE)
    v.poly([(x + b, 0, z - b), (x + t, h, z - t), (x + t, h, z + t), (x + b, 0, z + b)], lit(base, X_LIGHT), edge, 0.9)
    v.poly([(x - b, 0, z + b), (x + b, 0, z + b), (x + t, h, z + t), (x - t, h, z + t)], lit(base, Z_LIGHT), edge, 0.9)
    v.poly([(x - t, h, z - t), (x + t, h, z - t), (x + t, h, z + t), (x - t, h, z + t)], lit(base, TOP_LIGHT * 1.6), edge, 0.9)
    i = t - 0.12
    v.poly([(x - i, h, z - i), (x + i, h, z - i), (x + i, h, z + i), (x - i, h, z + i)], "#05121c", edge, 0.6)


def screen(v, x, z):
    """A frosted screen across the stub's end: the unpaired alternative."""
    v.poly([(x - 0.7, 0, z), (x + 0.7, 0, z), (x + 0.7, 1.4, z), (x - 0.7, 1.4, z)], "#cfe3f0", "#cfe3f0", 1.4,
           ' fill-opacity="0.18"')


def frosted(v, x, z, w=0.9):
    """A frosted cube: the unplaced alternative."""
    v.box((x, w / 2, z + w / 2), (w, w, w), CLOUD, alpha=0.3)


def grommet(v, x, z):
    """A framed cutout in the floor: the off-host alternative."""
    v.poly([(x - 0.6, 0.01, z - 0.2), (x + 0.6, 0.01, z - 0.2), (x + 0.6, 0.01, z + 1.0), (x - 0.6, 0.01, z + 1.0)],
           STEEL, lit(STEEL, EDGE_SHADE), 0.8)
    v.poly([(x - 0.42, 0.02, z - 0.02), (x + 0.42, 0.02, z - 0.02), (x + 0.42, 0.02, z + 0.82), (x - 0.42, 0.02, z + 0.82)],
           "#000000", lit(STEEL, EDGE_SHADE), 0.6)


def portal(v, x, zc, wide=6.0, tall=8.0, post=0.6):
    """The gateway: two square posts and a lintel at the landscape's +x edge."""
    z0, z1 = zc - wide / 2, zc + wide / 2
    v.box((x + post / 2, tall / 2, z0 + post / 2), (post, tall, post), STEEL)
    v.box((x + post / 2, tall - post / 2, zc), (post, post, wide), STEEL)
    v.box((x + post / 2, tall / 2, z1 - post / 2), (post, tall, post), STEEL)


def term_tower(x=0.0, z=0.0):
    return scene([Tower(x, z, "network", sample_map(5, 4))], REF)[0]


def stub(v, t, dx, end, pattern="solid", colour=None):
    """A terminal's stub out of the +z face at mid-height, down to the floor and out to `end`."""
    face, h = t.z + t.half, t.port_y
    x = t.x + dx
    pts = [(x, h, face), (x, h, face + STUB), (x, LIFT, face + STUB), (x, LIFT, end)]
    band(v, pts, colour or bus_colour("network"), pattern, rounded=False)


def bus_out(v, t, length):
    pts = port_out(t) + [(t.x + t.half + length, LIFT, t.z)]
    band(v, pts, bus_colour("network"), "dots", arrows="two", rounded=False)


def stub_offsets(n):
    return [(i - (n - 1) / 2) * PITCH for i in range(n)]


def context(svg, ox, oy, s, end_piece, stubs, label=None):
    """A tower with its bus and one terminal, the terminal in front of its +z face."""
    v = View(svg, ox, oy, s)
    v.floor(-3.5, -2.5, 6.5, 6.0, 1.0)
    t = term_tower()
    end = t.half + 1.6
    bus_out(v, t, 4.6)
    draw_tower(v, t, label=False)
    for off, (pattern, colour) in zip(stub_offsets(len(stubs)), stubs):
        stub(v, t, off, end, pattern, colour)
    end_piece(v, 0.0, end)
    if label:
        x, y = v.p(0.0, 0.0, end + 0.6)
        svg.text(x, y + 30, label, 11, CAT["network"], anchor="middle")


def closeup(svg, ox, oy, s, end_piece, stubs, z_end=1.4):
    v = View(svg, ox, oy, s)
    v.floor(-1.6, -0.6, 1.6, 3.4, 0.5)
    for off, (pattern, colour) in zip(stub_offsets(len(stubs)), stubs):
        band(v, [(off, LIFT, -0.6), (off, LIFT, z_end)], colour or bus_colour("network"), pattern, rounded=False)
    end_piece(v, 0.0, z_end)


def terminal_frame(svg, x, y, w, h, title, sub):
    svg.add(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="6" fill="{PANEL}" stroke="{PANEL_EDGE}"/>')
    svg.text(x + 12, y + 20, title, 13, weight="bold")
    if sub:
        svg.text(x + 12, y + 37, sub, 11, DIM)


def sheet_terminals():
    svg = Svg(1440, 1830)
    svg.text(24, 34, "ADR-303 concept sheet: terminals for sockets without a peer", 20, weight="bold")
    svg.text(24, 56, "Isometric, schematic. A tower of memory cards, its bus leaving the +x face (lower right), its "
             "terminals leaving the +z face (lower left, toward the default view).", 12, DIM)
    svg.text(24, 73, "Each row: proposed shape on the left, main alternative on the right; each panel shows the shape "
             "in place and a close-up of the end-piece.", 12, DIM)

    # -- overview: placement and the gateway
    terminal_frame(svg, 16, 88, 1408, 412, "Overview: where terminals stand, and the gateway at the landscape's +x edge",
                   "Local terminals stand in front of each tower's +z face. Off-host connections are ordinary network "
                   "buses (dots, two-way marks) routed to one portal and through it.")
    v = View(svg, 430, 240, 9.5)
    v.floor(-6, -6, 30, 22, step=2)
    spots = [(0, 0), (9.6, 0), (0, 13), (9.6, 13)]
    gate_x, gate_z = 24.0, 7.0
    towers = [term_tower(x, z) for x, z in spots]
    colour = bus_colour("network")
    for i, t in enumerate(towers):
        col = t.x + 4.8
        row = t.z + 6.5 - 0.4 * i
        lane = gate_x - 1.2 - 0.36 * i
        gz = gate_z - 0.6 + 0.36 * i
        pts = [(t.x + t.half + STUB, LIFT, t.z), (col, LIFT, t.z), (col, LIFT, row), (lane, LIFT, row),
               (lane, LIFT, gz), (gate_x + 0.6, LIFT, gz)]
        band(v, pts, colour, "dots")
    for t in towers:
        bus_out(v, t, 0.0)
        draw_tower(v, t, label=False)
        end = t.z + t.half + 1.6
        stub(v, t, -0.7, end, "dots")
        ball(v, t.x - 0.7, end + 0.4, 0.4)
        stub(v, t, 0.2, end)
        dashed_box(v, t.x + 0.2, end)
        stub(v, t, 1.0, end, "solid", UNPLACED_STUB)
        cloud(v, t.x + 1.0, end + 0.4, 0.8)
    portal(v, gate_x, gate_z)
    gx, gy = v.p(gate_x + 0.3, 9.6, gate_z)
    svg.text(gx, gy - 4, "off host ×37", 13, TEXT, anchor="middle")
    gx, gy = v.p(gate_x + 0.3, 0, gate_z + 3.4)
    svg.text(gx + 8, gy + 18, "gateway: portal 6 wide, 8 tall, one cell beyond the floor's +x edge", 11, DIM)
    lx, ly = v.p(0, 0, 13 + 4.2)
    svg.text(lx - 150, ly + 24, "per tower, left to right: listening, unpaired, unplaced", 11, DIM)

    svg.text(1080, 150, "Count: the end-piece steps per doubling", 12, weight="bold")
    svg.text(1080, 166, "scale 1 + 0.25 x floor(log2 n), at most 2;", 11, DIM)
    svg.text(1080, 182, "exact count on the label, tooltip and panel", 11, DIM)
    for sx, n, k in ((1110, "n = 1", 1.0), (1185, "n = 4", 1.5), (1280, "n = 16+", 2.0)):
        ball(View(svg, sx, 250, 34), 0, 0, 0.4 * k)
        svg.text(sx, 272, n, 11, DIM, anchor="middle")
    svg.text(1080, 320, "Churn: a terminal whose class empties holds 5 s;", 11, DIM)
    svg.text(1080, 335, "ephemeral UDP ports (32768-60999) only move \"+N\".", 11, DIM)
    svg.text(1080, 362, "Label within 45 units, or always for the selected", 11, DIM)
    svg.text(1080, 377, "process; via #40 callouts once they land.", 11, DIM)

    net = bus_colour("network")
    rows = [
        ("LISTENING", "a faceted ball (UML provided interface: offers a connection)",
         "an open cup, mouth up (a jack waiting for a plug; UML reads it as required)",
         lambda v, x, z: ball(v, x, z + 0.4, 0.4), lambda v, x, z: cup(v, x, z + 0.55),
         [("dots", net), ("solid", net)], "tcp/22 tcp6/22 tcp/631 local +3 · unix ×2"),
        ("UNPAIRED", "a box in dashed edges only (drafting's hidden line: the peer exists, out of sight)",
         "a frosted screen across the stub's end (peer behind a screen)",
         lambda v, x, z: dashed_box(v, x, z), lambda v, x, z: screen(v, x, z),
         [("solid", net), ("diagonal", net), ("dots", net)], "unseen ×4"),
        ("UNPLACED", "a low grey translucent cloud (a network we cannot see into); grey plain stub, kind unknown",
         "a frosted cube",
         lambda v, x, z: cloud(v, x, z + 0.5), lambda v, x, z: frosted(v, x, z),
         [("solid", UNPLACED_STUB)], "unplaced ×2"),
    ]
    y0 = 512
    for name, prop, alt, p_shape, a_shape, stubs, label in rows:
        for col, (desc, shape) in enumerate(((prop, p_shape), (alt, a_shape))):
            x0 = 16 + col * 712
            terminal_frame(svg, x0, y0, 696, 295, f"{name} — {'proposed' if col == 0 else 'alternative'}", desc)
            context(svg, x0 + 270, y0 + 190, 15, shape, stubs, label if col == 0 else None)
            closeup(svg, x0 + 545, y0 + 170, 48, shape, stubs)
            svg.text(x0 + 545, y0 + 285, "close-up of the end-piece", 10, DIM, anchor="middle")
        y0 += 307

    terminal_frame(svg, 16, y0, 696, 295, "OFF HOST — proposed",
                   "every off-host bus runs to the gateway and through it (see overview); close-up of the portal")
    v = View(svg, 16 + 400, y0 + 200, 13)
    v.floor(-10, -4, 2, 6, step=1)
    for i in range(3):
        band(v, [(-10, LIFT, 0.2 + i * PITCH - PITCH), (1.2, LIFT, 0.2 + i * PITCH - PITCH)], net, "dots", rounded=False)
    portal(v, 0, 0.0)
    x, y = v.p(0.3, 9.4, 0)
    svg.text(x, y - 4, "off host ×37", 12, anchor="middle")
    svg.text(16 + 470, y0 + 285, "buses enter at floor height, end flush with the portal's far side", 10, DIM, anchor="middle")
    terminal_frame(svg, 728, y0, 696, 295, "OFF HOST — alternative",
                   "a floor grommet beside each tower: the stub dives through a framed cutout (local, no routing)")
    context(svg, 728 + 270, y0 + 190, 15, lambda v, x, z: grommet(v, x, z), [("dots", net)])
    closeup(svg, 728 + 545, y0 + 170, 48, lambda v, x, z: grommet(v, x, z), [("dots", net)])

    y0 += 307
    terminal_frame(svg, 16, y0, 1408, 64, "Legend rows (legend.rs, under Buses), 10 px icons as seen from the default view", "")
    ink = term_ink()
    for i, name in enumerate(("listening port", "peer unseen", "unplaced socket", "off host")):
        x, y = 60 + i * 300, y0 + 44
        if i == 0:
            svg.add(f'<line x1="{x - 8}" y1="{y}" x2="{x}" y2="{y}" stroke="{net}" stroke-width="3"/>'
                    f'<circle cx="{x + 4}" cy="{y}" r="5" fill="{lit(net, TOP_LIGHT)}"/>')
        elif i == 1:
            svg.add(f'<rect x="{x - 4}" y="{y - 5}" width="10" height="10" fill="none" stroke="{ink}" '
                    f'stroke-width="1.4" stroke-dasharray="3 2"/>')
        elif i == 2:
            svg.add(f'<ellipse cx="{x - 2}" cy="{y + 1}" rx="4" ry="3" fill="{CLOUD}" fill-opacity="0.6"/>'
                    f'<ellipse cx="{x + 3}" cy="{y - 1}" rx="4.5" ry="3.5" fill="{CLOUD}" fill-opacity="0.6"/>')
        else:
            svg.add(f'<path d="M{x - 5},{y + 5} V{y - 5} H{x + 5} V{y + 5}" fill="none" stroke="{STEEL}" stroke-width="2"/>')
        svg.text(x + 16, y + 4, name, 12)
    return svg
