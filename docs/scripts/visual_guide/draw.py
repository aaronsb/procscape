"""Drawing the model: cards, towers, swept bands and trunks, and scenes painted back to front."""

from .values import (
    ARROW_CLEAR, ARROW_GAP, ARROW_LENGTH, ARROW_OFFSET, ARROW_PERIOD, ARROW_TINT, BAND_HEIGHT,
    BAND_WIDTH, BROKEN_END, CARD_GAP, CARD_GAP_SHARE, CAT, EDGE_SHADE, FOOTPRINT, GRID, KIND,
    LABEL_FONT, LABEL_LIFT, LIFT, MARK, PERIOD, SELECTION, SOLID_HEIGHT, SOLID_WIDTH, TOP_LIGHT,
    X_LIGHT, Z_LIGHT,
)
from .colour import bus_colour, bus_ink, card_colour, lit, mix_linear, shaded
from .svg import num
from .model import (
    add, cross, dot, head, length, outline_edges, path_length, round_corners, scale, sub,
    trunk_width, unit,
)


def draw_card(v, x, z, bottom, card, category, shade, alpha_join=0.3):
    """One card's boxes (tower_parts.rs `card_parts`): a box per stripe, sized by its share
    of the bytes; a broken card shows them in two solid ends joined by a translucent section."""
    width = card.m * FOOTPRINT
    drawn = card.h - min(CARD_GAP, card.h * CARD_GAP_SHARE)
    windows = [(0.0, BROKEN_END), (1 - BROKEN_END, 1.0)] if card.broken else [(0.0, 1.0)]
    total = max(1, card.bytes)
    for lo, hi in windows:
        below, start = 0, 0.0
        for role, mark, n in card.stripes:
            below += n
            end = below / total
            a, b = max(start, lo), min(end, hi)
            if b > a:
                pattern, ink = MARK.get(mark, (None, None))
                y0, y1 = bottom + drawn * a, bottom + drawn * b
                v.box((x, (y0 + y1) / 2, z), (width, y1 - y0, width), card_colour(role, category, shade),
                      pattern, ink, hide_bottom=a > lo, hide_top=b < hi)
            start = end
    if card.broken:
        role = max(card.stripes, key=lambda s: s[2])[0]
        y0, y1 = bottom + drawn * BROKEN_END, bottom + drawn * (1 - BROKEN_END)
        v.box((x, (y0 + y1) / 2, z), (width, y1 - y0, width), card_colour(role, category, shade),
              alpha=alpha_join)


def draw_tower(v, t, label=True, label_size=LABEL_FONT):
    """A tower: its cards bottom to top and its lid (tower_parts.rs `parts`), and its label."""
    shade = t.shade
    body = shaded(CAT[t.category], shade)
    v.svg.begin_edges()
    if t.cards:
        bottom = 0.0
        for c in t.cards:
            draw_card(v, t.x, t.z, bottom, c, t.category, shade)
            bottom += c.h
    else:
        w = FOOTPRINT * SOLID_WIDTH
        v.box((t.x, SOLID_HEIGHT / 2, t.z), (w, SOLID_HEIGHT, w), body)
    lid = t.lid_width
    v.box((t.x, t.height + t.lid_height / 2, t.z), (lid, t.lid_height, lid), body)
    v.svg.end_edges()
    if label:
        tower_label(v, t, label_size)
    return t.top


def tower_label(v, t, size=LABEL_FONT, above=0.0, corner=None):
    """A process label in its category colour over the lid's back corner (labels.rs), or over
    `corner` when given."""
    if t.label:
        x, _ = v.p(t.x, 0, t.z)
        h = t.lid_width / 2
        corner = corner or (t.x - h, t.top, t.z - h)
        _, y = v.p(corner[0], corner[1] + LABEL_LIFT + above, corner[2])
        v.svg.text(x, y, t.label, size, CAT[t.category], anchor="middle")


