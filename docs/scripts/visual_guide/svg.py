"""The SVG document, the isometric view, text layout, and the sheets' frames and callouts."""

import math
from .values import (
    DIM, DOT, EDGE_SHADE, FLOOR, FONT, GRID, GRID_CELL, HATCH, LEADER, PAGE, PANEL, PANEL_EDGE,
    PATTERN_PX, PERIOD, STRIPE, TEXT, TOP_LIGHT, X_LIGHT, Z_LIGHT,
)
from .colour import lit


C30 = math.cos(math.radians(30))


# Edge width in pixels, and the smallest edge and polygon worth writing.
EDGE_WIDTH = 1.1
MIN_EDGE_PX = 0.5
MIN_AREA_PX = 1.0


def area(points):
    """The area of a polygon given as (x, y) points."""
    return abs(sum(x1 * y2 - x2 * y1 for (x1, y1), (x2, y2) in zip(points, points[1:] + points[:1]))) / 2


def num(v, places=2):
    """A coordinate as short, stable text."""
    s = f"{v:.{places}f}".rstrip("0").rstrip(".")
    return "0" if s in ("", "-0") else s


def g(v):
    """A value from values.py as label text: 0.3, 16, 14.4."""
    return num(v, 3)


def pct(v):
    """A share as a percentage: 0.45 → 45%."""
    return f"{round(v * 100)}%"


FRACTIONS = {1 / 2: "½", 1 / 3: "⅓", 1 / 4: "¼", 1 / 6: "⅙"}
FRACTION_WORDS = {1 / 2: "a half", 1 / 3: "a third", 1 / 4: "a quarter", 1 / 6: "a sixth"}


def frac(v, words=False):
    """A simple fraction as a glyph (⅓) or in words (a sixth), else as a number."""
    table = FRACTION_WORDS if words else FRACTIONS
    return next((t for f, t in table.items() if abs(f - v) < 1e-9), g(v))


def size_text(n):
    """Bytes in binary units: 160 KiB, 1.6 MiB, 1 GiB."""
    for unit, k in (("GiB", 1 << 30), ("MiB", 1 << 20), ("KiB", 1 << 10)):
        if n >= k:
            return f"{num(n / k, 1)} {unit}"
    return f"{n} B"


def esc(s):
    return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def text_width(s, size):
    """Rough width of `s` in DejaVu Sans at `size`, for layout."""
    return 0.6 * size * len(s)


def wrap(s, width, size):
    """Splits `s` into lines no wider than `width` at `size`."""
    lines, line = [], ""
    for word in s.split():
        trial = f"{line} {word}".strip()
        if line and text_width(trial, size) > width:
            lines.append(line)
            line = word
        else:
            line = trial
    if line:
        lines.append(line)
    return lines


