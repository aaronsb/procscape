---
contract: adr/v1
kind: decision
verb: add
capability: exposure
basis:
  - operator: aaronsb
    level: directed
    said: "I'm curious to see what we come up with a security recommendation on root's memory. my guess is restricted peer. once I'm using root, everything is off the table. the larger broad security posture is 'run as user, see user accessible things - run as root, see everything' that's the differential"
    via: operator direction in the session, relayed verbatim by the coordinating session
  - operator: aaronsb
    level: directed
    said: "and when run as root, we can keep to restricted peer (the user)"
    via: operator message in the session, relayed verbatim by the coordinating session
  - operator: aaronsb
    level: directed
    said: "The user's launched viewer only (Recommended)"
    via: "session question 'When the collector runs as root, the peer is restricted to \"the user\". Which do you mean?'; chosen option's description: 'Only the viewer started alongside the root collector can connect (socket pair or per-launch secret). Other processes running as you — a browser, an extension — cannot reach root's view.'; rejected: 'Any process running as the user' ('Any process with your uid may connect (today's socket check). Simpler, but anything in your session can then read what root sees, memory included.'); option labels were agent-written"
  - operator: aaronsb
    level: directed
    said: "Bytes are essential"
    via: "session question on ADR-311's not-confident probe: 'The reference app's slice view showed the actual bytes in memory (hex / disassembly), which needs ptrace-level privilege. ADR-311's panel shows what the kernel's memory map says about the slice (address, size, permissions, backing file, role) and leaves the bytes out. Is that right for now?'; chosen option's description: 'The slice panel should show contents in its first slice; needs a security decision first.'; rejected: 'Leave bytes out for now (Recommended)', 'Plan for bytes later'; option labels were agent-written"
  - operator: aaronsb
    level: directed
    said: "On whenever privileged"
    via: "session question 'Memory bytes appear only when you start the collector with its privileges AND a --read-memory switch; otherwise the panel says which is missing. Is turning it on at launch fine?'; chosen option's description: 'No extra switch: a privileged run reads memory by default.'; rejected: 'Yes, opt-in at launch'; option labels were agent-written"
  - operator: aaronsb
    level: directed
    said: "if we launch privilged then we already technically have access to root processes don't we? we shouldn't obscure that this is possible"
    via: "session question 'Bytes are shown only for your own processes, never root's or another user's, even when a privileged collector could read them. Enough?', answered in the operator's own words"
  - evidence: "Reading of the collector and protocol on main at 31c9b45, the finding this record rests on: procscape-protocol local_socket.rs binds the collector's socket at $XDG_RUNTIME_DIR/procscape/collector.sock, mode 0600 in a 0700 directory, and peer_is_current_user admits a peer by its uid alone (SO_PEERCRED); procscape-collector server.rs accepts every such connection, up to MAX_VIEWERS = 8, and sends each the same Hello, snapshot and deltas. So a privileged collector, which sends every user's maps with absolute addresses by default (ADR-400), already serves root's view to any process of the user that connects, not only the viewer. Memory reads would widen that hole; they do not create it. The collector and the viewer are started separately (README), the viewer connects by path and retries every 2 s (link.rs), nothing passes a descriptor between them, and the collector marks itself non-dumpable (main.rs)"
  - evidence: "Design security review of this record, 2026-10-15, before it landed (relayed by the coordinating session): two glaring findings, the viewer's dev socket bypassing the restricted peer (G1) and a uid-0 collector launching a root viewer (G2); four significant, privilege detection failing open (S1), the fallback code (S2), the real bar against code already running as the user (S3) and reads blocking on FUSE or network filesystems (S4); and nine minor (M1 to M9). The record was revised for each before landing; see Revisions"
  - evidence: "Reading of the viewer on main at 31c9b45 for the review's G1: procscape/src/dev.rs (cargo feature dev) binds $XDG_RUNTIME_DIR/procscape/viewer-dev.sock through local_socket, admitting any process of the user by uid, and answers select <pid>, look, click and screenshot <absolute path>; ADR-311 adds select <pid> slice <address>. make preview, make headless, scripts/capture, scripts/shots and scripts/scenario-fly build with --features dev"
  - evidence: "Measured on the reference desktop, 2026-10-15, unprivileged (CapEff 0) with /proc/sys/kernel/yama/ptrace_scope = 1: a probe script that tried a 16-byte process_vm_readv of every process of its own user whose map it could read (it recorded only success or the errno, never the bytes) was refused with EPERM for 176 processes and allowed for 74; 11 more had maps it could not read. The 74 were Chromium- and Electron-based applications, Flatpak sandbox processes and one Python application, presumably processes that name any process as a permitted tracer (PR_SET_PTRACER); that cause was not verified per process. The host's sudo is 1.9.17p2"
  - upstream: "Linux process_vm_readv(2): reading another process's memory needs a PTRACE_MODE_ATTACH_REALCREDS check. Linux Yama (Documentation/admin-guide/LSM/Yama.rst): with ptrace_scope 1, attaching is limited to descendants and declared tracers unless the caller holds CAP_SYS_PTRACE. ptrace(2) and proc(5): a non-dumpable process refuses ptrace and the /proc files guarded by ptrace access to any caller without CAP_SYS_PTRACE in its user namespace, whatever Yama says. pidfd_getfd(2) needs the attach mode. sudoers(5): sudo closes descriptors above 2 before running a command unless closefrom_override allows -C. That a collector holding CAP_SYS_PTRACE can read every process is inferred from these rules, not measured here"
  - upstream: "Linux capabilities(7): when a process with uid 0 execs, its permitted and effective sets become full unless SECBIT_NOROOT is set, so clearing the ambient and inheritable sets does not unprivilege a uid-0 child; prctl(2) PR_SET_NO_NEW_PRIVS; close_range(2); getrandom(2); the PROCMAP_QUERY ioctl on /proc/PID/maps (Linux 6.11)"
  - upstream: "SPEC §2: the collector needs cap_sys_ptrace and cap_dac_read_search to read every user's maps, and cap_bpf and cap_perfmon for activity, granted for one run (setpriv, ambient capabilities) instead of persistent file capabilities; its socket admits any process of the collector's user, which the collector cannot tell from the viewer; it should stay small enough to audit by eye. SPEC §11: a capture appends every received frame to a file. GitHub issue #60: statx on descriptor paths on NFS, CIFS or 9p can block. GitHub issue #79: state snapshots, future work"
  - precedent: ADR-400
  - precedent: ADR-401
amends:
  - ADR-400#consequences