def band(v, points, colour, pattern="solid", width=BAND_WIDTH, lanes=1, arrows=None,
         along0=0.0, stretch=None, world=False, rounded=True, edges=True):
    """A swept band (sweep.rs, faceted.wesl): its visible wide face, its pattern in a lighter
    tone of its colour, a trunk's lane ruling, and a single band's direction marks.

    `along0` is the distance from the band's origin to `points[0]`, so a band drawn in pieces
    keeps its pattern's phase and marks; `stretch` is the single-band stretch, from and to,
    in distance from the origin, that a mark must stay inside."""
    pts = round_corners(points) if rounded else list(points)
    segs = []
    along = along0
    across = None
    for a, b in zip(pts, pts[1:]):
        d = unit(sub(b, a))
        flat = (d[0], 0.0, d[2])
        if length(flat) > 1e-6:
            f = unit(flat)
            across = (-f[2], 0.0, f[0])
        segs.append([a, b, d, length(sub(b, a)), along, across])
        along += segs[-1][3]
    first = next((s[5] for s in segs if s[5] is not None), (0.0, 0.0, 1.0))
    for s in segs:
        if s[5] is None:
            s[5] = first
        first = s[5]
    # Offsets at each vertex, mitred where the band turns on the floor.
    left, right = [], []
    for i, p in enumerate(pts):
        a_prev = segs[i - 1][5] if i > 0 else segs[0][5]
        a_next = segs[i][5] if i < len(segs) else segs[-1][5]
        m = unit(add(a_prev, a_next))
        k = 1 / max(0.2, dot(m, a_prev))
        left.append(add(p, scale(m, k * width / 2)))
        right.append(sub(p, scale(m, k * width / 2)))
    ink = bus_ink(colour)
    period = PERIOD if world else width
    for i, (a, b, d, ln, at, ac) in enumerate(segs):
        if ln < 1e-9:
            continue
        n = unit(cross(ac, d))
        light = TOP_LIGHT if abs(n[1]) >= 0.5 else (X_LIGHT if abs(n[0]) > abs(n[2]) else Z_LIGHT)
        quad = [left[i], left[i + 1], right[i + 1], right[i]]
        v.poly(quad, lit(colour, light))
        if world and abs(n[1]) >= 0.5:
            local = [(q[0], q[2]) for q in quad]
            v.patterned((0, a[1], 0), (1, 0, 0), (0, 0, 1), local, pattern, lit(ink, light), period)
        elif not world:
            local = [(dot(sub(q, a), ac), dot(sub(q, a), d) + at) for q in quad]
            v.patterned(a, ac, d, local, pattern, lit(ink, light), period, shift=at)
    if lanes > 1:
        e = lit(colour, TOP_LIGHT * EDGE_SHADE)
        for k in range(1, lanes):
            f = k / lanes
            v.polyline([add(r, scale(sub(l, r), f)) for l, r in zip(left, right)], e, 0.8)
    if arrows and lanes == 1:
        total = along
        s0, s1 = stretch if stretch else (along0, total)
        w = width
        reach = (ARROW_GAP + ARROW_LENGTH / 2) * w if arrows == "two" else ARROW_LENGTH / 2 * w
        mark_ink = mix_linear(colour, "#ffffff", ARROW_TINT)
        c = ARROW_OFFSET * w
        while c + reach <= s1 + 1e-9:
            if c - reach >= s0 - 1e-9 and along0 - 1e-9 <= c <= total + 1e-9:
                seg = next((s for s in segs if s[4] - 1e-9 <= c <= s[4] + s[3] + 1e-9 and s[3] > 1e-9), None)
                if seg:
                    a, b, d, ln, at, ac = seg
                    t = c - at
                    n = unit(cross(ac, d))
                    light = TOP_LIGHT if abs(n[1]) >= 0.5 else (X_LIGHT if abs(n[0]) > abs(n[2]) else Z_LIGHT)
                    heads = [head(t, 1, w)] if arrows == "one" else [head(t + ARROW_GAP * w, 1, w),
                                                                    head(t - ARROW_GAP * w, -1, w)]
                    for hd in heads:
                        v.plane(a, ac, d, hd, lit(colour, light),
                                extra=f' stroke="{lit(colour, light)}" stroke-width="{num(2 * ARROW_CLEAR * w, 3)}" '
                                      'stroke-linejoin="round"')
                    for hd in heads:
                        v.plane(a, ac, d, hd, lit(mark_ink, light))
            c += ARROW_PERIOD * w
    if edges:
        e = lit(colour, TOP_LIGHT * EDGE_SHADE)
        v.polyline(left, e, 0.9)
        v.polyline(right, e, 0.9)
        v.line(left[0], right[0], e, 0.9)
        v.line(left[-1], right[-1], e, 0.9)
    return along


