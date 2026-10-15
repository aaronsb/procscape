"""ADR-311's concept sheet: the inspector's three panel slots open at once. The process's
panel; the memory panel, a part's panel, stacked under it and tied to it, with its own hairline
to one stripe; and the bus panel, an independent object's panel standing alone beside the bus,
which turns the selection colour along its whole route. Proposed, not built: the values not
mirrored from the viewer are the record's."""

from .values import (
    BROKEN_END, CARD_GAP, CARD_GAP_SHARE, CAT, DIM, DOCK_KEY, FOOTPRINT, GRID, HAIRLINE_ALPHA,
    HAIRLINE_LAND, HAIRLINE_WIDTH, INSPECT_CLEAR, INSPECT_EDGE, INSPECT_GAP, KIB, LIFT, MIB, PAGE,
    PANEL_EDGE, SELECTION, TEXT,
)
from .colour import bus_colour
from .svg import Svg, View, callout, frame, g, header, num, wrap
from .model import Card, Tower, at, sample_map, scene, sized, via_trays
from .draw import Route, draw_scene, draw_tower
from .kit import REF, rows_layout
from .inspector_sheet import INK, K, PROCESS_ROWS, WINDOW, hairline, landing, outline_of, panel

# The record's proposed values (ADR-311), not yet in the viewer.
PICK_PX = 6.0      # the least height a stripe or band picks across on screen, in logical pixels
STACK_GAP = INSPECT_CLEAR  # between stacked panels: the inspector's clear space, 8 px
WINDOW_BYTES = 128  # the contents window (ADR-402)
FRAME_H = 740
MONO = ' font-family="DejaVu Sans Mono, monospace"'

SLICE_ROWS = [("Start", "0x7f3a1c228000"), ("End", "0x7f3a1c3b0000"), ("Size", "1.5 MiB · 1,605,632 B"),
              ("Perms", "r-xp: read, execute"), ("Role", "code"), ("Backing", "libc.so.6 · library"),
              ("Card", "card 3 of 21, stripe 2")]
# Illustrative bytes only: a function's opening instructions, not read from any process.
HEX = ["+0000  f3 0f 1e fa 41 57 41 56 41 55 41 54 55 53 48 83",
       "+0010  ec 38 64 48 8b 04 25 28 00 00 00 48 89 44 24 28",
       "+0020  31 c0 48 85 ff 0f 84 b2 00 00 00 48 89 fb 48 8b"]
BUS_ROWS = [("Ends", "sshd 790 · selected"), ("", "dbus-broker 612"), ("Kind", "unix socket"),
            ("Objects", "2"), ("Status", "confirmed")]


def stripe_bounds(card, index):
    """A stripe's place in its card as fractions of the card's bytes (tower_parts.rs)."""
    total = max(1, card.bytes)
    below = sum(n for _, _, n in card.stripes[:index])
    return below / total, (below + card.stripes[index][2]) / total


def drawn_height(card):
    return card.h - min(CARD_GAP, card.h * CARD_GAP_SHARE)


def anchor_fraction(card, index):
    """Where a slice's dot sits up its card (ADR-311 decision 9): the stripe's centre; in a
    broken card, the centre of its larger visible part, or the join's centre when elided."""
    a, b = stripe_bounds(card, index)
    if not card.broken:
        return (a + b) / 2, False
    parts = [(max(a, lo), min(b, hi)) for lo, hi in ((0.0, BROKEN_END), (1 - BROKEN_END, 1.0))]
    parts = [(lo, hi) for lo, hi in parts if hi > lo]
    if not parts:
        return 0.5, True
    lo, hi = max(parts, key=lambda p: p[1] - p[0])
    return (lo + hi) / 2, False


def slice_anchor(v, t, card, index):
    """The dot on the stripe's +x face, the face turned toward the panel, at its centre."""
    f, elided = anchor_fraction(card, index)
    y = t.slot_of(card) + drawn_height(card) * f
    return v.p(t.x + card.m * FOOTPRINT / 2, y, t.z), elided


def outline_stripe(v, t, card, index, colour=SELECTION):
    """The inspected stripe's outline on its two seen faces, at least PICK_PX tall on screen."""
    a, b = stripe_bounds(card, index)
    base, drawn = t.slot_of(card), drawn_height(card)
    y0, y1 = base + drawn * a, base + drawn * b
    least = PICK_PX * K / v.s
    if y1 - y0 < least:
        mid = (y0 + y1) / 2
        y0, y1 = mid - least / 2, mid + least / 2
    h = card.m * FOOTPRINT / 2
    x, z = t.x, t.z
    v.polyline([(x - h, y0, z + h), (x + h, y0, z + h), (x + h, y0, z - h), (x + h, y1, z - h),
                (x + h, y1, z + h), (x - h, y1, z + h), (x - h, y0, z + h)], colour, 1.0)
    v.line((x + h, y0, z + h), (x + h, y1, z + h), colour, 1.0)


