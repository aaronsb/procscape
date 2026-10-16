"""ADR-316's concept sheet: the dark sky behind the landscape with its band at the horizon, where
the band stands for an eye below and above the horizon, and the three modes side by side."""

import math

from .values import (
    BACKGROUND, DIM, GLOW_DOWN, GLOW_UP, GRID, LEADER, SKY_BAND, SKY_LOW, SKY_ZENITH, TEXT,
)
from .colour import hexs, rgb, to_linear, to_srgb
from .svg import Svg, callout, frame, header, num
from .solids import Elev, STEEL, deck, horizon
from .kit import landscape
from .family import note

# Each mode's colours: overhead, just above the glow, the band's peak, below the band. Dark is the
# viewer's (values.py); twilight and light are ADR-316's definitions, not built yet.
DARK = (SKY_ZENITH, SKY_LOW, SKY_BAND, BACKGROUND)
TWILIGHT = ("#121640", "#4a2a5e", "#f08a4b", "#160d16")
LIGHT = ("#0b5bd3", "#4a9cf0", "#e6f4ff", "#d9c29b")
F = 0  # the highest floor, for the horizon's and the deck's heights


def lerp(a, b, t):
    return hexs([to_srgb(to_linear(x) + (to_linear(y) - to_linear(x)) * t) for x, y in zip(rgb(a), rgb(b))])


def sky_at(colours, off, band_at=0.0):
    """The sky's colour `off` radians above the band's centre, as sky.wesl draws it."""
    zenith, low, band, ground = colours
    if off >= 0:
        up = min(1.0, off / max(math.pi / 2 - band_at, 1e-3))
        base = lerp(low, zenith, up * up * (3 - 2 * up))
        return lerp(base, band, math.exp(-off / GLOW_UP))
    return lerp(ground, band, math.exp(off / GLOW_DOWN))


def gradient(svg, colours, top, bottom):
    """A vertical gradient from `top` to `bottom` angles (radians off the band) as a defs id."""
    key = f"sky-{colours[2][1:]}-{num(top, 3)}-{num(bottom, 3)}".replace(".", "_").replace("-", "_")
    if key not in svg.defs:
        n = 96
        stops = []
        for i in range(n + 1):
            k = i / n
            off = top + (bottom - top) * k
            stops.append(f'<stop offset="{num(k, 4)}" stop-color="{sky_at(colours, off)}"/>')
        svg.defs[key] = (f'<linearGradient id="{key}" x1="0" y1="0" x2="0" y2="1">'
                         + "".join(stops) + "</linearGradient>")
    return key


def sky_window(svg, x, y, w, h, band_y, colours, rad_per_px):
    """A window of sky from sheet y to y + h, the band's centre at sheet `band_y`."""
    top, bottom = (band_y - y) * rad_per_px, (band_y - y - h) * rad_per_px
    gid = gradient(svg, colours, top, bottom)
    svg.add(f'<rect x="{num(x)}" y="{num(y)}" width="{num(w)}" height="{num(h)}" fill="url(#{gid})"/>')


class Pinhole:
    """A level view from an eye `eye` high: lateral x, height y and depth d onto the sheet."""

    def __init__(self, svg, cx, cy, f, eye):
        self.svg, self.cx, self.cy, self.f, self.eye = svg, cx, cy, f, eye

    def p(self, x, y, d):
        return self.cx + self.f * x / d, self.cy - self.f * (y - self.eye) / d

    def elev(self, d):
        """The side elevation of the plane at depth `d`, to draw a tower standing there."""
        return Elev(self.svg, self.cx, self.cy + self.f * self.eye / d, self.f / d)

    def line(self, a, b, stroke, sw=1.0, extra=""):
        (x1, y1), (x2, y2) = self.p(*a), self.p(*b)
        self.svg.add(f'<line x1="{num(x1, 1)}" y1="{num(y1, 1)}" x2="{num(x2, 1)}" y2="{num(y2, 1)}" '
                     f'stroke="{stroke}" stroke-width="{num(sw)}"{extra}/>')

    def poly(self, pts, fill, extra=""):
        q = " ".join(f"{num(a, 1)},{num(b, 1)}" for a, b in (self.p(*pt) for pt in pts))
        self.svg.add(f'<polygon points="{q}" fill="{fill}"{extra}/>')

    def band_y(self, horizon_y, centre_d, half_diagonal):
        """Where sky.wesl centres the band for this eye: the horizon's plane at the wall."""
        return self.cy - self.f * (horizon_y - self.eye) / (centre_d + half_diagonal)


# The overview's landscape: a ground of four floors (F = 3), the floor's extent in lateral x and
# depth, and where each tower stands (its landscape() index, lateral x, depth, floor).
F_VIEW = 3
FLOOR_X, FLOOR_D = (-120.0, 120.0), (25.0, 265.0)
STANDS = [(i % 6, -75.0 + 9.6 * (i % 3), 120.0, fl) for fl in range(4) for i in range(fl, fl + 3)] + [
    (0, 20.0, 180.0, 0), (1, 29.6, 180.0, 0), (2, 39.2, 180.0, 0), (5, 48.8, 180.0, 0),
    (3, 75.0, 95.0, 0), (4, 84.6, 95.0, 0)]
