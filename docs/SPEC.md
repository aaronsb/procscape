# procscape — specification

procscape is a native Linux process landscape: every running process is a tower on a lit, structured floor plan, its memory map stacked inside it as cards, its sockets and pipes routed as colored buses beneath the floor. It is a clean-room successor to an experimental browser variant of procinsh. That variant proved the visual and layout ideas below; procscape keeps the ideas and none of the code.

Reference implementation (for behaviour and look only — **do not copy code**): `../procinsh`, branch `feat/space-structured-layout`, commits `56e32d6` (layout, color, routing, hulls, solid towers) and `afe5ae4` (pacing, pause, persistent layers). procinsh is MIT-licensed by its original author; reading it for ideas is fine, transcribing it is not.

---

## 1. Goals and non-goals

**Goals**

- Read the whole system at a glance (what kinds of processes exist, how they are grouped, who talks to whom) and read one process up close (its memory map, its connections, its family).
- Stay smooth while the data changes every second: 60+ FPS with ~1,000 processes, ~400,000 memory regions and ~7,000 connections, with no periodic hitches.
- Hold as little privilege as possible, for as short a time as possible, with no network exposure.

**Non-goals (for now)**

- Remote viewing over a network. The viewer runs on the machine it inspects.
- Platforms other than Linux x86-64.
- Writing to, signaling, or otherwise changing inspected processes. procscape is read-only.

## 2. Architecture

Two processes:

| Process | Privilege | Job |
|---|---|---|
| `procscape-collector` | Unprivileged, or privileged for one run (capabilities, or root under `sudo`) | Read `/proc`, resolve socket peers, run eBPF probes, stream snapshots and deltas |
| `procscape` (viewer) | Unprivileged | Layout, scene graph, rendering, UI |

