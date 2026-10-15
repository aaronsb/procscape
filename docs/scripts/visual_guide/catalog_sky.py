"""ADR-305's family sheets above and on the ground: the sky (beams, endpoints, clouds), the
host's networks (gates, links, uplinks) and groups of processes (daises)."""

from .values import CAT, DIM, GRID, LIFT, TEXT, TOP_LIGHT, Z_LIGHT
from .colour import bus_colour, lit
from .svg import View, callout, num
from .model import Tower, sample_map, scene, trunk_width
from .draw import band, draw_tower
from .kit import REF
from .adr_sheets import portal
from .solids import STEEL, ball, cloud, cup, frame as square_frame, hairline, plate, vertex
from .family import family_sheet, note

BEAM_COLOURS = ["shell & dev", "apps", "network"]


def beam_from(v, x, z, y0, y1, category, lanes):
    band(v, [(x, y0, z), (x, y1, z)], bus_colour(category), "dots", trunk_width(lanes), lanes=lanes, rounded=False)
    square_frame(v, x, y1, z, 1.2, 0.25, STEEL)


def sky_overview(svg, y):
    v = View(svg, 520, y + 250, 7.2)
    hz, dk = -16.0, 0.0
    v.polyline([(-26, hz, -16), (22, hz, -16), (22, hz, 18), (-26, hz, 18), (-26, hz, -16)], lit(GRID, 1.6), 1.0,
               ' stroke-dasharray="5 4"')
    big = (-24.0, -14.4)
    a_cells = [(0, 0), (1, 0), (2, 0), (1, 1), (2, 1), (3, 1), (2, 2)]
    b_cells = [(0, 0), (1, 0)]
    b_org, c_org = (4.8, -14.4), (14.4, -4.8)
    beams = [(-8.0, 6.0, "shell & dev", 4), (2.0, 10.0, "apps", 2), (10.0, 4.0, "network", 1)]
    for bx, bz, cat, n in beams:
        beam_from(v, bx, bz, hz - 6, hz, cat, n)
    cloud(v, a_cells, dk, origin=big)
    cloud(v, b_cells, dk, origin=b_org)
    cloud(v, [(0, 0)], dk, origin=c_org)
    a_ends = [vertex(c, a, b, big) for c, a, b in (((0, 0), 2, 2), ((1, 0), 1, 1), ((1, 0), 3, 2), ((2, 0), 2, 3),
                                                     ((1, 1), 2, 1), ((2, 1), 1, 3), ((3, 1), 2, 2), ((2, 2), 3, 1))]
    b_ends = [vertex((0, 0), 2, 2, b_org), vertex((1, 0), 1, 3, b_org)]
    c_end = vertex((0, 0), 2, 2, c_org)
    links = [(0, a_ends[:4]), (1, a_ends[4:7] + [b_ends[1]]), (2, [c_end, a_ends[7]])]
    for k, ends in links:
        bx, bz, cat, _ = beams[k]
        for ex, ez in ends:
            hairline(v, (bx, hz + 0.3, bz), (ex, dk, ez), CAT[cat])
    for ex, ez in a_ends + [c_end]:
        ball(v, ex, dk, ez, 0.4, STEEL)
    cup(v, b_ends[0][0], dk, b_ends[0][1], 1.1, STEEL)
    ball(v, b_ends[1][0], dk, b_ends[1][1], 0.4, STEEL)
    for org, text in ((big, "port 443"), (b_org, "port 22"), (c_org, "ports 49152 and up")):
        px, py = v.p(org[0], dk, org[1])
        svg.text(px, py - 8, text, 11, TEXT, anchor="middle")
    callout(svg, v.p(*a_ends[3][:1], 0.4, a_ends[3][1]), (980, y + 110),
            ["a cloud: one remote port; each square one", "address block in use (/24 or /48)"])
    callout(svg, v.p(b_ends[0][0], 0.6, b_ends[0][1]), (980, y + 180),
            ["a client endpoint (a cup) sits in its own", "port's cloud: here, clients of tcp/22"])
    callout(svg, v.p(*beams[0][:1], hz, beams[0][1]), (980, y + 250),
            ["a beam's collar at the horizon; one hairline", "per endpoint fans up from it"])
    callout(svg, v.p(c_org[0] + 4.8, dk, c_org[1] + 4.8), (980, y + 320),
            ["clouds lie still on the deck, one empty", "grid cell apart, in key order"])
    note(svg, 40, y + 440, ["Heights compressed: the deck is 36 above the horizon. Labels name only what the kernel "
                            "reports: protocol, address, port."], 11)


