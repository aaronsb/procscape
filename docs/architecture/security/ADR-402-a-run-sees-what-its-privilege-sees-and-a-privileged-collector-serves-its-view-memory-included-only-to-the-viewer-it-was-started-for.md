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
  - evidence: "Measured on the reference desktop, 2026-10-15, unprivileged (CapEff 0) with /proc/sys/kernel/yama/ptrace_scope = 1: a probe script that tried a 16-byte process_vm_readv of every process of its own user whose map it could read (it recorded only success or the errno, never the bytes) was refused with EPERM for 176 processes and allowed for 74; 11 more had maps it could not read. The 74 were Chromium- and Electron-based applications, Flatpak sandbox processes and one Python application, presumably processes that name any process as a permitted tracer (PR_SET_PTRACER); that cause was not verified per process. The host's sudo is 1.9.17p2"
  - upstream: "Linux process_vm_readv(2): reading another process's memory needs a PTRACE_MODE_ATTACH_REALCREDS check. Linux Yama (Documentation/admin-guide/LSM/Yama.rst): with ptrace_scope 1, attaching is limited to descendants and declared tracers unless the caller holds CAP_SYS_PTRACE; Yama restricts attaching, while /proc/PID/environ, cmdline and fd need only the weaker read mode, which a process of the same user passes against a dumpable target. pidfd_getfd(2) needs the attach mode. sudoers(5): sudo closes descriptors above 2 before running a command unless closefrom_override allows -C. That a collector holding CAP_SYS_PTRACE can read every process is inferred from these rules, not measured here"
  - upstream: "SPEC §2: the collector needs cap_sys_ptrace and cap_dac_read_search to read every user's maps, granted for one run (setpriv, ambient capabilities) instead of persistent file capabilities; its socket admits any process of the collector's user, which the collector cannot tell from the viewer; it should stay small enough to audit by eye. SPEC §11: a capture appends every received frame to a file"
  - precedent: ADR-400
  - precedent: ADR-401
amends:
  - ADR-400#consequences
observable:
  - "run: the collector started unprivileged; it serves its usual socket to any process of the user, and its memory panel shows bytes where the kernel allows (the user's processes that permit any tracer) and says the kernel refused elsewhere"
  - "run: the collector started privileged and with the viewer (`procscape-collector --viewer`, under SPEC §2's one-run grant); no socket file appears under $XDG_RUNTIME_DIR/procscape; the viewer gets snapshots, deltas and memory of any process, root's included; ls -l /proc/<viewer>/fd shows the socket pair's end; the collector exits when the viewer does"
  - "run: the collector started privileged without starting the viewer; it prints a per-launch code on its terminal; a connection by path gets a Hello saying a code is required and nothing else until it sends the code; a second program of the user that connects without it receives no snapshot, delta or memory, and three wrong codes close its connection"
  - "run: the collector started with --conceal, privileged or not; every memory request is answered 'withheld under --conceal'"
  - "run: cargo test -p procscape-collector peer and memory, for privilege detection, the socket pair, the code (single use per connection, attempt limits), the region allowlist, the 128-byte bound, one pending request, the rate limit, identity checked before and after, zeroed buffers, and no bytes or codes in any log line; cargo test -p procscape link, for memory frames kept out of captures"
  - "review: a security review of the implementation, covering the privileged socket and the memory reads, recorded on its pull request before it merges"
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
status: accepted
date: 2026-10-15
deciders:
  - aaronsb
related: []
---

# ADR-402: A run sees what its privilege sees, and a privileged collector serves its view, memory included, only to the viewer it was started for

## Summary

- **Decided:** The principle is the privilege differential: run as the user, see what the user can see; run as root, see everything. A privileged run's view goes only to the viewer it was started for.
  - **Unprivileged:** the collector keeps its socket. Any process of the user may connect, and it shows only what the user could read anyway, memory included: the kernel allows what it allows.
  - **Privileged (holding `CAP_SYS_PTRACE` or `CAP_DAC_READ_SEARCH`):** the collector serves its *whole* connection, maps, relations and memory alike, only to its restricted peer. That peer is the viewer it starts over a socket pair, with no socket file. Where the viewer cannot be started that way, the fallback is a filesystem socket that serves nothing until a per-launch code, printed on the collector's terminal, is presented.
  - **Reach:** a privileged run reads any process its privilege reaches, root's and other users' included, and says so.
  - **Memory reads:** on demand only, one region and one window of at most 128 bytes, never streamed, polled, cached, logged or stored, with no extra switch. `--conceal` withholds all contents.
  - **Review:** the implementation, the privileged socket included, needs a security review before it merges.
