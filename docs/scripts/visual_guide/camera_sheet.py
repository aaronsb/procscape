"""ADR-312's concept sheet: a bus-follow from above and from the side, the eye riding behind and
above the strand, the look blend, orienting padding, the landing, and move to camera.

The plan and side views run the record's rules (camera_follow.py) under a fixed step, so the
eye's trail, the padding and the numbers quoted are the rules' own."""

import math
from .values import CAT, DIM, FLOOR_HEIGHT, GRID, LEADER, LIFT, PANEL_EDGE, SELECTION, STUB, TEXT, TOP_LIGHT
from .colour import bus_colour, bus_ink, lit
from .svg import Svg, View, frame, header, num
from .model import Tower, at, hump, port_in, round_corners, sample_map, scene, via_trays
from .draw import band, draw_tower
from .kit import REF
from . import camera_follow as cf
from .walk_sheet import walk_panel

EYE = "#f0f0f0"
AHEAD_RAY = "#8be9fd"
GOAL_RAY = "#ffb020"
PAD = "#ff7a7a"
RAIL = "#c792ea"


def towers():
    return scene([Tower(*at(1, 0), "network", sample_map(5, 10), "sshd"),
                  Tower(*at(0, 1), "shell & dev", sample_map(11, 5), "bash")], REF)


def route(a, b):
    """The drawn centreline: the routed corners with a hop over a crossing on the first run along
    z, each level turn rounded as the sweep rounds it."""
    legs = [(a.x + 4.8, 0), (a.x + 4.8, 6.5), (b.x - 4.8, 6.5), (b.x - 4.8, b.z)]
    return round_corners(hump(via_trays(a, b, legs), 3.25, 0.3))


def centre(t, ground=0.0):
    return (t.x, ground + t.top / 2, t.z)


def ray_dir(yaw, pitch=0.0):
    return (-math.sin(yaw) * math.cos(pitch), math.sin(pitch), -math.cos(yaw) * math.cos(pitch))


class Plan:
    """A top-down view: x to the right, z down the sheet."""

    def __init__(self, svg, ox, oy, s):
        self.svg, self.ox, self.oy, self.s = svg, ox, oy, s

    def p(self, x, z):
        return self.ox + x * self.s, self.oy + z * self.s

    def line(self, a, b, stroke, sw=1.0, extra=""):
        (x1, y1), (x2, y2) = self.p(*a), self.p(*b)
        self.svg.add(f'<line x1="{num(x1, 1)}" y1="{num(y1, 1)}" x2="{num(x2, 1)}" y2="{num(y2, 1)}" '
                     f'stroke="{stroke}" stroke-width="{num(sw)}"{extra}/>')

    def polyline(self, pts, stroke, sw=1.0, extra=""):
        d = " ".join(f"{num(x, 1)},{num(y, 1)}" for x, y in (self.p(*q) for q in pts))
        self.svg.add(f'<polyline points="{d}" fill="none" stroke="{stroke}" stroke-width="{num(sw)}" '
                     f'stroke-linejoin="round" stroke-linecap="round"{extra}/>')

    def floor(self, x0, z0, x1, z1, step=4.8):
        (a, b), (c, d) = self.p(x0, z0), self.p(x1, z1)
        self.svg.add(f'<rect x="{num(a, 1)}" y="{num(b, 1)}" width="{num(c - a, 1)}" height="{num(d - b, 1)}" '
                     f'fill="#08151d"/>')
        k = math.ceil(x0 / step)
        while k * step <= x1:
            self.line((k * step, z0), (k * step, z1), GRID, 0.6)
            k += 1
        k = math.ceil(z0 / step)
        while k * step <= z1:
            self.line((x0, k * step), (x1, k * step), GRID, 0.6)
            k += 1

    def tower(self, t):
        h = t.box_width / 2
        (a, b), (c, d) = self.p(t.x - h, t.z - h), self.p(t.x + h, t.z + h)
        colour = CAT[t.category]
        self.svg.add(f'<rect x="{num(a, 1)}" y="{num(b, 1)}" width="{num(c - a, 1)}" height="{num(d - b, 1)}" '
                     f'fill="{lit(colour, TOP_LIGHT * 0.7)}" stroke="{lit(colour, 0.45)}" stroke-width="1.2"/>')
        x, y = self.p(t.x, t.z - h - 0.5)
        self.svg.text(x, y, t.label, 12, colour, anchor="middle")

    def camera(self, eye, yaw, colour=EYE, size=14):
        """A camera seen from above: a wedge opening along its view."""
        x, y = self.p(eye[0], eye[2])
        d = ray_dir(yaw)
        pts = [(x, y)]
        for k in (-0.42, 0.42):
            c, s_ = math.cos(k), math.sin(k)
            dx, dz = d[0] * c - d[2] * s_, d[0] * s_ + d[2] * c
            pts.append((x + dx * size, y + dz * size))
        self.svg.add(f'<polygon points="{" ".join(f"{num(a, 1)},{num(b, 1)}" for a, b in pts)}" '
                     f'fill="{colour}" fill-opacity="0.35" stroke="{colour}" stroke-width="1"/>')
        self.svg.add(f'<circle cx="{num(x, 1)}" cy="{num(y, 1)}" r="2.4" fill="{colour}"/>')


