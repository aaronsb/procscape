"""ADR-203's concept sheet: the storage objects the collector sends, a selected process's file
links (open regular files counted per filesystem) and mapped-file links, what travels for each
object and how often, and whose file links go out in each mode."""

from .values import CAT, DIM, FOOTPRINT, CARD_GAP, CARD_GAP_SHARE, GRID, TEXT
from .colour import lit
from .svg import View, callout, num
from .model import Tower, sample_map, scene
from .draw import draw_scene
from .kit import REF
from .solids import hairline, plate, stratum_slab
from .family import family_sheet, note
from .catalog_deep import BELOW, DISK, FS, disk_stack, ground_over, spot_of, v_shift

SELECTED = "shell & dev"


def card_world(t, card, up=0.5, along=0.5):
    """A world point on a card's +z face, as kit.card_point gives it on the sheet."""
    y = t.slot_of(card) + (card.h - min(CARD_GAP, card.h * CARD_GAP_SHARE)) * up
    h = card.m * FOOTPRINT / 2
    return (t.x - h + 2 * h * along, y, t.z + h)


def above_ground(a, b):
    """The part of the segment a-b at or above the floor, for drawing over the cut."""
    if b[1] >= 0:
        return a, b
    k = a[1] / (a[1] - b[1])
    return a, tuple(a[i] + (b[i] - a[i]) * k for i in range(3))


def count_label(svg, v, at, n):
    x, y = v.p(*at)
    svg.text(x + 8, y - 6, f"×{n}", 12, CAT[SELECTED], weight="bold")


def links_overview(svg, y):
    v = View(svg, 470, y + 210, 7.5)
    stratum_slab(v, -18, 4, 24, 20, BELOW)
    va = v_shift(v, 0, BELOW, 0)
    # A disk's I/O, from /proc/diskstats each tick: a glow at its base.
    plate(va, -18.2, 6.6, 0.2, 17.4, 0.01, 0.02, lit(DISK, 2.4), alpha=0.5)
    va.svg.begin_edges()
    top_a = disk_stack(va, -16, 12, [(2.0, 1.2), (12.0, 0.9)], holder=(-13.8, -2.2), fs=(-13.4, -2.6), used=0.7)
    top_b = disk_stack(va, 2, 12, [(3.0, 1.25), (11.0, 0.95)], fs=(5.4, 12.6), used=0.4)
    va.svg.end_edges()
    # A FUSE filesystem: sent marked FUSE, never measured, so a plate with no used core.
    plate(va, 17.5, 10, 22.5, 14, 0.0, 0.3, FS, alpha=0.12)
    va.poly([(17.5, 0.3, 10), (22.5, 0.3, 10), (22.5, 0.3, 14), (17.5, 0.3, 14)], "none", FS, 1.0,
            ' stroke-dasharray="4 3"')
    ts = scene([Tower(-6, -6, SELECTED, sample_map(11, 6), "claude"),
                Tower(8, -6, "media", sample_map(13, 8), "pipewire")], REF)
    t = ts[0]
    btrfs = (-8, BELOW + top_a, 12)
    ext4 = (9, BELOW + top_b, 12)
    fuse = (20, BELOW + 0.3, 12)
    cards = [c for c in t.cards if any(r == "code" for r, _, _ in c.stripes)][1:4]
    mapped = [(card_world(t, c, 0.5, 0.3 + 0.2 * i), (-11 + 1.6 * i, btrfs[1], 13.5)) for i, c in enumerate(cards)]
    ground_over(v, -18, -10, 24, 0.5, 0.0)
    colour = CAT[SELECTED]
    for target in (btrfs, ext4, fuse):
        hairline(v, spot_of(t), target, colour, 0.95)
    for a, b in mapped:
        hairline(v, a, b, colour, 0.95)
    ground_over(v, -18, -10, 24, 0.5, 0.55)
    draw_scene(v, ts, selected=t)
    for a, b in mapped:
        hairline(v, *above_ground(a, b), colour, 0.95)
    count_label(svg, v, btrfs, 14)
    count_label(svg, v, ext4, 2)
    count_label(svg, v, fuse, 1)
    callout(svg, v.p(*btrfs), (40, y + 380), ["btrfs on LUKS on nvme0n1p2, mounted at / and /home:",
                                               "one filesystem, one superblock; used share by statfs"])
    callout(svg, v.p(-9, BELOW, 17.2), (40, y + 440), ["nvme0n1's I/O: sectors read and written",
                                                       "from /proc/diskstats, each tick"])
    callout(svg, v.p(*ext4), (980, y + 420), ["ext4 on nvme1n1p2, swap on nvme1n1p1"])
    callout(svg, v.p(22.5, BELOW + 0.3, 12), (980, y + 460), ["fuse.sshfs: sent marked FUSE, never measured,",
                                                              "so no used share"])
    callout(svg, v.p(*spot_of(t)), (980, y + 112), ["file links: the selected process's open regular",
                                                    "files, counted per filesystem by each",
                                                    "descriptor's mount, every relations scan"])
    callout(svg, v.p(*mapped[0][0]), (980, y + 196), ["mapped-file links: each file-backed card to its",
                                                      "filesystem, by the region's device in maps"])
    callout(svg, v.p(*spot_of(ts[1])), (980, y + 268), ["not selected: its counts travel too, so a",
                                                   "filesystem's panel lists who holds files on it;",
                                                   "no lines are drawn"])
    note(svg, 980, y + 340, ["Files on mounts the collector cannot see (memfds,",
                             "other mount namespaces) count as elsewhere:",
                             "a number in the panel, no line."], 11)
    note(svg, 40, y + 484, ["Heights compressed: the storage slab is 72 below the ground. No path, inode or label "
                            "of a file travels."], 11)


