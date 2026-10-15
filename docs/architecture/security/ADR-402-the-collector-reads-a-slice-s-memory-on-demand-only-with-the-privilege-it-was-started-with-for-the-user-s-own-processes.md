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
    said: "like I said, inspiration. but not untruthful and vibey. real and honest about memory pages and connections etc"
    via: "written session message, 2026-10-15, as recorded in the basis of ADR-307 (proposed, draft PR #62, https://github.com/aaronsb/procscape/pull/62, not on main)"
  - evidence: "Measured on the reference desktop, 2026-10-15, unprivileged (CapEff 0) with /proc/sys/kernel/yama/ptrace_scope = 1: a probe script that tried a 16-byte process_vm_readv of every process of its own user whose map it could read (it recorded only success or the errno, never the bytes) was refused with EPERM for 176 processes and allowed for 74; 11 more had maps it could not read (non-dumpable, such as the user's systemd). The 74 were Chromium- and Electron-based applications, Flatpak sandbox processes (bwrap, xdg-dbus-proxy) and one Python application, presumably processes that name any process as a permitted tracer (PR_SET_PTRACER), as Chromium's crash handler does; that cause was not verified per process. /proc/PID/mem behaved the same as process_vm_readv for the targets tried"
  - upstream: "Linux process_vm_readv(2): permission to read another process's memory is governed by a ptrace access mode PTRACE_MODE_ATTACH_REALCREDS check. Linux Yama (Documentation/admin-guide/LSM/Yama.rst): with ptrace_scope 1, a process may attach only to its descendants, or to a process that declared it a permitted tracer, unless it holds CAP_SYS_PTRACE. That a collector holding CAP_SYS_PTRACE can read every process is inferred from these rules, not measured here"
  - upstream: "SPEC §2: the collector needs cap_sys_ptrace and cap_dac_read_search for memory maps, environment and file descriptors; the recommended launch grants capabilities for one run (setpriv, ambient capabilities) instead of persistent file capabilities; the socket admits any process of the collector's user, which the collector cannot tell from the viewer; the collector marks itself non-dumpable and should stay small enough to audit by eye. README: unprivileged, the collector reads only the user's own processes' maps. SPEC §11: a capture appends every received frame to a file"
  - evidence: "Reading of the collector and protocol on main at 31c9b45: main.rs holds whatever capabilities it was started with and asks for none, and marks itself non-dumpable (rustix set_dumpable_behavior); server.rs admits a connection only when local_socket::peer_is_current_user passes (SO_PEERCRED), merges each viewer's requests into one pending slot, and encodes frames once into shared buffers queued per viewer; framing.rs caps a client frame at 1,024 bytes; ClientFrame holds Resync and Focus, ServerFrame Hello, Snapshot, Delta and Focus; Hello carries raw_addresses; the protocol is at version 3"
  - precedent: ADR-400
  - precedent: ADR-401
observable:
  - "run: procscape-collector without --read-memory; the viewer's memory panel says memory reads are not switched on, and no read reaches process_vm_readv (a test counts calls)"
  - "run: procscape-collector --read-memory, unprivileged, with ptrace_scope 1; the memory panel of most of the user's processes says the kernel refused the read for lack of privilege"
  - "run: the collector started privileged (setpriv with cap_sys_ptrace and cap_dac_read_search, SPEC §2) and --read-memory; the memory panel of the user's own process shows 128 bytes as hex; another user's process, a non-dumpable agent, and any process under --conceal show contents withheld with the reason"
  - "run: cargo test -p procscape-collector memory, for the own-user test, --conceal, the region allowlist, the 128-byte bound, one pending request, the rate limit, identity checked before and after, zeroed buffers, and no bytes in any log line; cargo test -p procscape link, for memory frames kept out of captures"
  - "review: a security review of the implementation, recorded on its pull request, before it merges"
agent:
  name: claude
  model: claude-opus-5-5
status: proposed
date: 2026-10-15
deciders:
  - aaronsb
related: []
---

# ADR-402: The collector reads a slice's memory on demand, only with the privilege it was started with, for the user's own processes

## Summary