observable:
  - "run: the collector started unprivileged; it serves its usual socket to any process of the user, and its memory panel shows bytes where the kernel allows (the user's processes that permit any tracer) and says the kernel refused elsewhere"
  - "run: `sudo procscape-collector --viewer /usr/local/bin/procscape`, and the setpriv form with --reuid; no socket file appears under $XDG_RUNTIME_DIR/procscape; the viewer runs as the invoking user with every uid and gid non-zero, CapPrm and CapEff empty and NoNewPrivs 1 in its /proc status; root sees the pair's end in /proc/<viewer>/fd and nothing else above 2; the collector exits when the viewer does"
  - "run: --viewer given a relative path, a path the user can write, or a path under a directory the user can write, is refused before anything starts; with uid 0 and no SUDO_UID, the launch is refused"
  - "run: a dev build of the viewer started with --collector-fd, or one admitted by code to a privileged collector, has no viewer-dev.sock, and `procscape dev ping` fails"
  - "run: the collector started privileged without --viewer; it prints nothing until the operator types `code` on its standard input, then a code good for 60 s; a connection by path gets a Hello saying a code is required and nothing else; a second program of the user receives no snapshot, delta or memory, is closed after 10 s or three wrong codes, and cannot connect while a viewer is admitted"
  - "run: a program of the user that binds an impostor socket at the collector's path is refused by the viewer before it asks for a code, because the peer holds no CAP_SYS_PTRACE or its pid differs from Hello.collector_pid"
  - "run: the collector started with --conceal, privileged or not; every memory request is answered 'withheld under --conceal'"
  - "run: a memory request whose offset plus length overflows, or ends past its region, is refused unread (a unit test with u64::MAX)"
  - "run: a read of a region on a FUSE or network filesystem is refused; a read that blocks past 250 ms is abandoned while the collector keeps sending deltas"
  - "run: cargo test -p procscape-collector peer and memory, for privilege detection failing closed, the child's drop of privilege, the socket pair, the code (on request, expiry, single use, one peer, attempt limits, pre-code timeout), the region allowlist, the 128-byte bound with checked arithmetic, one pending request, the rate limit, identity checked before and after with a pidfd, zeroed buffers, and no bytes, codes or absolute addresses in any log line; cargo test -p procscape link and dev, for memory frames kept out of captures and the dev socket kept closed"
  - "run: a dev client connects to a dev build's viewer-dev.sock before the viewer is admitted by code; once the viewer sends the code, that client's connection is shut down, its later requests get no reply, and the socket file is gone"
  - "run: the collector started privileged without --viewer inside tmux, screen, WezTerm or kitty refuses the fallback and names --viewer; under sudo, its socket is /run/user/<SUDO_UID>/procscape/collector.sock owned by that uid, and a peer of any other uid is refused"
  - "run: with a user-writable Vulkan ICD or implicit-layer manifest under ~/.local/share/vulkan, a privileged viewer loads only system manifests, or refuses where the loader cannot be pinned; on a hybrid laptop, DRI_PRIME and __NV_PRIME_RENDER_OFFLOAD still select the GPU"
  - "review: a security review of the implementation, covering the privileged socket, the launch of the viewer, the dev socket and the memory reads, recorded on its pull request before it merges"
agent:
  name: claude
  model: claude-opus-5-5
considered:
  - operator: aaronsb
    said: "On whenever privileged"
    via: "session question 'Memory bytes appear only when you start the collector with its privileges AND a --read-memory switch; otherwise the panel says which is missing. Is turning it on at launch fine?'; chosen option's description: 'No extra switch: a privileged run reads memory by default.'; rejected: 'Yes, opt-in at launch'; option labels were agent-written"
    covers: [switch]
  - operator: aaronsb
    said: "if we launch privilged then we already technically have access to root processes don't we? we shouldn't obscure that this is possible"
    via: session question 'Bytes are shown only for your own processes, never root's or another user's, even when a privileged collector could read them. Enough?', answered in the operator's own words
    covers: [whose]
  - operator: aaronsb
    said: "and when run as root, we can keep to restricted peer (the user)"
    via: operator message in the session, relayed verbatim by the coordinating session
    covers: [peer]
  - operator: aaronsb
    said: "The user's launched viewer only (Recommended)"
    via: "session question 'When the collector runs as root, the peer is restricted to \"the user\". Which do you mean?'; chosen option's description: 'Only the viewer started alongside the root collector can connect (socket pair or per-launch secret). Other processes running as you — a browser, an extension — cannot reach root's view.'; rejected: 'Any process running as the user' ('Any process with your uid may connect (today's socket check). Simpler, but anything in your session can then read what root sees, memory included.'); option labels were agent-written"
    covers: [peer]
  - operator: aaronsb
    said: "adr-402 captures what we discussed and my intentions"
    via: session message after reading the record
  - operator: aaronsb
    said: "Accept it now"
    via: "session question 'should I accept it now along with ADR-311, or keep it proposed until its implementation and security review?'; rejected: 'Approve content, keep proposed'; option labels were agent-written"
  - operator: aaronsb
    said: "Best-effort in desktop terminals (Recommended)"
    via: "session question, relayed by the coordinating session with the operator remote, on how strict the fallback code's terminal check should be once the re-review of PR #97 showed VTE terminals expose their text over AT-SPI, alacritty has a default IPC socket and Konsole has D-Bus; rejected: 'Console-only fallback', 'Keep the current allowlist'; option labels were agent-written"
concern:
  - said: "G1 (design security review, glaring): the viewer's dev socket admits any process of the user by uid and offers select, look, click and screenshot, so it bypasses the restricted peer; a screenshot carries root's maps, and with ADR-311's slice panel, memory bytes as pixels"
    resolve: "A viewer started with --collector-fd, or admitted by code to a privileged collector, never opens its dev socket"
    raised: 2026-10-15
    answer:
      operator: claude
      said: "Decided in decision 3 (the viewer's side) and added to the review list and observable; see Revisions"
      via: this record, revised before landing, 2026-10-15
  - said: "G2 (design security review, glaring): a collector started with sudo runs as uid 0, and a uid-0 child gets a full capability set on exec whatever its ambient and inheritable sets, so --viewer would launch a root viewer that reads the user's environment and $HOME (Vulkan implicit layers, VK_*, MESA_*, WGPU_*, XDG): code execution as root for any program of the user"
    resolve: "The child drops to the invoking user's uid, gid and groups, sets no_new_privs, clears ambient and inheritable, refuses to exec with any id 0, closes every other descriptor, and execs only a root-owned absolute path with an allowlisted environment"
    raised: 2026-10-15
    answer:
      operator: claude
      said: "Decided in decision 3 (a), with sudo kept working by dropping to SUDO_UID and SUDO_GID, and the setpriv --reuid form named as the other supported launch; see Revisions"
      via: this record, revised before landing, 2026-10-15
  - said: "S1 to S4 (design security review, significant): privileged detection missed cap_bpf and cap_perfmon and failed open; the fallback code stood on the terminal, admitted many peers and could be phished by an impostor socket; the record did not state the real bar against code already running as the user; and a read of a FUSE or network-backed region can block holding the target's mmap lock"
    resolve: "Privileged means any capability or any id 0, failing closed; the code is printed on request, expires, is random, admits one peer, and is asked for only after the viewer verifies the server; the bar is stated with what is not stopped; reads run off the state thread with a timeout, and FUSE and network-backed regions are refused"
    raised: 2026-10-15
    answer:
      operator: claude
      said: "Decided in decisions 1, 3 (b), 6 and 7 and in Consequences; see Revisions"
      via: this record, revised before landing, 2026-10-15
  - said: "M1 to M9 (design security review, minor): pidfd and request-time region checks, checked arithmetic, pre-code limits, the viewer's first statements, the non-dumpable claim and wording, log lines without absolute addresses, how zeroing is done, spawning before threads, and what a capture of a privileged run does"
    resolve: "One sentence each in the decisions"
    raised: 2026-10-15
    answer:
      operator: claude
      said: "Each fixed where a sentence does it; see Revisions"
      via: this record, revised before landing, 2026-10-15
  - said: "N1 to N3 (re-review at 904b037, significant): a terminal multiplexer lets a program type `code` and read the fallback code; closing the dev socket did not cover connections already accepted; the fallback was unspecified for a uid-0 collector"
    resolve: "Refuse the fallback under a detected multiplexer; close the accept thread, accepted connections and request servicing before sending a code; place and own the socket under /run/user/<SUDO_UID>, admit only that uid, and have the viewer accept a server of its own uid or 0"
    raised: 2026-10-15
    answer:
      operator: claude
      said: "Decided in decision 3 and observable; see Revisions"
      via: this record, revised before landing, 2026-10-15
  - said: "M-a to M-h (re-review at 904b037, minor): impostor via a handed-off socket and a setuid exec; user ICD manifests and old loaders; GPU selection on hybrid laptops; the display lost under plain sudo; further not-stopped examples; a privileged collector run from a user-writable path; group and ACL write access; denial of service under sudo"
    resolve: "One sentence or bullet each in decision 3 and Consequences"
    raised: 2026-10-15
    answer:
      operator: claude
      said: "Each folded in; see Revisions"
      via: this record, revised before landing, 2026-10-15