class Route:
    """A bus's centreline from its origin, drawn in pieces so towers can stand between them:
    the stub and drop at the first tower, the run on the floor, and the climb at the last."""

    def __init__(self, points, category, kind, width=BAND_WIDTH, lanes=1, arrows="kind"):
        self.points, self.category, self.kind = points, category, kind
        self.width, self.lanes = width, lanes
        self.colour = bus_colour(category)
        self.pattern, kind_arrows = KIND[kind]
        self.arrows = kind_arrows if arrows == "kind" else arrows
        self.total = path_length(points)

    def draw(self, v, i0=0, i1=None, stretch=None):
        i1 = len(self.points) - 1 if i1 is None else i1
        along0 = path_length(self.points[:i0 + 1])
        band(v, self.points[i0:i1 + 1], self.colour, self.pattern, self.width, self.lanes,
             self.arrows if self.lanes == 1 else None, along0, stretch or (0.0, self.total))


def rails(v, a, b, half):
    """A tray's two edge rails beside the floor run from `a` to `b` (routes/mod.rs)."""
    d = unit(sub(b, a))
    side = (-d[2], 0, d[0])
    for k in (1, -1):
        off = scale(side, k * half)
        v.line(add(a, off), add(b, off), lit(GRID, 1.6), 1.0)


def draw_scene(v, towers, routes=(), selected=None, floor=None, labels=True):
    """A floor, its buses and towers, painted back to front: floor runs first, then each
    tower with its own ports (a −x climb behind it, a +x stub in front)."""
    if floor:
        v.floor(*floor)
    for r in routes:
        r.draw(v, 2, len(r.points) - 3)
    order = sorted(towers, key=lambda t: (t.x + t.z, t.x))
    for t in order:
        for r in routes:
            if r.points[-1][0] < t.x and abs(r.points[-1][2] - t.z) < t.half + 1e-6 \
                    and abs(r.points[-1][0] - (t.x - t.half)) < 1e-6:
                r.draw(v, len(r.points) - 3, len(r.points) - 1)
        if t is selected:
            back, front = outline_edges(t)
            for a, b in back:
                v.line(a, b, SELECTION, 2)
        draw_tower(v, t, label=labels and t is not selected)
        if t is selected:
            for a, b in front:
                v.line(a, b, SELECTION, 2)
            if labels:
                tower_label(v, t, corner=back[2][1])
        for r in routes:
            if abs(r.points[0][0] - (t.x + t.half)) < 1e-6 and abs(r.points[0][2] - t.z) < t.half + 1e-6:
                r.draw(v, 0, 2)


def bus_slab(v, x0, x1, z, category, kind, along0=0.0):
    """A close-up of a straight piece of band along x: its body and its patterned top."""
    colour = bus_colour(category)
    v.box(((x0 + x1) / 2, LIFT, z), (x1 - x0, BAND_HEIGHT, BAND_WIDTH), colour)
    band(v, [(x0, LIFT + BAND_HEIGHT / 2, z), (x1, LIFT + BAND_HEIGHT / 2, z)], colour,
         KIND[kind][0], along0=along0, edges=False)


def draw_pieces(v, pieces, category, kind):
    """Each piece as a band, or a trunk ruled into one lane per bus, overlapping at joints."""
    colour = bus_colour(category)
    for a, b, n in sorted(pieces, key=lambda p: (p[2] > 1, -(p[0][1] + p[1][1]))):
        w = trunk_width(n) if n > 1 else BAND_WIDTH
        d = unit(sub(b, a))
        ext = w / 2 if abs(d[1]) < 1e-9 else 0.0
        band(v, [sub(a, scale(d, ext)), add(b, scale(d, ext))], colour, KIND[kind][0], w,
             lanes=n, world=n > 1, rounded=False)
