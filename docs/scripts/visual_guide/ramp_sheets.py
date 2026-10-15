"""Concept sheets for the ramp-grade routing rule (#73): one bus between towers a floor apart,
drawn under each candidate set of grades. Proposed; the viewer routes none of this yet."""

import math
from .values import (
    BAND_HEIGHT, BAND_WIDTH, CELL_X, CELL_Z, DIM, FLOOR_HEIGHT, LIFT, STUB, TEXT, TURN_RADIUS,
)
from .colour import bus_colour, lit
from .svg import Svg, View, frame, header, num
from .model import Tower, sample_map, scene
from .draw import band, draw_tower
from .kit import REF

MARK = "#ffd166"  # a bend's radius: the centre dot and the radius to the arc's middle
SLAB = "#16323f"
BEND_STEPS = 8
LONG_RUN, SHORT_RUN = 5 * CELL_X, 3 * CELL_X  # tower centres apart along x

# Each set of grades: its ramps, in degrees. 0 and 90 are always there.
SETS = {
    "today": [],
    "0/45/90": [45],
    "0/30/60/90": [30, 60],
    "30 only + axis remainder": [30],
    "0/30/45/60/90": [30, 45, 60],
}


def tower_at(x):
    return scene([Tower(x, 0.0, "network", sample_map(5, 4))], REF)[0]


def run_for(h, grade):
    return h / math.tan(math.radians(grade))


def change(xa, xb, ya, yb, grades):
    """A height change inside the free run [xa, xb], centred on it (#73): the gentlest grade
    whose ramp fits, level either side; if none fits, the steepest grade climbs what it can and
    a vertical segment finishes, the ramp split in two about it. Returns the profile's points
    and a note (grade, run, rise, middle) for each ramp."""
    h, run = abs(yb - ya), xb - xa
    sgn = 1 if yb > ya else -1
    for g in sorted(grades):
        need = run_for(h, g)
        if need <= run + 1e-9:
            x0 = xa + (run - need) / 2
            return [(xa, ya), (x0, ya), (x0 + need, yb), (xb, yb)], [(g, need, h, (x0 + need / 2, (ya + yb) / 2))]
    if not grades:
        mid = (xa + xb) / 2
        return [(xa, ya), (mid, ya), (mid, yb), (xb, yb)], []
    g = max(grades)
    half = run / 2
    rise = half * math.tan(math.radians(g))
    mid = xa + half
    notes = [(g, half, rise, (xa + half / 2, ya + sgn * rise / 2)),
             (g, half, rise, (mid + half / 2, yb - sgn * rise / 2))]
    return [(xa, ya), (mid, ya + sgn * rise), (mid, yb - sgn * rise), (xb, yb)], notes


def change_pair(xa, xb, ya, yb, g):
    """The other way to finish: one ramp, then the vertical, the two centred together on the
    run. The ramp is half the run, a free choice the rule would have to settle."""
    sgn = 1 if yb > ya else -1
    run = xb - xa
    lr = run / 2
    rise = lr * math.tan(math.radians(g))
    x0 = xa + (run - lr) / 2
    return ([(xa, ya), (x0, ya), (x0 + lr, ya + sgn * rise), (x0 + lr, yb), (xb, yb)],
            [(g, lr, rise, (x0 + lr / 2, ya + sgn * rise / 2))])


def join(*parts):
    out = []
    for part in parts:
        for p in part:
            if not out or math.dist(out[-1], p) > 1e-9:
                out.append(p)
    return out


