"""ADR-310's concept sheet: one control panel of window shades at the window's left edge, the
legend's rows as filters, the panel folded to a strip, and one control's three routes in.

The panel is drawn at `K` sheet units per egui point, with the legend's own rows (legend.py)."""

from .values import (
    CATEGORIES, CAT, DIM, FLOOR_ALBEDO, GRID, KINDS, LEADER, LEGEND_EDGE, LEGEND_FILL, LEGEND_FONT,
    MARK_GROUND, PAGE, PANEL_EDGE, TEXT, TRUNK_AT,
)
from .colour import bus_colour, bus_ink, mix
from .svg import Svg, View, callout, frame, header, num, text_width
from .legend import legend_row
from .model import Tower, at, port_in, port_out, sample_map, scene
from .draw import band, draw_scene
from .kit import REF

# The panel's measures in egui points, as ADR-310 gives them.
PANEL_PT = 224
STRIP_PT = 24
MARGIN_PT = 12
HEAD_PT = 24
SHADE_PT = 19
ROW_PT = 15
PAD_PT = 8
# Sheet units per point for the panels.
K = 1.4
WINDOW = "#1b1b1b"
KEYCAP = "#2a3640"
HIDE = 0.35
# The categories the open panel shows hidden.
HIDDEN = {"kernel core", "other"}
# How much further toward the floor a bus with one end hidden is drawn (ADR-310 decision 5).
FAINT = 0.7


def keycap(svg, x_right, y_mid, key, k=K):
    """A key shown at the right of its row, its right edge at `x_right`."""
    w = max(12, text_width(key, 9) + 6) * k
    svg.add(f'<rect x="{num(x_right - w)}" y="{num(y_mid - 6.5 * k)}" width="{num(w)}" height="{num(13 * k)}" '
            f'rx="{num(2 * k)}" fill="{KEYCAP}" stroke="{PANEL_EDGE}" stroke-width="{num(0.8 * k)}"/>')
    svg.text(x_right - w / 2, y_mid + 3.3 * k, key, round(9 * k, 1), TEXT, anchor="middle")
    return w


def checkbox(svg, x, y_mid, on, k=K):
    s = 9 * k
    svg.add(f'<rect x="{num(x)}" y="{num(y_mid - s / 2)}" width="{num(s)}" height="{num(s)}" rx="{num(1.5 * k)}" '
            f'fill="none" stroke="{DIM}" stroke-width="{num(0.9 * k)}"/>')
    if on:
        pts = [(x + 2 * k, y_mid), (x + 3.8 * k, y_mid + 2.4 * k), (x + 7.2 * k, y_mid - 2.6 * k)]
        d = " ".join(f"{num(a)},{num(b)}" for a, b in pts)
        svg.add(f'<polyline points="{d}" fill="none" stroke="{TEXT}" stroke-width="{num(1.3 * k)}"/>')


def chevron(svg, x, y_mid, open_, k=K):
    if open_:
        pts = [(x, y_mid - 2 * k), (x + 6 * k, y_mid - 2 * k), (x + 3 * k, y_mid + 2.5 * k)]
    else:
        pts = [(x + 1 * k, y_mid - 3 * k), (x + 5.5 * k, y_mid), (x + 1 * k, y_mid + 3 * k)]
    d = " ".join(f"{num(a)},{num(b)}" for a, b in pts)
    svg.add(f'<polygon points="{d}" fill="{DIM}"/>')


def panel_box(svg, x, y, w, h, k=K):
    svg.add(f'<rect x="{num(x)}" y="{num(y)}" width="{num(w)}" height="{num(h)}" rx="{num(4 * k)}" '
            f'fill="{LEGEND_FILL}" fill-opacity="0.78" stroke="{LEGEND_EDGE}" stroke-width="{num(k)}"/>')


def swatch_row(name, colour):
    return ("swatch", colour, "solid", None, name)


