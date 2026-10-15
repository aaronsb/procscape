"""Vectors, cards and towers under the volume rule, sample processes, and bus routes as geometry."""

import math
from .values import (
    ARROW_BASE, ARROW_LENGTH, BAND_HEIGHT, BAND_WIDTH, BOX_MARGIN, BREAK_HEIGHT, CARD_HEIGHT,
    CELL_X, CELL_Z, CLEAR, FIT_HEIGHT, FOOTPRINT, GAMMA, GUARD_BYTES, KIB, LID_HEIGHT, LIFT,
    MAX_WIDTH, MIB, MIN_CARD_HEIGHT, MIN_WIDTH, NOMINAL_HEIGHT, OUTLINE_LIFT, OUTLINE_MARGIN, RAMP,
    SOLID_HEIGHT, SOLID_WIDTH, STUB, TURN_RADIUS, LID_OVERHANG, MIN_BREAK_HEIGHT, TRUNK_MAX_WIDTH,
    WEDGES,
)


def add(a, b):
    return tuple(x + y for x, y in zip(a, b))


def sub(a, b):
    return tuple(x - y for x, y in zip(a, b))


def scale(a, k):
    return tuple(x * k for x in a)


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def length(a):
    return math.sqrt(dot(a, a))


def unit(a):
    n = length(a)
    return scale(a, 1 / n) if n > 1e-9 else (0.0, 0.0, 0.0)


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


class Card:
    """A card: stripes bottom to top as (role, mark, bytes); sized by `stack`."""

    def __init__(self, stripes, note=None):
        self.stripes = [(r, m, GUARD_BYTES if r == "guard" else b) for r, m, b in stripes]
        self.note = note
        self.m = self.h = 1.0
        self.broken = False

    @property
    def bytes(self):
        return sum(b for _, _, b in self.stripes)


def file_card(ro, code, ro2, rw, mark=None, note=None):
    """A mapped file: its read-only, code, read-only and writable mappings in one card."""
    return Card([("read-only", mark, ro), ("code", mark, code), ("read-only", mark, ro2),
                 ("writable", mark, rw)], note)


def region(role, n, mark=None, note=None):
    return Card([(role, mark, n)], note)


def height_at(v, m):
    return max(MIN_CARD_HEIGHT, CARD_HEIGHT * v / (m * m))


def even(v):
    return min(MAX_WIDTH, max(MIN_WIDTH, v ** (1 / 3)))


def volumes(cards, ref):
    return [(c.bytes / ref) ** GAMMA for c in cards]


def uncapped(cards, ref):
    """A stack's height before its layout fits it, as calibration measures it (cards.rs)."""
    return sum(min(BREAK_HEIGHT, height_at(v, even(v))) for v in volumes(cards, ref))


def search(fails, holds, ok):
    bad, good = fails, holds
    for _ in range(40):
        mid = (bad + good) / 2
        if ok(mid):
            good = mid
        else:
            bad = mid
    return good


def size_cards(cards, ref):
    """The volume rule and a layout's fit (cards.rs, slots.rs `Fit`): volume
    v = (size / ref)^⅓, width m = v^⅓ within its bounds, height 0.25·v/m², broken past 4.
    A stack over 14.4 widens its cards by a common factor, then breaks its largest lower,
    then scales every card down; returns whether it scaled (its lid then stands twice as tall)."""
    vs = volumes(cards, ref)

    def total(k, brk):
        return sum(min(brk, height_at(v, min(MAX_WIDTH, even(v) * k))) for v in vs)

    widest = MAX_WIDTH / MIN_WIDTH
    if total(1.0, BREAK_HEIGHT) <= FIT_HEIGHT:
        widen = 1.0
    elif total(widest, BREAK_HEIGHT) > FIT_HEIGHT:
        widen = widest
    else:
        widen = search(1.0, widest, lambda k: total(k, BREAK_HEIGHT) <= FIT_HEIGHT)
    if total(widen, BREAK_HEIGHT) <= FIT_HEIGHT:
        brk = BREAK_HEIGHT
    elif total(widen, MIN_BREAK_HEIGHT) > FIT_HEIGHT:
        brk = MIN_BREAK_HEIGHT
    else:
        brk = search(BREAK_HEIGHT, MIN_BREAK_HEIGHT, lambda b: total(widen, b) <= FIT_HEIGHT)
    full = total(widen, brk)
    k = FIT_HEIGHT / full if full > FIT_HEIGHT else 1.0
    for c, v in zip(cards, vs):
        c.m = min(MAX_WIDTH, even(v) * widen)
        h = height_at(v, c.m)
        c.broken = h > brk
        c.h = min(h, brk) * k
    return k < 1.0


