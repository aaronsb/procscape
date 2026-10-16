---
contract: adr/v1
kind: decision
verb: add
capability: collection
amends:
  - "ADR-200#decision"
basis:
  - operator: aaronsb
    level: guided
    said: "I think showing the real connections across strata as well as begin to show the resource uses there (file access for example)"
    via: operator message in the session, 2026-10-15, relayed verbatim by the coordinating session
  - operator: aaronsb
    level: guided
    said: "the reminder here is not to do anything extraordinary for collection than we already have tools for. we have to be realistic about time to generate data"
    via: written session message, 2026-10-15, recorded on ADR-202 and ADR-304
  - operator: aaronsb
    level: guided
    said: "Generally, the convention for tools is you can run them non sudo and they're user scoped and then with sudo they become system scoped (generally)"
    via: chat in the strata session, 2026-10-15, answering ADR-202's exposure probes; this record applies the rule ADR-202 recorded from it
  - evidence: "Measured on the reference desktop (Linux 7.2, 32 CPUs), unprivileged, 2026-10-15, with a C probe built for this record (medians of 31 runs): /sys/block with 4 NVMe disks and 7 partitions (size, removable, queue/rotational, dev, holders, slaves, dm/name, each partition's size, start and dev) 150 us; /proc/partitions 405 bytes, 3 us; /proc/self/mountinfo 14,960 bytes and 58 mounts, read and parsed in 79 us, of which 31 mounts on 28 superblocks hold data (7 local block-backed, 10 tmpfs, 8 overlay, 3 FUSE); poll(2) on the open mountinfo with timeout 0, 0.1 us; statfs of the 20 local and memory mounts, 7 us in all; /proc/swaps 1 us; /proc/diskstats 1,086 bytes and 11 rows, read and parsed in 10 us"
  - evidence: "Same host and probe, the descriptor scan imitated (readlink of every /proc/PID/fd entry, statx with AT_STATX_DONT_SYNC of each link with a path): 268 readable processes, 11,418 descriptors, 5,846 with a path, 4,956 regular files; 19 to 21 ms a pass with or without STATX_MNT_ID in the mask. Counted by mount id: 138 processes had regular files open on at least one data filesystem, 205 process-filesystem pairs in all, at most 3 filesystems in one process; 2,111 regular files lay on mounts not in the collector's mount table (1,269 memfds on the kernel's internal mount, 844 in sandboxed applications' mount namespaces) and 159 on pseudo filesystems"
  - evidence: "Same host: on btrfs, stat's st_dev is the subvolume's anonymous device, not the filesystem's. / and /home are subvolumes of one btrfs whose mountinfo device is 0:28, while stat gives 0:30 for / and 0:52 for /home; libc's mapping in /proc/self/maps carries 00:1c, which is 0:28. Of 4,956 open regular files, 4,247 had an st_dev matching no mount's device. Of 102,338 file-backed regions in 835 processes' maps, 98,231 carried a mount's device (btrfs, overlay, tmpfs, devtmpfs); the rest were memfds, device nodes and anonymous inodes"
  - evidence: "crates/procscape-collector/src/fds.rs on main at dc374a4: following a descriptor on an sftp FUSE mount by stat waited up to 4.9 s, which AT_STATX_DONT_SYNC avoids for FUSE; GH #60: an NFS, CIFS or 9p mount can still block a statx"
  - upstream: "statx(2): STATX_MNT_ID (Linux 5.8) returns the mount id of the file, the number in field 1 of /proc/PID/mountinfo. proc_pid_mountinfo(5): field 3 is major:minor, documented as the value of st_dev for files on the filesystem, which btrfs subvolumes break (above); field 5 the mount point, octal-escaped; the super options carry user_id= for FUSE and upperdir= for overlay. proc(5): /proc/PID/mounts and mountinfo are pollable, POLLPRI and POLLERR signalling a change. open(2): an O_PATH descriptor serves fstatfs since Linux 3.12; openat2(2): RESOLVE_NO_SYMLINKS"
  - upstream: "Linux Documentation/ABI/stable/sysfs-block: size in 512-byte sectors, removable, queue/rotational, holders and slaves directories, dm/name; Documentation/admin-guide/iostats.rst: /proc/diskstats counts sectors of 512 bytes, and after each row's major, minor and name its fields 3, 7 and 10 are sectors read, sectors written and milliseconds spent doing I/O; proc_swaps(5)"
  - upstream: "SPEC §2 (bounded reads, exposure, a collector small enough to audit by eye), §3.2 (collection tiers), §3.3 (protocol), §11 (captures, 0600)"
  - precedent: ADR-200
  - precedent: ADR-201
  - precedent: ADR-202
  - precedent: ADR-304
  - precedent: ADR-305
  - precedent: ADR-400
  - precedent: ADR-401
  - precedent: ADR-402
