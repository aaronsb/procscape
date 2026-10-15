"""The layout ADR-305's family sheets share: a header, an overview, rows of an object in place
and close up, and the legend rows the family adds."""

from .values import DIM, TEXT
from .svg import Svg, frame, header


def family_sheet(title, intro, overview, rows, legend, overview_h=470, row_h=300):
    """`overview(svg, y)` draws inside the first frame; each row is (title, caption, draw) with
    `draw(svg, y)`; `legend` is a list of (name, icon) with `icon(svg, x, y)`."""
    h = 84 + overview_h + 12 + len(rows) * (row_h + 12) + 82
    svg = Svg(1440, h)
    header(svg, title, [intro])
    y = 84
    frame(svg, 16, y, 1408, overview_h, overview[0], overview[1])
    overview[2](svg, y)
    y += overview_h + 12
    for rt, cap, draw in rows:
        frame(svg, 16, y, 1408, row_h, rt, cap)
        draw(svg, y)
        y += row_h + 12
    frame(svg, 16, y, 1408, 70, "Legend rows this family adds")
    for i, (name, icon) in enumerate(legend):
        x = 50 + i * 270
        icon(svg, x, y + 50)
        svg.text(x + 16, y + 54, name, 12, TEXT)
    return svg


def note(svg, x, y, lines, size=12, fill=DIM):
    for i, line in enumerate(lines):
        svg.text(x, y + i * size * 1.4, line, size, fill)