# The stacked block's slabs: lateral extent and depth.
BLOCK = ((-80.0, -51.0), 120.0)
# The cloud: its depth, and its lateral extent.
CLOUD = (230.0, (10.0, 75.0))


def view(svg, wx, wy, ww, wh, colours, k):
    """The landscape under the sky `colours` in a window, at `k` times the overview's size; the
    pinhole, the band's sheet y, and the horizon's and deck's heights."""
    v = Pinhole(svg, wx + ww / 2, wy + 215 * k, 380.0 * k, 48.0)
    h, d = horizon(F_VIEW), deck(F_VIEW)
    (x0, x1), (n, far) = FLOOR_X, FLOOR_D
    centre = (n + far) / 2
    half = math.hypot((x1 - x0) / 2, (far - n) / 2)
    band_y = v.band_y(h, centre, half)
    svg.clip(wx, wy, ww, wh)
    sky_window(svg, wx, wy, ww, wh, band_y, colours, 1 / v.f)
    v.poly([(x0, 0, n), (x1, 0, n), (x1, 0, far), (x0, 0, far)], "#07131a")
    for i in range(0, 11):
        gx = x0 + (x1 - x0) * i / 10
        v.line((gx, 0, n), (gx, 0, far), GRID, 0.6)
    for i in range(0, 11):
        gd = n + (far - n) * i / 10
        v.line((x0, 0, gd), (x1, 0, gd), GRID, 0.6)
    # The horizon's outline over the floor's extent.
    for a, b in (((x0, h, far), (x1, h, far)), ((x0, h, n), (x0, h, far)), ((x1, h, n), (x1, h, far))):
        v.line(a, b, GRID, 1.3)
    # A cloud on the deck: a strip of grid squares seen nearly edge on, endpoints along it.
    cd, cl = CLOUD
    v.poly([(cl[0], d, cd), (cl[1], d, cd), (cl[1], d, cd + 14.4), (cl[0], d, cd + 14.4)], STEEL,
           ' fill-opacity="0.12"')
    v.line((cl[0], d, cd), (cl[1], d, cd), STEEL, 1.3)
    v.line((cl[0], d, cd + 14.4), (cl[1], d, cd + 14.4), STEEL, 1.0)
    for i in range(1, 5):
        px, py = v.p(cl[0] + (cl[1] - cl[0]) * i / 5, d, cd + 7.2)
        svg.add(f'<circle cx="{num(px, 1)}" cy="{num(py, 1)}" r="{num(2.2 * k)}" fill="{STEEL}"/>')
    towers = landscape()
    (b0, b1), bd = BLOCK
    for i, lx, depth, fl in sorted(STANDS, key=lambda s: (-s[2], s[3])):
        e = v.elev(depth)
        base = fl * 18.0
        if fl and depth == bd and lx == b0 + 5.0:
            e.rect(b0, base - 0.3, b1, base, "#2a4656", extra=' fill-opacity="0.85"')
        e.tower(towers[i], lx, floor=base)
    # A riser from a ground tower to its collar on the horizon.
    rx, rd = 53.6, 180.0
    v.line((rx, 0, rd), (rx, h, rd), STEEL, 1.5)
    (ca, cb), (cc, _) = v.p(rx - 0.9, h, rd), v.p(rx + 0.9, h, rd)
    svg.add(f'<rect x="{num(ca - 2 * k, 1)}" y="{num(cb - 2 * k, 1)}" width="{num(cc - ca + 4 * k, 1)}" '
            f'height="{num(4 * k)}" fill="{STEEL}"/>')
    svg.unclip()
    svg.add(f'<rect x="{wx}" y="{wy}" width="{ww}" height="{wh}" fill="none" stroke="{GRID}"/>')
    return v, band_y, (x1, h, far), (CLOUD[1][1], d, CLOUD[0])


def overview(svg, y):
    """The dark sky behind a stretch of the landscape, from an eye a little below its tallest towers."""
    wx, wy, ww, wh = 40, y + 56, 900, 400
    v, band_y, outline_end, cloud_end = view(svg, wx, wy, ww, wh, DARK, 1.0)
    px, py = v.p(*outline_end)
    svg.text(px + 6, py + 4, "the horizon's outline", 11, DIM)
    px, py = v.p(*cloud_end)
    svg.text(px + 8, py + 4, "a cloud on the deck", 11, DIM)
    callout(svg, (wx + 560, wy + 24), (980, y + 96),
            ["overhead: near-black, #010306, darker",
             "than today's background, deepening",
             "upward from the glow"])
    callout(svg, (wx + 860, band_y), (980, y + 170),
            ["the lit band, #0c212c at its peak: its centre",
             "where the held horizon's plane meets the",
             "floor's far reach. It moves with the horizon",
             "(ADR-304); the horizon's outline in grid",
             "colour stays brighter than it, so it reads on it"])
    callout(svg, v.p(-55.0, 66.0, 120.0), (980, y + 270),
            ["the skyline, the steel riser and its collar",
             "read against the band: steel and every",
             "category colour keep 4.5:1 on its peak"])
    callout(svg, (wx + 880, wy + 250), (980, y + 350),
            ["below the band: today's background, #03090e,",
             "so a view that sees no sky looks as it did"])
    note(svg, 980, y + 420,
         ["Drawn at infinite depth, behind everything: it hides,",
          "shades and catches no pick, and casts no shadow."], 12, DIM)


