"""ADR-315's concept sheet: a process's connections off the host drawn as a steel line in the
sky family's language, beside a bus on the floor; the line through its collar and its fan of
curves to endpoints in a cloud; and the legend row."""

from .values import DIM, GRID, SELECTION, TEXT
from .colour import lit
from .svg import View, callout, num
from .model import Tower, at, port_in, port_out, sample_map, scene
from .draw import Route, draw_scene
from .kit import REF
from .solids import STEEL, ball, beam_path_as_first_decided, cloud, collar, cup, riser_spot, vertex
from .family import family_sheet, note

# The line's width in pixels: ADR-303's doubling rule on a hairline's 1.5 px, up to 3.
HAIR_PX = 1.5
# The scenes draw lines this much wider than decided, so a line still reads beside towers drawn
# at the sheet's scale; the count strip in `fan_row` draws the decided widths exactly.
SHEET_WIDEN = 0.6


def line_px(n):
    """The stub and riser's width for `n` connections off the host."""
    k = 0
    while (1 << (k + 1)) <= n:
        k += 1
    return min(2 * HAIR_PX, HAIR_PX * (1 + 0.25 * k))


def steel_line(v, points, px, colour=STEEL):
    """A line of constant width on screen, square-jointed, as a retained gizmo draws it."""
    v.svg.add(f'<polyline points="{v.pts(points)}" fill="none" stroke="{colour}" stroke-width="{num(px)}" '
              'stroke-linejoin="miter" stroke-linecap="butt"/>')


def fan_curve(a, b, steps=16):
    """A fan curve from the collar at `a` to an endpoint at `b`: a cubic leaving the collar
    straight up and reaching the endpoint from straight below."""
    h = (b[1] - a[1]) / 3
    p1, p2 = (a[0], a[1] + h, a[2]), (b[0], b[1] - h, b[2])
    out = []
    for i in range(steps + 1):
        t = i / steps
        u = 1 - t
        out.append(tuple(u ** 3 * a[k] + 3 * u * u * t * p1[k] + 3 * u * t * t * p2[k] + t ** 3 * b[k]
                         for k in range(3)))
    return out


def ground_overview(svg, y):
    """Two processes joined by a local socket's bus; the first also talks off the host."""
    v = View(svg, 470, y + 330, 15)
    a, b = scene([Tower(*at(0, 0), "shell & dev", sample_map(11, 6), "claude"),
                  Tower(*at(1, 0), "apps", sample_map(5, 9), "konsole")], REF)
    bus = Route(port_out(a) + port_in(b), "shell & dev", "network socket")
    draw_scene(v, [a, b], [bus], floor=(-6.0, -4.8, 14.4, 7.2, 4.8))
    top = a.port_y + 11.0
    path = beam_path_as_first_decided(a, top)
    steel_line(v, path, line_px(6) + SHEET_WIDEN)
    collar(v, path[-1][0], top, path[-1][2], STEEL)
    sx, sz = riser_spot(a.x, a.z)
    px, py = v.p(sx, top, sz)
    svg.text(px + 18, py - 2, "off host ×6", 12, STEEL)
    callout(svg, v.p(b.x - b.half - 1.2, 1.0, b.z), (900, y + 110),
            ["a bus: claude to konsole over a local socket. A swept",
             "band in the process's bus colour with its kind's",
             "pattern and marks, routed in the floor's trays",
             "(ADR-301, ADR-314). On-host relations, loopback TCP",
             "and local bridges included, stay buses."])
    callout(svg, v.p(path[1][0], path[1][1], (path[1][2] + path[0][2]) / 2), (900, y + 240),
            ["the stub: out of the +z face at mid-height, in the slot",
             "past the terminal row, along +z to the riser spot's",
             "depth, then along x to the spot. A line has no face",
             "to keep, so the jog goes; it still climbs in its slot",
             "where the run along x passes over a taller terminal."])
    callout(svg, v.p(sx, a.port_y + 7, sz), (900, y + 345),
            ["the riser: straight up from its riser spot (ADR-304),",
             "steel, a constant width on screen; not a band, no",
             "pattern, no direction marks, not routed"])
    callout(svg, v.p(sx - 0.6, top, sz), (40, y + 300),
            ["the collar at the horizon, unchanged: a steel",
             "frame, labelled with the count; the line goes",
             "on through it to its endpoints"])
    note(svg, 40, y + 470, ["Heights compressed: the horizon is 38 above the ground's tallest tower. "
                            "Steel is the sky family's colour: collars, uplinks, endpoints and clouds."], 11)


