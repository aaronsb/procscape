---
contract: adr/v1
kind: decision
verb: change
capability: layout
amends:
  - ADR-303#decision
basis:
  - operator: aaronsb
    level: guided
    said: "let's look at the other object types too - and bring them into our project for realization. I think we have a comprehensive visual language that we can pivot on at this point"
    via: written session message, 2026-10-15
  - operator: aaronsb
    level: guided
    said: "geometric shapes, colors, semantics, groupings - these are all helpful to see the landscape."
    via: written session message, 2026-10-15
  - operator: aaronsb
    level: guided
    said: "one of the things I'm pretty interested in is having an up/down reference (hence, 'procscape' )"
    via: written session message, 2026-10-15
  - operator: aaronsb
    level: guided
    said: "up and down is likely local to objects and more global to flow. we can think of farthest down as data at rest - in storage, or nvram, or bios for example. up moves all the way to network endpoints and off the system. the middle ground is more dynamic - compute for example. this isn't a full list and we should likely reason this out more considering the entire landscape of a system"
    via: written session answer, 2026-10-15, to the agent's question of what up and down should mean
  - operator: aaronsb
    level: directed
    said: "I like rise to the sky. but keeping edge gateway for local device network items is a valuable convention to. a container network ( docker /podman) or kvm infrastructure (hosts, networks) need representation that doesn't ascend to the sky"
    via: "multiple-choice prompt, 2026-10-15, question: If off-host connections can rise to the sky, should ADR-303's edge gateway change? (option text agent-written)"
  - operator: aaronsb
    level: guided
    said: "we're not trying to replicate the visual language from that movie - just be inspired"
    via: written session message, 2026-10-15, about a still frame the operator showed as loose inspiration for strata, a beam rising to the sky and raised platforms; the frame is kept out of the repository
  - operator: aaronsb
    level: guided
    said: "we already have a floor grid. no need to re-write everything right now."
    via: written session message, 2026-10-15
  - operator: aaronsb
    level: directed
    said: "like I said, inspiration. but not untruthful and vibey. real and honest about memory pages and connections etc"
    via: written session message, 2026-10-15
  - operator: aaronsb
    level: guided
    said: "the reminder here is not to do anything extraordinary for collection than we already have tools for. we have to be realistic about time to generate data"
    via: written session message, 2026-10-15
  - operator: aaronsb
    level: guided
    said: "the concept of a process inside our system making a remote endpoint call to network could be an instance of claude code (you) sending and recieving data on busses - network endpoints back for inference, through the process stack of konsole, into the terminal, brief access to dbus or screen through kwin or whatever"
    via: written session message, 2026-10-15; an excerpt from the middle of a longer message on the landscape's purpose
  - operator: aaronsb
    level: directed
    said: "we don't know where beams go. they just go off to network endpoints. that's what we know"
    via: written session answer, 2026-10-15, to whether an off-host beam should name what it reaches
  - operator: aaronsb
    level: guided
    said: "we already have the network endpoints known (the reference architecture)"
    via: written session message, 2026-10-15
  - operator: aaronsb
    level: directed
    said: "endpoints as objects, groupd by use or activity, maybe. we could have 'clouds' basically, like the tron landscape, regions up high where network nodes attach for their remote ip:port"
    via: written session answer, 2026-10-15, to what an off-host beam should end at
  - operator: aaronsb
    level: directed
    said: "I'd like to rough in the object families and get them sorted. my general goal is to have enough visual vertical space to get things in without feeling crowded. this might mean spreading out instead of our more cubiod grouping shape as we bring more components in. I'm ok with your choices on shapes - I prefer geometric shapes for known things. For endpoints that go outside our environment and other network endpoints, the local gates like we described for local items and the 'tron clouds' (not drifting, but just up there) somehow with a shape that is influenced by active networks. think tetrominoe inspired geometry - reflecting the same grid alignment as our floor. doesn't have to specifically be tetris, could have more 'squares' - and network endpoints touch vertex intersections in them. so, routing of connections, objects, and hopefully, the memory page inspector previously discussed ( a ui element with callout hairlines to the geometry at hand ) this 'ui panel that has callout and follows an element in the scene for information relationship' is a convention I'd like to use consistently when inspecting objects"
    via: written session message, 2026-10-15
  - evidence: ADR-100
  - evidence: ADR-306
  - evidence: "Reading of the viewer on main at 9df62ca: the ground floor is one Plane3d with a StandardMaterial and default back-face culling, with the grid as unlit lines just above it (scene.rs), so from below the floor's plane is not drawn and its grid is; the orbit's pitch stays between 0.05 and 1.5 above the floor (camera.rs), while fly mode moves freely up and down (SPEC §15); upper floors of a block stand on 0.3-thick translucent slabs (slabs.rs); FLOOR_HEIGHT is 18 (procscape-layout)"
  - evidence: "Live checks on Linux 7.2 as an unprivileged user, 2026-10-15: /sys/class/dmi/id gives the firmware vendor, version and date (serials need root); /sys/firmware/efi/efivars lists 123 variables; /sys/class/tpm/tpm0 reports TPM 2; /proc/cpuinfo gives the microcode revision; /sys/block lists four NVMe disks with holders and slaves; /proc/self/mountinfo lists 58 mounts, 8 of them overlay; /sys/class/net shows docker0 and four br- bridges with eight veths whose master is a bridge, and one physical interface up; the system cgroup tree is readable under /sys/fs/cgroup"
  - upstream: "SPEC §5 (floors 18 apart, stacked blocks, CUBE_MIN 24, ROW_FACTOR 1.4, SIBLING_GAP 6 and WIDE_GAP 18 in procscape-layout), §7 (tower cap 16), §9 (buses in floor trays, risers), §12 (family lines at 40% of the category colour), §13 (faceted material, slabs), §15 (fly mode)"
  - precedent: ADR-200
  - precedent: ADR-202
  - precedent: ADR-301
  - precedent: ADR-302