status: accepted
date: 2026-10-15
deciders:
  - aaronsb
related: []
---

# ADR-402: A run sees what its privilege sees, and a privileged collector serves its view, memory included, only to the viewer it was started for

## Summary

- **Decided:** The principle is the privilege differential: run as the user, see what the user can see; run as root, see everything. A privileged run's view goes only to the viewer it was started for, and that viewer runs as the user, never as root.
  - **Unprivileged:** the collector keeps its socket. Any process of the user may connect, and it shows only what the user could read anyway, memory included: the kernel allows what it allows.
  - **Privileged:** any capability, or any id of 0. The collector serves its *whole* connection, maps, relations and memory alike, only to its restricted peer.
  - **The peer:** the viewer the collector starts over a socket pair, with no socket file. The child drops to the invoking user and execs only a root-owned absolute path with an allowlisted environment.
  - **Fallback:** where the viewer cannot be started that way, a filesystem socket serves nothing until a short-lived code is presented. The operator asks the collector for the code, and the viewer asks for it only after verifying that the server holds the privilege.
  - **Dev socket:** a viewer serving as a privileged peer never opens it.
  - **Reach:** a privileged run reads any process its privilege reaches, root's and other users' included, and says so.
  - **Memory reads:** on demand only, one region and one window of at most 128 bytes, on their own thread, never streamed, polled, cached or stored, and contents are never logged. `--conceal` withholds all contents.
  - **Review:** the implementation needs a security review before it merges. Revised before landing after a design security review (Revisions).
- **Trades away:** the finding behind it is that a privileged collector *today* serves root's view, every user's maps with absolute addresses, to every process of the user that can reach its socket. Memory reads would turn that into a path to root's secrets.
  - **What the restricted peer closes:** any program that merely connects.
  - **What it does not close:** code that already runs as the user and can write the user's files at any earlier time, which can wrap the operator's own `sudo` (Consequences states this bar).
  - **Costs:** a privileged collector and its viewer start and stop together, the viewer must be installed root-owned, and a privileged run serves no dev tools or second viewer.
- **One-way?** No. A launch shape, a peer rule and a protocol message, with nothing stored; reversible in one session. Contents once shown cannot be unseen.
- **Probes:**
  - *Confident (switch):* answered "On whenever privileged". There is no extra switch.
  - *Not confident (whose):* answered "if we launch privilged then we already technically have access to root processes don't we? we shouldn't obscure that this is possible". A privileged run reads any process its privilege reaches.
  - *Confident (peer):* you guessed "restricted peer", and that is the decision: when the collector runs privileged it starts the viewer itself, as you, over a private pipe nothing else can open. Answered "and when run as root, we can keep to restricted peer (the user)" and "The user's launched viewer only (Recommended)".
- **Inversion:** One end has any program of the user see what a privileged collector sees, which is today's socket. The other end has a privileged run show nothing beyond the user's own view, safe but blind. The answer is the differential: a privileged run shows everything, to exactly the peer it was started for, which runs as the user.

## Context

The operator's posture is a differential: "run as user, see user accessible things - run as root, see everything". Their guess for root's memory was a restricted peer, which they confirmed. A privileged run reads memory without a further switch, and what it can reach should not be obscured (their answers). ADR-311's memory panel needs the bytes.

Reading the code turned up the finding this record rests on. The collector's socket is a `0600` file in a `0700` directory under `$XDG_RUNTIME_DIR`, and it admits a peer by its uid alone. The collector serves up to eight such peers the same snapshot and deltas. A privileged collector sends every user's maps with absolute addresses by default (ADR-400). So today any program of the user that can reach the socket sees root's view of the machine, and adding memory reads would hand it root's secrets.

The kernel governs memory reads by a ptrace check. On this host Yama's `ptrace_scope` is 1, and unprivileged reads succeed for 74 of 250 same-user processes, measured. With `CAP_SYS_PTRACE` every process can be read (inferred), and SPEC §2's privileged launch grants that capability for one run.

The launch path today is two separate commands: the collector, privileged through `sudo` (and optionally `setpriv`), and the viewer, which connects by path. `sudo` closes descriptors above 2, so a socket pair must be made after the `sudo` hop, by the collector.

A design security review of this record, before it landed, found that the viewer's dev socket bypassed the restricted peer and that a collector run with `sudo` would launch its viewer as root. It also found weaker points in privilege detection, the fallback code, the stated bar, and reads that can block. The decisions below include the fixes, and Revisions lists them.

## Decision

1. **The differential, failing closed.** At startup, before anything else, the collector reads its own `/proc/self/status`.
   - **Privileged:** any capability in its permitted (`CapPrm`) or effective (`CapEff`) set, or any of its real, effective, saved or filesystem uids or gids equal to 0, makes it privileged. Capabilities such as `cap_bpf` and `cap_perfmon` count as much as `cap_sys_ptrace`.
   - **Failing closed:** a status it cannot read or parse also makes it privileged.
   - **Hello:** `Hello` says which applies, and what memory reading is available, so the viewer can say what is missing.
   - **No escalation:** the collector never asks for more privilege: no setuid helper, no prompt, no raising of a capability. The viewer never reads another process's memory itself.

2. **Unprivileged: the socket stays as it is.** The filesystem socket, its directory, and its peer check by uid stay as SPEC §2 describes, and up to eight peers. Nothing beyond what the user can read is served: maps are what the user could read, and memory reads succeed only where the kernel lets the collector, and so any program of the user, read the target.

