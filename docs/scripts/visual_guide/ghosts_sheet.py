"""ADR-313's concept sheet: a process and its pipes going live, ghost and revived, one pipe
returning and one fading; the scans against the ghost life; the revival pipeline; and the one
ghost look on every object type. Proposed, not built: every value here is the record's."""

from .values import (
    CAT, DIM, LEADER, LIFT, PANEL_EDGE, SELECTION, TEXT, TRUNK_AT,
)
from .colour import bus_colour, lit
from .svg import Svg, View, callout, frame, g, header, num, pct
from .model import Card, Tower, at, sample_map, scene, sized, via_trays
from .draw import Route, bus_slab, draw_pieces, draw_tower
from .adr_sheets import ball
from .kit import REF

# The record's values (ADR-313), not yet in the viewer.
GHOST_SATURATION = 0.2  # a ghost keeps a fifth of its chroma
GHOST_ALPHA = 0.35      # and is drawn this opaque
GHOST_SCANS = 10        # ghost life in scans: 10 s at the collector's default 1 s interval
FADE_SECONDS = 0.6      # the fade at expiry and the ease of a slot's size, the Rearrange glide's time
SCAN_SECONDS = 1.0      # procscape-collector --interval default
RELATIONS_EVERY = 3     # procscape-collector --relations-interval default, in scans
SPREAD = 0.5           # half the gap between the two pipes in the stage views, drawn apart to read


def ghost_open(svg):
    """Opens a group drawn as a ghost: desaturated, then composited see-through."""
    svg.defs["ghost"] = (f'<filter id="ghost" color-interpolation-filters="sRGB">'
                         f'<feColorMatrix type="saturate" values="{g(GHOST_SATURATION)}"/></filter>')
    svg.add(f'<g filter="url(#ghost)" opacity="{g(GHOST_ALPHA)}">')


def ghost_close(svg):
    svg.add("</g>")


def ghosted(svg, ghost, draw):
    if ghost:
        ghost_open(svg)
    draw()
    if ghost:
        ghost_close(svg)


def ends_at(r, t):
    return abs(r.points[-1][0] - (t.x - t.half)) < 1e-6 and abs(r.points[-1][2] - t.z) < t.half + 1e-6


def starts_at(r, t):
    return abs(r.points[0][0] - (t.x + t.half)) < 1e-6 and abs(r.points[0][2] - t.z) < t.half + 1e-6


def draw_stage(v, towers, routes, ghosts):
    """A floor's buses and towers back to front, as draw_scene paints them, each object ghosted
    when it is in `ghosts`."""
    svg = v.svg
    for r in routes:
        ghosted(svg, r in ghosts, lambda r=r: r.draw(v, 2, len(r.points) - 3))
    for t in sorted(towers, key=lambda t: (t.x + t.z, t.x)):
        for r in routes:
            if ends_at(r, t):
                ghosted(svg, r in ghosts, lambda r=r: r.draw(v, len(r.points) - 3, len(r.points) - 1))
        ghosted(svg, t in ghosts, lambda t=t: draw_tower(v, t))
        for r in routes:
            if starts_at(r, t):
                ghosted(svg, r in ghosts, lambda r=r: r.draw(v, 0, 2))


def stage_scene():
    """A build driver and one of its workers, joined by two pipes."""
    driver, worker = scene([Tower(*at(0, 0), "shell & dev", sample_map(3, 6), "cargo"),
                            Tower(*at(1, 1), "shell & dev", sample_map(11, 7), "rustc")], REF)
    x, d = 4.8, SPREAD
    kept = Route(via_trays(driver, worker, [(x + d, -d), (x + d, worker.z - d)], -d, -d), "shell & dev", "pipe")
    lost = Route(via_trays(driver, worker, [(x - d, d), (x - d, worker.z + d)], d, d), "shell & dev", "pipe")
    return driver, worker, kept, lost