class Svg:
    """One sheet: its elements in drawing order and the patterns they use."""

    def __init__(self, w, h):
        self.w, self.h = w, h
        self.edge_groups = 0
        self.defs = {}
        self.items = []

    def add(self, s):
        self.items.append(s)

    def render(self):
        head = (f'<svg xmlns="http://www.w3.org/2000/svg" width="{self.w}" height="{self.h}" '
                f'viewBox="0 0 {self.w} {self.h}" font-family="{FONT}">')
        defs = ["<defs>", *self.defs.values(), "</defs>"] if self.defs else []
        body = [f'<rect width="{self.w}" height="{self.h}" fill="{PAGE}"/>', *self.items]
        return "\n".join([head, *defs, *body, "</svg>"]) + "\n"

    def clip(self, x, y, w, h):
        """Opens a group clipped to a rectangle; close it with `unclip`."""
        cid = f"clip{len([k for k in self.defs if k.startswith('clip')])}"
        self.defs[cid] = (f'<clipPath id="{cid}"><rect x="{num(x)}" y="{num(y)}" width="{num(w)}" '
                          f'height="{num(h)}"/></clipPath>')
        self.add(f'<g clip-path="url(#{cid})">')

    def unclip(self):
        self.add("</g>")

    def begin_edges(self):
        """Opens a group whose edge paths take their fill and width from it."""
        self.add(f'<g fill="none" stroke-width="{num(EDGE_WIDTH)}">')
        self.edge_groups += 1

    def end_edges(self):
        self.add("</g>")
        self.edge_groups -= 1

    def text(self, x, y, s, size=12, fill=TEXT, weight="normal", anchor="start", extra=""):
        w = ' font-weight="bold"' if weight == "bold" else ""
        a = f' text-anchor="{anchor}"' if anchor != "start" else ""
        self.add(f'<text x="{num(x, 1)}" y="{num(y, 1)}" font-size="{size}" fill="{fill}"{w}{a}'
                 f'{extra}>{esc(s)}</text>')

    def lines(self, x, y, rows, size=12, fill=TEXT, anchor="start", lead=None):
        lead = lead or size * 1.3
        for i, row in enumerate(rows):
            self.text(x, y + i * lead, row, size, fill, anchor=anchor)
        return y + len(rows) * lead

    def para(self, x, y, s, width, size=12, fill=TEXT, lead=None):
        """Wrapped text from its first baseline; returns the baseline after it."""
        return self.lines(x, y, wrap(s, width, size), size, fill, lead=lead)

    def pattern(self, kind, ink, period):
        """The id of a tile of `kind` in `ink`, `period` user units square (faceted.wesl)."""
        key = f"p-{kind}-{ink[1:]}-{num(period, 3)}".replace(".", "_")
        if key in self.defs:
            return key
        p = period
        if kind == "diagonal":
            w = 2 * STRIPE * p / math.sqrt(2)
            d = " ".join(f"M{num(k * p - p, 3)},{num(-p, 3)} L{num(k * p + 2 * p, 3)},{num(2 * p, 3)}"
                         for k in (-1, 0, 1))
            body = f'<path d="{d}" stroke="{ink}" stroke-width="{num(w, 4)}"/>'
        elif kind == "crosshatch":
            w = 2 * HATCH * p / math.sqrt(2)
            d = " ".join(f"M{num(k * p - p, 3)},{num(-p, 3)} L{num(k * p + 2 * p, 3)},{num(2 * p, 3)}"
                         for k in (-1, 0, 1))
            d += " " + " ".join(f"M{num(k * p + p, 3)},{num(-p, 3)} L{num(k * p - 2 * p, 3)},{num(2 * p, 3)}"
                                for k in (-1, 0, 1, 2))
            body = f'<path d="{d}" stroke="{ink}" stroke-width="{num(w, 4)}"/>'
        elif kind == "dots":
            r = num(DOT * p, 4)
            body = "".join(f'<circle cx="{num(x, 3)}" cy="{num(y, 3)}" r="{r}" fill="{ink}"/>'
                           for x in (0, p) for y in (0, p))
        elif kind == "vertical":
            w = num(2 * STRIPE * p, 4)
            body = "".join(f'<line x1="{num(x, 3)}" y1="0" x2="{num(x, 3)}" y2="{num(p, 3)}" '
                           f'stroke="{ink}" stroke-width="{w}"/>' for x in (0, p))
        else:
            raise ValueError(kind)
        self.defs[key] = (f'<pattern id="{key}" width="{num(p, 3)}" height="{num(p, 3)}" '
                          f'patternUnits="userSpaceOnUse">{body}</pattern>')
        return key


