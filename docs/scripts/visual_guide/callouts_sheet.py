"""ADR-307's concept sheet: an inspector panel that follows its object, tied to the geometry by
#40's hairline callouts, on a tower's card, at a cloud vertex, and in the page inspector."""

from .values import CAT, DIM, GRID, LEGEND_EDGE, LEGEND_FILL, ROLE, TEXT
from .colour import bus_colour, card_colour, lit
from .svg import Svg, View, callout, frame, header, num
from .model import Tower, sample_map, scene, trunk_width
from .draw import band, draw_tower
from .kit import REF, card_point
from .solids import STEEL, ball, beam_path_as_first_decided, beam_width, callout40, cloud, hairline, panel, vertex
from .adr_sheets import portal


def card_panel(svg, v, t, card, x, y, side_note=None):
    """A card's inspector beside the tower, its callout from the card's +z face."""
    rows = [("object", "libc.so.6"), ("role", "code + read-only"), ("size", "2.1 MiB"),
            ("address", "7f3a…2000–7f3a…3a00"), ("resident", "1.4 MiB")]
    colour = CAT[t.category]
    h = panel(svg, x, y, 250, "card · claude", rows, colour, foot="maps, read 0.4 s ago")
    callout40(svg, card_point(v, t, card, "z", 0.5, 0.5), (x, y + 26), 250, colour)
    return h


def endpoint_panel(svg, anchor, x, y):
    rows = [("protocol", "tcp"), ("address", "203.0.113.7"), ("port", "443"),
            ("processes", "claude ×3, firefox ×1"), ("cloud", "port 443")]
    h = panel(svg, x, y, 250, "endpoint", rows, STEEL, foot="/proc/PID/net/tcp, scan 2 s ago")
    callout40(svg, anchor, (x, y + 26), 250, STEEL)
    return h


def overview(svg, y):
    v = View(svg, 380, y + 420, 11)
    v.floor(-6, -6, 16, 8, 2.4)
    ts = scene([Tower(0, 0, "shell & dev", sample_map(11, 6), "claude"),
                Tower(9.6, 0, "apps", sample_map(5, 9), "konsole")], REF)
    band(v, [(ts[0].x + ts[0].half, ts[0].port_y, 0), (4.6, ts[0].port_y, 0), (4.6, 0.15, 0),
             (ts[1].x - ts[1].half - 0.4, 0.15, 0), (ts[1].x - ts[1].half - 0.4, ts[1].port_y, 0),
             (ts[1].x - ts[1].half, ts[1].port_y, 0)], bus_colour("apps"), "vertical", arrows="two", rounded=False)
    for t in ts:
        draw_tower(v, t)
    t = ts[0]
    path = beam_path_as_first_decided(t, t.port_y + 18)  # frozen with ADR-307
    band(v, path, bus_colour("shell & dev"), "dots", beam_width(3), lanes=3, rounded=False)
    spot_x, spot = path[-1][0], path[-1][2]
    origin = (-6.0, 1.0)
    cloud(v, [(0, 0), (1, 0), (1, 1)], 26, origin=origin)
    ends = [vertex((0, 0), 2, 2, origin), vertex((1, 0), 1, 3, origin), vertex((1, 1), 3, 1, origin)]
    for ex, ez in ends:
        hairline(v, (spot_x, t.port_y + 18, spot), (ex, 26, ez), CAT["shell & dev"])
        ball(v, ex, 26, ez, 0.35, STEEL)
    card_panel(svg, v, t, t.cards[3], 620, y + 330)
    ex, ez = ends[1]
    endpoint_panel(svg, v.p(ex, 26.5, ez), 620, y + 90)
    # hover: the header line only, on the terminal bus
    hx, hy = v.p(4.6, 0.2, 0)
    svg.add(f'<rect x="{num(hx - 150, 1)}" y="{num(hy + 50, 1)}" width="170" height="24" rx="3" '
            f'fill="{LEGEND_FILL}" stroke="{LEGEND_EDGE}"/>')
    svg.text(hx - 140, hy + 66, "terminal · konsole ↔ claude", 11, CAT["apps"])
    callout40(svg, (hx, hy), (hx + 20, hy + 50), -0.1, CAT["apps"])
    svg.text(950, y + 120, "A click opens the whole panel; hover shows only its", 12)
    svg.text(950, y + 138, "header line. One panel follows the last click; up to four", 12)
    svg.text(950, y + 156, "more stay pinned, and any can dock to the window's side.", 12)
    svg.text(950, y + 196, "Every panel: header with the legend icon and the", 12, DIM)
    svg.text(950, y + 214, "stratum; facts, label left and value right; relations,", 12, DIM)
    svg.text(950, y + 232, "each a link to the object at its other end; and a", 12, DIM)
    svg.text(950, y + 250, "source line naming the read and its age.", 12, DIM)