WIRE = [
    ("Object", "Read from", "When", "Cost here", "Bytes"),
    ("Block device", "/sys/block: size, removable, rotational, slaves, dm/name, partitions",
     "start; when /proc/partitions changes", "150 µs; check 3 µs", "~22, +12 a partition"),
    ("Filesystem", "/proc/self/mountinfo, one per superblock; pseudo types not sent",
     "start; when poll says it changed", "79 µs; poll 0.1 µs", "~40 + mount points"),
    ("Usage", "statfs of local, memory and overlay only, mount id checked",
     "each scan", "7 µs for 20", "~15"),
    ("Swap area", "/proc/swaps; on its partition or its file's filesystem",
     "each scan", "1 µs", "~16"),
    ("Disk I/O", "/proc/diskstats: sectors read, written, ms busy",
     "each tick", "10 µs", "~20 a moving disk"),
    ("File links", "the scan's own statx, with STATX_MNT_ID added",
     "each scan, every process", "none measured", "~5 a link"),
]
COLUMNS = (40, 170, 650, 920, 1110)


def wire_row(svg, y):
    for i, row in enumerate(WIRE):
        yy = y + 78 + i * 26
        head = i == 0
        for x, cell in zip(COLUMNS, row):
            svg.text(x, yy, cell, 12, DIM if head else TEXT, weight="bold" if head or x == COLUMNS[0] else "normal")
        if head:
            svg.add(f'<line x1="40" y1="{num(yy + 8, 1)}" x2="1400" y2="{num(yy + 8, 1)}" stroke="{GRID}"/>')
    note(svg, 40, y + 270, ["Measured unprivileged on the reference desktop: 4 NVMe disks, 58 mounts on 28 data "
                            "filesystems, 268 readable processes holding 4,956 regular files.",
                            "A snapshot gains about 4 KB; a tick's delta at most about 100 bytes."], 11)