def stages_frame(svg, top):
    h = 450
    frame(svg, 16, top, 968, h, "Live, ghost, revived",
          "A worker exits: it and both its pipes turn ghost and keep their places. A new instance with the "
          "same identity revives it in place. On the next relations scan one pipe is opened again and turns "
          "solid; the other was not, stays ghost and fades out when its ghost life ends.", sub_width=930)
    stages = [
        ("live", "rustc · pid 4120", set),
        ("ghost", "exited 2 s ago · was pid 4120", lambda w, k, l: {w, k, l}),
        ("revived", "revived: new instance, pid 4188 (was 4120)", lambda w, k, l: {l}),
    ]
    for i, (title, line, ghosts_of) in enumerate(stages):
        driver, worker, kept, lost = stage_scene()
        cx = 16 + 968 * (2 * i + 1) / 6
        v = View(svg, cx + 20, top + 210, 14)
        svg.clip(17 + 968 * i / 3, top + 62, 968 / 3 - 2, h - 63)
        v.floor(-5.0, -5.0, 14.6, 18.0, 4.8)
        draw_stage(v, [driver, worker], [kept, lost], ghosts_of(worker, kept, lost) if i else set())
        svg.unclip()
        svg.text(cx, top + h - 42, title, 13, TEXT, weight="bold", anchor="middle")
        svg.text(cx, top + h - 22, line, 11, DIM, anchor="middle")
    mid = v.p(4.8 - SPREAD, LIFT, 9.0)
    cx = 16 + 968 * 5 / 6
    callout(svg, mid, (cx + 34, top + 318), ["not opened again:", "still ghost, fades", f"over {g(FADE_SECONDS)} s at expiry"],
            size=11)
    return top + h


def lane(svg, x0, step, y, spans, colour, label, notes=()):
    """One timeline lane: bars per span (start, end, state) and notes at scans."""
    svg.text(28, y + 9, label, 11, TEXT)
    for a, b, state in spans:
        x, w = x0 + a * step, (b - a) * step
        bar = (f'<rect x="{num(x, 1)}" y="{y}" width="{num(w, 1)}" height="12" rx="2" fill="{colour}" '
               f'stroke="{lit(colour, 0.45)}" stroke-width="0.8"/>')
        if state == "ghost":
            ghost_open(svg)
            svg.add(bar)
            ghost_close(svg)
        elif state == "fade":
            svg.add(f'<rect x="{num(x, 1)}" y="{y}" width="{num(w, 1)}" height="12" fill="url(#fade)"/>')
        else:
            svg.add(bar)
    for at_scan, text, *anchor in notes:
        end = anchor == ["end"]
        svg.text(x0 + at_scan * step + (-4 if end else 4), y - 4, text, 10, DIM, anchor="end" if end else "start")


