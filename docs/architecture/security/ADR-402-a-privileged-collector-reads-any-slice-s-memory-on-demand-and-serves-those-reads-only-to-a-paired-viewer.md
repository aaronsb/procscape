---
contract: adr/v1
kind: decision
verb: add
capability: exposure
basis:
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
  - operator: aaronsb
    level: directed
    said: "like I said, inspiration. but not untruthful and vibey. real and honest about memory pages and connections etc"
    via: "written session message, 2026-10-15, as recorded in the basis of ADR-307 (proposed, draft PR #62, https://github.com/aaronsb/procscape/pull/62, not on main)"
  - evidence: "Measured on the reference desktop, 2026-10-15, unprivileged (CapEff 0) with /proc/sys/kernel/yama/ptrace_scope = 1: a probe script that tried a 16-byte process_vm_readv of every process of its own user whose map it could read (it recorded only success or the errno, never the bytes) was refused with EPERM for 176 processes and allowed for 74; 11 more had maps it could not read (non-dumpable, such as the user's systemd). The 74 were Chromium- and Electron-based applications, Flatpak sandbox processes (bwrap, xdg-dbus-proxy) and one Python application, presumably processes that name any process as a permitted tracer (PR_SET_PTRACER), as Chromium's crash handler does; that cause was not verified per process. /proc/PID/mem behaved the same as process_vm_readv for the targets tried"
  - upstream: "Linux process_vm_readv(2): permission to read another process's memory is governed by a ptrace access mode PTRACE_MODE_ATTACH_REALCREDS check. Linux Yama (Documentation/admin-guide/LSM/Yama.rst): with ptrace_scope 1, a process may attach only to its descendants, or to a process that declared it a permitted tracer, unless it holds CAP_SYS_PTRACE; Yama restricts attaching, while reading /proc/PID/environ or cmdline needs only the weaker read mode, which a process of the same user passes against a dumpable target. That a collector holding CAP_SYS_PTRACE can read every process is inferred from these rules, not measured here"
  - upstream: "SPEC §2: the collector needs cap_sys_ptrace and cap_dac_read_search for memory maps, environment and file descriptors, and the recommended launch grants them for one run (setpriv, ambient capabilities) instead of persistent file capabilities; the socket admits any process of the collector's user, which the collector cannot tell from the viewer; the collector marks itself non-dumpable and should stay small enough to audit by eye. README: the collector and the viewer are started separately. SPEC §11: a capture appends every received frame to a file"
  - evidence: "Reading of the collector and protocol on main at 31c9b45: main.rs holds whatever capabilities it was started with and asks for none, and marks itself non-dumpable (rustix set_dumpable_behavior); server.rs admits a connection only when local_socket::peer_is_current_user passes (SO_PEERCRED), merges each viewer's requests into one pending slot, and encodes frames once into shared buffers queued per viewer; framing.rs caps a client frame at 1,024 bytes; ClientFrame holds Resync and Focus, ServerFrame Hello, Snapshot, Delta and Focus; Hello carries raw_addresses; the protocol is at version 3; nothing launches the collector and the viewer together"
  - precedent: ADR-400
  - precedent: ADR-401
observable:
  - "run: the collector started unprivileged, with ptrace_scope 1; the memory panel shows bytes for the user's processes that permit any tracer, and for the rest says the kernel refused for lack of privilege; no pairing is asked for"
  - "run: the collector started privileged (setpriv with cap_sys_ptrace and cap_dac_read_search, SPEC §2); it prints a pairing code on its terminal; until the viewer's memory panel is given that code, every memory request is answered 'not paired'; once paired, the panel shows bytes of any process, root's included, and the collector's terminal logs each read by requester, target, region and length"
  - "run: a second program of the same user connecting to the privileged collector's socket and asking for root's memory is answered 'not paired', and three wrong codes end its chance to pair"
  - "run: the collector started with --conceal, privileged or not; every memory request is answered 'withheld under --conceal'"
  - "run: cargo test -p procscape-collector memory, for pairing (single-use code, binding to one connection, attempt limits), the region allowlist, the 128-byte bound, one pending request, the rate limit, identity checked before and after, zeroed buffers, and no bytes or codes in any log line; cargo test -p procscape link, for memory frames kept out of captures"
  - "review: a security review of the implementation, recorded on its pull request, before it merges"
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
status: proposed
date: 2026-10-15
deciders:
  - aaronsb