observable:
  - "run: cargo test -p procscape-collector storage"
  - "see: procscape-collector --dump lists each block device with its partitions and what it stands on, each filesystem with its kind, type, up to three mount points, backing device and usage, each swap area, and each process's open files per filesystem with its elsewhere count; no file path, inode or label appears"
  - "see: on a btrfs host, a shell with files open under / and /home counts them toward one filesystem whose mount points include both, and its libraries' regions carry that filesystem's device"
  - "see: `exec 3< /etc/hostname` in a shell raises that shell's count on the root filesystem by one at the next relations scan, and `exec 3<&-` lowers it"
  - "see: with a FUSE mount whose daemon is stopped (SIGSTOP), each scan's storage reads take what they took before; the filesystem is sent marked FUSE with no usage"
  - "see: a USB disk plugged in appears as a removable block device within one relations scan, and its filesystem when it is mounted"
  - "see: `dd if=/dev/zero of=<file on a disk> bs=1M count=2000 oflag=direct` moves that disk's written sectors every tick"
  - "see: a privileged run under --conceal, as a user other than root, sends no other user's process with file counts"
  - "run: --dump's timing shows the storage reads of a scan under 1 ms and /proc/diskstats under 0.1 ms a tick"
agent:
  name: claude
  model: claude-opus-5-5
status: proposed
date: 2026-10-15
deciders:
  - aaronsb
related: []
---

# ADR-203: The collector sends disks, filesystems and swap, and counts each process's open files per filesystem

## Summary

- **Decided:** The collector sends what lies at rest below the machine, and how many files each process holds open on it.
  - **Block devices:** from `/sys/block`, with size, removable, rotational, partitions, what each device stands on, and a device-mapper name. Read at start, and again when `/proc/partitions` changes.
  - **Filesystems:** one per superblock, from the collector's own `/proc/self/mountinfo`, read again when the table changes. Used and free space come from `statfs` each scan, for local, memory and overlay filesystems only. Pseudo filesystems are not sent. Network and FUSE filesystems are sent marked so and never measured.
  - **Swap and disk activity:** swap areas from `/proc/swaps` each scan; each disk's sectors read and written from `/proc/diskstats` each tick.
  - **File links:** every relations scan, each process carries its open regular files counted per filesystem. The counts come from the `statx` the descriptor scan already makes, with the descriptor's mount id added, so that a btrfs subvolume's files count toward their filesystem. Files on mounts the collector cannot see count as elsewhere. No path, inode or label of a file travels. This extends ADR-200 decision 1.
  - **Mapped files:** need nothing new; each region's device is already on the wire.
  - **Exposure:** file counts follow ADR-202's rule: unprivileged, the user's own processes; privileged, every user's; under `--conceal`, the user's own. Storage objects are readable by every local user and go out in every mode.
- **Trades away:**
  - Which file, and what a process does with it. A count per filesystem says where a process has files open, not what it reads or writes; per-process and per-file I/O wait for a decision of their own.
  - Usage of network and FUSE filesystems, whose `statfs` can wait on a server or a daemon.
  - Filesystems in other mount namespaces (containers, sandboxes): not drawn, only counted.
  - A filesystem spanning several devices (btrfs RAID, LVM across disks, ZFS) stands on the one device its mount names, or on what device-mapper's stack says.
  - Mount points travel as the kernel prints them, user names and volume labels in them included.
  - About 4 KB more in a snapshot on the reference desktop.