def timeline_frame(svg, top):
    h = 460
    frame(svg, 16, top, 968, h, "Scans against the ghost life",
          f"Time runs in collector scans, one every {g(SCAN_SECONDS)} s by default; every "
          f"{RELATIONS_EVERY}rd scan also reads relations. A ghost lives {GHOST_SCANS} scans, never counted "
          "in frames. Routing hashes its inputs by identity: a trigger with an unchanged hash runs nothing.",
          sub_width=930)
    x0, step, n = 230, 46, 15
    axis = top + 104
    svg.add(f'<line x1="{x0}" y1="{axis}" x2="{x0 + n * step}" y2="{axis}" stroke="{LEADER}"/>')
    for k in range(n + 1):
        tall = k % RELATIONS_EVERY == 0
        x = x0 + k * step
        svg.add(f'<line x1="{x}" y1="{axis - (9 if tall else 4)}" x2="{x}" y2="{axis + (9 if tall else 4)}" '
                f'stroke="{SELECTION if tall else LEADER}" stroke-width="{1.4 if tall else 1}"/>')
        svg.text(x, axis + 22, str(k), 10, DIM, anchor="middle")
    svg.text(28, axis + 4, "scans", 11, TEXT)
    svg.text(x0 + n * step, axis - 14, "tall ticks: relations scans", 10, SELECTION, anchor="end")
    fade = FADE_SECONDS / SCAN_SECONDS
    colour = CAT["shell & dev"]
    pipe = bus_colour("shell & dev")
    svg.defs["fade"] = (f'<linearGradient id="fade"><stop offset="0" stop-color="{pipe}" '
                        f'stop-opacity="{g(GHOST_ALPHA)}"/><stop offset="1" stop-color="{pipe}" '
                        f'stop-opacity="0"/></linearGradient>')
    y = axis + 52
    gap = 52
    lane(svg, x0, step, y, [(0, 3, "live"), (3, 7, "ghost"), (7, n, "live")], colour,
         "rustc, the worker", [(3, "exits: ghost"), (7, "revived in place, pid rebound")])
    lane(svg, x0, step, y + gap, [(0, 3, "live"), (3, 9, "ghost"), (9, n, "live")], pipe,
         "pipe opened again", [(9, "returns on the first relations scan that reads it")])
    lane(svg, x0, step, y + 2 * gap, [(0, 3, "live"), (3, 3 + GHOST_SCANS, "ghost"),
                                      (3 + GHOST_SCANS, 3 + GHOST_SCANS + fade, "fade")], pipe,
         "pipe not opened again", [(3 + GHOST_SCANS, "expires, fades, removed", "end")])
    lane(svg, x0, step, y + 3 * gap + 20, [(0, 4, "live"), (4, 5, "ghost"), (5, n, "live")], CAT["services"],
         "missed one scan (#8)", [(5, "same process: back, nothing rerouted")])
    ry = y + 4 * gap + 26
    svg.text(28, ry + 4, "routing", 11, TEXT)
    for k, ran in ((3, False), (4, False), (5, False), (7, False), (9, False), (3 + GHOST_SCANS, True)):
        x = x0 + k * step
        fill = SELECTION if ran else "none"
        svg.add(f'<circle cx="{x}" cy="{ry}" r="5" fill="{fill}" stroke="{SELECTION}" stroke-width="1.2"/>')
    svg.text(x0 + 3 * step - 8, ry + 22, "hollow: triggered, hash unchanged, skipped", 10, DIM)
    svg.text(x0 + (3 + GHOST_SCANS) * step + 8, ry + 4, "one pass", 10, SELECTION)
    by = y + 2 * gap + 18
    a, b = x0 + 3 * step, x0 + (3 + GHOST_SCANS) * step
    svg.add(f'<path d="M{a},{by} v6 H{b} v-6" fill="none" stroke="{DIM}"/>')
    svg.text((a + b) / 2, by + 20, f"ghost life: {GHOST_SCANS} scans ({g(GHOST_SCANS * SCAN_SECONDS)} s at the "
             "default interval)", 10, DIM, anchor="middle")
    return top + h


PIPELINE = [
    ("1 · Unghost", "in the same frame, first in the feed's budget",
     ["solid again, in its old slot", "pid and start time rebound", "panels kept; the panel says",
      "\"revived: new instance\""]),
    ("2 · Cards", "in the same tick: the map comes whole",
     ["matched by card identity,", "not by address", "unmatched cards turn ghost",
      f"sizes ease over {g(FADE_SECONDS)} s"]),
    ("3 · Buses, terminals", "on the next relations scan",
     ["matched by identity", "those that return revive", "the rest stay ghost and",
      "expire on their own clock"]),
    ("4 · Routing", "on its own clock, off the frame",
     ["inputs hashed by identity", "unchanged hash: no pass", "changed: one whole pass,",
      "the last one drawn until then"]),
]


