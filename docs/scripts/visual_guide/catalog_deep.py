"""ADR-305's family sheets below the ground: device nodes and the terminal relation, the
machine (cores, memory, kernel modules), storage and firmware."""

from .values import CAT, DIM, GRID, LIFT, ROLE, TEXT, TOP_LIGHT
from .colour import bus_colour, card_colour, lit
from .svg import View, callout
from .model import Tower, sample_map, scene
from .draw import band, draw_tower
from .kit import REF, card_point
from .solids import STEEL, hairline, octahedron, plate, pyramid, riser_spot, stratum_slab
from .family import family_sheet, note

BELOW = -14.0


def ground_over(v, x0, z0, x1, z1, alpha=0.7):
    """The ground, drawn over what lies below it, so the cut reads as a cut."""
    v.poly([(x0, 0, z0), (x1, 0, z0), (x1, 0, z1), (x0, 0, z1)], "#08151d", extra=f' fill-opacity="{alpha}"')
    v.floor(x0, z0, x1, z1, 2.4)


def spot_of(t):
    x, z = riser_spot(t.x, t.z)
    return (x, 0.0, z)


def holding(svg, v, spot, node, cat):
    """A holding: a hairline from the riser spot to the node; its access mode is in the inspector."""
    hairline(v, spot, node, CAT[cat])


# ------------------------------------------------------------ device nodes

def devices_overview(svg, y):
    v = View(svg, 470, y + 215, 7.0)
    stratum_slab(v, -16, 4, 22, 20, BELOW)
    nodes = {}
    for i, (cls, cat, names) in enumerate((("Gpu", "graphics", ["card1", "renderD128"]), ("Sound", "media", ["pcmC1D0p"]),
                                           ("Kvm", "services", ["kvm"]), ("Tun", "network", ["net/tun"]))):
        x0 = -14 + i * 9
        plate(v, x0, 8, x0 + 7, 15, BELOW, 0.2, lit(CAT[cat], 0.5), alpha=0.6)
        px, py = v.p(x0, BELOW, 15)
        svg.text(px - 4, py + 14, cls, 11, CAT[cat], anchor="end")
        for k, name in enumerate(names):
            node = (x0 + 2 + k * 3, BELOW + 0.2, 11.5)
            nodes[name] = (node[0], node[1] + 1.6, node[2])
            octahedron(v, node[0], node[1], node[2], 0.8, CAT[cat])
    ts = scene([Tower(-12, -6, "graphics", sample_map(3, 14), "kwin_wayland"),
                Tower(-3, -6, "graphics", sample_map(9, 6), "Xwayland"),
                Tower(6, -6, "media", sample_map(13, 8), "pipewire"),
                Tower(15, -6, "services", sample_map(21, 9), "qemu")], REF)
    links = [(0, "card1"), (0, "renderD128"), (1, "renderD128"), (2, "pcmC1D0p"), (3, "kvm"), (3, "net/tun")]
    ground_over(v, -16, -10, 22, 0.5, 0.0)
    for ti, name in links:
        t = ts[ti]
        holding(svg, v, spot_of(t), nodes[name], t.category)
    ground_over(v, -16, -10, 22, 0.5, 0.55)
    for t in ts:
        draw_tower(v, t)
    callout(svg, v.p(*nodes["card1"]), (40, y + 420), ["a GPU's nodes, one octahedron each,", "on its class's plate"])
    callout(svg, v.p(*nodes["kvm"]), (980, y + 400), ["qemu holds kvm and tun:", "the VM's two devices"])
    callout(svg, v.p(*spot_of(ts[2])), (980, y + 110), ["a holding: a hairline from the riser", "spot; its access mode in the inspector"])
    note(svg, 980, y + 190, ["/dev/null, consoles and ptys are never drawn.", "Class from /proc/devices; mode from fdinfo.",
                             "Major:minor and class only, never a path (ADR-202)."], 11)
    note(svg, 40, y + 456, ["Heights compressed: the machine's slab is 36 below the ground."], 11)


