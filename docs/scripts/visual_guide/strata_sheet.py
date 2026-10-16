"""The Strata sheet: the frame ADR-308 draws around the landscape before the viewer draws anything
to stand in its strata, and the rules that set its heights."""

import math
from .values import (
    DECK_PITCHES, DIM, DRAWN, FLOOR, FLOOR_HEIGHT, FLOOR_MARGIN, GRID, GRID_CELL,
    HORIZON_CLEARANCE, HORIZON_PITCHES, LABEL_LIFT, NOMINAL_HEIGHT, NOT_DRAWN, OBJECT_BAND, PANEL,
    PLATE_ALPHA, STEEL, STRATUM_EDGE, STRATUM_FONT, STRATUM_HOLDS, STRATUM_NAMES,
    STRATUM_PITCH, TEXT, CAT,
)
from .colour import rgb, to_linear, to_srgb
from .svg import C30, Svg, View, callout, frame, g, header, num, pct, wrap
from .draw import draw_scene
from .kit import landscape
from .legend import legend_groups, legend_strip

HOLDS = dict(zip(STRATUM_NAMES, STRATUM_HOLDS))
BELOW = [name for name in STRATUM_NAMES if name in ("machine", "storage", "bedrock")]


def level(name, held):
    """A stratum's level when the horizon is held at floor `held` (procscape-layout strata.rs)."""
    top = held * FLOOR_HEIGHT
    return {
        "sky": top + (HORIZON_PITCHES + DECK_PITCHES) * FLOOR_HEIGHT,
        "horizon": top + HORIZON_PITCHES * FLOOR_HEIGHT,
        "ground": 0.0,
        "machine": -STRATUM_PITCH,
        "storage": -2 * STRATUM_PITCH,
        "bedrock": -3 * STRATUM_PITCH,
    }[name]


def ground_top(floor):
    return floor * FLOOR_HEIGHT + OBJECT_BAND


def admit(held, floor):
    """The held floor after a newcomer on `floor` (Horizon::admit)."""
    while level("horizon", held) - ground_top(floor) <= HORIZON_CLEARANCE:
        held += 1
    return held


def label(name):
    """A stratum's label as strata.rs `label` writes it."""
    text = f"{name} · {HOLDS[name]}"
    return text if name in DRAWN else f"{text} · {NOT_DRAWN}"


def floor_extent(lo, hi):
    """The floor drawn for towers' centres from `lo` to `hi` (scene.rs `FloorBounds::floor`):
    centre and half-extent, snapped to whole grid cells, with a margin."""
    centre = [round((a + b) / 2 / GRID_CELL) * GRID_CELL for a, b in zip(lo, hi)]
    half = [math.ceil(((b - a) / 2 + FLOOR_MARGIN) / GRID_CELL - 1e-9) * GRID_CELL for a, b in zip(lo, hi)]
    return centre, half


def plate_opacity(alpha, ground=PANEL):
    """The sheet opacity that lands a steel plate at `alpha` on `ground` where the viewer's
    linear blending would."""
    out = []
    for s, b in zip(rgb(STEEL), rgb(ground)):
        blended = to_srgb(to_linear(b) * (1 - alpha) + to_linear(s) * alpha)
        out.append((blended - b) / (s - b))
    return sum(out) / len(out)


def plate(v, x0, z0, x1, z1, y, fill=True):
    corners = [(x0, y, z0), (x1, y, z0), (x1, y, z1), (x0, y, z1)]
    if fill:
        v.poly(corners, STEEL, extra=f' fill-opacity="{num(plate_opacity(PLATE_ALPHA), 3)}"')
    v.polyline(corners + corners[:1], GRID, 1.2)


def stratum_label(svg, at, name):
    svg.text(at[0], at[1] - 3, label(name), STRATUM_FONT, STEEL, anchor="middle")


class Below(View):
    """The isometric view mirrored top to bottom: the landscape seen from under the floor."""

    def p(self, x, y, z):
        return (self.ox + (x - z) * C30 * self.s, self.oy - (x + z) * 0.5 * self.s + y * self.s)