- **Trades away:** the finding behind it is that a privileged collector *today* serves root's view, every user's maps with absolute addresses, to every process of the user that connects. Its socket admits any process with the user's uid. Memory reads would turn that into a path from any program in the user's session, a browser or an extension, to root's secrets.
  - **What changes:** the restricted peer closes that for programs that merely connect. In return, a privileged collector and its viewer start and stop together, and a privileged run no longer serves a second viewer or a script.
  - **What it does not close:** a program that already controls the user's session at launch, by injecting into the viewer before it starts, capturing what the operator types, or reading the collector's terminal.
- **One-way?** No. A launch shape, a peer rule and a protocol message, with nothing stored; reversible in one session.
- **Probes:**
  - *Confident (switch):* answered "On whenever privileged". There is no extra switch.
  - *Not confident (whose):* answered "if we launch privilged then we already technically have access to root processes don't we? we shouldn't obscure that this is possible". A privileged run reads any process its privilege reaches.
  - *Confident (peer):* you guessed "restricted peer", and that is the recommendation. When the collector runs privileged, it starts the viewer itself and talks to it over a private pipe that nothing else can open, so no other program of yours, a browser or an extension, can reach what root sees, maps or memory. If you start the viewer separately, it must give a code the collector printed when it started. Is that what you meant?
- **Inversion:** One end has any program of the user see what a privileged collector sees, which is today's socket. The other end has a privileged run show nothing beyond the user's own view, safe but blind. The answer is the differential: a privileged run shows everything, to exactly the peer it was started for.

## Context

The operator's posture is a differential: "run as user, see user accessible things - run as root, see everything". Their guess for root's memory was a restricted peer. A privileged run reads memory without a further switch (their answer), and what it can reach should not be obscured (their answer). ADR-311's memory panel needs the bytes.

Reading the code turned up the finding this record rests on. The collector's socket is a `0600` file in a `0700` directory under `$XDG_RUNTIME_DIR`, and it admits a peer by its uid alone. The collector serves up to eight such peers, each the same snapshot and deltas. A privileged collector sends every user's maps with absolute addresses by default (ADR-400), so today any program of the user that connects sees root's view of the machine. ADR-400 accepted that for layouts, because the operator who grants the capabilities already holds root. Memory is different in kind: it holds keys, passwords and tokens. Adding memory reads to that socket would hand root's secrets to every program in the session.

The kernel governs memory reads by a ptrace check. On this host Yama's `ptrace_scope` is 1. Unprivileged, a process reads only its descendants and the processes that permit it: 74 of 250 same-user processes, measured. With `CAP_SYS_PTRACE` it reads every process (inferred), and SPEC §2's privileged launch already grants that capability for one run.

The launch path today is two separate commands: the collector, started privileged through `sudo` and `setpriv`, and the viewer, which connects by path. Nothing passes a descriptor between them. `sudo` closes descriptors above 2 by default, so a socket pair made before the `sudo` hop cannot reach the collector; one made after it, by the privileged collector, can.

## Decision

1. **The differential.** At startup the collector checks its effective capabilities. Holding `CAP_SYS_PTRACE` or `CAP_DAC_READ_SEARCH` makes it privileged, since either extends what it reads past the user's own; holding neither makes it unprivileged. `Hello` says which, and what memory reading is available, so the viewer can say what is missing. The collector never asks for more privilege: no setuid helper, no prompt, no raising of a capability from its permitted set. The viewer never reads another process's memory itself.

2. **Unprivileged: the socket stays as it is.** The filesystem socket, its directory, and its peer check by uid stay as SPEC §2 describes. Any process of the user may connect, and up to eight at once. Nothing beyond what the user can read is served: maps are what the user could read, and memory reads succeed only where the kernel lets the collector, and so any program of the user, read the target.

3. **Privileged: the restricted peer, for the whole connection.** A privileged collector serves its snapshot, deltas, relations, focus figures and memory only to its restricted peer.
   - **(a) The socket pair, the default.** Started with `--viewer <command>` under the same one-run grant (`sudo setpriv … procscape-collector --viewer procscape`):
     - **Pair:** the collector creates a socket pair and binds no socket file.
     - **Viewer:** it starts the viewer as its child: clearing its ambient and inheritable capability sets in the child before exec, so the viewer runs with none; handing it one end on an inherited descriptor, named by an argument (`--collector-fd N`); and passing on the session's display environment that the operator's `sudo --preserve-env` kept.
     - **Serving:** it serves that end alone and exits when it closes.
     - **Holding the end:** the viewer marks itself non-dumpable, so no other program of the user can reach its end through `/proc` or `pidfd_getfd`, given Yama's attach restriction and the non-dumpable read restriction. On a host without Yama's restriction, being non-dumpable still guards `/proc`, but ptrace by the same user remains possible.
   - **(b) The per-launch code, the fallback,** for a privileged collector started without `--viewer`: a viewer started by other means, or one restarted while the collector runs.
     - **Socket:** the collector binds the usual filesystem socket.
     - **The code:** at startup, and again after each successful use, it prints a fresh code to its standard error, never to a file or log: 8 characters from a 32-symbol alphabet, 40 bits.
     - **Before the code:** a connection receives only `Hello`, which says a code is required, and nothing else until it sends the code.
     - **After the code:** a correct code admits that connection for its lifetime and is used up.
     - **Attempt limits:** three wrong codes close the connection, and ten in all stop admitting until the collector restarts, which it says on its terminal.
     - **Viewer:** it asks the operator for the code once, holds it only in memory, and marks itself non-dumpable.
   - **Not chosen as guards:** matching the peer's PID (c) and serving the first connection (d). Their reasons are in Alternatives.