3. **Privileged: the restricted peer, for the whole connection.** A privileged collector serves its snapshot, deltas, relations, focus figures and memory only to its restricted peer.
   - **(a) The socket pair, the default.** Two launches are supported:
     - `sudo procscape-collector --viewer <absolute path>`;
     - SPEC §2's grant with `--reuid`: `sudo setpriv --reuid=<user> --regid=<group> --init-groups --inh-caps=… --ambient-caps=… procscape-collector --viewer <absolute path>`.

     The collector:
     - **Spawns first:** it spawns the viewer before it starts any thread or opens any `/proc` descriptor, after parsing its arguments, with the socket pair as its only other descriptor.
     - **Checks the path:** it refuses a viewer path that is not absolute, or whose file, or any directory above it, the invoking user can write. The file must be owned by root and not group- or world-writable. So a viewer built in the user's tree must first be installed, for example to `/usr/local/bin`.
     - **Drops privilege in the child, before exec:**
       - it moves the pair's end to descriptor 3 and closes every other descriptor above 2 (`close_range`);
       - it drops to the invoking user's supplementary groups, gid and uid (`setgroups`, `setresgid`, `setresuid`). The ids are the collector's real ones when they are not 0, otherwise `SUDO_GID` and `SUDO_UID`, with the groups from that user's entry. With uid 0 and no `SUDO_UID`, it refuses to launch;
       - it sets `PR_SET_NO_NEW_PRIVS`;
       - it clears the ambient and inheritable capability sets;
       - it refuses to exec if any uid or gid is still 0 or any capability remains;
       - it execs the viewer with an allowlisted environment:
         - **Session:** `LANG`, `LC_*`, `TERM`, and `HOME` and `USER` taken from the user's own entry.
         - **Runtime directory:** `XDG_RUNTIME_DIR` is derived as `/run/user/<uid>`, after checking that it is a directory owned by that uid with mode `0700`, because plain `sudo` drops it.
         - **Display:** `WAYLAND_DISPLAY`, `DISPLAY` and `XAUTHORITY` pass only when the launch preserved them. The documented launch is `sudo --preserve-env=WAYLAND_DISPLAY,DISPLAY,XAUTHORITY procscape-collector --viewer …`, and `XAUTHORITY` passes only when it names a file owned by the user and writable by no one else. Without a display the viewer says so and exits.
         - **GPU selectors:** the name-or-number selectors pass: `WGPU_BACKEND`, `WGPU_POWER_PREF`, `WGPU_ADAPTER_NAME`, `DRI_PRIME`, `__NV_PRIME_RENDER_OFFLOAD`, `__GLX_VENDOR_LIBRARY_NAME` and `MESA_VK_DEVICE_SELECT`.
         - **Dropped:** every other `VK_*`, `MESA_*` or `WGPU_*` variable, every `LD_*`, and every `XDG_DATA_*` or `XDG_CONFIG_*`.
       - it pins the Vulkan loader to root-owned manifests rather than disabling implicit layers: `VK_DRIVER_FILES`, and `VK_ICD_FILENAMES` for older loaders, list only the ICD manifests in the system directories (`/usr/share/vulkan/icd.d`, `/etc/vulkan/icd.d`). The implicit layers are pinned to the system directories through the loader's implicit-layer path override (`VK_IMPLICIT_LAYER_PATH`) where the installed loader honours it. Where it does not, and a user-writable implicit-layer or ICD manifest exists under the user's `~/.config/vulkan` or `~/.local/share/vulkan`, the viewer refuses the privileged link and says why. Mesa's `device_select` and NVIDIA's own system layers stay loaded, so GPU selection and PRIME offload on hybrid laptops work as they do unprivileged.
     - **Checks the path with the kernel:** the writable check is made by the kernel, not from mode bits. The dropped child calls `faccessat(W_OK, AT_EACCESS)` on the viewer file and each directory above it before exec, which counts the user's groups and POSIX ACLs, and refuses if any is writable.
     - **Checks its own binary:** a privileged collector applies the same rule to its own `/proc/self/exe` at startup, and refuses to run privileged from a path the invoking user can write, such as `sudo ~/.cargo/bin/procscape-collector`. Anything that can write there already has root once `sudo` runs it, and a replaced binary would skip the check. So this guards the honest path, and teaches the install step, rather than stopping an attacker.
     - **Serves:** it binds no socket file, serves that end alone, and exits when it closes.
   - **The viewer's side.**
     - **First statements:** making itself non-dumpable (`PR_SET_DUMPABLE` 0) is the first statement in `main`. Marking `--collector-fd` close-on-exec is the next, as soon as the argument is read.
     - **Dev socket:** a viewer started with `--collector-fd`, or about to be admitted by code to a privileged collector, never opens its dev socket. Before a dev build sends a code, it closes all of the dev socket, and refuses to send the code if any step fails:
       - it stops the accept thread, shutting down the listener clone that thread holds;
       - it shuts down every connection already accepted, whose threads would otherwise live until their 5-minute idle timeout;
       - it stops servicing queued `Requests`;
       - it removes the socket file.
     - **X11:** under X11 or XWayland, where any client can read keystrokes, capture windows and inject input, the viewer shows a standing warning on a privileged link and refuses the fallback code.
   - **(b) The code, the fallback,** for a privileged collector started without `--viewer`: a viewer started by other means, or one restarted while the collector runs.
     - **Socket:** the collector binds the usual filesystem socket, and a connection receives only `Hello`, saying a code is required, until it is admitted.
     - **No standing code:** the collector prints no code until the operator types `code` on its standard input. It then prints one code: 8 characters from a 32-symbol alphabet (40 bits) drawn from `getrandom` (through `rustix`, no new crate), good for 60 s and for one admission. It never writes the code to a file or log.
     - **One peer:** one connection is admitted at a time. While it is open, others are refused.
     - **Unadmitted limits:** at most two unadmitted connections are held at once, apart from the cap of eight that applies unprivileged. Each is closed after 10 s without a correct code or after three wrong ones. Ten wrong codes in all stop admission until the collector restarts, which it says on its terminal.
     - **Before prompting:** before the viewer asks the operator for a code, it verifies the server, and refuses if any check fails. This defeats an impostor socket, including one whose owner listens, hands the socket off, and then execs a setuid binary to borrow its credentials.
       - The `SO_PEERCRED` pid of the socket must equal `Hello.collector_pid`.
       - That pid's `/proc/<pid>/status` must show `CAP_SYS_PTRACE` in `CapEff`.
       - Its `/proc/<pid>/exe` must be a file named `procscape-collector`, owned by root and not writable by the user.
       - Its `SO_PEERCRED` uid must be the viewer's own (the `setpriv` form) or 0 (the `sudo` form).
     - **Holding the code:** the viewer holds the code only in memory, and its dev socket stays closed.
     - **Under `sudo` (uid 0):** `XDG_RUNTIME_DIR` is unset, so the collector derives `/run/user/<SUDO_UID>`, checked as above. It creates `procscape/` and the socket there, owned by `SUDO_UID` with modes `0700` and `0600`, and admits only peers whose `SO_PEERCRED` uid is `SUDO_UID`.
     - **Terminal multiplexers:** a program running as the user can drive a multiplexer or a terminal with remote control: tmux (`send-keys`, `capture-pane`), screen, WezTerm (`wezterm cli send-text` and `get-text`, on by default) and kitty remote control. Through them it can type `code` into the collector's terminal, read the reply, and connect within the 60 s. So the collector refuses the fallback, rather than warning, when its process ancestry in `/proc` includes `tmux`, `screen`, `wezterm-gui`, `wezterm-mux-server` or `kitty`.
       - It reads the ancestry from `/proc`, not from `TMUX` or `STY`, which `sudo` drops.
       - A warning would leave the code just as readable; refusing points the operator to `--viewer`, which prints no code at all.
       - Other terminals with remote control, such as Konsole's D-Bus `sendText`, are not detected, and `--viewer` is the safe launch there too.
     - **Denial of service:** under `sudo` the user cannot kill the collector. A program of the user can still hold the two unadmitted slots or spend the ten wrong codes, which stops admission until a restart. That denial of service is accepted: it reveals nothing, and `--viewer` does not depend on admission.
   - **Not chosen as guards:** matching the peer's PID (c) and serving the first connection (d); see Alternatives.