def processes_rows():
    return [("filter", swatch_row(name, c), name not in HIDDEN) for name, c in CATEGORIES]


def layers_rows():
    keys = {"hulls": "H"}
    return [("toggle", name, True, keys.get(name)) for name in
            ("buses", "hulls", "terminals", "labels", "slabs", "strata frame")]


def buses_rows():
    ink = bus_ink(MARK_GROUND)
    rows = [("filter", ("swatch", MARK_GROUND, p, ink, name), True) for name, p, _ in KINDS]
    rows += [("describe", ("arrow", None, False, None, "pipe: one way")),
             ("describe", ("arrow", None, True, None, "socket: both ways")),
             ("describe", ("inferred", MARK_GROUND, "dots", ink, "inferred: no marks"))]
    return rows


def view_rows():
    return [("action", name, key) for name, key in
            (("Fly", "F"), ("Rearrange", "R"), ("Fit all", "Home"), ("Dock inspector", "I"),
             ("Clear selection", "Esc"), ("Fold panel", "N"))]


def shade_height(shade):
    _, open_, _, rows = shade
    return SHADE_PT + (len(rows) * ROW_PT + 4 if open_ else 0)


def panel_height(shades):
    return HEAD_PT + sum(shade_height(s) for s in shades) + PAD_PT


def draw_row(svg, x, x_right, y, row, k=K):
    """One row: `y` is the row's top."""
    kind = row[0]
    mid = y + 7.5 * k
    if kind == "filter":
        _, cells, shown = row
        if not shown:
            svg.add(f'<g opacity="{HIDE}">')
        legend_row(svg, x, y + 1.5 * k, k, cells)
        if not shown:
            svg.add("</g>")
        checkbox(svg, x_right - 9 * k, mid, shown, k)
    elif kind == "describe":
        legend_row(svg, x, y + 1.5 * k, k, row[1])
    elif kind == "toggle":
        _, name, on, key = row
        checkbox(svg, x, mid, on, k)
        svg.text(x + 15 * k, mid + 3.8 * k, name, round(LEGEND_FONT * k, 1), TEXT)
        if key:
            keycap(svg, x_right, mid, key, k)
    elif kind == "action":
        _, name, key = row
        svg.text(x, mid + 3.8 * k, name, round(LEGEND_FONT * k, 1), TEXT)
        keycap(svg, x_right, mid, key, k)
    elif kind == "stepper":
        _, name, value = row
        svg.text(x, mid + 3.8 * k, name, round(LEGEND_FONT * k, 1), TEXT)
        bx = x_right - 92 * k
        for i, label in enumerate(("−", str(value), "+")):
            cx = bx + i * 18 * k
            if i != 1:
                svg.add(f'<rect x="{num(cx)}" y="{num(mid - 6.5 * k)}" width="{num(14 * k)}" height="{num(13 * k)}" '
                        f'rx="{num(2 * k)}" fill="{KEYCAP}"/>')
            svg.text(cx + 7 * k, mid + 3.8 * k, label, round(LEGEND_FONT * k, 1), TEXT, anchor="middle")
        checkbox(svg, x_right - 29 * k, mid, False, k)
        svg.text(x_right, mid + 3.8 * k, "off", round(10 * k, 1), DIM, anchor="end")
    elif kind == "reserved":
        svg.add(f'<rect x="{num(x)}" y="{num(y + 1.5 * k)}" width="{num(x_right - x)}" height="{num(12 * k)}" '
                f'fill="none" stroke="{DIM}" stroke-width="{num(0.8 * k)}" stroke-dasharray="3 3"/>')
        svg.text(x + 4 * k, mid + 3.5 * k, row[1], round(10 * k, 1), DIM, extra=' font-style="italic"')