- **One-way?** No. Collector code and a protocol version bump; reversible in one session now, expensive once captures holding storage are kept (SPEC §11).
- **Probes:** *Not confident (access):* you asked to see file access. This shows, for the process you select, how many files it has open on each disk, and how busy each disk is as a whole; it does not show which files, or how much one process reads and writes as it happens. Is "what it has open, and where" what you meant, or did you mean reading and writing as it happens? *Confident (selected):* the lines from a process down to its disks are drawn for the process you select, and every process's counts are sent, so a disk's panel can list who has files open on it; is that the view you want, rather than every process's lines at once?
- **Inversion:** Between sending nothing of storage beyond each mapped region's device (today) and sending every open file as the kernel shows it (path, inode, offset, per process). The answer sends the storage objects whole, since every local user can read them, and per process only a count per filesystem.

## Context

The operator asked for "the real connections across strata as well as begin to show the resource uses there (file access for example)". ADR-304 placed data at rest in a storage stratum below the machine, and ADR-305 §10 drew it: disks as slabs, holder stacks, filesystems with their used space, swap, and links from the selected process to the filesystems holding its open and mapped files, each backed by a cheap read. None of it is sent today. The descriptor scan already `statx`es every descriptor whose link has a path, and keeps only the FIFOs among them (ADR-200 decision 1, ADR-201).

ADR-305 backs the file link with `st_dev` from that `statx`. On btrfs that is wrong: `st_dev` names the subvolume, not the filesystem, and on the reference desktop 4,247 of 4,956 open regular files carried an `st_dev` that no mount's device matched. The mount id `statx` also returns names the mount exactly, at no extra cost.

ADR-202 is the model: a collector record that widens what is sent, using reads the collector already makes or cheap new ones, with exposure, cost and a review decided together.

## Decision

1. **Block devices.** At start, and in any relations scan where `/proc/partitions` differs from the copy last read, the collector reads every entry of `/sys/block`. For each device it reads:
   - `dev` (major:minor), `size` (512-byte sectors), `removable` and `queue/rotational`;
   - `slaves`, the devices it is built from, by each entry's `dev`;
   - `dm/name` where it exists (device-mapper: LUKS, LVM);
   - each partition, a subdirectory holding a `partition` file, with its `dev`, `start` and `size`.

   A device's kind comes from its kernel name: `Nvme`, `Scsi` (sd, which includes SATA and USB disks), `Virtio` (vd), `Mmc`, `Loop`, `Dm`, `Md`, `Zram`, `Nbd` or `Other`. A loop device of size 0 (unattached) is not sent. `holders` is not read: it is the inverse of `slaves`, and the stack is built from `slaves` alone. The collector reads no model, serial number, WWID, partition label, UUID or loop backing file; nothing drawn needs them.
