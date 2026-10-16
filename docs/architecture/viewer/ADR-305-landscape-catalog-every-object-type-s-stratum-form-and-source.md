---
contract: adr/v1
kind: spec
capability: rendering
decided_by: ADR-304
considered:
  - operator: aaronsb
    said: "I reviewed the docs focusing mostly on the diagrams. In particular adr 307 was the most useful. They captured my intentions quite well, since a lot of this was discussed in previous sessions. Id say accept."
    via: "session message, 2026-10-15, after the operator read the draft records remotely, focusing on their diagrams; it answers the reading list of ADR-314, ADR-312, ADR-310 and ADR-304 to ADR-307 (PRs #99, #85, #74 and #62)"
  - operator: aaronsb
    said: "All on the reading list (Recommended)"
    via: "the operator's choice in a session question, 2026-10-15, 'Which records should I accept?', over 'Only the #62 strata set (304–307)'. The option labels and descriptions were written by the agent; the chosen one read: 'ADR-314 routing, ADR-312 camera/walk, ADR-310 control panel, and ADR-304–307 strata/catalog/inspector (#62). Merge each PR; close the ramp-sheet PR #75 as superseded by ADR-314.' The operator was remote"
status: accepted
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

**Common rules** (ADR-304 decision 8): a hairline is 1.5 px in the holding process's category colour at 40%, full when selected [own, SPEC §12], except that off-host lines are steel (ADR-315); edges are the face colour × 0.45 [own, from kg]; neutral objects take the steel of ADR-303's gateway, `#9aa6b2` [own]; a count steps an object's size by doubling, 1 + 0.25 × ⌊log₂ n⌋ up to 2 [own, ADR-303]; an object whose source has emptied holds 5 s before it goes [own, ADR-303]; nothing moves or glows without a measured counter.

## 1. What is drawn today

One line each; none changes under ADR-304 except the off-host terminal.

| Element | Stratum | Status |
|---|---|---|
| Tower of memory cards, volume rule, broken cards, stable slots | ground | drawn |
| Card roles, marks, lids, labels | ground | drawn |
| Family hulls and their labels | ground | drawn |
| Floor grid, upper-floor slabs | ground | drawn |
| Selection outline, legend | ground, screen | drawn |
| Details panel: process facts, the memory section's role bar and role rows | screen | drawn |
| Details panel: address-space strip and region table (SPEC §15) | screen | planned (SPEC §15) |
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
6. **Sky endpoints and clouds** (§4): rows already read; waits for ADR-202's acceptance and its security review.
7. **Device nodes and holdings** (§7): the scan's own `stat` and a static lookup, also ADR-202.
8. **Local gates and uplinks** (§5): small sysfs reads, independent of process data.
9. **Groups on daises** (§6): one small read per new process; needs the ground to spread (ADR-304 decision 11) first.
10. **Terminal relation for ptys** (§7): the scan's `stat` and one cheap `fdinfo` read per `/dev/ptmx` descriptor; needs its own decision.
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