def plot(svg, x, y, w, h, title, xs, fn, xlabel, ylabel, marks=(), xticks=(), yticks=()):
    """A small curve on axes: `fn` over `xs` (lo, hi), y from 0 to 1."""
    svg.text(x, y - 8, title, 12, TEXT, weight="bold")
    svg.add(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="#08151d" stroke="{PANEL_EDGE}"/>')
    lo, hi = xs
    pts = []
    for k in range(121):
        u = lo + (hi - lo) * k / 120
        pts.append((x + w * k / 120, y + h - h * fn(u)))
    svg.add(f'<polyline points="{" ".join(f"{num(a, 1)},{num(b, 1)}" for a, b in pts)}" fill="none" '
            f'stroke="{SELECTION}" stroke-width="2"/>')
    for u, label in xticks:
        px = x + w * (u - lo) / (hi - lo)
        svg.add(f'<line x1="{num(px, 1)}" y1="{y + h}" x2="{num(px, 1)}" y2="{y + h + 4}" stroke="{DIM}"/>')
        svg.text(px, y + h + 16, label, 10, DIM, anchor="middle")
    for v, label in yticks:
        py = y + h - h * v
        svg.text(x - 6, py + 4, label, 10, DIM, anchor="end")
    for u, label in marks:
        px = x + w * (u - lo) / (hi - lo)
        svg.add(f'<line x1="{num(px, 1)}" y1="{y}" x2="{num(px, 1)}" y2="{y + h}" stroke="{LEADER}" '
                f'stroke-dasharray="3 3"/>')
        svg.text(px + 4, y + 12, label, 10, DIM)
    svg.text(x + w / 2, y + h + 32, xlabel, 11, DIM, anchor="middle")
    svg.text(x, y + h + 46, ylabel, 11, DIM)


def rays(pl, path, s, goal, eye):
    """The two directions the look blends, and the blend, from the desired eye at progress `s`."""
    want_eye, yaw, _, ahead = cf.desired(path, s, goal)
    pl.line((eye[0], eye[2]), (ahead[0], ahead[2]), AHEAD_RAY, 1.2, ' stroke-dasharray="4 3"')
    pl.line((eye[0], eye[2]), (goal[0], goal[2]), GOAL_RAY, 1.2, ' stroke-dasharray="4 3"')
    d = ray_dir(yaw)
    pl.line((eye[0], eye[2]), (eye[0] + d[0] * 9, eye[2] + d[2] * 9), SELECTION, 2)
    pt = path.at(s)
    x, y = pl.p(pt[0], pt[2])
    pl.svg.add(f'<circle cx="{num(x, 1)}" cy="{num(y, 1)}" r="3.5" fill="{SELECTION}"/>')


def plan_panel(svg, y0):
    frame(svg, 16, y0, 1408, 620, "From above: following a pipe from sshd to bash, toward its destination",
          f"The eye rides {cf.BEHIND:g} behind the progress point along the bus's plan, so it trails round "
          f"corners; it looks along a blend of a point {cf.AHEAD:g} ahead (blue) and the destination's centre "
          f"(amber). Simulated under a fixed 1/60 s step at {cf.FOLLOW_SPEED:g} units/s.", sub_width=1380)
    a, b = towers()
    pts = route(a, b)
    rail = cf.rail(pts)
    path = cf.Path(rail)
    goal = centre(b)
    frames = cf.simulate(path, goal, s0=4.0)
    pl = Plan(svg, 480, y0 + 192, 22)
    pl.floor(-8.5, -4.0, 17.5, 17.5)
    pl.polyline([(q[0], q[2]) for q in pts], bus_colour("network"), 0.3 * pl.s)
    pl.polyline([(q[0], q[2]) for q in pts], bus_ink(bus_colour("network")), 1, ' stroke-dasharray="2 6"')
    pl.polyline([(q[0], q[2]) for q in rail], RAIL, 1.6)
    for t in (a, b):
        pl.tower(t)
    pl.polyline([(f[2][0], f[2][2]) for f in frames], EYE, 1.4, ' stroke-opacity="0.7"')
    for f in frames[::18]:
        pl.camera(f[2], f[3])
    for s in (14.0, 31.0):
        f = min(frames, key=lambda q: abs(q[1] - s))
        rays(pl, path, f[1], goal, f[2])
    x, y = pl.p(*[pts[0][k] for k in (0, 2)])
    svg.text(x + 6, y - 20, "origin: the writer", 11, DIM)
    x, y = pl.p(b.x, b.z + b.box_width / 2 + 1.3)
    svg.text(x, y, "destination: the reader", 11, DIM, anchor="middle")
    worst = max(abs(math.degrees(cf.wrap(f[4] - f[3]))) for f in frames)
    lines = [
        ("eye trail and the camera every 0.3 s", EYE),
        ("look toward a point 6 ahead", AHEAD_RAY),
        ("look toward the destination's centre", GOAL_RAY),
        ("the blend the camera looks along", SELECTION),
        ("the camera rail beside the strand", RAIL),
    ]
    for i, (s_, c) in enumerate(lines):
        yy = y0 + 420 + i * 20
        svg.add(f'<line x1="40" y1="{yy - 4}" x2="70" y2="{yy - 4}" stroke="{c}" stroke-width="2"/>')
        svg.text(78, yy, s_, 11, DIM)
    dev = max(cf.to_polyline(q, pts) for q in rail)
    eye_drawn = cf.turning([f[2] for f in cf.simulate(cf.Path(pts), goal, s0=4.0)], 0.25)
    eye_rail = cf.turning([f[2] for f in frames], 0.25)
    svg.para(40, y0 + 530, f"Rail: the drawn centreline's points thinned to {cf.RAIL_SPACING:g} apart, a "
             f"centripetal Catmull-Rom through them, at most {dev:.2f} off the centreline (bound {cf.RAIL_SLACK:g}). "
             f"The eye's path turns at most {eye_rail:.2f} rad per unit, against {eye_drawn:.2f} riding the drawn "
             f"line. Corners need no padding at this speed: the yaw error stays under {round(worst)}°.",
             400, 11, DIM)
    plot(svg, 1020, y0 + 120, 360, 150, "Look weight toward the destination",
         (40.0, 0.0), cf.look_weight, "path left to run (units)", "weight: 0 = along the bus, 1 = at the destination",
         marks=((cf.NEAR_RUN, "two cells"),), xticks=((40, "40"), (24, "24"), (12, "12"), (0, "0")),
         yticks=((1 / 3, "⅓"), (1, "1")))
    plot(svg, 1020, y0 + 360, 360, 150, "Padding: the clock's target rate f",
         (0.0, 180.0), lambda d: cf.padding(math.radians(d)), "yaw error, the short way round (degrees)",
         f"falls to f at once; rises from 0 to 1 over {cf.RESUME:g} s, turn capped at 120°/s",
         marks=((45, "45°"), (90, "90°: behind")), xticks=((0, "0"), (45, "45"), (90, "90"), (180, "180")),
         yticks=((0, "0"), (1, "1")))


def side_panel(svg, y0):
    frame(svg, 16, y0, 1408, 470, "From the side: the eye rides 2 above the mean height of the last 4 of path",
          "The mean smooths a hump and a flight-level step away, makes a ramp gentler and a riser a crane shot: "
          "the eye waits behind the riser's foot and rises with it, its look pitch held between −1.0 and +0.6 rad.",
          sub_width=1380)
    up = FLOOR_HEIGHT
    port = 3.68
    pts = [(2.1, port, 0), (2.1 + STUB, port, 0), (2.5, LIFT, 0), (8.0, LIFT, 0), (8.3, 0.55, 0), (9.0, 0.55, 0),
           (9.3, LIFT, 0), (14.0, LIFT, 0), (14.0 + 4 / math.tan(math.radians(30)), 4 + LIFT, 0), (27.0, 4 + LIFT, 0),
           (27.0, up + LIFT, 0), (32.6, up + LIFT, 0), (32.6, up + port, 0), (33.0, up + port, 0)]
    rail = cf.rail(pts)
    path = cf.Path(rail)
    goal = (35.1, up + 2.3, 0)
    frames = cf.simulate(path, goal, s0=2.0)
    s = 17
    ox, oy = 100, y0 + 440

    def p(u, h):
        return ox + u * s, oy - h * s

    def pl(points, stroke, sw, extra=""):
        svg.add(f'<polyline points="{" ".join(f"{num(x, 1)},{num(y, 1)}" for x, y in (p(*q) for q in points))}" '
                f'fill="none" stroke="{stroke}" stroke-width="{num(sw)}" stroke-linejoin="round"{extra}/>')

    pl([(-3, 0), (30, 0)], GRID, 2)
    pl([(24, up), (40, up)], GRID, 2)
    svg.text(*p(30.5, up - 1.4), "upper floor, 18 up", 10, DIM, anchor="middle")
    for u, h, cat in ((0.0, 0.0, "network"), (35.1, up, "shell & dev")):
        (x0, y1), (x1, y2) = p(u - 2.1, h), p(u + 2.1, h + 4.6)
        svg.add(f'<rect x="{num(x0, 1)}" y="{num(y2, 1)}" width="{num(x1 - x0, 1)}" height="{num(y1 - y2, 1)}" '
                f'fill="{lit(CAT[cat], 0.5)}" stroke="{lit(CAT[cat], 0.3)}"/>')
    pl([(q[0], q[1]) for q in pts], bus_colour("network"), 4)
    pl([(q[0], q[1]) for q in rail], RAIL, 1.4)
    pl([(f[2][0], f[2][1]) for f in frames], EYE, 1.4, ' stroke-opacity="0.8"')
    for f in frames[::14]:
        _, _, pitch, _ = cf.desired(path, f[1], goal)
        x, y = p(f[2][0], f[2][1])
        dx, dy = math.cos(pitch), math.sin(pitch)
        svg.add(f'<line x1="{num(x, 1)}" y1="{num(y, 1)}" x2="{num(x + dx * 22, 1)}" y2="{num(y - dy * 22, 1)}" '
                f'stroke="{SELECTION}" stroke-width="1.3"/>')
        svg.add(f'<circle cx="{num(x, 1)}" cy="{num(y, 1)}" r="2.2" fill="{EYE}"/>')
    for u, h, label in ((8.6, 0.6, "hump"), (17.5, 2.6, "ramp at 30° (#73)"), (27.3, 11, "riser"),
                        (4, 2.6, "eye")):
        x, y = p(u, h)
        svg.text(x + 6, y - 6, label, 11, DIM)
    svg.para(820, y0 + 120, "Progress is measured along the rail (violet) in three dimensions, so a climb takes "
             "as long as its height at the follow speed. The rail rounds the hump and the riser's corners within "
             f"{cf.RAIL_SLACK:g} of the band. The eye's plan position barely moves on a riser, so it waits behind "
             "the foot while its height follows the mean.", 560, 12, DIM)


def reverse_panel(svg, y0):
    frame(svg, 16, y0, 700, 450, "Padding: a follow turned round half way",
          "Follow to origin pressed while following to destination: the view the camera needs is behind it. "
          "Progress holds while the camera swings round at 120°/s, then accelerates as the swing finishes.",
          sub_width=670)
    a, b = towers()
    pts = route(a, b)
    rail = cf.rail(pts)
    fwd = cf.Path(rail)
    frames = cf.simulate(fwd, centre(b), s0=4.0)
    mid = next(f for f in frames if f[1] >= 20)
    back = cf.Path(list(reversed(rail)))
    rev = cf.simulate(back, centre(a), s0=back.total - mid[1], start=(mid[2], mid[6][0], mid[3], mid[6][1]),
                      until=1.6)
    pl = Plan(svg, 72, y0 + 160, 18)
    pl.floor(-2.0, -3.5, 19.0, 10.0)
    pl.polyline([(q[0], q[2]) for q in pts if q[0] > -2.0 and q[2] < 10.0], bus_colour("network"), 0.3 * pl.s)
    pl.tower(a)
    held = [f for f in rev if f[5] == 0]
    after = [f for f in rev if f[5] > 0]
    for f in held[::5]:
        pl.camera(f[2], f[3], PAD, 24)
    for f in after[::10]:
        pl.camera(f[2], f[3], PAD if f[5] < 1 else EYE, 16)
    pt = back.at(held[0][1]) if held else back.at(rev[0][1])
    x, y = pl.p(pt[0], pt[2])
    svg.add(f'<circle cx="{num(x, 1)}" cy="{num(y, 1)}" r="4" fill="{SELECTION}"/>')
    svg.text(x, y + 22, "progress point, held", 11, DIM, anchor="middle")
    timeline(svg, 470, y0 + 120, 220, 200, rev)
    hold = held[-1][0] + cf.STEP if held else 0.0
    full = next(f[0] for f in rev if f[0] > hold and f[5] >= 1.0)
    turned = next((f[0] for f in rev if f[0] > hold and abs(cf.wrap(f[4] - f[3])) < math.radians(5)), rev[-1][0])
    svg.para(40, y0 + 384, f"Progress holds {hold:.1f} s while the yaw swings "
             f"{round(abs(math.degrees(cf.wrap(rev[0][4] - rev[0][3]))))}° the short way round (red cameras, the "
             f"large ones every 0.08 s of the hold). Once the error is back under 90° the follow resumes and "
             f"accelerates, reaching full speed at {full:.1f} s, while the swing finishes at {turned:.1f} s: "
             f"turn and travel overlap.", 650, 12, DIM)


def timeline(svg, x, y, w, h, frames):
    """The yaw error and the clock's rate against time, for the reversed follow."""
    t1 = frames[-1][0]
    svg.text(x, y - 8, "Over time", 12, TEXT, weight="bold")
    svg.add(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="#08151d" stroke="{PANEL_EDGE}"/>')
    for deg in (45, 90):
        py = y + h - h * deg / 180
        svg.add(f'<line x1="{x}" y1="{num(py, 1)}" x2="{x + w}" y2="{num(py, 1)}" stroke="{LEADER}" '
                f'stroke-dasharray="3 3"/>')
        svg.text(x + w + 4, py + 4, f"{deg}°", 10, DIM)
    err = [(x + w * f[0] / t1, y + h - h * abs(math.degrees(cf.wrap(f[4] - f[3]))) / 180) for f in frames]
    rate = [(x + w * f[0] / t1, y + h - h * f[5]) for f in frames]
    for pts, colour in ((err, GOAL_RAY), (rate, SELECTION)):
        svg.add(f'<polyline points="{" ".join(f"{num(a, 1)},{num(b, 1)}" for a, b in pts)}" fill="none" '
                f'stroke="{colour}" stroke-width="2"/>')
    svg.text(x, y + h + 16, "0 s", 10, DIM)
    svg.text(x + w, y + h + 16, f"{t1:.1f} s", 10, DIM, anchor="end")
    for i, (label, colour) in enumerate((("yaw error (0 to 180°)", GOAL_RAY), ("clock rate (0 to 1)", SELECTION))):
        svg.add(f'<line x1="{x}" y1="{y + h + 30 + i * 16}" x2="{x + 20}" y2="{y + h + 30 + i * 16}" '
                f'stroke="{colour}" stroke-width="2"/>')
        svg.text(x + 26, y + h + 34 + i * 16, label, 10, DIM)


def iso_camera(v, eye, target, colour=EYE):
    x, y = v.p(*eye)
    tx, ty = v.p(*target)
    d = math.hypot(tx - x, ty - y) or 1.0
    ux, uy = (tx - x) / d, (ty - y) / d
    pts = [(x, y)]
    for k in (-0.45, 0.45):
        c, s_ = math.cos(k), math.sin(k)
        pts.append((x + (ux * c - uy * s_) * 16, y + (ux * s_ + uy * c) * 16))
    v.svg.add(f'<polygon points="{" ".join(f"{num(a, 1)},{num(b, 1)}" for a, b in pts)}" fill="{colour}" '
              f'fill-opacity="0.35" stroke="{colour}"/>')
    v.svg.add(f'<circle cx="{num(x, 1)}" cy="{num(y, 1)}" r="2.6" fill="{colour}"/>')


def landing_panel(svg, y0):
    frame(svg, 724, y0, 700, 450, "Landing: the follow ends gazing at the destination",
          "At the end the look is wholly on the destination. A FlyTo takes the camera to the framing a double click "
          "on it gives; a Hold lasts until it settles; then the orbit turns about its centre. By default the selection "
          "stays; with select on arrival on, the destination is selected.",
          sub_width=670)
    _, b = towers()
    b.x, b.z = 0.0, 0.0
    v = View(svg, 1090, y0 + 335, 16)
    v.floor(-16, -5, 5, 5, 2.4)
    band(v, [(-16, LIFT, 0.0), *port_in(b)], bus_colour("network"), "diagonal", rounded=False)
    draw_tower(v, b)
    c = centre(b)
    r = math.sqrt(b.box_width ** 2 * 2 + b.top ** 2) / 2
    dist = cf.framing_distance(r)
    pitch = 0.3
    end_eye = (-b.half - STUB - cf.BEHIND, LIFT + cf.ABOVE, 0.0)
    land = (c[0] - dist * math.cos(pitch), c[1] + dist * math.sin(pitch), 0.0)
    arc = [tuple(e + (l - e) * t + (0, 2.0 * math.sin(math.pi * t), 0)[k] for k, (e, l) in enumerate(zip(end_eye, land)))
           for t in (i / 12 for i in range(13))]
    v.polyline(arc, EYE, 1.2, ' stroke-dasharray="5 4"')
    cx, cy = v.p(*c)
    v.svg.add(f'<circle cx="{num(cx, 1)}" cy="{num(cy, 1)}" r="{num(r * v.s, 1)}" fill="none" stroke="{LEADER}" '
              f'stroke-dasharray="3 3"/>')
    for eye, label, dx, dy in ((end_eye, "follow's end", -10, 30), (land, "framing: Hold, then orbit", 0, -14)):
        v.line(eye, c, SELECTION, 1.2)
        iso_camera(v, eye, c)
        x, y = v.p(*eye)
        svg.text(x + dx, y + dy, label, 11, DIM, anchor="end" if dx else "middle")
    svg.para(750, y0 + 400, f"The framing puts the tower's bounding sphere (dashed) across 60% of the view: "
             f"{dist:.1f} away at a pitch of 0.3 rad, from the side the camera arrived on.", 640, 12, DIM)


def box(svg, x, y, w, h, title, rows, edge=PANEL_EDGE):
    svg.add(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="6" fill="#0b1c26" stroke="{edge}" stroke-width="1.4"/>')
    svg.text(x + w / 2, y + 22, title, 13, TEXT, weight="bold", anchor="middle")
    svg.lines(x + w / 2, y + 42, rows, 11, DIM, anchor="middle", lead=15)


def arrow(svg, x1, y1, x2, y2, label=None, colour=LEADER):
    svg.add(f'<line x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" stroke="{colour}" stroke-width="1.6"/>')
    ang = math.atan2(y2 - y1, x2 - x1)
    pts = [(x2, y2)] + [(x2 - 9 * math.cos(ang + k), y2 - 9 * math.sin(ang + k)) for k in (0.4, -0.4)]
    svg.add(f'<polygon points="{" ".join(f"{num(a, 1)},{num(b, 1)}" for a, b in pts)}" fill="{colour}"/>')
    if label:
        svg.text((x1 + x2) / 2, (y1 + y2) / 2 - 7, label, 10, DIM, anchor="middle")


def flow_panel(svg, y0):
    frame(svg, 16, y0, 1408, 400, "The mechanism: a move names a desired pose; one pursuer moves the camera",
          "Moves are data, read their geometry afresh each frame and never write the camera. The pursuer's springs "
          "step by their exact solution, so the motion is the same at any frame rate.", sub_width=1380)
    y = y0 + 90
    box(svg, 40, y, 280, 110, "Move", ["Cut · FlyTo · Follow · Hold · Orbit", "kind and parameters", "reads geometry each frame"])
    box(svg, 400, y, 260, 110, "Desired pose", ["eye point", "yaw, look pitch, focus", "up is always +y"])
    box(svg, 740, y, 300, 110, "Pursuer", ["critically damped springs, 0.12 s", "turn capped at 120°/s",
                                           "Cut: set at once, speeds zeroed"])
    box(svg, 1120, y, 270, 110, "Camera", ["its transform", "lights stay fixed in the world", "orbit rebuilt on hand-off"])
    arrow(svg, 320, y + 55, 398, y + 55, "each frame")
    arrow(svg, 660, y + 55, 738, y + 55, "goal")
    arrow(svg, 1040, y + 55, 1118, y + 55, "eases")
    svg.add(f'<path d="M890,{y + 110} V{y + 140} H180 V{y + 112}" fill="none" stroke="{PAD}" stroke-width="1.4" '
            f'stroke-dasharray="5 4"/>')
    svg.text(535, y + 156, f"yaw error → target rate f: a path's clock falls to f at once, climbs back over {cf.RESUME:g} s", 11, PAD, anchor="middle")
    y2 = y + 190
    svg.text(40, y2, "A follow is one sequence; each move starts from where the camera is, keeping its speeds:", 12, TEXT)
    steps = [("Approach", "Cut or FlyTo, by", "the double-click setting"), ("Follow", "behind and above,", "toward the end chosen"),
             ("Landing", "FlyTo the", "destination's framing"), ("Hold", "until the camera", "settles"),
             ("Orbit (the user's)", "about the destination; selected", "only with select on arrival")]
    for i, (t, r1, r2) in enumerate(steps):
        x = 40 + i * 275
        box(svg, x, y2 + 14, 225, 80, t, [r1, r2], SELECTION if i < 4 else PANEL_EDGE)
        if i < 4:
            arrow(svg, x + 225, y2 + 54, x + 273, y2 + 54)
    svg.text(40, y2 + 120, "A drag or scroll in the scene, or Esc, stops it where it stands and returns to the orbit; "
             "F enters fly mode from there; a double click, a follow or Home replaces it.", 12, DIM)


def sheet_camera():
    svg = Svg(1440, 2652)
    y = header(svg, "ADR-312 concept sheet: camera moves, one pursuer, following a bus, and the inspection walk", [
        "Plan and side views are simulated with the record's rules under a fixed step; the towers and bus are drawn "
        "as the visual guide draws them, the camera glyphs and panels schematically."])
    plan_panel(svg, y + 8)
    side_panel(svg, y + 640)
    reverse_panel(svg, y + 1122)
    landing_panel(svg, y + 1122)
    flow_panel(svg, y + 1584)
    walk_panel(svg, y + 1996)
    return svg