observable:
  - "see: a process with connections off the host (a browser, or an agent's `node` or `claude` process) shows one beam rising from in front of its tower through the horizon, fanning into hairlines that end at endpoint objects in the sky, each labelled only with its protocol, address and port; two processes connected to one endpoint attach to the same object"
  - "see: in fly mode below the floor, the machine stratum shows the cores, the memory card and the device nodes on a slab 36 below the ground, storage on a slab at 72 and firmware at 108, each with clear air above it; a running process's hairline drops from its riser spot to the core it last ran on"
  - "see: endpoint clouds lie still on the sky deck as shapes of whole grid squares aligned with the floor grid; a new address block adds a square at the cloud's edge, and a block idle for under a minute keeps its square"
  - "see: docker0 and each br- bridge stand as gateways at ground level beyond the floor's +x edge, each container's dais joined to its bridge by a network bus; no bridge, container or VM network rises to the sky"
  - "see: towers, cards, the floor grid, buses, trunks and terminals look as they did before this decision, and a tower's height still reads its memory"
  - "see: under --conceal, no beam rises from another user's process, and no endpoint appears that only their processes use"
  - "run: the routing pass at reference density with beams and hairlines drawn takes the time it took without them, since neither is routed"
  - "run: procscape-collector --dump reports each stratum's reads and how long they took, within the budget in decision 9"
agent:
  name: claude
  model: claude-opus-5-5
status: accepted
date: 2026-10-15
deciders:
  - aaronsb