class View:
    """Isometric projection onto the sheet: x to the lower right, z to the lower left, y up."""

    def __init__(self, svg, ox, oy, s):
        self.svg, self.ox, self.oy, self.s = svg, ox, oy, s

    def p(self, x, y, z):
        return (self.ox + (x - z) * C30 * self.s, self.oy + (x + z) * 0.5 * self.s - y * self.s)

    def j(self, d):
        """Where a direction goes on the sheet, per unit."""
        return ((d[0] - d[2]) * C30 * self.s, (d[0] + d[2]) * 0.5 * self.s - d[1] * self.s)

    def pts(self, points):
        return " ".join(f"{num(a, 1)},{num(b, 1)}" for a, b in (self.p(*q) for q in points))

    def poly(self, points, fill, stroke="none", sw=1.0, extra=""):
        if area([self.p(*q) for q in points]) < MIN_AREA_PX:
            return
        st = f' stroke="{stroke}" stroke-width="{num(sw)}" stroke-linejoin="round"' if stroke != "none" else ""
        self.svg.add(f'<polygon points="{self.pts(points)}" fill="{fill}"{st}{extra}/>')

    def line(self, a, b, stroke, sw=1.0, extra=""):
        (x1, y1), (x2, y2) = self.p(*a), self.p(*b)
        self.svg.add(f'<line x1="{num(x1, 1)}" y1="{num(y1, 1)}" x2="{num(x2, 1)}" y2="{num(y2, 1)}" '
                     f'stroke="{stroke}" stroke-width="{num(sw)}"{extra}/>')

    def polyline(self, points, stroke, sw=1.0, extra=""):
        self.svg.add(f'<polyline points="{self.pts(points)}" fill="none" stroke="{stroke}" '
                     f'stroke-width="{num(sw)}" stroke-linejoin="round"{extra}/>')

    def plane(self, origin, u, v, local, fill, shift=0.0, extra=""):
        """A polygon given in a plane's own coordinates: `origin` plus multiples of `u` and `v`.
        `shift` moves the plane's coordinates along `v`, so a pattern can keep its phase."""
        (a, b), (c, d) = self.j(u), self.j(v)
        if area(local) * abs(a * d - b * c) < MIN_AREA_PX:
            return
        e, f = self.p(*origin)
        t = f"matrix({num(a, 3)} {num(b, 3)} {num(c, 3)} {num(d, 3)} {num(e, 2)} {num(f, 2)})"
        if shift:
            t += f" translate(0 {num(-shift, 3)})"
        pts = " ".join(f"{num(x, 3)},{num(y, 3)}" for x, y in local)
        self.svg.add(f'<polygon points="{pts}" transform="{t}" fill="{fill}"{extra}/>')

    def fade(self, period):
        """How much of a pattern shows when one repeat spans `period` units (faceted.wesl)."""
        px = period * self.s
        return max(0.0, min(1.0, (px - PATTERN_PX * 0.5) / (PATTERN_PX * 0.5)))

    def patterned(self, origin, u, v, local, kind, ink, period, shift=0.0):
        if kind in (None, "solid"):
            return
        k = self.fade(period)
        if k <= 0:
            return
        pid = self.svg.pattern(kind, ink, period)
        op = f' opacity="{num(k)}"' if k < 1 else ""
        self.plane(origin, u, v, local, f"url(#{pid})", shift, op)

    def floor(self, x0, z0, x1, z1, step=GRID_CELL, fill=FLOOR, grid=GRID):
        self.poly([(x0, 0, z0), (x1, 0, z0), (x1, 0, z1), (x0, 0, z1)], fill)
        segs = []
        k = math.ceil(x0 / step - 1e-9)
        while k * step <= x1 + 1e-9:
            segs.append(((k * step, 0, z0), (k * step, 0, z1)))
            k += 1
        k = math.ceil(z0 / step - 1e-9)
        while k * step <= z1 + 1e-9:
            segs.append(((x0, 0, k * step), (x1, 0, k * step)))
            k += 1
        self.segments(segs, grid, 0.6)

    def box(self, centre, size, colour, pattern=None, ink=None, hide_bottom=False,
            hide_top=False, alpha=None, edges=True):
        """A faceted box (faceted.wesl): lit faces, a pattern measured from its centre on each
        face's plane, and principal edges at 45% of the face colour."""
        cx, cy, cz = centre
        sx, sy, sz = size
        x0, x1, y0, y1, z0, z1 = cx - sx / 2, cx + sx / 2, cy - sy / 2, cy + sy / 2, cz - sz / 2, cz + sz / 2
        faces = []
        if not hide_top:
            faces.append(("top", [(x0, y1, z0), (x1, y1, z0), (x1, y1, z1), (x0, y1, z1)], TOP_LIGHT,
                          (cx, y1, cz), (1, 0, 0), (0, 0, 1), sx, sz))
        faces.append(("x", [(x1, y0, z0), (x1, y0, z1), (x1, y1, z1), (x1, y1, z0)], X_LIGHT,
                      (x1, cy, cz), (0, 0, -1), (0, 1, 0), sz, sy))
        faces.append(("z", [(x0, y0, z1), (x1, y0, z1), (x1, y1, z1), (x0, y1, z1)], Z_LIGHT,
                      (cx, cy, z1), (1, 0, 0), (0, 1, 0), sx, sy))
        op = f' fill-opacity="{num(alpha)}"' if alpha is not None else ""
        for _, quad, light, *_ in faces:
            self.poly(quad, lit(colour, light), extra=op)
        if pattern and ink:
            for _, _, _, origin, u, v, w, h in faces:
                local = [(-w / 2, -h / 2), (w / 2, -h / 2), (w / 2, h / 2), (-w / 2, h / 2)]
                self.patterned(origin, u, v, local, pattern, ink, PERIOD)
        if not edges:
            return
        for name, quad, light, *_ in faces:
            if name == "top":
                segs = [(quad[i], quad[(i + 1) % 4]) for i in range(4)]
            else:
                a, b, c, d = quad  # bottom two, then top two
                segs = [(a, d), (b, c)] + ([] if hide_bottom else [(a, b)]) + ([] if hide_top else [(c, d)])
            self.segments(segs, lit(colour, light * EDGE_SHADE), EDGE_WIDTH)

    def segments(self, segs, stroke, sw=1.0):
        """Several straight edges as one path, leaving out any too short to see."""
        segs = [(a, b) for a, b in segs if math.dist(self.p(*a), self.p(*b)) >= MIN_EDGE_PX]
        if not segs:
            return
        d = " ".join(f"M{self.pts([a])}L{self.pts([b])}" for a, b in segs)
        if self.svg.edge_groups and sw == EDGE_WIDTH:
            self.svg.add(f'<path d="{d}" stroke="{stroke}"/>')
        else:
            self.svg.add(f'<path d="{d}" fill="none" stroke="{stroke}" stroke-width="{num(sw)}"/>')


