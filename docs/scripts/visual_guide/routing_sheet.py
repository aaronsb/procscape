"""ADR-314's concept sheet: long buses gathering along a desire path on one floor; a crossing
that humps on a quiet floor beside crossings at flight levels on a busy one; a port's ramp on the 0/30/45/60/90
lattice; a bus routed round another tower's selection box; and the 3-D graph that would route
risers, floor grids joined by riser edges.

The values are the record's, as prototyped in draft PR #89 (feat/bundled-routes at 4db027a).
None is on main yet, so drift.py has no source to check them against (#95), and the 3-D graph
is not built at all."""

import math
from .values import (
    BAND_WIDTH, CELL_X, CELL_Z, DIM, FLOOR_HEIGHT, GRID, KIND, LEADER, LIFT, PITCH, SELECTION,
    STUB, TEXT,
)
from .colour import bus_colour, lit
from .svg import Svg, View, callout, frame, g, header, num
from .model import Card, Tower, at, hump, sample_map, scene, sized, via_trays
from .draw import Route, band, draw_scene, draw_tower
from .kit import REF

# The record's values (ADR-314), from feat/bundled-routes at 4db027a; not on main yet.
MIN_BUNDLED_LENGTH = 40.0  # routes/bundle.rs MIN_BUNDLED_LENGTH
SAME_GROUP = 0.4           # routes/bundle.rs SAME_GROUP
OTHER_GROUP = 0.85         # routes/bundle.rs OTHER_GROUP
TURN_COST = 4.0            # routes/bundle.rs TURN_COST
DETOUR_CAP = 1.3           # routes/bundle.rs DETOUR_CAP
BOX_CLEAR = 1.0            # routes/bundle.rs BOX_CLEAR
BLOCKED_CAP, SLACK = 3.0, 26.0  # routes/bundle.rs BLOCKED_DETOUR_CAP, DETOUR_SLACK
LEVEL_PITCH = 0.5          # routes/levels.rs LEVEL_PITCH
MAX_LEVELS = 8             # routes/levels.rs MAX_LEVELS
GRADES = (30, 45, 60)      # routes/levels.rs GRADES; 0 and 90 are the axes
RAMP_CLEAR = 0.2           # routes/levels.rs RAMP_CLEAR
# When a floor is busy enough for levels (ADR-314 decision 2): the record's, not prototyped.
BUSY_AT, QUIET_AT = 0.5, 0.3   # crossings per unit of tray: engage at, release below
WASHBOARD, WASHBOARD_SPAN = 3, 4.8  # humps on one run within this length also engage

DASH = ' stroke-dasharray="5 4"'
CLOSED = "#ff7a7a"  # a closed edge or a blocked shape


def level_y(k):
    """A band's centre at cruise level `k` above its floor's tray plane."""
    return LIFT + k * LEVEL_PITCH


# ------------------------------------------------------------ desire paths

SOURCES, SINKS = 0, 3  # the columns long pipes run between


def floor_towers():
    """Twelve processes in four columns and three rows. The first and last columns hold the
    two ends of three long pipes; the middle columns are the rest of the floor."""
    others = ["services", "apps", "network", "media", "devices", "storage"]
    towers = []
    for col in range(4):
        for row in range(3):
            end = col in (SOURCES, SINKS)
            category = "shell & dev" if end else others[(col - 1) * 3 + row]
            towers.append(Tower(*at(col, row), category, sample_map(7 + 5 * col + 3 * row, 3 + (col + row) % 3)))
    return scene(towers, REF)


def ends(towers):
    by = {(round(t.x / CELL_X), round(t.z / CELL_Z)): t for t in towers}
    return [by[(SOURCES, r)] for r in range(3)], [by[(SINKS, r)] for r in range(3)]


def column(col, side):
    """The gap line beside column `col` on its `side` (+1 for +x)."""
    return col * CELL_X + side * CELL_X / 2


