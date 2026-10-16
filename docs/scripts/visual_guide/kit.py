"""Helpers the sheets share: the common landscape, the calibrated reference size, rows and callout points."""

from .values import CARD_GAP, CARD_GAP_SHARE, FOOTPRINT, GIB, MIB
from .svg import View, frame
from .model import Tower, at, calibrate, sample_map, scene
from .draw import draw_tower


def landscape():
    """The six processes most sheets show, sized together."""
    return scene([
        Tower(*at(0, 0), "services", sample_map(3, 14), "systemd"),
        Tower(*at(1, 0), "network", sample_map(5, 10), "sshd"),
        Tower(*at(2, 0), "kernel core", None, "kworker/2:1"),
        Tower(*at(0, 1), "apps", sample_map(7, 30, 64 * MIB, (2 * GIB, 256 * MIB, 24 * GIB)), "firefox"),
        Tower(*at(1, 1), "shell & dev", sample_map(11, 5), "bash"),
        Tower(*at(2, 1), "media", sample_map(13, 16, 16 * MIB, (64 * MIB,)), "pipewire"),
    ])


REF = calibrate([t.cards for t in landscape() if t.cards])


def card_world(t, card, side="z", up=0.5, along=0.5):
    """A world point on a card's +z or +x face, `up` of the way up it and `along` across it."""
    y = t.slot_of(card) + (card.h - min(CARD_GAP, card.h * CARD_GAP_SHARE)) * up
    h = card.m * FOOTPRINT / 2
    if side == "z":
        return (t.x - h + 2 * h * along, y, t.z + h)
    return (t.x + h, y, t.z + h - 2 * h * along)


def card_point(v, t, card, side="z", up=0.5, along=0.5):
    """`card_world`'s point on the sheet."""
    return v.p(*card_world(t, card, side, up, along))


def rows_layout(svg, y, rows, h=246, gap=12):
    """Row frames down the sheet; yields each row's (y, title, caption) in turn."""
    for title, caption in rows:
        frame(svg, 16, y, svg.w - 32, h, title, caption, sub_width=svg.w - 60)
        yield y
        y += h + gap


def in_place(svg, y, t, s=11.0, ox=190, oy=178):
    """One tower alone on a patch of floor, for a row's left side."""
    v = View(svg, ox, y + oy, s)
    r = t.widest / 2 + 1.4
    v.floor(t.x - r, t.z - r, t.x + r, t.z + r, r)
    draw_tower(v, t)
    return v