2. **Filesystems.** The collector holds `/proc/self/mountinfo` open, reads it at start, and reads it again in any relations scan where a `poll` with no wait reports a change.
   - **One per superblock.** A filesystem is keyed by mountinfo's major:minor, the superblock's device. That is also the device every mapped region of a file on it carries (decision 7). Its mounts, bind mounts and btrfs subvolumes alike, are its mount points.
   - **Kinds, by an allowlist of types.** `Local`: ext2, ext3, ext4, btrfs, xfs, f2fs, vfat, exfat, ntfs3, zfs, bcachefs, erofs, squashfs, iso9660, udf. `Memory`: tmpfs, ramfs. `Overlay`. `Network`: nfs, nfs4, cifs, smb3, 9p, ceph, afs. `Fuse`: fuse, fuseblk and every `fuse.*`. Every other type is pseudo (ADR-304 decision 2's list, and autofs, configfs, debugfs, securityfs, pstore, efivarfs, hugetlbfs, fusectl, binfmt_misc, devtmpfs and any type not listed) and is not sent. A type missing from the list is left undrawn rather than drawn wrongly.
   - **What it stands on, by text alone.** A `Local` filesystem whose device major is not 0 is its own block device. Otherwise its mount source's last component is matched against the block devices' and partitions' kernel names, and a `/dev/mapper/NAME` source against device-mapper names. An `Overlay` lies on the filesystem whose mount point is the longest prefix of its `upperdir`. No path from the table is followed or `stat`ed.
   - **Sent with it:** kind, type, up to three mount points and how many more, decoded from mountinfo's octal escapes as SPEC §3.1 decodes paths; whether it is mounted read-only; for `Network`, its source (`server:/export`), which ADR-305 labels it with; for `Fuse`, its subtype and its owner's uid from `user_id=`, not its source, which the daemon writes as it likes (sshfs writes `user@host:path`).
3. **Usage.** Each relations scan, the collector measures every `Local`, `Memory` and `Overlay` filesystem once, through one of its mount points: `openat2` with `O_PATH` and `RESOLVE_NO_SYMLINKS`, `fstatfs` on the descriptor, and a check that the descriptor's mount id is the mount's own. A directory swapped in under a mount point therefore measures nothing. A mount point that lies under a `Network`, `Fuse` or autofs mount is not opened, since walking to it could wait. `Network` and `Fuse` filesystems are never measured: their `statfs` waits on a server or a daemon. A filesystem carries its size, used and available bytes, or none.
4. **Swap areas.** Each relations scan, the collector reads `/proc/swaps`. Each area carries its kind (partition or file), size, used and priority, and what it lies on:
   - a partition or zram device, by kernel name, as in decision 2;
   - a swap file, by the filesystem whose mount point is the longest prefix of its path.

   No path is sent. What part of the used slots zswap holds in memory is the memory card's read of `/proc/meminfo` (ADR-305 §9), not decided here.
5. **Disk activity, each tick.** The collector reads `/proc/diskstats` every tick. For each device listed in `/sys/block` (whole devices and their stacks, not partitions), it sends sectors read, sectors written and milliseconds spent doing I/O, as the kernel's running totals, whenever they moved since the last tick. The viewer derives rates from consecutive ticks; a capture replays them exactly.
6. **File links, extending ADR-200 decision 1.** The scan's `statx` of each descriptor whose link has a path adds `STATX_MNT_ID` to its mask. The kernel fills the mount id on every call, and a pass measured the same time with or without it.
   - **What is counted:** a descriptor whose `statx` says regular file. It counts toward the filesystem its mount belongs to. Directories, device nodes (ADR-202), FIFOs and sockets are not files here.
   - **Elsewhere:** a regular file counts as `elsewhere` when its mount is not in the collector's table (a memfd on the kernel's internal mount, a file in a container's or sandbox's mount namespace), when its mount id is unknown because the table was cut (decision 10), or when its mount holds a pseudo filesystem.
   - **What a process carries:** `files`, its filesystems with a count of its regular files on each, ordered by count and then device, at most 32 (the most seen in one process was 3); and `elsewhere`, its other regular files, those past the 32 included.
   - **When:** every process, every relations scan. Sending every process costs about 5 bytes a link: about 1 KB on the measured desktop, a few KB at reference scale privileged. It lets a filesystem's panel list the processes holding files on it, which is why a disk will not unmount. A per-selection request would save those bytes, but would add a request path, a descriptor read per selection, and a wait of up to a scan. The viewer still draws the links for the selected process only (ADR-305 §10).
   - **What is kept:** no path, inode, offset or access mode of a file is kept or sent.