- **Beam.** Stratum: ground to horizon. Form: a stub and a riser, one light steel line of constant width on screen, 1.5 px for one connection stepping by ADR-303's doubling rule to 3 px (ADR-315) [own, ADR-304's hairline in the sky's steel]. The stub leaves the +z face at mid-height in the slot 0.3 past the +x end of the terminal row (the face's middle with no terminals), runs along +z to the riser spot's depth, then along x to the spot. Where its run along x passes over a taller end-piece of the row, in front of a wide tower, it first climbs in its slot, where no end-piece stands, 0.2 out from the face, to 0.1 over the row's tallest end-piece. The riser climbs straight from the spot through its collar at the horizon. No band, bus colour, dots, marks or lanes: every off-host connection is a two-way socket. Selected, it turns the selection colour and draws 1 px wider. Semantics: this process has connections off the host, this many. Connects: tower below, collar above. Backed by: existing read, `off_host` per process (ADR-200 `Ends`), each relations scan. Inspect: off-host count, endpoints with counts, `+N` past the cap, connections on local bridges. Status: drawn as the single band (PR #101); redrawn as a steel line with its fan, and the inspector's endpoints, in PR #118 (ADR-315).
- **Fan.** Stratum: horizon to sky. Form: one steel curve per endpoint, 1.5 px, from the collar's centre to the endpoint's vertex: a cubic whose control points lie a third of the rise above the collar and a third below the endpoint, so it leaves the collar straight up and meets the endpoint from straight below (ADR-315) [own, ADR-304's hairline in the sky's steel]. Backed by: existing read, the process's endpoint ids (ADR-202). Status: drawn in PR #118.
- **Service endpoint.** Stratum: sky. Form: a ball, an icosahedron subdivided once, 0.6 across, at a cloud vertex, its size stepping with its connections [own, ADR-303's listening ball: a remote port offers a connection]. Colour: steel; an endpoint has no category. Semantics: a remote protocol, address and port that processes here are connected to; nothing about what serves it. Label: `tcp 203.0.113.7:443`, within 45 of the camera. Connects: fans from beams. Backed by: existing read, remote address and port in `/proc/PID/net/{tcp,tcp6,udp,udp6}` per namespace (ADR-202), each relations scan; privilege as ADR-200. Inspect: protocol, address, port, its processes with connection counts, first seen. Status: drawn in PR #118 (ADR-202 accepted).
- **Client endpoint.** Stratum: sky. Form: a square cup, mouth up [own, UML's required interface, ADR-303's alternative]; steel. Semantics: a remote address connected to a port served on this host, by whichever process holds the accepted socket; the client's own port changes with every connection and is not kept. Label: `client 198.51.100.20 → tcp/22`. Backed by: existing read, as above; a row whose local address and port match a listening row in the same namespace (ADR-202). Inspect: address, the local port it reached, the serving processes, counts. Status: drawn in PR #118; its label's arrow is drawn `->`, which the panel font has.
- **Cloud.** Stratum: sky deck at 18·(F+5). Form: a polyomino of whole 4.8 grid squares on the floor grid's axes, flat, fill 0.06 and edge × 0.45, steel [new; fill from kg]; each square ruled at 1.2 with nine interior vertices for endpoints [new]. Semantics: one cloud key value (today a remote port), its squares the active square-key values (address blocks, /24 or /48). Rules: ADR-304 decision 5 (grows at its edge, a square leaves after 60 s idle, never splits, never drifts). Backed by: existing read, derived in the viewer from the endpoint table. Inspect: key, squares with their blocks, endpoint and connection totals. Status: drawn in PR #118.

## 5. Networks on this host

![Networks family sheet: gates at the ground's +x edge, uplinks at the horizon, container and VM links](figures/ADR-305-networks.svg)

- **Local gate.** Stratum: ground, in a row one cell beyond the +x edge. Form: ADR-303's portal, two posts 0.6 thick and a lintel, 6 wide and 8 tall, steel [own]; a bridge that is down is drawn translucent, as a broken card's join [own]. Semantics: a network joining namespaces on this host (docker, podman, a libvirt network). Label: name and subnet. Backed by: cheap new read, `/sys/class/net/*/{type,operstate,bridge,master}` each relations scan (about 20 interfaces × 5 files, under 1 ms) and the host's `/proc/net/route` (one file) for the subnet; unprivileged. Inspect: name, state, subnet, attached containers and VMs, byte rates from `/proc/net/dev`. Status: gap.
- **Local-network link.** Stratum: ground. Form: a network bus routed by ADR-301 from a process to its bridge's gate [own]. Semantics: this process has this many connections whose remote address lies in the bridge's subnet. Backed by: existing read, the off-host rows ADR-200 reads, tested against the bridges' subnets from the host's route tables (ADR-202's bridged counts), each relations scan. A container's or VM's processes converge on their gate. Status: gap.
- **Gate holdings:** a qemu process's `Tun` holding (ADR-202) shows it drives a tap; which bridge the tap is on is not read, and the VM reaches its gate only by its bridged connections.
- **Uplink.** Stratum: horizon, above the gates' row. Form: a square frame 4.8 across lying in the horizon's plane, posts 0.3, steel, its open middle the way out [new, after ADR-303's grommet]. Semantics: a physical interface. Backed by: cheap new read, `/sys/class/net` (an interface with a `device` link) each scan, and `/proc/net/dev` bytes each tick (about 10 µs); its edge brightens with measured bytes per second, the only light in the sky. Inspect: name, state, speed, rx and tx rates. Status: gap.
- **Bridged physical interface:** an uplink standing at the horizon above its bridge's gate rather than in the free row (ADR-304 decision 2). Backed by: `/sys/class/net/<if>/master`.
- **Tunnel interface** (tun, WireGuard, Tailscale): an uplink drawn with a dashed frame, virtual; connections routed into it are off-host and rise. Backed by: `/sys/class/net/<if>/type` and the absence of a `device` link.
- **Loopback:** no object; local buses are its traffic.
- **The host's routing and filtering:** not drawn; see §13.

## 6. Groups

![Groups family sheet: daises under units, containers and VMs](figures/ADR-305-groups.svg)

- **Dais.** Stratum: ground. Form: a rectilinear plate 0.05 tall under its members' cells, padded 1.2 and snapped to the grid, fill 0.06 and edge × 0.45 [new; fill from kg]; towers stand through it unmoved. Colour: steel. Semantics: these processes share one cgroup (a systemd unit or scope). Members cluster by SPEC §8's linking rule (within one grid step), and a cluster of 2 or more gets a dais, where §8 gives a hull to 3 or more, since a unit of a service and one helper is common; one label per dais at hull-label distances. Backed by: cheap new read, `/proc/PID/cgroup` once at a process's first scan (about 8 µs; about 8 ms once for 1,000 at start), world-readable; `memory.current` of each drawn dais's cgroup each scan (about 2 µs each). Inspect: unit or scope path, members, memory now. Status: gap.
- **Container.** A dais whose members share pid and mount namespaces other than PID 1's; its runtime and short id come from the cgroup path (`docker-<id>.scope`, `libpod-<id>.scope`). Form: a dais with a second rim 0.3 inside the first [new]. Backed by: cheap new read, `stat` of `/proc/PID/ns/{pid,mnt}` per process at its first scan (ptrace-read, as ADR-200 reads `ns/net`). Inspect: runtime, id, namespaces, link to its gate. Status: gap.
- **VM.** The dais of a `machine-qemu…` scope around a qemu process that holds a `Kvm` node (ADR-202). Form: a container's dais [new]. Label: guest name from the command line's `-name guest=`. Inspect: guest name, thread count (existing read), the largest anonymous mapping marked inferred to be guest memory, gate; vCPU threads by name only for the selected process (`/proc/PID/task/*/comm`, the focus tier). Status: gap. The guest's inside is not observable from the host and is not drawn.
- **Login session:** a `session-N.scope` dais by the same rule.
- **User:** no form; the legend filters by user [kg]. Backed by: existing read (uids). Status: gap.
- **Namespaces:** shown in the inspector of a process or container. Backed by: existing read (`ns/net`, `ns/user`) and the cheap reads above.

## 7. Device nodes and terminals

![Devices family sheet: device nodes in the machine stratum, holdings from processes, the terminal relation](figures/ADR-305-devices.svg)

- **Device node.** Stratum: machine. Form: an octahedron 1.2 tall, one per node (major:minor), nodes of one class side by side on a class plate, size stepping with holders [kg Platonic solid per type]. A node whose hardware is drawn deeper (a disk's block or NVMe node, a TPM's node) has no octahedron: its holders' hairlines end at the disk's slab or the TPM's cube (ADR-304 decision 2). Colour: the category its class maps to: `Gpu` graphics, `Sound` and `Video` media, `Input` and `Usb` devices, `Kvm` services, `Tun` network, `Fuse` storage, `Other` other [own palette]. Semantics: a device node processes hold open. Backed by: existing read plus a cheap static lookup (ADR-202): the scan's `stat` gives `st_rdev`, `/proc/devices` names the driver (drm, kfd and accel are `Gpu`; video4linux and media `Video`; usb_device, hidraw and usbmon `Usb`; nvme and nvme-generic `Block`); each relations scan. Other users' sound, video, input and USB holdings arrive only as a count (ADR-202). Inspect: class, major:minor, holders with their access modes. Status: gap (ADR-202 proposed).
- **Holding.** Stratum: ground to machine. Form: a hairline from the holder's riser spot to the node, with no mark for access mode: no notation used here confirms which end means read and which write (ADR-302 left it open), so the mode is in the inspector [own hairline]. Backed by: existing read, `fdinfo` flags (ADR-202). Trivial nodes (`/dev/null`, consoles, ptys) are never drawn. Status: gap.
- **Terminal relation (pty).** Stratum: ground. Form: a bus of a new kind between the master's holder (a terminal emulator) and each holder of the slave, with upright rungs as its pattern (the one shader pattern no kind uses) and two-way marks [own patterns, new kind]. Backed by: a slave's `st_rdev` minor gives its index (existing read, the scan's `stat`); a `/dev/ptmx` descriptor's `fdinfo` gives `tty-index`, a cheap new read of tens of descriptors per scan, since ADR-202 leaves major 5 out of holdings (checked live: konsole's masters read `tty-index` 0 to 18). Status: gap; needs a decision adding a `Terminal` kind to ADR-200's tray order.
- **Other descriptor kinds** (eventfd, epoll, signalfd, timerfd, inotify, io_uring, POSIX message queues): gap; ADR-200 leaves them out, and each would need a relation decision.

## 8. Cores and scheduling

![Machine family sheet: cores, the memory card, kernel modules](figures/ADR-305-machine.svg)

- **Core.** Stratum: machine. Form: a square pyramid, base 2.4 and height 2.4, apex up toward the processes it runs [new, after #42's pyramids]; SMT siblings share a core plate, cores a package plate. Colour: steel, brighter with its busy share [new]. Backed by: cheap new read, `/sys/devices/system/cpu/cpuN/topology` once at start (under 1 ms), `/proc/stat` each tick (measured: about 5 KB with 32 CPUs, a median of 26 µs a read in a loop, 105–181 µs as the collector's tick times it under load). Inspect: CPU number, siblings, busy share, processes last run on it. Status: drawn (#42): the pyramids on core and package plates on the stratum's slab, centred on the ground's footprint at each full layout; the brightness ramps steel from 0.06 to 1.3 of its light in linear light, idle to fully busy, wider than this sheet's, so a load reads under the scene's lighting; the floor would shade the whole stratum, so its parts take no shadow.
- **Core line.** Stratum: ground to machine. Form: a hairline from the riser spot to the apex [own hairline]. Semantics: the CPU the process's main thread last ran on (`/proc/PID/stat` field 39 describes the thread-group leader), drawn while that thread is running (state R) or the process is selected; a process whose main thread sleeps while its workers run draws none. Backed by: existing read of `/proc/PID/stat` each tick, field 39 parsed and sent in `ProcessStats` (protocol 6). Per-thread lines for every process would need `/proc/PID/task/*/stat`, a read per thread each tick, a cost to measure; for the selected process only, below. Status: drawn (#42), one retained gizmo rebuilt at most once a tick (about every tick on a live host, since the cores' load moves with it) and never per frame; the selected process's line follows the selection within a tick, since the link sends it.
- **Threads of the selected process** on several cores: one line per thread's core. Backed by: cheap new read, `/proc/PID/task/*/stat` for the focused process only, about once a second (the focus tier). Status: planned (#42).
- **Affinity:** the allowed cores outlined at their base, for the selected process. Backed by: existing read, `Cpus_allowed_list` in `status`. Status: planned (#42).

## 9. Memory and the kernel

- **Memory card.** Stratum: machine. Form: one wide card per NUMA node, 9.6 square and 1.2 tall, striped by measured share: anonymous pages (`AnonPages`) writable, page cache (`Cached` less `Shmem`) read-only, `Shmem` shared, kernel (`Slab`, `KernelStack`, `PageTables`) kernel, the zswap pool (`Zswap`, compressed swapped pages held in RAM) steel, free (`MemFree`) guard, in role colours [own card and role colours]; and a translucent stripe for `MemTotal` less all of these, labelled unaccounted [own, the broken card's join]. On the reference host on 2026-10-15 the listed shares other than zswap left 21.6 GB of 127 GB, 18.5 GB of it zswap, so the pool and the remainder are drawn rather than hidden. Semantics: where physical memory is now, and how much of it the counters do not place. Backed by: cheap new read, `/proc/meminfo` (or `/sys/devices/system/node/nodeN/meminfo`) each tick, about 20 µs. Inspect: each share in bytes, swap slots used, `Zswapped`. Status: gap.
- **Swap in use:** on the swap area in storage (§10), what lies on the device (used slots less `Zswapped`) is solid, and slots whose pages zswap holds in RAM are drawn as outline only, labelled slots allocated. Backed by: cheap new read, `/proc/swaps` each scan and `Zswapped` from `/proc/meminfo`; per process, `VmSwap` (existing read, `status`), which counts both.
- **Page cache per file:** not now.
- **Kernel modules.** Stratum: machine. Form: one tower of cards, a card per loaded module sized by the volume rule, tinted by the category rules applied to the module's name (`amdgpu` graphics, `nvme` storage) [own]. Backed by: cheap new read, `/proc/modules` each scan (about 100 µs; sizes and use counts readable unprivileged). Inspect: module, size, users. Status: gap.
- **Kernel threads:** towers on the ground today [own]; drawn.

## 10. Storage

![Storage family sheet: disks, holder stacks, filesystems, swap, links for the selected process](figures/ADR-305-storage.svg)

- **Block device.** Stratum: storage. Form: a wide slab, its footprint from capacity under the volume rule's γ = ⅓ and 0.6 thick, the storage colour drawn toward the floor as buses are [own]. Partitions are stripes across its top by size share [own card stripes]. Backed by: cheap new read, `/sys/block/*/{size,removable,queue/rotational,holders,slaves}` at start and when `/proc/partitions` changes (one file checked each scan); `/proc/diskstats` each tick (about 10 µs) for a glow at its base by sectors per second, as the fault glow [own]. Inspect: name, model class, size, partitions, read and write rates. Status: gap.
- **Holder stack** (device-mapper, LVM, LUKS, md RAID): a slab standing on the slabs it is built from, spanning them [new]. Backed by: the same `holders` and `slaves` links, and `dm/name`. Status: gap.
- **Filesystem.** Stratum: storage, on top of its stack, or in the machine for tmpfs and zram; a network filesystem in storage drawn as remote, a dashed edge, since its sockets are kernel-held and nothing rises from it; a FUSE filesystem in storage marked process-backed with a hairline to its daemon; an overlay on its upper layer's filesystem; pseudo filesystems not drawn (ADR-304 decision 2). Form: a plate 0.3 thick, its used share a solid core and the rest translucent [own, SPEC §7's resident core]. Label: up to three mount points and `+N`; a network filesystem's source (`server:/path`) from mountinfo. Backed by: cheap new read, the collector's `/proc/self/mountinfo` when it changes (signalled by `poll`), `statfs` per block-backed mount each scan (about 2 µs each). Inspect: type, mount points, used and free. Status: gap.
  - **Memory filesystems on the storage slab, for now** (a deliberate deviation from ADR-304 decision 2 and the placement above). Until the machine stratum's objects are drawn (§9), tmpfs and ramfs stand in a row on the storage slab, in front of the disks, so they can be seen and selected at all; a file link to one runs down past the machine stratum to them. They move to the machine stratum when it is drawn, and that ends this deviation. Read it as intended, not as drift.
  - **Container overlays: one `overlay ×N` plate per host filesystem.** An overlay stands on its upper layer's filesystem; many containers on one host filesystem draw as one plate labelled `overlay ×N`, its size stepped by the count (the common rules' doubling step, as hulls show `family ×N`), and the host filesystem's panel lists the overlays and their mount points. Status: planned, GH #141; until then each overlay is its own small plate and those that do not fit overflow into the row of filesystems that stand on nothing named.
- **Swap area:** a slab on its device or, for a swap file, on its filesystem; data on the device solid, zswapped slots as outline. Backed by: cheap new read, `/proc/swaps`, `Zswapped`. Status: gap.
- **File link** (selected process only): a hairline from the riser spot to each filesystem holding its open files, with the count. Backed by: existing read, `st_dev` from the scan's `stat` of each descriptor; ADR-200 keeps only sockets and FIFOs, so keeping it for the focused process needs a small extension of ADR-200 decision 1. Status: gap.
- **Mapped-file link** (selected process only): a hairline from each file-backed card to its filesystem. Backed by: existing read, each region's device in `maps`, already on the wire. Status: gap.

## 11. Firmware

![Firmware family sheet: plates on bedrock, each device's firmware beneath it](figures/ADR-305-firmware.svg)

- **System firmware.** Stratum: bedrock. Form: a tablet 4.8 square and 0.3 thick, steel [new]. Label: vendor, version and date. Backed by: cheap new read, `/sys/class/dmi/id/{bios_vendor,bios_version,bios_date,board_name}` once at start; serial numbers need root and are not read. Inspect: vendor, version, date, board. Status: drawn (PR #112).
- **EFI variables (NVRAM):** a tablet 2.4 square at one variable, stepping with the variable count by ADR-303's doubling rule up to 4.8 at 16 or more [new size]. A host that booted through EFI but whose `efivarfs` cannot be listed draws the tablet at its first step, labelled not listed; a host without EFI draws none. Backed by: cheap new read, a listing of `/sys/firmware/efi/efivars` at start (123 here); contents are not read. Inspect: the count. Status: drawn (PR #112).
- **TPM:** a cube 1.2 across, steel [new]; a process holding the TPM's node draws its holding to the cube. Backed by: cheap new read, `/sys/class/tpm/tpm0/tpm_version_major` at start. Inspect: the major version. Status: the cube is drawn (PR #112); the holding waits for device holdings (§7).
- **Device firmware:** a tablet 2.4 square [new size] directly beneath its device: microcode beneath the cores (`microcode` in `/proc/cpuinfo`, distinct revisions), a GPU's VBIOS beneath its node (`/sys/class/drm/card*/device/vbios_version`), a disk's firmware beneath its slab (`/sys/class/nvme/*/firmware_rev`, by controller; the controller's `serial` beside it is world-readable and not read). Backed by: cheap new reads at start. Inspect: device and revision. Status: drawn (PR #112), but not yet beneath its device: no core, GPU node or disk slab is drawn, so each tablet stands in one row along x on bedrock under the floor's centre, microcode, the NVMe controllers and the GPUs, then the system firmware, the EFI variables and the TPM, and names the device it belongs beneath for the column once that device is drawn.
- **Cost, measured** with `procscape-collector --dump` on the reference host on 2026-10-15: every read above once at start in about 0.4 ms (15 files and listings), and 209 bytes in each snapshot. Every file read is world-readable, and the collector refuses one whose mode is not, so the firmware is sent in every mode, `--conceal` included.

## 12. Shapes

| Family | Solid | Reason |
|---|---|---|
| Process | tower of cards | [own] its memory, in order |
| Beam | steel line, riser and fan | [own] ADR-304's hairline, in the sky's steel (ADR-315) |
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
| Its connections off the host | ground to horizon | line with a count, one curve per endpoint (ADR-315) | existing read: `off_host` (ADR-200 `Ends`) | drawn (PR #101, as a line in PR #118) |
| The remote address and port it reached, and the reply on the same socket | sky | service endpoint at a cloud vertex, `tcp 203.0.113.7:443`, reached by the beam's fan curve | existing read: `/proc/PID/net/tcp` row (ADR-202) | drawn (PR #118) |
| Its terminal: `/dev/pts/N` held by the agent and its shell, `/dev/ptmx` with `tty-index` N held by konsole | ground | terminal bus, upright rungs | existing read (`st_rdev`) and a cheap new read (ptmx `fdinfo`) | gap (needs a decision) |
| konsole to kwin (the Wayland socket) and to the session bus | ground | unix buses, plain | existing read: the unix dump (ADR-200) | planned (PR #57; viewer draws demo buses) |
| kwin to the GPU | ground to machine | holding hairline to the `Gpu` octahedron; read-write in its inspector | existing read and static lookup (ADR-202) | gap (ADR-202 proposed) |

The screen beyond the GPU's node is not observed and the path stops there.