def comb(towers):
    """ADR-301's fixed shape: each pipe takes the row beside its own first tower."""
    src, dst = ends(towers)
    xa, xb = column(SOURCES, 1), column(SINKS, -1)
    out = []
    for r, (a, b) in enumerate(zip(src, dst)):
        z = r * CELL_Z
        row = z + CELL_Z / 2
        out.append(Route(via_trays(a, b, [(xa, z), (xa, row), (xb, row), (xb, z)]), "shell & dev", "pipe"))
    return out


TRUNK_ROW = 1.5 * CELL_Z  # the row the longest pipe lays, and the others join


def desire(towers):
    """Desire paths: the pipes gather in one row, side by side at the lane pitch, each slot
    taken from the side its pipe comes in from, so they nest and never cross."""
    src, dst = ends(towers)
    xa, xb = column(SOURCES, 1), column(SINKS, -1)
    out = []
    # (column offset at the source, row slot, column offset at the sink), per row of origin.
    slots = [(PITCH, -PITCH, -PITCH), (0.0, 0.0, 0.0), (0.0, PITCH, 0.0)]
    for r, ((a, b), (da, dr, db)) in enumerate(zip(zip(src, dst), slots)):
        z, row = r * CELL_Z, TRUNK_ROW + dr
        out.append(Route(via_trays(a, b, [(xa + da, z), (xa + da, row), (xb + db, row), (xb + db, z)]),
                         "shell & dev", "pipe"))
    return out


def desire_frame(svg, top):
    h = 440
    frame(svg, 16, top, 968, h, "Desire paths on one floor",
          f"Three long pipes of one group. A route whose port columns lie {g(MIN_BUNDLED_LENGTH)} or more apart "
          f"searches its floor's tray graph, longest first. Tray already carrying its own group costs "
          f"{g(SAME_GROUP)} a unit, other groups' {g(OTHER_GROUP)}, bare floor 1, and a turn {g(TURN_COST)}. "
          f"No route runs longer than {g(DETOUR_CAP)} times its Manhattan distance.", sub_width=930)
    for i, (title, routes_of) in enumerate((("ADR-301's fixed shape: one row each, a comb", comb),
                                            ("Desire path: the first lays it, the others join", desire))):
        x0 = 17 + 484 * i
        towers = floor_towers()
        routes = routes_of(towers)
        svg.clip(x0, top + 86, 482, h - 87)
        v = View(svg, x0 + 232, top + 184, 6.6)
        v.floor(-5.5, -7.5, 34.3, 33.5, CELL_X / 2)
        draw_scene(v, towers, routes, labels=False)
        svg.unclip()
        svg.text(x0 + 241, top + h - 18, title, 12, TEXT, weight="bold", anchor="middle")
        if i:
            callout(svg, v.p(2 * CELL_X, LIFT, TRUNK_ROW), (x0 + 330, top + 372),
                    ["one row, side by side;", "a trunk at the threshold"], size=11)
        else:
            callout(svg, v.p(1.5 * CELL_X, LIFT, CELL_Z / 2), (x0 + 330, top + 112),
                    ["each long pipe in", "the row beside its", "own first tower"], size=11)
    return top + h


# ------------------------------------------------------------ flight levels

def gauge(v, x, z):
    """The spacing array as a post at one corner, a tick and a number at each level."""
    top = level_y(MAX_LEVELS - 1)
    v.line((x, 0.0, z), (x, top + 0.25, z), LEADER, 1.0)
    for k in range(MAX_LEVELS):
        y = level_y(k)
        v.line((x - 0.35, y, z), (x, y, z), LEADER, 1.0)
        px, py = v.p(x, y, z)
        v.svg.text(px + 6, py + 4, str(k), 10, DIM)
    px, py = v.p(x, top + 0.25, z)
    v.svg.text(px + 6, py - 6, "levels", 10, DIM)


