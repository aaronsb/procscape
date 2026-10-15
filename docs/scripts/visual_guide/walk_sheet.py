"""ADR-312's inspection walk, for its concept sheet: three towers joined by buses, the bus panel at
each step listing far ends, a double click travelling to one, selecting it on arrival and opening
its largest set of related buses."""

import math
from .values import CAT, DIM, LEADER, PANEL_EDGE, SELECTION, TEXT
from .svg import View, frame, num
from .model import Tower, sample_map, scene, via_trays
from .draw import Route, draw_scene
from .kit import REF

STEP = 19.2
# The panel at each step: its title, the set it lists, and its far ends (the double-clicked one
# first). The sets are each process's largest by kind; ties would go unix, pipe, network, shared.
PANELS = [
    ("sshd · 790", "unix sockets · 3", ["↔ bash · 1201", "↔ systemd · 1", "↔ journald · 301"]),
    ("bash · 1201", "pipes · 4 (unix 1)", ["to pipewire · 1350", "to less · 1290", "from cat · 1288",
                                          "to grep · 1295"]),
    ("pipewire · 1350", "unix sockets · 5", ["↔ firefox · 2210", "↔ wireplumber · 1349", "↔ bash · 1201",
                                             "↔ gnome-shell · 1880", "↔ dbus · 512"]),
]


def towers():
    spots = [(i * STEP, -i * STEP) for i in range(3)]
    specs = [("network", 5, 10, "sshd"), ("shell & dev", 11, 5, "bash"), ("media", 13, 16, "pipewire")]
    return scene([Tower(x, z, cat, sample_map(seed, libs), name)
                  for (x, z), (cat, seed, libs, name) in zip(spots, specs)], REF)


def toggle(svg, x, y, label, on=True):
    """A small toggle in a panel's header, bound to a Navigation control."""
    svg.add(f'<rect x="{num(x)}" y="{num(y - 9)}" width="11" height="11" rx="2" fill="none" stroke="{DIM}"/>')
    if on:
        svg.add(f'<polyline points="{num(x + 2)},{num(y - 3)} {num(x + 4.5)},{num(y)} {num(x + 9)},{num(y - 7)}" '
                f'fill="none" stroke="{SELECTION}" stroke-width="1.6"/>')
    svg.text(x + 15, y, label, 10, DIM)


# The section the bus panel gains while the selected process is an end of what it shows: all
# that process's buses, grouped as the scene groups them (by kind until routing records trunk
# ids, #88), the ones the panel holds marked; picking one changes only the details and highlight.
RELATED = {
    1: ("bash · 1201's buses · 5", [("▸ pipes · 4", "held"), ("▾ unix sockets · 1", None),
                                    ("    ↔ sshd · 790", None)]),
}