def draw_panel(svg, x, y, shades, k=K, title="Controls"):
    """The panel open, its shades in order; returns its rectangle."""
    w, h = PANEL_PT * k, panel_height(shades) * k
    panel_box(svg, x, y, w, h, k)
    inner, right = x + PAD_PT * k, x + w - PAD_PT * k
    svg.text(inner, y + 15.5 * k, title, round(12 * k, 1), TEXT, weight="bold")
    keycap(svg, right, y + 11 * k, "N", k)
    svg.text(right - 22 * k, y + 15.5 * k, "«", round(12 * k, 1), DIM, anchor="end")
    cy = y + HEAD_PT * k
    for name, open_, hidden, rows in shades:
        svg.add(f'<line x1="{num(x + 1)}" y1="{num(cy)}" x2="{num(x + w - 1)}" y2="{num(cy)}" '
                f'stroke="{LEGEND_EDGE}" stroke-width="{num(0.8 * k)}"/>')
        mid = cy + SHADE_PT * k / 2
        chevron(svg, inner, mid, open_, k)
        svg.text(inner + 11 * k, mid + 4 * k, name, round(LEGEND_FONT * k, 1), TEXT, weight="bold")
        if hidden:
            svg.text(right - (26 * k if open_ else 0), mid + 4 * k, f"{hidden} hidden", round(10 * k, 1), DIM,
                     anchor="end")
        if hidden and open_:
            svg.text(right, mid + 4 * k, "all", round(10 * k, 1), CAT["network"], anchor="end")
        cy += SHADE_PT * k
        if open_:
            for row in rows:
                draw_row(svg, inner + 2 * k, right, cy, row, k)
                cy += ROW_PT * k
            cy += 4 * k
    return (x, y, x + w, y + h)


def open_shades():
    hidden = sum(1 for n, _ in CATEGORIES if n in HIDDEN)
    closed = [(name, False, 0, []) for name in ("Buses", "Terminals", "Memory", "Strata", "Routing", "View")]
    return [("Layers", True, 0, layers_rows()), ("Processes", True, hidden, processes_rows()), *closed]


def window(svg, x, y, w, h):
    svg.add(f'<rect x="{num(x)}" y="{num(y)}" width="{num(w)}" height="{num(h)}" fill="{PAGE}" stroke="{GRID}"/>')


def dotted(svg, rect, colour=LEADER):
    x0, y0, x1, y1 = rect
    svg.add(f'<rect x="{num(x0)}" y="{num(y0)}" width="{num(x1 - x0)}" height="{num(y1 - y0)}" fill="none" '
            f'stroke="{colour}" stroke-width="1" stroke-dasharray="2 3"/>')


def inspector_stub(svg, x, y, title, w=170):
    """A small inspector panel, its title only; returns its rectangle."""
    h = 54
    svg.add(f'<rect x="{num(x)}" y="{num(y)}" width="{w}" height="{h}" rx="4" fill="{WINDOW}" stroke="{PANEL_EDGE}"/>')
    svg.add(f'<line x1="{num(x)}" y1="{num(y + 22)}" x2="{num(x + w)}" y2="{num(y + 22)}" stroke="{PANEL_EDGE}"/>')
    svg.text(x + w / 2, y + 15, title, 11, TEXT, anchor="middle")
    svg.text(x + 8, y + 40, "PID 790 · Parent 1 · …", 10.5, DIM)
    return (x, y, x + w, y + h)