def level_frame(svg, top):
    h = 400
    frame(svg, 16, top, 968, h, "Humps where crossings are few, flight levels where a floor is busy",
          f"A crossing humps by default: the hump shows it. A floor is busy at {g(BUSY_AT)} crossings per unit "
          f"of tray, or {WASHBOARD} humps within {g(WASHBOARD_SPAN)} of one run, and stays busy until it falls "
          f"below {g(QUIET_AT)}. There, buses take cruise levels {g(LEVEL_PITCH)} apart, up to {MAX_LEVELS}, "
          "coloured by DSATUR over their conflicts; trunk mates share one.", sub_width=930)
    across = [("network", "unix socket"), ("apps", "network socket")]
    depth = [("media", "pipe"), ("shell & dev", "pipe")]
    reach = 2.6
    for i, title in enumerate(("Quiet floor: the crossing humps, and shows", "Busy floor: crossings pass at levels")):
        x0 = 17 + 484 * i
        v = View(svg, x0 + 226, top + 236, 40)
        v.floor(-reach, -reach, reach, reach, 0.65)
        if i:
            gauge(v, reach, -reach)
            up = level_y(1)
            for z, (category, kind) in zip((-1.3, 1.3), across):
                band(v, [(-reach, LIFT, z), (reach, LIFT, z)], bus_colour(category), KIND[kind][0])
            post = reach - 0.4
            v.line((1.3, LIFT, post), (1.3, up, post), DIM, 1.0, DASH)
            for x, (category, kind) in zip((-1.3, 1.3), depth):
                band(v, [(x, up, -reach), (x, up, reach)], bus_colour(category), KIND[kind][0])
            callout(svg, v.p(1.3, (LIFT + up) / 2, post), (x0 + 300, top + 330),
                    ["level 1 over level 0,", f"{g(LEVEL_PITCH)} apart: no humps"], size=11)
        else:
            band(v, [(-reach, LIFT, 0.0), (reach, LIFT, 0.0)], bus_colour(across[0][0]), KIND[across[0][1]][0])
            run = hump([(0.0, LIFT, -reach), (0.0, LIFT, reach)], 0.0, BAND_WIDTH / 2 + 0.1)
            band(v, run, bus_colour(depth[0][0]), KIND[depth[0][1]][0], rounded=False)
            callout(svg, v.p(0.0, 0.42, 0.15), (x0 + 300, top + 330), ["the hump marks", "the crossing"], size=11)
        svg.text(x0 + 241, top + h - 14, title, 12, TEXT, weight="bold", anchor="middle")
    return top + h


# ------------------------------------------------------------ ramps

def ramp(xs, py, cruise, free):
    """A port's climb to its level, as decision 3 rules: the gentlest grade on the lattice whose
    ramp fits the free run, centred on it, level either side; where none fits, the steepest takes
    the whole free run and the rest is vertical at the face. Returns the profile from the stub's
    end and the grade, run and remainder."""
    drop = py - cruise
    fit = next((d for d in GRADES if drop / math.tan(math.radians(d)) <= free), None)
    grade = fit or GRADES[-1]
    run = drop / math.tan(math.radians(grade)) if fit else free
    climb = run * math.tan(math.radians(grade))
    start = (free - run) / 2
    held = cruise + climb
    pts = [(xs, py)]
    if py - held > 1e-6:
        pts.append((xs, held))
    if start > 1e-6:
        pts.append((xs + start, held))
    pts.append((xs + start + run, cruise))
    return pts, grade, run, py - held


def ramp_tower():
    return scene([Tower(0.0, 0.0, "network", sample_map(5, 4))], REF)[0]


def lattice(svg, x0, y0, w):
    """The grades as rays from one point, the axes dashed."""
    ox, oy, r = x0 + 30, y0 + 210, w - 70
    for deg in (0, 30, 45, 60, 90):
        a = math.radians(deg)
        x, y = ox + r * math.cos(a), oy - r * math.sin(a)
        axis = deg in (0, 90)
        colour = DIM if axis else bus_colour("network")
        svg.add(f'<line x1="{ox}" y1="{oy}" x2="{num(x, 1)}" y2="{num(y, 1)}" stroke="{colour}" '
                f'stroke-width="{1.2 if axis else 2.4}"{DASH if axis else ""}/>')
        svg.text(x + 4 * math.cos(a) + (2 if deg < 90 else -4), y - 4 * math.sin(a) + (4 if deg < 60 else -2),
                 f"{deg}°", 11, TEXT)
    svg.lines(x0 + 14, y0 + 250, ["0° and 90°: the axes;", "30°, 45°, 60°: ramps.", "The gentlest that fits."],
              11, DIM, lead=15)