def deeper_row(svg, y):
    """Nodes whose hardware is drawn deeper: their holdings end at the disk or the TPM."""
    v = View(svg, 330, y + 120, 8)
    stratum_slab(v, -8, -3, 10, 5, -8)
    v.box((0, -7.7, 1), (9, 0.6, 5), bus_colour("storage"))
    stratum_slab(v, -8, -3, 10, 5, -15)
    v.box((7, -14.4, 1), (1.2, 1.2, 1.2), STEEL)
    plate(v, -6, -6, 8, -3.5, 0, 0.02, "#08151d", alpha=0.8)
    hairline(v, (-3, 0, -4.7), (0, -7.4, 1), CAT["storage"])
    hairline(v, (3, 0, -4.7), (7, -13.8, 1), CAT["security"])
    callout(svg, v.p(0, -7.4, 1), (640, y + 120), ["a process holding /dev/nvme0n1 (Block): its hairline",
                                                     "ends at the disk's slab; no octahedron of its own"])
    callout(svg, v.p(7, -13.8, 1), (640, y + 200), ["a process holding /dev/tpmrm0 (Tpm): its hairline",
                                                     "ends at the TPM's cube on bedrock"])
    svg.text(640, y + 270, "Heights compressed. Access mode, read or write, is shown in the holder's inspector.", 11, DIM)


def terminal_row(svg, y):
    v = View(svg, 300, y + 190, 14)
    v.floor(-4, -4, 14, 4, 2.4)
    ts = scene([Tower(0, 0, "apps", sample_map(5, 9), "konsole"), Tower(9.6, 0, "shell & dev", sample_map(11, 6), "claude")],
               REF)
    a, b = ts
    pts = [(a.x + a.half, a.port_y, 0), (a.x + a.half + 0.4, a.port_y, 0), (a.x + a.half + 0.4, LIFT, 0),
           (b.x - b.half - 0.4, LIFT, 0), (b.x - b.half - 0.4, b.port_y, 0), (b.x - b.half, b.port_y, 0)]
    band(v, pts, bus_colour("apps"), "vertical", arrows="two", rounded=False)
    for t in ts:
        draw_tower(v, t)
    callout(svg, v.p(4.8, LIFT, 0), (640, y + 90), ["a terminal bus: upright rungs (the shader pattern no",
                                                   "kind uses yet) and two-way marks"])
    callout(svg, v.p(a.x, a.port_y, a.z + a.half), (640, y + 160), ["konsole holds /dev/ptmx; its fdinfo reads tty-index 11"])
    callout(svg, v.p(b.x, b.port_y, b.z + b.half), (640, y + 200), ["claude and its shell hold /dev/pts/11 (st_rdev minor 11)"])
    note(svg, 640, y + 250, ["A gap: it needs a decision adding a Terminal kind to ADR-200's tray order.",
                             "Both reads are made already; no new privilege."], 11)


def icon_node(svg, x, y):
    svg.add(f'<polygon points="{x},{y - 7} {x + 6},{y} {x},{y + 7} {x - 6},{y}" fill="{CAT["graphics"]}"/>')


def icon_holding(svg, x, y):
    svg.add(f'<line x1="{x - 8}" y1="{y}" x2="{x + 8}" y2="{y}" stroke="{TEXT}"/>')


def icon_terminal(svg, x, y):
    c = bus_colour("apps")
    svg.add(f'<rect x="{x - 8}" y="{y - 3}" width="16" height="6" fill="{c}"/>' +
            "".join(f'<line x1="{x - 6 + 4 * k}" y1="{y - 3}" x2="{x - 6 + 4 * k}" y2="{y + 3}" stroke="#ddd"/>'
                    for k in range(4)))


def sheet_devices():
    return family_sheet(
        "ADR-305 family sheet: device nodes and terminals",
        "Device nodes that processes hold stand in the machine stratum, one octahedron each on its class's plate; each "
        "holder reaches its node by a hairline. Ptys become a relation on the ground once a decision adds the kind.",
        ("Holders and their nodes", "kwin and Xwayland to the GPU, pipewire to sound, qemu to kvm and tun.",
         devices_overview),
        [("Nodes drawn deeper", "A node whose hardware is already drawn has no octahedron.", deeper_row),
         ("The terminal relation (a gap)", "A pty master in the terminal emulator, its slave in the shell and agent.",
          terminal_row)],
        [("device node", icon_node), ("holding", icon_holding), ("terminal bus", icon_terminal)])


