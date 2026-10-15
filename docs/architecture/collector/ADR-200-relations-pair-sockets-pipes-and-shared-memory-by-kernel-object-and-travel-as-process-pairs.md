---
contract: adr/v1
kind: decision
verb: add
capability: collection
basis:
  - operator: aaronsb
    level: guided
    said: "Let's get through making routing work and meeting things into main as a good stable point. Id like to observe it on live system to privileged objects"
    via: session message on what follows the bus routing work
  - operator: aaronsb
    level: guided
    said: "ok. let's do the order you're proposing"
    via: session reply to an agent-written order of work (land the routing pull requests, then draft this record on the collector's relations); the order was the agent's wording, not the operator's
  - operator: aaronsb
    level: guided
    said: "Every few seconds"
    via: session multiple-choice prompt on 2026-10-14, question "How often should the collector read relations?"; the operator selected this label, which with its description (relations change slower than memory, and reading them about every 3 s keeps the collector's work near today's while buses still follow churn) was the agent's wording
  - upstream: "proc_pid_fd(5): dereferencing or reading a /proc/PID/fd link is governed by a ptrace PTRACE_MODE_READ_FSCREDS check; a pipe or socket link reads type:[inode]"
  - upstream: "proc_pid_fdinfo(5): flags is an octal number showing the file access mode and status flags (open(2)); ino is present since Linux 5.14; the files are readable only by the process's owner"
  - upstream: "sock_diag(7): NETLINK_SOCK_DIAG serves UNIX domain sockets since Linux 3.3; UDIAG_SHOW_PEER returns UNIX_DIAG_PEER, the peer's inode, for connected sockets only; the page's example lists the sockets of the current namespace. The page does not say whether a dump needs privilege"
  - upstream: "proc_pid_net(5): /proc/PID/net exposes the network namespace the process is a member of; /proc/net/unix has the columns Num RefCount Protocol Flags Type St Inode Path and no peer; /proc/net/tcp gives local_address and rem_address, st and uid (the inode column is present but not documented there)"
  - upstream: "namespaces(7): reading or dereferencing /proc/PID/ns links is governed by a PTRACE_MODE_READ_FSCREDS check. setns(2): joining a namespace takes CAP_SYS_ADMIN in the caller's user namespace and in the one owning the target"
  - evidence: "Live checks on Linux 7.2 as an unprivileged user: stat through /proc/PID/fd/N reports S_IFSOCK or S_IFIFO and the object's inode; a pipe's read and write ends carry access modes 0 and 1 in fdinfo flags; a shared memfd's map line and its fstat give the same device and inode; every eventfd shares one anonymous inode, and fdinfo shows an eventfd-id the man page does not document; ss -xa listed 2,266 unix sockets, 2,039 with a peer, among them the system bus's ends held by another user; a sandboxed Chrome process in its own network namespace held 11 sockets, 9 of them in the initial namespace's table, since a socket belongs to the namespace that created it"
  - evidence: "Measurement on the same host, unprivileged, 299 of 991 processes readable: 13,735 descriptors, at most 1,325 in one process; listing and stat of every descriptor took 33-38 ms on one Python thread (2.4-2.75 us each), readlink instead 27 ms, fdinfo for 1,008 pipe ends 7 ms, a sock_diag dump of the unix table 5 ms including starting ss. Pairing found 673 unix connections between distinct processes (738 process pairs), 52 pipes (314 writer-to-reader pairs, one pipe alone 75), and 3,331 shared-mapped objects held by more than one process: 64,215 relations drawn pairwise, 6,231 as one star each, 357 process pairs once read-only objects are dropped and stars merge by pair"
  - operator: aaronsb
    level: guided
    said: "I think we should draw a termination node or something for open sockets - it would be good to see th ese don't you think?"
    via: written session message on 2026-10-14, on sockets that end without a peer
  - operator: aaronsb
    level: guided
    said: "sockets without termination"
    via: written session message on 2026-10-14, following the one above
  - operator: aaronsb
    level: guided
    said: "we need shapes that make sense for these (not just glyphs on the routes themselves)"
    via: written session message on 2026-10-14, on how terminals should be drawn
  - operator: aaronsb
    level: guided
    said: "All four classes"
    via: session multiple-choice prompt on 2026-10-14, question "Which open sockets should end in a drawn terminal?"; the operator selected this label, whose description (listening, a server waiting; off-host, talking to another machine; unpaired, a peer unreadable, hidden under --conceal or in another namespace; unplaced, a namespace unreadable; each class its own glyph, one terminal per process and class with a count) was the agent's wording
  - operator: aaronsb
    level: guided
    said: "Listening ports too"
    via: session multiple-choice prompt on 2026-10-14, question "What should a terminal carry beyond its count?"; the operator selected this label, whose description (send each listening socket's protocol and port, such as tcp/22, so the terminal can label it; remote addresses still withheld; needs a --conceal rule for other users' ports) was the agent's wording
  - evidence: "Privileged probe run by the operator on 2026-10-14, imitating this decision's scan outside the repository, with CapEff cap_dac_read_search and cap_sys_ptrace only; results and the probe's gaps under Privileged measurement below"
  - upstream: "SPEC §2 (privilege, bounded reads, a collector small enough to audit by eye), §3 (descriptors and relations, the shared and candidate flags), §3.3 (protocol), §9 (buses by kind), §10 (light pipes run from writer to reader)"
  - precedent: ADR-400
  - precedent: ADR-401
  - precedent: ADR-301
observable:
  - 'run: cargo test -p procscape-collector relations'
  - 'see: in a privileged run, procscape-collector --dump prints relations by kind, the ends it could not pair, and how long reading them took at about 1,000 processes'
  - 'see: with a privileged collector, `sleep 600 | cat` shows one pipe bus from sleep to cat, and the system bus daemon shows unix buses to session processes; with --conceal the buses to the daemon are gone and each session process shows an unpaired terminal counting them'
  - 'see: with a privileged collector, `sshd` shows a listening terminal labelled tcp/22 (or tcp6/22) with scope any, and a browser shows an off-host terminal with a count; under --conceal, as a user other than root, `sshd` shows no terminal'
  - 'see: at the defaults, `procscape-collector -v` logs a relations scan on every third tick; a process killed between scans loses its buses in the delta that reports its exit, and a process started between scans has its descriptors listed as not yet read in its details panel until the next scan'
agent:
  name: claude
  model: claude-opus-5-5
considered:
  - operator: aaronsb
    said: "One per pair+kind"
    via: "session multiple-choice prompt on 2026-10-14, question \"ADR-200 grain: how many buses should a pair of processes get when they share several connections of one kind?\"; the operator selected this label, whose agent-written description was one relation per (a, b, kind) carrying a connection count and a candidate flag"
    covers: [pairs]
  - operator: aaronsb
    said: "Drop, keep counts"
    via: session multiple-choice prompt on 2026-10-14, question "Under --conceal, what happens to relations that touch another user's process?"; the operator selected this label, whose agent-written description was to send only relations between the operator's own processes, each end that talks to a hidden process carrying a per-end count instead
    covers: [conceal]
  - operator: aaronsb
    said: "let's accept adr 200"
    via: written, in the Claude Code session, 2026-10-14, after the cadence, privileged measurement and terminals amendments
status: accepted
date: 2026-10-14
deciders:
  - aaronsb
related: []
---

# ADR-200: Relations pair sockets, pipes and shared memory by kernel object and travel as process pairs

## Summary

- **Decided:** Every third tick by default (a `--relations-interval` of 3 s, rounded to whole ticks), in the pass that already reads each process's `stat`, `status` and `maps`, the collector also lists the process's descriptors and identifies its sockets and pipes by kernel object. It pairs unix sockets through sock_diag's peer inode, pipe ends by object and access mode, TCP and UDP sockets on this host by reversed address pairs from each network namespace's tables, and shared memory by one object mapped shared and writable in the maps it already holds. It sends one relation per pair of processes and kind (a pipe's writer first) with a count of the objects behind it, whole in the snapshot and as additions and endings in deltas, ending a process's relations in the delta that reports its exit. A socket that forms no relation ends in a terminal: each process carries counts of its listening, off-host, unpaired and unplaced sockets, with each listening inet socket's protocol, port and bind scope, and the viewer draws one terminal per process and class. No path, remote address or port, or inode travels. Under `--conceal` only relations between two of the user's own processes go out, and only the user's own processes carry terminals.
- **Trades away:** Which objects join a pair (a socket's path, a remote address or port, a file) and a bus or terminal per socket; descriptor kinds other than sockets and pipes (eventfds, epoll, terminals, netlink); unix peers inside other network namespaces; read-only shared mappings and files merely open in several processes. A relation appears up to one scan interval after its processes do, and a pipeline that lives less than one may never show. A scan adds about 70 ms of single-threaded reader time to its tick, about 2.3% of one core at the default cadence.
- **One-way?** No. Collector code and a protocol version bump; reversible in one session now, expensive once captures holding relations are kept (SPEC §11), since replay reads the wire format.
- **Probes:** *Confident (pairs):* you wanted to watch who talks to whom on the live system; is one bus per pair of processes and kind, carrying how many connections it stands for, the right grain, rather than one bus per socket? *Not confident (conceal):* under `--conceal` no bus to or from another user's process is sent, so your programs' links to system services disappear and show only as counts; is that the plain view you want from `--conceal`?
- **Inversion:** Between one relation per kernel object (exact, but thousands of buses and a pairwise explosion for shared memory) and one per pair of processes (readable, with only a count of what lies behind it). The answer takes pairs, ends every socket without one in a counted terminal, and leaves per-object detail to a later request for the selected process.

## Context

The viewer draws every relation as a bus in floor trays, ordered by kind: unix socket, pipe, network socket, shared resource (SPEC §9, ADR-301). Its relation is two process identities and a kind, with a pipe's writer as the first end, and until now only the demo supplies them. SPEC §2 lists resolving socket peers among the collector's jobs and file descriptors among what its capabilities are for; SPEC §3 sketches a relation as one endpoint joined to a peer, with *shared* and *candidate* flags.

The kernel keeps no table of which process talks to which. `/proc/PID/fd` says which objects a process holds; each kind of object needs its own source to say which objects belong together, and the sources differ in privilege, in namespace scope and in cost. Unprivileged, the collector reads only the user's own descriptors; the operator wants to watch privileged processes on a live system, and to see the sockets that end without a peer: a server's listening ports, connections to other machines.

## Decision

1. **Per process, in the existing pass of a scan tick** (decision 6). Between the pass's two `stat` reads, so a pid reused mid-read discards the descriptors with everything else, the collector lists `/proc/PID/fd` (one table per thread group) and `stat`s through each link. It keeps sockets (`S_IFSOCK`, keyed by inode) and FIFOs (`S_IFIFO`, keyed by device and inode, which covers anonymous pipes and named FIFOs alike), and for each FIFO reads `fdinfo`'s `flags`: access mode `O_RDONLY` makes the end a reader, `O_WRONLY` a writer, `O_RDWR` both. Link text is not parsed and no path is kept. The inode of `/proc/PID/ns/net`, read by `stat` as the user namespace already is, groups processes by network namespace.
2. **Once per scan.**
   - *Unix sockets:* one `NETLINK_SOCK_DIAG` dump of `AF_UNIX` sockets with `UDIAG_SHOW_PEER`, in the collector's own network namespace, giving each connected socket's peer inode. The request and replies are encoded by hand on a rustix netlink socket, with no new crate. `/proc/net/unix` is not read: it has no peer column.
   - *TCP and UDP:* `tcp`, `tcp6`, `udp` and `udp6` under `/proc/PID/net/` of one live process per network namespace, so each namespace's tables are read once. Rows with inode 0 (sockets no process holds, such as `TIME_WAIT`) are skipped. Addresses are compared as the kernel prints them, never decoded or sent; an IPv4-mapped IPv6 address is reduced to its IPv4 form first. A process whose `ns/net` link cannot be read has no namespace to match in: its sockets that the unix dump does not name are not matched as inet, by inode or by address, and are counted as unplaced (decision 9).
   - *Shared memory:* from the maps the collector already parses, every shared (`s`) mapping keyed by device and inode, noting whether it is writable. The list is kept per process and rebuilt only when its map is re-parsed.
3. **Pairing.**
   - *Unix:* a socket held by process A whose peer inode is held by process B.
   - *Pipe:* an object with a writer in A and a reader in B; A is the relation's first end. Pipes running both ways between two processes are two relations.
   - *Inet:* within one network namespace, a TCP socket whose local and remote addresses are another socket's remote and local ones, and a connected UDP socket likewise. A connected UDP socket that no connected socket answers pairs with the unconnected UDP socket bound to its remote address (a client and a local server such as a stub resolver), marked *candidate*. Across namespaces, an exact reverse found only once over every namespace read, with neither address loopback, also pairs as *candidate*: address translation and overlapping private networks make it inferred, not confirmed. TCP listening sockets and connections off the host pair with nothing; decision 9 counts them.
   - *Shared:* an object mapped shared by two or more processes, at least one of them writably. Read-only shared mappings (a locale cache or a browser's resource packs, mapped by a hundred processes) carry nothing between processes. Mappings of device files other than `/dev/shm/` and `/dev/zero` are left out, since one device node, such as a GPU's render node, stands for many unrelated buffers. Files open but not mapped in several processes (`/dev/null`, terminals, logs) are not relations; a memfd or POSIX shared memory object passed as a descriptor joins once a holder maps it.
   - A process holding both ends of an object has no relation to itself.
4. **Many holders.** An object held by several processes on each side (inherited descriptors) pairs every holder of one side with every holder of the other while that makes at most 64 pairs; beyond that it forms a star, each holder joined to the earliest-started holder of the other side, so an object costs work linear in its holders. A shared object always forms a star around its earliest-started writer: n − 1 relations, not n(n − 1)/2.
5. **One relation per pair and kind.** Relations from every object merge by (first end, second end, kind). The first end is a pipe's writer, and for every other kind the lower identity in SPEC §5's order. Each relation carries `count`, the objects it stands for, and `candidate`, true only when every object behind it was inferred.
6. **Cadence and bounds.** Relations are scanned on every k-th tick, where k is `--relations-interval` (seconds, default 3) divided by `--interval` and rounded up, at least 1: every third tick at the defaults, every tick when the relations interval is at or below the tick's. k is fixed for the run and counted from the first tick, which scans. A scan rides a tick rather than a timer of its own: the descriptors are then read between the same two `stat` reads as everything else about the process, both ends of a pair are read within one pass, pairing uses that tick's processes and maps, and the scan's changes travel in that tick's delta, so the server loop keeps its one deadline and one frame per tick. The interval is given in seconds so that changing `--interval` leaves relations at about the same age, and is a flag so a host with many namespaces or descriptors can trade freshness for cost without a rebuild. Every read has a limit (SPEC §2): at most 16,384 descriptors per process, about twelve times the most seen, a process past it marked as cut; at most 262,144 descriptors per scan across all processes, the processes past it keeping their ends from their last scan and the next scan starting where this one stopped; at most 2²⁰ sockets from the sock_diag dump; at most 16 MiB from each `/proc/PID/net` table, as for maps. Matching runs on the collector's main thread over hash maps the size of the ends read. Measured privileged at reference scale (Privileged measurement below), a scan costs about 70 ms of single-threaded reader time from listing descriptors through pairing, against 97 ms for reading every map in the same run; at the default cadence that is about 2.3% of one core. Reading each network namespace's tables is the largest part (36 ms for 18 namespaces), then the descriptors (28 ms by `readlink`; `stat`, which this decision uses, measured about a fifth dearer unprivileged); `fdinfo`, the dump and pairing take under 5 ms together. Terminals add no reading: listening rows, and the local addresses that place a remote address on or off the host, are in the tables already read, and classifying is one test per row. `--dump` reports the figures.
7. **Capabilities.** None beyond SPEC §2's. `cap_dac_read_search` lists another user's `/proc/PID/fd`, a directory readable only by its owner; `cap_sys_ptrace` passes the `PTRACE_MODE_READ` checks on following its links and on reading `fdinfo` and `ns/net`. The privileged run held these two alone and read every process's descriptors and every pipe end's `fdinfo`; `ns/net` stayed unreadable for 2 of 964 processes (decision 2). A sock_diag dump of unix sockets with `UDIAG_SHOW_PEER` needs no capability: the probe's request succeeded unprivileged. The dump is confined to the collector's network namespace; reaching another takes `setns`, and with it `CAP_SYS_ADMIN`, which SPEC §2 does not grant and this decision does not ask for. Unprivileged, the collector reads the user's own descriptors and pairs among them; other users' tables are unreadable and marked so.
8. **Wire.** `PROTOCOL_VERSION` becomes 3: postcard is not self-describing, so any new field breaks an older peer, and the hello's version check closes such a connection with a message. The protocol crate gains:
   - `RelationKind { Unix, Pipe, Inet, Shared }`, in tray order, which the viewer's routing kind mirrors;
   - `Relation { a, b, kind, count, candidate }`, with `a` and `b` process identities and `a` a pipe's writer; a relation's key is `(a, b, kind)`;
   - `Ends { listening, off_host, unpaired, unplaced, ports, ports_left, fds }` per process (decision 9): counts `listening { unix, inet }`, `off_host`, `unpaired { unix, pipe, inet }` and `unplaced`; `ports`, the process's inet listening sockets as `Port { proto, port, scope }`, with `proto` one of `Tcp`, `Tcp6`, `Udp`, `Udp6` (the table the row came from) and `scope` one of `Loopback`, `Any`, `Specific`, deduplicated and sorted by protocol, then port, then scope, at most 64; `ports_left`, how many distinct ports past the 64 were left out; and `fds`, whether its descriptors were read, cut, unreadable or not yet read. Sorting keeps a service's well-known port inside the cap ahead of a crowd of ephemeral UDP ports.

   A snapshot carries the relations as they stand, and the `Ends` of each process with a socket in any class or descriptors not fully read. A delta carries the relations that are new or whose count or candidate flag changed, the keys of every relation that ended, and each changed `Ends` whole, at most about 350 bytes with 64 ports. Between scans, the collector's relation table changes only by removal, and every tick applies it:
   - A process that exits takes its relations with it: the delta reporting the exit carries the keys of every relation it held, so the viewer infers nothing. A star whose centre exited keeps no spokes until the next scan centres it on another holder, and the other ends' unpaired counts are brought up to date then.
   - Under `--conceal`, a process that stops being the user's own by ADR-401's test ends its relations in the same tick, as on exit.
   - A process that starts is sent whole as today, with no relations and `Ends` saying its descriptors are not yet read; the next scan replaces that with what it found. A reused pid is a new identity (SPEC §3), so it is an exit and a start.
   - New relations, changed counts and candidate flags, endings other than these, and refreshed `Ends` come only in a scan tick's delta.

   Every relation in a frame thus joins two processes present once the frame is applied, scan tick or not; the viewer applies processes first. A snapshot sent between scans holds the last scan's relations less those since removed, and marks the processes started since as not yet read. A relation costs about 20 bytes, so 5,000 add about 100 KB to a snapshot of several megabytes.
9. **Terminals.** A socket that forms no relation ends in a terminal. Each process's `Ends` counts its sockets in four classes, from the rows and dump entries already read:
   - *Listening:* a TCP row in state `LISTEN`; a UDP row with no remote address (a bound, unconnected socket, which receives on its port as a server does); a unix socket the dump reports in state `LISTEN`. Counted by kind, with each inet one's port (decision 8). A port's scope comes from its local address: `Loopback` for `127.0.0.0/8`, `::1` and their IPv4-mapped forms, `Any` for `0.0.0.0` and `::`, `Specific` otherwise.
   - *Off-host:* a TCP or UDP row whose remote address is neither loopback (`127.0.0.0/8`, `::1`) nor a local address of any namespace read, a namespace's local addresses being the non-wildcard local addresses of every row in its four tables, inode 0 included. A connection to an endpoint on this host, in a namespace read, has a row there whose local address is its remote one, so the test needs no list of interfaces, no further reading and no capability. IPv4-mapped IPv6 addresses are reduced first, as for pairing.
   - *Unpaired:* by kind, a unix socket the dump reports with a peer that no readable process holds; a pipe end whose other side no other readable process holds; a TCP or UDP row with a remote address on this host that pairs with no readable process's socket; and, under `--conceal`, every relation withheld at the user's end (decision 10).
   - *Unplaced:* a socket of a process whose `ns/net` link cannot be read, that the unix dump does not name (decision 2).

   A listening socket counts as listening also when a candidate relation ends on it (a UDP server, decision 3), since its port belongs to the process and not to one peer. The other three classes are disjoint by definition and take only sockets that form no relation. Each holder of an inherited socket counts it. In no class: a TCP socket with no remote address that is not listening; a unix socket with neither a peer nor the `LISTEN` state, such as a bound datagram socket, on which its clients' relations end; and a socket that neither the dump nor a table read names, since netlink, packet and vsock sockets and unix sockets made in another namespace look alike from the descriptor. A shared object held by one process is not a socket and has no terminal.

   The collector owes the viewer one terminal per process and non-empty class: the class, its count, and for listening the ports with their protocol and scope. The details panel lists the counts by kind and says when the process's descriptors were unreadable or cut, or its network namespace unreadable. A relation whose other process the viewer hides (search, SPEC §15) hides with it and returns when it shows. A candidate relation is drawn as a bus and named inferred in the details panel; how else it looks is the viewer's decision.
10. **Exposure.** By default every relation and every process's `Ends` go out, every user's, as ADR-400's default sends every map. Under `--conceal`, a relation goes out only when both its processes are the user's own by ADR-401's test, read stably through the pass; every other relation is withheld and counted as unpaired at the user's own end. Another user's process carries no `Ends`, so its terminals and listening ports are withheld with it. Unprivileged users can already list sockets and their peers by inode (sock_diag), and every listening socket's local address and port with its uid and inode (`/proc/net/tcp` and `udp`); what the collector adds is which process holds each, and that is what `--conceal` withholds. No path, remote address, remote port or inode travels in either mode. The only port sent is a listening socket's own, with a scope in place of its local address: the scope tells whether the port listens beyond this host, which is what a listening terminal is read for, and is coarser than the address `/proc/net` shows every local user. Concealment has nothing to blur, only relations and terminals to withhold.
11. **Out of scope.**
    - Activity on relations: throughput, pulses and glows (SPEC §10), which need eBPF probes and `cap_bpf` and `cap_perfmon`.
    - Network endpoints off the host as markers of their own (SPEC §3); an off-host terminal carries only a count.
    - Other descriptor kinds: eventfds (pairable later by `fdinfo`'s `eventfd-id`, which is undocumented), epoll, signalfd, pidfd, io_uring, terminals (pairable later through the pty master's index, unverified), and netlink, packet and vsock sockets.
    - Unix peers inside other network namespaces.
    - Per-object detail (a socket's path, a remote address and port, a file) for the selected process: a later focus-tier request.
    - Descriptors in flight in a unix socket (`SCM_RIGHTS`), and threads with a descriptor table of their own.

## Privileged measurement

The operator ran a standalone probe imitating this decision's scan on 2026-10-14, at reference scale: `sudo setpriv --reuid=$(id -u) --regid=$(id -g) --init-groups --inh-caps=+sys_ptrace,+dac_read_search --ambient-caps=+sys_ptrace,+dac_read_search relations-probe --passes 5`, uid 1000, CapEff `0x80004` (`cap_dac_read_search` and `cap_sys_ptrace`), one thread, medians of five passes.

| Stage | Result | Time |
|---|---|---|
| Descriptors | 964 processes, every `/proc/PID/fd` listed (0 denied); 17,180 descriptors, every link read: 3,838 sockets, 1,291 pipe ends, 3,066 anonymous inodes, 8,983 other | 27.6 ms, about 1.6 us each (`readdir` and `readlink`) |
| `fdinfo` flags | 1,291 pipe ends read, 0 denied | 3.2 ms |
| sock_diag `AF_UNIX` dump, `UDIAG_SHOW_PEER` | succeeded with no capability, unprivileged as well; 2,269 sockets, 2,083 with a peer | 0.6 ms |
| `/proc/PID/net/{tcp,tcp6,udp,udp6,unix}`, one process per namespace | 18 network namespaces, 90 files, 0 failures; about 3,000 lines, 242 KB. `ns/net` unreadable for 2 processes despite the capabilities | 36.2 ms |
| Pairing | 2,933 socket objects, 232 held by two or more processes; 495 pipe objects, 96 held by two or more, 569 writer-to-reader descriptor pairs; 4,087 unix peer descriptor pairs, 1,179 process pairs; 102 TCP entries, 10 reverse-matched | 0.6 ms |
| Maps, re-read as the collector already does | 964 read, 24.6 MB; 8,004 shared writable file-backed mappings, 6,842 of them in `/dev/shm` or memfds | 97 ms |

Unprivileged, the same host listed 292 of 960 descriptor directories and 13,744 descriptors in 22 ms; the processes denied were mostly kernel threads with no descriptors. The collector reads four of the five tables per namespace, leaving out `unix`.

The probe left three things untested: named FIFOs were not classified, listening TCP rows and rows with inode 0 were skipped before matching, and IPv4-mapped IPv6 addresses were not reduced, so its 10 TCP matches may undercount.

## Consequences

### Positive

- Every process's sockets, pipes and shared memory become buses from one pass over `/proc`, with no new capability and no new crate.
- Each kind's pairing rests on what the kernel states (a peer inode, an object's identity, an access mode) except the inet cases flagged *candidate*, so a confirmed bus is never a guess.
- Merging by pair keeps the bus count near what the viewer can route and read: on the measured host, shared memory drops from 64,215 pairwise relations to 357.
- Pipe direction comes from the kernel's access mode, which is what direction marks and light pipes (SPEC §10) need.
- Every socket the collector can place ends in a bus or a counted terminal, so a process's listening ports and its links off the host show without selecting it.
- Relations carry identities only, and terminals add only a listening socket's protocol, port and scope, less than `/proc/net` shows any local user; neither mode leaks a path or remote address.

### Negative

- Every scan tick carries about 70 ms more reader time, most of it in the per-namespace tables, which grow with the number of network namespaces.
- At the measured density there are about 1,200 process-pair relations or more (unix alone 1,179), near ADR-301's routing figure of 150 ms for 1,500 relations; how dense a floor's trays get is the viewer's routing-density question (#48).
- A relation shows up to one scan interval after it forms, and changes in count or candidacy lag as long; a pipeline that lives less than the interval may never show.
- A process started since the last scan shows no buses, and its details panel says its descriptors are not yet read, until the next scan.
- A unix socket created inside another network namespace (a container, a sandbox) shows neither a bus nor a terminal, as do netlink, packet and vsock sockets and bound unix datagram sockets; sockets a sandbox inherits from its parent pair normally.
- An unconnected UDP client socket (a resolver's `sendto` on an ephemeral port) counts as listening, so a listening terminal can carry ephemeral ports that change from scan to scan.
- A connection into a namespace the collector could not read counts as off-host; unprivileged, that is any namespace held only by other users' processes.
- The viewer has up to four terminals per process to place; the probe did not count them, and kernel threads, most of the processes (SPEC §3.2), hold none.
- A bus says how many objects join two processes, not which; a selected process's connection details wait for a focus-tier request.
- Counts move on busy servers, so deltas carry relations whose count changed; the viewer should rerun its routing pass (ADR-301: 150 ms for 1,500 relations) only when the set of keys changes.
- When a star's centre exits, its spokes end in that tick and return around another holder at the next scan.
- Past 64 pairs, a star shows that an object joins its holders but not every pair among them.
- A candidate can be wrong: two private networks reusing one address range can produce a false reverse.
- Under `--conceal`, links from the user's programs to system services show only as counts.
- A process skipped by the per-scan budget shows its last relations for another scan interval.

### Neutral

- SPEC §3 (a relation joins an endpoint with its descriptor to a peer endpoint) and §3.3 follow this when it lands: a relation joins two processes, with a count and a candidate flag.
- The demo keeps its synthetic relations; the viewer's internal relation list keeps its form, built by the link from the wire.
- ADR-302's direction marks read a pipe's first end as its writer, as this does.
- What a terminal is in the landscape, an object per process and class shaped by what its class means rather than a mark on a route, is a separate viewer decision; this one fixes only what the collector sends it.
- SPEC §3.2 gains a relations tier between the landscape and focus tiers: every process, every few seconds.

## Alternatives Considered

- **Parse `/proc/net/unix` and pair socketpairs by adjacent inodes, as old `lsof` did.** No subprocess and no netlink, but the table has no peers and adjacency is not guaranteed; rejected.
- **Run `ss` or `lsof` as a subprocess.** Less code, but a second program runs with the collector's capabilities, its text is parsed, and `ss -p` walks every process's descriptors again; rejected.
- **`setns` into each network namespace to dump its unix sockets.** Pairs sandboxed and container sockets, but needs `CAP_SYS_ADMIN`, far broader than SPEC §2 allows; rejected.
- **eBPF socket iterators.** Exact and fast, but need `cap_bpf`, which SPEC §2 keeps for optional activity probes; rejected for a feature that is always on.
- **`kcmp` to pair anonymous-inode objects.** Works for eventfds and epoll, but compares descriptors two at a time across processes; deferred with those kinds.
- **One relation per object.** Exact, but multiplies buses (738 unix pairs from 673 connections, 6,231 shared spokes) and the viewer's routing cost; rejected for pairs with a count.
- **Shared memory drawn pairwise.** 64,215 relations on the measured host against 357; rejected.
- **Classify descriptors by `readlink` text.** About a fifth cheaper than `stat`, but relies on parsing link text and misses named FIFOs; rejected for `stat`'s mode and identity.
- **Read relations every tick, in the same pass as maps.** A relation never lags the processes it joins and a short pipeline shows while it lives, but every tick pays for the descriptor scan, though relations change more slowly than the figures and maps a tick carries; the operator chose a scan every few seconds.
- **A timer of the scan's own.** Decouples the two intervals exactly, but needs a second pass over every process outside the tick's pid-reuse guard, and its changes either wait for the next tick's delta or travel in frames of their own; rejected for scanning on whole ticks.
- **Spread each scan across the ticks between scans**, a third of the processes per tick. Evens out the cost, but a pair's two ends could then be read seconds apart, after one closed or the other's pid was reused, and fail to pair or pair wrongly; rejected while a whole scan fits in a tick.
- **A fixed multiple of the tick, with no flag.** One less option, but `--interval 0.2` would scan every 0.6 s and `--interval 5` every 15 s; rejected for seconds rounded to ticks.
- **TCP and UDP by sock_diag in the collector's namespace, tables elsewhere.** Faster to parse, but two code paths for one job; the per-namespace tables cover every namespace.
- **Under `--conceal`, keep relations with one end the user's own.** Shows the user's links to system services, but reveals which of another user's processes holds a socket, which the user could not read without privilege (ADR-401); rejected.
- **Counts in the details panel only, with nothing drawn for a socket without a relation.** Fewer objects to place, but listening ports and links off the host stay out of sight until a process is selected; the operator asked to see them.
- **One terminal per socket.** Shows each socket, but a busy server's hundreds of connections become hundreds of objects; rejected for one per process and class with a count, the grain relations take.
- **Send each listening socket's local address.** Exact, but it names the host's networks to every viewer; the scope carries what a terminal is read for.
- **Find the host's addresses with `RTM_GETADDR` or `/proc/PID/net/if_inet6`.** `RTM_GETADDR` answers for the collector's namespace only, as the unix dump does, and `if_inet6` covers IPv6 alone; the tables' own local addresses cover every namespace read at no cost.
- **Send paths, ports and addresses with each relation.** Nothing drawn needs them, they cost bytes on every relation, and they would need concealing; left to a focus-tier request for the selected process.