related: []
---

# ADR-402: A privileged collector reads any slice's memory on demand, and serves those reads only to a paired viewer

## Summary

- **Decided:** The collector reads a memory slice's contents on request, for an open memory panel (ADR-311): one region, one window of at most 128 bytes. It never streams, polls, caches, logs or stores them. It reads with whatever privilege it was started with and never asks for more, and there is no extra switch.
  - **Privileged:** started as SPEC §2's launch allows, it reads any process that privilege reaches, root's and other users' included. This matches ADR-400, which sends every user's maps by default, and the record says so plainly.
  - **Unprivileged:** it reads what the kernel allows: on a host with Yama's `ptrace_scope` at 1, the user's processes that permit any tracer (74 of 250 here).
  - **`--conceal`:** withholds all contents.
  - **Pairing:** because the socket admits every process of the user, a privileged collector serves memory reads only to a connection paired by a code it prints on its terminal at startup, which the operator types into the viewer once.
  - **Hello:** reports what reading is available, so the panel can say what is missing.
  - **Review:** the implementation needs a security review before it merges.
- **Trades away:**
  - **The escalation path:** a privileged collector that reads root's memory on request turns its socket into a path from the user's session to root's secrets: keys, passwords, tokens, whatever root's processes hold. Without pairing, *any* program running as the user could ask for them, the viewer being no different from the rest to the collector.
  - **What pairing closes:** a program that merely connects.
  - **What pairing does not close:** a program that already controls the user's session at launch, for example one that captures keystrokes, replaces or preloads into the viewer, or reads the collector's terminal output. It also costs the operator one typed code per collector start.
  - **Unprivileged:** most processes' contents are refused on a Yama host.
- **One-way?** No. A read path, pairing and a protocol message, with nothing stored; reversible in one session. Contents once shown cannot be unseen.
- **Probes:**
  - *Confident (switch):* answered "On whenever privileged". There is no extra switch, and a privileged run reads on request.
  - *Not confident (whose):* answered "if we launch privilged then we already technically have access to root processes don't we? we shouldn't obscure that this is possible". A privileged run reads any process its privilege reaches, and the record says so.
  - *Not confident (pairing):* the collector's socket lets any program running as you connect. So a privileged collector that reads root's memory would let any of your programs read root's memory through it. I recommend a pairing code: the collector prints a short code when it starts, you type it into the viewer once, and only that viewer's connection may read memory. Is typing a code once per collector start acceptable?
- **Inversion:** One end is a collector that answers any connection: simple, but every program of the user becomes a reader of root's memory. The other end is a collector that never reads memory, safe and blind. Pairing sits between: privileged reads, for the one viewer the operator vouched for.

## Context

ADR-311's memory panel shows a memory slice's map facts and, since the operator answered that bytes are essential, its contents. Reading another process's memory is the most sensitive thing procscape can do. Memory holds keys, passwords, tokens and documents, where a map holds only layout. The operator chose that a privileged run reads memory without a further switch, and that what a privileged run can reach should not be obscured.

The kernel governs the read by a ptrace access check. On this host Yama's `ptrace_scope` is 1. Unprivileged, a process may read only its descendants and processes that named it, or any process, as a permitted tracer. Measured: the unprivileged reads of 176 of 250 same-user processes were refused, and 74 allowed. With `CAP_SYS_PTRACE` the check passes for every process (inferred from the kernel's rules). SPEC §2's privileged launch already grants that capability, for one run, to read every user's maps.

The collector's socket admits any process of the collector's user, by `SO_PEERCRED`. The collector cannot tell the viewer from any of them (SPEC §2). For maps, ADR-400 accepted that: the operator who grants the capabilities already holds root, and a map gives away layout. For memory the same openness gives away root's secrets to every program of the user, a far larger step. The collector and the viewer are started separately today, so no launcher hands them a shared secret.

## Decision

1. **Reads follow the privilege the collector holds; there is no switch.** The collector never asks for more privilege: no setuid helper, no prompt, no raising of a capability from its permitted set. The viewer never reads another process's memory itself.
   - **Privileged:** a collector holding `CAP_SYS_PTRACE` reads any process that capability reaches, root's and other users' included. The viewer says so where it reports reading is available.
   - **Unprivileged:** a collector without it reads only what the kernel lets it, the user's processes that permit any tracer, and answers the rest "the kernel refused: no privilege".
   - **Hello:** `Hello` reports which of these applies.