def frame_view(svg, top):
    """The frame around six processes on one floor, heights to scale."""
    towers = landscape()
    xs, zs = [t.x for t in towers], [t.z for t in towers]
    (cx, cz), (hx, hz) = floor_extent((min(xs), min(zs)), (max(xs), max(zs)))
    x0, x1, z0, z1 = cx - hx, cx + hx, cz - hz, cz + hz
    v = View(svg, 500, top + 290, 2.6)
    for name in reversed(BELOW):
        plate(v, x0, z0, x1, z1, level(name, 0))
    draw_scene(v, towers, floor=(x0, z0, x1, z1, GRID_CELL), labels=False)
    plate(v, x0, z0, x1, z1, level("horizon", 0), fill=False)
    for name in STRATUM_NAMES:
        stratum_label(svg, v.p(x1, level(name, 0) + LABEL_LIFT, z0), name)
    def note(at, ty, text):
        callout(svg, at, (250, ty), wrap(text, 210, 12), anchor="end")

    sky = v.p(x1, level("sky", 0), z0)
    note((sky[0] - 140, sky[1] - 8), top + 20,
         "sky: no surface; until clouds stand on its deck only its label marks it")
    note(v.p(x0, level("horizon", 0), z1), top + 150,
         f"horizon: the floor's outline at 18·(F+{g(HORIZON_PITCHES)}), {g(level('horizon', 0))} here, "
         "in grid colour")
    note(v.p(x0, 0, z1), top + 290,
         "the ground: today's floor, towers and grid, unchanged; it hides the plates under it")
    note(v.p(x0, level("machine", 0), z1), top + 420,
         f"a plate for each stratum below the ground, {g(STRATUM_PITCH)} apart: the floor's extent in steel "
         f"at {pct(PLATE_ALPHA)}, outlined in grid colour, seen past the floor's near edges")
    note(v.p(x0, level("bedrock", 0), z1), top + 600,
         f"bedrock holds the firmware's tablets in a row under the floor's centre, hidden from above "
         f"(ADR-305 §11); the machine's and storage's objects are {NOT_DRAWN}")


def elevation(svg, ox, oy, s, held, floors, title, title_y):
    """A side view of the levels for a ground of `floors` floors, the horizon held at `held`."""
    w = 150

    def p(x, y):
        return ox + x, oy - y * s

    for name in BELOW:
        y = p(0, level(name, held))[1]
        svg.add(f'<rect x="{num(ox)}" y="{num(y)}" width="{w}" height="2" fill="{STEEL}" '
                f'fill-opacity="{num(plate_opacity(PLATE_ALPHA * 4), 3)}" stroke="{GRID}"/>')
    for f in range(floors):
        for i, h in enumerate((7, 5, 9)):
            x = 20 + i * 40 + f * 12
            fy = f * FLOOR_HEIGHT
            svg.add(f'<rect x="{num(ox + x)}" y="{num(p(0, fy + h)[1])}" width="14" height="{num(h * s)}" '
                    f'fill="{CAT["apps"]}" fill-opacity="0.55"/>')
        if f:
            svg.add(f'<line x1="{num(ox + 10)}" y1="{num(p(0, f * FLOOR_HEIGHT)[1])}" x2="{num(ox + w - 10)}" '
                    f'y2="{num(p(0, f * FLOOR_HEIGHT)[1])}" stroke="{GRID}" stroke-width="2"/>')
    svg.add(f'<line x1="{num(ox)}" y1="{num(oy)}" x2="{num(ox + w)}" y2="{num(oy)}" stroke="{GRID}" stroke-width="3"/>')
    hy = p(0, level("horizon", held))[1]
    svg.add(f'<line x1="{num(ox)}" y1="{num(hy)}" x2="{num(ox + w)}" y2="{num(hy)}" stroke="{GRID}" stroke-width="1.4"/>')
    dy = p(0, level("sky", held))[1]
    svg.add(f'<line x1="{num(ox)}" y1="{num(dy)}" x2="{num(ox + w)}" y2="{num(dy)}" stroke="{DIM}" '
            f'stroke-dasharray="3 4" stroke-width="0.8"/>')
    top = p(0, ground_top(floors - 1))[1]
    svg.add(f'<line x1="{num(ox - 8)}" y1="{num(top)}" x2="{num(ox - 8)}" y2="{num(oy)}" stroke="{DIM}" '
            f'stroke-dasharray="2 3"/>')
    for name in STRATUM_NAMES:
        y = p(0, level(name, held))[1]
        note = " (not drawn)" if name == "sky" else ""
        svg.text(ox + w + 10, y + 4, f"{name} {g(level(name, held))}{note}", 12, TEXT if name != "sky" else DIM)
    svg.text(ox - 12, (top + oy) / 2 + 4, f"0 to {g(ground_top(floors - 1))}", 11, DIM, anchor="end")
    svg.text(ox, title_y, title, 13, TEXT, weight="bold")