def frame(svg, x, y, w, h, title, sub=None, sub_width=None):
    svg.add(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="6" fill="{PANEL}" stroke="{PANEL_EDGE}"/>')
    svg.text(x + 14, y + 22, title, 14, weight="bold")
    if sub:
        svg.para(x + 14, y + 41, sub, sub_width or w - 28, 12, DIM)


def callout(svg, at, to, rows, anchor="start", size=12, fill=TEXT):
    """A labelled leader from the point `at` to text whose first baseline is at `to`."""
    if isinstance(rows, str):
        rows = [rows]
    ax, ay = at
    tx, ty = to
    w = max(text_width(r, size) for r in rows)
    ex = tx - 4 if anchor == "start" else (tx + 4 if anchor == "end" else tx)
    ey = ty - size * 0.35
    if anchor == "middle":
        ey = ty - size if ay < ty else ty + size * 0.3 * len(rows)
    svg.add(f'<line x1="{num(ax, 1)}" y1="{num(ay, 1)}" x2="{num(ex, 1)}" y2="{num(ey, 1)}" '
            f'stroke="{LEADER}" stroke-width="1"/>')
    svg.add(f'<circle cx="{num(ax, 1)}" cy="{num(ay, 1)}" r="2.2" fill="{LEADER}"/>')
    svg.lines(tx, ty, rows, size, fill, anchor=anchor)
    return w


def header(svg, title, lines_):
    svg.text(24, 36, title, 22, weight="bold")
    y = 60
    for row in lines_:
        y = svg.para(24, y, row, svg.w - 48, 13, DIM, lead=18)
    return y