- **Decided:** The collector reads another process's memory contents only on a viewer's request for one open memory panel (ADR-311): one region, one window of at most 128 bytes, never streamed, polled, cached, logged or stored. It reads only when started with `--read-memory`, never under `--conceal`, and only for processes that pass ADR-401's own-user test: all ids the user's, no capabilities, dumpable, the same user namespace. It reads with whatever privilege it was started with and never asks for more. Unprivileged on a host with Yama's `ptrace_scope` at 1, the kernel refuses most reads, and the panel says so. Started privileged, as SPEC §2's launch already allows, it reads the user's own processes. The reply carries the bytes or the reason they were withheld. Bytes go to the requesting connection alone, and the implementation needs a security review before it merges.
- **Trades away:** With `--read-memory` on a privileged collector, every process of the operator's user can read the memory of the user's own dumpable processes through the socket. The collector cannot tell the viewer from those processes. Yama otherwise keeps that memory from them: browsers' and editors' memory, which can hold passwords and tokens. Other users' and root's memory is never shown, even when the collector could read it.
- **One-way?** No. A flag, a protocol message and a read path in the collector, with nothing stored; reversible in one session. Contents once shown cannot be unseen, which is why the flag is off by default.
- **Probes:**
  - *Confident (switch):* memory bytes appear only when you start the collector with its privileges and a switch that turns memory reading on; otherwise the panel says which is missing. Is turning it on at launch fine?
  - *Not confident (whose):* bytes are shown only for your own processes, never for root's or another user's, even when the collector could read them. Is that enough for what you want to look at?
- **Inversion:** One end has the viewer read memory itself: no privilege, but on this host refused for most processes. The other end has a collector that reads any process whenever asked: everything visible, but every process of the user becomes a reader of root's memory. The answer sits between: the operator's own processes, on request, behind a launch switch, with whatever privilege the operator already chose to grant.

## Context

ADR-311's memory panel shows a memory slice's map facts and, since the operator answered that bytes are essential, its contents. Reading another process's memory is the most sensitive thing procscape can do. Memory holds keys, passwords, tokens and documents, where a map holds only layout.

The kernel governs the read by a ptrace access check. On this host Yama's `ptrace_scope` is 1. Unprivileged, a process may read only its descendants and processes that named it, or any process, as a permitted tracer. Measured: the unprivileged reads of 176 of 250 same-user processes were refused, and 74 were allowed, those being Chromium- and Electron-based applications and sandboxes that permit any tracer. With `CAP_SYS_PTRACE` the check passes for every process (inferred from the kernel's rules). SPEC §2's privileged launch already grants that capability, for one run, to read every user's maps.

The collector's socket admits any process of the collector's user. The collector cannot tell the viewer from any of them (SPEC §2). ADR-400 decided that a privileged collector sends other users' maps by default, because the operator who grants the capabilities already holds root. ADR-401 decided which processes count as the user's own under `--conceal`: those the kernel would let the user read without privilege. A capture (SPEC §11) appends every received frame to a file.

## Decision

1. **Off by default.** The collector reads memory only when started with `--read-memory`. Without it, every request is answered "memory reads are not switched on". The collector says at startup whether memory reads are on, and `Hello` carries it (`memory_reads`), so the viewer can show the state as it shows a capture's.

2. **The privilege it was started with, never more.** The collector reads with whatever capabilities it holds and never asks for more. There is no setuid helper, no prompt, and no raising of a capability from its permitted set. The viewer never reads another process's memory itself.
   - **Unprivileged:** a read succeeds only where the kernel already lets any process of the user read the target, so the collector exposes nothing a process of the user could not read directly. Elsewhere the reply says the kernel refused for lack of privilege.
   - **Privileged:** started as SPEC §2 recommends, the collector reads the user's own processes past Yama's restriction.

   Making that privilege persistent or default is not decided here (Alternatives).

3. **Only the user's own processes, never under `--conceal`.**
   - **Own processes:** a process is read only when it passes ADR-401 decision 1's test, in every mode: its four uids and four gids the collector's, no permitted capabilities, dumpable, and the collector's user namespace. Its identity, start time included, is read before and after the read, and any change or failure withholds the bytes. Another user's process, root's included, is answered "another user's process" even when the collector could read it.
   - **Shielded agents:** the user's own non-dumpable agents (ssh-agent, gpg-agent) fail the dumpable check and stay shielded.
   - **`--conceal`:** the operator runs it when the session is not trusted (ADR-400), so under it no contents are read at all: "withheld under `--conceal`".

4. **On demand, one bounded window.** A request names one process, one region by the start the collector's stored map holds for it, an offset into that region, and a length of at most 128 bytes.
   - **Window:** the window must lie inside the region.
   - **When it reads:** the collector reads only in answer to a request. It never reads memory on its own, never streams, and never repeats a read on a timer.
   - **Merging:** each connection keeps one pending memory request, merged as its other requests are, so a newer request replaces one not yet served.
   - **Rate:** a connection is served at most 8 reads a second; past that the reply is "busy".
   - **Short reads:** a read that stops short at an unreadable page returns the bytes before it and says where and why it stopped. It never retries.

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
   - `anon_inode:` mappings (io_uring rings, perf buffers, DMA buffers);
   - any other pseudo-path.

   A region that is no longer in the collector's map with that start is answered "the region changed".

