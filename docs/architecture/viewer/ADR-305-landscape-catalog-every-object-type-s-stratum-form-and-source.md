---
contract: adr/v1
kind: spec
capability: rendering
decided_by: ADR-304
status: proposed
date: 2026-10-15
deciders:
  - aaronsb
related: []
---

# ADR-305: Landscape catalog: every object type's stratum, form and source

Each object type the landscape draws or could draw: where it stands (ADR-304's strata), its form, what it is backed by, what its inspector shows (ADR-307), and its status on main. The families are rough by design; each gains depth when it is built, and this spec is kept current as it is.

**Style sources.** Every visual choice names one: **[own]** procscape's existing language (towers, cards, marks, buses, trunks, terminals, the category palette, the faceted material); **[kg]** a knowledge-graph front-end rule where procscape has none (ADR-306); **[new]** new here.

**Backed by.** One of: **existing read**, a read the collector already makes, named; **cheap new read**, a `/proc` or `/sys` file with its cost and cadence (estimates, checked by `--dump`); **not now**, anything needing eBPF, perf, a network lookup, device polling or a new capability, listed once at the end.

**Status on main** (at c60cc8c): **drawn**; **planned**, with the SPEC section, issue, pull request or record; **gap**, nothing yet.

**Common rules** (ADR-304 decision 8): a hairline is 1.5 px in the holding process's category colour at 40%, full when selected [own, SPEC §12]; edges are the face colour × 0.45 [own, from kg]; neutral objects take the steel of ADR-303's gateway, `#9aa6b2` [own]; a count steps an object's size by doubling, 1 + 0.25 × ⌊log₂ n⌋ up to 2 [own, ADR-303]; an object whose source has emptied holds 5 s before it goes [own, ADR-303]; nothing moves or glows without a measured counter.

## 1. What is drawn today

One line each; none changes under ADR-304 except the off-host terminal.

| Element | Stratum | Status |
|---|---|---|
| Tower of memory cards, volume rule, broken cards, stable slots | ground | drawn |
| Card roles, marks, lids, labels | ground | drawn |
| Family hulls and their labels | ground | drawn |
| Floor grid, upper-floor slabs | ground | drawn |
| Selection outline, details panel with memory section, legend | ground, screen | drawn |
| Buses, trunks, direction marks | ground | drawn in the demo; collector relations in PR #57 |
| Terminals: listening, unpaired, unplaced (ADR-303) | ground | planned (ADR-303 accepted; collector side in PR #57) |
| Off-host terminal and edge gateway (ADR-303 decision 5) | ground | replaced by the beam (§3) before it is built |
| Family lines | ground | planned (SPEC §12) |
| Fault glow at the tower's base | ground | planned (SPEC §15) |
| Light pipes and pulses | ground | not now (SPEC §10, eBPF) |

## 2. Order to build

Cheapest and best backed first. Each line is a family below.

1. **Strata frame** (§3): viewer only, no new data; every family hangs on its bands, slabs and legend rows.
2. **Inspector** (ADR-307): viewer only; serves the objects already drawn, and the page inspector is already on the task list.
3. **Beams with counts** (§4): ADR-200's `off_host` already carries the count; replaces ADR-303's gateway before anyone builds it.
4. **Cores and core lines** (§8): one more parsed field of a read made every tick, plus `/proc/stat`; #42 is already written.
5. **Memory card** (§9): one file per tick.
6. **Sky endpoints and clouds** (§4): rows already read; waits for ADR-201's acceptance and its security review.
7. **Device nodes and holdings** (§7): the scan's own `stat` and a static lookup, also ADR-201.
8. **Local gates and uplinks** (§5): small sysfs reads, independent of process data.
9. **Groups on daises** (§6): one small read per new process; needs the ground to spread (ADR-304 decision 11) first.
10. **Terminal relation for ptys** (§7): existing reads; needs its own decision.
11. **Storage** (§10): sysfs and the mount table; links shown for the selected process.
12. **Kernel modules** (§9): one file; few readers will look.
13. **Firmware** (§11): static reads; the least that changes.

## 3. Strata frame

![ADR-304 concept sheet: the strata in section](figures/ADR-304-strata.svg)

- **Underground slab:** one per stratum below the ground, under its objects only. Form: the upper-floor slab, 0.3 thick, translucent [own, slabs.rs]. Backed by: nothing; it marks a stratum's level. Inspect: the stratum's name and what it holds. Status: gap.
- **Horizon:** the ground's outline at 18·(F+3), and a collar where a beam crosses. Form: a 1 px outline in grid colour [own]; a collar is a square frame 1.2 across, 0.15 thick, steel [new]. Backed by: the layout's bounds. Inspect: the off-host total and the processes that rise. Status: gap.
- **Legend rows:** one row per stratum, each a live filter that hides or shows its stratum [kg]. Status: gap.

## 4. Sky: beams, endpoints and clouds

![Sky family sheet: beams rising to the horizon, endpoints at cloud vertices, clouds of different sizes](figures/ADR-305-sky.svg)

- **Beam.** Stratum: ground to horizon. Form: a stub from the +z face to the riser spot and a riser to the horizon, one swept band of ADR-301's cross-section, wide face toward +z, the process's bus colour with network dots [own]; two-way marks with one endpoint, trunk lanes with several [own, ADR-301, ADR-302]. Semantics: this process has connections off the host, this many. Connects: tower below, collar above. Backed by: existing read, `off_host` per process (ADR-200 `Ends`), each relations scan. Inspect: off-host count, endpoints with counts, `+N` past the cap. Status: gap (collector `Ends` in PR #57).
- **Fan.** Stratum: horizon to sky. Form: one hairline per endpoint from the collar to the endpoint's vertex, a beam's hairlines fanned apart in 3D [kg]. Backed by: existing read, the process's endpoint ids (ADR-201). Status: gap.
- **Service endpoint.** Stratum: sky. Form: a ball, an icosahedron subdivided once, 0.6 across, at a cloud vertex, its size stepping with its connections [own, ADR-303's listening ball: a remote port offers a connection]. Colour: steel; an endpoint has no category. Semantics: a remote protocol, address and port that processes here are connected to; nothing about what serves it. Label: `tcp 203.0.113.7:443`, within 45 of the camera. Connects: fans from beams. Backed by: existing read, remote address and port in `/proc/PID/net/{tcp,tcp6,udp,udp6}` per namespace (ADR-201), each relations scan; privilege as ADR-200. Inspect: protocol, address, port, its processes with connection counts, first seen. Status: gap (ADR-201 proposed).
- **Client endpoint.** Stratum: sky. Form: a square cup, mouth up [own, UML's required interface, ADR-303's alternative]; steel. Semantics: a remote address connected to one of this host's listening ports; its port is the client's own and is not kept. Label: `client 198.51.100.20 → tcp/22`. Backed by: existing read, as above; a row whose local port is the process's listening port. Inspect: address, the listening port it reached, the serving processes, counts. Status: gap.
- **Cloud.** Stratum: sky deck at 18·(F+5). Form: a polyomino of whole 4.8 grid squares on the floor grid's axes, flat, fill 0.06 and edge × 0.45, steel [new; fill from kg]; each square ruled at 1.2 with nine interior vertices for endpoints [new]. Semantics: one cloud key value (today a remote port), its squares the active square-key values (address blocks, /24 or /48). Rules: ADR-304 decision 5 (grows at its edge, a square leaves after 60 s idle, never splits, never drifts). Backed by: existing read, derived in the viewer from the endpoint table. Inspect: key, squares with their blocks, endpoint and connection totals. Status: gap.

## 5. Networks on this host

![Networks family sheet: gates at the ground's +x edge, uplinks at the horizon, container and VM links](figures/ADR-305-networks.svg)

- **Local gate.** Stratum: ground, in a row one cell beyond the +x edge. Form: ADR-303's portal, two posts 0.6 thick and a lintel, 6 wide and 8 tall, steel [own]; a bridge that is down is drawn translucent, as a broken card's join [own]. Semantics: a network joining namespaces on this host (docker, podman, a libvirt network). Label: name and subnet. Backed by: cheap new read, `/sys/class/net/*/{type,operstate,bridge,master}` each relations scan (about 20 interfaces × 5 files, under 1 ms) and the host's `/proc/net/route` (one file) for the subnet; unprivileged. Inspect: name, state, subnet, attached containers and VMs, byte rates from `/proc/net/dev`. Status: gap.
- **Container link.** Stratum: ground. Form: a network bus routed by ADR-301 from the container's dais to its gate [own]. Semantics: this namespace's interface is on that bridge, inferred by subnet. Backed by: cheap new read, `/proc/PID/net/route` of one process per namespace each scan (about 20 µs each), matched to a bridge's subnet; a subnet two bridges share makes the link a candidate [own, ADR-200]. Status: gap.
- **VM link.** Stratum: ground. Form: a network bus from the qemu tower to its gate [own]. Backed by: existing read path, the `iff:` line of a tun descriptor's `fdinfo` (read for its mode under ADR-201), and `/sys/class/net/<iff>/master`. Status: gap.
- **Uplink.** Stratum: horizon, above the gates' row. Form: a square frame 4.8 across lying in the horizon's plane, posts 0.3, steel, its open middle the way out [new, after ADR-303's grommet]. Semantics: a physical interface. Backed by: cheap new read, `/sys/class/net` (an interface with a `device` link) each scan, and `/proc/net/dev` bytes each tick (about 10 µs); its edge brightens with measured bytes per second, the only light in the sky. Inspect: name, state, speed, rx and tx rates. Status: gap.
- **Loopback:** no object; local buses are its traffic.
- **The host's routing and filtering:** not drawn; see §13.

## 6. Groups

![Groups family sheet: daises under units, containers and VMs](figures/ADR-305-groups.svg)

- **Dais.** Stratum: ground. Form: a rectilinear plate 0.05 tall under its members' cells, padded 1.2 and snapped to the grid, fill 0.06 and edge × 0.45 [new; fill from kg]; towers stand through it unmoved. Colour: steel. Semantics: these processes share one cgroup (a systemd unit or scope). Only a cluster of 2 or more members gets a dais, by SPEC §8's cluster rule; one label per dais at hull-label distances. Backed by: cheap new read, `/proc/PID/cgroup` once at a process's first scan (about 8 µs; about 8 ms once for 1,000 at start), world-readable; `memory.current` of each drawn dais's cgroup each scan (about 2 µs each). Inspect: unit or scope path, members, memory now. Status: gap.
- **Container.** A dais whose members share pid and mount namespaces other than PID 1's; its runtime and short id come from the cgroup path (`docker-<id>.scope`, `libpod-<id>.scope`). Form: a dais with a second rim 0.3 inside the first [new]. Backed by: cheap new read, `stat` of `/proc/PID/ns/{pid,mnt}` per process at its first scan (ptrace-read, as ADR-200 reads `ns/net`). Inspect: runtime, id, namespaces, link to its gate. Status: gap.
- **VM.** The dais of a `machine-qemu…` scope around a qemu process that holds a `Kvm` node (ADR-201). Form: a container's dais [new]. Label: guest name from the command line's `-name guest=`. Inspect: guest name, vCPU threads, guest memory (its largest card), gate. Status: gap. The guest's inside is not observable from the host and is not drawn.
- **Login session:** a `session-N.scope` dais by the same rule.
- **User:** no form; the legend filters by user [kg]. Backed by: existing read (uids). Status: gap.
- **Namespaces:** shown in the inspector of a process or container. Backed by: existing read (`ns/net`, `ns/user`) and the cheap reads above.

## 7. Device nodes and terminals

![Devices family sheet: device nodes in the machine stratum, holdings from processes, the terminal relation](figures/ADR-305-devices.svg)

- **Device node.** Stratum: machine. Form: an octahedron 1.2 tall, one per node (major:minor), nodes of one class side by side on a class plate, size stepping with holders [kg Platonic solid per type]. Colour: the category its class maps to: `Gpu` graphics, `Sound` and `Video` media, `Input` and `Usb` devices, `Kvm` services, `Tun` network, `Fuse` and `Block` storage, `Other` other [own palette]. Semantics: a device node processes hold open. Backed by: existing read plus a cheap static lookup (ADR-201): the scan's `stat` gives `st_rdev`, `/proc/devices` gives the class at start; each relations scan. Inspect: class, major:minor, holders with modes. Status: gap (ADR-201 proposed).
- **Holding.** Stratum: ground to machine. Form: a hairline from the holder's riser spot to the node; a cone at the node's end for writing and at the riser spot's end for reading, both for read-write [kg arrowheads]. Backed by: existing read, `fdinfo` flags (ADR-201). Trivial nodes (`/dev/null`, consoles, ptys) are never drawn. Status: gap.
- **Terminal relation (pty).** Stratum: ground. Form: a bus of a new kind between the master's holder (a terminal emulator) and each holder of the slave, with upright rungs as its pattern (the one shader pattern no kind uses) and two-way marks [own patterns, new kind]. Backed by: existing reads: a `/dev/ptmx` descriptor's `fdinfo` gives `tty-index`, a slave's `st_rdev` minor gives its index (checked live: konsole's masters read `tty-index` 0 to 18). Status: gap; needs a decision adding a `Terminal` kind to ADR-200's tray order.
- **Other descriptor kinds** (eventfd, epoll, signalfd, timerfd, inotify, io_uring, POSIX message queues): gap; ADR-200 leaves them out, and each would need a relation decision.

## 8. Cores and scheduling

![Machine family sheet: cores, the memory card, kernel modules](figures/ADR-305-machine.svg)

- **Core.** Stratum: machine. Form: a square pyramid, base 2.4 and height 2.4, apex up toward the processes it runs [new, after #42's pyramids]; SMT siblings share a core plate, cores a package plate. Colour: steel, brighter with its busy share [new]. Backed by: cheap new read, `/sys/devices/system/cpu/cpuN/topology` once at start (under 1 ms), `/proc/stat` each tick (about 20 µs). Inspect: CPU number, siblings, busy share, processes last run on it. Status: planned (#42).
- **Core line.** Stratum: ground to machine. Form: a hairline from the riser spot to the apex, for each running (state R) process and the selected one [own hairline]. Semantics: the CPU this process last ran on (`processor`), not a claim that it runs there now. Backed by: existing read, `/proc/PID/stat` field 39 and state, each tick. Status: planned (#42).
- **Threads of the selected process** on several cores: one line per thread's core. Backed by: cheap new read, `/proc/PID/task/*/stat` for the focused process only, about once a second (the focus tier). Status: planned (#42).
- **Affinity:** the allowed cores outlined at their base, for the selected process. Backed by: existing read, `Cpus_allowed_list` in `status`. Status: planned (#42).

## 9. Memory and the kernel

- **Memory card.** Stratum: machine. Form: one wide card per NUMA node, 9.6 square and 1.2 tall, striped by measured share in role colours: anonymous pages writable, page cache (`Cached` less `Shmem`) read-only, `Shmem` shared, kernel (`Slab`, `KernelStack`, `PageTables`) kernel, free guard [own card and role colours]. Semantics: where physical memory is now. Backed by: cheap new read, `/proc/meminfo` (or `/sys/devices/system/node/nodeN/meminfo`) each tick, about 20 µs. Inspect: each share in bytes, swap in use. Status: gap.
- **Swap in use:** a stripe on the swap area in storage (§10). Backed by: cheap new read, `/proc/swaps` each scan; per process, `VmSwap` (existing read, `status`).
- **Page cache per file:** not now.
- **Kernel modules.** Stratum: machine. Form: one tower of cards, a card per loaded module sized by the volume rule, tinted by the category rules applied to the module's name (`amdgpu` graphics, `nvme` storage) [own]. Backed by: cheap new read, `/proc/modules` each scan (about 100 µs; sizes and use counts readable unprivileged). Inspect: module, size, users. Status: gap.
- **Kernel threads:** towers on the ground today [own]; drawn.

## 10. Storage

![Storage family sheet: disks, holder stacks, filesystems, swap, links for the selected process](figures/ADR-305-storage.svg)

- **Block device.** Stratum: storage. Form: a wide slab, its footprint from capacity under the volume rule's γ = ⅓ and 0.6 thick, the storage colour drawn toward the floor as buses are [own]. Partitions are stripes across its top by size share [own card stripes]. Backed by: cheap new read, `/sys/block/*/{size,removable,queue/rotational,holders,slaves}` at start and when `/proc/partitions` changes (one file checked each scan); `/proc/diskstats` each tick (about 10 µs) for a glow at its base by sectors per second, as the fault glow [own]. Inspect: name, model class, size, partitions, read and write rates. Status: gap.
- **Holder stack** (device-mapper, LVM, LUKS, md RAID): a slab standing on the slabs it is built from, spanning them [new]. Backed by: the same `holders` and `slaves` links, and `dm/name`. Status: gap.
- **Filesystem.** Stratum: storage, on top of its stack, or in the machine for tmpfs and zram, or in the sky beside its server for a network filesystem (ADR-304 decision 2). Form: a plate 0.3 thick, its used share a solid core and the rest translucent [own, SPEC §7's resident core]. Label: up to three mount points and `+N`. Backed by: cheap new read, the collector's `/proc/self/mountinfo` when it changes (signalled by `poll`), `statfs` per block-backed mount each scan (about 2 µs each). Inspect: type, mount points, used and free. Status: gap.
- **Swap area:** a slab on its device or, for a swap file, on its filesystem, its used share solid. Backed by: cheap new read, `/proc/swaps`. Status: gap.
- **File link** (selected process only): a hairline from the riser spot to each filesystem holding its open files, with the count. Backed by: existing read, `st_dev` from the scan's `stat` of each descriptor; ADR-200 keeps only sockets and FIFOs, so keeping it for the focused process needs a small extension of ADR-200 decision 1. Status: gap.
- **Mapped-file link** (selected process only): a hairline from each file-backed card to its filesystem. Backed by: existing read, each region's device in `maps`, already on the wire. Status: gap.

## 11. Firmware

![Firmware family sheet: plates on bedrock, each device's firmware beneath it](figures/ADR-305-firmware.svg)

- **System firmware.** Stratum: bedrock. Form: a tablet 4.8 square and 0.3 thick, steel [new]. Label: vendor, version and date. Backed by: cheap new read, `/sys/class/dmi/id/{bios_vendor,bios_version,bios_date,board_name}` once at start; serial numbers need root and are not read. Status: gap.
- **EFI variables (NVRAM):** a tablet whose size steps with the variable count. Backed by: cheap new read, a listing of `/sys/firmware/efi/efivars` at start (123 here); contents are not read. Status: gap.
- **TPM:** a cube 1.2 across, steel [new]. Backed by: cheap new read, `/sys/class/tpm/tpm0/tpm_version_major` at start. Status: gap.
- **Device firmware:** a tablet directly beneath its device: microcode beneath the cores (`microcode` in `/proc/cpuinfo`), a GPU's VBIOS beneath its node (`/sys/class/drm/card*/device/vbios_version`), a disk's firmware beneath its slab (`/sys/class/nvme/*/firmware_rev`). Backed by: cheap new reads at start. Status: gap.

## 12. Shapes

| Family | Solid | Reason |
|---|---|---|
| Process | tower of cards | [own] its memory, in order |
| Beam | swept band, riser | [own] a bus that leaves its stratum |
| Service endpoint | faceted ball | [own] UML's offered interface, as ADR-303's listening port |
| Client endpoint | square cup | [own] UML's required interface |
| Cloud | polyomino of grid squares | [new] the operator's grid-aligned clouds |
| Local gate | portal | [own] ADR-303's gateway, on the ground |
| Uplink | square frame in the horizon | [new] an opening in the host's boundary |
| Group | rectilinear dais | [new] a floor-grid plate that leaves towers in place |
| Device node | octahedron | [kg] one Platonic solid for a known type |
| Core | square pyramid | [new] #42's form, pointing at what it runs |
| Memory | wide striped card | [own] the card language for physical memory |
| Kernel modules | tower of cards | [own] modules are kernel memory |
| Block device | slab | [own] data at rest lies flat |
| Filesystem | plate with a solid core | [own] SPEC §7's resident core for used space |
| Firmware | tablet | [new] inert, the lowest plate |
| TPM | cube | [new] a chip |

## 13. Not now

One line each; ADR-304 commits to none of them.

- Light pipes, pulses and throughput on buses, beams and holdings: eBPF (SPEC §10).
- Signals between processes: eBPF.
- File I/O per file: eBPF.
- Traffic per endpoint: eBPF.
- Names for endpoints (reverse DNS, provider lists): a lookup that sends data off the host.
- Page cache per file: `mincore` over open files.
- Interrupts per device and core: `/proc/interrupts` names drivers, not nodes; matching needs device polling.
- PCI and USB topology beyond held nodes: device polling.
- TPM PCRs, firmware contents: root.
- The host's routing and filtering rules: nothing in the landscape would hold them.
- A VM guest's processes: not visible from the host.

## 14. The agent's round trip

The operator's example, hop by hop: an agent's process sends a request off the host, the reply returns, and its output reaches the screen through a terminal and the compositor. No hop is lit, since none carries a measured byte count until eBPF.

| Hop | Stratum | Form | Backed by | Status |
|---|---|---|---|---|
| The agent's process (`claude`, a node runtime) | ground | tower of cards | existing read: `stat`, `status`, `maps` | drawn |
| Its connections off the host | ground to horizon | beam with a count, trunk-ruled per endpoint | existing read: `off_host` (ADR-200 `Ends`) | gap (PR #57 sends it) |
| The remote address and port it reached, and the reply on the same socket | sky | service endpoint at a cloud vertex, `tcp 203.0.113.7:443`; two-way marks on the beam | existing read: `/proc/PID/net/tcp` row (ADR-201) | gap (ADR-201 proposed) |
| Its terminal: `/dev/pts/N` held by the agent and its shell, `/dev/ptmx` with `tty-index` N held by konsole | ground | terminal bus, upright rungs | existing reads: `st_rdev`, ptmx `fdinfo` | gap (needs a decision) |
| konsole to kwin (the Wayland socket) and to the session bus | ground | unix buses, plain | existing read: the unix dump (ADR-200) | planned (PR #57; viewer draws demo buses) |
| kwin to the GPU | ground to machine | holding hairline to the `Gpu` octahedron, read-write cones | existing read and static lookup (ADR-201) | gap (ADR-201 proposed) |

The screen beyond the GPU's node is not observed and the path stops there.
