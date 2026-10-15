"""Colour arithmetic as the viewer does it: sRGB and linear mixes, lighting, card and bus colours."""

from .values import BUS_TINT, CAT, FLOOR_ALBEDO, MUTE, ROLE


def rgb(h):
    return [int(h[i:i + 2], 16) for i in (1, 3, 5)]


def hexs(c):
    return "#" + "".join(f"{max(0, min(255, round(v))):02x}" for v in c)


def to_linear(v):
    v /= 255
    return v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4


def to_srgb(v):
    v = max(0.0, min(1.0, v))
    return 255 * (v * 12.92 if v <= 0.0031308 else 1.055 * v ** (1 / 2.4) - 0.055)


def mix(a, b, t):
    """Mixes two sRGB colours in sRGB, as Bevy's `Color::mix` on sRGB colours does."""
    return hexs([x + (y - x) * t for x, y in zip(rgb(a), rgb(b))])


def mix_linear(a, b, t):
    return hexs([to_srgb(to_linear(x) + (to_linear(y) - to_linear(x)) * t)
                 for x, y in zip(rgb(a), rgb(b))])


def lit(h, k):
    """A colour under light `k`, in linear light."""
    return hexs([to_srgb(to_linear(x) * k) for x in rgb(h)])


def card_colour(role, category, shade=0.0):
    """A stripe's colour: its role blended halfway toward the category (tower_parts.rs)."""
    c = [(r + k + 1) // 2 for r, k in zip(rgb(ROLE[role]), rgb(CAT[category]))]
    return shaded(hexs(c), shade)


def shaded(h, shade):
    """Leans a colour toward black or white by a family member's shade (SPEC §8)."""
    if shade < 0:
        return hexs([c * (1 + shade) for c in rgb(h)])
    return hexs([c + (255 - c) * shade for c in rgb(h)])


def bus_colour(category):
    """A bus's colour: its category drawn toward the floor (buses.rs `color`)."""
    return mix(CAT[category], FLOOR_ALBEDO, MUTE)


def bus_ink(colour):
    """A bus pattern's ink: its colour drawn toward white (buses.rs `ink`)."""
    return mix_linear(colour, "#ffffff", BUS_TINT)