def growth_row(svg, y):
    stages = [([(0, 0)], (), "a block appears: one square"),
              ([(0, 0), (1, 0)], (), "a second block: the first free cell, +x first"),
              ([(0, 0), (1, 0), (1, 1)], (), "a third: +x is taken, so +z, outward from the oldest"),
              ([(0, 0), (1, 1)], ((1, 0),), "the second block idle 60 s; its square would split the cloud, so it stays an outline until R")]
    for i, (cells, empty, cap) in enumerate(stages):
        v = View(svg, 150 + i * 340, y + 150, 9)
        cloud(v, cells, 0, empty=empty, origin=(-4.8, -4.8))
        svg.text(70 + i * 340, y + 250, f"t{i}", 13, weight="bold")
        for k, line in enumerate(_wrap(cap, 34)):
            svg.text(100 + i * 340, y + 250 + k * 16, line, 11, DIM)


def _wrap(s, n):
    out, line = [], ""
    for w in s.split():
        if len(line) + len(w) + 1 > n and line:
            out.append(line)
            line = w
        else:
            line = (line + " " + w).strip()
    return out + [line]


def endpoint_row(svg, y):
    for i, (n, k) in enumerate(((1, 1.0), (4, 1.5), (16, 2.0))):
        v = View(svg, 120 + i * 120, y + 190, 30)
        ball(v, 0, 0, 0, 0.3 * k, STEEL)
        svg.text(120 + i * 120, y + 230, f"{n} connection{'s' if n > 1 else ''}", 11, DIM, anchor="middle")
    v = View(svg, 560, y + 190, 30)
    cup(v, 0, 0, 0, 1.4, STEEL)
    note(svg, 40, y + 90, ["A service endpoint (a ball, UML's offered interface): its size steps with its connections, "
                           "1 + 0.25 × ⌊log₂ n⌋ up to 2."], 12, TEXT)
    callout(svg, (560, y + 175), (650, y + 160), ["a client endpoint (a cup, UML's required interface):",
                                                    "an address connected to a listening port here"])
    note(svg, 650, y + 230, ["Labels within 45 of the camera: tcp 203.0.113.7:443, client 198.51.100.20 → tcp/22.",
                             "An endpoint holds 5 s after its last connection ends."], 11)


def icon_beam(svg, x, y):
    svg.add(f'<rect x="{x - 2}" y="{y - 8}" width="4" height="12" fill="{bus_colour("apps")}"/>'
            f'<rect x="{x - 5}" y="{y - 10}" width="10" height="3" fill="{STEEL}"/>')


def icon_ball(svg, x, y):
    svg.add(f'<circle cx="{x}" cy="{y - 2}" r="5" fill="{STEEL}"/>')


def icon_cup(svg, x, y):
    svg.add(f'<polygon points="{x - 6},{y - 7} {x + 6},{y - 7} {x + 3},{y + 3} {x - 3},{y + 3}" fill="{STEEL}"/>')


def icon_cloud(svg, x, y):
    svg.add(f'<path d="M{x - 7},{y + 4} v-5 h5 v-5 h5 v5 h4 v5 z" fill="{STEEL}" fill-opacity="0.25" stroke="{STEEL}"/>')


def sheet_sky():
    return family_sheet(
        "ADR-305 family sheet: the sky",
        "Each process's off-host connections rise as one beam to the horizon and fan out to endpoint objects, one per "
        "remote address and port, which sit on the vertices of still clouds made of floor-grid squares.",
        ("Clouds of different sizes, beams arriving at vertices", "Three processes, three clouds keyed by remote port.",
         sky_overview),
        [("How a cloud grows and keeps its shape", "Deterministic from the scans; squares leave slowly.", growth_row),
         ("Service and client endpoints", "One per remote address and port; clients by address.", endpoint_row)],
        [("beam and collar", icon_beam), ("service endpoint", icon_ball), ("client endpoint", icon_cup),
         ("cloud", icon_cloud)])


# ------------------------------------------------------------ networks on this host

def gate(v, x, z, label, up=True):
    v.svg.begin_edges()
    if up:
        portal(v, x, z, 6.0, 8.0, 0.6)
    else:
        for centre, size in (((x + 0.3, 4.0, z - 2.7), (0.6, 8.0, 0.6)), ((x + 0.3, 7.7, z), (0.6, 0.6, 6.0)),
                             ((x + 0.3, 4.0, z + 2.7), (0.6, 8.0, 0.6))):
            v.box(centre, size, STEEL, alpha=0.25)
    v.svg.end_edges()
    px, py = v.p(x + 0.6, 8.0, z + 3.0)
    v.svg.text(px + 6, py, label, 11, TEXT if up else DIM)