related: []
extends: ADR-301
considered:
  - operator: advisor
    said: "Yes, as proposed: firmware and NVRAM lowest, then storage, then cores, memory and devices, then processes on today's floor, then endpoints overhead; each tower keeps its memory as its own height."
    via: skeptic subagent (claude-opus-5-5) as advisor during the operator's overnight /goal run, 2026-10-15, judging the operator's quoted intent
    covers: [axis]
  - operator: advisor
    said: "One cloud per remote port (its use); each square one address block, so the cloud's shape grows with the networks in use."
    via: skeptic subagent (claude-opus-5-5) as advisor during the operator's overnight /goal run, 2026-10-15, judging the operator's quoted intent
    covers: [clouds]
  - operator: aaronsb
    said: "I reviewed the docs focusing mostly on the diagrams. In particular adr 307 was the most useful. They captured my intentions quite well, since a lot of this was discussed in previous sessions. Id say accept."
    via: "session message, 2026-10-15, after the operator read the draft records remotely, focusing on their diagrams; it answers the reading list of ADR-314, ADR-312, ADR-310 and ADR-304 to ADR-307 (PRs #99, #85, #74 and #62)"
  - operator: aaronsb
    said: "All on the reading list (Recommended)"
    via: "the operator's choice in a session question, 2026-10-15, 'Which records should I accept?', over 'Only the #62 strata set (304–307)'. The option labels and descriptions were written by the agent; the chosen one read: 'ADR-314 routing, ADR-312 camera/walk, ADR-310 control panel, and ADR-304–307 strata/catalog/inspector (#62). Merge each PR; close the ramp-sheet PR #75 as superseded by ADR-314.' The operator was remote"
---

# ADR-304: The landscape's height orders objects from data at rest below to the network above

## Summary