def pipeline_frame(svg, top):
    h = 250
    frame(svg, 16, top, 968, h, "Revival, in priority order",
          "When a scan reports a process whose identity matches a ghost, the ghost is revived before any "
          "other change in that frame. What depends on it follows lazily, as the collector delivers it.",
          sub_width=930)
    w, gap, y = 212, 26, top + 80
    for i, (title, when, rows) in enumerate(PIPELINE):
        x = 32 + i * (w + gap)
        svg.add(f'<rect x="{x}" y="{y}" width="{w}" height="140" rx="5" fill="none" stroke="{PANEL_EDGE}" '
                f'stroke-width="1.2"/>')
        svg.text(x + 12, y + 22, title, 13, SELECTION if i == 0 else TEXT, weight="bold")
        svg.text(x + 12, y + 40, when, 10, DIM)
        svg.lines(x + 12, y + 64, rows, 11, TEXT, lead=16)
        if i < len(PIPELINE) - 1:
            ax = x + w + 4
            svg.add(f'<path d="M{ax},{y + 70} h{gap - 10} m-5,-4 l5,4 l-5,4" fill="none" stroke="{LEADER}" '
                    f'stroke-width="1.4"/>')
    return top + h


def pair(svg, cx, y, title, draw, s=22):
    """One object type drawn live on the left and ghosted on the right."""
    for k, ghost in ((-1, False), (1, True)):
        v = View(svg, cx + k * 52, y + 150, s)
        ghosted(svg, ghost, lambda v=v: draw(v))
    svg.text(cx, y + 74, title, 12, TEXT, weight="bold", anchor="middle")
    svg.text(cx - 52, y + 196, "live", 10, DIM, anchor="middle")
    svg.text(cx + 52, y + 196, "ghost", 10, DIM, anchor="middle")


def looks_frame(svg, top):
    h = 230
    frame(svg, 16, top, 968, h, "One look for every object type",
          f"A ghost reads \"was here\", never \"is here\": a fifth of its chroma ({pct(GHOST_SATURATION)}), "
          f"{pct(GHOST_ALPHA)} opaque, no shadow, its patterns kept. It shows something read and since gone, "
          "never something the collector did not read.", sub_width=930)
    card = sized(Card([("read-only", None, 1), ("code", None, 4), ("writable", None, 1)]), 0.6, 1.6)
    tower = Tower(0.0, 0.0, "network", [card])
    xs = [16 + 968 * (2 * i + 1) / 10 for i in range(5)]

    def draw_card(v):
        draw_tower(v, tower, label=False)

    def draw_band(v):
        bus_slab(v, -1.4, 1.4, 0.0, "network", "unix socket")

    def draw_trunk(v):
        draw_pieces(v, [((-1.4, LIFT, 0.0), (1.4, LIFT, 0.0), TRUNK_AT)], "network", "pipe")

    def draw_ball(v):
        ball(v, 0.0, 0.0, 0.5)

    def draw_hull(v):
        c = CAT["services"]
        pts = [(-1.4, 0.0, -1.0), (1.2, 0.0, -1.3), (1.5, 0.0, 1.1), (-1.1, 0.0, 1.4)]
        top_ = [(x, 1.2, z) for x, _, z in pts]
        v.poly(pts, c, c, 1.0, ' fill-opacity="0.05" stroke-opacity="0.4"')
        for a, b in zip(pts, top_):
            v.line(a, b, c, 1.0, ' stroke-opacity="0.4"')
        v.polyline(top_ + top_[:1], c, 1.0, ' stroke-opacity="0.4"')

    for x, (title, draw) in zip(xs, [("a tower's cards", draw_card), ("a bus", draw_band),
                                      (f"a trunk of {TRUNK_AT}", draw_trunk), ("a terminal", draw_ball),
                                      ("a hull", draw_hull)]):
        pair(svg, x, top + 4, title, draw)
    return top + h


def sheet_ghosts():
    svg = Svg(1000, 1800)
    header(svg, "ADR-313: stable identity and ghosts (proposed)", [
        "Every drawn object has an identity built from what it is, not from a pid or an address. An object "
        "that goes turns ghost, keeps its place, and is revived in place when the same identity returns, or "
        "expires after its ghost life.",
        "Proposed, not built. Every value here is the record's. Anything that lives and dies between two "
        "scans is never seen: the scan interval is the view's sampling rate."])
    y = stages_frame(svg, 134) + 12
    y = timeline_frame(svg, y) + 12
    y = pipeline_frame(svg, y) + 12
    y = looks_frame(svg, y)
    svg.h = y + 16
    return svg
