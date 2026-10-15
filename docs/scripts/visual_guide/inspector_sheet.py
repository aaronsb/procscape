"""The Inspector sheet: the selected object's panel beside it, joined by a hairline (ADR-309),
showing only what the viewer builds: a tower's panel, a terminal's panel, the leader's shape,
a hidden or departed object, docking, and labels giving way."""

import math
from .values import (
    CAT, DIM, DOCK_KEY, GRID, HAIRLINE_ALPHA, HAIRLINE_ARROW, HAIRLINE_DASH, HAIRLINE_DASH_GAP,
    HAIRLINE_DOT, HAIRLINE_LAND, HAIRLINE_TAIL, HAIRLINE_WIDTH, INSPECT_CLEAR, INSPECT_EDGE,
    INSPECT_GAP, LABEL_FONT, PAGE, PANEL_EDGE, PANEL_WIDTH, TEXT, SELECTION, LIFT, BAND_HEIGHT,
)
from .svg import Svg, View, callout, frame, g, header, num, pct, text_width, wrap
from .model import Tower, at, sample_map, scene, via_trays
from .draw import Route, draw_scene
from .kit import REF, rows_layout
from .terminal_sheets import draw_terminals

# Sheet pixels per logical pixel of the viewer, for panels and hairlines.
K = 0.8
INK = CAT["network"]
WINDOW = "#1b1b1b"
TITLE_BAR = 26
ROW = 17


def hairline_points(anchor, landing):
    """#40's leader as inspector/place.rs `leader` runs it, in sheet pixels."""
    (ax, ay), (lx, ly) = anchor, landing
    dx, dy = lx - ax, ly - ay
    across, rise = abs(dx), abs(dy)
    tail = HAIRLINE_TAIL * K
    run = rise if rise <= across - tail else rise * math.tan(math.radians(30))
    if run + tail > across:
        return [anchor, landing]
    sx = 1 if dx > 0 else -1
    bend = (ax + sx * tail, ay)
    return [anchor, bend, (bend[0] + sx * run, ly), landing]


def landing(rect, anchor):
    """Where the hairline meets a panel (inspector/place.rs `landing`), in sheet pixels."""
    x0, y0, x1, y1 = rect
    ax, ay = anchor
    land = HAIRLINE_LAND * K
    level = max(min(ay, y1 - land), min(y0 + land, y1))
    if ax < x0:
        return (x0, level)
    if ax > x1:
        return (x1, level)
    return (ax, y0 if ay < y0 else y1)


def hairline(svg, rect, anchor, colour=INK, hidden=False):
    """A dot on the anchor and the leader to the panel, dashed with a hollow dot when hidden."""
    pts = hairline_points(anchor, landing(rect, anchor))
    d = " ".join(f"{num(x, 1)},{num(y, 1)}" for x, y in pts)
    dash = f' stroke-dasharray="{g(HAIRLINE_DASH * K)} {g(HAIRLINE_DASH_GAP * K)}"' if hidden else ""
    svg.add(f'<polyline points="{d}" fill="none" stroke="{colour}" stroke-opacity="{g(HAIRLINE_ALPHA)}" '
            f'stroke-width="{g(HAIRLINE_WIDTH * K)}"{dash}/>')
    r = HAIRLINE_DOT * K
    fill = f'fill="none" stroke="{colour}" stroke-width="{g(HAIRLINE_WIDTH * K)}"' if hidden else f'fill="{colour}"'
    svg.add(f'<circle cx="{num(anchor[0], 1)}" cy="{num(anchor[1], 1)}" r="{g(r)}" {fill}/>')


def arrow(svg, at_, toward, colour=INK):
    """The arrowhead at the window edge, pointing where the object went."""
    (x, y), (ux, uy) = at_, toward
    length = HAIRLINE_ARROW * K * 1.4
    bx, by = x - ux * length, y - uy * length
    px, py = -uy * length * 0.45, ux * length * 0.45
    svg.add(f'<polygon points="{num(x, 1)},{num(y, 1)} {num(bx + px, 1)},{num(by + py, 1)} '
            f'{num(bx - px, 1)},{num(by - py, 1)}" fill="{colour}"/>')