def open_frame(svg, top):
    frame(svg, 16, top, 908, 812, "The panel open: Layers and Processes expanded, the other shades closed",
          "One column at the window's top left, 12 px in, in the legend's place. Two categories are hidden: "
          "their rows fade and their boxes empty, and the header says so, open or closed.")
    wx, wy, ww, wh = 32, top + 70, 876, 726
    window(svg, wx, wy, ww, wh)
    m = MARGIN_PT * K
    rect = draw_panel(svg, wx + m, wy + m, open_shades())
    systemd, sshd, kworker, *rest = scene([
        Tower(*at(0, 0), "services", sample_map(3, 14), "systemd"),
        Tower(*at(1, 0), "network", sample_map(5, 10), "sshd"),
        Tower(*at(2, 0), "kernel core", None, "kworker/2:1"),
        Tower(*at(0, 1), "apps", sample_map(7, 30), "firefox"),
        Tower(*at(1, 1), "shell & dev", sample_map(11, 5), "bash"),
        Tower(*at(2, 1), "media", sample_map(13, 16), "pipewire"),
    ], REF)
    v = View(svg, wx + 640, wy + 200, 7.5)
    svg.clip(rect[2] + 6, wy + 1, wx + ww - rect[2] - 7, wh - 2)
    v.floor(-6, -8, 26, 22, 4.8)
    # Both ends shown: drawn as ever. One end hidden (kworker): faint, ending at its box.
    band(v, port_out(systemd) + port_in(sshd), bus_colour("services"), "solid", arrows="two", rounded=False)
    faint = mix(bus_colour("network"), FLOOR_ALBEDO, FAINT)
    end = (kworker.x - kworker.half, sshd.port_y, kworker.z)
    band(v, port_out(sshd, 0.6) + [(end[0] - 0.4, 0.15, end[2] + 0.6), (end[0] - 0.4, end[1], end[2] + 0.6),
                                  (end[0], end[1], end[2] + 0.6)], faint, "dots", arrows="two", rounded=False)
    draw_scene(v, [systemd, sshd, *rest])
    svg.unclip()
    callout(svg, v.p((sshd.x + sshd.half + end[0]) / 2, 0.15, end[2] + 0.6), (800, wy + 150),
            ["faint: one end", "hidden"], size=10.5, fill=DIM)
    gap = at(2, 0)
    gx, gy = v.p(gap[0], 0, gap[1])
    svg.add(f'<ellipse cx="{num(gx)}" cy="{num(gy)}" rx="22" ry="11" fill="none" stroke="{LEADER}" '
            f'stroke-dasharray="2 3"/>')
    callout(svg, (gx + 10, gy + 9), (765, gy + 100), ["kworker/2:1, hidden", "with kernel core:",
                                                      "its place stays empty;", "sshd's bus to it stays,",
                                                      "faint, ending there"], size=10.5, fill=DIM)
    dotted(svg, (rect[0] - 4, rect[1] - 4, rect[2] + 4, rect[3] + 4))
    # An object out of view to the left: its panel stands beside the reserved area.
    ix = rect[2] + 4 + 12 * 0.8
    ins = inspector_stub(svg, ix + 14, wy + 440, "sshd · 790")
    ly = ins[1] + 14 * 0.8
    tip = rect[2] + 6
    svg.add(f'<line x1="{num(ins[0])}" y1="{num(ly)}" x2="{num(tip + 8)}" y2="{num(ly)}" stroke="{CAT["network"]}" '
            f'stroke-opacity="0.9" stroke-width="1.2"/>')
    svg.add(f'<polygon points="{num(tip)},{num(ly)} {num(tip + 10)},{num(ly - 4.5)} {num(tip + 10)},{num(ly + 4.5)}" '
            f'fill="{CAT["network"]}"/>')
    svg.lines(ins[0], ins[3] + 18, [
        "the panel's measured rectangle is reserved:",
        "an inspector panel whose object left the view",
        "stands beside it, its arrowhead at its edge,",
        "and labels are not drawn under it",
    ], 11, DIM, lead=15)
    svg.lines(rect[2] + 30, wy + 622, [
        "Layers: whole layers; H hides every hull and its label, in orbit and in flight",
        "Processes: each category row a filter; a hidden category takes its towers'",
        "labels, terminals and hulls; a bus to a tower still shown stays, faint,",
        "ending where the hidden tower stood; a bus between hidden towers is hidden",
        "nothing else moves; what is drawn, faint or not, can be picked",
        "closed shades keep their state; a header counts what its rows hide",
    ], 11, TEXT, lead=16)


