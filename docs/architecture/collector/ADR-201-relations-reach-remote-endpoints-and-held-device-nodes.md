---
contract: adr/v1
kind: decision
verb: change
capability: collection
amends:
  - "ADR-200#decision"
basis:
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
    said: "we don't know where beams go. they just go off to network endpoints. that's what we know"
    via: written session answer, 2026-10-15, to whether an off-host beam should name what it reaches
  - operator: aaronsb
    level: guided
    said: "/dev would be interesting too"
    via: written session message, 2026-10-15
  - operator: aaronsb
    level: guided
    said: "the reminder here is not to do anything extraordinary for collection than we already have tools for. we have to be realistic about time to generate data"
    via: written session message, 2026-10-15
  - operator: aaronsb
    level: directed
    said: "like I said, inspiration. but not untruthful and vibey. real and honest about memory pages and connections etc"
    via: written session message, 2026-10-15
  - evidence: "Live count on Linux 7.2 as an unprivileged user, 2026-10-15: of 14,384 descriptors in 293 readable processes, 709 were character or block device nodes; leaving out majors 1 (memory devices), 4 and 5 (consoles, /dev/tty, /dev/ptmx) and 136-143 (pty slaves) kept 94, on 12 distinct nodes: drm 79, alsa 10, misc 5. A pty master's fdinfo reads tty-index; a DRM descriptor's fdinfo reads drm-driver, drm-client-id and drm-total-vram"
  - evidence: ADR-100
  - upstream: "Linux allocated devices list (Documentation/admin-guide/devices.txt): character major 1 memory devices, 4 and 5 terminals and /dev/tty, /dev/console and /dev/ptmx, 136-143 Unix98 pty slaves, 10 misc (minor 232 kvm, 200 net/tun, 229 fuse), 226 drm; /proc/devices lists the character and block majors the running kernel has registered, by driver name"
  - upstream: "proc_pid_fdinfo(5): flags carries the descriptor's access mode, as ADR-200 already reads for pipe ends; stat(2) through /proc/PID/fd/N returns st_rdev for a device node"
  - precedent: ADR-200
  - precedent: ADR-400
  - precedent: ADR-401
observable:
  - "run: cargo test -p procscape-collector endpoints"
  - "see: with a privileged collector, procscape-collector --dump lists each process's endpoints as protocol, address and port with a count, the endpoint table's size, and each process's device holdings as class, major:minor and mode; no path appears"
  - "see: two processes connected to one remote address and port share one endpoint id; an ssh client shows a service endpoint on port 22, and sshd shows a client endpoint for the address connected to it"
  - "see: kwin_wayland holds the GPU's drm nodes read and write, pipewire holds sound nodes, and a qemu process holds kvm and tun; /dev/null and the session's terminal appear for no process"
  - "see: under --conceal, as a user other than root, no endpoint or holding of another user's process is sent, and an endpoint that only another user's process uses is absent from the table"
  - "run: --dump's timing shows the scan's device fdinfo reads, and the scan's total within a few milliseconds of ADR-200's"
agent:
  name: claude
  model: claude-opus-5-5
status: proposed
date: 2026-10-15
deciders:
  - aaronsb
related: []
---

# ADR-201: Relations reach remote endpoints and held device nodes

## Summary