def callout_row(svg, y):
    """#40's leader, enlarged, with its parts named."""
    ax, ay = 230, y + 200
    lx, ly = 420, y + 110
    svg.add(f'<rect x="{lx}" y="{ly - 26}" width="260" height="70" rx="3" fill="{LEGEND_FILL}" '
            f'stroke="{LEGEND_EDGE}"/>')
    svg.text(lx + 24, ly - 8, "card · claude", 12, CAT["shell & dev"], weight="bold")
    svg.add(f'<rect x="{lx + 8}" y="{ly - 17}" width="10" height="10" fill="{CAT["shell & dev"]}"/>')
    callout40(svg, (ax, ay), (lx, ly), 260, CAT["shell & dev"])
    callout(svg, (ax, ay), (60, y + 250), "the dot, on the anchor")
    callout(svg, (ax + 5, ay), (300, y + 250), "a short horizontal tail")
    callout(svg, (lx - (ay - ly) / 2, (ay + ly) / 2), (500, y + 220), "a run at 45° (or 60°)")
    callout(svg, (lx + 200, ly), (720, y + 250), "the landing: under the panel's header")
    svg.text(60, y + 290, "1 px, the object's colour at reduced opacity; placed with labels by labels.rs, so leaders "
             "neither cross nor cover labels (#40).", 12, DIM)
    # anchors per geometry
    svg.text(820, y + 76, "Anchors, read from the geometry every frame", 13, weight="bold")
    rows = ["a card: the centre of its face nearest the camera", "a region in a card: its share of the card's height",
            "a bus or beam: the centreline point nearest the click", "an endpoint: its cloud vertex",
            "a terminal, device, core or gate: its top vertex or face", "a dais or slab: its top face's nearest corner"]
    for i, r in enumerate(rows):
        svg.text(830, y + 104 + i * 22, "· " + r, 12)


def follow_row(svg, y):
    """The dead zone, an anchor behind a tower, and an anchor that left the view."""
    for k, (title, note) in enumerate((("dead zone", "the anchor moves inside the circle: the panel holds still"),
                                       ("hidden", "the anchor is behind a tower: the hidden run is dashed"),
                                       ("off the view", "the panel moves to the edge; its leader points where the object went"))):
        x0 = 40 + k * 460
        svg.text(x0, y + 74, title, 13, weight="bold")
        svg.text(x0, y + 94, note, 11, DIM)
        if k == 0:
            svg.add(f'<circle cx="{x0 + 90}" cy="{y + 210}" r="22" fill="none" stroke="{GRID}" stroke-dasharray="3 3"/>')
            svg.add(f'<circle cx="{x0 + 100}" cy="{y + 214}" r="2.4" fill="{TEXT}" fill-opacity="0.4"/>')
            panel(svg, x0 + 190, y + 120, 200, "card · claude", [("size", "2.1 MiB")], CAT["shell & dev"])
            callout40(svg, (x0 + 90, y + 210), (x0 + 190, y + 146), 200, CAT["shell & dev"])
        elif k == 1:
            v = View(svg, x0 + 130, y + 250, 8)
            v.floor(-4, -4, 4, 4, 2)
            hairline(v, (-1.5, 2, -1.5), (-1.5, 2, -1.5), STEEL)
            ax, ay = v.p(-2.2, 3, -2.2)
            t = scene([Tower(0, 0, "apps", sample_map(5, 6))], REF)[0]
            draw_tower(v, t, label=False)
            panel(svg, x0 + 230, y + 120, 180, "device · GPU", [("holders", "6")], CAT["graphics"])
            callout40(svg, (ax, ay), (x0 + 230, y + 146), 180, CAT["graphics"], dashed_to=True)
        else:
            svg.add(f'<rect x="{x0}" y="{y + 110}" width="400" height="170" fill="none" stroke="{GRID}"/>')
            panel(svg, x0 + 210, y + 150, 180, "endpoint", [("port", "443")], STEEL)
            svg.add(f'<line x1="{x0 + 300}" y1="{y + 150}" x2="{x0 + 330}" y2="{y + 112}" stroke="{STEEL}"/>')
            svg.add(f'<polygon points="{x0 + 333},{y + 108} {x0 + 322},{y + 114} {x0 + 331},{y + 120}" fill="{STEEL}"/>')
            svg.text(x0 + 340, y + 106, "↗ above the view", 11, DIM)