def folded_frame(svg, top):
    frame(svg, 940, top, 484, 812, "Folded to a strip",
          "N, or the header's button, folds the panel to a strip 24 pt wide; N again opens it as it was.")
    wx, wy, ww, wh = 956, top + 70, 452, 726
    window(svg, wx, wy, ww, wh)
    m = MARGIN_PT * K
    x, y, w, h = wx + m, wy + m, STRIP_PT * K, wh - 2 * m
    panel_box(svg, x, y, w, h)
    svg.text(x + w / 2, y + 17 * K, "»", round(12 * K, 1), DIM, anchor="middle")
    keycap(svg, x + w - 4 * K, y + 34 * K, "N")
    svg.add(f'<circle cx="{num(x + w / 2)}" cy="{num(y + 56 * K)}" r="{num(3.5 * K)}" fill="{CAT["storage"]}"/>')
    svg.text(x + w / 2, y + 72 * K, "2", round(10 * K, 1), DIM, anchor="middle")
    dotted(svg, (x - 4, y - 4, x + w + 4, y + h + 4))
    svg.lines(x + w + 26, y + 40, [
        "the strip holds the button and key that open",
        "the panel, and a mark with a count while any",
        "filter hides anything, so a folded panel never",
        "hides a filter silently",
        "",
        "the strip is reserved as the open panel is:",
        "the inspector and labels keep off it",
    ], 11, TEXT, lead=16)


def shades_frame(svg, top):
    frame(svg, 16, top, 1408, 290, "Shades opened alone: Buses, Routing and View",
          "Rows naming a class of drawn objects filter; rows naming a colour, a mark or a count describe and "
          "have no box. Routing and View show each control's key at its right.")
    y = top + 62
    buses = draw_panel(svg, 40, y, [("Buses", True, 0, buses_rows())], title="Controls")
    routing = [("Routing", True, 0, [("stepper", "Trunks at", TRUNK_AT),
                                     ("reserved", "Bundled routes: reserved, not drawn")])]
    r = draw_panel(svg, buses[2] + 40, y, routing)
    svg.lines(r[0], r[3] + 22, [
        "Trunks at: --trunk-at's value, kept between runs;",
        "--trunk-at and the dev socket's trunks set it for",
        "one run without saving",
    ], 11, DIM, lead=15)
    view = draw_panel(svg, r[2] + 40, y, [("View", True, 0, view_rows())])
    svg.lines(view[2] + 30, y + 20, [
        "the actions keep their keys:",
        "Home is new, as fit all;",
        "I keeps ADR-309's rule",
    ], 11, DIM, lead=15)


def box(svg, x, y, w, h, lines_, stroke=PANEL_EDGE, dash=False):
    d = ' stroke-dasharray="4 3"' if dash else ""
    svg.add(f'<rect x="{num(x)}" y="{num(y)}" width="{w}" height="{h}" rx="4" fill="{WINDOW}" stroke="{stroke}"{d}/>')
    svg.lines(x + 10, y + 18, lines_, 11, TEXT, lead=15)
    return (x, y, x + w, y + h)


def arrow_to(svg, a, b, colour=LEADER, dash=False):
    (x1, y1), (x2, y2) = a, b
    d = ' stroke-dasharray="4 3"' if dash else ""
    svg.add(f'<line x1="{num(x1)}" y1="{num(y1)}" x2="{num(x2 - 8)}" y2="{num(y2)}" stroke="{colour}" '
            f'stroke-width="1.2"{d}/>')
    svg.add(f'<polygon points="{num(x2)},{num(y2)} {num(x2 - 9)},{num(y2 - 4)} {num(x2 - 9)},{num(y2 + 4)}" '
            f'fill="{colour}"/>')