def where(svg, y):
    """A section through an eye below the horizon and one above it."""
    s = 1.6
    e = Elev(svg, 250, y + 250, s)
    h = horizon(F)
    floor_x = (30.0, 230.0)
    wall = 400.0
    e.line((floor_x[0], 0.0), (floor_x[1], 0.0), GRID, 2.0)
    e.text((floor_x[0] + floor_x[1]) / 2, 0.0, "the floor", 11, DIM, dy=16)
    e.line((floor_x[0], h), (floor_x[1], h), GRID, 1.2)
    e.text((floor_x[0] + floor_x[1]) / 2, h, "the horizon's plane", 11, DIM, dy=-6)
    e.line((floor_x[1], h), (wall, h), GRID, 1.0, ' stroke-dasharray="4 4"')
    e.line((wall, -6), (wall, 125), LEADER, 1.0, ' stroke-dasharray="3 4"')
    e.text(wall, 128, "the floor's far reach", 11, DIM, dy=-4)
    px, py = e.p(wall, h)
    svg.add(f'<circle cx="{num(px, 1)}" cy="{num(py, 1)}" r="4" fill="{SKY_BAND}" stroke="{STEEL}"/>')
    svg.text(px, py + 22, "the band's centre", 11, TEXT, anchor="middle")
    for ex, ey, name in ((0.0, 18.0, "an eye below the horizon"), (0.0, 110.0, "an eye above it")):
        a, b = e.p(ex, ey)
        svg.add(f'<circle cx="{num(a, 1)}" cy="{num(b, 1)}" r="3.5" fill="{TEXT}"/>')
        svg.text(a - 8, b + 4, name, 11, DIM, anchor="end")
        e.line((ex, ey), (wall, h), STEEL, 1.0)
        e.line((ex, ey), (wall, ey), LEADER, 0.8, ' stroke-dasharray="2 4"')
    callout(svg, e.p(230, 30), (980, y + 92),
            ["The band stands where the horizon's plane meets a wall at",
             "the eye's distance to the floor's centre plus the floor's",
             "half-diagonal: beyond every tower, seen from any eye."])
    callout(svg, e.p(330, 70), (980, y + 170),
            ["From below the horizon it lies above eye level, from",
             "above it lies below, and seen from afar it nears eye",
             "level, as a horizon does. It follows the eye, the held",
             "horizon and the floor; it holds still as the camera",
             "turns in place."])


def modes(svg, y):
    """The three modes side by side, with the same landscape in each."""
    entries = ((DARK, "dark", "the default; built"),
               (TWILIGHT, "twilight", "the blend, a sunset; defined, built later"),
               (LIGHT, "light", "an oppressively bright Arizona blue; defined, built later"))
    for i, (colours, name, sub) in enumerate(entries):
        x, wy, ww, wh = 40 + i * 460, y + 56, 430, 192
        view(svg, x, wy, ww, wh, colours, 0.48)
        svg.text(x, wy + wh + 22, name, 13, TEXT, weight="bold")
        svg.text(x + 70, wy + wh + 22, sub, 12, DIM)
    note(svg, 40, y + 292,
         ["A mode changes the sky alone; the floor, the towers and every colour that means something keep their "
          "palette.",
          "The reader's choice, view.sky in viewer.toml (ADR-310), wins; until the viewer can read the desktop's "
          "preference, no choice means dark."], 12, DIM)


def sheet_sky():
    svg = Svg(1440, 84 + 470 + 12 + 300 + 12 + 340 + 16)
    header(svg, "ADR-316 concept sheet: the sky behind the landscape, lit along the horizon",
           ["The scene stands under a sky drawn at infinite depth: near-black overhead, a faint lit band where the "
            "held horizon meets the distance, and today's background below it. Twilight and light are defined beside "
            "it; the reader chooses, and no choice means dark."])
    y = 84
    frame(svg, 16, y, 1408, 470, "Dark, the default",
          "Seen level from an eye a little below the tallest towers of a ground of four floors, in perspective.")
    overview(svg, y)
    y += 482
    frame(svg, 16, y, 1408, 300, "Where the band stands",
          "A section through the floor, the horizon's plane and two eyes; heights to scale, distances compressed.")
    where(svg, y)
    y += 312
    frame(svg, 16, y, 1408, 340, "Three modes, one landscape")
    modes(svg, y)
    return svg