def panel(svg, x, y, title, rows=(), notes=(), ports=(), button="dock", width=PANEL_WIDTH * K + 16):
    """An inspector panel as egui draws it: the title with its close button, the dock button,
    label-left rows, notes and listening ports. Returns its rectangle."""
    h = TITLE_BAR + 22 + ROW * (len(rows) + len(ports)) + 15 * len(notes) + (18 if ports else 0) + 8
    svg.add(f'<rect x="{num(x)}" y="{num(y)}" width="{num(width)}" height="{num(h)}" rx="4" fill="{WINDOW}" '
            f'stroke="{PANEL_EDGE}"/>')
    svg.add(f'<line x1="{num(x)}" y1="{num(y + TITLE_BAR)}" x2="{num(x + width)}" y2="{num(y + TITLE_BAR)}" '
            f'stroke="{PANEL_EDGE}"/>')
    svg.text(x + width / 2, y + 17, title, 12, TEXT, anchor="middle")
    svg.text(x + width - 10, y + 17, "×", 13, DIM, anchor="middle")
    bw = text_width(button, 10) + 8
    svg.add(f'<rect x="{num(x + width - bw - 6)}" y="{num(y + TITLE_BAR + 5)}" width="{num(bw)}" height="14" '
            f'rx="2" fill="#3c3c3c"/>')
    svg.text(x + width - bw / 2 - 6, y + TITLE_BAR + 15, button, 10, TEXT, anchor="middle")
    ry = y + TITLE_BAR + 34
    for label, value in rows:
        svg.text(x + 8, ry, label, 11, DIM)
        svg.text(x + 82, ry, value, 11, TEXT)
        ry += ROW
    for note in notes:
        svg.text(x + 8, ry, note, 10.5, DIM)
        ry += 15
    if ports:
        svg.text(x + 8, ry + 2, "Listening ports", 10.5, DIM)
        ry += 18
        for proto, port, scope in ports:
            svg.text(x + 8, ry, proto, 11, TEXT)
            svg.text(x + 52, ry, port, 11, TEXT)
            svg.text(x + 92, ry, scope, 11, DIM)
            ry += ROW
    return (x, y, x + width, y + h)


def outline_of(v, t):
    """The tower's box as projected: the bounds of its eight corners on the sheet."""
    h = t.box_width / 2
    pts = [v.p(t.x + sx * h, y, t.z + sz * h) for sx in (-1, 1) for sz in (-1, 1) for y in (0, t.top)]
    xs, ys = [p[0] for p in pts], [p[1] for p in pts]
    return (min(xs), min(ys), max(xs), max(ys))


def dotted_rect(svg, rect, colour=DIM):
    x0, y0, x1, y1 = rect
    svg.add(f'<rect x="{num(x0)}" y="{num(y0)}" width="{num(x1 - x0)}" height="{num(y1 - y0)}" fill="none" '
            f'stroke="{colour}" stroke-width="0.8" stroke-dasharray="2 3"/>')


PROCESS_ROWS = [("PID", "790"), ("Parent", "1"), ("User", "root (0)"), ("State", "S (sleeping)"),
                ("Threads", "13"), ("Resident", "6.4 MiB")]


