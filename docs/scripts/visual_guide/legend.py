"""The in-app legend panel and its swatches as legend.rs paints them."""

import math
from .values import (
    ARROW_INK, BALL_ICON, CATEGORIES, CLASS_NAMES, DIM, DRAWN, FLOOR_ALBEDO, GRID, KINDS, LEGEND_EDGE,
    LEGEND_FILL, LEGEND_FONT, LEGEND_PERIOD, LEGEND_SWATCH, MARKS, MARK_GROUND, NOT_DRAWN, ROLES, STRATA_DIM,
    STEEL, STRATA_NOTE_FONT, STRATUM_NAMES, SWATCH_OUTLINE, TERM_CLOUD_GREY, TEXT,
)
from .colour import bus_ink
from .svg import frame, num, wrap


def clip(x1, y1, x2, y2, r):
    """A segment clipped to the rectangle r = (left, top, right, bottom), or None."""
    t0, t1 = 0.0, 1.0
    dx, dy = x2 - x1, y2 - y1
    for p, q in ((-dx, x1 - r[0]), (dx, r[2] - x1), (-dy, y1 - r[1]), (dy, r[3] - y1)):
        if abs(p) < 1e-12:
            if q < 0:
                return None
            continue
        t = q / p
        if p < 0:
            t0 = max(t0, t)
        else:
            t1 = min(t1, t)
    if t0 > t1:
        return None
    return x1 + dx * t0, y1 + dy * t0, x1 + dx * t1, y1 + dy * t1


def swatch(svg, x, y, k, colour, pattern="solid", ink=None):
    """A legend swatch as legend.rs paints it, `k` sheet units per point: 10 points square,
    its pattern repeating every 4, and a grey outline."""
    size, period = LEGEND_SWATCH * k, LEGEND_PERIOD * k
    if pattern == "solid":
        svg.add(f'<rect x="{num(x, 1)}" y="{num(y, 1)}" width="{num(size, 1)}" height="{num(size, 1)}" '
                f'rx="{num(2 * k, 1)}" fill="{colour}" stroke="{SWATCH_OUTLINE}" stroke-width="{num(k, 2)}"/>')
        return
    r = (x, y, x + size, y + size)
    svg.add(f'<rect x="{num(x, 1)}" y="{num(y, 1)}" width="{num(size, 1)}" height="{num(size, 1)}" fill="{colour}"/>')
    segs, sw = [], 1.2 * k

    def diagonals(rising):
        t = -size
        while t < size:
            a = (x + t, y + size, x + t + size, y)
            if not rising:
                a = (a[0], y, a[2], y + size)
            segs.append(a)
            t += period

    if pattern == "diagonal":
        diagonals(True)
    elif pattern == "crosshatch":
        sw = 0.8 * k
        diagonals(True)
        diagonals(False)
    elif pattern == "vertical":
        xx = x + period / 2
        while xx < x + size:
            segs.append((xx, y, xx, y + size))
            xx += period
    elif pattern == "dots":
        yy = y + period / 2
        while yy < y + size:
            xx = x + period / 2
            while xx < x + size:
                svg.add(f'<circle cx="{num(xx, 1)}" cy="{num(yy, 1)}" r="{num(0.9 * k, 2)}" fill="{ink}"/>')
                xx += period
            yy += period
    for s in segs:
        c = clip(*s, r)
        if c:
            svg.add(f'<line x1="{num(c[0], 2)}" y1="{num(c[1], 2)}" x2="{num(c[2], 2)}" y2="{num(c[3], 2)}" '
                    f'stroke="{ink}" stroke-width="{num(sw, 2)}"/>')
    svg.add(f'<rect x="{num(x + k / 2, 2)}" y="{num(y + k / 2, 2)}" width="{num(size - k, 2)}" '
            f'height="{num(size - k, 2)}" fill="none" stroke="{SWATCH_OUTLINE}" stroke-width="{num(k, 2)}"/>')


def arrow_swatch(svg, x, y, k, two_way):
    """A direction row's swatch (legend.rs `arrow_row`): filled heads on the mark ground."""
    size = LEGEND_SWATCH * k
    svg.add(f'<rect x="{num(x, 1)}" y="{num(y, 1)}" width="{num(size, 1)}" height="{num(size, 1)}" fill="{MARK_GROUND}"/>')
    cx, cy, h = x + size / 2, y + size / 2, size * 0.32

    def hd(tip, base):
        pts = [(cx + tip * k, cy), (cx + base * k, cy - h), (cx + base * k, cy + h)]
        svg.add(f'<polygon points="{" ".join(f"{num(a, 2)},{num(b, 2)}" for a, b in pts)}" fill="{ARROW_INK}"/>')

    if two_way:
        hd(4.5, 1.0)
        hd(-4.5, -1.0)
    else:
        hd(3.0, -3.0)