4. **What a privileged run reads.** Any process its privilege reaches, root's and other users' included. The viewer says so plainly where it reports what reading is available: "privileged: any process can be read, root's included". This replaces nothing in ADR-400's raw-by-default maps, which now go only to the restricted peer.

5. **`--conceal` withholds all contents.** The operator runs it when the session is not trusted (ADR-400), so no contents are read under it, privileged or not. Maps are concealed as ADR-400 and ADR-401 decide, and still go only to the restricted peer when privileged.

6. **Memory reads: on demand, one bounded window.** A request names one process, one region by the start the collector's stored map holds for it, an offset, and a length of at most 128 bytes inside the region.
   - **When it reads:** the collector reads only in answer to a request. It never reads on its own, never streams, and never repeats on a timer.
   - **Merging:** each connection keeps one pending request, a newer one replacing one not yet served.
   - **Rate:** at most 8 reads a second per connection; past that, "busy".
   - **Short reads:** a short read returns the bytes before the unreadable page and says where and why it stopped. It never retries.
   - **Identity:** the target's identity, start time and credentials included, is read before and after, and any change withholds the bytes.

7. **Which regions are read.** A region is read only when it has read permission and is backed by one of:
   - anonymous memory, including a named anonymous region;
   - `[heap]` or `[stack]`;
   - a regular file;
   - shared memory (`/dev/shm`, System V, `memfd`);
   - `/dev/zero`.

   Every other region is answered "this region cannot be read", with its kind:
   - a region without read permission, guards included;
   - the kernel's pages (`[vdso]`, `[vvar]`, `[vvar_vclock]`, `[vsyscall]`);
   - device nodes, whose reads may reach hardware;
   - `anon_inode:` mappings;
   - other pseudo-paths.

   A region no longer in the collector's map with that start is answered "the region changed".

8. **Nothing kept; every read accounted for.**
   - **Collector:** reads into a buffer of at most 128 bytes, encodes the reply for the requesting connection alone, and overwrites both with zeros once written or dropped. The zeroing is done by hand, with no new crate. Contents never enter its state.
   - **Logging:** every memory read is logged to its standard error by target PID, region start, length and outcome. No log line carries a byte or a code.
   - **Viewer:** holds only the window on screen, drops it when the window moves or the panel closes, and never reports bytes through the dev socket. A memory frame, and any byte read for the memory panel, never goes into:
     - a capture (SPEC §11);
     - a log;
     - a state snapshot. Saving what the viewer holds (processes, maps, relations) to a file for development is filed as #79 and will get its own security record; this record does not decide it.

9. **Protocol.** The protocol moves to version 4. A memory reply is never part of a snapshot or a delta, and goes only to the connection that asked.
   - `Hello` gains `peer: PeerRule`, one of:
     - `Open`, unprivileged;
     - `Launched`, the socket pair;
     - `CodeRequired`, the fallback, before the code.

     It also gains `memory: MemoryAccess`, one of `Withheld` (`--conceal`), `KernelAllows` (unprivileged) or `Privileged`.
   - `ClientFrame::Code([u8; 8])` presents the fallback's code, answered by `ServerFrame::Admitted { ok: bool, attempts_left: u8 }`.
   - `ClientFrame::Memory(MemoryRequest { id: ProcessId, region: u64, offset: u64, len: u16 })` asks for one window, `len` at most 128 (`MAX_MEMORY_WINDOW`). A larger one is refused unread.
   - `ServerFrame::Memory(MemoryReply { id, region, offset, outcome })` answers it, where `outcome` is one of:
     - `Bytes { bytes: Vec<u8>, stopped: Option<Stop> }`;
     - `Withheld(Reason)`, `Reason` one of `Concealed`, `NoPrivilege`, `NotReadable(Kind)`, `Changed` or `Busy`.

