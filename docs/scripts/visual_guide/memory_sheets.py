"""Guide sheets on towers, memory marks and the legend."""

import math
from .values import (
    BREAK_HEIGHT, BROKEN_END, CARD_GAP, CARD_GAP_SHARE, CARD_HEIGHT, CAT, CATEGORIES, CELL_X,
    CELL_Z, DIM, FAMILY_RAMP, FIT_HEIGHT, FOOTPRINT, GAMMA, GIB, KIB, KIND, KINDS, LEGEND_FONT,
    LEGEND_MARGIN, LEGEND_SWATCH, LID_HEIGHT, LID_OVERHANG, LIFT, MARK, MARKS, MARK_GROUND,
    MAX_CARDS, MAX_WIDTH, MIB, MIN_CARD_HEIGHT, MIN_WIDTH, NOMINAL_HEIGHT, OUTLINE_LIFT,
    OUTLINE_MARGIN, PAGE, PANEL_EDGE, PATTERN_NAMES, RESERVATION_BYTES, ROLE, ROLES, SOLID_HEIGHT,
    STRATUM_NAMES, TEXT, TOWER_CAP, NOT_COLLECTED,
)
from .colour import bus_colour, card_colour
from .svg import Svg, View, callout, frac, frame, g, header, pct, size_text, wrap
from .model import Card, Tower, at, file_card, marked, region, sample_map, scene, sized
from .draw import band, draw_card, draw_scene, draw_tower
from .legend import legend_grid, legend_groups, legend_panel, legend_size, legend_strip
from .kit import REF, card_point, in_place, landscape, rows_layout
from .terminal_sheets import draw_terminals, term_tower_at


