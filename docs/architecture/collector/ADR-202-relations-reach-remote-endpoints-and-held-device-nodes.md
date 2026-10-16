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
  - upstream: "OpenSSH sshd.c: the child serving a connection closes the listening sockets (close_listen_socks) and execs sshd-session, so the process holding an accepted socket holds no LISTEN socket; fork-per-connection servers and systemd socket activation with Accept=yes behave alike. Read by the reviewing skeptic agent on 2026-10-15, not by this record's author"
  - evidence: "Review of this record's first draft by a skeptic agent, 2026-10-15: the client test missed sshd; libvirt guests and unreadable namespaces counted as off-host would put local VMs and containers in the sky; a client's cloud needed a port that was not sent; device holdings of other users exposed microphone, camera and input use"
  - precedent: ADR-200
  - precedent: ADR-303
  - precedent: ADR-400
  - precedent: ADR-401
observable:
  - "run: cargo test -p procscape-collector endpoints"
  - "see: with a privileged collector, procscape-collector --dump lists each process's endpoints as protocol, address and port with a count, the endpoint table's size, and each process's device holdings as class, major:minor and mode; no path appears"
  - "see: two processes connected to one remote address and port share one endpoint id; an ssh client shows a service endpoint on port 22"
  - "see: a libvirt guest's connections count toward virbr0 and send no endpoint; sshd-session's accepted socket gives a client endpoint keyed by the address and tcp/22"
  - "see: kwin_wayland holds the GPU's drm nodes read and write, pipewire holds sound nodes, and a qemu process holds kvm and tun; /dev/null and the session's terminal appear for no process"
  - "see: under --conceal, as a user other than root, no endpoint or holding of another user's process is sent, and an endpoint that only another user's process uses is absent from the table"
  - "see: without --conceal, another user's process holding a sound or input node is not named; the node carries a count of other users' holders"
  - "run: --dump's timing shows the scan's device fdinfo reads, and the scan's total within a few milliseconds of ADR-200's"
agent:
  name: claude
  model: claude-opus-5-5
considered:
  - operator: advisor
    said: "Yes: one object per remote address and port, labelled only with protocol, address and port, shared by every process connected to it."
    via: skeptic subagent (claude-opus-5-5) as advisor during the operator's overnight /goal run, 2026-10-15, judging the operator's quoted intent
    covers: [endpoints]
  - operator: advisor
    said: "Yes, provisional: under --conceal only my own processes' endpoints and devices are sent, and an address only another user's process uses does not appear."
    via: skeptic subagent (claude-opus-5-5) as advisor during the operator's overnight /goal run, 2026-10-15, judging the operator's quoted intent
    covers: [conceal]
  - operator: aaronsb
    said: "Default mode should be the users own, and then it can be invoked for full system awareness"
    via: chat in the strata session, 2026-10-15; no figure shown (exposure, not a visual); first answer to the default probe
  - operator: aaronsb
    said: "There's a lot of decisions to hold in my head and if we recorded the opposite then we follow the plan we settled"
    via: chat in the strata session, 2026-10-15; no figure shown (exposure, not a visual); told the record sends every user's data by default
  - operator: aaronsb
    said: "Generally, the convention for tools is you can run them non sudo and they're user scoped and then with sudo they become system scoped (generally)"
    via: chat in the strata session, 2026-10-15; no figure shown (exposure, not a visual); an unprivileged run reads only the user's own descriptors (ADR-200 decision 7), so this record's decision 7 every-user default applies to a privileged run, which matches this convention
    covers: [default, conceal]
status: accepted
date: 2026-10-15
deciders:
  - aaronsb
related: []
---

# ADR-202: Relations reach remote endpoints and held device nodes

## Summary