2. **`--conceal` withholds everything.** The operator runs it when the session is not trusted (ADR-400), so under it no contents are read, privileged or not: "withheld under `--conceal`".

3. **Pairing guards privileged reads.** A collector holding `CAP_SYS_PTRACE` serves memory reads only on a connection that has paired. An unprivileged collector needs no pairing, since its reads succeed only where any program of the user could read the target directly.
   - **The code:** at startup, and again after each successful pairing, the collector prints a fresh pairing code to its standard error: 8 characters from a 32-symbol alphabet, 40 bits. The code is never written to a file or a log.
   - **Pairing:** the viewer's memory panel asks the operator for the code once per connection and sends it. A correct code pairs that connection alone, for its lifetime, and is used up.
   - **Attempt limits:** after 3 wrong codes a connection cannot pair. After 10 wrong codes in all, pairing is refused until the collector restarts, and the collector says so on its terminal.
   - **Unpaired requests:** a memory request on an unpaired connection is answered "not paired".
   - **Holding the code:** the viewer marks itself non-dumpable while it holds a paired connection, so another program of the user cannot read the code or take over the connection through `/proc` or ptrace (Yama's `ptrace_scope` 1 and non-dumpable together).
   - **Maps:** maps, relations and every other frame stay open to any connection of the user, as ADR-400 decides; pairing guards memory alone.

4. **On demand, one bounded window.** A request names one process, one region by the start the collector's stored map holds for it, an offset into that region, and a length of at most 128 bytes, the window lying inside the region.
   - **When it reads:** the collector reads only in answer to a request. It never reads on its own, never streams, and never repeats on a timer.
   - **Merging:** each connection keeps one pending memory request, a newer one replacing one not yet served.
   - **Rate:** a connection is served at most 8 reads a second; past that the reply is "busy".
   - **Short reads:** a read that stops short at an unreadable page returns the bytes before it and says where and why it stopped. It never retries.
   - **Identity:** the process's identity, start time and credentials included, is read before and after each read, and any change withholds the bytes.

5. **Which regions are read.** A region is read only when it has read permission and is backed by one of:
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
   - any other pseudo-path.

   A region no longer in the collector's map with that start is answered "the region changed".

6. **Nothing kept; every read accounted for.**
   - **Collector:** reads into a buffer of at most 128 bytes, encodes the reply into a frame for the requesting connection alone, and overwrites both with zeros once the frame is written or dropped. The zeroing is done by hand, with no new crate, and the review checks that it is not optimised away. Contents never enter the collector's state.
   - **Logging:** every privileged read is logged to the collector's standard error, always and not only with `-v`, by requester PID, target PID, region start, length and outcome. No log line carries a byte or a pairing code.
   - **Viewer:** holds the bytes of the window on screen only, drops them when the window moves or the panel closes, keeps no earlier windows, never writes a memory frame to a capture (SPEC §11) or a log, and never reports bytes through the dev socket's `state`.
   - **Screenshots:** a screenshot is the operator's own act.

7. **Transport.** Contents travel only over the collector's existing socket: a `0700` directory, a `0600` socket, `SO_PEERCRED` admitting only the collector's user, and no network listener (SPEC §2). No new route, file or socket carries them, and pairing is the only check added.

8. **Protocol.** The protocol moves to version 4. A memory reply is never part of a snapshot or a delta, and goes only to the connection that asked.
   - `Hello` gains `memory: MemoryAccess`, one of:
     - `Withheld`, under `--conceal`;
     - `KernelAllows`, unprivileged;
     - `Privileged`, pairing needed.
   - `ClientFrame::Pair([u8; 8])` sends a code. `ServerFrame::Paired { ok: bool, attempts_left: u8 }` answers it.
   - `ClientFrame::Memory(MemoryRequest { id: ProcessId, region: u64, offset: u64, len: u16 })` asks for one window, `len` at most 128 (`MAX_MEMORY_WINDOW`). A larger one is refused unread.
   - `ServerFrame::Memory(MemoryReply { id, region, offset, outcome })` answers it, where `outcome` is one of:
     - `Bytes { bytes: Vec<u8>, stopped: Option<Stop> }`;
     - `Withheld(Reason)`, `Reason` one of `Concealed`, `NotPaired`, `NoPrivilege`, `NotReadable(Kind)`, `Changed` or `Busy`.

9. **A security review before merge.** The implementation does not merge without a security review recorded on its pull request. The review covers decisions 1 to 8:
   - pairing and its attempt limits;
   - the viewer's non-dumpable state;
   - the region allowlist;
   - the bounds and the rate limit;
   - identity checked before and after;
   - the zeroing;
   - that no log, capture or dev reply carries a byte or a code.

   The tests named in `observable` are its floor.

## Consequences

### Positive

- The memory panel shows real bytes of any process a privileged run can reach, as the operator asked, and says exactly why when it cannot.
- No privilege is added: the collector reads with what the operator chose to grant.
- An unprivileged collector exposes nothing a program of the user could not read itself.
- A program of the user that merely connects to the socket cannot read root's memory: it is not paired.
- Every privileged read is logged on the collector's terminal by requester, so a read the operator did not make can be seen.

### Negative

- **A privileged collector is a path to root's memory for whatever holds the paired connection.** Pairing narrows that to the viewer the operator typed the code into. It does not stop a program that already controls the user's session at launch: one that captures keystrokes (any X11 client can; Wayland keeps clients' input apart), one that replaces or preloads into the viewer before it starts, or one that reads the collector's terminal output. A collector run under a service manager whose output goes to a journal the user can read leaks the code there; the collector should be run in a terminal.
- **Friction:** the operator types a code once per collector start, and again for each new viewer connection.
- **Unprivileged reach:** most processes' contents are refused on a Yama host, so contents mostly need a privileged launch.
- **Window size:** windows of 128 bytes at 8 a second make the panel a viewer of small pieces, not a dump tool. A secret is small, so the bound slows bulk reading without protecting a key; pairing is what protects it.

### Neutral

- The protocol moves to version 4, and a viewer of version 3 cannot connect (SPEC §3.3).
- SPEC §2 and §3.3, the collector's help and the README describe pairing and what a privileged run reads once it is built.
- A launcher that starts both processes could later hand the viewer the code over an inherited descriptor, removing the typing. This record does not require it.

## Alternatives Considered

- **A per-launch secret handed to the viewer by a launcher.** It closes the same path as pairing without typing, if the secret travels over an inherited descriptor, since arguments and the environment are readable by other programs of the user. Not chosen now: nothing launches the collector and the viewer together, and the privileged collector would have to start the viewer or be started beside it by a privileged wrapper, which grows the audited surface. Pairing is the same secret with the operator as the courier, and a launcher can replace the courier later.
- **Serve memory only to the first connection.** It closes nothing against a program that connects first, which can race the viewer, and it breaks the viewer's reconnect after a collector restart. Rejected.
- **Serve memory only to a peer whose executable is the viewer's.** It closes casual connections, but a program of the user can run the real viewer binary with a preloaded library, or under its own control, and pass the check. PIDs can also be reused between the check and the request. Rejected as a guard, though cheap; pairing makes it unnecessary.
- **Serve only processes the viewer has a slice panel open for.** The collector cannot verify what the viewer shows; a requester simply claims it. It closes nothing. Rejected.
- **Rely on the rate limit.** It slows bulk reading and stays, but a key is 32 bytes, read in one request. It does not close the path. Kept as a bound, not as the guard.
- **Opt in with `--read-memory`.** Rejected by the operator: a privileged run reads on request. Pairing is not an opt-in to reading, but proof of which connection may read.
- **Read only the user's own processes when privileged.** Rejected by the operator: a privileged run can already reach root's processes, and hiding that would obscure it.
- **Grant `CAP_SYS_PTRACE` persistently, as a file capability (`setcap cap_sys_ptrace+ep`).** Contents would work without a privileged launch. Not decided here: it is the operator's decision, and the recommendation is **no**. A file capability applies to every run by anyone who can execute the binary, and SPEC §2 recommends grants for one run.
- **Lower Yama's `ptrace_scope` to 0.** Rejected: it weakens the whole system for every process to serve one viewer.
- **The viewer reads memory itself.** No privileged path at all, but on a Yama host it is refused for most targets. Rejected as not meeting the operator's answer.
- **A larger window, or streaming while the panel is open.** Rejected: a bulk read turns the panel into a dump tool, and one request per read keeps every byte attributable to a reader's action.
