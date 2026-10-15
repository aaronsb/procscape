"""ADR-311's concept sheet: a memory slice's panel, a second panel of the inspector's kind,
stacked under its process's panel, tied by its own hairline to one stripe and by a tie to the
process's panel. Proposed, not built: the values not mirrored from the viewer are the record's."""

from .values import (
    BROKEN_END, CARD_GAP, CARD_GAP_SHARE, CAT, DIM, DOCK_KEY, FOOTPRINT, GRID, HAIRLINE_ALPHA,
    HAIRLINE_LAND, HAIRLINE_WIDTH, INSPECT_CLEAR, INSPECT_EDGE, INSPECT_GAP, KIB, MIB, PAGE, SELECTION,
    TEXT,
)
from .svg import Svg, View, callout, frame, g, header, num, wrap
from .model import Card, Tower, at, sample_map, scene, sized
from .draw import draw_scene, draw_tower
from .kit import REF, rows_layout
from .inspector_sheet import INK, K, PROCESS_ROWS, hairline, landing, outline_of, panel

# The record's proposed values (ADR-311), not yet in the viewer.
PICK_PX = 6.0      # the least height a stripe picks across on screen, in logical pixels
STACK_GAP = INSPECT_CLEAR  # between stacked panels: the inspector's clear space, 8 px

SLICE_ROWS = [("Start", "0x7f3a1c228000"), ("End", "0x7f3a1c3b0000"), ("Size", "1.5 MiB · 392 × 4 KiB"),
              ("Perms", "r-xp: read, execute"), ("Role", "code"), ("Backing", "libc.so.6 · library"),
              ("Offset", "0x28000"), ("Device", "259:3 · inode 1311021"), ("Card", "card 3 of 21, stripe 2")]


def stripe_bounds(card, index):
    """A stripe's place in its card as fractions of the card's bytes (tower_parts.rs)."""
    total = max(1, card.bytes)
    below = sum(n for _, _, n in card.stripes[:index])
    return below / total, (below + card.stripes[index][2]) / total


def drawn_height(card):
    return card.h - min(CARD_GAP, card.h * CARD_GAP_SHARE)