7. **Mapped-file links need nothing new.** Each region of a mapped file already travels with its device (SPEC §3.3), and that device is the superblock's, the filesystem's key in decision 2. On the measured desktop 98,231 of 102,338 file-backed regions matched a mount's device. The rest were memfds, device nodes and anonymous inodes, which link to no filesystem. The viewer draws a hairline from each file-backed card of the selected process to its filesystem.

   The concept sheet shows the storage objects the collector sends, the selected process's file links with their counts and its mapped-file links, what travels for each object and how often, and whose links go out in each mode:

   ![ADR-203 concept sheet: disks, a LUKS holder and filesystems on the storage slab, a FUSE plate with no usage, the selected process's file links labelled with counts and its file-backed cards' hairlines to the same filesystems; a table of each object's source, cadence, measured cost and bytes; and three panels for an unprivileged run, a privileged run and a privileged run under --conceal](figures/ADR-203-file-links.svg)
8. **Wire.** `PROTOCOL_VERSION` advances by one from what main carries when this lands: 4 today, so 5. ADR-313's executable field (written as version 4 before ADR-402 took 4) and ADR-202's endpoints each advance it too. Whichever lands first takes 5, and the next takes the one after.
   - **Snapshot:** every block device, filesystem (with its usage) and swap area whole; every disk's I/O totals; and each process's `files` and `elsewhere` when either is non-empty.
   - **Delta:** block devices and filesystems added or changed (whole) and removed (by device), in a scan where the device list or the mount table changed; usage of each filesystem whose figures changed, and changed swap areas, on scan ticks; I/O totals of each disk that moved, every tick; each process's file counts whole when they changed, on scan ticks only, as ADR-200 sends `Ends`.
   - **Size:** a block device about 22 bytes and 12 more a partition; a filesystem about 40 bytes and its mount points' text; a swap area about 16; I/O totals about 20 a disk; a usage update about 15; a file link about 5. On the measured desktop a snapshot gains about 4 KB (28 filesystems, 1.2 KB of it mount points), and a tick's delta at most about 100 bytes of I/O totals.
9. **Exposure.**
   - **Storage objects in every mode.** `/sys/block`, `/proc/partitions`, `/proc/diskstats`, `/proc/swaps` and a process's `mountinfo` are readable by every local user, and a filesystem's usage by any user who can reach a mount point. They go out unconcealed in every mode, as ADR-401's test would allow: a user's own processes could read them without privilege.
   - **Mount points, not withheld.** Mount points are sent as the kernel prints them, those naming a user or a volume included (`/run/media/USER/LABEL`, `/run/user/UID/doc`, another user's FUSE mount under their home), since every local user reads the same table. ADR-202 withheld other users' sound and input holdings because nothing else would tell a user who is using a microphone; a mount table is no such secret.
   - **File counts follow ADR-202's rule, as accepted.** Unprivileged, the scan reads only the user's own descriptors (ADR-200 decision 7), so only their processes carry file counts: the user sees what the user can see. Privileged, every user's processes carry them by default. Under `--conceal`, by ADR-401's test read stably through the pass, only the user's own processes carry them. So which other users' processes hold files on a removable disk is not sent.
   - **Who receives it.** A privileged run serves all of this only to its restricted peer (ADR-402).
   - **Captures** (SPEC §11) hold mount points and file counts under their existing `0600` mode.
10. **Bounds and cost.**
    - **Bounds** (SPEC §2): each sysfs file read stops at 4 KiB; at most 1,024 block devices, 128 partitions and 64 slaves each; `mountinfo` read to 1 MiB and 8,192 mounts, a table past either marked cut, with files on mounts not read counting as elsewhere; mount points of 4 KiB each; at most 4,096 filesystems sent; `/proc/swaps` 64 areas; `/proc/diskstats` 1 MiB. Every number parsed is checked, and a malformed row is skipped.
    - **Cost, measured unprivileged on the reference desktop:** at start, `/sys/block` 150 µs (4 disks, 7 partitions) and `mountinfo` 79 µs. Each relations scan: the `/proc/partitions` check 3 µs, the mount table's `poll` 0.1 µs, `statfs` of 20 mounts 7 µs, `/proc/swaps` 1 µs, and the file counts no measurable time; under 0.1 ms in all. Each tick: `/proc/diskstats` 10 µs.
    - **Reporting:** `--dump` reports each read's time.
11. **Review.** The implementation widens what the collector sends and walks mount points it does not own. It gets a security review against SPEC §2 before it merges, as ADR-200's and ADR-202's do. The review covers the bounds, the `statfs` walk and its mount-id check, the type allowlist, and the exposure rule.
12. **Out of scope.**
    - Which files a process has open (paths), even for the selected process: a focus-tier request with its own exposure decision.
    - Reads and writes per file or per process as they happen. Per file needs eBPF. Per process, `/proc/PID/io` gives bytes moved through the storage layer, a cheap read but one per process per tick, and not per filesystem; it waits for a decision of its own.
    - Page cache per file (ADR-305 §13).
    - Which process serves a FUSE mount. No read names it; the viewer may infer it, marked inferred (ADR-304 decision 8), from the mount's owner and that user's `Fuse` holdings (ADR-202).
    - The other devices of a filesystem spanning several, beyond what device-mapper's `slaves` show.
    - Filesystems mounted only in other mount namespaces.
    - A process's working directory and root.

## Consequences

### Positive

- The storage stratum ADR-304 placed gets real objects: disks, their stacks, filesystems with measured usage, swap, and disk activity that moves only with measured sectors.
- A selected process's files and mapped files reach the filesystems that hold them, from reads the collector already makes; only the mount id is new, at no measured cost.
- Counting by mount id rather than `st_dev` keeps btrfs subvolumes, the commonest layout on the reference desktop, on their filesystem.
- A filesystem's panel can list who holds files on it.
- No path, inode or label of any file travels, and no network or FUSE filesystem can stall a scan.
- Everything new costs under 0.1 ms a scan and 10 µs a tick on the reference desktop.

### Negative

- A count says where a process has files open, not whether it uses them; a process holding a log open and idle reads the same as one writing to it.
- Files in containers' and sandboxes' own mount namespaces, and memfds, show only as `elsewhere` (on the measured desktop, 2,111 of 4,956 regular files).
- Network and FUSE filesystems show no usage.
- A device-mapper rename that leaves `/proc/partitions` unchanged shows at the next change or restart.
- An overlay's `upperdir` or a swap file's path reached through a symbolic link can place it on the wrong filesystem, since placement is by text.
- Mount points naming users and removable volumes reach the viewer, any process of the user on an unprivileged socket, and captures.
- A privileged run sends which other users' processes hold files on each filesystem, unless `--conceal` is given.

### Neutral

- ADR-200 changes: decision 1 keeps a count of regular files per filesystem as well as sockets and FIFOs, from the same `statx`, with `STATX_MNT_ID` added.
- ADR-305 §10 follows when this is accepted: the file link is backed by the descriptor's mount id, not `st_dev`; a block device's model class is its kind from the kernel name; holder stacks come from `slaves`; and a FUSE filesystem's hairline to its daemon is inferred.
- SPEC §3 gains storage objects and per-process file counts, and SPEC §3.2's relations tier carries the counts.

## Alternatives Considered

- **File links by `st_dev`** (ADR-305 §10 as written). No new field, but on btrfs `st_dev` names the subvolume: 4,247 of 4,956 open files matched no mount's device on the measured desktop.
- **The mount id from each descriptor's `fdinfo`.** The same answer, at one more read per regular file (about 7 µs each, ADR-202's figure, so about 35 ms for 4,956), where `statx` returns it free.
- **File counts for the selected process only, on request** (ADR-305 §10's wording). Saves 1 to 4 KB a snapshot. It adds a request, a descriptor read per selection, and a wait for the first counts, and a filesystem's panel could not list its holders.
- **Each open file for the selected process, by path.** Answers "which files", but needs an exposure decision for another user's paths and a focus-tier request; left out of scope.
- **Per-process I/O from `/proc/PID/io` each tick.** The nearest cheap read to reading and writing as it happens, but it is per process, not per filesystem, and costs a read per process per tick. It waits for the access probe's answer.
- **`statfs` of every filesystem on a thread with a timeout.** Gives network and FUSE usage, but a hung server parks a thread per mount and the figure arrives late or never.
- **Withholding mount points that name a user or a volume.** Hides nothing a local user cannot read in `/proc/self/mountinfo`, and loses the label ADR-305 draws.
- **Block-device changes by udev events on a netlink socket.** Immediate, but a socket and a parser for what a 3 µs check each scan catches.
- **Resolving mount sources and `upperdir` by `stat`.** Exact through `/dev/disk/by-uuid` and symbolic links, but a path walk per mount, through directories other users may own; the kernel prints canonical device names in mountinfo, so text covers the common case.
- **Disk activity per scan rather than per tick.** Cheaper by a few µs, but a disk's glow would move every three seconds while the towers move every second.