- **Decided:** From reads it already makes, the collector sends what each process's off-host connections reach and which device nodes it holds. An endpoint is a protocol, a remote address and a remote port, or the remote address alone for a connection accepted on one of the process's own listening ports; endpoints live in one table that every process connected to them shares, and each process carries the endpoints it uses with a connection count. A device holding is a node's class and major:minor with its access mode and a count, never its path; memory devices, consoles and ptys are left out. By default every user's endpoints and holdings go out, as every user's relations do; under `--conceal` only the user's own processes carry them, and an endpoint only other users' processes use is not sent. This changes ADR-200's decision 10, under which no remote address left the collector, and its decision 1, which kept only sockets and FIFOs.
- **Trades away:** Remote addresses and ports of every user's connections reach the viewer, any of the user's processes that connect to the socket, and captures; the endpoint table churns with short connections; no traffic per endpoint; one object per device node, not per physical device; ptys wait for a relation kind of their own.
- **One-way?** No. Collector code and a protocol version bump; reversible in one session now, expensive once captures holding endpoints are kept (SPEC §11).
- **Probes:** *Confident (endpoints):* you wanted the network endpoints as objects up high; is one object per remote address and port, labelled with just that and shared by every process using it, what you meant? *Not confident (conceal):* in the private mode (`--conceal`) you would see only your own programs' remote connections and devices, and an address only another user's program talks to would not appear at all; is that the private view you want?
- **Inversion:** Between sending nothing about the far end (ADR-200's count) and sending each socket as the kernel shows it (addresses, ports, state, one record per socket). The answer sends one shared object per far end and counts per process, and no socket detail.

## Context

ADR-200 counts a process's off-host connections and sends no remote address. ADR-304 gives the landscape a sky where those connections end, and the operator asked for the ends as objects at "their remote ip:port", with nothing claimed beyond what is known: "they just go off to network endpoints. that's what we know". The operator also asked for `/dev`: the descriptor scan already sees every device node a process holds and keeps none of them.

The scan reads every inet table of every namespace and `stat`s every descriptor (ADR-200 decisions 1 and 2). Both answers are in data the collector already holds, within the operator's limit: "not to do anything extraordinary for collection than we already have tools for".

## Decision

1. **Endpoints, from the rows already read.** For each off-host row (ADR-200 decision 9) the collector decodes the remote address, already compared by the off-host test, and the remote port. A row whose local port is one of the same process's listening ports in the same namespace and protocol was accepted from outside: its endpoint is a **client**, keyed by protocol and remote address, since its port is the client's own and changes with every connection. Every other row's endpoint is a **service**, keyed by protocol, remote address and remote port. IPv4-mapped IPv6 addresses are reduced to IPv4 first, as for pairing.
2. **One shared table.** Each distinct key gets an id in the endpoint table, which holds at most 4,096 entries. An endpoint leaves the table when no process's connection uses it. A process carries `endpoints`, its endpoint ids with the number of its connections to each, ordered by count and then id, at most 64; and `endpoints_left`, the number of distinct endpoints past the 64 or not entered because the table was full. The off-host count ADR-200 sends is unchanged and remains the total.
3. **Device holdings, from the `stat` already made.** The scan keeps descriptors whose `stat` says character or block device, by `st_rdev`, and leaves out character majors 1 (memory devices such as `/dev/null` and `/dev/urandom`), 4 and 5 (consoles, `/dev/tty`, `/dev/ptmx`) and 136 to 143 (pty slaves); ptys belong to a terminal relation that is not decided here. For each kept descriptor it reads `fdinfo`'s `flags` for the access mode, as it does for pipe ends. The class comes from the major's driver name in `/proc/devices`, read at start and again when an unknown major appears; a misc node (major 10) or another major shared by unlike devices is named from `/sys/dev/char/MAJ:MIN/uevent`'s `DEVNAME`, read once per new node. Classes: `Gpu` (drm), `Sound` (alsa), `Input`, `Video` (video4linux), `Kvm`, `Tun`, `Fuse`, `Usb` (usb, hidraw), `Block` (any block major) and `Other`.
4. **Holdings merge per node.** A process carries one `Holding { dev, class, count, read, write }` per device node it holds, `dev` its major and minor, `count` its descriptors on the node, and `read` and `write` whether any of them is open for reading or for writing.
5. **Wire.** `PROTOCOL_VERSION` becomes 4. A snapshot carries the endpoint table whole, and each process's endpoints and holdings; a delta carries endpoints added (id and key) and ids removed, and each changed process's endpoints and holdings whole, on scan ticks only, as ADR-200 sends `Ends`. An IPv4 endpoint costs about 10 bytes and an IPv6 one about 22; a holding about 6.
6. **Exposure.** By default every user's endpoints and holdings go out, as ADR-200's default sends every user's relations and ADR-400's every map. An unprivileged local user can already read every connection's addresses, with its uid and inode, in their own network namespace's `/proc/net` tables; the collector adds which process holds each, and the tables of namespaces the user cannot read, such as containers'. Under `--conceal`, by ADR-401's test read stably through the pass, only the user's own processes carry endpoints and holdings, the table holds only endpoints one of them uses, and an endpoint's counts are only theirs. No path, host name or name lookup is sent or made; an endpoint is the address and port the kernel printed. Captures (SPEC §11) will hold remote addresses, under their existing `0600` mode.
7. **Cost.** Endpoints add no reading: a decode and a hash per off-host row. Holdings add one `fdinfo` read per kept device descriptor, about 7 µs each from ADR-200's measured 1,008 reads in 7 ms: under 1 ms for the 94 descriptors counted unprivileged, an estimated few milliseconds privileged at reference scale; and one `/proc/devices` read at start. `--dump` reports both.
8. **Review.** The implementation is a collector change that widens what it sends, so it gets a security review against SPEC §2 before it merges, as ADR-200's did.
9. **Out of scope.** A terminal relation between a pty master and its slaves (`fdinfo`'s `tty-index` against the slave's minor); traffic per endpoint or per device, which needs eBPF; names for endpoints, which would need a lookup that sends data off the host; grouping a device's nodes (a GPU's card and render nodes) by physical device.