def networks_overview(svg, y):
    v = View(svg, 440, y + 255, 7.2)
    v.floor(-14, -8, 14, 14, 2.4)
    plate(v, -13, -6.6, -1.4, 4, 0, 0.05, STEEL, alpha=0.3)
    plate(v, -13, 6, -5.6, 12.6, 0, 0.05, STEEL, alpha=0.3)
    ts = scene([Tower(-10.4, -1.4, "services", sample_map(5, 4), "nginx"), Tower(-4.2, -1.4, "services", sample_map(7, 5), "postgres"),
                Tower(-9.4, 9.3, "services", sample_map(9, 8), "qemu")], REF)
    gx = 24.0
    band(v, [(-1.4, LIFT, 2.2), (gx + 0.6, LIFT, 2.2)], bus_colour("network"), "dots", rounded=False)
    band(v, [(-5.6, LIFT, 9.3), (4.8, LIFT, 9.3), (4.8, LIFT, 12.4), (gx + 0.6, LIFT, 12.4)], bus_colour("network"),
         "dots", rounded=False)
    for t in ts:
        draw_tower(v, t)
    gate(v, gx, 2.2, "docker0")
    gate(v, gx, 12.4, "virbr0")
    gate(v, gx, -8.0, "br-caeffa… (down)", up=False)
    hz = 26.0
    square_frame(v, gx + 0.3, hz, 2.2, 4.8, 0.3, lit(STEEL, 1.25))
    square_frame(v, gx + 0.3, hz, 12.4, 4.8, 0.3, lit(STEEL, 0.45))
    for z, text in ((2.2, "enp9s0 up"), (12.4, "wlp10s0 down")):
        px, py = v.p(gx + 2.7, hz, z + 2.4)
        svg.text(px + 6, py + 4, text, 11, TEXT)
    callout(svg, v.p(-8, 0.1, -6), (40, y + 90), ["a container's dais, linked to its", "bridge's gate by a network bus"])
    callout(svg, v.p(-9.4, 0.1, 12), (40, y + 400), ["a VM: the qemu tower's tun", "descriptor names its tap (iff:)"])
    callout(svg, v.p(gx + 0.3, 4, -8.0), (980, y + 330), ["a bridge that is down:", "the gate translucent"])
    callout(svg, v.p(gx + 2.7, hz, 2.2), (980, y + 110), ["uplinks: physical interfaces at the", "horizon, above the gates' row"])
    callout(svg, v.p(gx + 0.3, 7.5, -0.6), (980, y + 220), ["gates: one per bridge, one cell", "beyond the floor's +x edge"])
    note(svg, 40, y + 450, ["Heights compressed: the horizon is 38 above the ground's tallest tower. Loopback is "
                            "drawn as nothing of its own; local buses are its traffic."], 11)


def gate_row(svg, y):
    v = View(svg, 300, y + 230, 13)
    v.floor(-6, -4, 4, 6, 2.4)
    band(v, [(-6, LIFT, 0.4), (0.6, LIFT, 0.4)], bus_colour("network"), "dots", rounded=False)
    gate(v, 0, 0.4, "docker0 172.17.0.0/16 (name and subnet)")
    callout(svg, v.p(0.3, 4, -2.6), (560, y + 100), ["ADR-303's portal: posts 0.6, lintel, 6 wide, 8 tall,",
                                                     "steel; its byte rates in the inspector (/proc/net/dev)"])
    callout(svg, v.p(-3, LIFT, 0.4), (560, y + 200), ["a container link: subnet of its namespace's route",
                                                      "table against the bridge's; a candidate when shared"])


def uplink_row(svg, y):
    v = View(svg, 300, y + 170, 16)
    square_frame(v, 0, 0, 0, 4.8, 0.3, lit(STEEL, 1.25))
    callout(svg, v.p(2.4, 0.3, 0), (560, y + 100), ["an uplink: a frame 4.8 across in the horizon's plane,",
                                                    "its edge brighter with measured bytes per second"])
    note(svg, 560, y + 170, ["/sys/class/net (an interface with a device link), /proc/net/dev each tick:",
                             "the only light in the sky, from a counter the kernel keeps."], 11)


def icon_gate(svg, x, y):
    svg.add(f'<path d="M{x - 5},{y + 5} V{y - 6} H{x + 5} V{y + 5}" fill="none" stroke="{STEEL}" stroke-width="2"/>')


def icon_uplink(svg, x, y):
    svg.add(f'<rect x="{x - 6}" y="{y - 6}" width="12" height="12" fill="none" stroke="{STEEL}" stroke-width="2"/>')


def icon_link(svg, x, y):
    svg.add(f'<line x1="{x - 8}" y1="{y}" x2="{x + 8}" y2="{y}" stroke="{bus_colour("network")}" stroke-width="4"/>'
            f'<circle cx="{x - 3}" cy="{y}" r="1" fill="#fff"/><circle cx="{x + 3}" cy="{y}" r="1" fill="#fff"/>')