def ramp_frame(svg, top):
    h = 400
    frame(svg, 16, top, 968, h, "A port's ramp on the lattice",
          f"A bus leaves its port's height for its level at the gentlest of {', '.join(f'{d}°' for d in GRADES)} "
          "whose ramp fits the free run, the run no other band crosses, less "
          f"{g(RAMP_CLEAR)} of clearance. The ramp is centred on the free run; where even 60° cannot finish, the "
          "rest drops vertically at the face. Each end of a bus works out its own ramp the same way.", sub_width=930)
    lattice(svg, 26, top + 80, 190)
    t = ramp_tower()
    cruise, crossing = level_y(0), level_y(1)
    drop = t.port_y - cruise
    cases = [("Room for 30°", 2.8 * drop), ("Room for 45° only", 1.3 * drop), ("Too short: 60° and a drop", 0.32 * drop)]
    cw = (968 - 210) / 3
    reach = 1.4
    for i, (title, free) in enumerate(cases):
        x0 = 226 + i * cw
        xs = t.x + t.half + STUB
        prof, grade, run, rest = ramp(xs, t.port_y, cruise, free)
        cross = xs + free + RAMP_CLEAR + BAND_WIDTH / 2
        end = cross + 1.6
        svg.clip(x0, top + 100, cw - 4, h - 101)
        v = View(svg, x0 + 52, top + 214, 17)
        v.floor(-1.6, -reach, end + 0.4, reach, 0.8)
        draw_tower(v, t, label=False)
        pts = [(t.x + t.half, t.port_y, 0.0)] + [(x, y, 0.0) for x, y in prof] + [(end, cruise, 0.0)]
        band(v, pts, bus_colour("network"), KIND["unix socket"][0], rounded=False)
        band(v, [(cross, crossing, -reach), (cross, crossing, reach)], bus_colour("media"), KIND["pipe"][0])
        a, b = v.p(xs, 0.0, reach - 0.2), v.p(xs + free, 0.0, reach - 0.2)
        svg.add(f'<line x1="{num(a[0], 1)}" y1="{num(a[1], 1)}" x2="{num(b[0], 1)}" y2="{num(b[1], 1)}" '
                f'stroke="{DIM}" stroke-width="1"/>')
        for q in (a, b):
            svg.add(f'<circle cx="{num(q[0], 1)}" cy="{num(q[1], 1)}" r="2" fill="{DIM}"/>')
        svg.unclip()
        mid = (x0 + cw / 2 - 2)
        svg.text(mid, top + 322, title, 12, TEXT, weight="bold", anchor="middle")
        svg.text(mid, top + 342, f"free run {num(free, 1)}: {grade}°, run {num(run, 1)}", 11, DIM, anchor="middle")
        tail = "centred, level either side" if rest < 1e-6 else f"then {num(rest, 1)} vertical at the face"
        svg.text(mid, top + 358, tail, 11, DIM, anchor="middle")
    svg.text(226 + 1.5 * cw, top + 384, "Free run: the dimension on the floor. It ends "
             f"{g(RAMP_CLEAR)} before the band crossing above level 0, here a pipe at level 1.", 11, DIM,
             anchor="middle")
    return top + h


# ------------------------------------------------------------ obstacles