def heights_row(svg, y):
    s = 1.4
    oy = y + 100 + level("sky", 1) * s
    elevation(svg, 120, oy, s, 0, 1, "one floor: F = 0", y + 76)
    elevation(svg, 440, oy, s, 1, 2, "two floors: F = 1", y + 76)
    notes = [
        f"Each stratum's objects get a band of {g(OBJECT_BAND)}, one tower cap, and at least "
        f"{g(FLOOR_HEIGHT)}, a floor pitch, of clear air above them.",
        f"Below the ground the plates stand {g(STRATUM_PITCH)} apart whatever F is.",
        f"Above it the horizon stands {g(level('horizon', 0) - ground_top(0))} over the ground's top, "
        f"18·(F+{g(HORIZON_PITCHES)}), and the sky deck {g(DECK_PITCHES * FLOOR_HEIGHT)} higher, "
        f"18·(F+{g(HORIZON_PITCHES + DECK_PITCHES)}).",
    ]
    ty = y + 70
    for n in notes:
        ty = svg.para(790, ty, n, 175, 12, DIM) + 10


def held_row(svg, y):
    """A full layout, a newcomer one floor up, and one two floors up."""
    s = 1.2
    oy = y + 300
    laid = 3
    cases = [
        (laid, None, f"a full layout, F = {laid}"),
        (laid, laid + 1, f"a newcomer on floor {laid + 1}"),
        (laid, laid + 2, f"a newcomer on floor {laid + 2}"),
    ]
    for i, (held, new, title) in enumerate(cases):
        ox = 60 + i * 310
        after = admit(held, new) if new is not None else held
        svg.text(ox, y + 84, title, 13, TEXT, weight="bold")
        for f in range(laid + 1):
            fy = oy - f * FLOOR_HEIGHT * s
            svg.add(f'<line x1="{num(ox)}" y1="{num(fy)}" x2="{num(ox + 180)}" y2="{num(fy)}" stroke="{GRID}"/>')
            svg.add(f'<rect x="{num(ox + 20)}" y="{num(fy - NOMINAL_HEIGHT * s)}" width="60" '
                    f'height="{num(NOMINAL_HEIGHT * s)}" fill="{CAT["apps"]}" fill-opacity="0.45"/>')
        if new is not None:
            fy = oy - new * FLOOR_HEIGHT * s
            band_top = oy - ground_top(new) * s
            svg.add(f'<rect x="{num(ox + 110)}" y="{num(band_top)}" width="40" height="{num(OBJECT_BAND * s)}" '
                    f'fill="none" stroke="{DIM}" stroke-dasharray="3 3"/>')
            svg.add(f'<rect x="{num(ox + 115)}" y="{num(fy - NOMINAL_HEIGHT * s)}" width="30" '
                    f'height="{num(NOMINAL_HEIGHT * s)}" fill="{CAT["shell & dev"]}" fill-opacity="0.8"/>')
        if after != held:
            old = oy - level("horizon", held) * s
            svg.add(f'<line x1="{num(ox)}" y1="{num(old)}" x2="{num(ox + 180)}" y2="{num(old)}" stroke="{DIM}" '
                    f'stroke-dasharray="4 3"/>')
        hy = oy - level("horizon", after) * s
        svg.add(f'<line x1="{num(ox)}" y1="{num(hy)}" x2="{num(ox + 180)}" y2="{num(hy)}" stroke="{GRID}" '
                f'stroke-width="2"/>')
        svg.text(ox + 186, hy + 4, f"horizon {g(level('horizon', after))}", 11, TEXT)
        if new is None:
            text = f"the horizon is set at 18·(F+{g(HORIZON_PITCHES)}) = {g(level('horizon', held))}"
        elif after == held:
            gap = level("horizon", held) - ground_top(new)
            text = f"its band ends {g(gap)} below the horizon: nothing moves"
        else:
            gap = level("horizon", held) - ground_top(new)
            text = (f"its band would end {g(gap)} below, within {g(HORIZON_CLEARANCE)}: the horizon and deck "
                    f"rise {g(level('horizon', after) - level('horizon', held))}")
        svg.para(ox, oy + 30, text, 250, 12, DIM)