def fan_row(svg, y):
    """Two processes' lines through their collars, fanning to endpoints in clouds."""
    v = View(svg, 330, y + 285, 10.5)
    rise = 11.0
    v.poly([(-8, 0, -6), (12, 0, -6), (12, 0, 6.5), (-8, 0, 6.5)], lit(GRID, 0.6), extra=' fill-opacity="0.25"')
    v.polyline([(-8, 0, -6), (12, 0, -6), (12, 0, 6.5), (-8, 0, 6.5), (-8, 0, -6)], lit(GRID, 1.6), 1.0,
               ' stroke-dasharray="5 4"')
    big, small = (-4.8, -7.2), (12.0, -4.8)
    cloud(v, [(0, 0), (1, 0), (1, 1), (2, 1)], rise, origin=big)
    cloud(v, [(0, 0)], rise, origin=small)
    c1, c2 = (-2.0, 0.0, 3.0), (6.0, 0.0, 3.5)
    ends1 = [vertex((0, 0), 2, 2, big), vertex((1, 0), 1, 3, big), vertex((1, 1), 3, 1, big),
             vertex((2, 1), 2, 2, big)]
    ends2 = [vertex((2, 1), 2, 2, big), vertex((0, 0), 2, 2, small)]
    for c, n in ((c1, 6), (c2, 2)):
        steel_line(v, [(c[0], -3.5, c[2]), (c[0], 0.0, c[2])], line_px(n) + SHEET_WIDEN)
    for c, ends in ((c1, ends1), (c2, ends2)):
        for ex, ez in ends:
            steel_line(v, fan_curve((c[0], 0.15, c[2]), (ex, rise, ez)), HAIR_PX + SHEET_WIDEN / 2)
    for c in (c1, c2):
        collar(v, c[0], 0.0, c[2], STEEL)
    for ex, ez in ends1 + ends2[1:]:
        ball(v, ex, rise, ez, 0.4, STEEL)
    cx, cz = vertex((0, 0), 1, 1, small)
    cup(v, cx, rise, cz, 1.0, STEEL)
    for org, text in ((big, "port 443"), (small, "port 22")):
        px, py = v.p(org[0], rise, org[1])
        svg.text(px, py - 8, text, 11, TEXT, anchor="middle")
    callout(svg, v.p(*fan_curve(c1, (ends1[1][0], rise, ends1[1][1]))[8]), (800, y + 90),
            ["the fan: one curve per endpoint (ADR-202), leaving the",
             "collar straight up and meeting its endpoint from below;",
             "steel, a hairline's width, the riser's language"])
    callout(svg, v.p(ends1[3][0], rise + 0.8, ends1[3][1]), (800, y + 170),
            ["two processes reaching one endpoint meet at one ball,",
             "so convergence reads in the sky (ADR-304 decision 7)"])
    callout(svg, v.p(c2[0], -2.0, c2[2]), (800, y + 240),
            ["the riser's width carries the count: 1.5 px for one,",
             "stepping by ADR-303's doubling rule to 3 px at 16"])
    # The count's steps.
    for i, n in enumerate((1, 4, 16)):
        x = 820 + i * 120
        svg.add(f'<line x1="{x}" y1="{y + 290}" x2="{x}" y2="{y + 340}" stroke="{STEEL}" '
                f'stroke-width="{num(line_px(n))}"/>')
        svg.text(x, y + 356, f"×{n}: {num(line_px(n))} px", 11, DIM, anchor="middle")
    x = 1180
    svg.add(f'<line x1="{x}" y1="{y + 290}" x2="{x}" y2="{y + 340}" stroke="{SELECTION}" '
            f'stroke-width="{num(line_px(4) + 1)}"/>')
    svg.text(x, y + 356, "selected", 11, DIM, anchor="middle")
    note(svg, 40, y + 370, ["Heights compressed: the deck is 36 above the horizon. Before ADR-202's endpoints "
                            "are drawn, the line ends at its collar."], 11)


def icon_line(svg, x, y):
    svg.add(f'<line x1="{x}" y1="{y - 9}" x2="{x}" y2="{y + 4}" stroke="{STEEL}" stroke-width="1.6"/>'
            f'<rect x="{x - 5}" y="{y - 6}" width="10" height="2.5" fill="{STEEL}"/>')


def sheet_off_host():
    return family_sheet(
        "ADR-315 concept sheet: connections off the host are steel lines, not buses",
        "A process's connections to other machines leave it as one steel line, the colour of the collar, endpoints and "
        "clouds they lead to: out of its tower to its riser spot, up through its collar at the horizon, and on in one "
        "curve per endpoint. Buses on the floor keep their bands, colours, patterns and marks.",
        ("A bus beside an off-host line",
         "Both leave the same process; only the line leaves the host.", ground_overview),
        [("The line meets its endpoints in the clouds",
          "Above the collar, one curve per endpoint; shared endpoints gather lines from several processes.",
          fan_row)],
        [("off host ×N: the legend row, its icon a steel line through a collar", icon_line)],
        overview_h=500, row_h=390)