def obstacle_scene():
    """A pipe between two towers in one row, and a wide, low tower between them standing off its
    cell's centre, so its selection box reaches the row the fixed shape would take."""
    a, c = scene([Tower(*at(0, 0), "shell & dev", sample_map(11, 5)),
                  Tower(*at(2, 0), "shell & dev", sample_map(3, 4))], REF)
    cards = [sized(Card([("code", None, 1)]), 3.0, 0.9), sized(Card([("writable", None, 1)]), 2.6, 0.7),
             sized(Card([("heap", None, 1)]), 3.0, 0.8)]
    b = Tower(CELL_X, 3.0, "storage", cards)
    return a, b, c


def obstacle_frame(svg, x0, top, w, h):
    frame(svg, x0, top, w, h, "Another tower's box is an obstacle",
          f"Every tower's selection box, grown by {g(BOX_CLEAR)}, closes the tray edges it reaches, for every "
          f"bus but its own. A blocked route searches round it, up to {g(BLOCKED_CAP)} times its Manhattan "
          f"distance plus {g(SLACK)}.", sub_width=w - 28)
    a, b, c = obstacle_scene()
    xa, xb = column(0, 1), column(2, -1)
    fixed_row, round_row = CELL_Z / 2, b.z + CELL_Z / 2
    route = Route(via_trays(a, c, [(xa, 0.0), (xa, round_row), (xb, round_row), (xb, 0.0)]), "shell & dev", "pipe")
    svg.clip(x0 + 1, top + 104, w - 2, h - 105)
    v = View(svg, x0 + 176, top + 214, 10)
    v.floor(-5.0, -7.0, 24.2, 13.0, CELL_X / 2)
    r = b.half + BOX_CLEAR
    lo, hi = (b.x - r, 0.0, b.z - r), (b.x + r, 0.0, b.z + r)
    v.polyline([(lo[0], 0.0, hi[2]), lo, (hi[0], 0.0, lo[2])], SELECTION, 1.0, DASH)
    draw_scene(v, [a, b, c], [route], selected=b, labels=False)
    v.polyline([(lo[0], 0.0, hi[2]), hi, (hi[0], 0.0, lo[2])], SELECTION, 1.0, DASH)
    v.line((xa, LIFT, fixed_row), (xb, LIFT, fixed_row), CLOSED, 1.6, DASH)
    svg.unclip()
    callout(svg, v.p(xa + 1.2, LIFT, fixed_row), (x0 + 24, top + h - 50),
            ["the fixed shape's row: inside", "the box, so its edges close"], size=11)
    callout(svg, v.p(hi[0], 0.0, b.z + 1.5), (x0 + w - 170, top + 130),
            [f"selection box, and", f"grown by {g(BOX_CLEAR)} (dashed)"], size=11)
    callout(svg, v.p(xb - 1.5, LIFT, round_row), (x0 + w - 170, top + h - 50),
            ["searched round it, on", "the next row out"], size=11)


# ------------------------------------------------------------ the 3-D graph