def calibrate(stacks):
    """The reference size that stands the median stack at the nominal height (cards.rs)."""
    stacks = [s for s in stacks if s]
    lo, hi = 1.0, float(1 << 50)
    for _ in range(80):
        mid = math.sqrt(lo * hi)
        heights = sorted(uncapped(s, mid) for s in stacks)
        if heights[len(heights) // 2] > NOMINAL_HEIGHT:
            lo = mid
        else:
            hi = mid
    return hi


class Tower:
    """One process's tower at a spot on the floor."""

    def __init__(self, x, z, category, cards=None, label=None, shade=0.0):
        self.x, self.z, self.category = x, z, category
        self.cards = cards or []
        self.label, self.shade = label, shade
        self.clipped = False

    @property
    def widest(self):
        if not self.cards:
            return FOOTPRINT * SOLID_WIDTH
        return max(c.m for c in self.cards) * FOOTPRINT

    @property
    def height(self):
        """Height of the cards, the lid's base."""
        return sum(c.h for c in self.cards) if self.cards else SOLID_HEIGHT

    @property
    def lid_width(self):
        """The lid: the top card's width plus its overhang (tower_parts.rs)."""
        top = self.cards[-1].m * FOOTPRINT if self.cards else FOOTPRINT * SOLID_WIDTH
        return top + LID_OVERHANG

    @property
    def lid_height(self):
        return LID_HEIGHT * (2 if self.clipped else 1)

    @property
    def box_width(self):
        """The widest box, lid included, as towers.rs measures a tower."""
        return max(self.widest, self.lid_width)

    @property
    def top(self):
        """Top of the lid above the floor."""
        return self.height + self.lid_height

    @property
    def half(self):
        """Half the selection box's width: where a bus's port stands (buses.rs)."""
        return self.box_width / 2 + BOX_MARGIN

    @property
    def port_y(self):
        """A port's height: the selection box's mid-height (routes/ports.rs)."""
        return (self.top + BOX_MARGIN) / 2

    def slot_of(self, card):
        bottom = 0.0
        for c in self.cards:
            if c is card:
                return bottom
            bottom += c.h
        raise ValueError(card)


def outline_edges(t):
    """The selection outline's corners (select.rs): clear of the tower's widest box and its
    lid, its base just above the floor; split into the edges a tower hides and the ones in front."""
    h = t.box_width / 2 + OUTLINE_MARGIN
    x0, x1, z0, z1 = t.x - h, t.x + h, t.z - h, t.z + h
    y0, y1 = OUTLINE_LIFT, t.top + OUTLINE_MARGIN
    back = [((x0, y0, z0), (x1, y0, z0)), ((x0, y0, z0), (x0, y0, z1)), ((x0, y0, z0), (x0, y1, z0))]
    front = [((x1, y0, z0), (x1, y0, z1)), ((x0, y0, z1), (x1, y0, z1)),
             ((x1, y0, z0), (x1, y1, z0)), ((x1, y0, z1), (x1, y1, z1)), ((x0, y0, z1), (x0, y1, z1)),
             ((x0, y1, z0), (x1, y1, z0)), ((x1, y1, z0), (x1, y1, z1)),
             ((x1, y1, z1), (x0, y1, z1)), ((x0, y1, z1), (x0, y1, z0))]
    return back, front


def round_corners(points, radius=TURN_RADIUS, wedges=WEDGES):
    """Rounds each turn on the floor into an in-plane bend (sweep.rs), keeping climbs sharp."""
    out = [points[0]]
    for i in range(1, len(points) - 1):
        a, b, c = points[i - 1], points[i], points[i + 1]
        d1, d2 = sub(b, a), sub(c, b)
        level = abs(d1[1]) < 1e-9 and abs(d2[1]) < 1e-9
        turn = length(cross(unit(d1), unit(d2)))
        if not level or turn < 1e-6:
            out.append(b)
            continue
        r = min(radius, length(d1) / 2, length(d2) / 2)
        u1, u2 = unit(d1), unit(d2)
        half = math.acos(max(-1.0, min(1.0, dot(u1, u2)))) / 2
        cut = r * math.tan(half)
        p1, p2 = sub(b, scale(u1, cut)), add(b, scale(u2, cut))
        bis = unit(sub(u2, u1))
        centre = add(b, scale(bis, r / math.cos(half)))
        a1 = math.atan2(p1[2] - centre[2], p1[0] - centre[0])
        a2 = math.atan2(p2[2] - centre[2], p2[0] - centre[0])
        while a2 - a1 > math.pi:
            a2 -= 2 * math.pi
        while a1 - a2 > math.pi:
            a2 += 2 * math.pi
        for k in range(wedges + 1):
            ang = a1 + (a2 - a1) * k / wedges
            out.append((centre[0] + r * math.cos(ang), b[1], centre[2] + r * math.sin(ang)))
    out.append(points[-1])
    return out


def trunk_width(n):
    """A trunk of `n` buses (routes/mod.rs `trunk_width`)."""
    # The 0.5 is mirrored from procscape/src/routes/mod.rs fn trunk_width, not checked by drift.py (#58).
    return min(TRUNK_MAX_WIDTH, BAND_WIDTH * (1 + 0.5 * math.log2(max(1, n))))


def path_length(points):
    return sum(length(sub(b, a)) for a, b in zip(points, points[1:]))


def head(t, sign, w):
    """A filled arrowhead centred `t` along, pointing along `sign`, in band coordinates."""
    tip, back, half = t + sign * ARROW_LENGTH * w / 2, t - sign * ARROW_LENGTH * w / 2, ARROW_BASE * w / 2
    return [(0, tip), (half, back), (-half, back)]


def port_out(t, dz=0.0):
    """A port on a tower's +x face: out a stub's length, then down to the floor (routes/mod.rs)."""
    x, y = t.x + t.half, t.port_y
    return [(x, y, t.z + dz), (x + STUB, y, t.z + dz), (x + STUB, LIFT, t.z + dz)]


def port_in(t, dz=0.0):
    """A port on a tower's −x face, reached from the floor."""
    x, y = t.x - t.half, t.port_y
    return [(x - STUB, LIFT, t.z + dz), (x - STUB, y, t.z + dz), (x, y, t.z + dz)]


class Lcg:
    """A fixed pseudo-random sequence, the same on every Python."""

    def __init__(self, seed):
        self.state = seed

    def __call__(self):
        self.state = (self.state * 6364136223846793005 + 1442695040888963407) % (1 << 64)
        return (self.state >> 11) / float(1 << 53)


def sample_map(seed, libs, heap=4 * MIB, big=(), marks=None):
    """A process's cards in address order: its program, heap, `big` anonymous regions,
    `libs` libraries with small regions between them, its stack and the kernel's pages.
    `marks` maps a card index to a mark for its stripes."""
    r = Lcg(seed)
    cards = [file_card(64 * KIB, 900 * KIB, 300 * KIB, 40 * KIB), region("heap", heap)]
    cards += [region("writable", n) for n in big]
    for i in range(libs):
        code = int((80 + 2400 * r() ** 2) * KIB)
        cards.append(file_card(code // 8, code, code // 4, max(4 * KIB, code // 30)))
        if r() < 0.35:
            cards.append(region("writable", int((4 + 400 * r()) * KIB)))
        if r() < 0.12:
            cards.append(region("guard", 0))
    cards += [region("stack", 132 * KIB), region("kernel", 16 * KIB), region("kernel", 8 * KIB)]
    for i, mark in (marks or {}).items():
        cards[i].stripes = [(role, mark, n) for role, _, n in cards[i].stripes]
    return cards


def scene(towers, ref=None):
    """Sizes the towers' cards against one reference, as a Rearrange does."""
    ref = ref or calibrate([t.cards for t in towers if t.cards])
    for t in towers:
        if t.cards:
            t.clipped = size_cards(t.cards, ref)
    return towers


def at(col, row):
    return col * CELL_X, row * CELL_Z


def sized(card, m, h, broken=False):
    """A card given its size directly, for a close-up of one rule."""
    card.m, card.h, card.broken = m, h, broken
    return card


def marked(card, mark):
    card.stripes = [(role, mark, n) for role, _, n in card.stripes]
    return card


def via_trays(a, b, legs, dz_a=0.0, dz_b=0.0):
    """A route from `a`'s +x port to `b`'s −x port through the floor points `legs`, each an
    (x, z) the run turns at."""
    pts = port_out(a, dz_a)
    pts += [(x, LIFT, z) for x, z in legs]
    pts += port_in(b, dz_b)
    return pts


def hump(points, at_z, half):
    """Raises a run along z over bands crossing it at `at_z`, `half` either side, with 0.15
    clear (routes/hops.rs): the band in depth hops over the one across."""
    out = []
    top = LIFT + BAND_HEIGHT + CLEAR
    for a, b in zip(points, points[1:]):
        out.append(a)
        if abs(a[0] - b[0]) < 1e-9 and abs(a[1] - LIFT) < 1e-9 and abs(b[1] - LIFT) < 1e-9 \
                and min(a[2], b[2]) < at_z < max(a[2], b[2]):
            s = 1 if b[2] > a[2] else -1
            z0, z1 = at_z - s * half, at_z + s * half
            out += [(a[0], LIFT, z0 - s * RAMP), (a[0], top, z0), (a[0], top, z1), (a[0], LIFT, z1 + s * RAMP)]
    out.append(points[-1])
    return out


def key(p):
    return tuple(round(c, 4) for c in p)


def shared_pieces(paths):
    """Cuts axis-aligned paths where others join or leave them and counts the buses on each
    piece, as a trunk's segments learn their counts (routes/trunks.rs)."""
    def line_of(a, b):
        axis = next(i for i in range(3) if abs(a[i] - b[i]) > 1e-9)
        return axis, tuple(round(a[i], 4) for i in range(3) if i != axis)

    stops = {}
    for path in paths:
        for a, b in zip(path, path[1:]):
            axis, fixed = line_of(a, b)
            stops.setdefault((axis, fixed), set()).update({round(a[axis], 4), round(b[axis], 4)})
    counts = {}
    order = []
    for path in paths:
        for a, b in zip(path, path[1:]):
            axis, fixed = line_of(a, b)
            lo, hi = sorted((a[axis], b[axis]))
            cuts = sorted(c for c in stops[(axis, fixed)] if lo - 1e-6 <= c <= hi + 1e-6)
            for c0, c1 in zip(cuts, cuts[1:]):
                p, q = list(a), list(a)
                p[axis], q[axis] = c0, c1
                k = (key(p), key(q))
                if k not in counts:
                    order.append(k)
                counts[k] = counts.get(k, 0) + 1
    return [(a, b, counts[(a, b)]) for a, b in order]