def anchor_fraction(card, index):
    """Where a slice's dot sits up its card (ADR-311 decision 6): the stripe's centre; in a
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
    """The tie between the panels: from where the parent's hairline lands to where the slice's
    lands, down their tower-facing edge when stacked."""
    a, b = landing(upper, upper_anchor), landing(lower, lower_anchor)
    svg.add(f'<line x1="{num(a[0], 1)}" y1="{num(a[1], 1)}" x2="{num(b[0], 1)}" y2="{num(b[1], 1)}" '
            f'stroke="{INK}" stroke-opacity="{g(HAIRLINE_ALPHA)}" stroke-width="{g(HAIRLINE_WIDTH * K)}"/>')


FRAME_H = 700


def both_frame(svg, top):
    frame(svg, 16, top, 968, FRAME_H, "A slice's panel under its process's panel",
          "With sshd selected, a click on one stripe of its tower opens a second panel. It stacks "
          f"{g(STACK_GAP)} px under the process's panel, its own hairline runs to that stripe, and a tie "
          "joins the two panels where their hairlines land.", sub_width=930)
    towers = scene([Tower(*at(0, 0), "network", sample_map(5, 10), "sshd"),
                    Tower(*at(1, 0), "services", sample_map(3, 6), "cron")], REF)
    t = towers[0]
    v = View(svg, 230, top + 330, 16)
    r = 16.0
    svg.clip(17, top + 60, 966, FRAME_H - 61)
    draw_scene(v, towers, selected=t, floor=(t.x - 7, t.z - 7, t.x + r, t.z + r, 4.8))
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
    lower = panel(svg, x, upper[3] + STACK_GAP * K, "code · libc.so.6 · sshd 790", SLICE_ROWS,
                  notes=["From the map as last applied. Resident sizes:", "not read until the focus tier reads them."])
    hairline(svg, upper, lid)
    hairline(svg, lower, stripe)
    tie(svg, upper, lid, lower, stripe)
    cx = 640
    callout(svg, lid, (40, top + 100), wrap("the process's hairline ends on the centre of the lid (ADR-309)",
                                            200, 12))
    callout(svg, stripe, (40, top + FRAME_H - 70),
            wrap("the slice's dot: the centre of its stripe as drawn, on the face turned toward the camera; "
                 "the stripe is outlined in the selection colour while its panel is open", 330, 12))
    gap = (upper[3] + lower[1]) / 2
    callout(svg, (upper[0], gap), (cx, gap + 4),
            wrap(f"stacked {g(STACK_GAP)} px under the process's panel, flush with its edge; the tie runs down "
                 "that edge from where one hairline lands to where the other does, so the two lines and the "
                 "tie read as one bracket. Where stacking fails: above it, then beside the tower; never over "
                 "a reserved area such as the legend", 320, 12))
    title_y = lower[1] + 17
    callout(svg, (lower[2] - 24, title_y - 4), (cx, title_y + 120),
            wrap("titled with the slice and its process; its close button closes it alone, and Esc closes "
                 "it before the selection", 320, 12))
    rows_y = lower[1] + 150
    callout(svg, (lower[2], rows_y), (cx, rows_y + 80),
            wrap("only what the map read: addresses (positions under --conceal), size, permissions, role, "
                 "backing, offset, device and inode, and where the slice sits in its card", 320, 12))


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


def dock_row(svg, y):
    wx0, wy0, ww, wh = 40, y + 64, 470, 250
    svg.add(f'<rect x="{wx0}" y="{wy0}" width="{ww}" height="{wh}" fill="{PAGE}" stroke="{GRID}"/>')
    edge = INSPECT_EDGE * K
    w = 150
    upper = panel(svg, wx0 + ww - edge - w, wy0 + edge, "sshd · 790", PROCESS_ROWS[:2], button="float", width=w)
    lower = panel(svg, upper[0], upper[3] + STACK_GAP * K, "code · libc.so.6", SLICE_ROWS[2:4], button="float",
                  width=w)
    bx, top_y, base_y = wx0 + 110, wy0 + 120, wy0 + 220
    svg.add(f'<rect x="{bx - 9}" y="{top_y}" width="18" height="{base_y - top_y}" fill="{CAT["network"]}" '
            f'fill-opacity="0.45"/>')
    svg.add(f'<rect x="{bx - 9}" y="{top_y + 52}" width="18" height="8" fill="none" stroke="{SELECTION}"/>')
    lid, stripe = (bx, top_y), (bx + 9, top_y + 56)
    hairline(svg, upper, lid)
    hairline(svg, lower, stripe)
    tie(svg, upper, lid, lower, stripe)
    svg.lines(560, y + 100, [
        f"{DOCK_KEY}, or either dock button, docks both panels",
        f"as one column at the window's top right, {g(INSPECT_EDGE)} px in:",
        "the process's panel on top, the slice's under it",
        "both hairlines and the tie stay",
        "the slice's panel takes at most half the window's",
        "height and scrolls past it; the process's panel",
        "scrolls in what is left",
        f"{DOCK_KEY} again floats both",
    ], 12, TEXT, lead=18)


def sheet_slice():
    svg = Svg(1000, 2000)
    header(svg, "ADR-311: a memory slice's panel (proposed)", [
        "An object that is part of an inspected object opens a second panel of the inspector's kind, tied by "
        "its own hairline to its own geometry and by a tie to its parent's panel. The first is a memory slice: "
        "what one stripe of the selected tower stands for.",
        "Proposed, not built. Hairline, panel and placement measures are ADR-309's as the viewer draws them; "
        f"the {g(PICK_PX)} px pick band and the stacking are this record's."])
    both_frame(svg, 134)
    rows = rows_layout(svg, 134 + FRAME_H + 12, [
        ("Where a slice's hairline ends", "Read every frame from the geometry as drawn: from a stripe's slot "
         "and its bytes in the card, never from its share of the addresses."),
        ("Docked", "Docking keeps the two panels together, the slice's under the process's."),
    ], h=330)
    anchors_row(svg, next(rows))
    y = next(rows)
    dock_row(svg, y)
    svg.h = y + 330 + 16
    return svg