## Consequences

### Positive

- The sky ADR-304 adds has real objects: the address and port each connection reaches, shared where processes share them.
- Accepted connections read as clients of a listening port, separate from the services a process uses, with no new read.
- The device nodes a process holds show which processes drive the GPU, sound, input and virtual machines, from the scan's own `stat`.
- Both cost under a few milliseconds per scan.

### Negative

- Every user's remote addresses and ports go to the viewer by default, and with them to any of the user's processes that connects to the socket and to captures.
- Short-lived connections make endpoints appear and leave between scans; a process with many peers past 64 shows only a count for the rest.
- A client endpoint keys on the address alone, so two clients behind one address merge.
- A device class read from `/proc/devices` names a driver, not a product; two GPUs read as two `Gpu` nodes told apart by minor.
- Endpoint addresses in captures make a capture more sensitive than before.

### Neutral

- ADR-200's decision 10 sentence "No path, remote address, remote port or inode travels in either mode" now reads "No path or inode travels"; its decision 1 keeps device nodes as well as sockets and FIFOs.
- The terminal relation for ptys needs a decision of its own: a new relation kind in ADR-200's tray order, from reads the scan already makes.
- ADR-305 draws endpoints, clouds, device nodes and holdings.

## Alternatives Considered

- **Endpoints per socket,** each connection with its own addresses and state. Exact, but thousands of records on a busy host, and nothing in the landscape draws a socket.
- **Endpoints per process only, not shared.** Cheaper to key, but the same far end would appear once per process.
- **Names for endpoints by reverse DNS or a provider list.** Readable, but a lookup sends data off the host, and a name claims more than the kernel reports.
- **Address blocks instead of addresses** (a /24 or /48). Less exposure, but loses the remote address the operator asked to attach to.
- **Device nodes by path.** Readable (`/dev/dri/card1`), but a path is a name the collector would carry from another user's mount namespace; major:minor and class say the same about the hardware.
- **Grouping a device's nodes by its sysfs parent** (a GPU's card and render nodes as one device). Closer to the hardware, at one `readlink` per new node and a hardware address on the wire; left until a single node per device reads wrong in the landscape.
- **Keeping memory devices and terminals.** `/dev/null` alone is held by most processes and says nothing about them.