- **Transport:** unprivileged, a Unix domain socket in `$XDG_RUNTIME_DIR/procscape/collector.sock` (or `$PROCSCAPE_SOCKET`), directory mode `0700`, socket mode `0600`; the collector verifies each peer with `SO_PEERCRED` and serves any process of the user that started it, up to eight. A privileged run serves only its restricted peer instead (below). No TCP listener exists.
- **Wire format:** versioned binary frames (section 3.3). Never JSON: the reference variant sent every process every second as JSON with hex-string addresses and a full path per region.
- **Privilege:** the collector needs `cap_sys_ptrace` and `cap_dac_read_search` for memory maps, environment and file descriptors; `cap_bpf` and `cap_perfmon` only for live activity (file I/O, IPC, signals, scheduling). Activity probes are optional and off unless requested. Recommended launch grants capabilities for one run (`setpriv`/ambient capabilities) instead of persistent file capabilities. The collector should stay small enough to audit by eye.
- **Exposure:** with its capabilities the collector reads every user's command lines and memory maps, absolute addresses included, past the kernel's ptrace checks and `hidepid`. It hands them only to its restricted peer, the viewer it was started for, which runs as the user (ADR-402). Absolute addresses of another user's processes defeat their address-space randomization. Granting the capabilities takes root, so by default the collector sends every process's map with absolute addresses: the operator chose that view (ADR-400). `--conceal` withholds them from the viewer too: the map of any process the collector's user could not read without privilege (one whose four uids or four gids are not all the user's, that holds capabilities, that is not dumpable, or that lives in another user namespace, ADR-401) is sent with its first region at zero, consecutive pieces of one file mapping still touching, and one page at every other boundary, so only sizes, order and each file's own layout remain. Shifting a map without replacing its gaps would not hide it: a region at a fixed address (`[vsyscall]`) or a conventional one (a non-PIE executable) gives the shift back, exact gaps carry the offsets between independently randomized bases, and touching regions chain aligned ones (a 2 MiB-aligned library) to their neighbours. Under `--conceal`, a process's identity, and the addresses an exec replaces, are read before and after its map; if they differ (a setuid exec mid-read) the map is treated as another user's, and a known process that turns into another user's has its stored map concealed at once. Relations follow the same test (ADR-200): by default every relation and every process's terminals go out. Under `--conceal` pairing sees only the user's own processes, as an unprivileged collector would: other users' descriptors are not read and their shared mappings are left out before pairing, only the own processes' network namespaces are read, a socket whose peer no visible process holds counts as unpaired, and another user's process carries no terminals. How many hidden processes hold an object, or which of them started first, then moves no count and no star's centre; the cost is that a connection into a namespace only another user's processes are in counts as off-host. No path, inode, remote address or remote port travels in either mode; the only port sent is a listening socket's own, with a scope (loopback, any, specific) in place of its address.
- **Bounded by design:** other users' processes control what the collector reads, so every read and table has a limit: `stat`, `status` and `cmdline` stop at 64 KiB (a cut command line ends in `[truncated]`), a `maps` file over 16 MiB is reported unreadable, the path table is compacted to live paths, and each viewer's requests merge into one pending slot. A relations scan (ADR-200) is bounded at every step. Reading: at most 16,384 descriptors per process (a process past it is marked cut); 262,144 per scan, checked before a table is listed (the processes past it keep their last descriptors and the next scan starts where this one stopped); 262,144 sockets and pipe ends stored across processes between scans, the oldest sets dropped first and their processes marked not yet read; 4 KiB of each `fdinfo`; 2²⁰ sockets from the unix socket dump; 16 MiB of each `/proc/PID/net` table, read to its last whole row and its namespace marked cut; 32 MiB of tables and 128 namespaces per scan, the collector's own namespace first, then those of the user's own processes, then the rest, each of which may read an equal share of what is left among those still to read; the sockets of a namespace not read are unplaced. Pairing: a connection tuple or bound UDP endpoint more than four sockets share answers as one socket when the same processes hold them all, and otherwise pairs with nothing and its sockets count unpaired; every object's holders pair in time linear in their number; the whole pass spends at most 2²² operations (about 0.2 s), and a pass that runs out is marked cut and followed by a pass over the user's own processes alone, whose relations between two own processes, and the own processes' ends except their unpaired counts, are sent fresh, while every other relation, and those unpaired counts, stand as the last complete scan left them. Under every bound the user's own processes come first (ADR-201): they are read first under the descriptor budget and other users' stored sets are dropped first; relations rank between two own processes first, then between an own process and another user's, then between other users' processes, under the caps per process and kind and in all and at the in-flight ceiling, where a relation between two own processes is exempt and a new relation displaces one of a worse rank; the merge after a cut pass is held to the same caps; listening ports go to own processes first. Sending: at most 320 relations per process and kind, 32,768 in all and 16,384 listening ports per scan, the relations standing for the most objects first and then those already sent, so a tie at a cap keeps the same relations scan after scan, and every relation left out counted at both its ends. A relation encodes to at most 38 bytes and a process's ends to at most 360, so relations travel in at most 1.2 MiB. Every length or count the kernel supplies in a netlink reply (received with `MSG_TRUNC`, its closing status checked), table row or `fdinfo` is checked before use; a malformed or truncated one is skipped or ends the read, never the collector. A descriptor is classified from its link's text (`socket:[N]`, `pipe:[N]`), which makes no call into any filesystem; only a link with a path, which may be a named FIFO, is followed, with `statx(AT_STATX_DONT_SYNC)` for type and inode, so a slow or hung FUSE or network filesystem is answered from the kernel's inode rather than waited on in most cases (an NFS, CIFS or 9p mount that revalidates anyway can still block that read). Socket inodes past `u32::MAX`, which the unix dump cannot name, are refused. Tables are read through a `/proc/PID` directory opened once, whose `ns/net` is checked against the namespace before and after. The collector marks itself non-dumpable.
- **The restricted peer (ADR-402):** a run sees what its privilege sees, and a privileged run serves its view only to the viewer it was started for.
  - *Privileged* means any capability in `CapPrm` or `CapEff`, or any of the four uids or four gids equal to 0, read from `/proc/self/status` before anything else; a status that cannot be read or parsed counts as privileged. `Hello` says which peer rule applies (section 3.3).
  - *`--viewer <absolute path>`*, the default privileged launch: `sudo --preserve-env=WAYLAND_DISPLAY,DISPLAY,XAUTHORITY procscape-collector --viewer /usr/local/bin/procscape`, or the `setpriv` grant with `--reuid=<user> --regid=<group> --init-groups … procscape-collector --viewer …`. After parsing its arguments, and before it starts any thread or opens any `/proc` descriptor, the collector makes a socket pair (no socket file) and runs its own binary (`/proc/self/exe`) again as a launch child with the pair's end on standard input. The child drops to the invoking user: the real ids when not 0, otherwise `SUDO_UID` and `SUDO_GID` with that user's groups from `/etc/group`; it refuses with neither, with a user that has no `/etc/passwd` entry, or with any id or group of 0. It sets `PR_SET_NO_NEW_PRIVS`, clears the ambient set, empties the inheritable, permitted and effective sets, reads its own status back, and refuses if any id is 0 or not the user's or any capability remains. It refuses a viewer that is not a root-owned executable writable by no group or other user, or of which any component, links resolved first, the user can write, judged by the kernel with `faccessat(W_OK, AT_EACCESS)` as the user; a privileged collector applies the same rule to its own binary. It refuses where the Vulkan loader is older than 1.3.296 (which ignores `VK_IMPLICIT_LAYER_PATH`) and the user has implicit layers in `~/.config/vulkan` or `~/.local/share/vulkan`. It then moves the pair's end to descriptor 3, puts `/dev/null` on standard input, closes every descriptor from 4 up (`close_range`), and execs the viewer with `--collector-fd 3`. The viewer's environment is an allowlist: `LANG`, `LC_*`, `TERM`; `HOME` and `USER` from the user's entry; `XDG_RUNTIME_DIR` as `/run/user/<uid>` once checked to be the user's own `0700` directory; `WAYLAND_DISPLAY` and `DISPLAY` when the launch preserved them, and `XAUTHORITY` only when it names a regular file of the user's that no one else can write; the GPU selectors `WGPU_BACKEND`, `WGPU_POWER_PREF`, `WGPU_ADAPTER_NAME`, `DRI_PRIME`, `__NV_PRIME_RENDER_OFFLOAD`, `__GLX_VENDOR_LIBRARY_NAME` and `MESA_VK_DEVICE_SELECT`; and the Vulkan loader pinned to the system's manifests (`VK_DRIVER_FILES` and `VK_ICD_FILENAMES` listing `/usr/share/vulkan/icd.d` and `/etc/vulkan/icd.d`, or `/dev/null` when there are none; `VK_IMPLICIT_LAYER_PATH` the matching `implicit_layer.d` directories). Everything else is dropped. The collector serves that end alone, returns when it closes, and fails when the viewer exits with an error. An unprivileged `--viewer` run takes the same path, its drop a no-op, except that its own binary is not checked.
  - *The viewer's side:* making itself non-dumpable is the first statement of the viewer's `main`, so no process of the user can ptrace it or take its descriptors; taking `--collector-fd`, which must be a socket above standard error, and marking it close-on-exec comes next. A viewer started that way links over the pair once, never reconnects, and never opens its dev socket. Its window title says the link is privileged, and under X11 warns that other programs can read the window and its input.
  - *The fallback code*, for a privileged collector started without `--viewer`: refused when the collector's ancestry in `/proc` (`comm` and executable name) includes `tmux`, `screen`, `wezterm-gui`, `wezterm-mux-server` or `kitty`, when standard input or output is not a terminal, or when its own binary fails the rule above. The socket is `/run/user/<user>/procscape/collector.sock` for the invoking user (`XDG_RUNTIME_DIR` and `PROCSCAPE_SOCKET` are ignored), its directory `0700` and the socket `0600`, both owned by that user and made through descriptors so no link the user plants is followed; connections of any other uid are dropped. A connection receives `Hello` saying a code is required and nothing else until admitted. Typing `code` on the collector's terminal prints one code to standard output, never to the log: 8 symbols of Crockford's base 32 (40 bits from `getrandom`), good for 60 s and one admission, replacing any earlier one. One viewer is admitted at a time; a connection while it is told so and closed. At most two unadmitted connections are held (a third is closed at once), each closed after 10 s without a correct code or after three wrong ones; ten wrong codes in all stop admission until the collector restarts, which it says on its terminal.
  - *The viewer's fallback:* before it asks for a code, the viewer verifies the server: its `SO_PEERCRED` pid is `Hello`'s, its `SO_PEERCRED` uid is the viewer's or 0, all four uids in its status are that uid and all four gids one gid, it holds `CAP_SYS_PTRACE` in `CapEff`, its name is `procscape-collector`'s, and it is non-dumpable, so the viewer cannot read its `/proc/<pid>/exe`. (ADR-402 asked for that link to be a root-owned `procscape-collector`; it is closed to an unprivileged viewer for every non-dumpable process, so the uids, the name and non-dumpability stand in for it.) Under X11 (`XDG_SESSION_TYPE=x11`, `WINIT_UNIX_BACKEND=x11`, or `DISPLAY` without `WAYLAND_DISPLAY`) it sends no code. Otherwise it closes its dev socket for good: the accept thread stops, every accepted connection is shut down, queued requests are dropped unanswered and a screenshot still pending is not written, and the socket file is removed; if any step fails it does not link. Only then does it read the code on its terminal, echo off, and present it.
  - *Unsafe code:* the workspace denies it, and exactly two functions allow it: `close_range` in the launch child and taking the inherited descriptor in the viewer. `scripts/check-unsafe`, run by `make lint`, refuses any other site.