def sheet_towers():
    svg = Svg(1000, 2280)
    header(svg, "Towers and memory cards", [
        "Every process is a tower on its cell of the floor, its memory map stacked inside it as "
        "cards. The cards' tint, the lid and the label carry the process's category."])

    frame(svg, 16, 84, 968, 430, "A corner of the landscape",
          f"Six processes on a block of 3 × 2 cells, each cell {g(CELL_X)} across and {g(CELL_Z)} deep; "
          "pipewire is selected.")
    towers = landscape()
    v = View(svg, 470, 268, 11)
    draw_scene(v, towers, selected=towers[5], floor=(-4.8, -6.5, 24.0, 19.5))
    ss, kw, ff, pw = towers[1], towers[2], towers[3], towers[5]
    callout(svg, v.p(ff.x, ff.height + 1.3, ff.z), (30, 150),
            ["label: the process name in", "its category colour"])
    callout(svg, card_point(v, ff, ff.cards[20], up=0.5, along=0.1), (30, 236),
            ["cards: memory in address", "order, tinted toward the", "category colour"])
    callout(svg, card_point(v, ff, ff.cards[2], up=0.5, along=0.1), (30, 340),
            wrap(f"a large process stands wider and taller; a layout fits every tower to {g(FIT_HEIGHT)}", 190, 12))
    callout(svg, v.p(ss.x + 0.6, ss.top, ss.z + 0.6), (790, 172),
            wrap(f"lid: the category colour, {g(LID_HEIGHT)} tall, {g(LID_OVERHANG)} wider than the top card",
                 190, 12))
    callout(svg, v.p(kw.x + 0.88, SOLID_HEIGHT * 0.6, kw.z), (790, 280),
            ["no readable map (a kernel", "thread): one solid block in", "the category colour"])
    callout(svg, v.p(pw.x + pw.half, pw.height * 0.4, pw.z - pw.half * 0.2), (790, 388),
            wrap(f"selected: a pale outline {g(OUTLINE_MARGIN)} clear of the tower and its lid, its base "
                 f"{g(OUTLINE_LIFT)} above the floor", 190, 12))

    rows = rows_layout(svg, 526, [
        ("Cards stack in address order",
         "Lowest addresses at the floor: the program, its heap, then libraries and anonymous memory, "
         "with the stack and the kernel's pages at the top. Gaps between regions are not drawn."),
        ("One card per mapped object",
         "Consecutive regions mapping one file (same device, inode and path) form one card, striped by "
         "role, each stripe as thick as its share of the bytes. Every other region is its own card."),
        ("Size: the volume rule",
         f"Volume is (bytes / ref)^{frac(GAMMA)}, with ref set on the first snapshot and at each Rearrange "
         f"so the median tower stands {g(NOMINAL_HEIGHT)}. Width and height share it: "
         f"{g(2 ** (1 / GAMMA))} times the bytes is twice the volume."),
        ("Broken cards",
         f"A card still taller than {g(BREAK_HEIGHT)} at its widest is drawn like a broken chart axis: "
         f"two solid ends of {pct(BROKEN_END)} each and a translucent join, {g(BREAK_HEIGHT)} tall together."),
        ("Colour",
         "A card is its role colour blended halfway toward the category colour. Members of a family "
         f"step from {frac(FAMILY_RAMP, True)} toward black to {frac(FAMILY_RAMP, True)} toward white in PID order."),
        ("Lids and clipped towers",
         f"A layout fits each tower to {g(FIT_HEIGHT)}, {pct(FIT_HEIGHT / TOWER_CAP)} of the {g(TOWER_CAP)} "
         "cap: past that its cards widen, then its largest break lower, and only then does every card "
         "scale down, its lid standing twice as tall to say so."),
    ])

    # -- address order
    y = next(rows)
    sshd = scene([Tower(0, 0, "network", sample_map(5, 10), "sshd")], REF)[0]
    v = View(svg, 190, y + 178, 11)
    v.floor(-3.5, -3.5, 3.5, 3.5, 3.5)
    draw_tower(v, sshd)
    cards = sshd.cards
    callout(svg, card_point(v, sshd, cards[0], "x"), (300, y + 214), "the program's own file")
    callout(svg, card_point(v, sshd, cards[1], "x"), (300, y + 190), "heap")
    callout(svg, card_point(v, sshd, cards[-3], "x", along=0.3), (300, y + 120), "stack")
    callout(svg, card_point(v, sshd, cards[-1], "x", along=0.3), (300, y + 96), "kernel pages: vvar, vdso")
    near = Tower(0, 0, "network", cards[:5])
    v = View(svg, 620, y + 200, 30)
    v.floor(-2.4, -2.4, 2.4, 2.4, 1.2)
    for c in near.cards:
        draw_card(v, 0, 0, near.slot_of(c), c, "network", 0)
    top = near.slot_of(near.cards[1])
    gx, gy = v.p(near.cards[0].m * 1.1, top - 0.06, near.cards[0].m * 1.1)
    callout(svg, (gx, gy), (800, y + 196), [f"{g(CARD_GAP)} gap between cards", f"(at most {pct(CARD_GAP_SHARE)} of a card's slot)"])
    callout(svg, card_point(v, near, near.cards[2], "x", along=0.2), (800, y + 140), "anonymous memory")

    # -- one card per object
    y = next(rows)
    libc = file_card(160 * KIB, 1600 * KIB, 400 * KIB, 52 * KIB)
    t = scene([Tower(0, 0, "network", sample_map(5, 10)[:6] + [libc] + sample_map(5, 10)[6:])], REF)[0]
    v = View(svg, 190, y + 178, 11)
    v.floor(-3.5, -3.5, 3.5, 3.5, 3.5)
    draw_tower(v, t)
    callout(svg, card_point(v, t, libc, "x"), (300, y + 150), "libc.so.6: one card")
    one = Tower(0, 0, "network", [sized(libc, 1.0, 2.4)])
    v = View(svg, 620, y + 214, 46)
    draw_card(v, 0, 0, 0, libc, "network", 0)
    shares = [s[2] for s in libc.stripes]
    total = sum(shares)
    below = 0
    labels = [f"{role} ({what}{size_text(n)})" for (role, _, n), what in
              zip(libc.stripes, ("headers, ", "", "constants, ", "data, "))]
    ys = [y + 214, y + 168, y + 122, y + 96]
    for (role, _, n), label, ty in zip(libc.stripes, labels, ys):
        mid = (below + n / 2) / total
        below += n
        callout(svg, card_point(v, one, libc, "x", up=mid, along=0.3), (800, ty), label)

    # -- volume rule
    y = next(rows)
    small = scene([Tower(-3.5, 0, "shell & dev", sample_map(11, 5), "bash"),
                   Tower(5.5, 0, "apps", sample_map(7, 30, 64 * MIB, (2 * GIB, 256 * MIB, 24 * GIB)), "firefox")], REF)
    v = View(svg, 200, y + 190, 8)
    v.floor(-8, -4.5, 10, 4.5, 4.5)
    for tw in small:
        draw_tower(v, tw)
    v = View(svg, 520, y + 150, 30)
    for k, d in zip((1, 8, 64), (-2.6, 0.0, 2.9)):
        vol = k ** (1 / 3)
        m = vol ** (1 / 3)
        c = sized(region("heap", k), m, CARD_HEIGHT * vol / (m * m))
        draw_card(v, d, -d, 0, c, "network", 0)
        px, py = v.p(d + m * 1.1, 0, -d + m * 1.1)
        svg.text(px, py + 18, f"{k}× the bytes", 12, TEXT, anchor="middle")
        svg.text(px, py + 33, f"volume {round(vol)}, {m * FOOTPRINT:.2f} wide", 11, DIM, anchor="middle")
    svg.para(800, y + 96, f"A card grows evenly: width {g(FOOTPRINT)}·v^⅓ within "
             f"{g(FOOTPRINT * MIN_WIDTH)}–{g(FOOTPRINT * MAX_WIDTH)}, height {g(CARD_HEIGHT)}·v / m² "
             f"(at least {g(MIN_CARD_HEIGHT)}). Where a width bound binds, height takes up the rest.",
             190, 11.5, DIM)

    # -- broken cards
    y = next(rows)
    body = sample_map(17, 9)
    big = region("writable", 3 * GIB)
    tb = scene([Tower(0, 0, "storage", body[:5] + [big] + body[5:], "postgres")], REF)[0]
    sized(big, MAX_WIDTH, BREAK_HEIGHT, True)
    v = View(svg, 190, y + 194, 10)
    v.floor(-4, -4, 4, 4, 4)
    draw_tower(v, tb)
    callout(svg, card_point(v, tb, big, "x", along=0.2), (300, y + 150), "a broken card")
    one = Tower(0, 0, "storage", [sized(region("writable", 3 * GIB), 1.4, BREAK_HEIGHT, True)])
    v = View(svg, 620, y + 226, 27)
    draw_card(v, 0, 0, 0, one.cards[0], "storage", 0)
    c = one.cards[0]
    callout(svg, card_point(v, one, c, "x", up=0.85, along=0.3), (790, y + 96), f"solid end, {pct(BROKEN_END)}")
    callout(svg, card_point(v, one, c, "x", up=0.5, along=0.3), (790, y + 150), ["translucent join,", "tinted in its colour"])
    callout(svg, card_point(v, one, c, "x", up=0.15, along=0.3), (790, y + 214), f"solid end, {pct(BROKEN_END)}")

    # -- colour
    y = next(rows)
    fam = scene([Tower(x, 0, "message bus", sample_map(19, 6), "dbus-broker", s)
                 for x, s in ((-6.0, -FAMILY_RAMP), (0.0, 0.0), (6.0, FAMILY_RAMP))], REF)
    v = View(svg, 220, y + 180, 9)
    v.floor(-9, -3.5, 9, 3.5, 3.5)
    for tw in fam:
        draw_tower(v, tw, label=False)
    svg.text(80, y + 232, "three members of one family, in PID order", 11, DIM)
    xs = 480
    for i, (role, cat) in enumerate((("heap", "network"), ("code", "graphics"), ("stack", "storage"))):
        yy = y + 92 + i * 52
        svg.add(f'<rect x="{xs}" y="{yy}" width="34" height="34" rx="3" fill="{ROLE[role]}"/>')
        svg.text(xs + 46, yy + 22, "+", 16, DIM)
        svg.add(f'<rect x="{xs + 66}" y="{yy}" width="34" height="34" rx="3" fill="{CAT[cat]}"/>')
        svg.text(xs + 112, yy + 22, "=", 16, DIM)
        svg.add(f'<rect x="{xs + 132}" y="{yy}" width="34" height="34" rx="3" fill="{card_colour(role, cat)}"/>')
        svg.text(xs + 180, yy + 15, f"{role} role in a {cat} process", 12)
        svg.text(xs + 180, yy + 30, f"{ROLE[role]} + {CAT[cat]} → {card_colour(role, cat)}", 11, DIM)

    # -- lids and clipped towers
    y = next(rows)
    huge = [region("writable", 6 * GIB) for _ in range(16)]
    lt = scene([Tower(-4.5, 0, "graphics", sample_map(23, 12), "kwin_wayland"),
                Tower(4.5, 0, "devices", huge, "clipped")], REF)
    v = View(svg, 190, y + 222, 7.5)
    v.floor(-9, -4.5, 9, 4.5, 4.5)
    for tw in lt:
        draw_tower(v, tw, label=False)
    ct = lt[1]
    callout(svg, v.p(ct.x + ct.lid_width / 2, ct.top, ct.z), (330, y + 110),
            ["lid twice as tall:", "cards scaled to fit"])
    lid = Tower(0, 0, "graphics", [sized(sample_map(23, 12)[-4], 1.0, 0.5),
                                   sized(region("stack", 1), 1.0, 0.3)])
    v = View(svg, 640, y + 200, 40)
    for c in lid.cards:
        draw_card(v, 0, 0, lid.slot_of(c), c, "graphics", 0)
    lw = FOOTPRINT + LID_OVERHANG
    v.box((0, lid.height + LID_HEIGHT / 2, 0), (lw, LID_HEIGHT, lw), CAT["graphics"])
    callout(svg, v.p(lw / 2, lid.height + LID_HEIGHT * 0.5, 0), (800, y + 100),
            [f"lid {g(LID_HEIGHT)} tall, in the", "category colour"])
    callout(svg, v.p(lw / 2, lid.height + LID_HEIGHT, lw / 2), (800, y + 150),
            [f"{g(LID_OVERHANG / 2)} overhang each side", "of the top card"])
    y += 246 + 12

    end = legend_strip(svg, y, "In the legend: Processes and Memory",
                       [g for g in legend_groups() if g[1] in ("Processes", "Memory")], k=1.4)
    svg.h = end + 16
    return svg


