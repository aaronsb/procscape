---
contract: adr/v1
kind: evidence
capability: collection
status: proposed
date: 2026-10-15
deciders:
  - aaronsb
related: []
---

# ADR-100: Object and relation coverage of procinsh

A read-only survey of the reference project `../procinsh` (`/home/aaron/Projects/viz/graph/procinsh`), made on 2026-10-15, of which system objects and relations it models and what data backs each.
It records coverage only: the operator said "procinsh is not a reference for color style - just coverage", and no styling is recorded here. SPEC's rule stands: procinsh is read for ideas, its code is never copied.
Paths below are under the procinsh root; "DEV" is `developer-docs/DEVELOPMENT.md`. The survey's own notes list what it did not read (section 5).

## 1. File access

- **Regular-file descriptors are not modelled.** The descriptor scanner recognises a `socket:[…]` link, a `pipe:[…]` link and a FIFO confirmed by `stat`, and skips everything else (`src/http_server/process/fds.rs:83-109`, `:348`). `fdinfo` is read only for `flags`, to get the access mode (`fds.rs:111-119`). Scans stop at 100,000 descriptors or 4 s system-wide (DEV:277).
- **File I/O is eBPF-observed.** fentry/fexit on `vfs_read`, `vfs_write`, `vfs_readv` and `vfs_writev`, regular files only, kernel threads skipped, nested calls counted once, the path taken with `bpf_d_path` before close (`src/http_server/system/files.bpf.c:43-120`). A file's identity is device, inode and inode generation, its path optional (`src/http_server/system/files.rs:17-24`). Aggregated per process, file and direction per window, at most 8,192 (`files.rs:15, 62-80`). Covers page-cache I/O; not physical disk, mmap, io_uring, splice or sendfile (`files.rs:14`; DEV:291). Needs `CAP_BPF`, `CAP_PERFMON` and BTF.
- **Per-process I/O:** `/proc/PID/io` read and write bytes on the process page only (`src/http_server/process/procfs.rs:86-94`).
- **Mapped files:** `/proc/PID/maps` and `smaps` per region (`src/http_server/process/maps.rs:77-170`). No link between processes mapping the same file.
- **Shared descriptors:** one pipe, socket or FIFO held by several processes is a "shared" relation, distinct from a peer (DEV:174, 225). Never regular files.
- **Not found:** directories, mount points, filesystems, inotify, fanotify, holder lists, cwd and root, locks.

## 2. Sockets and pipes without a peer

- An absent peer is "an external or unidentified process endpoint" (`src/http_server/system/snapshot.rs:87-88`), drawn as a short stub.
- Socket status by positive evidence only: listening, unconnected, peer present, unknown, via `pidfd_getfd`, `SO_ACCEPTCONN` and `getpeername` (DEV:229, 233); needs ptrace-level permission, else unknown.
- Relation states (`src/space/model.ts:26-41`): shared descriptor, candidate peer, confirmed connection, network destination, listening, no destination set (UDP), unknown destination. Unknown stays visible; only positive evidence hides (`model.ts:42`).
- TCP and UDP peers are matched by address within the process's network namespace and flagged candidate (`snapshot.rs:149-180`); unix peers are confirmed through sock_diag (DEV:227).
- Netlink sockets are drawn as a plate below the process (DEV:427).

## 3. Objects and relations

Cadence: a `/proc` scan about every second with a full resend every 60 s (DEV:169, 277); eBPF windows about every second (DEV:283-291). Privilege: sudo, or `cap_sys_ptrace`, `cap_bpf`, `cap_perfmon` and `cap_dac_read_search` (`README.md:51-57`).

| Type | Backed by |
|---|---|
| Process | pid and start ticks, parent, name, real and effective uid (`snapshot.rs:33`) |
| Process category | name rules (`src/space/model.ts:225-282`); containerd, docker, systemd and netns appear only as name patterns |
| Process family | childless siblings with one parent, category and base name, 3 or more (`model.ts:286-293`) |
| User | real and effective uid; no grouping by user |
| Thread | tid, name, state, CPU, priority, nice, policy, affinity, switches (`src/http_server/process/threads.rs:51-61`); perf sampling, process page only |
| CPU activity | per-process runtime, switches, running threads and CPU list from eBPF `sched_switch` (DEV:182, 289); cores are not objects |
| Memory region | `maps` and `smaps` (section 1) |
| External network destination | per process, protocol and remote address and port, with background reverse DNS (DEV:416; `src/http_server/system/resolver.rs:1`) |
| Netlink socket | plate below the process |
| Recent regular file | eBPF (section 1), held 30 s after last access, at most 32 per process and 512 overall (DEV:428) |
| Environment, auxv | `environ` up to 1 MiB, auxv by `process_vm_readv` (DEV:245-246) |
| Parent → child | parent id |
| Pipe, FIFO, socket | descriptor relation with each end's process, fd, resource, kind and access; sockets add protocol, state and addresses (DEV:174-190) |
| IPC traffic | eBPF on pipe and socket read and write, no payloads (DEV:290) |
| Signals | eBPF `signal_generate`, records generation, not delivery (DEV:185, 433-435) |
| Network namespace | scopes the TCP and UDP match only; not drawn |

**Not found:** cgroups, mounts and filesystems, containers as objects, systemd units, sessions and terminals, SysV or POSIX shared memory as objects, memfd, eventfd and other `anon_inode` descriptors, device files, GPU, network interfaces, kernel objects beyond netlink.

## 4. Carry-over

Ideas procscape can reuse: explicit coverage statements and scan limits that report truncation; connection status by positive evidence; confirmed, candidate and shared kept apart; external destinations grouped per process; an empty activity window read as "no data" unless the sensor is observing; file identity by device, inode and generation. What does not fit: file markers keyed per process rather than by inode, and no account of the many static regular-file descriptors (about 9,000 on the reference host).

## 5. Not read

`SECURITY_ANALYSIS.md`, `PREVIEW.md` past its headings, `AGENTS.md`; most of `fds.rs`, `sockets.rs`, `socket_metadata.rs`, `snapshot.rs`; the IPC, scheduler and signal BPF bodies; most of the front end beyond the files cited; tests.