def tie(svg, upper, upper_anchor, lower, lower_anchor):
    """The tie between a part's panel and its parent's: from where the parent's hairline lands
    to where the part's lands, down their tower-facing edge when stacked."""
    a, b = landing(upper, upper_anchor), landing(lower, lower_anchor)
    svg.add(f'<line x1="{num(a[0], 1)}" y1="{num(a[1], 1)}" x2="{num(b[0], 1)}" y2="{num(b[1], 1)}" '
            f'stroke="{INK}" stroke-opacity="{g(HAIRLINE_ALPHA)}" stroke-width="{g(HAIRLINE_WIDTH * K)}"/>')


def contents(svg, rect, top_y):
    """The memory panel's contents block: a header, three hex rows and the paging line."""
    x = rect[0] + 8
    svg.text(x, top_y, f"Contents · {WINDOW_BYTES} bytes from the region's start · illustrative", 9.5, DIM)
    for i, row in enumerate(HEX):
        svg.text(x, top_y + 15 + 12 * i, row, 8.2, TEXT, extra=MONO)
    svg.text(x, top_y + 15 + 12 * len(HEX), "…", 9, DIM)
    svg.text(x, top_y + 30 + 12 * len(HEX), f"‹ previous {WINDOW_BYTES}   next {WINDOW_BYTES} ›   read again",
             9.5, DIM)


def memory_panel(svg, x, y, rows=SLICE_ROWS, width=None, title="code · libc.so.6 · sshd 790"):
    """The memory panel: map facts, then the contents block in the space its blank notes keep."""
    kw = {"width": width} if width else {}
    rect = panel(svg, x, y, title, rows, notes=[""] * 7, **kw)
    contents(svg, rect, rect[3] - 8 - 15 * 7 + 10)
    return rect