def page_row(svg, y):
    """The page inspector: a region row calls out its place on its card."""
    v = View(svg, 230, y + 230, 13)
    v.floor(-3.5, -3.5, 3.5, 3.5, 3.5)
    t = scene([Tower(0, 0, "shell & dev", sample_map(11, 6), "claude")], REF)[0]
    draw_tower(v, t)
    card = next(c for c in t.cards[1:] if len(c.stripes) >= 4)
    px, py = 560, y + 70
    svg.add(f'<rect x="{px}" y="{py}" width="560" height="200" rx="3" fill="{LEGEND_FILL}" stroke="{LEGEND_EDGE}"/>')
    svg.text(px + 12, py + 20, "claude · memory (docked process inspector)", 12, CAT["shell & dev"], weight="bold")
    rows = [("55d1…4000", "claude", "read-only", "64 KiB"), ("55d1…5000", "[heap]", "heap", "4 MiB"),
            ("7f3a…0000", "libc.so.6", "read-only", "268 KiB"), ("7f3a…2000", "libc.so.6", "code", "2.1 MiB"),
            ("7f3a…3a00", "libc.so.6", "writable", "48 KiB"), ("7ffd…e000", "[stack]", "stack", "132 KiB")]
    for i, (addr, obj, role, size) in enumerate(rows):
        yy = py + 50 + i * 22
        if i == 3:
            svg.add(f'<rect x="{px + 4}" y="{yy - 15}" width="552" height="20" fill="{lit(ROLE["code"], 0.25)}"/>')
        svg.add(f'<rect x="{px + 12}" y="{yy - 10}" width="10" height="10" fill="{card_colour(role, "shell & dev")}"/>')
        for col, text in ((30, addr), (170, obj), (300, role), (470, size)):
            svg.text(px + col, yy, text, 11, TEXT)
    total = sum(n for _, _, n in card.stripes)
    below = sum(n for _, _, n in card.stripes[:1])
    up = (below + card.stripes[1][2] / 2) / total
    callout40(svg, card_point(v, t, card, "z", up, 0.6), (px, py + 50 + 3 * 22 - 4), -0.1, CAT["shell & dev"])
    svg.text(px, y + 296, "The leader ends on the region's stripe as drawn, from its slot and stripe, not its "
             "address share; a click pins the row.", 12, DIM)


def sheet_callouts():
    svg = Svg(1440, 1570)
    header(svg, "ADR-307 concept sheet: one inspector for every object", [
        "Inspecting opens a panel in screen space that stays beside its object, joined to the exact geometry by "
        "#40's hairline callouts. The same panel serves a card, a bus, an endpoint, a device and the page inspector."])
    y = 84
    frame(svg, 16, y, 1408, 520, "Two panels following their objects, and a hover",
          "A card of claude's tower, and the endpoint its beam reaches; hovering the terminal bus shows a header line.")
    overview(svg, y)
    y += 532
    frame(svg, 16, y, 1408, 320, "The callout", "Issue #40's leader, its parts named, and where it attaches.")
    callout_row(svg, y)
    y += 332
    frame(svg, 16, y, 1408, 300, "Following, hiding and leaving the view", None)
    follow_row(svg, y)
    y += 312
    frame(svg, 16, y, 1408, 310, "The page inspector",
          "The process inspector's memory section: a region row calls out its place on its card.")
    page_row(svg, y)
    return svg