def stratum_swatch(svg, x, y, k, drawn):
    """A Strata row's swatch (strata.rs `legend_rows`): square, outlined in grid colour as the
    scene outlines a level, filled in the floor's colour only for a stratum whose objects are
    drawn."""
    size = LEGEND_SWATCH * k
    fill = FLOOR_ALBEDO if drawn else "none"
    svg.add(f'<rect x="{num(x + k / 2, 2)}" y="{num(y + k / 2, 2)}" width="{num(size - k, 2)}" '
            f'height="{num(size - k, 2)}" fill="{fill}" stroke="{GRID}" stroke-width="{num(k, 2)}"/>')


def terminal_icon(svg, x, y, k, cls):
    """A terminal class's icon (legend.rs `terminal_icon`): a filled circle on a stub, a dashed
    square, or grey lobes, `k` sheet units per point."""
    size = LEGEND_SWATCH * k
    cx, cy = x + size / 2, y + size / 2
    if cls == "listening":
        svg.add(f'<line x1="{num(x, 2)}" y1="{num(cy, 2)}" x2="{num(cx, 2)}" y2="{num(cy, 2)}" '
                f'stroke="{MARK_GROUND}" stroke-width="{num(3 * k, 2)}"/>'
                f'<circle cx="{num(cx + k, 2)}" cy="{num(cy, 2)}" r="{num(4 * k, 2)}" fill="{BALL_ICON}"/>')
    elif cls == "unpaired":
        svg.add(f'<rect x="{num(x + k, 2)}" y="{num(y + k, 2)}" width="{num(size - 2 * k, 2)}" '
                f'height="{num(size - 2 * k, 2)}" fill="none" stroke="{bus_ink(MARK_GROUND)}" '
                f'stroke-width="{num(1.4 * k, 2)}" stroke-dasharray="{num(3 * k, 2)} {num(2 * k, 2)}"/>')
    else:
        for dx, dy, r in ((-2.0, 1.0, 3.2), (2.2, 0.5, 3.4), (0.0, -1.5, 3.0)):
            svg.add(f'<circle cx="{num(cx + dx * k, 2)}" cy="{num(cy + dy * k, 2)}" r="{num(r * k, 2)}" '
                    f'fill="{TERM_CLOUD_GREY}" fill-opacity="0.67"/>')


def firmware_icon(svg, x, y, k, tpm):
    """A piece of firmware's icon (legend.rs `firmware_icon`): a tablet seen edge on, a flat
    steel bar, or the TPM's cube, a steel square."""
    size = LEGEND_SWATCH * k
    h = size if tpm else 3 * k
    svg.add(f'<rect x="{num(x, 2)}" y="{num(y + (size - h) / 2, 2)}" width="{num(size, 2)}" '
            f'height="{num(h, 2)}" fill="{STEEL}"/>')


# An illustrative landscape count for the off-host row, which the viewer fills from its data.
OFF_HOST_EXAMPLE = 37


def legend_groups():
    """The legend's groups as legend.rs lays them out: (column, title, rows); each row is
    (kind, colour, pattern, ink, name)."""
    ground_ink = bus_ink(MARK_GROUND)
    processes = [("swatch", c, "solid", None, name) for name, c in CATEGORIES]
    memory = [("swatch", c, "solid", None, name) for name, c in ROLES]
    marked = [("swatch", MARK_GROUND, p, ink, name) for name, p, ink in MARKS]
    buses = [("swatch", MARK_GROUND, p, ground_ink, name) for name, p, _ in KINDS]
    buses += [("arrow", None, False, None, "pipe: one way"), ("arrow", None, True, None, "socket: both ways"),
              ("inferred", MARK_GROUND, "dots", ground_ink, "inferred: no marks")]
    terminals = [("terminal", None, cls, None, name)
                 for cls, name in zip(("listening", "unpaired", "unplaced"), CLASS_NAMES)]
    terminals.append(("blank", None, None, None, f"off host ×{OFF_HOST_EXAMPLE}"))
    strata = [("stratum", None, name in DRAWN, None, name) for name in STRATUM_NAMES]
    strata.append(("note", None, None, None, f"dimmed: {NOT_DRAWN}"))
    firmware = [("firmware", None, False, None, "firmware tablet"), ("firmware", None, True, None, "TPM")]
    return [(0, "Processes", processes), (1, "Memory", memory), (1, "Marked", marked), (1, "Buses", buses),
            (1, "Terminals", terminals), (0, "Strata", strata), (0, "Firmware", firmware)]