def all_frame(svg, top):
    frame(svg, 16, top, 968, FRAME_H, "Three slots open at once",
          "sshd is selected; a click on one stripe of its tower opened the memory panel, stacked under the "
          "process's and tied to it; a click on a bus opened the bus panel, which stands alone and leaves "
          "the other two open. The bus is drawn in the selection colour along its whole route.",
          sub_width=930)
    towers = scene([Tower(*at(0, 0), "network", sample_map(5, 10), "sshd"),
                    Tower(*at(1, 1), "message bus", sample_map(3, 6), "dbus-broker")], REF)
    t, peer = towers
    bus = Route(via_trays(t, peer, [(4.8, 0.0), (4.8, peer.z)]), "network", "unix socket")
    bus.colour = SELECTION
    v = View(svg, 330, top + 330, 16)
    svg.clip(17, top + 60, 966, FRAME_H - 61)
    draw_scene(v, towers, [bus], selected=t, floor=(t.x - 7, t.z - 7, peer.x + 7, peer.z + 7, 4.8))
    svg.unclip()
    files = [i for i, c in enumerate(t.cards) if len(c.stripes) == 4]
    card, index = t.cards[files[len(files) // 2]], 1  # a library's code stripe, halfway up
    outline_stripe(v, t, card, index)
    lid = v.p(t.x, t.top, t.z)
    stripe, _ = slice_anchor(v, t, card, index)
    o = outline_of(v, t)
    x = o[2] + INSPECT_GAP * K
    upper = panel(svg, x, lid[1] - HAIRLINE_LAND * K, "sshd · 790", PROCESS_ROWS[:4],
                  notes=["… its command line, memory and sockets"])
    lower = memory_panel(svg, x, upper[3] + STACK_GAP * K)
    hairline(svg, upper, lid)
    hairline(svg, lower, stripe)
    tie(svg, upper, lid, lower, stripe)
    bus_at = v.p(4.8, LIFT, peer.z * 0.3)
    bus_panel = panel(svg, 26, bus_at[1] - 120, "unix socket · bus", BUS_ROWS, width=204)
    hairline(svg, bus_panel, bus_at, colour=CAT["network"])
    cx = 700
    callout(svg, lid, (40, top + 100), wrap("the process's hairline ends on the centre of the lid (ADR-309)",
                                            220, 12))
    gap = (upper[3] + lower[1]) / 2
    callout(svg, (upper[2], gap), (cx, gap + 4),
            wrap(f"the memory panel, a part's panel: stacked {g(STACK_GAP)} px under the process's panel and "
                 "tied to it down their edge, from where one hairline lands to where the other does", 270, 12))
    callout(svg, (lower[2], lower[1] + 70), (cx, lower[1] + 110),
            wrap("map facts: addresses (positions under --conceal), size in bytes, permissions, role, "
                 "backing and where the slice sits in its card", 270, 12))
    callout(svg, (lower[2], lower[3] - 60), (cx, lower[3] - 40),
            wrap(f"contents as hex, {WINDOW_BYTES} bytes at a time, read on demand under ADR-402; where they "
                 "cannot be read, one line saying why", 270, 12))
    callout(svg, (bus_panel[0] + 60, bus_panel[3]), (40, top + FRAME_H - 60),
            wrap("the bus panel stands alone, its hairline in the bus's colour to the point clicked; the end "
                 "that is the selected process is marked, with no extra line", 330, 12))
    callout(svg, stripe, (40, top + 170),
            wrap("the slice's dot: its stripe's centre as drawn, outlined in the selection colour", 220, 12))


def mini(svg, cx, y, card, index, title, lines, band=False):
    """One card alone with its slice's dot, for the anchor row."""
    t = Tower(0.0, 0.0, "network", [card])
    v = View(svg, cx, y + 236, 24)
    r = card.m * FOOTPRINT / 2 + 0.8
    v.floor(-r, -r, r, r, r)
    draw_tower(v, t, label=False)
    dot, elided = slice_anchor(v, t, card, index)
    if band:
        hw = 34
        svg.add(f'<rect x="{num(dot[0] - hw, 1)}" y="{num(dot[1] - PICK_PX * K / 2, 1)}" width="{2 * hw}" '
                f'height="{g(PICK_PX * K)}" fill="{SELECTION}" fill-opacity="0.25" stroke="{SELECTION}" '
                f'stroke-width="0.6"/>')
    svg.add(f'<circle cx="{num(dot[0], 1)}" cy="{num(dot[1], 1)}" r="3" fill="{SELECTION}" stroke="{PAGE}"/>')
    svg.text(cx, y + 70, title, 12, TEXT, anchor="middle", weight="bold")
    callout(svg, dot, (cx - 96, y + 286), [*lines, *(["the panel says it is elided"] if elided else [])],
            size=11)


def anchors_row(svg, y):
    stripe = sized(Card([("read-only", None, 200 * KIB), ("code", None, 1500 * KIB),
                         ("read-only", None, 400 * KIB), ("writable", None, 60 * KIB)]), 1.4, 2.4)
    merged = sized(Card([("heap", None, 3 * MIB), ("code", None, 2 * MIB), ("writable", None, 5 * MIB),
                         ("read-only", None, 2 * MIB)]), 1.6, 2.4)
    guard = sized(Card([("writable", None, 2 * MIB), ("guard", None, 0), ("writable", None, 2 * MIB)]), 1.4, 2.4)
    broken = sized(Card([("writable", None, 256 * KIB), ("writable", None, 24 * 1024 * MIB),
                         ("read-only", None, 64 * KIB)]), 1.6, 3.0, broken=True)
    mini(svg, 130, y, stripe, 1, "a stripe", ["the centre of its stripe,", "from its bytes in the card"])
    mini(svg, 370, y, merged, 1, "a merged card", ["every region of one role in", "the slot's range: its",
                                                   "role's stripe"])
    mini(svg, 610, y, guard, 1, "a guard page", ["drawn as one page; picks", f"across {g(PICK_PX)} px around it"],
         band=True)
    mini(svg, 850, y, broken, 1, "a broken card", ["in the elided middle: the", "centre of the join"])


def trunk_row(svg, y):
    """A trunk ruled into lanes, one lane in the selection colour, and its panel's list."""
    x0, x1, ty, lanes, lane_h = 50, 420, y + 150, 6, 5
    base = bus_colour("network")
    svg.add(f'<rect x="{x0}" y="{ty}" width="{x1 - x0}" height="{lanes * lane_h}" fill="{base}" '
            f'stroke="{PANEL_EDGE}"/>')
    for k in range(1, lanes):
        svg.add(f'<line x1="{x0}" y1="{ty + k * lane_h}" x2="{x1}" y2="{ty + k * lane_h}" stroke="{PAGE}" '
                f'stroke-opacity="0.6" stroke-width="0.8"/>')
    chosen = 2
    svg.add(f'<rect x="{x0}" y="{ty + chosen * lane_h}" width="{x1 - x0}" height="{lane_h}" fill="{SELECTION}"/>')
    anchor = (300, ty + chosen * lane_h + lane_h / 2)
    rows = [("filter", "dbus"), ("▾ unix", "3 of 9"), ("", "sshd 790 ↔ dbus-broker 612"),
            ("", "kwin 1204 ↔ dbus-broker 612"), ("", "polkitd 655 ↔ dbus-broker 612"),
            ("▸ pipe", "0 of 3"), ("▸ shared", "1 of 2")]
    rect = panel(svg, 520, y + 64, "trunk · 14 buses", rows, width=300)
    fx = rect[0] + 78
    fy = rect[1] + 26 + 34 - 12
    svg.add(f'<rect x="{num(fx)}" y="{num(fy)}" width="{num(rect[2] - fx - 10)}" height="16" rx="2" fill="none" '
            f'stroke="{DIM}"/>')
    svg.add(f'<rect x="{num(fx + 2)}" y="{num(fy + 17 * 2 + 2)}" width="{num(rect[2] - fx - 14)}" height="15" '
            f'fill="{SELECTION}" fill-opacity="0.15"/>')
    hairline(svg, rect, anchor, colour=CAT["network"])
    svg.lines(50, y + 230, [
        "every drawn segment can be clicked; a segment carrying several buses",
        "lists them in collapsible sections by kind, with counts",
        "a filter matches any part of an entry's names, PIDs or kind, in any",
        "case; the headers show matched and total counts",
        "until one entry is chosen, every bus the segment carries is coloured;",
        "the chosen bus keeps the colour along its whole route, and in a trunk",
        "only its own lane, where the ruling places it",
    ], 12, TEXT, lead=17)


def dock_row(svg, y):
    wx0, wy0, ww, wh = 40, y + 64, 470, 320
    svg.add(f'<rect x="{wx0}" y="{wy0}" width="{ww}" height="{wh}" fill="{PAGE}" stroke="{GRID}"/>')
    edge = INSPECT_EDGE * K
    w = 170
    upper = panel(svg, wx0 + ww - edge - w, wy0 + edge, "sshd · 790", PROCESS_ROWS[:2], button="float", width=w)
    middle = panel(svg, upper[0], upper[3] + STACK_GAP * K, "code · libc.so.6", SLICE_ROWS[2:4], button="float",
                   width=w)
    lower = panel(svg, upper[0], middle[3] + STACK_GAP * K, "unix socket · bus", BUS_ROWS[:2], button="float",
                  width=w)
    bx, top_y, base_y = wx0 + 110, wy0 + 110, wy0 + 230
    svg.add(f'<rect x="{bx - 9}" y="{top_y}" width="18" height="{base_y - top_y}" fill="{CAT["network"]}" '
            f'fill-opacity="0.45"/>')
    svg.add(f'<rect x="{bx - 9}" y="{top_y + 52}" width="18" height="8" fill="none" stroke="{SELECTION}"/>')
    svg.add(f'<line x1="{bx + 9}" y1="{base_y + 20}" x2="{bx + 160}" y2="{base_y + 20}" stroke="{SELECTION}" '
            f'stroke-width="4"/>')
    lid, stripe, bus_at = (bx, top_y), (bx + 9, top_y + 56), (bx + 120, base_y + 20)
    hairline(svg, upper, lid)
    hairline(svg, middle, stripe)
    tie(svg, upper, lid, middle, stripe)
    hairline(svg, lower, bus_at, colour=CAT["network"])
    svg.lines(560, y + 100, [
        f"{DOCK_KEY}, or any dock button, docks every open panel",
        f"as one column at the window's top right, {g(INSPECT_EDGE)} px in:",
        "process, memory, bus from the top",
        "every hairline and the tie stay",
        "with n panels open, each after the first takes",
        "at most a 1/n share of the window's height and",
        "scrolls past it; the first takes what is left",
        f"{DOCK_KEY} again floats them all",
        "",
        "Esc closes the memory panel, then the bus",
        "panel, then the selection",
    ], 12, TEXT, lead=18)


def sheet_slots():
    svg = Svg(1000, 2000)
    header(svg, "ADR-311: the inspector's panel slots (proposed)", [
        "The inspector holds one panel per slot: the process; a memory slice, a part of the process, whose "
        "panel ties to the process's; and a bus, independent of the process, whose panel stands alone.",
        "Proposed, not built. Hairline, panel and placement measures are ADR-309's as the viewer draws them; "
        f"the {g(PICK_PX)} px pick band, the stacking, the slots and the contents window are ADR-311's and "
        "ADR-402's."])
    all_frame(svg, 134)
    rows = rows_layout(svg, 134 + FRAME_H + 12, [
        ("Where a slice's hairline ends", "Read every frame from the geometry as drawn: from a stripe's slot "
         "and its bytes in the card, never from its share of the addresses."),
        ("A segment that carries many buses", "The bus panel lists what the clicked segment carries, in "
         "collapsible sections with a text filter; the chosen bus changes colour along its whole route."),
        ("Docked", "Docking keeps the slots in one column, in slot order."),
    ], h=400)
    anchors_row(svg, next(rows))
    trunk_row(svg, next(rows))
    y = next(rows)
    dock_row(svg, y)
    svg.h = y + 400 + 16
    return svg