def tower_frame(svg, top):
    """A selected tower and its panel, with the measures that place it."""
    frame(svg, 16, top, 968, 520, "A selected tower's panel",
          "Selecting a tower opens its process's details beside it. The panel stands off the tower's "
          "outline on screen, on the side with the most room, and the hairline ends on the centre of the lid.")
    towers = scene([Tower(*at(0, 0), "network", sample_map(5, 10), "sshd"),
                    Tower(*at(1, 0), "services", sample_map(3, 6), "cron")], REF)
    t = towers[0]
    v = View(svg, 250, top + 330, 13)
    r = 20.0
    svg.clip(17, top + 50, 966, 469)
    draw_scene(v, towers, selected=t, floor=(t.x - 8, t.z - 8, t.x + r, t.z + r, 4.8))
    svg.unclip()
    anchor = v.p(t.x, t.top, t.z)
    o = outline_of(v, t)
    dotted_rect(svg, o)
    x = o[2] + INSPECT_GAP * K
    rect = panel(svg, x, anchor[1] - HAIRLINE_LAND * K, "sshd · 790", PROCESS_ROWS,
                 notes=["… command line, memory and sockets as SPEC §15 lists them"])
    hairline(svg, rect, anchor)
    gap_y = rect[3] + 18
    svg.add(f'<line x1="{num(o[2])}" y1="{num(gap_y)}" x2="{num(x)}" y2="{num(gap_y)}" stroke="{DIM}"/>')
    svg.text((o[2] + x) / 2, gap_y + 14, f"{g(INSPECT_GAP)} px", 11, DIM, anchor="middle")
    callout(svg, (o[0], o[3]), (40, top + 440),
            wrap(f"the tower's outline on screen, its box as projected: the panel keeps {g(INSPECT_CLEAR)} px "
                 "clear of it", 220, 12))
    callout(svg, anchor, (40, top + 100),
            wrap(f"a {g(HAIRLINE_DOT)} px dot on the centre of the lid, the anchor, read from the tower as "
                 "drawn each frame", 200, 12))
    callout(svg, (rect[0], rect[1] + HAIRLINE_LAND * K), (770, top + 110),
            wrap(f"the header stands level with the anchor: the hairline lands {g(HAIRLINE_LAND)} pt below "
                 "the panel's top", 190, 12))
    callout(svg, ((anchor[0] + rect[0]) / 2, anchor[1]), (380, top + 90),
            wrap(f"{g(HAIRLINE_WIDTH)} px in the process's category colour at {pct(HAIRLINE_ALPHA)}", 200, 12))


def terminal_row(svg, y):
    t = scene([Tower(0.0, 0.0, "network", sample_map(5, 4), "sshd")], REF)[0]
    v = View(svg, 190, y + 150, 13)
    v.floor(-4.0, -3.0, 5.5, 6.5, 2.0)
    draw_scene(v, [t], selected=t, labels=False)
    placed = draw_terminals(v, t, [("listening", 2, ["inet"])], labels=False)
    (_, _, _), x, size, far = placed[0]
    anchor = v.p(x, size[1], far - size[2] / 2)
    o = outline_of(v, t)
    # Kept inside the window, the panel stands higher than the anchor, which it lands level with.
    rect = panel(svg, max(o[2], anchor[0]) + INSPECT_GAP * K, y + 60,
                 "listening port · sshd · 790", [("Sockets", "2"), ("By kind", "2 inet")],
                 notes=["Descriptors read in the last scan."],
                 ports=[("tcp", "22", "any address"), ("tcp6", "22", "any address")])
    hairline(svg, rect, anchor)
    svg.lines(rect[2] + 24, y + 80, [
        "a click on an end-piece selects its process,",
        "outlined as a tower click would,",
        "and opens that terminal's own panel",
        "the hairline ends on the top of the end-piece",
        "the panel keeps off the end-piece and its tower",
        "it shows the class's count from the last scan,",
        "by kind, and a listening one's ports; held at",
        "its last count, it shows none and says so",
    ], 12, TEXT, lead=18)