def routes_frame(svg, top):
    frame(svg, 16, top, 1408, 300, "One control, three routes in",
          "Each control is one value in a resource owned by what it governs, named by one id. The panel, its key "
          "and the dev socket set the same value; only the panel and keys are saved.")
    y = top + 70
    src = [box(svg, 40, y, 300, 40, ["panel: Layers ▸ Hulls, its box"]),
           box(svg, 40, y + 56, 300, 40, ["key: H (shown at the row's right)"]),
           box(svg, 40, y + 112, 300, 40, ["dev socket: control layers.hulls off"])]
    res = box(svg, 440, y + 46, 260, 60, ["id layers.hulls", "the Layers resource: hulls = off"],
              stroke=CAT["network"])
    out = box(svg, 800, y + 46, 290, 60, ["hulls: hidden, still following the", "feed, back current when shown"])
    for s in src:
        arrow_to(svg, (s[2], (s[1] + s[3]) / 2), (res[0], (res[1] + res[3]) / 2))
    arrow_to(svg, (res[2], (res[1] + res[3]) / 2), (out[0], (out[1] + out[3]) / 2))
    f = box(svg, 440, y + 170, 360, 44, ["$XDG_CONFIG_HOME/procscape/settings/viewer.toml",
                                        "[layers] hulls = false"])
    mx = (res[0] + res[2]) / 2
    svg.add(f'<line x1="{num(mx)}" y1="{num(res[3])}" x2="{num(mx)}" y2="{num(f[1] - 8)}" stroke="{LEADER}" '
            f'stroke-width="1.2"/>')
    svg.add(f'<polygon points="{num(mx)},{num(f[1])} {num(mx - 4)},{num(f[1] - 9)} {num(mx + 4)},{num(f[1] - 9)}" '
            f'fill="{LEADER}"/>')
    svg.lines(mx + 10, res[3] + 22, ["what the panel and keys last set,", "written 1 s after the last change"],
              11, DIM, lead=14)
    svg.lines(src[2][0], src[2][3] + 20, ["a dev-socket change applies to the run;", "the file keeps the panel's value"],
              11, DIM, lead=14)
    order = ["Search", "Collector", "Layers", "Processes", "Buses", "Terminals", "Memory", "one per new family",
             "Strata", "Routing", "View", "Activity"]
    reserved = {"Search", "Collector", "one per new family", "Activity"}
    x0 = 1130
    svg.text(x0, y - 6, "Shade order, top to bottom", 12, TEXT, weight="bold")
    for i, name in enumerate(order):
        yy = y + 6 + i * 16
        dash = ' stroke-dasharray="3 3"' if name in reserved else ""
        fill = "none" if name in reserved else LEGEND_FILL
        svg.add(f'<rect x="{x0}" y="{num(yy)}" width="150" height="13" rx="2" fill="{fill}" stroke="{LEGEND_EDGE}"'
                f'{dash}/>')
        svg.text(x0 + 6, yy + 10.5, name, 10, DIM if name in reserved else TEXT)
    svg.text(x0, y + 6 + len(order) * 16 + 12, "dashed: reserved, not drawn", 10.5, DIM,
             extra=' font-style="italic"')
    svg.lines(x0, y + 6 + len(order) * 16 + 30, ["snapshots and capture: a future", "analysis panel, not this one"],
              10.5, DIM, lead=14)


def sheet_control_panel():
    svg = Svg(1440, 1600)
    y = header(svg, "ADR-310 concept sheet: one control panel of window shades", [
        "The legend becomes the control panel: shades that open and close, the legend's rows as filters for "
        "what they name, Layers, Routing and View beside them, and the whole panel folding to a strip. "
        f"Panels drawn at {num(K, 2)} sheet pixels per egui point.",
    ])
    top = y + 6
    open_frame(svg, top)
    folded_frame(svg, top)
    top += 812 + 12
    shades_frame(svg, top)
    top += 290 + 12
    routes_frame(svg, top)
    svg.h = top + 300 + 16
    return svg