def views_row(svg, y):
    """The same frame seen from above and from below."""
    (x0, z0, x1, z1) = (-20.0, -16.0, 20.0, 16.0)
    v = View(svg, 250, y + 70, 1.5)
    for name in reversed(BELOW):
        plate(v, x0, z0, x1, z1, level(name, 0))
    v.floor(x0, z0, x1, z1, 8.0)
    for name in ("ground", *BELOW):
        stratum_label(svg, v.p(x1, level(name, 0) + LABEL_LIFT, z0), name)
    svg.text(250, y + 315, "from above: the floor stays opaque; the plates show past its near edges", 12, DIM,
             anchor="middle")
    b = Below(svg, 720, y + 260, 1.5)
    segs = []
    for k in range(int(x0), int(x1) + 1, 8):
        segs.append(((k, 0, z0), (k, 0, z1)))
    for k in range(int(z0), int(z1) + 1, 8):
        segs.append(((x0, 0, k), (x1, 0, k)))
    b.segments(segs, GRID, 0.6)
    for name in BELOW:
        plate(b, x0, z0, x1, z1, level(name, 0))
    for name in BELOW:
        stratum_label(svg, b.p(x1, level(name, 0), z0), name)
    svg.text(720, y + 315, "from below, in fly mode: only the floor's grid is drawn; the plates read as sheets",
             12, DIM, anchor="middle")


def sheet_strata():
    svg = Svg(1000, 2000)
    header(svg, "Strata", [
        "Height orders the landscape from data at rest below to leaving the host above. The frame marks where "
        "each stratum stands before the viewer draws anything to stand in it; of the six, only the ground "
        "holds anything yet (ADR-308)."])
    top = 102
    frame(svg, 16, top, 968, 760, "The frame around a landscape",
          "Six processes on one floor (F = 0), heights to scale. Each stratum's label stands at the floor's "
          f"rightmost corner in view, whole and {g(STRATUM_EDGE)} points clear of every edge, and gives way to "
          "tower and hull labels; one the floor hides is not drawn.")
    frame_view(svg, top + 50)
    y = top + 772
    frame(svg, 16, y, 968, 430, "Heights in floor pitches",
          f"Levels from the floor pitch, {g(FLOOR_HEIGHT)}, and the highest floor F. The dashed brackets are the "
          "ground's band, and the deck's line marks a level nothing draws yet.")
    heights_row(svg, y)
    y += 442
    frame(svg, 16, y, 968, 380, "The held horizon",
          "Set at each full layout from its highest floor, so clouds on the deck will keep their height; a "
          f"newcomer moves it only when its band would come within {g(HORIZON_CLEARANCE)} of it.")
    held_row(svg, y)
    y += 392
    frame(svg, 16, y, 968, 335, "From above and from below")
    views_row(svg, y)
    y += 347
    strata = [grp for grp in legend_groups() if grp[1] == "Strata"]
    end = legend_strip(svg, y, "In the legend: Strata", strata, k=1.6, cols=3,
                       note=f"Under the categories, top to bottom, outlined in grid colour as the scene outlines each level; "
                            f"a stratum {NOT_DRAWN} is dimmed beside an empty swatch, and the ground's and bedrock's "
                            "are filled in the floor's colour. What each holds is on its label in the scene.")
    svg.h = end + 16
    return svg