def bus_row(svg, y):
    """A selected bus: its route in the selection colour, its panel tied to the clicked point."""
    a, b = scene([Tower(0, 0, "message bus", sample_map(19, 4), "dbus-broker"),
                  Tower(9.6, 6.5, "network", sample_map(41, 5), "sshd")], REF)
    r = Route(via_trays(a, b, [(4.8, 0), (4.8, 6.5)]), "message bus", "unix socket")
    r.colour = SELECTION
    v = View(svg, 150, y + 120, 9)
    v.floor(-3.5, -3.5, 13.1, 10.0, 4.8)
    draw_scene(v, [a, b], [r], labels=False)
    anchor = v.p(4.8, LIFT + BAND_HEIGHT / 2, 1.5)
    rect = panel(svg, 260, y + 72,
                 "unix socket · 783 ↔ 790",
                 [("Kind", "unix socket"), ("End", "dbus-broker · 783"), ("End", "sshd · 790"),
                  ("Direction", "both ways"), ("Relation", "confirmed by the kernel")], width=230)
    hairline(svg, rect, anchor, colour=CAT["message bus"])
    svg.lines(rect[2] + 24, y + 70, [
        "a click on a bus selects it where it was",
        "clicked; its route turns the selection colour",
        "port to port, and its panel opens beside any",
        "process's panel, tied to that point",
        "where several buses run, as in a trunk, the",
        "panel lists them all by kind and shared end,",
        "highlights them all, and a text box narrows",
        "the list; choosing one shows and highlights it",
    ], 12, TEXT, lead=18)


def leader_row(svg, y):
    cases = [
        ("level", (60, y + 150), (200, y + 150)),
        ("45°", (290, y + 170), (450, y + 110)),
        ("60°", (540, y + 200), (620, y + 90)),
        ("straight", (760, y + 220), (780, y + 120)),
    ]
    for name, a, l in cases:
        rect = (l[0], l[1] - HAIRLINE_LAND * K, l[0] + 60, l[1] + 30) if name != "straight" else \
            (l[0] - 40, l[1] - 50, l[0] + 40, l[1])
        svg.add(f'<rect x="{num(rect[0])}" y="{num(rect[1])}" width="{num(rect[2] - rect[0])}" '
                f'height="{num(rect[3] - rect[1])}" rx="3" fill="{WINDOW}" stroke="{PANEL_EDGE}"/>')
        hairline(svg, rect, a)
        svg.text((a[0] + rect[2]) / 2, y + 240, name, 12, DIM, anchor="middle")


def hidden_row(svg, y):
    towers = scene([Tower(*at(0, 0), "network", sample_map(5, 10), "sshd"),
                    Tower(*at(0, 0), "apps", sample_map(9, 30), "firefox")], REF)
    back, front = towers
    front.x, front.z = back.x + 3.5, back.z + 3.5
    v = View(svg, 150, y + 175, 9)
    draw_scene(v, [back, front], selected=back, labels=False)
    anchor = v.p(back.x, back.top, back.z)
    rect = panel(svg, 300, anchor[1] - 40, "sshd · 790", PROCESS_ROWS[:2], width=150)
    hairline(svg, rect, anchor, hidden=True)
    svg.text(40, y + 248, "a tower between the camera and the anchor: dashed, the dot hollow", 11, DIM)
    wx0, wy0, wx1, wy1 = 560, y + 60, 940, y + 230
    svg.add(f'<rect x="{wx0}" y="{wy0}" width="{wx1 - wx0}" height="{wy1 - wy0}" fill="{PAGE}" stroke="{GRID}"/>')
    edge = INSPECT_EDGE * K
    rect = panel(svg, wx0 + edge + 40, wy0 + 40, "sshd · 790", PROCESS_ROWS[:2], width=150)
    tip = (wx0 + edge, wy0 + 40 + HAIRLINE_LAND * K)
    svg.add(f'<line x1="{num(rect[0])}" y1="{num(tip[1])}" x2="{num(tip[0])}" y2="{num(tip[1])}" stroke="{INK}" '
            f'stroke-opacity="{g(HAIRLINE_ALPHA)}" stroke-width="{g(HAIRLINE_WIDTH * K)}"/>')
    arrow(svg, tip, (-1, 0))
    svg.text(wx0, y + 248, "out of view: the panel at the window's edge, an arrowhead toward the object",
             11, DIM)