# ------------------------------------------------------------ the machine

# Shares of the reference host's /proc/meminfo on 2026-10-15, in GB of 127.3, drawn across
# a 9.6 card; "unaccounted" is MemTotal less every listed share.
MEMORY = [("writable", 22.2, "anonymous pages (AnonPages)"), ("read-only", 55.5, "page cache (Cached less Shmem)"),
          ("shared", 4.2, "Shmem"), ("kernel", 5.9, "kernel (Slab, KernelStack, PageTables)"),
          ("zswap", 18.5, "zswap pool (Zswap): compressed swap in RAM"), ("guard", 18.0, "free (MemFree)"),
          ("unaccounted", 3.0, "unaccounted: MemTotal less the shares, translucent")]
MEM_TOTAL = 127.3


def memory_card(v, x, z, depth=4.8, h=1.2, width=9.6):
    pos = x
    for role, gb, _ in MEMORY:
        w = width * gb / MEM_TOTAL
        if role == "unaccounted":
            v.box((pos + w / 2, h / 2, z), (w, h, depth), STEEL, alpha=0.2)
        else:
            v.box((pos + w / 2, h / 2, z), (w, h, depth), STEEL if role == "zswap" else ROLE[role])
        pos += w


def module_tower(v, x, z):
    y = 0.0
    for cat, w, h in (("storage", 1.6, 0.5), ("graphics", 2.6, 1.6), ("network", 1.4, 0.4), ("devices", 1.2, 0.3),
                      ("media", 1.5, 0.6), ("kernel core", 2.0, 0.8), ("security", 1.0, 0.25)):
        v.box((x, y + h / 2 - 0.05, z), (w, h - 0.1, w), card_colour("code", cat))
        y += h