- **Decided:** From the tables and descriptors ADR-200's scan reads, the collector sends what each process's connections off the host reach, which of its connections stay on a local virtual network, and which device nodes it holds. An endpoint is a **service** (protocol, remote address and remote port) or, for a connection accepted on a port some process in the namespace listens on, a **client** (protocol, remote address and the local port it reached); endpoints live in one table that every process connected to them shares. A connection whose remote address lies in a local bridge's subnet is not an endpoint: it counts toward that bridge, which the collector also sends. A device holding is a node's class and major:minor with its access mode and a count, never its path; memory devices, consoles and ptys are left out. By default every user's endpoints go out, as every user's relations do, while other users' holdings of sound, video, input and USB nodes are withheld and only counted; under `--conceal` only the user's own processes carry either. This changes ADR-200's decisions 1, 2, 9 and 10.
- **Trades away:** Remote addresses and ports of every user's connections reach the viewer, any of the user's processes that connect to the socket, and captures; the endpoint table churns with short connections; a bridge whose subnet overlaps another network misplaces some connections; no traffic per endpoint; one object per device node, not per physical device; which other users' processes use the microphone, camera, input devices or USB is not shown even by default; ptys wait for a relation kind of their own.
- **One-way?** No. Collector code and a protocol version bump; reversible in one session now, expensive once captures holding endpoints are kept (SPEC §11).
- **Probes:** *Confident (endpoints):* you wanted the network endpoints as objects up high; is one object per remote address and port, labelled with just that and shared by every process using it, what you meant? *Not confident (conceal):* in the private mode (`--conceal`) you would see only your own programs' remote connections and devices, and an address only another user's program talks to would not appear at all; is that the private view you want? *Not confident (default):* without `--conceal`, every user's remote addresses go out, as their memory maps already do under ADR-400; should other users' remote addresses go out by default, or only when you ask for them?
- **Inversion:** Between sending nothing about the far end (ADR-200's count) and sending each socket as the kernel shows it (addresses, ports, state, one record per socket). The answer sends one shared object per far end and counts per process, and no socket detail.

## Context

ADR-200 counts a process's off-host connections and sends no remote address. ADR-304 gives the landscape a sky where those connections end, and the operator asked for the ends as objects at "their remote ip:port", with nothing claimed beyond what is known: "they just go off to network endpoints. that's what we know". The operator also asked for `/dev`: the descriptor scan sees every device node a process holds and keeps none of them.

ADR-200's scan reads every inet table of every namespace it can and `stat`s every descriptor (its decisions 1 and 2, collected in PR #57). Both answers are in that data, within the operator's limit: "not to do anything extraordinary for collection than we already have tools for". Local networks must not reach the sky: "a container network ( docker /podman) or kvm infrastructure (hosts, networks) need representation that doesn't ascend to the sky".

## Decision

1. **Which rows are endpoints.** Every off-host row (ADR-200 decision 9) is classified once more:
   - **Local network:** a row whose remote address lies in the subnet of a local bridge (a docker or podman bridge, a libvirt network), from the host's `/proc/net/route` and `/proc/net/ipv6_route` and `/sys/class/net/*/bridge`. It is no endpoint: the process carries a count per bridge instead (decision 3). A guest's or container's address that ADR-200 calls off-host, because its namespace is unreadable or is a VM's, lands here.
   - **Client:** a row whose local address and port match a listening row (a TCP `LISTEN` row, or an unconnected UDP row bound to that address and port) in the same namespace's table, whoever holds it. The remote is a client of a port served here: sshd-session, a fork-per-connection server and a socket-activated service hold the accepted socket but no listening one. Its endpoint is keyed by protocol, remote address and the local port reached; the client's own port changes with every connection and is not kept.
   - **Service:** every other off-host row, keyed by protocol, remote address and remote port.

   The collector decodes the remote address of these rows only, after the off-host test has compared it as printed. IPv4-mapped IPv6 addresses are reduced to IPv4 first, as for pairing.
2. **One shared table.** Each distinct key gets an id in the endpoint table, which holds at most 4,096 entries; an endpoint leaves it when no connection uses it. A process carries `endpoints`, its endpoint ids with the number of its connections to each, ordered by count and then id, at most 64; and `endpoints_left`, the number of distinct endpoints past the 64 or not entered because the table was full. ADR-200's `off_host` count becomes the service and client connections only.
3. **Local networks.** The collector sends each bridge on the host as `Bridge { index, name, subnets, up }` from `/sys/class/net` (an interface with a `bridge` directory), its `operstate`, and its routes, each relations scan; a process carries `bridged`, its connections per bridge index. Interface names and subnets are readable by every local user.
4. **Device holdings, from the `stat` the scan already makes.** The scan keeps descriptors whose `stat` says character or block device, by `st_rdev`, and leaves out character majors 1 (memory devices such as `/dev/null` and `/dev/urandom`), 4 and 5 (consoles, `/dev/tty`, `/dev/ptmx`) and 136 to 143 (pty slaves); ptys belong to a terminal relation not decided here, which would add an `fdinfo` read per `/dev/ptmx` descriptor. For each kept descriptor it reads `fdinfo`'s `flags` for the access mode, as it does for pipe ends. The class comes from the major's driver name in `/proc/devices`, read at start and again when an unknown major appears, since most majors are allocated at boot; a misc node (major 10) is named from `/sys/dev/char/10:N/uevent`'s `DEVNAME`, read once per new node. Classes by driver name: `Gpu` (drm, kfd, accel), `Sound` (alsa), `Input` (input), `Video` (video4linux, media), `Kvm`, `Tun`, `Fuse`, `Usb` (usb_device, hidraw, usbmon), `Block` (any block major, and the NVMe character nodes nvme and nvme-generic), `Tpm` (tpm, tpmrm) and `Other`.
5. **Holdings merge per node.** A process carries one `Holding { dev, class, count, read, write }` per device node it holds, `dev` its major and minor, `count` its descriptors on the node, and `read` and `write` whether any of them is open for reading or for writing.
6. **Wire.** `PROTOCOL_VERSION` advances. A snapshot carries the endpoint table and the bridges whole, and each process's endpoints, bridged counts and holdings; a delta carries endpoints added (id and key) and ids removed, changed bridges, and each changed process's endpoints, bridged counts and holdings whole, on scan ticks only, as ADR-200 sends `Ends`. An IPv4 endpoint costs about 12 bytes and an IPv6 one about 24; a holding about 6.
7. **Exposure.** By default every user's endpoints and bridged counts go out, as ADR-200's default sends every user's relations and ADR-400's every map. An unprivileged local user can already read every connection's addresses, with its uid and inode, in their own network namespace's `/proc/net` tables; the collector adds which process holds each, and the tables of namespaces the user cannot read, such as containers'. Device holdings of other users' processes in the `Sound`, `Video`, `Input` and `Usb` classes are withheld even by default, since they say who is using a microphone, a camera, the keyboard or a security key; each such node carries only a count of other users' holders. Other classes go out for every user, so a VM's `Kvm` and `Tun` holdings show when libvirt runs it as its own user. Under `--conceal`, by ADR-401's test read stably through the pass, only the user's own processes carry endpoints, bridged counts and holdings, the table holds only endpoints one of them uses, and an endpoint's counts are only theirs. No path, host name or name lookup is sent or made; an endpoint is the address and port the kernel printed. Captures (SPEC §11) will hold remote addresses, under their existing `0600` mode.
8. **Cost.** Endpoints add a decode and a hash per off-host row, and a subnet test against the bridges' few routes. Bridges add `/sys/class/net` and two route tables per scan, under 1 ms. Holdings add one `fdinfo` read per kept device descriptor, about 7 µs each from ADR-200's measured 1,008 reads in 7 ms: under 1 ms for the 94 descriptors counted unprivileged, an estimated few milliseconds privileged at reference scale; and one `/proc/devices` read at start. `--dump` reports each.
9. **Review.** The implementation widens what the collector sends, so it gets a security review against SPEC §2 before it merges, as ADR-200's did.
10. **Out of scope.** The terminal relation between a pty master and its slaves; traffic per endpoint or per device, which needs eBPF; names for endpoints, which would need a lookup that sends data off the host; grouping a device's nodes (a GPU's card and render nodes) by physical device.

