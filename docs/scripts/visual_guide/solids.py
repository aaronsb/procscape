"""Forms the strata, catalog and inspector sheets share (ADR-304, ADR-305, ADR-307): convex
solids lit as the faceted boxes are, plates and frames, polyomino clouds, hairlines and cones,
#40's callout and the inspector panel, and a side elevation for sections."""

import math
from .values import (
    DIM, EDGE_SHADE, GRID, GRID_CELL, LEGEND_EDGE, LEGEND_FILL, TEXT, TOP_LIGHT, X_LIGHT, Z_LIGHT,
)
from .colour import card_colour, lit, shaded
from .svg import num, text_width
from .values import CAT, CARD_GAP, CARD_GAP_SHARE, FOOTPRINT, SOLID_HEIGHT, SOLID_WIDTH
from .values import COLLAR, COLLAR_BAR, COLLAR_THICK, JOG, SPOT_DX, SPOT_ROW, SPOT_X0, SPOT_Z
from .adr_sheets import STEEL
# The strata (ADR-304 decision 3), for F = the highest floor index.
P = 18.0
MACHINE, STORAGE, BEDROCK = -36.0, -72.0, -108.0
OBJECT_BAND = 16.0
SUB = GRID_CELL / 4  # a cloud square's ruling


# Riser spots (ADR-304 decision 6) are fixed in the cell's coordinates, beyond the widest
# selection box (3.6) and ADR-303's terminals (to 5.4), two rows of twelve along x (values.py).
BEAM_MAX = 0.6
SLOT_X = 1.2  # the beam's slot at the +x end of a tower's terminal row, on the sheets