def machine_overview(svg, y):
    v = View(svg, 470, y + 205, 7.0)
    stratum_slab(v, -18, 4, 24, 20, BELOW)
    plate(v, -16, 6, 0, 18, BELOW, 0.3, STEEL, alpha=0.7)
    busy = [0.2, 0.9, 0.5, 0.1, 0.7, 0.3, 0.95, 0.15]
    apex = {}
    for i in range(4):
        cx, cz = -12 + (i % 2) * 7, 9 + (i // 2) * 6
        plate(v, cx - 2.8, cz - 1.6, cx + 2.8, cz + 1.6, BELOW + 0.3, 0.2, lit(STEEL, 0.8))
        for k in range(2):
            b = busy[2 * i + k]
            px = cx - 1.4 + 2.8 * k
            pyramid(v, px, BELOW + 0.5, cz, 2.4, 2.4, lit(STEEL, 0.5 + 0.9 * b))
            apex[2 * i + k] = (px, BELOW + 2.9, cz)
    v.svg.begin_edges()
    memory_card(v_shift(v, 0, BELOW, 0), 3, 12)
    module_tower(v_shift(v, 0, BELOW, 0), 19, 12)
    v.svg.end_edges()
    ts = scene([Tower(-8, -6, "shell & dev", sample_map(11, 6), "claude"), Tower(4, -6, "apps", sample_map(7, 30), "firefox")],
               REF)
    ground_over(v, -18, -10, 24, 0.5, 0.0)
    hairline(v, spot_of(ts[0]), apex[1], CAT["shell & dev"])
    hairline(v, spot_of(ts[1]), apex[6], CAT["apps"])
    ground_over(v, -18, -10, 24, 0.5, 0.55)
    for t in ts:
        draw_tower(v, t)
    callout(svg, v.p(*apex[1]), (40, y + 420), ["a core line: the CPU a running process", "last ran on (stat field 39)"])
    callout(svg, v.p(-16, BELOW + 0.3, 12), (40, y + 340), ["a package; each core plate holds its", "SMT siblings (topology)"])
    callout(svg, v.p(8, BELOW + 1.2, 9.6), (980, y + 330), ["the memory card, striped by share", "(/proc/meminfo each tick)"])
    callout(svg, v.p(19, BELOW + 4, 12), (980, y + 210), ["kernel modules: a card each, by size,", "tinted by the category rules"])
    note(svg, 980, y + 110, ["A pyramid's brightness is its busy share", "from /proc/stat; nothing else moves here."], 12, TEXT)
    note(svg, 40, y + 456, ["Heights compressed: the machine's slab is 36 below the ground."], 11)


def v_shift(v, dx, dy, dz):
    """The same view with its origin moved, so a helper drawn at y = 0 lands at `dy`."""
    ox, oy = v.p(dx, dy, dz)
    return View(v.svg, ox, oy, v.s)


def cores_row(svg, y):
    for i, b in enumerate((0.1, 0.5, 0.9)):
        v = View(svg, 140 + i * 200, y + 200, 22)
        pyramid(v, 0, 0, 0, 2.4, 2.4, lit(STEEL, 0.5 + 0.9 * b))
        svg.text(140 + i * 200, y + 250, f"busy {int(b * 100)}%", 12, TEXT, anchor="middle")
    note(svg, 760, y + 110, ["A square pyramid, base 2.4 and height 2.4, apex up toward the",
                             "processes it runs (#42). Steel: a core has no category.",
                             "Threads of the selected process: one line per thread's core.",
                             "Affinity: allowed cores outlined at their base (Cpus_allowed_list)."], 12, TEXT)


def memory_row(svg, y):
    v = View(svg, 260, y + 190, 22)
    memory_card(v, -4.8, 0)
    pos = -4.8
    for k, (role, gb, label) in enumerate(MEMORY):
        w = 9.6 * gb / MEM_TOTAL
        callout(svg, v.p(pos + w / 2, 1.2, 0), (640, y + 62 + k * 30), f"{label}, {gb:g} GB")
        pos += w
    note(svg, 640, y + 282, ["The reference host's shares on 2026-10-15; the zswap pool and the remainder are drawn, not hidden."], 11)


def icon_core(svg, x, y):
    svg.add(f'<polygon points="{x - 6},{y + 5} {x + 6},{y + 5} {x},{y - 6}" fill="{STEEL}"/>')


def icon_memory(svg, x, y):
    pos = x - 8
    for role, gb, _ in MEMORY:
        w = 16 * gb / MEM_TOTAL
        fill = ROLE.get(role, STEEL)
        op = ' fill-opacity="0.25"' if role == "unaccounted" else ""
        svg.add(f'<rect x="{pos:.2f}" y="{y - 4}" width="{w:.2f}" height="8" fill="{fill}"{op}/>')
        pos += w


def icon_modules(svg, x, y):
    svg.add(f'<rect x="{x - 4}" y="{y - 7}" width="8" height="4" fill="{card_colour("code", "graphics")}"/>'
            f'<rect x="{x - 6}" y="{y - 2}" width="12" height="4" fill="{card_colour("code", "storage")}"/>'
            f'<rect x="{x - 3}" y="{y + 3}" width="6" height="4" fill="{card_colour("code", "network")}"/>')


def sheet_machine():
    return family_sheet(
        "ADR-305 family sheet: the machine",
        "Volatile state every process draws on: the cores as pyramids under the processes they run, physical memory as "
        "one striped card, and the loaded kernel modules as a tower of cards.",
        ("Cores, memory and modules under the ground", "Running processes draw a line to the core they last ran on.",
         machine_overview),
        [("Cores", "Brightness follows a measured busy share; nothing else moves.", cores_row),
         ("The memory card", "Each stripe's share from /proc/meminfo.", memory_row)],
        [("core", icon_core), ("memory card", icon_memory), ("kernel modules", icon_modules)])


# ------------------------------------------------------------ storage

DISK = bus_colour("storage")
FS = "#c9b27a"


def disk_stack(v, x, z, parts, holder=None, fs=None, used=0.6):
    """A disk slab with partition stripes, an optional holder on one partition and a filesystem."""
    w = sum(p for p, _ in parts)
    v.box((x + w / 2, 0.3, z), (w, 0.6, 6), DISK)
    pos = x
    for p, k in parts:
        v.box((pos + p / 2, 0.7, z), (p - 0.1, 0.2, 6), lit(DISK, k))
        pos += p
    top = 0.8
    if holder:
        a, b = holder
        v.box(((a + b) / 2, top + 0.3, z), (b - a, 0.6, 5.4), lit(DISK, 1.15))
        top += 0.6
    if fs:
        a, b = fs
        plate(v, a, z - 2.6, b, z + 2.6, top, 0.3, FS, alpha=0.3)
        v.box((a + (b - a) * used / 2, top + 0.15, z), ((b - a) * used, 0.3, 5.2), FS)
        return top + 0.3
    return top


def storage_overview(svg, y):
    v = View(svg, 470, y + 200, 7.5)
    stratum_slab(v, -18, 4, 22, 20, BELOW)
    va = v_shift(v, 0, BELOW, 0)
    va.svg.begin_edges()
    top = disk_stack(va, -16, 12, [(2.0, 1.2), (12.0, 0.9)], holder=(-13.8, -4.2), fs=(-13.4, -4.6), used=0.7)
    disk_stack(va, 2, 12, [(3.0, 1.25), (11.0, 0.95)], fs=(5.4, 12.6), used=0.4)
    va.svg.end_edges()
    ts = scene([Tower(-6, -6, "shell & dev", sample_map(11, 6), "claude")], REF)
    t = ts[0]
    ground_over(v, -18, -10, 22, 0.5, 0.0)
    hairline(v, spot_of(t), (-9, BELOW + top + 0.3, 12), CAT["shell & dev"])
    hairline(v, spot_of(t), (9, BELOW + 1.4, 12), CAT["shell & dev"])
    ground_over(v, -18, -10, 22, 0.5, 0.55)
    draw_tower(v, t)
    callout(svg, v.p(-9, BELOW + top + 0.3, 12), (40, y + 420), ["btrfs on LUKS on nvme0n1p2:", "used space solid, the rest clear"])
    callout(svg, v.p(3.5, BELOW + 0.8, 14), (980, y + 400), ["nvme1n1: swap (the lighter stripe): data on", "disk solid, zswapped slots as outline; ext4"])
    callout(svg, v.p(*spot_of(t)), (980, y + 110), ["the selected process's files: a hairline to", "each filesystem holding them"])
    note(svg, 980, y + 190, ["Also a hairline from each file-backed card", "to its filesystem (the region's device in maps)."], 11)
    note(svg, 40, y + 456, ["Heights compressed: the storage slab is 72 below the ground."], 11)


def stack_row(svg, y):
    v = View(svg, 300, y + 200, 15)
    v.svg.begin_edges()
    disk_stack(v, -6, 0, [(2.0, 1.2), (10.0, 0.9)], holder=(-3.8, 3.8), fs=(-3.4, 3.4), used=0.55)
    v.svg.end_edges()
    callout(svg, v.p(-6, 0.3, 3), (40, y + 260), ["a disk: footprint from capacity (γ = ⅓), 0.6 thick"])
    callout(svg, v.p(-5, 0.7, 3), (40, y + 90), ["partitions: stripes by size share"])
    callout(svg, v.p(3.8, 1.1, 0), (720, y + 110), ["a holder (device-mapper, LVM, LUKS, md):",
                                                    "a slab on what it is built from"])
    callout(svg, v.p(1.5, 1.6, -2.6), (720, y + 200), ["a filesystem plate; labels its mount points,", "up to three, and +N"])
    note(svg, 720, y + 260, ["/sys/block holders and slaves; mountinfo; statfs per mount."], 11)


def icon_disk(svg, x, y):
    svg.add(f'<rect x="{x - 8}" y="{y - 2}" width="16" height="5" fill="{DISK}"/>')


def icon_fs(svg, x, y):
    svg.add(f'<rect x="{x - 8}" y="{y - 3}" width="16" height="5" fill="{FS}" fill-opacity="0.3" stroke="{FS}"/>'
            f'<rect x="{x - 8}" y="{y - 3}" width="9" height="5" fill="{FS}"/>')


def sheet_storage():
    return family_sheet(
        "ADR-305 family sheet: storage",
        "Data at rest on block devices: disks as slabs, partitions as stripes, holders stacked on what they are built "
        "from, filesystems on top with their used space solid. Links reach here only for the selected process.",
        ("Disks, stacks and filesystems", "The selected process reaches the filesystems holding its files.",
         storage_overview),
        [("A stack, close", "Each layer stands on the one it is built from.", stack_row)],
        [("disk or partition", icon_disk), ("holder", icon_disk), ("filesystem", icon_fs)])


# ------------------------------------------------------------ firmware

def firmware_overview(svg, y):
    v = View(svg, 560, y + 320, 8.5)
    stratum_slab(v, -18, -4, 28, 4, 0)
    tablets = [(-14, "microcode", "cores", 0.3), (-6, "nvme fw", "nvme0n1", 0.3), (2, "VBIOS", "GPU", 0.3),
               (10, "system firmware", None, 0.3), (18, "EFI variables ×123", None, 0.6)]
    for x, fw, dev, h in tablets:
        plate(v, x - 2.4, -2.4, x + 2.4, 2.4, 0, h, STEEL)
        if dev:
            hairline(v, (x, h, 0), (x, 24, 0), GRID, 0.9, 1.0, dashed=True)
            px, py = v.p(x, 24, 0)
            svg.text(px, py - 6, f"{dev} above", 11, DIM, anchor="middle")
    v.box((24.5, 0.6, 0), (1.2, 1.2, 1.2), STEEL)
    for (x, h, fw), (tx, ty) in zip([(t[0], t[3], t[1]) for t in tablets] + [(24.5, 1.2, "TPM 2")],
                                    [(40, y + 400), (40, y + 440), (980, y + 300), (980, y + 350), (980, y + 400),
                                     (980, y + 450)]):
        callout(svg, v.p(x + (0 if x > 20 else 2.4), h, 2.4 if x < 20 else 0.6), (tx, ty), fw)
    note(svg, 980, y + 110, ["A device's firmware stands directly beneath", "the device, a column through the strata.",
                             "Read once at start; nothing here moves.", "Serial numbers need root and are not read."], 12, TEXT)
    note(svg, 40, y + 456, ["Heights compressed: storage stands 36 above bedrock, the machine 72."], 11)


def tablets_row(svg, y):
    for i, (n, k) in enumerate(((1, 1.0), (4, 1.5), (16, 2.0))):
        v = View(svg, 140 + i * 230, y + 170, 14)
        plate(v, -2 * k, -2 * k, 2 * k, 2 * k, 0, 0.3, STEEL)
        svg.text(140 + i * 230, y + 250, f"{n} variable{'s' if n > 1 else ''}", 11, DIM, anchor="middle")
    note(svg, 820, y + 110, ["A tablet, 0.3 thick, steel: inert data at the bottom.",
                             "EFI variables: its size steps with the count of",
                             "/sys/firmware/efi/efivars; contents are not read.",
                             "TPM: a cube 1.2 across (tpm_version_major)."], 12, TEXT)


def icon_tablet(svg, x, y):
    svg.add(f'<rect x="{x - 8}" y="{y}" width="16" height="3" fill="{STEEL}"/>')


def icon_tpm(svg, x, y):
    svg.add(f'<rect x="{x - 5}" y="{y - 5}" width="10" height="10" fill="{STEEL}"/>')


def sheet_firmware():
    return family_sheet(
        "ADR-305 family sheet: firmware",
        "Data that outlives the disks lies on bedrock: the system firmware's identity, the EFI variables (NVRAM), the "
        "TPM, and each device's firmware beneath the device.",
        ("Tablets on bedrock, beneath their devices", "Columns tie a device to its firmware.", firmware_overview),
        [("Tablets and counts", "Size steps with a count, as ADR-303's terminals do.", tablets_row)],
        [("firmware tablet", icon_tablet), ("TPM", icon_tpm)])