def sheet_networks():
    return family_sheet(
        "ADR-305 family sheet: networks on this host",
        "Networks that join namespaces on this host stand as gates at the ground's +x edge; physical interfaces stand "
        "above them at the horizon. Nothing local rises to the sky.",
        ("Gates at the edge, uplinks above them", "A container and a VM linked to their bridges.", networks_overview),
        [("A gate, close", "One per bridge: docker, podman, a libvirt network.", gate_row),
         ("An uplink", "A physical interface, the host's way out.", uplink_row)],
        [("local gate", icon_gate), ("uplink", icon_uplink), ("container or VM link", icon_link)])


# ------------------------------------------------------------ groups

def dais(v, x0, z0, x1, z1, double=False):
    plate(v, x0, z0, x1, z1, 0, 0.05, STEEL, alpha=0.3)
    edge = lit(STEEL, 0.9)
    v.polyline([(x0, 0.06, z0), (x1, 0.06, z0), (x1, 0.06, z1), (x0, 0.06, z1), (x0, 0.06, z0)], edge, 1.2)
    if double:
        k = 0.3
        v.polyline([(x0 + k, 0.06, z0 + k), (x1 - k, 0.06, z0 + k), (x1 - k, 0.06, z1 - k), (x0 + k, 0.06, z1 - k),
                    (x0 + k, 0.06, z0 + k)], edge, 1.0)


def groups_overview(svg, y):
    v = View(svg, 460, y + 280, 7.5)
    v.floor(-20, -10, 24, 16, 4.8)
    dais(v, -19.2, -7.2, 1.2, 4.8)
    dais(v, 4.8, -7.2, 14.4, 4.8, double=True)
    dais(v, -9.6, 8.4, 0.0, 15.6, double=True)
    ts = scene([Tower(-14.4, -1.2, "media", sample_map(13, 6), "pipewire"),
                Tower(-4.8, -1.2, "media", sample_map(3, 5), "wireplumber"),
                Tower(9.6, -1.2, "services", sample_map(5, 4), "nginx"),
                Tower(-4.8, 12.0, "services", sample_map(9, 8), "qemu"),
                Tower(19.2, -1.2, "services", sample_map(17, 3), "cron")], REF)
    for t in ts:
        draw_tower(v, t)
    callout(svg, v.p(-19.2, 0.1, 0), (40, y + 110), ["a unit's dais: pipewire.service,", "two members in one cluster"])
    callout(svg, v.p(14.4, 0.1, -4), (980, y + 110), ["a container: a second rim; its runtime", "and id from docker-<id>.scope"])
    callout(svg, v.p(-9.6, 0.1, 13), (40, y + 380), ["a VM: the qemu tower on its", "machine-qemu… scope's dais"])
    callout(svg, v.p(19.2, 1, -1.2), (980, y + 220), ["one member (cron.service):", "no dais, the unit in its inspector"])
    note(svg, 40, y + 440, ["Towers stand through a dais unmoved; a dais is 0.05 tall, snapped to the grid, fill 0.06 "
                            "(ADR-306's hull fill). Users have no form: the legend filters by user."], 11)


def dais_row(svg, y):
    v = View(svg, 340, y + 200, 22)
    dais(v, -3, -3, 3, 3)
    t = scene([Tower(-1.2, -1.2, "media", sample_map(13, 3))], REF)[0]
    draw_tower(v, t, label=False)
    callout(svg, v.p(3, 0.05, 1), (640, y + 110), ["0.05 tall, padded 1.2 beyond its", "members' cells, rim at 0.45"])
    callout(svg, v.p(-3, 0.05, 2), (40, y + 250), ["backed by /proc/PID/cgroup, read", "once at a process's first scan"])
    v2 = View(svg, 1060, y + 200, 22)
    dais(v2, -3, -3, 3, 3, double=True)
    callout(svg, v2.p(2.7, 0.05, 0), (1180, y + 260), ["container: pid and mount", "namespaces not PID 1's"])


def icon_dais(svg, x, y, double=False):
    svg.add(f'<rect x="{x - 7}" y="{y - 5}" width="14" height="10" fill="{STEEL}" fill-opacity="0.2" stroke="{STEEL}"/>')
    if double:
        svg.add(f'<rect x="{x - 5}" y="{y - 3}" width="10" height="6" fill="none" stroke="{STEEL}"/>')


def sheet_groups():
    return family_sheet(
        "ADR-305 family sheet: groups of processes",
        "Processes that share a cgroup (a systemd unit or scope, a container, a VM, a login session) stand on one dais, "
        "a thin plate on the floor grid that leaves every tower where the layout put it.",
        ("Daises under units, a container and a VM", "Only a cluster of two or more members gets a dais.", groups_overview),
        [("A dais, close", "A unit's single rim beside a container's double one.", dais_row)],
        [("unit or scope", lambda s, x, y: icon_dais(s, x, y)), ("container or VM", lambda s, x, y: icon_dais(s, x, y, True))])