def riser_spot(cx, cz, floor=0):
    """The riser spot of floor `floor` in the cell centred at (cx, cz), as (x, z)."""
    return cx + SPOT_X0 + SPOT_DX * (floor % 12), cz + SPOT_Z + SPOT_ROW * (floor // 12)


def beam_width(n):
    """A beam's width in the form ADR-202's endpoints give it: ADR-301's trunk width for `n`
    lanes, at most 0.6. The viewer's single band before that steps by ADR-303's doubling rule
    instead (beams/shape.rs `width`), reaching 0.6 at 16 sockets rather than 4 lanes."""
    from .model import trunk_width
    return min(BEAM_MAX, trunk_width(n))


def beam_path(t, top, floor=0, y0=0.0):
    """A beam's centreline (beams/shape.rs `centreline`): out of the +z face at mid-height in
    its slot, along x a JOG short of its spot's depth, along +z into the spot, and up to
    `top`, so the riser's wide face looks toward +z. The sheets draw no terminal row its run
    along x passes over, so none draws the stub's climb in its slot."""
    sx, sz = riser_spot(t.x, t.z, floor)
    x, y = t.x + SLOT_X, y0 + t.port_y
    return [(x, y, t.z + t.half), (x, y, sz - JOG), (sx, y, sz - JOG), (sx, y, sz), (sx, top, sz)]


def beam_path_as_first_decided(t, top, floor=0, y0=0.0):
    """A beam's centreline in ADR-304 decision 6's order as first published: along +z to the
    spot's depth, along x to the spot, and up. ADR-304's revision of 2026-10-15 corrects it
    (`beam_path`); ADR-307's figure, frozen with that record, still draws this one, since a
    figure changes only when its own record's decision is amended."""
    sx, sz = riser_spot(t.x, t.z, floor)
    x, y = t.x + SLOT_X, y0 + t.port_y
    return [(x, y, t.z + t.half), (x, y, sz), (sx, y, sz), (sx, top, sz)]


def horizon(f):
    return P * (f + 3)


def deck(f):
    return P * (f + 5)


def ground_top(f):
    return P * f + 16.0


# ------------------------------------------------------------ convex solids

def _sub(a, b):
    return tuple(x - y for x, y in zip(a, b))


def _cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def _unit(a):
    n = math.sqrt(sum(x * x for x in a))
    return tuple(x / n for x in a) if n > 1e-12 else (0.0, 0.0, 0.0)


def shade(n):
    """Light on a face of normal `n`, blending the sheets' top, +z and +x lights."""
    up, xp, zp = max(0.0, n[1]), max(0.0, n[0]), max(0.0, n[2])
    total = up + xp + zp
    return 0.35 if total < 1e-9 else (up * TOP_LIGHT + zp * Z_LIGHT + xp * X_LIGHT) / total


def solid(v, verts, faces, colour, alpha=None, edge_alpha=None):
    """A convex solid: the faces turned toward the viewer, lit by their normals, with their
    edges at 45% of the face colour. The isometric view looks along −(1, 1, 1)."""
    c = tuple(sum(p[i] for p in verts) / len(verts) for i in range(3))
    op = f' fill-opacity="{num(alpha)}"' if alpha is not None else ""
    eo = f' stroke-opacity="{num(edge_alpha)}"' if edge_alpha is not None else ""
    for f in faces:
        pts = [verts[i] for i in f]
        n = _unit(_cross(_sub(pts[1], pts[0]), _sub(pts[2], pts[0])))
        mid = tuple(sum(p[i] for p in pts) / len(pts) for i in range(3))
        if sum(a * b for a, b in zip(n, _sub(mid, c))) < 0:
            n = tuple(-x for x in n)
        if n[0] + n[1] + n[2] <= 1e-9:
            continue
        k = shade(n)
        v.poly(pts, lit(colour, k), lit(colour, k * EDGE_SHADE), 0.9, op + eo)


def pyramid(v, x, y, z, base, h, colour, alpha=None):
    b = base / 2
    verts = [(x - b, y, z - b), (x + b, y, z - b), (x + b, y, z + b), (x - b, y, z + b), (x, y + h, z)]
    solid(v, verts, [[0, 1, 2, 3], [0, 1, 4], [1, 2, 4], [2, 3, 4], [3, 0, 4]], colour, alpha)


def octahedron(v, x, y, z, r, colour):
    """Centred at (x, y + r, z), so it rests on y."""
    cy = y + r
    verts = [(x + r, cy, z), (x - r, cy, z), (x, cy + r, z), (x, cy - r, z), (x, cy, z + r), (x, cy, z - r)]
    faces = [[a, b, c] for a in (0, 1) for b in (2, 3) for c in (4, 5)]
    solid(v, verts, faces, colour)


def _icosphere():
    t = (1 + math.sqrt(5)) / 2
    vs = [_unit(p) for p in [(-1, t, 0), (1, t, 0), (-1, -t, 0), (1, -t, 0), (0, -1, t), (0, 1, t),
                              (0, -1, -t), (0, 1, -t), (t, 0, -1), (t, 0, 1), (-t, 0, -1), (-t, 0, 1)]]
    fs = [[0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11], [1, 5, 9], [5, 11, 4], [11, 10, 2],
          [10, 7, 6], [7, 1, 8], [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9], [4, 9, 5],
          [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1]]
    cache, out = {}, []

    def mid(a, b):
        k = (min(a, b), max(a, b))
        if k not in cache:
            vs.append(_unit(tuple((p + q) / 2 for p, q in zip(vs[a], vs[b]))))
            cache[k] = len(vs) - 1
        return cache[k]
    for a, b, c in fs:
        ab, bc, ca = mid(a, b), mid(b, c), mid(c, a)
        out += [[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]
    return vs, out


ICO = _icosphere()


def ball(v, x, y, z, r, colour):
    """An icosahedron subdivided once, resting on y: ADR-303's listening ball."""
    verts = [(x + p[0] * r, y + r + p[1] * r, z + p[2] * r) for p in ICO[0]]
    solid(v, verts, ICO[1], colour)


def cup(v, x, y, z, k, colour):
    """A square cup, mouth up: UML's required interface."""
    b, t, h = 0.25 * k, 0.5 * k, 0.75 * k
    edge = lit(colour, EDGE_SHADE)
    v.poly([(x + b, y, z - b), (x + t, y + h, z - t), (x + t, y + h, z + t), (x + b, y, z + b)],
           lit(colour, X_LIGHT), edge, 0.9)
    v.poly([(x - b, y, z + b), (x + b, y, z + b), (x + t, y + h, z + t), (x - t, y + h, z + t)],
           lit(colour, Z_LIGHT), edge, 0.9)
    v.poly([(x - t, y + h, z - t), (x + t, y + h, z - t), (x + t, y + h, z + t), (x - t, y + h, z + t)],
           "#05121c", edge, 0.9)


def collar(v, x, y, z, colour):
    """A beam's collar around (x, z), lying on the plane at `y` (beams/shape.rs)."""
    frame(v, x, y, z, COLLAR, COLLAR_BAR, colour, COLLAR_THICK)


def frame(v, x, y, z, size, bar, colour, thick=0.15):
    """A square frame lying flat, its bars `bar` wide: an uplink or a beam's collar."""
    s, b = size / 2, bar / 2
    for cx, cz, w, d in ((x, z - s + b, size, bar), (x - s + b, z, bar, size),
                         (x + s - b, z, bar, size), (x, z + s - b, size, bar)):
        v.box((cx, y + thick / 2, cz), (w, thick, d), colour)


def plate(v, x0, z0, x1, z1, y, thick, colour, alpha=None):
    v.box(((x0 + x1) / 2, y + thick / 2, (z0 + z1) / 2), (x1 - x0, thick, z1 - z0), colour, alpha=alpha)


def stratum_slab(v, x0, z0, x1, z1, y):
    """An underground stratum's slab under its objects: translucent, 0.3 thick (slabs.rs)."""
    plate(v, x0, z0, x1, z1, y - 0.3, 0.3, "#3a5868", alpha=0.35)


# ------------------------------------------------------------ clouds

def cloud(v, cells, y, colour=STEEL, empty=(), origin=(0.0, 0.0)):
    """A polyomino of grid squares on the deck: fill 0.06, its outline at 45% of its colour,
    each square ruled at a quarter of its side. `cells` are (i, j) grid indices; `empty` are
    squares kept as outlines after their network went idle."""
    g, (ox, oz) = GRID_CELL, origin
    cs = set(cells) | set(empty)
    for i, j in cs:
        x0, z0 = ox + i * g, oz + j * g
        v.poly([(x0, y, z0), (x0 + g, y, z0), (x0 + g, y, z0 + g), (x0, y, z0 + g)], colour,
               extra=' fill-opacity="0.06"' if (i, j) not in empty else ' fill-opacity="0"')
        if (i, j) in empty:
            continue
        segs = []
        for k in (1, 2, 3):
            segs.append(((x0 + k * SUB, y, z0), (x0 + k * SUB, y, z0 + g)))
            segs.append(((x0, y, z0 + k * SUB), (x0 + g, y, z0 + k * SUB)))
        v.segments(segs, lit(colour, 0.5), 0.5)
    edge = lit(colour, EDGE_SHADE * 1.6)
    out = []
    for i, j in cs:
        x0, z0 = ox + i * g, oz + j * g
        for (di, dj), a, b in (((0, -1), (x0, y, z0), (x0 + g, y, z0)), ((0, 1), (x0, y, z0 + g), (x0 + g, y, z0 + g)),
                               ((-1, 0), (x0, y, z0), (x0, y, z0 + g)), ((1, 0), (x0 + g, y, z0), (x0 + g, y, z0 + g))):
            if (i + di, j + dj) not in cs:
                out.append((a, b))
    v.segments(out, edge, 1.4)
    for i, j in empty:
        x0, z0 = ox + i * g, oz + j * g
        v.polyline([(x0, y, z0), (x0 + g, y, z0), (x0 + g, y, z0 + g), (x0, y, z0 + g), (x0, y, z0)], edge, 1.0,
                   ' stroke-dasharray="4 3"')


def vertex(cell, a, b, origin=(0.0, 0.0)):
    """An interior vertex (a, b in 1..3) of grid square `cell`, in world x and z."""
    return origin[0] + cell[0] * GRID_CELL + a * SUB, origin[1] + cell[1] * GRID_CELL + b * SUB


# ------------------------------------------------------------ lines

def hairline(v, a, b, colour, opacity=0.75, sw=1.3, dashed=False):
    extra = f' stroke-opacity="{num(opacity)}"' + (' stroke-dasharray="4 3"' if dashed else "")
    v.line(a, b, colour, sw, extra)


def cone(svg, tip, frm, colour, size=7.0):
    """A small filled arrowhead on the sheet at `tip`, pointing away from `frm` (screen points)."""
    dx, dy = tip[0] - frm[0], tip[1] - frm[1]
    n = math.hypot(dx, dy) or 1.0
    ux, uy = dx / n, dy / n
    bx, by = tip[0] - ux * size, tip[1] - uy * size
    px, py = -uy * size * 0.45, ux * size * 0.45
    svg.add(f'<polygon points="{num(tip[0], 1)},{num(tip[1], 1)} {num(bx + px, 1)},{num(by + py, 1)} '
            f'{num(bx - px, 1)},{num(by - py, 1)}" fill="{colour}"/>')


def callout40(svg, anchor, land, width, colour, dashed_to=None, angle=45):
    """#40's callout: a dot on the anchor, a short horizontal tail, a run at `angle`, and a
    landing of `width` from `land` (the point where the run meets it). `dashed_to` dashes the
    run's first share, for an anchor hidden behind geometry (ADR-307)."""
    ax, ay = anchor
    lx, ly = land
    side = 1 if lx >= ax else -1
    tx = ax + side * 8
    rise = abs(ly - ay)
    run = rise / math.tan(math.radians(angle))
    kx = lx - side * run if abs(lx - tx) > run else tx
    pts = [(ax, ay), (tx, ay), (kx, ay), (lx, ly), (lx + side * width, ly)]
    d = " ".join(f"{'M' if i == 0 else 'L'}{num(px, 1)},{num(py, 1)}" for i, (px, py) in enumerate(pts))
    svg.add(f'<path d="{d}" fill="none" stroke="{colour}" stroke-width="1" stroke-opacity="0.85"'
            + (' stroke-dasharray="4 3"' if dashed_to else "") + '/>')
    svg.add(f'<circle cx="{num(ax, 1)}" cy="{num(ay, 1)}" r="2.4" fill="{colour}"/>')


def panel(svg, x, y, w, title, rows, colour, icon=None, foot=None, size=11):
    """An inspector panel (ADR-307): a header with the object's icon and name, label-left
    value-right rows, and a source line. Returns its height."""
    lead = size * 1.45
    h = 30 + lead * len(rows) + (lead + 6 if foot else 6)
    svg.add(f'<rect x="{num(x, 1)}" y="{num(y, 1)}" width="{num(w, 1)}" height="{num(h, 1)}" rx="3" '
            f'fill="{LEGEND_FILL}" fill-opacity="0.94" stroke="{LEGEND_EDGE}"/>')
    svg.add(f'<rect x="{num(x + 8, 1)}" y="{num(y + 9, 1)}" width="10" height="10" fill="{colour}"/>')
    svg.text(x + 24, y + 18, title, size + 1, colour, weight="bold")
    svg.add(f'<line x1="{num(x, 1)}" y1="{num(y + 26, 1)}" x2="{num(x + w, 1)}" y2="{num(y + 26, 1)}" '
            f'stroke="{LEGEND_EDGE}"/>')
    yy = y + 26 + lead
    for label, value in rows:
        svg.text(x + 8, yy, label, size, DIM)
        svg.text(x + w - 8, yy, value, size, TEXT, anchor="end")
        yy += lead
    if foot:
        svg.text(x + 8, yy + 2, foot, size - 1, DIM)
    return h


def label_at(svg, pt, s, colour=TEXT, size=11, dx=0, dy=-6, anchor="middle"):
    svg.text(pt[0] + dx, pt[1] + dy, s, size, colour, anchor=anchor)


# ------------------------------------------------------------ the side elevation

class Elev:
    """A side elevation, to scale: x across, y up, z toward the reader."""

    def __init__(self, svg, ox, oy, s):
        self.svg, self.ox, self.oy, self.s = svg, ox, oy, s

    def p(self, x, y):
        return self.ox + x * self.s, self.oy - y * self.s

    def rect(self, x0, y0, x1, y1, fill, stroke="none", sw=0.8, extra=""):
        (a, b), (c, d) = self.p(x0, y1), self.p(x1, y0)
        st = f' stroke="{stroke}" stroke-width="{num(sw)}"' if stroke != "none" else ""
        self.svg.add(f'<rect x="{num(a, 1)}" y="{num(b, 1)}" width="{num(max(0.4, c - a), 1)}" '
                     f'height="{num(max(0.4, d - b), 1)}" fill="{fill}"{st}{extra}/>')

    def poly(self, pts, fill, stroke="none", sw=0.8, extra=""):
        st = f' stroke="{stroke}" stroke-width="{num(sw)}"' if stroke != "none" else ""
        q = " ".join(f"{num(a, 1)},{num(b, 1)}" for a, b in (self.p(*pt) for pt in pts))
        self.svg.add(f'<polygon points="{q}" fill="{fill}"{st}{extra}/>')

    def line(self, a, b, stroke, sw=1.0, extra=""):
        (x1, y1), (x2, y2) = self.p(*a), self.p(*b)
        self.svg.add(f'<line x1="{num(x1, 1)}" y1="{num(y1, 1)}" x2="{num(x2, 1)}" y2="{num(y2, 1)}" '
                     f'stroke="{stroke}" stroke-width="{num(sw)}"{extra}/>')

    def text(self, x, y, s, size=10, fill=DIM, anchor="middle", dy=0):
        px, py = self.p(x, y)
        self.svg.text(px, py + dy, s, size, fill, anchor=anchor)

    def tower(self, t, x=None, floor=0.0):
        """A tower's cards and lid seen from the side, each card in its largest stripe's colour."""
        x = t.x if x is None else x
        body = shaded(CAT[t.category], 0.0)
        y = floor
        if not t.cards:
            w = FOOTPRINT * SOLID_WIDTH / 2
            self.rect(x - w, y, x + w, y + SOLID_HEIGHT, lit(body, Z_LIGHT), lit(body, EDGE_SHADE * Z_LIGHT))
            y += SOLID_HEIGHT
        for c in t.cards:
            w = c.m * FOOTPRINT / 2
            role = max(c.stripes, key=lambda s: s[2])[0]
            col = card_colour(role, t.category)
            gap = min(CARD_GAP, c.h * CARD_GAP_SHARE)
            self.rect(x - w, y, x + w, y + c.h - gap, lit(col, Z_LIGHT))
            y += c.h
        lw = t.lid_width / 2
        self.rect(x - lw, y, x + lw, y + t.lid_height, lit(body, TOP_LIGHT), lit(body, EDGE_SHADE))
        return y + t.lid_height


def bracket(svg, x, y0, y1, label, sub=None, colour=TEXT):
    """A dimension bracket on the sheet from y0 to y1 (sheet units) with its label."""
    svg.add(f'<path d="M{num(x - 5, 1)},{num(y0, 1)} H{num(x, 1)} V{num(y1, 1)} H{num(x - 5, 1)}" '
            f'fill="none" stroke="{GRID}" stroke-width="1.2"/>')
    mid = (y0 + y1) / 2
    svg.text(x + 8, mid + 4, label, 12, colour, weight="bold")
    if sub:
        svg.text(x + 8 + text_width(label, 12) * 1.08 + 8, mid + 4, sub, 11, DIM)