def legend_row(svg, x, y, k, row, size=LEGEND_FONT):
    kind, colour, pattern, ink, name = row
    if kind == "note":
        svg.text(x, y + 8 * k, name, round(STRATA_NOTE_FONT * k, 1), STRATA_DIM, extra=' font-style="italic"')
        return
    if kind == "arrow":
        arrow_swatch(svg, x, y, k, pattern)
    elif kind == "terminal":
        terminal_icon(svg, x, y, k, pattern)
    elif kind == "stratum":
        stratum_swatch(svg, x, y, k, pattern)
    elif kind == "firmware":
        firmware_icon(svg, x, y, k, pattern)
    elif kind != "blank":
        swatch(svg, x, y, k, colour, pattern, ink)
    dim = kind == "stratum" and not pattern
    svg.text(x + 18 * k, y + 9 * k, name, round(size * k, 1), STRATA_DIM if dim else TEXT)


ROW_PT = 15  # one legend row in points: a 13-point line and 2 of spacing
GROUP_GAP_PT = 4


COLUMN_PT = (131, 136)


def legend_size(k):
    """The legend panel's width and height at `k` sheet units per point."""
    rows_in, groups_in = {0: 0, 1: 0}, {0: 0, 1: 0}
    for col, _, rows in legend_groups():
        rows_in[col] += 1 + len(rows)
        groups_in[col] += 1
    height = 8 + max(rows_in[c] * ROW_PT + (groups_in[c] - 1) * GROUP_GAP_PT for c in (0, 1)) + 6
    width = 8 + COLUMN_PT[0] + 12 + COLUMN_PT[1] + 8
    return width * k, height * k


def legend_panel(svg, x, y, k):
    """The legend panel (legend.rs `legend`) at `k` sheet units per point; returns its size."""
    groups = legend_groups()
    col_w = COLUMN_PT
    width, height = (d / k for d in legend_size(k))
    svg.add(f'<rect x="{num(x, 1)}" y="{num(y, 1)}" width="{num(width * k, 1)}" height="{num(height * k, 1)}" '
            f'rx="{num(4 * k, 1)}" fill="{LEGEND_FILL}" fill-opacity="0.78" stroke="{LEGEND_EDGE}" '
            f'stroke-width="{num(k, 2)}"/>')
    cursor = {0: y + 8 * k, 1: y + 8 * k}
    seen = set()
    places = {}
    for col, title, rows in groups:
        cx = x + (8 + (col_w[0] + 12 if col else 0)) * k
        if col in seen:
            cursor[col] += GROUP_GAP_PT * k
        seen.add(col)
        svg.text(cx, cursor[col] + 10 * k, title, round(LEGEND_FONT * k, 1), TEXT, weight="bold")
        top = cursor[col]
        cursor[col] += ROW_PT * k
        for row in rows:
            legend_row(svg, cx, cursor[col] + 1.5 * k, k, row)
            cursor[col] += ROW_PT * k
        places[title] = (cx, top, cursor[col])
    return width * k, height * k, places


def legend_strip(svg, y, title, groups, k=1.6, cols=4, note=None):
    """A strip of legend rows as the app paints them, enlarged `k` times, and a note under them."""
    rows = [row for _, _, rs in groups for row in rs]
    per = math.ceil(len(rows) / cols)
    notes = wrap(note, svg.w - 68, 12) if note else []
    h = 46 + per * ROW_PT * k + 10 + len(notes) * 16
    frame(svg, 16, y, svg.w - 32, h, title)
    colw = (svg.w - 64) / cols
    for i, row in enumerate(rows):
        c, r = divmod(i, per)
        legend_row(svg, 34 + c * colw, y + 40 + r * ROW_PT * k, k, row)
    svg.lines(34, y + 52 + per * ROW_PT * k, notes, 12, DIM, lead=16)
    return y + h


def legend_grid(svg, x, y, rows, k, cols, colw):
    per = math.ceil(len(rows) / cols)
    for i, row in enumerate(rows):
        c, r = divmod(i, per)
        legend_row(svg, x + c * colw, y + r * ROW_PT * k, k, row)