6. **Nothing kept, nothing logged.**
   - **Collector:** reads into a buffer of at most 128 bytes, encodes the reply into a frame for the requesting connection alone, and overwrites both the buffer and the frame's bytes with zeros once the frame is written or dropped. The zeroing is done by hand, with no new crate, and the security review checks that it is not optimised away. Contents never enter the collector's state, and no log line, verbose ones included, carries a byte. With `-v` a read is logged by process, region start, length and outcome.
   - **Viewer:** holds the bytes of the window on screen only, drops them when the window moves or the panel closes, keeps no earlier windows, never writes a memory frame to a capture or a log, and never reports bytes through the dev socket's `state`.
   - **Screenshots:** a screenshot of the panel is the operator's own act.

7. **Transport.** Contents travel only over the collector's existing socket: a `0700` directory, a `0600` socket, `SO_PEERCRED` admitting only the collector's user, and no network listener (SPEC §2). They are framed like every other message. No new route, file or socket carries them.

   This record does not add a check that the requester is the viewer, because none is possible within one user. The exposure in the Summary is the price of decision 1's switch.

8. **Protocol.** The protocol moves to version 4.
   - `Hello` gains `memory_reads: bool`.
   - `ClientFrame::Memory(MemoryRequest { id: ProcessId, region: u64, offset: u64, len: u16 })` asks for one window, `len` at most 128 (`MAX_MEMORY_WINDOW`). A larger one is refused unread.
   - `ServerFrame::Memory(MemoryReply { id, region, offset, outcome })` answers it, where `outcome` is one of:
     - `Bytes { bytes: Vec<u8>, stopped: Option<Stop> }`, `Stop` saying an unreadable page or an I/O error and at which offset;
     - `Withheld(Reason)`, `Reason` one of `Off`, `NoPrivilege`, `Concealed`, `OtherUser`, `NotReadable(Kind)` (no read permission, guard, kernel page, device, special mapping), `Changed` (the region or the process's identity changed, or the process exited), or `Busy`.

   A memory reply is never part of a snapshot or a delta, and goes only to the connection that asked.

9. **A security review before merge.** The implementation does not merge without a security review recorded on its pull request. The review covers decisions 1 to 8:
   - the own-user test applied on every read;
   - the region allowlist;
   - the bounds and the rate limit;
   - identity checked before and after;
   - the zeroing;
   - that no log, capture or dev reply carries a byte.

   The tests named in `observable` are its floor.

## Consequences

### Positive

- The memory panel shows real bytes of the operator's own processes, and says exactly why when it cannot.
- No privilege is added: the collector reads with what the operator already chose to grant, and the unprivileged collector exposes nothing new.
- Root's and other users' memory, and the user's shielded agents, never leave the collector, and `--conceal` withholds everything.

### Negative

- With `--read-memory` on a privileged collector, any process of the user can read the user's own dumpable processes' memory through the socket, which Yama would otherwise refuse it.
- Unprivileged on a Yama host, most processes' contents are refused, so contents mostly need a privileged launch.
- Windows of 128 bytes at a rate of 8 a second make the panel a viewer of small pieces, not a dump tool. That is deliberate, and slow to read a large region through.

### Neutral

- The protocol moves to version 4, and a viewer of version 3 cannot connect (SPEC §3.3).
- SPEC §2 and §3.3, the collector's help and the README describe `--read-memory` once it is built.
- A later record could add other users' contents under a separate switch; this one forecloses nothing.

## Alternatives Considered

- **Grant `CAP_SYS_PTRACE` persistently, as a file capability on the collector (`setcap cap_sys_ptrace+ep`).** Contents would work without a privileged launch. Not decided here. It is the operator's decision, and the recommendation is **no**. A file capability applies to every run by anyone who can execute the binary, and SPEC §2 already recommends grants for one run. The privileged launch the operator already uses carries the capability this record needs.
- **Include `CAP_SYS_PTRACE` in a default, unprivileged-looking launch** (a wrapper, a service unit). Recommendation: no, for the same reason. The operator should know, at each launch, that the collector can read memory.
- **Lower Yama's `ptrace_scope` to 0.** This would let the unprivileged collector read the user's processes. Rejected: it weakens the whole system for every process to serve one viewer.
- **The viewer reads memory itself.** No privileged code path at all, but on a Yama host the viewer is no process's ancestor and is refused for most targets. Rejected as not meeting the operator's answer.
- **Read other users' processes when privileged, as ADR-400 sends their maps.** Rejected for now. A map gives away layout, while memory gives away secrets, and through the socket every process of the user would become a reader of root's memory. A separate switch and record can revisit it.
- **Stream or refresh the window while the panel is open.** Rejected: one request, one read keeps every byte attributable to a reader's action, and bounds what a flood can take.
- **A larger window, or the whole region on request.** Rejected: a bulk read turns the panel into a dump tool. 128 bytes is the reference application's window, and paging covers a region step by step.