- **Language:** Rust for both. The viewer uses **Bevy** (ECS, PBR, shadows, wgpu on Vulkan) with **egui** (`bevy_egui`) for panels.

## 3. Data model

Process identity is `(pid, start_time_ticks)`; PID reuse is a new identity. The collector reads a process's start time before and after reading its files and discards the read if the two differ.

- **Process:** identity, parent identity, name (`comm`), command line, uid/euid with user names, RSS, thread count, state, minor and major fault counts.
- **Memory map:** regions sorted by start address, each with start, length, permissions (read, write, execute, shared or private), file offset, device, inode, path id (section 3.3), and the region role from section 3.1. A process whose map could not be read carries the reason; maps are never truncated silently.
- **Relations (ADR-200):** a relation joins two processes by kind (unix socket, pipe, network socket, shared memory) and stands for every kernel object of that kind between them: `(a, b, kind)` with a `count` of the objects and a `candidate` flag, true only when every object behind it was inferred rather than confirmed. A pipe's first end is its writer; for every other kind the first end is the lower identity (section 5's order). Unix sockets pair by the peer inode the kernel reports, pipes and FIFOs by object and access mode, TCP and UDP sockets on this host by reversed address pairs within a network namespace (as candidates: a UDP client and a local server bound to its remote address, or to the wildcard on its port, when that remote address is loopback or one the namespace has; and a reverse found once across namespaces, both ways, off loopback; a tuple or endpoint more than four sockets of different holders share is ambiguous and pairs with nothing, while one the same processes hold answers as one socket; one client socket counts once however many `SO_REUSEPORT` sockets of one process answer it), and shared memory by an object mapped shared by two or more processes, at least one writably, as a star around the earliest-started writer (device nodes other than `/dev/shm/` and `/dev/zero`, and anonymous inodes such as `anon_inode:[perf_event]`, are left out). An object held by several processes on each side pairs every holder with every other while that makes at most 64 pairs, and beyond that forms a star around the earliest-started holder of each side. A process holding both ends of an object has no relation to itself. Each process keeps at most 320 relations of each kind and a scan sends at most 32,768, those standing for the most objects first; the rest are counted in the ends of both their processes. Eventfds, epoll, terminals and other descriptor kinds are not relations yet.
- **Ends (ADR-200):** each process's sockets and pipe ends that form no relation, counted by terminal class: *listening* (unix and inet, with each inet listening socket's protocol, port and scope, distinct, sorted, at most 64 and a count of the rest), *off-host* (talking to an address no namespace read has locally), *unpaired* by kind (unix, pipe, inet: the other side is held by no readable process, or, under `--conceal`, the relation was withheld), and *unplaced* (sockets of a process whose network namespace could not be read, or whose namespace's tables were not read). Ends also count the relations left out by the caps (`relations_left`), say when the process's namespace's tables were cut (`tables_cut`), and say when the unpaired counts are the last complete scan's because a later pass was cut (`unpaired_stale`). Ends also say whether the process's descriptors were read, cut, unreadable or not yet read.
- **Network endpoints:** remote address, port, protocol, optional resolved host name.
- **Activity (optional, eBPF):** file reads/writes with bytes, IPC traffic between endpoints, signals sent, per-CPU scheduling. Activity drives particles and glows; it never changes layout.

### 3.1 Memory regions

One classifier, in the shared protocol crate, assigns each region a **role** that drives color, and an **object** that names what is mapped. Both ends run it on the same fields, so the role never travels on the wire and the collector and viewer never disagree. Before any rule runs, the collector decodes the kernel's octal escapes in paths (`\012` for a newline) and a ` (deleted)` suffix is stripped and recorded as a flag.

| Role | Rule (first match wins) | Color |
|---|---|---|
| guard | no read, write or execute permission | `#0f1d26` |
| kernel | `[vdso]`, `[vvar]`, `[vvar_vclock]`, `[vsyscall]` | `#7a8696` |
| stack | `[stack]` (the main thread's; the kernel has not named thread stacks since 2016, so they read as writable) | `#ab8add` |
| heap | `[heap]` | `#6cda92` |
| shared | shared mapping, `/dev/shm/…`, `/SYSV…` (a private `memfd`, such as JIT code, follows its permissions) | `#e8a65a` |
| code | executable | `#5ddad4` |
| writable | writable | `#347d91` |
| read-only | anything else | `#244b5e` |

Every role is drawn in plain color. Memory worth singling out carries a **mark**: a pattern in a fixed ink from outside the card colors' families, so it reads from afar. A region carries at most one, in this order of precedence:

| Mark | Rule | Pattern | Ink |
|---|---|---|---|
| write + exec | writable and executable (JIT code, or a security smell) | diagonal stripes, rising | `#ffb020` |
| deleted file | a real file deleted since it was mapped (an upgrade under a running process, or a hidden binary); not `memfd`s, System V, `/dev/zero`, `/anon_hugepage` or `/dev/shm` names, which the kernel names deleted or which programs routinely unlink | cross-hatch | `#ff4060` |
| shared | the shared role | dots | `#f2f2f2` |
| address cage | a guard reservation of at least 1 GiB | upright stripes | `#9fe8ff` |

The legend lists the marks under the roles, and the details panel totals each mark present.

| Object | Rule |
|---|---|
| library | file name ending in `.so` or `.so.` plus a version number (`libc.so.6`, not `ld.so.cache`), or ending in `.node` (native Node addons) |
| file | any other absolute path |
| named anonymous | `[anon:<name>]` or `[anon_shmem:<name>]`, keeping the name |
| pseudo | any other bracketed name, or a kernel object such as `anon_inode:[io_uring]` |
| anonymous | no path |

Guard regions hold no memory, so the volume rule draws each at the minimum card volume whatever its size; those of 1 GiB or more carry a **reservation** label (runtime address-space cages). The 64 MiB tails glibc leaves after malloc arenas are guard regions too.

### 3.2 Collection tiers

Measured in one run on the reference desktop without privileges: 854 of 950 processes readable (597 of them kernel threads with no map), 150k regions; reading every `maps` file took ~67 ms on one thread, almost all of it in the kernel; only **6 of 852** surviving processes' maps changed in one second; raw maps text was 15 MB. The 395k-region figure in section 16 came from a privileged run with ~1,070 processes; unprivileged, the other users' maps are unreadable. `scripts/probe-proc.py` repeats the measurement.

- **Landscape tier, every process, every second:** read `stat`, `status` and `cmdline`, and read `maps` as raw bytes. Hash the raw bytes and parse only when the hash differs from the last read. Work is spread across a small thread pool; with four threads the collector reads 950 processes in 20–25 ms and applies the changes in 1–2 ms.
- **Relations tier, every process, every few seconds (ADR-200):** on every k-th tick, k being `--relations-interval` (seconds, default 3) over `--interval`, rounded up and at least 1, counted from the first tick, the same pass also lists each process's `/proc/PID/fd`, the user's own processes first and, under `--conceal`, only theirs,, reads each link's text, follows only a link with a path with `statx` for type and inode, and reads `fdinfo` for each pipe end's access mode, all between the pass's two `stat` reads; it reads the inode of `/proc/PID/ns/net` to group processes by network namespace. Once per scan the collector dumps the unix sockets of its own network namespace with their peers over `NETLINK_SOCK_DIAG` and reads `/proc/PID/net/{tcp,tcp6,udp,udp6}` of one process per namespace, then pairs on its main thread. Shared mappings come from the maps already parsed. Measured unprivileged on the reference desktop (about 970 processes, 290 readable, 14,200 descriptors of which 7,700 have a path, 8 namespaces): about 42 ms of reader time per scan (29 ms descriptors, 0.6 ms dump, 11 ms tables, 2 ms and 43,000 operations pairing), about 1,400 relations and 30 KB on the wire; the busiest single process had 80 relations of one kind. `--dump` prints the figures and `-v` logs each scan. Between scans relations change only by removal (section 3.3). A process started or become the user's own on a scan tick, or whose stored descriptors were dropped, is sent as not yet read whenever that scan does not produce fresh ends for it, its ends keeping what they count, among them the relations left out at it. When a scan's pairing is cut and the own-only pass runs (section 2), an own process the last complete scan counted keeps that scan's unpaired counts and carries `unpaired_stale`; one that scan never counted takes the own-only pass's counts, which may count a peer held by another user's process as unpaired.
- **Focus tier, one process, about once a second:** when the viewer selects a process, the collector reads its `smaps` and adds resident, proportional, swap and anonymous bytes per region. On the measured 6,930-region process `smaps` took 22 ms and 5.5 MB; reading it for every process every second would not be affordable.

### 3.3 Protocol

Frames travel over the Unix socket as a little-endian `u32` length followed by a `postcard` payload; either end refuses a frame over 256 MiB. postcard writes `u16` and wider integers as varints, so small numbers cost one byte.

- **Hello (collector → viewer):** protocol version (4), collector pid, whether other users' addresses are absolute, and the peer rule (ADR-402): *open* (unprivileged, any process of the user), *launched* (the viewer this collector started over a socket pair) or *code required* (a privileged collector's socket, which sends nothing more until a code admits the connection). A version mismatch closes the connection with a message: postcard is not self-describing, so a peer of another version cannot read the frames. The viewer refuses a rule that does not match how it reached the collector: *launched* only over `--collector-fd`, and *open* only from a server of its own uid.
- **Code (viewer → collector) and Admitted (collector → viewer):** before admission, the 8-symbol code; the answer says whether it admitted the connection, how many wrong codes it may still present, and why it was refused: *wrong* (wrong, expired, spent or none issued), *busy* (another viewer is admitted) or *stopped* (ten wrong codes). When admitted, the snapshot follows. A code after admission is ignored.
- **Snapshot:** sequence number, capture time, every process with its full map, the path table, every relation as it stands, and the ends of every process that has something to say (a terminal, or descriptors not fully read); any other process's ends are empty with its descriptors read.
- **Delta:** sequence number and the base sequence it applies to; processes that appeared, sent whole; facts (name, command line, users, parent) that changed; figures (state, threads, RSS, faults) that moved; map changes; identities that exited; new path-table entries; relations that are new or whose count or candidate flag changed; the keys of relations that ended; and each process's ends that changed, whole. Unchanged processes are not sent. The viewer applies processes before relations, so every relation joins two processes it holds. A map change is a **splice**: how many regions at the front and back are unchanged, and the regions between them, since a change usually touches a few regions of a long map. A viewer that receives a delta whose base is not its current sequence, or a splice that does not fit, asks for a snapshot and ignores deltas until it arrives.
- **Relations between scans:** only a relations scan tick's delta adds relations, changes counts and candidate flags, or refreshes ends. On every tick, a process that exits takes its relations with it in the delta that reports the exit, and under `--conceal` a process that stops being the user's own ends its relations and clears its ends in that tick. A process that starts between scans, or under `--conceal` becomes the user's own between them, is sent with ends saying its descriptors are not yet read; descriptors read before an exec or under another identity are dropped and the process waits for the next scan. A scan whose pairing runs out of operations leaves the relations and ends as they were. A relation costs about 20 bytes.
- **Requests (viewer → collector):** *resync* (send a fresh snapshot: on a sequence gap, on demand, and when a capture starts), and *focus* `<identity>` or *focus none*.
- **Focus detail:** the focused process's per-region `smaps` figures, sent each time they are read.
- **Paths:** each distinct path is sent once and then referred to by a numeric id. When the table holds more than 4,096 paths and twice as many as after its last compaction, the collector compacts it to the paths live regions use and sends every viewer a snapshot, which restarts the table.
- **Regions:** each region's start is encoded as its distance from the previous region's end, its size as a length, and its device in the kernel's compact form, so a typical region costs 12–14 bytes. Measured unprivileged with 152k regions: a snapshot of 2.1 MiB, and one-second deltas of 8–50 KB, with spikes of ~150 KB when large processes start (an added process is sent whole). Splicing cut the typical delta from 151 KB to 30 KB. Expected at the reference scale: a ~5 MB snapshot.
- There is no periodic full snapshot; the reference variant's 60-second refresh caused multi-megabyte spikes.

## 4. Scene graph and update model

Lesson from the reference: rebuilding everything per snapshot cost 150–250 ms and filled the heap with short-lived objects, causing a hitch every second. procscape must **update in place**.

- One ECS entity per process tower, memory card (or instanced card range), bus section, family hull, family line section, network marker and file tile.
- Data deltas map to component changes; Bevy change detection decides what is re-uploaded. A delta touching 5 processes touches 5 towers.
- Instanced draws for cards, bus sections and lids, with buffers reused and grown (×1.5) rather than reallocated.
- No per-frame allocation in steady state (glows, particles and label buffers are reused). The one exception is egui's own work for what it draws (the legend, the details panel and the labels): it rebuilds widgets and meshes every frame by design, and takes each label's text by value. The panels cost a small fixed amount; labels are bounded by their fade distance and the view, so their cost follows how many towers are near the camera, never the size of the system.
- **Pacing:** apply deltas at most once per frame budget; coalesce bursts so only the newest state is applied.
- **Pause:** stop applying data; keep merging in the background; resume jumps to the latest state.

## 5. Layout

Coordinates: `x` across, `y` in depth (children toward `+y`), and a floor index; floors are 18 apart. Units are arbitrary; the numbers below are the tuned values. The layout lives in the `procscape-layout` crate, independent of the renderer.

**Cells and gaps:** a tower occupies a 9.6 × 13 cell (nominal footprint 2.2 × 2.2, height 8 plus lid; section 7's volume rule varies both). Packed parts are 6 apart between siblings, family blocks and leaves on one floor, and 18 apart between category sub-cubes, between leaves on stacked floors, and between root trees.

**Tree layout:**

- Each parent stands one cell row in front of its children's block, on the same floor, centred over it.
- Children that have children are their own subtrees; a parent's childless children form one leaf block standing where the first of them would.
- Packs of children, category sub-cubes and family blocks put the busiest socket hub (more than one confirmed peer) in the middle and the rest on whichever side is narrower. Below 6 parts they stay on one row; from 6 they wrap, rows centred.
- Leaves and root trees wrap into left-aligned rows, each row shifted 2.2 sideways. Rows wrap at max(40, widest part, 1.4 × √area), where area sums each part's size including its gap.
- Roots are ordered by identity with `kthreadd` first; the forest is centred on the origin. Identities sort by pid, then start time; a parent outside the set or in a cycle makes a root.

**Leaf blocks:**

- A leaf group of 24 or more with several categories splits into one sub-cube per category, in category order.
- Within a category (or a small mixed group), siblings sharing a family name, 3 or more, get their own block in first-seen order; the rest pool into one block.
- A block (a family block, the pool, or an unsplit group) of 24 or more stacks onto ⌊∛(n · 855.6 / 18²)⌋ floors (24 → 3, 300 → 9), filled with contiguous slices of ⌈n / floors⌉ in sibling order.

**Stable placement:**

- A full layout runs on a connection's first snapshot and on **Rearrange** (`R`); nothing else moves a surviving tower. A resync snapshot reconciles who left and who arrived without moving anyone.
- Every leaf group remembers its slot grid (origin, pitch, columns, stagger, floor). A newcomer joins its own group, most specific first (same parent with its category and family, then category, then family, then parent alone): free holes first, then slots past the group's far edge, on that group's floor at that group's pitch, never overlapping another tower's cell.
- A newcomer without a group, or whose group is boxed in, takes the nearest free cell behind its parent on the parent's floor and counts as **outside its block**; the window title shows the count as a cue to Rearrange.
- An exited process frees its cell and slot for later newcomers.
- On Rearrange, surviving towers glide to their new spots over 0.6 s. The floor and its grid follow the layout's bounds and grow when a newcomer lands past the edge.

## 6. Categories and color

Each process gets a category from its name by ordered pattern rules (first match wins). Category colors drive tower tint, lids, labels, hulls, family lines and buses.

| Category | Color | Examples (kernel / user space) |
|---|---|---|
| graphics | `#ff5fa8` | ttm, sdma, gfx, vcn, crtc, amdgpu / kwin, Xwayland, plasmashell, sddm |
| storage | `#f5b84a` | kblockd, btrfs-*, scsi_eh, nvme, writeback / udisksd, baloo, fuse, postgres |
| memory | `#a98bff` | mm_percpu_wq, kswapd, kcompactd, khugepaged, ksmd, zswap |
| network | `#4fa8ff` | netns, ipv6_addrconf, iwlwifi, cfg80211 / NetworkManager, sshd, avahi |
| devices | `#ff8f4d` | irq/*, acpi, AMD-Vi, hci, tpm / udevd, upowerd, bluetoothd, upsd |
| security | `#ff7a7a` | kauditd / gpg-agent, kwalletd, ksecretd, polkit, ssh-agent |
| message bus | `#3fd9b0` | dbus*, at-spi, xdg-*-portal, dconf |
| media | `#d6e65a` | pipewire, wireplumber, spotify |
| kernel core | `#93a4b8` | kworker, migration, ksoftirqd, cpuhp, rcu*, idle_inject |
| services | `#d8dee6` | systemd*, containerd, dockerd, cron, agetty |
| shell & dev | `#7ee07e` | zsh, bash, tmux, node, npm, python, make |
| apps | `#8be9fd` | chrome, firefox, steam, Discord, slack, dolphin |
| other | `#bef6e8` | anything unmatched |

On the reference machine these rules classified 1,080 of 1,085 processes.

**Family name:** the name with per-instance suffixes removed: text after the first `/` (`migration/12` → `migration`), a trailing `_N`/`-N`, or digits after a letter (`kswapd0` → `kswapd`). A dotted version (`python3.10`) is kept.

A legend lists the categories with their swatches.

## 7. Towers: stacks of memory cards

The look is an old mainframe's racks of memory cards, stacked and stylized, never skeuomorphic.

- **Cards:** cards stack in address order from the floor, separated by a thin gap (0.12, at most 40% of a card's slot so the thinnest cards stay visible); address gaps between regions are not drawn. Card size follows the volume rule below.
- **One card per mapped object:** consecutive regions mapping the same file, by device and inode (a library's read-only, code, read-only and writable mappings, typically four or five), form one card; a path alone is not enough, since distinct `memfd`s share names. The card is striped by role with each stripe's thickness proportional to its region's share of the volume. Every other region is its own card. This replaces striding as the main reduction of the ~370 regions an average process maps.
- **Card cap:** if a tower still has more than 64 cards at its layout, consecutive cards merge evenly by count into 64 striped cards, and each merged card owns the address range from its first card's start to the next merged card's (ADR-300). A merged card shows one stripe for every role and mark inside it, never just the first, ordered by role and then mark, so the same members always draw alike.
- **Selected tower:** expands to one card per region, and with the focus tier (section 3.2) shows resident memory as a solid core inside each card, its volume the resident share and the rest of the card translucent.
- **Card color:** the role color from section 3.1, blended 50/50 toward the tower's category color. A card splits into stripes by role and mark, and a marked stripe carries its mark's pattern (section 3.1). A pattern repeats every 0.4 units on the plane of each face, measured from the box's centre so it moves with its tower and centres on thin stripes; it is antialiased and fades out between 6 and 3 pixels per repeat, so distant towers do not shimmer. Lids, joins and kernel-thread blocks are plain.
- **Stable slots** (ADR-300): a tower's slots and its fit under the volume rule are fixed at its layout: when it first appears, on Rearrange, and when it no longer fits. In a merged tower every card joins the slot whose address range holds it. Otherwise a card keeps its slot while its first region's start survives, and newcomers take the empty slots between their surviving address neighbors, lowest first; a newcomer that took a slot keeps it from then on. A slot changes height only when its own memory does; an unmapped card leaves an empty slot of its height until the next Rearrange. A tower laid out afresh is one whose newcomers outnumber the empty slots between their neighbors, or whose height would pass the cap. Activity at an address therefore lights the same spot every time. Under `--conceal`, another user's start addresses shift when an earlier region changes, so those towers relay out more often (#31).
- Kernel threads have no map: one solid card in their category color.
- A category-colored lid, slightly overhanging (+0.3), height 0.35.

**Volume rule.** Memory reads as card volume, so a large process grows fatter as well as taller and never stands a hundred times higher than a nominal one. Width and height both carry volume; the shape is a best fit within the bounds below, with neither dimension privileged. Starting values, all tunable:

- **Card volume:** `v = (size / ref)^γ`, with γ ≈ ⅓ compressing the ~10⁵× spread of region sizes into a range the scene can draw. `ref` is calibrated at each Rearrange so the median tower stands at the nominal height 8, then held fixed until the next Rearrange so sizes stay comparable over time.
- **Even growth by default:** a card grows evenly in all three directions, width multiplier `m = v^⅓` over the nominal 2.2 footprint and height `h = h₀ · v / m²` (h₀ = 0.25, minimum 0.06).
- **Width bounds:** `m` stays within 0.6–3.0. 0.6 (1.3 wide) keeps the thinnest card visible; 3.0 (6.6 wide) leaves clear space inside the 9.6 x-pitch. Where a width bound binds, height takes up the difference.
- **Broken cards:** a card still taller than 4 at its widest is drawn the way charts draw a broken axis: two clean solid ends (30% each) joined by a translucent section, together 4 tall. The translucent join, tinted in the card's color, marks the elided middle without a literal tear; the card's true size shows on hover and in the details panel. The other cards in the tower keep their true proportions.
- **Tower cap:** a tower's total height is capped at 16 so the tower and lid fit inside the 18 floor pitch of stacked blocks. A layout fits its tower to 14.4, nine tenths of the cap, so its cards can grow before it must be laid out again (ADR-300). A tower over that first widens its cards within the width bound, then breaks its largest cards, lowering the break height toward 1; only if it is still over does it scale card heights down uniformly, and its lid, twice as tall, then marks it as clipped.
- **Merged cards:** a card standing for several regions carries the volume of their summed size.
- **Size source:** card volume comes from virtual size, read from `maps` for every process. Guard regions (section 3.1) count as one 4 KiB page, so a multi-terabyte cage reads as present without dwarfing the tower. Resident size is shown only for the selected tower, from the focus tier.

## 8. Family hulls

- Childless siblings with the same family name and category, 3 or more, form a family.
- Each family is split into spatial clusters by linking members within one grid step (|dx| ≤ 30, |dy| ≤ 34, |dz| ≤ one floor). A stray member never stretches a hull; clusters of 3+ get one.
- The hull is the convex hull of the members' tower corners padded by 2 — slanted faces where rows are ragged. Translucent fill (~5%) and edges (~40%) in the category color.
- One label per hull: `family ×N`. Members show their own labels only when the camera is close (< 45) or they are selected.
- Members are ordered by PID and step through a narrow brightness ramp so identical towers read as a sequence: from colors scaled a sixth toward black to colors mixed a sixth toward white, evenly. Mixing toward white never clips a bright channel, so every member keeps its category's hue.

## 9. Connections: buses in floor trays

Every relation is drawn at all times, quiet enough to read as infrastructure under the towers (ADR-301).

- **A bus is one swept band:** a cross-section 0.1 high and 0.3 wide, wide side horizontal, swept along one centreline from port to port, so it has no joints and never twists. Its color is its category's, drawn toward the floor, and its kind shows as a pattern laid along the band's wide faces in a lighter tone of that color: unix sockets plain, pipes diagonal stripes, network sockets dots, shared resources crosshatch. A single band's pattern follows it, one repeat across its width; a trunk's is drawn in world units on its face planes, like a card's but from the world's origin, since the buses sharing a trunk share its faces; it shows a short seam where a trunk bends between level and upright, and changes phase where a band leaves its trunk. A pattern fades to the plain color where a repeat would be too small to see.
- **Direction (ADR-302):** a single band shows which way its data runs with ArchiMate's arrowheads, filled and in a pale tone of its color: on a pipe they point from writer to reader (flow); on a socket they come in pairs pointing apart (two-way access); a shared resource has none. Each band's origin is a pipe's writer end, or otherwise the end its route starts from; the first mark sits 2 band widths from it and the rest every 8, and a mark that would cross out of its single-band stretch, past an end or into a trunk, is left out. A trunk carries no marks, since its buses may run either way. A pipe's writer is the first end of its relation as the collector sends it; the demo makes up its pipes' directions. A candidate relation (ADR-200), inferred rather than confirmed, is drawn like any other but carries no marks, and the details panel names it inferred.
- **Ports:** a bus plugs into its tower perpendicular to the face of the tower's selection box, at mid-height, and bends flatwise down to the floor. A face's ports start at its middle and spread out as needed, one bundle per kind and category, ordered by the direction their routes head.
- **Paths:** a route leaves the +x face of its lower-identity endpoint and enters the −x face of the other, so a reversed relation follows the same path. It runs in the column tray beside the first tower, along a row tray, and in the column tray beside the second: at most four turns on the floor. A route to another floor climbs a riser beside the upper endpoint.
- **Trays:** each floor's trays run along the gaps between columns and rows of cells, their edges drawn as faint rails. Within a tray, bands lie in lanes ordered by kind (unix socket, pipe, network, shared) and then category; buses of one kind and category on overlapping stretches share a lane, side by side. Parallel trays that would run into each other are laid out as one.
- **Trunks:** a group sharing a port or a lane collapses into a trunk once it reaches the trunk threshold (8 by default, `--trunk-at N`): one centreline, twice a band's thickness, ruled by the shader into one lane per bus at any distance. A bus leaves a trunk where its way parts, and the trunk narrows behind it.
- **Bends:** turns on the floor are in-plane bends (centreline radius 0.5), climbs are flatwise bends (radius 0.2); buses turning together nest about one centre, or share one radius where the legs are too short.
- **Crossings:** where two bands cross on one plane, the one running in depth hops over the other with 0.15 clear.
- Routes are recomputed as a global pass when the relations change, or a tower at the end of one; a relation whose object count alone moved reroutes nothing. The viewer draws the collector's relations, and the demo synthetic ones.
- **Terminals (ADR-303):** sockets that form no bus end in one terminal per process and class, in front of the tower's +z face, a face buses never use: in a row across it, listening, unpaired and unplaced from −x to +x, 0.3 apart. Each takes one stub per kind, a band of a bus's cross-section and pattern in the tower's bus color with no direction marks, out of the face at mid-height, down to the floor and out to its end-piece, whose far side stands 1.8 from the face, or up to 2.3 where a large end-piece leaves no floor run within 1.8 (the stub's 0.4 and a band width of 0.3 before it, and the deepest end-piece at its largest, 1.6); where a band or rail comes within 0.1, one that reaches out past the face from behind it included, the floor run shortens, and with no room on the floor the end-piece sits on the stub's end against the face. A listening port ends in a faceted ball 0.8 across, a peer out of sight in a box 0.8 × 1.2 × 0.8 drawn only in dashed edges (6 px dashes, 4 px gaps, 1.5 px wide) in the bus's pattern ink, and unplaced sockets, of no known kind, on a plain grey stub in a low grey translucent cloud of three flattened spheres about 1.2 across. An end-piece's scale is 1 + 0.25 × ⌊log₂ n⌋ for n sockets, at most 2. A class that empties holds its last count for 5 s; a process that exits takes its terminals at once. Terminals are placed after routing and never enter it; a process's row is placed again only when its terminals, its tower or the routing change, and the rest are kept as drawn and updated in place (section 4). Off-host connections have no shape until the strata decision pending in PR #62 (branch `adr/landscape-strata`, ADR-304 there) replaces ADR-303's gateway; the details panel and the legend count them. <!-- adr-cite-ignore: ADR-304 is not on this branch --> The demo supplies synthetic ends in every class.

## 10. Light pipes

Buses are the place to see data move. With activity probes on, each connection lights up as it carries traffic.

- A bus glows from within (emissive) in its category color when its members carry IPC traffic. Brightness follows throughput on a log scale and decays over about a second when traffic stops; idle pipes sit at their dim base color.
- Pulses travel along the route in the direction of the transfer, from the writing endpoint to the reading one: short bright segments moving at a steady speed, spaced by message rate.
- A bundled bus shows the sum of its members' traffic; selecting one connection isolates its pulses and dims the rest.
- Floor tinting under a bus brightens with the same signal, so busy corridors read from far away.
- A bloom pass gives glowing pipes a soft halo without washing out the solids.
- Network markers and file tiles use the same treatment for socket and file I/O.

## 11. Capture journal

The stream can be captured to a file so a moment can be kept and examined later. Capture is off by default.

- **Capture:** the user starts and stops a capture explicitly. While it runs, the viewer appends every received frame (full snapshots, deltas and activity) with its timestamp to the capture file. Frames are the wire format, so a later replayer can feed a capture through the same code path as a live socket.
- **Self-contained:** a capture begins with a full snapshot, so the file stands on its own. The collector supports a request for a fresh full snapshot for this purpose.
- **Visible state:** the UI shows clearly when a capture is running and how large it has grown.
- **Privacy:** captures contain command lines, environment-derived data and memory maps. They are written by the unprivileged viewer only, with mode `0600`, under the user's data directory, and never by the collector.
- **Replay is deferred.** Timeline playback, scrubbing, speed control and keyframe seeking are out of scope until captures exist and are in use; the format above keeps that path open.

## 12. Family lines

Parent→child lines run on the child's floor with right-angle bends (via the midpoint row), merged where they overlap; a child on a higher floor is reached by a riser from the parent's roof. They take the child's category color at 40% strength; selecting a process brightens its ancestors and descendants to full strength.

## 13. Visual style

From the knowledge-graph explorer this project borrows its look, re-implemented here:

- **Two-tone faceted solids:** opaque, lit, with the principal edges (dihedral angle above ~25°) darkened to 45% of the face color, about 1.5 px wide at any zoom. Face diagonals of a box never show.
- **Lighting:** no light follows the camera, so shading and shadows hold still while it orbits, pans or flies. Ambient light plus two lights fixed in the world: a sun raised about 49°, standing to the left of the default view and a little toward the viewer, and a weaker fill from the opposite side, lower and casting no shadow, so every side face of a tower takes some light.
- **New in procscape:** hard specular highlights on flat faces (PBR with low roughness on lids and cards), real shadows from the sun onto floors and neighbors, a subtle dark skybox in the current palette (background `#03090e`), a grid floor, and a translucent slab under each floor of a stacked block above the ground.
- Antialiasing (MSAA) on; render scale adapts downward only if FPS falls.

## 14. Labels

- Process labels sit above the lid in the category color.
- Unselected labels fade between 90 and 140 units from the camera; hull labels, which name a whole family, fade between 250 and 400.
- The same text is drawn at most once per 120 px of screen.
- Labels never overlap; nearer and selected labels win. No label is drawn over the inspector's panel (section 15), the selected tower's included.
- A terminal (ADR-303) is labelled within 45 of the camera, and every terminal of the selected process at any distance, after process and hull labels: a listening one with up to three ports in the collector's order, as `tcp/22`, a loopback one followed by `local`, then `+N` for the rest and those the collector left out, then `unix ×n`; a UDP port in Linux's ephemeral range (32768–60999) is never named and counts into `+N`. An unpaired one reads `unseen ×n`, an unplaced one `unplaced ×n`.

## 15. Interaction

- **Orbit** (drag), **pan** (right drag), **zoom** (scroll), **Fit all**.
- **Fly mode** (F): pointer-lock mouse-look; W/S along the view, A/D strafe, E/Q up/down, Shift ×4; speed scales with world size; Esc returns to orbit with the target placed ahead of the camera.
- **Hover** highlights the card under the cursor and shows a tooltip: object name or path, role, permissions, size in binary units (KiB, MiB, GiB), address range, file offset, and resident size when the focus tier has it. Picking tests the ray in the tower's own coordinates, so towers on upper floors report the right card.
- **Select** a tower, card, bus, hull member, file tile or network marker; selecting a tower also focuses the collector on it (section 3.2). A click on a terminal's end-piece selects its process and opens the terminal's own panel (ADR-309).
  - Selections live in panel slots (ADR-311): the process slot, holding a tower or one of its terminals, and the bus slot. The memory slot is accepted but not yet built. Each slot holds its own selection and opens its own panel, so a process's and a bus's panels stand open together: a click on a tower changes the process slot and leaves the bus slot alone, and a click on a bus the reverse.
  - A left click whose pointer stays within 5 px of where it was pressed selects; a press that strays farther is a drag and orbits. A click on empty floor clears every slot. `Esc` while orbiting closes one panel, the bus's before the process's; a panel's close button closes its own. The selected process exiting clears its slot, and so does the selected bus's stretch no longer being routed. A press over an egui panel, or one that outlasts entering fly mode, selects nothing, and while a panel's text box has the keyboard no key acts on the scene. A click passes through the translucent slabs of upper floors, and skips a tower the camera stands inside.
  - A click picks a bus by its centreline as drawn. A ray that passes within a band's half width meets the band, and of the bands and boxes it meets the nearest wins, so a bus hopping over another is picked over the one under it and a tower in front of a bus over the bus. Only where the ray meets nothing does a near miss count, within 5 px beside a band. The bus is selected at the point on its centreline the click was nearest. A click on a stretch carrying several buses, as a trunk does, selects all of them until one is chosen from the panel's list; when the bus it was keyed to closes or is routed away, the selection passes to another it held that still runs there, and clears only when none does.
  - The selected tower is outlined by a pale wireframe box (`#d1ffce`, 2 px) standing 0.3 clear of its sides and top with its base just above the floor (0.1), so its bottom edges are never buried, and its label is drawn in full at any distance and placed before every other.
- **Inspector** (ADR-309, ADR-311): each slot's panel stands beside its object in screen space, 40 px off its outline on the side with the most room, moves with it as the camera moves, and is joined to it by a 1.5 px hairline in its colour that ends on the object as drawn: the centre of a tower's lid, the top of a terminal's end-piece, or the point on a bus's centreline where it was clicked. Panels are placed in slot order, process before bus, each keeping off those placed before it by the same rule. A hidden object's hairline is dashed; an object out of view leaves its panel at the window edge, the hairline ending in an arrowhead toward it. `I` or a panel's dock button docks every panel in one column at the window's top right, in slot order and still joined by their hairlines; every docked panel but the last takes at most an even share of the window's height, and each scrolls within what it is given. A terminal's panel shows its class's count from the last scan by kind, a listening terminal's ports, and what the Sockets section says of that class. The memory page inspector, the memory slot's panel with region rows calling out their stripes on the card, is accepted and not yet built.
  - A bus's panel names its relation's two ends by process name and PID, the writer and the reader for a pipe; its kind; which way it runs (writer to reader for a pipe, both ways for a socket, none for a shared resource); and whether the relation was confirmed by the kernel or inferred (ADR-200's candidate).
  - Where the clicked stretch carries several buses, the panel says how many and lists them in sections that fold away, by kind and then by the end most of them share, each header with its count. A text box narrows the list to the buses whose kind, names or PIDs hold the typed text, ignoring case; headers then give matched of total, and a section with no match is left out. The filter lasts as long as the click: choosing a bus from the list keeps it, a new click clears it. Choosing a bus shows its details above the list.
  - The selected buses change colour along their whole routes, port to port with risers, bends and hops, to the selection colour (`#d1ffce`) with their kind's pattern and marks: every bus a clicked stretch carries until one is chosen, then the chosen one. A trunk is recoloured where a selected bus runs in it, since its lanes belong to no one bus. Closing the bus panel restores the colour.
- **Details panel** (egui), the selected process's inspector panel: PID, parent, users (named from `/etc/passwd`, the effective user shown only when it differs), state, threads, resident size, page faults, command line, and a memory section. It closes with its own button, which clears the selection. A drag that starts on a panel, or a scroll over one, is the panel's; a drag that starts in the scene keeps moving the camera as the pointer crosses a panel. Until the selected process's details arrive the panel says it is reading, or that the collector is unavailable. The link rebuilds the selected process's details after each frame it applies, so the panel never holds more than one process.
  - totals by role as one horizontal stacked bar with a legend: each role's virtual size and region count, the bar weighing a guard region as one page as the tower does (section 7);
  - an address-space strip with the gaps compressed, linked to the tower so hovering either highlights both;
  - a region table grouped by mapped object, collapsible, sortable by address, size or resident size, with resident and proportional sizes once the focus tier has read them;
  - a sockets section (ADR-303): its buses by kind with the objects they stand for and how many are inferred; its terminals by class with their counts by kind; its off-host connections; whether its descriptors were read, cut, unreadable or not yet read, or, for another user's process under `--conceal`, not read at all; why an unpaired or unplaced count may stand, and when the unpaired counts are the last complete scan's; relations the collector's caps left out; whether its namespace's tables were cut; and its listening ports with protocol, port and scope, then `and N more`.
- **Memory legend:** the role colors and the marks from section 3.1 next to the category legend, then the bus kinds and direction marks, and a Terminals group: each class's end-piece as an icon, and the landscape's off-host connections as a count.
- **Search** by PID or name filters what is drawn.
- **Pause (P)** and **Rearrange**.
- **Fault glow:** until activity probes exist, minor and major page faults per second from `stat` drive a glow at the tower base, so busy processes read from a distance.

## 16. Performance budget

Measured scale on the reference desktop: 1,068 processes, 395,116 memory regions, 6,816 relations. Targets on that machine:

- Steady 60+ FPS while orbiting, with no frame over 33 ms caused by data updates.
- Applying a typical delta: under 8 ms of main-thread time, spread across frames if needed.
- No steady-state heap churn; memory stable over an hour.

Known exception: routing is one global pass over every relation, about 175 ms at a live desktop's 1,400 relations, so a frame that applies a relation change or moves a tower a bus reaches runs well over 33 ms. The pass runs only on those changes, never for a tower no bus reaches or for a count that moved; its cost is #48.

Lessons carried over: never rebuild the scene wholesale; reuse per-process derived data when the input is unchanged (memory-card layout was 200 ms → 20 ms with this alone); cache routes; measure with named spans before optimizing.

## 17. Milestones

1. **Collector skeleton:** landscape tier (stat, status, cmdline, maps with raw-hash change detection) on a thread pool; region classifier; Unix socket with peer check; hello, snapshot, delta and resync; a CLI dump for testing.
2. **Viewer skeleton:** Bevy app, camera (orbit + fly), grid floor, skybox, towers as single solids from the snapshot.
3. **Layout:** tree layout, leaf/branch wrapping, sub-cubes, family blocks, stacking, slot-grid placement of newcomers, Rearrange with gliding, floor following the layout.
4. **Towers:** object cards with role stripes, the volume rule, stable slots, tint, lids, two-tone faceted material, speculars, shadows.
5. **Categories and hulls:** classification, legend, family clusters, convex hulls, labels.
6. **Connections:** relations in the collector; routing, lanes, rounded corners, bundling; floor tinting.
7. **Interaction:** hover and card picking, selection, focus tier, details panel with the memory section, search, pause.
8. **Activity:** eBPF probes in the collector; light pipes, pulses and glows.
9. **Capture journal:** start/stop capture to a file, beginning with a full snapshot. Replay comes later.