def graph_frame(svg, x0, top, w, h):
    frame(svg, x0, top, w, h, "Risers over one 3-D graph (not built yet)",
          "Each floor's tray graph, joined by riser edges at its nodes. A route between floors searches the one "
          "graph: where it climbs, its detours on either floor and every box are solved together. An edge's "
          "capacity is the lanes that fit before a grown box.", sub_width=w - 28)
    xs, zs = [0.0, CELL_X, 2 * CELL_X], [0.0, CELL_Z, 2 * CELL_Z]
    svg.clip(x0 + 1, top + 104, w - 2, h - 105)
    v = View(svg, x0 + 226, top + 226, 5.6)
    rise = FLOOR_HEIGHT
    path0 = [(0.0, 0.0, 0.0), (CELL_X, 0.0, 0.0), (CELL_X, 0.0, CELL_Z)]
    climb = (CELL_X, CELL_Z)
    path1 = [(CELL_X, rise, CELL_Z), (CELL_X, rise, 2 * CELL_Z), (2 * CELL_X, rise, 2 * CELL_Z)]
    closed = ((CELL_X, rise, CELL_Z), (2 * CELL_X, rise, CELL_Z))
    towers = {0: [(CELL_X / 2, CELL_Z / 2), (1.5 * CELL_X, 1.5 * CELL_Z)],
              1: [(1.5 * CELL_X, CELL_Z / 2), (CELL_X / 2, 1.5 * CELL_Z)]}
    for floor, y in ((0, 0.0), (1, rise)):
        alpha = ' fill-opacity="0.55"' if floor else ""
        v.poly([(-2, y, -2), (2 * CELL_X + 2, y, -2), (2 * CELL_X + 2, y, 2 * CELL_Z + 2), (-2, y, 2 * CELL_Z + 2)],
               lit(GRID, 0.6), extra=alpha)
        for x in xs:
            v.line((x, y, zs[0]), (x, y, zs[-1]), lit(GRID, 2.2), 1.0)
        for z in zs:
            v.line((xs[0], y, z), (xs[-1], y, z), lit(GRID, 2.2), 1.0)
        for cx, cz in towers[floor]:
            v.box((cx, y + 2.5, cz), (3.0, 5.0, 3.0), "#5f7584")
        if floor:
            mx, mz = (closed[0][0] + closed[1][0]) / 2, closed[0][2]
            v.line(closed[0], closed[1], CLOSED, 1.6, DASH)
            px, py = v.p(mx, rise, mz)
            svg.add(f'<path d="M{num(px - 5, 1)},{num(py - 5, 1)} l10,10 m0,-10 l-10,10" stroke="{CLOSED}" '
                    'stroke-width="1.6"/>')
            v.polyline(path1, SELECTION, 2.6)
        else:
            v.polyline(path0, SELECTION, 2.6)
            for x in xs:
                for z in zs:
                    v.line((x, 0.0, z), (x, rise, z), LEADER, 0.8, DASH)
            v.line((climb[0], 0.0, climb[1]), (climb[0], rise, climb[1]), SELECTION, 2.6)
    for floor, y in ((0, 0.0), (1, rise)):
        for x in xs:
            for z in zs:
                px, py = v.p(x, y, z)
                svg.add(f'<circle cx="{num(px, 1)}" cy="{num(py, 1)}" r="2.4" fill="{lit(GRID, 2.6)}"/>')
    svg.unclip()
    fx, fy = v.p(-2, 0.0, 2 * CELL_Z + 2)
    svg.text(fx - 4, fy + 4, "floor 0", 11, DIM, anchor="end")
    ux, uy = v.p(-2, rise, 2 * CELL_Z + 2)
    svg.text(ux - 4, uy + 4, "floor 1", 11, DIM, anchor="end")
    callout(svg, v.p(climb[0], rise * 0.55, climb[1]), (x0 + w - 138, top + 300),
            ["riser edge at a", "node: its slots", "are lanes, upright"], size=11)
    callout(svg, v.p((closed[0][0] + closed[1][0]) / 2, rise, CELL_Z), (x0 + w - 138, top + 140),
            ["at capacity, or in", "a grown box: closed"], size=11)
    callout(svg, v.p(*path0[1]), (x0 + 24, top + h - 26), ["one route: floor 0, a riser, floor 1"], size=11)


def sheet_routing():
    svg = Svg(1000, 2200)
    y = header(svg, "ADR-314: bus routing", [
        "Long buses gather along desire paths, crossings hump where they are few and pass at flight levels where "
        "a floor is busy, height changes on a lattice of grades, and every other tower's selection box is an "
        "obstacle. Routing runs on its own clock, off the frame.",
        "Values are the record's, as prototyped in draft PR #89; none is on main yet. Levels only where busy, "
        "and the 3-D graph, are not built, and a prototype must earn them."])
    y = desire_frame(svg, y + 4) + 12
    y = level_frame(svg, y) + 12
    y = ramp_frame(svg, y) + 12
    w = (968 - 12) / 2
    obstacle_frame(svg, 16, y, w, 430)
    graph_frame(svg, 16 + w + 12, y, w, 430)
    svg.h = y + 430 + 16
    return svg