def panel(svg, x, y, w, title, subset, rows, active, related=None):
    """A bus panel opened on a process's largest set: its far ends, `active` the one double-clicked,
    and, where given, the selected process's related-buses section."""
    extra = 24 + 17 * len(related[1]) if related else 0
    h = 52 + 17 * len(rows) + extra
    svg.add(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="5" fill="#0b1c26" stroke="{PANEL_EDGE}"/>')
    svg.text(x + 10, y + 17, f"{title} — {subset}", 11, TEXT, weight="bold")
    toggle(svg, x + 10, y + 35, "select on arrival")
    toggle(svg, x + 130, y + 35, "related buses")
    svg.text(x + w - 10, y + 35, "far end", 10, DIM, anchor="end")
    for i, row in enumerate(rows):
        ry = y + 52 + 17 * i
        if i == active:
            svg.add(f'<rect x="{x + 6}" y="{ry - 12}" width="{w - 12}" height="16" rx="3" fill="#1e3a2a"/>')
        svg.text(x + 14, ry, row, 11, SELECTION if i == active else TEXT)
    if related:
        sy = y + 52 + 17 * len(rows) + 8
        svg.add(f'<line x1="{x + 8}" y1="{sy - 10}" x2="{x + w - 8}" y2="{sy - 10}" stroke="{PANEL_EDGE}"/>')
        svg.text(x + 10, sy + 4, related[0], 11, TEXT, weight="bold")
        for i, (row, mark) in enumerate(related[1]):
            ry = sy + 21 + 17 * i
            svg.text(x + 14, ry, row, 11, SELECTION if mark else TEXT)
            if mark:
                svg.text(x + w - 10, ry, mark, 10, DIM, anchor="end")
    return y + 52 + 17 * active - 4, h


def walk_panel(svg, y0):
    frame(svg, 16, y0, 1408, 620, "The inspection walk: navigation moves the selection along relations",
          "With both Navigation options on, a double click on a far end in the bus panel travels there (FlyTo, or "
          "Cut by the double-click setting), selects it on arrival, and opens its largest set of related buses, so "
          "the walk goes on from the new panel. With both off (the default) the double click only travels.",
          sub_width=1380)
    ts = towers()
    routes = [Route(via_trays(a, b, [(a.x + 4.8, a.z), (a.x + 4.8, b.z)]), cat, kind)
              for a, b, cat, kind in ((ts[0], ts[1], "network", "unix socket"), (ts[1], ts[2], "shell & dev", "pipe"))]
    v = View(svg, 334, y0 + 318, 11)
    draw_scene(v, ts, routes, selected=ts[0], floor=(-4.0, -42.0, 42.0, 4.0))
    tops = [v.p(t.x, t.top + 3.5, t.z) for t in ts]
    for (x1, y1), (x2, y2), n in zip(tops, tops[1:], (1, 2)):
        mx, my = (x1 + x2) / 2, min(y1, y2) - 30
        svg.add(f'<path d="M{num(x1)},{num(y1)} Q{num(mx)},{num(my)} {num(x2)},{num(y2)}" fill="none" '
                f'stroke="{SELECTION}" stroke-width="1.6" stroke-dasharray="6 4"/>')
        svg.text(mx, my + 14, f"step {n}: fly, select on arrival", 11, SELECTION, anchor="middle")
    for (x, y) in tops:
        svg.add(f'<circle cx="{num(x)}" cy="{num(y)}" r="3" fill="{SELECTION}"/>')
    w = 300
    for i, ((title, subset, rows), t) in enumerate(zip(PANELS, ts)):
        cx, _ = v.p(t.x, 0, t.z)
        px, py = cx - w / 2, y0 + 350
        ry, _ = panel(svg, px, py, w, title, subset, rows, 0, RELATED.get(i))
        if i < 2:
            nx, _ = v.p(ts[i + 1].x, 0, ts[i + 1].z)
            svg.add(f'<path d="M{num(px + w - 8)},{num(ry)} C{num(px + w + 30)},{num(ry)} {num(nx - 60)},{num(y0 + 330)} '
                    f'{num(nx)},{num(y0 + 322)}" fill="none" stroke="{LEADER}" stroke-width="1.3"/>')
            svg.text(px + w + 8, ry + 16, "double-click", 10, DIM)
        svg.text(cx, py - 6, ["start: sshd selected", "after step 1", "after step 2"][i], 11,
                 CAT[t.category], anchor="middle")
    svg.para(40, y0 + 572, "Off by default: the double click only travels, and the selection and bus panel stay as "
             "they were. Largest set: the process's buses of one kind, the most numerous; ties go unix, pipe, network, "
             "shared. Esc, a drag or a scroll mid-flight stops the travel and nothing is selected. A far end hidden by a "
             "filter shows dimmed and refuses the walk, naming the filter. While the selected process is an end of what "
             "the bus panel shows, the panel lists all that process's buses, grouped as the scene groups them; picking "
             "one or a group changes only the details and the highlight, and the camera stays.", 1360, 11, DIM)
    return math.ceil(y0 + 620)