## Consequences

### Positive

- The sky ADR-304 adds has real objects: the address and port each connection reaches, shared where processes share them.
- Accepted connections read as clients of the port they reached, whichever process serves them, with no new read.
- Containers and VMs stay on the ground, at their bridge's gate, as the operator asked.
- The device nodes a process holds show which processes drive the GPU, sound, input and virtual machines, from the scan's own `stat`.
- Everything new costs under a few milliseconds per scan.

### Negative

- Every user's remote addresses and ports go to the viewer by default, and with them to any of the user's processes that connects to the socket and to captures.
- Holdings of GPU, KVM, tun, FUSE and block nodes by other users' processes go out by default.
- Short-lived connections make endpoints appear and leave between scans; a process with many peers past 64 shows only a count for the rest.
- A client endpoint keys on the address and the port reached, so two clients behind one address merge.
- A bridge subnet that overlaps a routed network misclassifies those remote addresses as local; a remote address outside every bridge reached through a VM's NAT reads as off-host.
- A device class read from `/proc/devices` names a driver, not a product; two GPUs read as two `Gpu` nodes told apart by minor.
- Endpoint addresses in captures make a capture more sensitive than before.

### Neutral

- ADR-200 changes: decision 1 keeps device nodes as well as sockets and FIFOs; decision 2's addresses "never decoded or sent" becomes decoded for off-host rows only; decision 9's off-host class splits into service, client and local network; decision 10's "No path, remote address, remote port or inode travels" becomes "No path or inode travels". SPEC §3's network endpoint loses its "optional resolved host name" when this is accepted.
- The terminal relation for ptys needs a decision of its own: a new relation kind in ADR-200's tray order, with one cheap new read.
- ADR-305 draws endpoints, clouds, gates, device nodes and holdings.

## Alternatives Considered

- **Client by the holder's own listening ports** (this record's first draft). Misses sshd-session, fork-per-connection servers and socket activation, whose accepted sockets live in processes with no listening socket.
- **Endpoints per socket,** each connection with its own addresses and state. Exact, but thousands of records on a busy host, and nothing in the landscape draws a socket.
- **Endpoints per process only, not shared.** Cheaper to key, but the same far end would appear once per process.
- **Names for endpoints by reverse DNS or a provider list.** Readable, but a lookup sends data off the host, and a name claims more than the kernel reports.
- **Address blocks instead of addresses** (a /24 or /48). Less exposure, but loses the remote address the operator asked to attach to.
- **Local networks by reading each namespace's interfaces** (veth peers by `iflink`). Exact for containers, but needs a read inside every namespace and says nothing of a VM's guest.
- **Device nodes by path.** Readable (`/dev/dri/card1`), but a path is a name the collector would carry from another user's mount namespace; major:minor and class say the same about the hardware.
- **Every user's holdings by default, every class.** Consistent with ADR-400, but tells any of the user's processes which other users are using a microphone or camera.
- **Grouping a device's nodes by its sysfs parent.** Closer to the hardware, at one `readlink` per new node and a hardware address on the wire; left until one node per device reads wrong.
- **Keeping memory devices and terminals.** `/dev/null` alone is held by most processes and says nothing about them.