- **Decided:** Height across the landscape has one meaning: lower is nearer data at rest, higher is nearer leaving the host. Six levels stack on today's floor, which stays as it is, each with room for its objects (one tower cap, 16) and at least a floor pitch of clear air above them: firmware and NVRAM (bedrock) at −108, storage at −72, the machine (cores, memory, device nodes) at −36, the ground from 0 to the top of its floors (processes, buses, terminals, daises for groups of processes, and gates for local virtual networks at its edge), the horizon 38 above the ground's tallest tower (the host's physical interfaces), and the sky deck 36 higher, where remote endpoints sit at the vertices of still clouds made of floor-grid squares. Inside an object height keeps the object's own measure, so a tower is still its memory in address order. Relations run level inside a stratum and change stratum only vertically: each process's off-host connections rise as one beam to the horizon and fan out as hairlines to the endpoints, and links to the machine and storage drop as hairlines. Every form stands for something the collector reads, from reads ADR-200 decides (collected in PR #57) or cheap new ones within a stated budget. ADR-303's off-host gateway (accepted) becomes the beam, and its portal form passes to local virtual networks.
- **Trades away:** The strata below the ground are seen from beneath, in fly mode, since the floor stays opaque from above, and the generous bands make the landscape tall, so the ground is to spread out rather than stack (a direction, decision 11); an object whose place is arguable gets one stratum by rule rather than by look; types that need eBPF, perf or a network lookup wait (ADR-305 lists them); beams and hairlines cross the landscape's air and floors as strings that the bus rule against overlap does not cover.
- **One-way?** No. Constants and placement in the viewer, with no stored state; reversible in one session now, expensive once ADR-305's families are built against the bands.
- **Probes:** *Confident (axis):* you described down as data at rest and up as leaving the machine; does firmware at the bottom, then disks, then the machine's cores, memory and devices, then processes on today's floor, then network endpoints overhead read that way to you, with each tower keeping its own height as memory? *Not confident (clouds):* endpoints in the sky gather into clouds of grid squares; should each cloud be one remote port (all the 443s together, each square one network they are in), or one network (one address block together, each square one port used there)?
- **Inversion:** Between one physical measure of height everywhere (every object, a tower included, placed by its distance from rest, which would undo the towers) and no fixed meaning (each object type choosing what height says). The answer sits between: one order between strata, each object's own measure within it.

## Context

The landscape draws processes, their memory and the relations between them on one floor. The rest of the system, from firmware and disks to the network beyond the host, has no place yet. The operator asked for an up and down reference and described it: "farthest down as data at rest - in storage, or nvram, or bios for example. up moves all the way to network endpoints and off the system. the middle ground is more dynamic - compute for example."

The purpose, in the operator's words: "a process inside our system making a remote endpoint call to network could be an instance of claude code (you) sending and recieving data on busses - network endpoints back for inference, through the process stack of konsole, into the terminal, brief access to dbus or screen through kwin". ADR-305 traces that path hop by hop with each hop's stratum, form and source.

The operator also asked for room: "enough visual vertical space to get things in without feeling crowded", even if the ground spreads out instead of packing into cuboid blocks.

Two constraints frame the answer. Forms are honest: "real and honest about memory pages and connections". Collection stays within the tools the collector has: "not to do anything extraordinary for collection than we already have tools for".

## Decision

1. **Height between strata orders by flow; height inside an object is the object's own.** The flow axis runs from data at rest (kept with the power off) through volatile machine state and computation to leaving the host. Each object belongs to one stratum and never leaves its band. Inside an object height keeps the measure it already has: a tower's cards stack its memory in address order, so its top holds kernel pages that globally belong below, and the object's measure wins. Within a stratum, horizontal position carries that stratum's own layout, and the ground keeps SPEC §5's tree layout and stacked floors.

2. **The rule that places an object.** An object stands where the data it holds or moves sits on the flow axis:
   - data that outlives the disks (firmware images, NVRAM variables): bedrock;
   - data at rest on a block device: storage, and a filesystem stands on its backing store (a block-backed filesystem in storage, tmpfs and zram in the machine, a network filesystem in storage, drawn as remote, since the kernel holds its sockets with inode 0, which ADR-200 skips, so nothing of it rises);
   - volatile state every process draws on (cores, physical memory and its page cache, device nodes, loaded kernel modules): the machine;
   - a process, a group of processes, and a network that joins namespaces on this host: the ground;
   - an interface that carries data off the host: the horizon;
   - a party off the host: the sky.

   Where two readings compete, the one nearer the object's data wins over the one nearer its hardware: a physical network interface is hardware, but it exists to move data off the host, so it stands at the horizon; a GPU computes, but what a process holds is its device node, so it stands in the machine with the other nodes. The cases this leaves open are decided so:
   - a physical interface enslaved to a bridge stands at the horizon above that bridge's gate rather than in the free row;
   - a tunnel interface (tun, WireGuard, Tailscale) is an uplink at the horizon drawn as virtual; connections routed into it leave the host and rise like any;
   - a FUSE filesystem is a plate in storage marked process-backed, joined by a hairline to the daemon holding `/dev/fuse`; an overlay is a plate on its upper layer's filesystem; pseudo filesystems (proc, sysfs, cgroup, devpts, tracefs, nsfs, bpf, mqueue) are not drawn;
   - a device node whose hardware is already drawn deeper (a disk's block or NVMe node, a TPM's node) gets no octahedron: its holders' hairlines end at the disk's slab or the TPM's cube.

3. **The strata, with room.** Heights are in floor pitches, P = 18 (`FLOOR_HEIGHT`), against the tower cap of 16 and the grid cell of 4.8 (a tower's cell is 9.6 × 13). Each stratum gives its objects a band of 16, one tower cap, and keeps at least 18 of clear air above it for its crossings to spread in, so the strata below the ground are 36 apart, 7.5 grid cells. F is the highest floor index of the current layout, and the ground's top is 18·F + 16.

   | Stratum | Band (y) | Boundary | Holds |
   |---|---|---|---|
   | Sky | the deck at 18·(F+5), 36 above the horizon | the deck, a plane drawn only as its clouds | remote endpoints, at the vertices of clouds |
   | Horizon | the plane at 18·(F+3), 38 above the ground's top | drawn as the ground's outline and a collar where each beam crosses | physical network interfaces, at the +x edge |
   | Ground | 0 to 18·F + 16 | today's floor grid and the stacked slabs | processes, buses, trunks, terminals, hulls, daises for groups, gates for local virtual networks at the +x edge |
   | Machine | −36 to −20, clear to 0 | a slab whose top is at −36 | cores, the memory card, device nodes, kernel modules |
   | Storage | −72 to −56, clear to −36 | a slab whose top is at −72 | block devices and their stacks, filesystems, swap |
   | Bedrock | −108 to −92, clear to −72 | a slab whose top is at −108 | firmware identity, EFI variables, TPM, microcode, device firmware |

   Underground slabs are the stacked floors' slab (slabs.rs: translucent, 0.3 thick) under each stratum's objects only. Objects stand on their slab and stay within their band of 16, as a tower stays under its cap. The horizon and the sky deck are set at each full layout from that layout's F and held, so clouds keep their height: a newcomer that adds one floor still stands 20 below the horizon. They move only when a newcomer would stand within 2 of the horizon, which takes two floors above the layout's highest, and then by 18 per floor added.

4. **Placement inside the other strata.** Each stratum below or above the ground centres its objects on the ground's footprint, in an order fixed by a stable key (a CPU's number, a device's major and minor, a disk's name, an endpoint's cloud and address) and kept until Rearrange, as SPEC §5 keeps slots. A device's firmware stands directly beneath the device; where that column and the centring rule disagree, the column wins and the rest of the stratum centres around it.

5. **Clouds.** Endpoints in the sky gather into clouds that stay where they are put.
   - A cloud is a polyomino: whole grid squares, 4.8 on a side on the floor grid's own axes and lines (`GRID_CELL`), lying flat on the sky deck with ADR-306's hull fill of 0.06 and an edge in its colour at 0.45. A cloud holds one remote port, and each square one address block (a /24 for IPv4, a /48 for IPv6) among its endpoints; the clouds probe asks whether to swap the two. Remote ports in Linux's default ephemeral range, 32768–60999 (as ADR-303 names it), share one cloud. A client endpoint's cloud is the local port it reached (ADR-202), so clients of tcp/22 gather in one cloud.
   - Each square is ruled at a quarter of its side, 1.2, leaving nine interior vertices. Its endpoints sit on them in address order, so every endpoint touches a vertex of the floor's grid ruled finer, and a square value with more than nine endpoints takes a second square.
   - A cloud's shape follows its active networks and nothing else, and changes slowly. A square is added in the scan whose rows first show its value, at the first free cell next to the cloud, searched from the cloud's oldest square outward in the fixed order +x, +z, −x, −z. A square is removed only after its value has had no endpoint for 60 s; a square whose removal would split the cloud stays as an empty outline until Rearrange. An endpoint keeps its vertex while it lives and for 5 s after, ADR-303's hold. The same sequence of scans always builds the same shape.
   - A cloud's first square takes the next free place on the sky deck, scanning grid cells over the ground's footprint in cloud-key order with one empty cell between clouds. Clouds never move until Rearrange, which lays them out again in key order.

   ![ADR-305's sky sheet: clouds of different sizes with beams arriving at vertices, how a cloud grows and keeps its shape, and service and client endpoints](figures/ADR-305-sky.svg)


6. **Crossings are vertical, and leave where no bus runs.** Buses keep to the ground and its floors (ADR-301). A relation that joins two strata leaves its process from the process's **riser spot**, fixed in its cell's own coordinates rather than measured from its tower, so a tower of any width on any floor leaves every spot clear. The widest possible selection box reaches 3.6 from the cell's centre (a card 3 × 2.2 wide and the 0.3 margin), and ADR-303's terminals stand at most 1.8 beyond a face, to 5.4. The spots lie in two rows across the cell, 5.65 and 5.95 from its centre toward +z and short of the row tray on the cell's edge at 6.5, twelve to a row at x = −4.4 + 0.8·k from the centre. A block's floor k takes spot k, so the floors of one cell column, up to 24, never share one, and a beam (at most 0.6 wide and 0.2 deep) fits its spot's 0.8 by 0.3.
   - **Up, a beam.** A process with off-host connections (ADR-200's `off_host`) gets one stub and one beam rising to the horizon, one swept band of ADR-301's cross-section in the process's bus colour with the network kind's dots, wide face toward +z. The stub leaves the +z face at mid-height in the slot at the +x end of ADR-303's terminal row, a slot no end-piece stands in, runs level along +z over the row to its spot's depth, then along x to the spot, and bends flatwise up into the beam. It ends at the horizon in a collar labelled with the count. Until ADR-202 lands, `off_host` counts sockets, not endpoints: the beam is a single band whose width steps with that count by ADR-303's doubling rule, from 0.3 to 0.6, and carries ADR-302's two-way marks. With ADR-202 it is ruled into one lane per endpoint within the same 0.6, showing at most eight lanes, and above the horizon one hairline per endpoint runs straight from the collar, leaving it at its lane's place, to the endpoint in the sky.
   - **Down, hairlines.** A link into the machine or storage is a hairline: from the riser spot straight down to the ground plane, then straight to its target. Hairlines are 1.5 px at any distance, in the process's category colour at 40% (SPEC §12's strength for family lines), and at full strength for the selected process. A process draws a hairline to the core it last ran on while it is running (state R) or selected, one to each device it holds, and, when selected, one to each filesystem holding its open or mapped files.
   - Beams and hairlines are not routed. They are strings, exempt from the bus rule against overlap as #42 proposes for core lines.
   - Verticals and buses never share floor. Buses use ports on the ±x faces and trays along the cell gaps (ADR-301); the riser spots' strip at the front of each cell carries no bus, and the beam's stub runs over the terminal row to it, above the floor. Below the ground no buses run, and above it only beams and hairlines. Buses joining containers and VMs to their gates (decision 7) are ordinary relations in ADR-301's routing pass and add tens of routes to it; ADR-303's off-host buses, one per process that talks off the host, leave it, so #48's pass carries fewer long routes than ADR-303 planned.

7. **Networks.** A connection off the host rises (decision 6) to an endpoint object, one per remote address and port, shared by every process connected to it, from ADR-202. Nothing names what is behind an endpoint: its label is its protocol, address and port as the kernel reports them. A network that joins namespaces on this host (a docker or podman bridge, a libvirt network) is a gate at ground level: ADR-303's portal, one per bridge, in a row one cell beyond the floor's +x edge. A process's connections on a local network (ADR-202's bridged counts) run as one ground bus from the process to its bridge's gate, routed by ADR-301, so a container's or a VM's processes converge on their gate. Each physical interface stands at the horizon above that row. Loopback is drawn as nothing of its own; the local buses are its traffic.

8. **Honesty.** Every form and every motion stands for something the collector read, and ADR-305 names the source of each.
   - A form inferred rather than read says so: ADR-200's candidate, and the same mark on any link ADR-305 infers.
   - A form for something unknown or unreadable says so: ADR-303's unplaced terminal, ADR-200's descriptors not yet read.
   - Light and motion follow measured counters only. A form whose traffic is not measured stays still; light pipes wait for eBPF (SPEC §10).
   - Colour claims a category only for an object the category rules classify: a process, a device node by its class, a block device as storage, a kernel module by its name. Physical memory takes the role colours, since its shares are classified as the card roles are, and memory no share accounts for is drawn translucent. Remote endpoints, firmware, cores, gates and uplinks are drawn in steel.
   - Nothing is drawn for decoration. The horizon is the ground's outline and its collars, and the sky has no surface of its own.

9. **Collection within the existing tools.** This decision commits only to forms backed by reads ADR-200 decides (`/proc/PID/stat`, `status`, `maps`, the descriptor scan with its `stat` and `fdinfo`, the unix dump and each namespace's `/proc/PID/net` tables, collected in PR #57) or by cheap new reads of single `/proc` or `/sys` files. Types needing eBPF, perf, a network lookup, device polling or a new capability are listed in ADR-305 as not now. **Budget, estimated and unmeasured:** the first scan reads every process's `/proc/PID/cgroup` and namespace links, about 10 ms at 1,000 processes, and firmware and CPU topology are read once at start, under 5 ms. In steady state only processes new since the last scan are read again, so a scan adds 1 to 3 ms (interfaces, routes, mounts, filesystem usage, device `fdinfo`) to ADR-200's measured 70 ms, and a tick adds `/proc/meminfo`, `/proc/diskstats` and `/proc/net/dev`, tens of microseconds. `/proc/stat` is a cost to measure before it is read every tick: its `intr` line counts every interrupt per CPU, so it grows with interrupts × CPUs. `--dump` reports each read's time.

10. **What changes in existing decisions.**
   - ADR-303, decision 5, is amended: off-host connections no longer run to a gateway at the +x edge but rise as beams (decision 6 here), and its portal becomes the gate of a local virtual network (decision 7), as the operator's answer recorded on ADR-303 asks. Its decision 1's off-host terminal becomes the stub and beam, and its decision 7's `off host ×N` label moves to the beam's collar. Its listening, unpaired and unplaced terminals are unchanged.
   - ADR-301: unchanged. Buses stay in the ground's trays; beams and hairlines are not routed, and the riser idea it uses between floors now also joins strata.
   - SPEC §5 gains the strata, §13 the underground slabs, §15 that fly mode reaches the strata below the floor. The floor, its grid, towers, cards, marks, buses, trunks, the palette and the faceted material are unchanged.

11. **Room as families arrive: the ground spreads.** A direction, settled in a layout decision when the first family that needs floor room (ADR-305's daises) is built. The ground grows outward rather than upward: a leaf group stacks onto floors later and onto fewer of them (`CUBE_MIN` above 24, and a cap of a few floors in place of the cube-root rule), a group carrying a dais or a gate's bus keeps `WIDE_GAP` (18) around it rather than `SIBLING_GAP` (6), and rows wrap wider than `ROW_FACTOR` 1.4 times the root of their area. It changes SPEC §5 and those constants in procscape-layout, and nothing else drawn. A flatter ground keeps F small, so the horizon and the sky stay low and beams stay short.

12. **The catalog and the inspector.** ADR-305 holds each object type's stratum, form, colour, grouping, connections, source and what its inspector shows, with an order to build them in, and keeps them current. ADR-307 decides how any object is inspected. This record decides the axis, the bands, the crossings, the clouds' rules and the direction of the layout; a family's form in ADR-305 can change without changing them.

The concept sheet cuts through the landscape from bedrock to sky:

![ADR-304 concept sheet: a side cut through the strata from bedrock to sky, then each boundary and crossing in place and close up, and the legend's stratum rows](figures/ADR-304-strata.svg)

## Consequences

### Positive

- Every object type has a place decided by one rule, so a new type is placed by asking where its data sits.
- An agent's round trip reads as a path: up from its tower to an endpoint, along buses to konsole and kwin, down to the GPU (ADR-305).
- The landscape drawn today is untouched; the new strata stack around it.
- A process's off-host connections cost one beam and a fan of hairlines, never routed, so #48's routing pass is unchanged and ADR-303's long off-host buses go away.
- Shared endpoints become one object each, so several processes talking to one remote service read as converging on it.

### Negative

- The strata below the floor are hidden from the default view; a reader must fly below the floor to see the machine, storage and firmware, and a hairline is seen leaving its riser spot only from beneath.
- Hairlines from many processes into one machine stratum can crowd under a busy landscape; ADR-305 limits the defaults (running processes for cores, the selected process for filesystems).
- The bands make the landscape tall: from bedrock's slab to the sky deck is 108 + 18·F + 90, 198 for a single floor, so the whole cut does not fit one close view; on a landscape with stacked blocks the beams are long and the sky moves when F changes, until the ground spreads (decision 11).
- An arguable placement (a network interface at the horizon, a GPU in the machine) will read wrong to someone who expects the other rule until the legend names the strata.
- The riser spots take a strip 5.5 to 6.1 from every cell's centre, which ADR-303's terminals (to 5.4) and the row tray (from its edge at 6.5) must keep clear; a block of more than 24 floors would share spots, which the ground's spreading (decision 11) is to prevent.

### Neutral

- The legend gains a Strata group, one row per stratum, each a live filter that hides or shows its stratum (ADR-306's legend rule).
- An orbit that can pass below the floor, a cut-away of the ground, or a section view are later interaction choices; fly mode is the way down until one is decided.
- Endpoints need ADR-202's change to ADR-200's exposure; until it lands a beam ends at the horizon with its count.
- A cloud that loses networks keeps empty squares until Rearrange, so its outline can overstate what is active; the empty squares are drawn as outlines only.

## Alternatives Considered

- **Privilege as height** (kernel at the bottom, root above it, the user's processes on top). Real and readable from uids and capabilities, but it says who may act, not where data sits, so storage and the network have no place in it, and it would stack the ground's tree layout by uid.
- **Process ancestry as height** (PID 1 at the bottom, each generation a level up). The tree is already the ground's floor plan (SPEC §5); spending height on it as well would duplicate it and leave no axis for anything outside processes.
- **Tight bands, one floor pitch per stratum** (the machine at −18, storage at −36). Shorter crossings and a lower sky, but the strata's objects and their hairlines crowd each other, which the operator asked to avoid.
- **Clouds as free hulls around their endpoints,** reshaped as endpoints come and go. Follows the data closely, but drifts with every connection and shares no lines with the floor.
- **No fixed vertical meaning,** each family choosing what height says (memory for towers, capacity for disks, load for cores). Cheapest to build, but the landscape then has no up and down to read, which is what the operator asked for.
- **The data's physical path as height** (a network interface below the ground, since data leaves through hardware). True to the wire, but it puts the network's edge at the bottom and contradicts "up moves all the way to network endpoints and off the system".
- **One global measure everywhere,** a tower's cards placed by their stratum (code from files lower, the stack higher). Undoes the towers and their stable slots (ADR-300).
- **A translucent ground floor** so the strata below show from the default view. Reworks the floor the operator asked to keep.
- **Off-host connections to one gateway at the +x edge** (ADR-303 as proposed). Long buses across the landscape and more crossings; the operator preferred rising to the sky.
- **Beams routed as bands through a tray plane in the sky.** Keeps the bus language to the endpoint, at the cost of a second routing pass over hundreds of process-endpoint pairs.
- **Endpoints per process, not shared.** Simpler to place, but the same remote service then appears once per process and convergence is lost.
- **Physical interfaces in the machine stratum** with the other hardware. Consistent by kind, but it puts the host's way out below the processes that use it.

## Revisions

- **2026-10-15, correction to decision 6's beam stub (found building it, PR #101).** Decision 6 has the stub run "along +z over the row to its spot's depth, then along x to the spot", then bend flatwise up into a beam whose wide face looks toward +z. Those two cannot both hold. A flatwise climb keeps the width axis of the last level leg, so after a leg along x the riser's width lies along z and its wide face looks toward ±x. A 0.6-wide beam would then not fit its spot's 0.8 by 0.3, and the two spot rows 0.3 apart would collide. As built, the stub runs along x 0.7 short of the spot's depth (a turn's radius of 0.5 and a climb's of 0.2) and turns into +z for the last stretch before the climb, so the riser's wide face holds toward +z. The spot geometry and everything else in decision 6 stand. Two consequences follow:
  - The run along x, at 4.95 or 5.25 from the cell's centre, can now pass over ADR-303's terminal row, whose end-pieces reach that far only in front of a wide tower. The stub leaves the face at mid-height. Where its run along x passes over a taller end-piece, it climbs in its slot past the row's +x end, where no end-piece stands, to 0.1 over the row's tallest end-piece.
  - On floors 12 to 23 the jog into a second-row spot (5.95) crosses z = 5.65 at the x of floor k−12's spot, where that floor's riser climbs past floor k. A block of 13 or more floors with beams on both floors of a cell column therefore meets by construction. Decision 6 allows it, since beams are strings exempt from the bus rule against overlap. Staggering the second row by half a pitch would clear a single-band beam, and would be a change to this decision.