def sheet_marks():
    svg = Svg(1000, 2000)
    header(svg, "Memory marks", [
        "Memory worth singling out carries a mark: a pattern in a fixed ink from outside the card "
        "colours' families, laid over the card's own colour so it reads from afar. A region carries "
        "at most one mark."])

    jit = marked(region("code", 48 * MIB), "write + exec")
    cage = marked(region("guard", 0), "address cage")
    old = marked(file_card(420 * KIB, 2600 * KIB, 640 * KIB, 130 * KIB), "deleted file")
    shm = marked(region("shared", 32 * MIB), "shared")
    shm2 = marked(region("shared", 8 * MIB), "shared")
    node = sample_map(29, 12, 32 * MIB, (512 * MIB,))
    node[3:3] = [cage, jit]
    sshd = sample_map(5, 10)
    sshd[4] = old
    pipe = sample_map(13, 16, 16 * MIB, (64 * MIB,))
    pipe[6:6] = [shm, shm2]
    towers = scene([Tower(*at(0, 0), "shell & dev", node, "node"),
                    Tower(*at(1, 0), "network", sshd, "sshd"),
                    Tower(*at(2, 0), "media", pipe, "pipewire")], REF)
    frame(svg, 16, 102, 968, 400, "Marks in the landscape",
          "From the default view a mark shows on a card's top, +x and +z faces.")
    v = View(svg, 340, 306, 12)
    draw_scene(v, towers, floor=(-4.8, -6.5, 24.0, 6.5))
    nd, sd, pw = towers
    callout(svg, card_point(v, nd, jit, along=0.3), (40, 380), ["write + exec: JIT code"])
    callout(svg, card_point(v, nd, cage, along=0.6), (40, 440), [f"address cage: a {size_text(RESERVATION_BYTES)}+", "guard reservation"])
    callout(svg, card_point(v, sd, old, along=0.5), (360, 470), ["deleted file: a library replaced", "on disk while sshd runs"])
    callout(svg, card_point(v, pw, shm, "x", along=0.5), (720, 300), ["shared: memory another", "process can map"])
    svg.para(720, 400, "Precedence, highest first: write + exec, deleted file, shared, address cage.",
             240, 12, DIM)

    rows = rows_layout(svg, 514, [
        ("write + exec",
         "A region both writable and executable: JIT code, or a security smell. Rising diagonal "
         "stripes in amber."),
        ("deleted file",
         "A real file deleted since it was mapped: an upgrade under a running process, or a hidden "
         "binary. memfds, System V and /dev/shm names, /dev/zero and /anon_hugepage carry none. "
         "Cross-hatch in red."),
        ("shared",
         "The shared role: a shared mapping, /dev/shm or System V memory. Dots in white."),
        ("address cage",
         f"A guard reservation of at least {size_text(RESERVATION_BYTES)}, such as a runtime's address-space cage. Guards hold "
         "no memory, so the card is drawn at the smallest volume. Upright stripes in pale blue."),
        ("Merged cards",
         f"A tower with more than {MAX_CARDS} cards merges neighbours evenly into {MAX_CARDS}. A merged card shows one "
         "stripe for every role and mark inside it, ordered by role and then mark."),
    ])
    examples = [
        (towers[0], jit, "code", "write + exec", "a JIT code region in node", "shell & dev"),
        (towers[1], old, "read-only", "deleted file", "libcrypto, replaced on disk", "network"),
        (towers[2], shm, "shared", "shared", "a shared buffer in pipewire", "media"),
        (towers[0], cage, "guard", "address cage", "a guard reservation in node", "shell & dev"),
    ]
    for t, card, role, mark, what, cat in examples:
        y = next(rows)
        t = Tower(0, 0, t.category, [Card([*c.stripes]) for c in t.cards], t.label)
        mine = next(c for c in t.cards if c.stripes == card.stripes)
        scene([t], REF)
        v = in_place(svg, y, t, 10, oy=200)
        callout(svg, card_point(v, t, mine, "x", along=0.3), (310, y + 150), what)
        pattern, ink = MARK[mark]
        big = Tower(0, 0, cat, [sized(Card([*card.stripes]), 1.0, 1.4)])
        v = View(svg, 610, y + 196, 42)
        draw_card(v, 0, 0, 0, big.cards[0], cat, 0)
        c = big.cards[0]
        callout(svg, card_point(v, big, c, "x", up=0.7, along=0.25), (790, y + 112),
                [PATTERN_NAMES[pattern], f"in {ink}"])
        callout(svg, card_point(v, big, c, "z", up=0.3, along=0.4), (790, y + 176),
                [f"on the {role} colour of a", f"{cat} process"])

    # -- merged
    y = next(rows)
    members = [file_card(64 * KIB, 900 * KIB, 300 * KIB, 40 * KIB), region("heap", 4 * MIB),
               marked(region("code", 2 * MIB), "write + exec"), region("writable", 8 * MIB),
               marked(region("shared", 4 * MIB), "shared")]
    order = {r: i for i, (r, _) in enumerate(ROLES)}
    mark_order = {None: 0, **{m: i + 1 for i, (m, _, _) in enumerate(MARKS)}}
    gathered = {}
    for c in members:
        for role, mark, n in c.stripes:
            gathered[(role, mark)] = gathered.get((role, mark), 0) + n
    stripes = sorted(((r, m, n) for (r, m), n in gathered.items()),
                     key=lambda s: (order[s[0]], mark_order[s[1]]))
    merged = Tower(0, 0, "apps", [sized(Card(stripes), 1.0, 2.2)])
    small = View(svg, 190, y + 196, 30)
    for i, c in enumerate(members):
        sized(c, 0.8, 0.42)
        draw_card(small, 0, 0, i * 0.42, c, "apps", 0)
    svg.text(190, y + 238, "five cards, in address order", 11, DIM, anchor="middle")
    svg.text(370, y + 160, "→", 28, DIM, anchor="middle")
    v = View(svg, 560, y + 214, 40)
    draw_card(v, 0, 0, 0, merged.cards[0], "apps", 0)
    c = merged.cards[0]
    total = c.bytes
    below = 0
    ys = iter([y + 226, y + 196, y + 166, y + 136, y + 106, y + 76])
    for role, mark, n in c.stripes:
        mid = (below + n / 2) / total
        below += n
        label = role + (f", marked {mark}" if mark else "")
        callout(svg, card_point(v, merged, c, "x", up=mid, along=0.3), (760, next(ys)), label)

    y += 246 + 12
    end = legend_strip(svg, y, "In the legend: Marked",
                       [g for g in legend_groups() if g[1] == "Marked"], k=1.6,
                       note=f"Each mark on a neutral ground ({MARK_GROUND}), since a mark can fall on any "
                            "role. The details panel totals each mark a process holds.")
    svg.h = end + 16
    return svg