MODES = [
    ("Unprivileged", True, False, "other users' descriptors are unreadable"),
    ("Privileged", True, True, "every user's, by default"),
    ("Privileged, --conceal", True, False, "only the user's own (ADR-401's test)"),
]


def mini(svg, x, y, colour, linked, own):
    """A tower glyph over a filesystem plate, joined when its counts are sent."""
    svg.add(f'<rect x="{x}" y="{y}" width="16" height="34" fill="{colour}"/>')
    svg.text(x + 8, y + 50, "yours" if own else "another user's", 11, DIM, anchor="middle")
    py = y + 92
    svg.add(f'<rect x="{x - 22}" y="{py}" width="60" height="7" fill="{FS}" fill-opacity="0.6"/>')
    if linked:
        svg.add(f'<line x1="{x + 8}" y1="{y + 58}" x2="{x + 8}" y2="{py}" stroke="{colour}" stroke-width="1.4"/>')
    else:
        svg.text(x + 8, y + 80, "not sent", 11, DIM, anchor="middle")


def exposure_row(svg, y):
    for i, (title, own, other, why) in enumerate(MODES):
        x = 60 + i * 300
        svg.text(x, y + 78, title, 13, TEXT, weight="bold")
        mini(svg, x + 30, y + 96, CAT[SELECTED], own, True)
        mini(svg, x + 170, y + 96, lit(CAT["services"], 0.8), other, False)
        svg.text(x, y + 236, why, 11, DIM)
    note(svg, 980, y + 96, ["File counts follow ADR-202's rule: a run", "sees what its privilege sees, and",
                            "--conceal narrows it to the user's own.", "",
                            "Disks, filesystems, mount points, swap", "and disk I/O go out in every mode:",
                            "every local user can read them."], 12, TEXT)


def icon_link(svg, x, y):
    svg.add(f'<rect x="{x - 8}" y="{y - 6}" width="4" height="4" fill="{CAT[SELECTED]}"/>'
            f'<line x1="{x - 6}" y1="{y - 4}" x2="{x + 8}" y2="{y + 4}" stroke="{CAT[SELECTED]}" stroke-width="1.3"/>')


def icon_mapped(svg, x, y):
    svg.add(f'<rect x="{x - 8}" y="{y - 8}" width="7" height="5" fill="{CAT[SELECTED]}"/>'
            f'<line x1="{x - 4}" y1="{y - 3}" x2="{x + 8}" y2="{y + 4}" stroke="{CAT[SELECTED]}" stroke-width="1.3"/>')


def icon_unmeasured(svg, x, y):
    svg.add(f'<rect x="{x - 8}" y="{y - 3}" width="16" height="5" fill="{FS}" fill-opacity="0.12" stroke="{FS}" '
            f'stroke-dasharray="3 2"/>')


def icon_io(svg, x, y):
    svg.add(f'<rect x="{x - 10}" y="{y - 1}" width="20" height="5" fill="{lit(DISK, 2.4)}" fill-opacity="0.5"/>'
            f'<rect x="{x - 8}" y="{y - 4}" width="16" height="4" fill="{DISK}"/>')


def sheet_file_links():
    return family_sheet(
        "ADR-203 concept sheet: storage objects and file links",
        "What the collector sends of data at rest: block devices, their stacks, filesystems with measured usage, swap "
        "and each disk's I/O; and, for every process, its open regular files counted per filesystem. The viewer draws "
        "a process's links for the selected one only.",
        ("The selected process's file links and mapped-file links",
         "Counts by the descriptor's mount; mapped files by the region's device, already sent.", links_overview),
        [("What travels, and how often", "Each object's source, cadence, measured cost and size on the wire.",
          wire_row),
         ("Whose file links go out", "The storage objects themselves go out in every mode.", exposure_row)],
        [("file link, with its count", icon_link), ("mapped-file link", icon_mapped),
         ("filesystem not measured", icon_unmeasured), ("disk I/O", icon_io)],
        overview_h=500)