10. **A security review before merge.** The implementation does not merge without a security review recorded on its pull request. The review covers both the privileged socket and the memory reads:
    - privilege detection;
    - the socket pair: no socket file, the child's capabilities cleared, the descriptor's lifetime;
    - the fallback code and its limits;
    - the viewer's non-dumpable state;
    - the region allowlist;
    - the bounds and the rate limit;
    - identity checked before and after;
    - the zeroing;
    - that no log, capture or dev reply carries a byte or a code.

    The tests in `observable` are its floor.

## Consequences

### Positive

- The privilege differential holds end to end: an unprivileged run shows only what the user can see, and a privileged run shows everything, to the one viewer the operator started.
- The hole the code shows today closes: no program of the user can take a privileged collector's raw maps by connecting, and memory reads do not widen what was open.
- The memory panel shows real bytes of any process a privileged run reaches, as the operator asked, and says exactly why when it cannot.
- No privilege is added: the collector reads with what the operator chose to grant.

### Negative

- **A privileged collector is still a path to root's view for whatever controls its peer.** The restricted peer stops a program that merely connects. It does not stop a program that already controls the user's session at launch: one that replaces or preloads into the viewer before it starts, captures the code as the operator types it (any X11 client can read keystrokes; Wayland keeps clients' input apart), or reads the collector's terminal. A collector whose standard error goes to a journal the user can read leaks the fallback's code there.
- **Coupled lifetimes:** a privileged collector and its viewer start and stop together. A restarted viewer needs the fallback's code or a new collector.
- **One peer only:** a privileged run serves one viewer, so `scripts/capture`, a second viewer and the dev tools cannot attach to it without the code.
- **More privileged code:** the collector gains a socket-pair launch: a fork, clearing the child's capabilities, an exec. This is new code in the privileged process.
- **Unprivileged reach:** most processes' contents are refused on a Yama host.

### Neutral

- ADR-400's consequence that "any process of the operator's user can read other users' layouts while the collector runs" no longer holds for a privileged run; this record amends it. ADR-400's raw-by-default maps and its `--conceal` stand.
- SPEC §2 (transport and privileged launch), §3.3 (protocol version 4), the README and the collector's help change once this is built.
- The protocol moves to version 4, and a viewer of version 3 cannot connect.
- Persistent capabilities (`setcap cap_sys_ptrace+ep`) stay out of this record, an operator decision recommended against (Alternatives).

## Alternatives Considered

- **(a) A socket pair from a launcher, with no socket file.** Chosen as the default. It closes every connection but the launched viewer's, since no path exists to connect to and the end cannot be taken from a non-dumpable process under Yama. It does not close tampering with the viewer before it starts. The pair is made by the privileged collector after `sudo`, because `sudo` closes descriptors above 2 and a pair made before it could not reach the collector. A separate root launcher would avoid the fork in the collector, but would run more code as root.
- **(b) A per-launch secret in the first frame.** Chosen as the fallback where a socket pair cannot reach the viewer. It closes connections from programs that do not know the code. It does not close a program that reads the collector's terminal or captures the code as it is typed. The code cannot travel in an argument or the environment, which other programs of the user can read through `/proc` against a dumpable process, so the operator carries it.
- **(c) Match the peer's PID from `SO_PEERCRED` against the viewer the launcher started.** Rejected as a guard. PIDs are reused: once the viewer exits, a program that lands on its PID, which a fast-forking program can arrange, connects as it. The credentials are also those of whoever called `connect`, so a descendant of the viewer passes too. A launcher that knows the viewer's PID can use the socket pair instead.
- **(d) Serve only the first connection.** Rejected. A program polling for the socket file connects first and wins, and the viewer's reconnect after a dropped connection is refused.
- **Confine memory reads to processes the viewer has a panel open for.** Rejected: the collector cannot verify what the viewer shows, so a requester simply claims it. It closes nothing.
- **Rely on the rate limit.** Kept as a bound, not as a guard. A key is 32 bytes, read in one request.
- **Restrict memory reads only, keeping maps open to any connection.** Rejected: the finding is that the open socket already gives away root's view, every user's layout with absolute addresses, and the differential asks that a privileged view go to its peer alone.
- **Opt in with `--read-memory`.** Rejected by the operator: a privileged run reads on request.
- **Read only the user's own processes when privileged.** Rejected by the operator: a privileged run already reaches root's processes, and hiding that would obscure it.
- **Grant `CAP_SYS_PTRACE` persistently (`setcap cap_sys_ptrace+ep`).** Not decided here: it is the operator's decision, recommended **against**. A file capability applies to every run by anyone who can execute the binary, and SPEC §2 recommends grants for one run.
- **Lower Yama's `ptrace_scope` to 0.** Rejected: it weakens the whole system to serve one viewer.
- **The viewer reads memory itself.** Rejected: on a Yama host the viewer is refused for most targets.
- **A larger window, or streaming while the panel is open.** Rejected: a bulk read turns the panel into a dump tool, and one request per read keeps every byte tied to a reader's action.