def sheet_legend():
    svg = Svg(1000, 2300)
    header(svg, "The legend", [
        "A small translucent panel at the bottom left of the window names the categories, the strata, memory "
        "roles, marks, bus kinds, direction marks and terminals, in two columns: processes and the strata on "
        "the left, the rest on the right."])
    k = 1.6
    panel_h = legend_size(k)[1] + 80
    frame(svg, 16, 102, 968, panel_h, "The panel",
          f"Drawn here at {g(k)} times its size; in the window its swatches are {g(LEGEND_SWATCH)} points "
          f"and its text {g(LEGEND_FONT)} points.")
    w, h, places = legend_panel(svg, 250, 160, k)
    notes = {
        "Processes": (wrap(f"Processes: the {len(CATEGORIES)} categories, colouring towers, lids, labels, "
                           "hulls and buses", 190, 12), 175),
        "Memory": (wrap(f"Memory: the {len(ROLES)} region roles that colour card stripes", 190, 12), 300),
        "Marked": (wrap(f"Marked: the {len(MARKS)} patterns that single out memory, on a neutral ground",
                        190, 12), 430),
        "Buses": (wrap(f"Buses: the {len(KINDS)} relation kinds by pattern, then the two direction marks "
                       "and an inferred relation, which carries none", 190, 12), 560),
        "Terminals": (wrap("Terminals: each class's end-piece, then the landscape's connections off the host",
                           190, 12), 700),
        "Strata": (wrap(f"Strata: the {len(STRATUM_NAMES)} levels from sky to bedrock (ADR-308), dimmed where "
                        f"{NOT_COLLECTED}", 190, 12), 600),
    }
    for title, (rows, ty) in notes.items():
        cx, top, bottom = places[title]
        if title in ("Processes", "Strata"):
            callout(svg, (cx - 4, (top + bottom) / 2), (226, 330 if title == "Processes" else ty), rows,
                    anchor="end")
        else:
            callout(svg, (cx + 136 * k, (top + bottom) / 2), (740, ty), rows)

    groups = {g[1]: g[2] for g in legend_groups()}
    rows = rows_layout(svg, 102 + panel_h + 12, [
        ("Processes",
         "A process's category colours its tower's lid and label in full, and tints its cards."),
        ("Memory",
         "Each role's own colour. A card blends it halfway toward its process's category colour, so a "
         "stripe in the scene is a tinted version of its swatch."),
        ("Marked",
         "Each mark's pattern and ink, shown on a neutral ground since a mark can fall on any role."),
        ("Buses",
         "The kinds by their pattern, inked on a neutral ground; then the direction marks a single "
         "band carries, and an inferred relation's band, which carries none."),
        ("Terminals",
         "Each class's end-piece as the default view sees it; then how many connections leave the host, "
         "which have no shape yet: the details panel gives each process's."),
    ])
    y = next(rows)
    legend_grid(svg, 40, y + 76, groups["Processes"], 1.5, 3, 150)
    ts = scene([Tower(0, 0, "graphics", sample_map(23, 8), "kwin_wayland"),
                Tower(7.0, 0, "storage", sample_map(17, 6), "postgres"),
                Tower(14.0, 0, "security", sample_map(3, 5), "gpg-agent")], REF)
    v = View(svg, 600, y + 176, 9)
    v.floor(-4, -4, 18, 4, 4)
    for t in ts:
        draw_tower(v, t)

    y = next(rows)
    legend_grid(svg, 40, y + 76, groups["Memory"], 1.5, 2, 150)
    libc = file_card(160 * KIB, 1600 * KIB, 400 * KIB, 52 * KIB)
    one = Tower(0, 0, "network", [sized(libc, 1.0, 1.6)])
    v = View(svg, 640, y + 200, 46)
    draw_card(v, 0, 0, 0, libc, "network", 0)
    callout(svg, card_point(v, one, libc, "x", up=0.4, along=0.3), (800, y + 120),
            ["code, blended with", f"network: {card_colour('code', 'network')}"])
    callout(svg, card_point(v, one, libc, "z", up=0.04, along=0.5), (800, y + 200),
            ["read-only, blended:", card_colour("read-only", "network")])

    y = next(rows)
    legend_grid(svg, 40, y + 76, groups["Marked"], 1.5, 2, 180)
    for i, (mark, (pattern, ink)) in enumerate(MARK.items()):
        c = Card([("writable", mark, 1)])
        t = Tower(0, 0, "apps", [sized(c, 0.55, 0.9)])
        v = View(svg, 540 + i * 110, y + 196, 34)
        draw_card(v, 0, 0, 0, c, "apps", 0)
        svg.text(540 + i * 110, y + 236, mark, 11, DIM, anchor="middle")

    y = next(rows)
    legend_grid(svg, 40, y + 76, groups["Buses"], 1.5, 2, 200)
    v = View(svg, 520, y + 96, 56)
    r2 = math.sqrt(0.5)
    for i, (kind, (pattern, arrows)) in enumerate(KIND.items()):
        off = i * 0.95
        colour = bus_colour("apps")
        a = (off * r2, LIFT, off * r2)
        b = ((off + 3.6) * r2, LIFT, (off - 3.6) * r2)
        band(v, [a, b], colour, pattern, arrows=arrows, along0=1.2, stretch=(0, 99))
        p = v.p(*b)
        svg.text(p[0] + 12, p[1] + 4, kind, 11.5, TEXT)

    y = next(rows)
    legend_grid(svg, 40, y + 76, groups["Terminals"], 1.5, 2, 200)
    t = term_tower_at(0.0, 0.0)
    v = View(svg, 640, y + 172, 15)
    v.floor(-2.5, -2.5, 3.5, 4.5, 1.0)
    draw_tower(v, t, label=False)
    draw_terminals(v, t, [("listening", 1, ["unix"]), ("unpaired", 1, ["pipe"]), ("unplaced", 1, [None])],
                   labels=False)

    y += 246 + 12
    frame(svg, 16, y, 968, 290, "Where it sits",
          f"Anchored {g(LEGEND_MARGIN)} points from the window's bottom-left corner, over the scene. A click on the panel "
          "never selects anything behind it.")
    wx, wy, ww, wh = 300, y + 70, 400, 205
    svg.add(f'<rect x="{wx}" y="{wy}" width="{ww}" height="{wh}" rx="4" fill="{PAGE}" stroke="{PANEL_EDGE}"/>')
    sv = View(svg, wx + 230, wy + 70, 3.2)
    sv.floor(-4.8, -6.5, 24, 19.5)
    for t in landscape():
        draw_tower(sv, t, label=False)
    lk = 0.42
    _, ph = legend_size(lk)
    legend_panel(svg, wx + LEGEND_MARGIN * lk, wy + wh - LEGEND_MARGIN * lk - ph, lk)
    svg.h = y + 290 + 16
    return svg