def plane_round(prof, r=TURN_RADIUS):
    """Rounds each bend of a profile of (x, y) points with a circular arc of radius `r`, held
    smaller where the segments are short. Returns the points and each arc's (centre, middle)."""
    out, marks = [prof[0]], []
    for a, b, c in zip(prof, prof[1:], prof[2:]):
        d1 = (b[0] - a[0], b[1] - a[1])
        d2 = (c[0] - b[0], c[1] - b[1])
        l1, l2 = math.hypot(*d1), math.hypot(*d2)
        d1, d2 = (d1[0] / l1, d1[1] / l1), (d2[0] / l2, d2[1] / l2)
        cross = d1[0] * d2[1] - d1[1] * d2[0]
        theta = math.atan2(abs(cross), d1[0] * d2[0] + d1[1] * d2[1])
        if theta < 1e-6:
            out.append(b)
            continue
        half = theta / 2
        cut = min(r * math.tan(half), min(l1, l2) / 2)
        rr = cut / math.tan(half)
        p1 = (b[0] - d1[0] * cut, b[1] - d1[1] * cut)
        side = 1 if cross > 0 else -1
        centre = (p1[0] - d1[1] * rr * side, p1[1] + d1[0] * rr * side)
        a1 = math.atan2(p1[1] - centre[1], p1[0] - centre[0])
        pts = [(centre[0] + rr * math.cos(a1 + side * theta * k / BEND_STEPS),
                centre[1] + rr * math.sin(a1 + side * theta * k / BEND_STEPS)) for k in range(BEND_STEPS + 1)]
        out += pts
        marks.append((centre, pts[BEND_STEPS // 2]))
    out.append(prof[-1])
    return out, marks


def route_profile(a, b, gradeset):
    """The bus from a's +x port to b's −x port, one floor up, as (x, y) points and ramp notes:
    out a stub, a drop to the floor, the climb of a floor along the free run, a rise to the port.
    Also the free run's ends and where the climb arrives."""
    py = a.port_y
    xa, xb = a.x + a.half + STUB, b.x - b.half - STUB
    start, end = (a.x + a.half, py), (b.x - b.half, FLOOR_HEIGHT + py)
    if not gradeset:
        return [start, (xa, py), (xa, LIFT), (xb, LIFT), (xb, FLOOR_HEIGHT + py), end], [], (xa, xb, xb)
    climb, notes_c = change(xa, xb, LIFT, FLOOR_HEIGHT + LIFT, gradeset)
    c0, c1 = climb[1][0], climb[2][0]
    if c0 == c1:  # a vertical climb: no gaps
        c0 = c1 = (xa + xb) / 2
    drop, notes_d = change(xa, c0, py, LIFT, gradeset) if c0 - xa > 1e-9 else ([(xa, py), (xa, LIFT)], [])
    rise, notes_r = change(c1, xb, FLOOR_HEIGHT + LIFT, FLOOR_HEIGHT + py, gradeset) if xb - c1 > 1e-9 else \
        ([(xb, FLOOR_HEIGHT + LIFT), (xb, FLOOR_HEIGHT + py)], [])
    return join([start], drop, climb, rise, [end]), notes_d + notes_c + notes_r, (xa, xb, c1)


def to3(prof):
    return [(x, y, 0.0) for x, y in prof]


def draw_bus(v, prof, colour):
    pts, marks = plane_round(prof)
    band(v, to3(pts), colour, "solid", rounded=False)
    return marks


def draw_marks(v, marks):
    for (cx, cy), (mx, my) in marks:
        v.line((cx, cy, 0), (mx, my, 0), MARK, 1.1)
        x, y = v.p(cx, cy, 0)
        v.svg.add(f'<circle cx="{num(x, 1)}" cy="{num(y, 1)}" r="1.6" fill="{MARK}"/>')


def dim(v, a, b, text, side=(0, 14), anchor="middle", size=11):
    """A dimension between two points in space: the line, end dots and its text."""
    v.line(a, b, DIM, 1.0)
    for p in (a, b):
        x, y = v.p(*p)
        v.svg.add(f'<circle cx="{num(x, 1)}" cy="{num(y, 1)}" r="2" fill="{DIM}"/>')
    (x1, y1), (x2, y2) = v.p(*a), v.p(*b)
    v.svg.text((x1 + x2) / 2 + side[0], (y1 + y2) / 2 + side[1], text, size, DIM, anchor=anchor)


def label_notes(v, notes, dy=22, size=10, spread=False):
    """Each ramp's grade and run; with `spread`, the first label hangs left of its ramp and the
    last right of it, so the ones at the ports clear the climb's."""
    for i, (g, run, rise, (mx, my)) in enumerate(notes):
        x, y = v.p(mx, my, 0)
        side = "middle"
        if spread and len(notes) > 1:
            side, x = ("end", x - 10) if i in (0, len(notes) - 1) else ("middle", x)
        yy = y + dy - (34 if spread and len(notes) > 1 and i == len(notes) - 1 else 0)
        text = f"{g}° · run {num(run, 1)}" + (f" · rise {num(rise, 0)}" if abs(rise - FLOOR_HEIGHT) < 0.5 else "")
        v.svg.text(x, yy, text, size, TEXT, anchor=side)


def route_cell(svg, x0, y0, w, h, title, sub, D, gradeset, s=11.0):
    frame(svg, x0, y0, w, h, title, sub, sub_width=w - 28)
    a, b = tower_at(0.0), tower_at(D)
    ox, oy = x0 + 110, y0 + 66 + 23 * s
    v = View(svg, ox, oy, s)
    vb = View(svg, ox, oy - FLOOR_HEIGHT * s, s)
    prof, notes, (xa, xb, c1) = route_profile(a, b, gradeset)
    v.floor(-4, -5, D + 6, 5, step=4.8)
    draw_tower(v, a, label=False)
    sx0 = c1
    v.box(((sx0 + D + 6) / 2, FLOOR_HEIGHT - 0.2, 0), (D + 6 - sx0, 0.4, 10), SLAB)
    marks = draw_bus(v, prof, bus_colour("network"))
    draw_marks(v, marks)
    draw_tower(vb, b, label=False)
    fx, fy = v.p(-3.5, 0, 5.2)
    svg.text(fx, fy + 14, "floor 0", 11, DIM)
    ux, uy = vb.p(D + 6, 0, 5)
    svg.text(ux, uy + 14, "floor 1", 11, DIM, anchor="end")
    dim(v, (xa, 0, 6.2), (xb, 0, 6.2), f"free run {num(xb - xa, 1)}", (0, 16))
    dim(v, (xb + 2.5, 0, 5.6), (xb + 2.5, FLOOR_HEIGHT, 5.6), f"{num(FLOOR_HEIGHT, 0)}", (14, 4), "start")
    label_notes(v, notes, spread=True)


def case_cell(svg, x0, y0, w, h, title, sub, run, build, s=7.0):
    """A floor change over a free run, bare: two floors, one bus, its ramps and the run."""
    frame(svg, x0, y0, w, h, title, sub, sub_width=w - 28)
    v = View(svg, x0 + 60, y0 + 210, s)
    lead = 3.0
    v.floor(-lead - 2, -4, run + lead + 2, 4, step=4.8)
    v.box(((run + run + lead + 4) / 2, FLOOR_HEIGHT - 0.2, 0), (lead + 4, 0.4, 8), SLAB)
    prof, notes = build(0.0, run)
    pts = join([(-lead, LIFT)], prof, [(run + lead, FLOOR_HEIGHT + LIFT)])
    marks = draw_bus(v, pts, bus_colour("network"))
    draw_marks(v, marks)
    dim(v, (0, 0, 5.2), (run, 0, 5.2), f"free run {num(run, 1)}", (0, 15))
    label_notes(v, notes, dy=-9)


def inset(svg, x0, y0, w, h):
    frame(svg, x0, y0, w, h, "The band's cross-section on a ramp",
          "Wide face up on every grade; each change of grade bends the band flatwise, about an axis across its width.",
          sub_width=w - 28)
    k = 150.0
    ink = bus_colour("network")
    ex, ey = x0 + 80, y0 + 150
    bw, bh = BAND_WIDTH * k, BAND_HEIGHT * k
    svg.add(f'<rect x="{num(ex - bw / 2, 1)}" y="{num(ey - bh, 1)}" width="{num(bw, 1)}" height="{num(bh, 1)}" '
            f'fill="{lit(ink, 1.0)}" stroke="{lit(ink, 0.45)}"/>')
    svg.text(ex, ey - bh - 28, "wide face up", 11, TEXT, anchor="middle")
    svg.add(f'<path d="M{num(ex, 1)},{num(ey - bh - 22, 1)} v14" stroke="{TEXT}" stroke-width="1.2"/>'
            f'<path d="M{num(ex - 3, 1)},{num(ey - bh - 12, 1)} L{num(ex, 1)},{num(ey - bh - 7, 1)} L{num(ex + 3, 1)},{num(ey - bh - 12, 1)}" '
            f'fill="none" stroke="{TEXT}" stroke-width="1.2"/>')
    svg.text(ex, ey + 18, f"{num(BAND_WIDTH)} wide, {num(BAND_HEIGHT)} thick", 11, DIM, anchor="middle")
    svg.text(ex, ey + 33, "(section across the travel)", 11, DIM, anchor="middle")
    ox, oy = x0 + 230, y0 + 300
    tail = 1.2 / math.tan(math.radians(30))
    pts, marks = plane_round([(0, 0), (1.2, 0), (1.2 + tail, 1.2), (3.6 + tail, 1.2)], TURN_RADIUS)
    kk = 60.0
    scr = [(ox + x * kk, oy - y * kk) for x, y in pts]
    path = "M" + " L".join(f"{num(px, 1)},{num(py, 1)}" for px, py in scr)
    svg.add(f'<path d="{path}" fill="none" stroke="{lit(ink, 0.45)}" stroke-width="{num(BAND_HEIGHT * kk + 2, 1)}" stroke-linejoin="round"/>')
    svg.add(f'<path d="{path}" fill="none" stroke="{lit(ink, 1.0)}" stroke-width="{num(BAND_HEIGHT * kk, 1)}" stroke-linejoin="round"/>')
    for (cx, cy), (mx, my) in marks:
        c, m = (ox + cx * kk, oy - cy * kk), (ox + mx * kk, oy - my * kk)
        svg.add(f'<line x1="{num(c[0], 1)}" y1="{num(c[1], 1)}" x2="{num(m[0], 1)}" y2="{num(m[1], 1)}" stroke="{MARK}" stroke-width="1"/>'
                f'<circle cx="{num(c[0], 1)}" cy="{num(c[1], 1)}" r="2" fill="{MARK}"/>')
    for i in (3, len(scr) // 2, len(scr) - 6):
        (px, py), (qx, qy) = scr[i], scr[i + 1]
        d = math.hypot(qx - px, qy - py) or 1
        nx, ny = (qy - py) / d, -(qx - px) / d
        svg.add(f'<line x1="{num(px, 1)}" y1="{num(py, 1)}" x2="{num(px + nx * 24, 1)}" y2="{num(py + ny * 24, 1)}" stroke="{TEXT}" stroke-width="1"/>'
                f'<circle cx="{num(px + nx * 24, 1)}" cy="{num(py + ny * 24, 1)}" r="2" fill="{TEXT}"/>')
    svg.text(x0 + 24, y0 + h - 56, f"Along the travel: a 30° ramp, radius {num(TURN_RADIUS)} at each change of grade.", 11, DIM)
    svg.text(x0 + 24, y0 + h - 40, "White dots lead from the wide face, which stays up; yellow marks a bend's centre and radius.", 11, DIM)
    svg.text(x0 + 24, y0 + h - 24, "A flatwise bend turns about an axis across the wide face, so the band never twists.", 11, DIM)


def legend_cell(svg, x0, y0, w, h):
    frame(svg, x0, y0, w, h, "How to read these",
          "Isometric, schematic, one scale throughout. x to the lower right, y up.", sub_width=w - 28)
    rows = [
        f"Floor pitch {num(FLOOR_HEIGHT, 0)} (FLOOR_HEIGHT); cells {num(CELL_X)} by {num(CELL_Z, 0)}.",
        f"Band {num(BAND_WIDTH)} wide, {num(BAND_HEIGHT)} thick, wide face up; bends have radius {num(TURN_RADIUS)} (TURN_RADIUS).",
        "Per floor of 18: 45° takes 18.0 of run, 30° takes 31.2, 60° takes 10.4.",
        "",
        "Rule drawn: the gentlest grade in the set whose ramp fits the free run, centred on it,",
        "level on both sides. If none fits, the steepest grade climbs what it can and a vertical",
        "segment finishes the climb, the ramp split in two about it. Nothing steepens mid-ramp.",
        "",
        "Here the towers stand three cells apart: too close for a 30° climb of a whole floor.",
    ]
    svg.lines(x0 + 14, y0 + 70, rows, 12, TEXT, lead=20)
    svg.text(x0 + 14, y0 + h - 18, "Proposed, not drawn by the viewer: issue #73, to be decided in a record amending ADR-301.", 11, DIM)


NOTES = {
    "today": "Port stub, a 90° drop to the floor, a level run in the trays, a 90° riser into the far port.",
    "0/45/90": "Height changes on 45° ramps, 18.0 of run per floor.",
    "0/30/60/90": "The gentlest of 30° and 60° that fits each change: 60° at the ports, 30° for the climb when it fits.",
    "30 only + axis remainder": "Every ramp 30°; where it cannot finish the change, a vertical segment does.",
    "0/30/45/60/90": "The gentlest of 30°, 45° and 60° that fits each change.",
}


def grid_sheet(title, lines_, D, extra_cells, suffix="", extra_height=0):
    svg = Svg(1440, 0)
    header(svg, title, lines_)
    cw, ch = 696, 70 + int(23 * 11 + (D + 13) * 5.5 + 50)
    y = 120
    for i, name in enumerate(SETS):
        x0 = 16 + (i % 2) * (cw + 16)
        y0 = y + (i // 2) * (ch + 12)
        label = "Today (90° only)" if name == "today" else name
        route_cell(svg, x0, y0, cw, ch, f"{i + 1}. {label}{suffix}", NOTES[name], D, SETS[name])
    n = len(SETS)
    extra_cells(svg, 16 + (n % 2) * (cw + 16), y + (n // 2) * (ch + 12), cw, ch)
    svg.h = y + ((n + 1) // 2) * (ch + 12) + extra_height
    return svg


def sheet_ramp_grades():
    return grid_sheet(
        "Concept sheet: ramp grades for a bus a floor up (#73)",
        ["One bus joins two towers a floor apart, the far one five cells away, drawn under each candidate set of grades "
         "at one scale. Proposed routing, not drawn by the viewer."],
        LONG_RUN, inset)


def sheet_ramp_cases():
    def extras(svg, x0, y0, w, h):
        legend_cell(svg, x0, y0, w, h)
        yy = y0 + h + 12  # cases sit under the legend row
        cw = (1408 - 3 * 12) / 4
        cases = [
            ("Ramp in the middle", "Run long enough: 30° over 31.2, level on both sides.", 44.0,
             lambda xa, xb: change(xa, xb, LIFT, FLOOR_HEIGHT + LIFT, [30])),
            ("Ramp spans the run", "Run exactly 31.2: no level left, so the ramp only looks placed at both ends.",
             run_for(FLOOR_HEIGHT, 30), lambda xa, xb: change(xa, xb, LIFT, FLOOR_HEIGHT + LIFT, [30])),
            ("Short run: vertical in the middle", "Run 20: two 30° ramps with the vertical between them (symmetric).", 20.0,
             lambda xa, xb: change(xa, xb, LIFT, FLOOR_HEIGHT + LIFT, [30])),
            ("Short run: ramp then vertical", "Run 20: one ramp, half the run, and the vertical, centred together.", 20.0,
             lambda xa, xb: change_pair(xa, xb, LIFT, FLOOR_HEIGHT + LIFT, 30)),
        ]
        for i, (t, sub, run, build) in enumerate(cases):
            case_cell(svg, 16 + i * (cw + 12), yy, cw, 380, t, sub, run, build, s=6.0 if run > 30 else 8.0)
    return grid_sheet(
        "Concept sheet: short runs, remainders and centring for ramp grades (#73)",
        ["The same route as the grade-set sheet with the towers three cells apart, so the free run is too short for a 30° "
         "climb of a whole floor. Below: where a ramp sits on its run, and the two ways to finish with a vertical."],
        SHORT_RUN, extras, " (short run)", extra_height=392)