4. **What a privileged run reads.** Any process its privilege reaches, root's and other users' included. The viewer says so plainly where it reports what reading is available: "privileged: any process can be read, root's included". ADR-400's raw-by-default maps stand, and now go only to the restricted peer.

5. **`--conceal`, captures and snapshots.**
   - **`--conceal`:** no contents are read under it, privileged or not, and maps are concealed as ADR-400 and ADR-401 decide.
   - **Captures:** a capture (SPEC §11) of a privileged run warns before it starts that the file will hold every user's maps, and records in its header that the run was privileged. It does not conceal; `--conceal` does that. Memory frames are never captured.
   - **Snapshots:** state snapshots (#79) follow their own record, and no memory byte goes into one (decision 8).

6. **Memory reads: on demand, one bounded window, never on the state thread.** A request names one process, one region by the start the collector's stored map holds for it, an offset, and a length of at most 128 bytes.
   - **Bounds:** `offset + len` is computed with checked arithmetic, and the window must lie wholly inside the region. Anything else is refused unread.
   - **Region check:** the region is checked against the process at request time, by `PROCMAP_QUERY` where the kernel has it (Linux 6.11) or a fresh read of its map line, not only the stored map.
   - **Identity:** a pidfd is opened at the identity check. The identity, start time, credentials, and the fields an exec replaces (the stack's and heap's starts, the argument and environment bounds) are read before and after, and the pidfd is polled after the read. Any change, or an exit, withholds the bytes.
   - **Thread and timeout:** reads run on their own reader thread, never the state thread, so deltas keep flowing. A read not finished within 250 ms is abandoned: its result is zeroed and discarded when it returns, and further reads are answered "busy" until it does (#60).
   - **When it reads:** the collector reads only in answer to a request. It never reads on its own, never streams, and never repeats on a timer.
   - **Merging and rate:** each connection keeps one pending request, a newer one replacing one not yet served. At most 8 reads a second; past that, "busy".
   - **Short reads:** a short read returns the bytes before the unreadable page and says where it stopped. It never retries.

7. **Which regions are read.** A region is read only when it has read permission and is backed by one of:
   - anonymous memory, including a named anonymous region;
   - `[heap]` or `[stack]`;
   - a regular file on a local filesystem;
   - shared memory (`/dev/shm`, System V, `memfd`);
   - `/dev/zero`.

   Every other region is answered "this region cannot be read", with its kind:
   - a region without read permission, guards included;
   - the kernel's pages (`[vdso]`, `[vvar]`, `[vvar_vclock]`, `[vsyscall]`);
   - device nodes;
   - `anon_inode:` mappings;
   - other pseudo-paths;
   - a file whose device belongs to a FUSE (`fuse`, `fuse.*`, sshfs included), NFS, CIFS/SMB or 9p filesystem, or to a filesystem the collector cannot identify from `/proc/self/mountinfo`. A read of those can block while it holds the target's mmap lock.

8. **Nothing kept; contents are never logged.**
   - **Zeroing:** these buffers are zeroed once used, byte by byte with `core::ptr::write_volatile` followed by `compiler_fence(SeqCst)`, with no new crate:
     - the reader thread's 128-byte read buffer;
     - the encode scratch buffer that held a memory frame;
     - the queued frame's bytes, once written or dropped;
     - the viewer's window buffer.
   - **Logging:** contents are never logged, and no log line carries a byte or a code. Every memory read is logged to the collector's standard error by target PID, the region's index in its map (never its absolute address), length and outcome.
   - **The viewer:** it holds only the window on screen, drops it when the window moves or the panel closes, and never reports bytes through the dev socket, which a privileged peer does not open. A memory frame, and any byte read for the memory panel, never goes into:
     - a capture (SPEC §11);
     - a log;
     - a state snapshot. Saving what the viewer holds (processes, maps, relations) to a file for development is filed as #79 and will get its own security record; this record does not decide it.

9. **Protocol.** The protocol moves to version 4. A memory reply is never part of a snapshot or a delta, and goes only to the connection that asked.
   - `Hello` gains `peer: PeerRule`, one of:
     - `Open`, unprivileged;
     - `Launched`, the socket pair;
     - `CodeRequired`, the fallback, before admission.

     It also gains `memory: MemoryAccess`, one of `Withheld` (`--conceal`), `KernelAllows` (unprivileged) or `Privileged`.
   - `ClientFrame::Code([u8; 8])` presents the code, answered by `ServerFrame::Admitted { ok: bool, attempts_left: u8 }`. A refusal because another viewer is admitted says so.
   - `ClientFrame::Memory(MemoryRequest { id: ProcessId, region: u64, offset: u64, len: u16 })` asks for one window, `len` at most 128 (`MAX_MEMORY_WINDOW`).
   - `ServerFrame::Memory(MemoryReply { id, region, offset, outcome })` answers it, where `outcome` is one of:
     - `Bytes { bytes: Vec<u8>, stopped: Option<Stop> }`;
     - `Withheld(Reason)`, `Reason` one of `Concealed`, `NoPrivilege`, `NotReadable(Kind)`, `Changed`, `Busy` or `TimedOut`.

10. **A security review before merge.** The implementation does not merge without a security review recorded on its pull request. The review covers:
    - privilege detection failing closed;
    - the child's drop of privilege, its environment, its descriptors, and the viewer path check;
    - the socket pair;
    - the dev socket kept closed for a privileged peer;
    - the fallback code: on request, expiry, randomness, one peer, the server check, the limits;
    - the viewer's first statements;
    - X11 handling;
    - the region allowlist and the filesystem check;
    - checked bounds and the rate limit;
    - identity with the pidfd and the request-time region check;
    - the reader thread and its timeout;
    - the zeroing;
    - that no log, capture, snapshot or dev reply carries a byte, a code or an absolute address.

    The tests in `observable` are its floor.

## Consequences

### Positive

- The privilege differential holds end to end: an unprivileged run shows only what the user can see, and a privileged run shows everything, to the one viewer the operator started, running as the operator.
- The hole the code shows today closes: no program of the user can take a privileged collector's raw maps by connecting, or through the viewer's dev socket, and memory reads do not widen what was open.
- The memory panel shows real bytes of any process a privileged run reaches, as the operator asked, and says exactly why when it cannot.
- No privilege is added, and the viewer never holds any.

### Negative

- **The real bar.** Code that runs as the user and can write the user's files, at any earlier time, still gets in.
  - **Stopped:** a program that merely connects, a viewer replaced earlier in `PATH` (`~/.cargo/bin`, `~/.local/bin`), user-installed Vulkan layers, and preserved `VK_*`, `MESA_*` and `WGPU_*` variables.
  - **Not stopped:**
    - npm `postinstall` scripts, editor extensions, or anything else running as the user that can rewrite the user's shell startup files. Such code can wrap the operator's own `sudo` and take root without procscape.
    - Under X11 or XWayland, any client can also read keystrokes, capture the viewer's window and inject input into it, which the viewer only warns about.
    - A program can rename `$XDG_RUNTIME_DIR/wayland-0` and stand a proxy in its place, which then sees every frame the viewer draws, memory bytes as pixels included, under the socket pair too.
    - A program can rename the collector's fallback socket and stand a proxy at its path. The viewer's server check refuses a proxy that holds no privilege, but a program that can also capture what the operator types still gets a code.
    - A terminal with remote control that the collector does not detect can still type and read the fallback code (decision 3 (b)).
  - **Sandboxes:** a sandboxed program (Flatpak, a browser renderer) can reach the socket only if its sandbox exposes `$XDG_RUNTIME_DIR/procscape`.
- **Coupled lifetimes:** a privileged collector and its viewer start and stop together. A restarted viewer needs the fallback code, typed after asking the collector, or a new collector.
- **Installed viewer:** `--viewer` needs a root-owned viewer, so a development build is installed before a privileged run.
- **One peer only:** a privileged run serves one viewer with no dev socket, so `make preview`, `make headless`, `scripts/capture`, `scripts/shots` and `scripts/scenario-fly` cannot drive it. They drive unprivileged runs and the demo.
- **More privileged code:** the collector gains a careful launch: a fork, a privilege drop, a descriptor sweep, an exec. It is new code in the privileged process, reviewed under decision 10.
- **Unprivileged reach:** most processes' contents are refused on a Yama host.

### Neutral

- ADR-400's consequence that "any process of the operator's user can read other users' layouts while the collector runs" no longer holds for a privileged run; this record amends it. ADR-400's raw-by-default maps and its `--conceal` stand.
- SPEC §2 (privilege, transport and the two launches), §3.3 (protocol version 4), §11 (captures of privileged runs), the README and the collector's help change once this is built.
- Persistent capabilities (`setcap cap_sys_ptrace+ep`) stay out of this record, an operator decision recommended against.

## Alternatives Considered

- **(a) A socket pair from a launcher, with no socket file.** Chosen as the default.
  - **Closes:** every connection but the launched viewer's, since no path exists to connect to, and the end cannot be taken from a non-dumpable process by any caller without `CAP_SYS_PTRACE`.
  - **Does not close:** tampering with the user's files before launch, as stated above.
  - **Where the pair is made:** by the privileged collector after `sudo`, because `sudo` closes descriptors above 2. A separate root launcher would keep the fork out of the collector but run more code as root.
- **(b) A per-launch secret in the first frame.** Chosen as the fallback. It closes connections from programs that do not know the code. Asking for the code on request, with expiry and one admission, keeps it off a terminal that multiplexers and some emulators let programs read. It does not close a program that captures it as it is typed, which X11 allows. The code cannot travel in an argument or the environment, which other programs of the user can read through `/proc` against a dumpable process.
- **(c) Match the peer's PID from `SO_PEERCRED` against the viewer the launcher started.** Rejected as a guard. PIDs are reused, and a fast-forking program can land on the viewer's once it exits. The credentials are also those of whoever called `connect`. The viewer does use the same check in the other direction, against the collector, together with its capabilities.
- **(d) Serve only the first connection.** Rejected. A program polling for the socket file connects first, and the viewer's reconnect is refused.
- **Confine memory reads to processes the viewer has a panel open for.** Rejected: the collector cannot verify what the viewer shows. It closes nothing.
- **Rely on the rate limit.** Kept as a bound, not as a guard. A key is 32 bytes, read in one request.
- **Restrict memory reads only, keeping maps open to any connection.** Rejected: the open socket already gives away root's view.
- **Clear only the ambient and inheritable sets in the viewer's child.** Rejected by the review: a uid-0 child regains every capability on exec (capabilities(7)).
- **Refuse `--viewer` when the collector runs as uid 0.** Rejected: the operator's intent is a restricted peer that is the user, so the child drops to the invoking user instead.
- **Opt in with `--read-memory`.** Rejected by the operator: a privileged run reads on request.
- **Read only the user's own processes when privileged.** Rejected by the operator: hiding what a privileged run reaches would obscure it.
- **Grant `CAP_SYS_PTRACE` persistently (`setcap cap_sys_ptrace+ep`).** Not decided here: it is the operator's decision, recommended **against**. A file capability applies to every run by anyone who can execute the binary.
- **Lower Yama's `ptrace_scope` to 0.** Rejected: it weakens the whole system to serve one viewer.
- **The viewer reads memory itself.** Rejected: on a Yama host the viewer is refused for most targets.
- **A larger window, or streaming while the panel is open.** Rejected: a bulk read turns the panel into a dump tool.

## Revisions

### 2026-10-15: design security review, before landing

A design security review of the accepted record found two glaring problems, four significant ones and nine minor ones. The operator had made merging conditional on the review finding nothing glaring. The record was revised before it landed; the decision stands, and each finding is handled where shown. The findings are also recorded as answered `concern` entries.

| Finding | Where the record now handles it |
|---|---|
| G1: the viewer's dev socket admits any process of the user and bypasses the restricted peer | Decision 3, the viewer's side: a viewer serving as a privileged peer never opens its dev socket; decision 10; `observable` |
| G2: a uid-0 collector would launch a root viewer, since clearing ambient and inheritable does not unprivilege uid 0 | Decision 3 (a): drop to the invoking user (`SUDO_UID`/`SUDO_GID` under uid 0, refuse if none), no_new_privs, refuse any id 0, `close_range`, a root-owned absolute viewer path, an allowlisted environment; the `setpriv --reuid` launch named |
| S1: "privileged" missed `cap_bpf` and `cap_perfmon` and failed open | Decision 1: any capability in `CapPrm` or `CapEff`, or any id 0; unreadable status counts as privileged |
| S2: the fallback code | Decision 3 (b): printed only on request, 60 s, from `getrandom`, one peer at a time, and the viewer verifies the server's pid and `CAP_SYS_PTRACE` before asking |
| S3: the real bar | Consequences, Negative: what is and is not stopped, the root-owned path, the environment allowlist, X11 |
| S4: reads that block on FUSE or network filesystems | Decision 6 (reader thread, 250 ms, #60) and decision 7 (those filesystems refused) |
| M1: pidfd and request-time region check | Decision 6 |
| M2: checked arithmetic | Decision 6; `observable` |
| M3: pre-code timeout and a cap for unadmitted connections | Decision 3 (b) |
| M4: the viewer's first statements | Decision 3, the viewer's side |
| M5: the non-dumpable claim, "never logged", sandboxed programs | Basis (ptrace(2), proc(5)); decision 8; Consequences |
| M6: no absolute addresses in log lines | Decision 8 |
| M7: how zeroing is done, and which buffers | Decision 8 |
| M8: spawn before threads and `/proc` descriptors | Decision 3 (a) |
| M9: captures of a privileged run | Decision 5, tied to #79 |

The review named `make run` among the dev builds; the Makefile has none, and the dev builds are `make preview`, `make headless`, `scripts/capture`, `scripts/shots` and `scripts/scenario-fly`.

The re-review at 904b037 found nothing glaring, and three significant and eight minor points, folded in the same day before landing:

| Finding | Where the record now handles it |
|---|---|
| N1: a terminal multiplexer (tmux, screen, WezTerm, kitty) lets a program type `code` and read the reply | Decision 3 (b): the collector refuses the fallback when its ancestry in `/proc` includes one, and points to `--viewer`; undetected terminals (Konsole's D-Bus) named; Consequences |
| N2: closing the dev socket must cover connections already accepted (proven from dev.rs) | Decision 3, the viewer's side: stop the accept thread, shut down accepted connections, stop servicing `Requests`, remove the file; `observable` |
| N3: the fallback under a uid-0 collector | Decision 3 (b): the socket under `/run/user/<SUDO_UID>`, owned by that uid; only peers with that uid admitted; the viewer accepts a server of its own uid or 0 |
| M-a: an impostor that hands off its socket and execs a setuid binary | Decision 3 (b): `/proc/<pid>/exe` must be the root-owned `procscape-collector`, plus the uid check |
| M-b: user ICD manifests, and loaders that ignore `~implicit~` | Decision 3 (a): `VK_DRIVER_FILES` (and `VK_ICD_FILENAMES`) pinned to system manifests, the implicit-layer path pinned where supported, refused otherwise |
| M-c: GPU selection on hybrid laptops | Decision 3 (a): implicit layers are pinned, not disabled, so Mesa `device_select` and NVIDIA's layers stay; the name-or-number selectors are allowlisted |
| M-d: plain `sudo` loses the display, and `XAUTHORITY` | Decision 3 (a): `XDG_RUNTIME_DIR` derived and checked; the `--preserve-env` launch documented; `XAUTHORITY` passed only when the user owns it |
| M-e: further examples not stopped | Consequences: a proxy at `wayland-0`, a proxy at the collector's socket |
| M-f: a privileged collector run from a user-writable path | Decision 3 (a): it refuses, as a guard on the honest path |
| M-g: the writable check must count groups and ACLs | Decision 3 (a): `faccessat(W_OK, AT_EACCESS)` in the dropped child |
| M-h: denial of service under `sudo` | Decision 3 (b): named and accepted |

### 2026-10-15: implementation security review (PR #97)

A security review of the implementation, decision 10's review, found nothing glaring. It found five significant and nine minor points. Each is fixed in the pull request or accepted here as a residual. The decisions stand as written above, and this entry records how the implementation meets them and where it departs.

| Finding | Disposition | Where, and its test |
|---|---|---|
| S1: ancestry-only detection misses relays (`ssh localhost` in tmux, `run0`, container shells) and other tools (zellij, abduco, dtach, VS Code) | Fixed, the reviewer's preferred way. The collector finds the process holding the master side of its terminal by `/dev/ptmx` descriptors and their `tty-index`. It follows only the relays `sudo`, `su`, `run0` and `systemd-run`, and admits only an allowlist of terminal emulators with root-owned binaries (desktop terminals since the re-review, best effort; see below), or the console. The ancestry denylist stays as a second line, extended with zellij, abduco, dtach and VS Code. **Residual:** an allowlisted emulator that is itself driven, by ptrace under Yama `ptrace_scope` 0 or by code preloaded through the user's startup files, is not caught. That falls under the stated bar (Consequences). | `collector/src/terminal.rs`; `terminal::tests` (sudo relay, console, multiplexers and relays, ssh-in-tmux, run0 under zellij, user-installed emulator, shared master, fail-closed); `gate::tests::peer_code_should_refuse_under_a_multiplexer` |
| S2: only the viewer checks for X11 | Fixed. The collector also refuses the fallback when its terminal emulator is an X client (X-only emulators always, others by their environment) or the logind session type is `x11`. **Residual:** without systemd-logind the session type is unknown and refuses nothing by itself. The emulator's environment is a heuristic, not a check of its actual display connection. | `collector/src/terminal.rs` (`x_environment`, `session_type`), `gate::refusal`; `terminal::tests::peer_terminal_should_tell_an_x_client` |
| S3: the impostor check leans on one signal | Fixed. Where the server's uid is the viewer's, `CAP_SYS_PTRACE` must also be in `CapAmb`, which an exec of a setuid or file-capability binary clears. This closes the file-capability impostor that the substituted exe check (below) left open. The `comm` and exe-link checks are dropped: they carried no weight. **Residual:** `SO_PEERCRED` records the pid at listen time. If the impostor's listener outlives its process and that pid is reused by a privileged collector of the same user, the check reads the wrong process. `SO_PEERPIDFD` would close this, but it needs a third unsafe site, which the operator has not approved. | `viewer/src/peer.rs::check_server`; `peer::tests::peer_viewer_should_refuse_an_impostor_socket` |
| S4: a user's FUSE mount (squashfuse) over a directory of their own passed every check | Fixed. Every component of the resolved path must be on a known local filesystem (`statfs`), never FUSE (`0x65735546`) or an unknown type. Every directory of the resolved path must be root's, since `fusermount` lets a user mount on their own directory even when it is unwritable. Nothing along the path as given may be writable either, as decision 3 says. | `collector/src/launch/child.rs::installed`, `local_filesystem`; `peer_launch_child_should_refuse_fuse_and_unknown_filesystems`, `..._a_root_binary_reached_through_a_user_link`; e2e `peer_launch_should_refuse_a_viewer_the_user_can_write` |
| S5: the Vulkan loader's settings file | Fixed. The launch is refused when `~/.config/vulkan/loader_settings.d/vk_loader_settings.json` or its `~/.local/share` twin exists. The viewer also gets `XDG_CONFIG_HOME=/etc/xdg` and `XDG_DATA_HOME=/usr/share`, so the loader reads nothing from the user's home and the window between check and use closes. The 1.3.296 threshold for `VK_IMPLICIT_LAYER_PATH` remains **unverified** against the loader's history. | `child.rs::no_loader_settings`, `launch.rs::viewer_env`; `peer_launch_child_should_refuse_a_loader_settings_file`, `launch::tests::peer_launch_should_build_the_environment_from_an_allowlist` |
| M1: the dumpable window between the viewer's exec and its first statement | Fixed in part. The collector sends nothing past `Hello` until the launched viewer sends `Ready`, which it does only when its `TracerPid` is 0. That refuses a tracer that attached in the window. Installing the viewer with mode `0711` makes the kernel start it non-dumpable; the README says so. **Residual:** with `ptrace_scope` 0 and a readable binary, a copy of descriptor 3 taken by `pidfd_getfd` in the window is not detected. | `collector/src/server.rs` (`ready`), `viewer/src/link.rs::admit`; `server::tests::peer_should_serve_the_launched_viewer_and_return_when_it_closes`, `peer::tests::peer_viewer_should_read_its_tracer` |
| M2: the pre-code limit applied per read | Fixed. One deadline per connection bounds every read. | `server.rs::Until`; `server::tests::peer_should_close_a_connection_trickling_its_frame_at_its_deadline` |
| M3: when the 10 s start | Fixed by starting them at the prompt. The viewer verifies the server and asks the operator for the code first, then opens the connection that presents it and verifies that server again. Each code goes on its own connection. | `link.rs::present_code` |
| M4: `bind_for` hardening | Fixed. The lock is opened with `O_EXCL`, or reopened with `O_NOFOLLOW` and `O_NONBLOCK`, and accepted only as a regular file with one name before its owner changes. The socket is refused with a second name, and it is unlinked through its directory's descriptor. | `protocol/src/local_socket.rs`; `should_refuse_a_lock_that_is_a_second_name_or_a_fifo`, `should_unlink_the_socket_through_its_directory` |
| M5: what the viewer inherits | Fixed in part. The launch child calls `setsid` and changes directory to `/`. The viewer's standard output and error are a pipe that the collector copies to its own standard error, marked and with control characters replaced. The exec resets handled signals, and the standard library resets the mask and `SIGPIPE`. **Residual:** a signal the invoker left ignored stays ignored, since resetting it would take a third unsafe site. | `child.rs::run`, `launch.rs::{spawn, forward}`; e2e `peer_launch_should_pass_the_viewer_output_through_a_pipe` |
| M6: an unprivileged `--viewer` run titled itself privileged | Fixed. `Hello` now carries `privileged`, and the title follows it. | `protocol` `Hello`, `link.rs::show_status`; `server::tests` (`privileged` asserted) and `framing::tests` |
| M7: admission wedged when serving fails after `Admitted` | Fixed. A viewer that is admitted but never served frees the gate. | `server.rs::serve_admitted`; `server::tests::peer_should_free_the_gate_when_an_admitted_viewer_is_not_served` |
| M8: `getrandom`'s byte count | Fixed. It loops until all 5 bytes are filled. | `gate.rs::fresh_code` |
| M9: X11 told only from the environment | Fixed. The link waits for the window's display handle and treats `Xlib` or `Xcb` as X11, as well as the environment. The handle is read from its `Debug` form, since Bevy does not re-export the type. | `peer.rs::Backend`, `link.rs::{note_display, window_is_x11}`; `peer::tests::peer_viewer_should_tell_the_backend_winit_chose` |
| Open problem 1: decision 3 (b)'s `/proc/<pid>/exe` check | **Substituted.** That link is closed to an unprivileged viewer for every non-dumpable process, the genuine collector included. The uid and gid uniformity, `CapEff`, and (since S3) `CapAmb` checks stand in for it. | `peer.rs::check_server` |
| Departures the review listed | **Accepted as built:** <ul><li>Users with no `/etc/passwd` entry (NSS-only) are refused.</li><li>A supplementary group of 0 is refused.</li><li>An unprivileged `--viewer` run also requires a root-owned viewer.</li><li>The fallback prompt is on the viewer's terminal, so a viewer started from a desktop launcher cannot use it.</li><li>The viewer is always non-dumpable, which stops same-user `gdb` or `perf` attach.</li><li>A launched viewer evicted for falling behind ends the run.</li><li>The protocol is version 4 without the memory frames: the memory change moves `Hello` again.</li><li>`Ready` and `Hello.privileged` are added to decision 9's frames.</li></ul> | SPEC §2, §3.3 |

The operator allowed two unsafe sites for this record, `close_range` in the launch child and adopting the inherited descriptor in the viewer, choosing "Allow 2 audited sites (Recommended)" over "Stay fully safe, revise ADR-402". `scripts/check-unsafe` refuses any other. No third site was added for `SO_PEERPIDFD` or for signal dispositions; both remain residuals above.

The re-review at 240a393 found nothing glaring. The operator then chose how strict the fallback's terminal check should be: "Best-effort in desktop terminals (Recommended)", over a console-only fallback or keeping the earlier allowlist (see `considered`). So the allowlist now admits the common desktop terminals, Konsole and Yakuake included, and S1's check is best effort. Its purpose is to refuse multiplexers, remote shells, container shims, editors' terminals and binaries of the user's own, not to stop read-back. `--viewer`, which prints no code, is the safe launch, and #98 holds the later authorization flow. The rest is fixed, or accepted here and left for #98:

| Finding | Disposition |
|---|---|
| R1: desktop terminals expose their text anyway | Accepted as best effort, per the operator. **Residual read-back channels:** AT-SPI (VTE terminals), the emulator's IPC (Alacritty's default socket) and D-Bus (Konsole). |
| R2: the holder's executable is not checked with `installed()`'s chain logic (statfs, root-owned directories) | Residual, #98. |
| R3: a `nosuid` component (`ST_NOSUID`, as udisks and FUSE user mounts are) is not refused, in `installed()` or the holder check | Residual, #98. |
| R4: the pty master is matched by `tty-index` alone, not its devpts instance, and an executable ending ` (deleted)` is refused without saying why | Residual, #98. |
| R5: `window_is_x11` admitted any backend but X11 | Fixed. Only a Wayland window, or none (headless), may send a code (`link.rs::window_may_be_read`). |
| R6: `forward()` read lines of any length | Fixed. Lines are cut at 4 KiB (`launch.rs::forward`). |
| M1 (more) | Also residual, #98: (a) under Yama `ptrace_scope` 1 the viewer's ancestors, the operator's shell and terminal, may still attach in the dumpable window; (b) a tracer can attach, inject and detach before `TracerPid` is read; (c) the launch child does not yet warn when the viewer binary is readable by the user (`faccessat(R_OK)`), only the README's mode `0711` advice does. |
| S2 (more) | Under `run0`, the logind session the collector sees is root's new one, not the user's, so the session-type check does not see the user's X11 session. The emulator check still applies. |
| S4 (more) | R2 and R3 above are the parts of S4's path checks that the holder check and `nosuid` mounts still lack. |
| M3 (more) | The prompt-then-connect fallback is untested end to end: it needs a terminal and a privileged collector. |