def dock_row(svg, y):
    wx0, wy0, ww, wh = 60, y + 60, 400, 225 * 0.75
    svg.add(f'<rect x="{wx0}" y="{wy0}" width="{ww}" height="{num(wh)}" fill="{PAGE}" stroke="{GRID}"/>')
    edge = INSPECT_EDGE * K
    rect = panel(svg, wx0 + ww - edge - 150, wy0 + edge, "sshd · 790", PROCESS_ROWS[:3], button="float",
                 width=150)
    anchor = (wx0 + 110, wy0 + 120)
    svg.add(f'<rect x="{num(anchor[0] - 8)}" y="{num(anchor[1])}" width="16" height="30" fill="{INK}" '
            f'fill-opacity="0.6"/>')
    hairline(svg, rect, anchor)
    svg.lines(520, y + 90, [
        f"{DOCK_KEY}, or the panel's dock button, docks it at the",
        f"window's top right, {g(INSPECT_EDGE)} px in, where the details stood",
        "before; the hairline stays",
        f"{DOCK_KEY} again, or float, stands it beside its object",
        "the key does nothing while flying",
    ], 12, TEXT, lead=18)


def labels_row(svg, y):
    rect = panel(svg, 300, y + 70, "sshd · 790", PROCESS_ROWS[:4], width=200)
    for name, x, ly, kept in (("polkitd", 120, y + 120, True), ("cron", 300, y + 130, False),
                              ("firefox", 560, y + 150, True), ("dbus-broker", 500, y + 196, False)):
        w = text_width(name, LABEL_FONT)
        if kept:
            svg.text(x, ly, name, LABEL_FONT, CAT["services"], anchor="middle")
        else:
            svg.add(f'<rect x="{num(x - w / 2 - 2)}" y="{num(ly - 12)}" width="{num(w + 4)}" height="15" '
                    f'fill="none" stroke="{DIM}" stroke-dasharray="2 2"/>')
    svg.lines(620, y + 100, [
        "the panel is placed before every label and",
        "never dropped; a label it would cover is not",
        "drawn (dashed here), the selected tower's too",
        "the hairline may cross a label",
    ], 12, TEXT, lead=18)


def sheet_inspector():
    svg = Svg(1000, 2000)
    header(svg, "Inspector", [
        "The selected object's panel stands beside it in screen space, moves with it as the camera moves, "
        "and is joined to it by a hairline that ends where the object is drawn (ADR-309). A tower, a "
        "terminal and a bus each open their own panel, and a bus's stands open beside a process's (ADR-311).",
        "The memory slice's panel comes next, decided in ADR-311 as a panel tied to its stripe and to the "
        "process's panel."])
    tower_frame(svg, 134)
    rows = rows_layout(svg, 666, [
        ("A terminal's panel", "A click on a terminal's end-piece selects its process and opens the "
         "terminal's panel, its hairline on the top of the end-piece."),
        ("A bus's panel", "A click on a bus selects it at the point clicked, turns its route the "
         "selection colour, and opens its panel there, beside the process's."),
        ("The leader", f"#40's leader: a {g(HAIRLINE_TAIL)} px level tail out of the anchor, a run at 45°, or "
         "at 60° where 45° would overshoot, then a level landing on the panel's side, level with the anchor "
         "but no higher than the header; too steep for 60°, a straight line."),
        ("Hidden and out of view", "The panel stays when the object is hidden, and waits at the window's "
         "edge when it leaves the view."),
        ("Docked", "Docking puts the panel back where the details panel stood; it keeps its hairline."),
        ("Labels give way", "No label is drawn over the panel."),
    ], h=258)
    terminal_row(svg, next(rows))
    bus_row(svg, next(rows))
    leader_row(svg, next(rows))
    hidden_row(svg, next(rows))
    dock_row(svg, next(rows))
    y = next(rows)
    labels_row(svg, y)
    svg.h = y + 258 + 16
    return svg
