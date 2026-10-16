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
  - evidence: "Same host and day, a second C probe after the review of PR #104: of the 2,121 regular files on mounts outside the collector's table, 433 lay on a superblock in the collector's table once each holder's own mount namespace was consulted (a sandbox's bind of /home); 9 other mount namespaces held such files, 157 KB of /proc/PID/mountinfo in all, 118 us a namespace and 1.1 ms for the 9, read lazily for 89 holders' ns/mnt links. The usage walk, one component at a time with openat2(O_PATH, RESOLVE_NO_SYMLINKS) and each directory's mount checked before the next lookup: 17 local and memory superblocks, 35 lookups, 84 us a pass with the mount id read from /proc/self/fdinfo and 39 us with statx(AT_STATX_DONT_SYNC); 16 measured, 1 refused (EACCES)"
  - evidence: "Review of PR #104 (AI-assisted, 2026-10-15): the single-lookup usage walk could be stalled by a FUSE mount slipped onto a path component after the table was read; a privileged run measured usage the user could not reach; files opened through a sandbox's bind of a host filesystem counted as elsewhere; overlay statfs repeats the upper filesystem's figures (ovl_statfs); the exposure default needed ADR-400's argument; GH #60's skip; the Neutral list; unbounded and user-controlled strings; ZFS, overlay maps and the second type allowlist. See Revisions"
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
  - "run: a FUSE mount made with a stopped daemon on a directory above a local mount point, between two scans; the next scan's usage walk refuses that filesystem at the FUSE mount's root and the scan finishes on time"
  - "see: a flatpak application with a file open under /home counts it toward the /home filesystem, not as elsewhere"
  - "see: a privileged run under --conceal sends no usage for a filesystem mounted under another user's 0700 directory"
  - "see: a privileged run under --conceal keeps the usage of the user's USB disk under /run/media/USER, which udisks2 makes root's 0700 with an ACL entry for the user"
  - "see: with /efi or /boot mounted through x-systemd.automount, its vfat or ext4 filesystem carries usage; once systemd has expired it, the filesystem is gone and the walk mounts nothing"
  - "run: an ordinary user mounts and unmounts a FUSE filesystem every relations scan; --dump shows the collector's mount table re-read no sooner than the lesser of 100 times the last re-read's time and 30 s after it, and a USB disk mounted meanwhile, with no mount change after it, appears at the next re-read"
  - "see: a USB disk plugged in appears as a removable block device within one relations scan, and its filesystem when it is mounted"
  - "see: `dd if=/dev/zero of=<file on a disk> bs=1M count=2000 oflag=direct` moves that disk's written sectors every tick"
  - "see: a privileged run under --conceal, as a user other than root, sends no other user's process with file counts"
  - "run: --dump's timing shows the storage reads of a scan under 1 ms when no mount table changed and /proc/diskstats under 0.1 ms a tick"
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
  - **Filesystems:** one per superblock, from the collector's own `/proc/self/mountinfo`, read again after the table changes, no more often than its cost allows. Used and free space come from `statfs` each scan, for local and memory filesystems only, reached by a walk that never looks up a name inside any other kind of mount. Pseudo filesystems are not sent. Overlays, network and FUSE filesystems are sent marked so and never measured.
  - **Swap and disk activity:** swap areas from `/proc/swaps` each scan; each disk's sectors read and written from `/proc/diskstats` each tick.
  - **File links:** every relations scan, each process carries its open regular files counted per filesystem. The counts come from the `statx` the descriptor scan already makes, with the descriptor's mount id added, so that a btrfs subvolume's files count toward their filesystem. A file opened through another mount namespace (a sandbox's bind of `/home`) is placed through that namespace's mount table, read as ADR-200 reads each network namespace's tables. Files on filesystems the collector does not send count as elsewhere. No path, inode or label of a file travels. This extends ADR-200 decision 1.
  - **Mapped files:** need nothing new; each region's device is already on the wire.
  - **Exposure:** file counts follow ADR-202's rule: unprivileged, the user's own processes; privileged, every user's; under `--conceal`, the user's own. Storage objects are readable by every local user and go out in every mode; under `--conceal`, usage of a filesystem the user could not reach unprivileged is withheld.
- **Trades away:**
  - Which file, and what a process does with it. A count per filesystem says where a process has files open, not what it reads or writes; per-process and per-file I/O wait for a decision of their own.
  - Usage of overlays (their upper filesystem's figures stand for them), and of network and FUSE filesystems, whose `statfs` can wait on a server or a daemon.
  - Filesystems mounted only in another mount namespace (a container's or sandbox's own tmpfs), and memfds: not drawn, only counted.
  - A filesystem spanning several devices (btrfs RAID, LVM across disks) stands on the one device its mount names, or on what device-mapper's stack says; a ZFS dataset names a pool, not a device, and stands on nothing.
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
2. **Filesystems.** The collector holds `/proc/self/mountinfo` open, reads it at start, and reads it again after it changes. Each relations scan polls it with no wait. A `poll` that reports a change also clears it (`mounts_poll` resets the event as it reports it), so the report sets a pending flag, which later polls do not clear. The table is read again in the first scan where the flag is set and decision 10's rate limit has passed, and the flag is cleared by that read. A change reported while the limit holds is therefore read when it passes, though nothing changes after it.
   - **One per superblock.** A filesystem is keyed by mountinfo's major:minor, the superblock's device. That is also the device every mapped region of a file on it carries (decision 7). Its mounts, bind mounts and btrfs subvolumes alike, are its mount points.
   - **Kinds, by an allowlist of types.** `Local`: ext2, ext3, ext4, btrfs, xfs, f2fs, vfat, exfat, ntfs3, zfs, bcachefs, erofs, squashfs, iso9660, udf. `Memory`: tmpfs, ramfs. `Overlay`. `Network`: nfs, nfs4, cifs, smb3, 9p, ceph, afs. `Fuse`: fuse, fuseblk and every `fuse.*`. Every other type is pseudo (ADR-304 decision 2's list, and autofs, configfs, debugfs, securityfs, pstore, efivarfs, hugetlbfs, fusectl, binfmt_misc, devtmpfs and any type not listed) and is not sent. A type missing from the list is left undrawn rather than drawn wrongly. This list says what holds data to draw. SPEC §2's list of local types, which judges whether the viewer's path is safe to run, serves another purpose, and the two are not to be merged.
   - **What it stands on, by text alone.** A `Local` filesystem whose device major is not 0 is its own block device. Otherwise its mount source's last component is matched against the block devices' and partitions' kernel names, and a `/dev/mapper/NAME` source against device-mapper names. A source that matches neither, such as a ZFS dataset (`pool/home`), stands on nothing. An `Overlay` lies on the filesystem whose mount point is the longest prefix of its `upperdir`. No path from the table is followed or `stat`ed.
   - **Sent with it:** kind, type, up to three mount points and how many more; whether it is mounted read-only; for `Network`, its source (`server:/export`), which ADR-305 labels it with; for `Fuse`, its subtype and its owner's uid from `user_id=`, not its source, which the daemon writes as it likes (sshfs writes `user@host:path`).
   - **Untrusted text.** Any local user chooses some of this text, by naming a directory they mount on or by `fusermount -o subtype=`. Mountinfo octal-escapes only space, tab, newline and backslash in mount points and sources, and `seq_show_option` escapes super options (`upperdir=`, `user_id=`) the same way, commas included. The collector decodes each the same way, as SPEC §3.1 decodes map paths. A decoded mount point, source or subtype can still carry control bytes and invalid UTF-8. It travels as a string with invalid UTF-8 replaced, as map paths do, and `--dump` replaces control characters, as SPEC §2 does for `viewer:` lines. Decision 10 bounds each string.
3. **Usage, by a walk that looks up names only inside local and memory mounts, and devtmpfs.** Each relations scan, the collector measures every `Local` and `Memory` filesystem once, through one of its mount points. A filesystem carries its size, used and available bytes, or none.
   - **The walk.** It starts from `/` and takes the mount point one component at a time, each with `openat2(O_PATH | O_NOFOLLOW, RESOLVE_NO_SYMLINKS | RESOLVE_NO_MAGICLINKS)` relative to the directory before it. Before each lookup it reads the directory's mount id from `/proc/self/fdinfo` of its descriptor, which makes no call into any filesystem. It looks the next name up only if that mount is one the walk may pass through: a `Local` or `Memory` mount in the table, or devtmpfs. Where the table names the next component as a mount point, the walk judges it by the topmost mount there, the one that no other mount at the same mount point has as its parent, since a lookup lands on the topmost: it steps onto the component only if that mount is one it may pass through, and refuses it if it is `Network`, `Fuse`, autofs or any other kind. At the end, the descriptor's mount id must be the measured mount's own; then `fstatfs`.
   - **Passing through devtmpfs, never measuring it.** The set the walk may pass through is the measured set (`Local`, `Memory`) plus devtmpfs; the set measured and sent stays `Local` and `Memory`. devtmpfs is the kernel's own shmem-backed `/dev`: no user can mount one, it has no userspace revalidation, and `/dev` is root's. Passing through it lets the walk reach `/dev/shm`, whose tmpfs is measured. A user cannot mount FUSE on `/dev/shm` itself (root's, mode `1777`, which `fusermount` refuses), and anything mounted under `/dev` is judged by its own kind at the step onto it.
   - **Off the tick, against a current table.** Mount ids are reused, so a walk judged by a table read before a change could step inside a mount that took a freed id. No walk starts while a change to the table is pending (decision 2). Before each lookup and before `fstatfs`, the walk polls the held `mountinfo`; on any reported change it latches the pending flag and gives up, and the filesystems it did not reach keep their last usage. A mount exists before the walk can stand on it, so its change is reported before the step that would meet it. `fstatfs` itself can wait on I/O (vfat counting free clusters, udf reading its space bitmap), on a failing disk or on a loop device whose image a user serves. So the walks run on a thread of their own, one job at a time, and a scan waits for them at most 100 ms, taking what is in and keeping each other filesystem's last usage. A filesystem whose walk is still running at that deadline is stuck: it is sent with no usage and not walked again until its mounts change, and no other walk starts until it returns, so at most one walk is ever outstanding.
   - **Why per component.** A lookup in a directory calls into that directory's filesystem. Crossing onto a FUSE mount's root makes no call into FUSE, which has no weak revalidation. So a FUSE mount that any user slips onto a component after the table was read is met at its root and refused before any name is looked up inside it. NFS does revalidate a root the walk lands on (`d_weak_revalidate`, a GETATTR once its attribute cache has expired). The walk therefore never steps onto a mount point whose topmost mount in the table is a network mount. A network mount slipped in after the table was read can still delay one step on a hung server; only root, or an fstab `user` entry, can mount one. A directory swapped in under a mount point fails the last check and measures nothing.
   - **Never measured:** `Overlay`, since `statfs` on an overlay returns its upper filesystem's figures, which that filesystem already carries; `Network` and `Fuse`, whose `statfs` waits on a server or a daemon; a filesystem on a loop or network block device, or on a holder built from one, whose I/O a user may serve (an active-seat user can have udisks2 set up a loop device on an image they open on their own FUSE mount); devtmpfs; a mount whose walk is refused; a stuck filesystem.
   - **Autofs, the premises the security review starts from.**
     - The walk never looks a name up inside an autofs mount (it is neither `Local` nor `Memory`). It steps onto an autofs mount point only when the table shows a `Local` or `Memory` filesystem mounted on top of the trigger, as systemd stacks a mounted `x-systemd.automount` `/efi` or `/boot`; the step then crosses the trigger's `d_manage`, below, and lands on that filesystem.
     - Each open uses `O_PATH` without `O_DIRECTORY` on one component, which carries no `LOOKUP_OPEN`, so `follow_automount` returns without mounting. An `x-systemd.automount` mount point that was not mounted when the table was read has the trigger as its topmost mount, and is refused, not mounted. One that was mounted is measured through the filesystem on top. One that expires between the table's read and the walk leaves the walk on the trigger, whose mount id fails the last check, so it is refused and not mounted again.
     - `d_manage` can still wait on an expiry or a mount in progress. In the collector's namespace, those are root's daemons (systemd, automount), not another user's. The worst case is a slow source that someone else has just triggered.
   - **Under `--conceal`,** a filesystem is measured only when the user could reach its mount point without privilege. Every directory the walk passes must grant search to the user, judged in the kernel's order. The user is the uid, gid and supplementary groups ADR-402 decision 3 finds for the viewer.
     - **Without an access ACL:** the owner's bits if the user owns it, else the group's bits if a group matches, else other's.
     - **With an access ACL:** the owner entry, if the user owns the directory; else a named-user entry for the user's uid, masked; else the group class. If the owning-group entry or any named-group entry matches one of the user's groups, the answer is theirs: search is granted if one of them grants it after the mask, and refused otherwise, and other is not consulted. Other decides only when no group-class entry matches the user. So `group:students:---` with `other::--x` refuses a student, as the kernel does.
     - **Reading the ACL:** `getxattr` of `system.posix_acl_access` on `/proc/self/fd/N`, or `getxattrat(fd, "", AT_EMPTY_PATH)` from Linux 6.13. `fgetxattr` refuses `O_PATH` descriptors. Only `ENODATA` means no ACL. Any other error, an entry the parser does not know (a header that is not version 2, a size not 4 plus a multiple of 8, an unknown tag), or an ACL lacking the owner, owning-group or other entry, counts as not reachable. The kernel never stores an ACL lacking the owner or owning-group entry (`posix_acl_valid` rejects it with `EINVAL`), and `posix_acl_permission` returns `EIO` for one lacking the other entry, as for an unknown tag; the check refuses all three.
     - **Where it differs from the kernel, it refuses.** With a mask of `---` the directory's group bits are 0, so the kernel skips the ACL and judges by the mode bits, where a named user may pass on other's bits; this check refuses that user. The one difference the review found withholds usage the user could read; it does not send usage the user could not.
     - **Result:** udisks2's `/run/media/USER`, root's `0700` with an ACL entry granting the user `r-x`, is reachable, so the user's own USB disk keeps its usage. A filesystem the user could not reach has its usage withheld. Unprivileged, the kernel makes the same refusal itself.
4. **Swap areas.** Each relations scan, the collector reads `/proc/swaps`. Each area carries its kind (partition or file), size, used and priority, and what it lies on:
   - a partition or zram device, by kernel name, as in decision 2;
   - a swap file, by the filesystem whose mount point is the longest prefix of its path.

   No path is sent. What part of the used slots zswap holds in memory is the memory card's read of `/proc/meminfo` (ADR-305 §9), not decided here.
5. **Disk activity, each tick.** The collector reads `/proc/diskstats` every tick. For each device listed in `/sys/block` (whole devices and their stacks, not partitions), it sends sectors read, sectors written and milliseconds spent doing I/O, as the kernel's running totals, whenever they moved since the last tick. The viewer derives rates from consecutive ticks; a capture replays them exactly.
6. **File links, extending ADR-200 decision 1.** The scan's `statx` of each descriptor whose link has a path adds `STATX_MNT_ID` to its mask. The kernel fills the mount id on every call, and a pass measured the same time with or without it.
   - **What is counted:** a descriptor whose `statx` says regular file. It counts toward the filesystem its mount belongs to. Directories, device nodes (ADR-202), FIFOs and sockets are not files here.
   - **Other mount namespaces, as ADR-200 reads other network namespaces.** A sandbox that bind-mounts `/home` opens files through a mount that exists only in its own namespace, but on a superblock the collector sends. When a process holds a regular file whose mount id is not in the collector's table, the collector `stat`s the process's `/proc/PID/ns/mnt`, as ADR-200 reads `ns/net`. If that namespace is not the collector's own, it reads that namespace's table once, through `/proc/PID/mountinfo` of the holder. It holds the table open keyed by the namespace's inode, reads it again in the first scan after `poll` reports a change, latching the report in a pending flag as decision 2 does for the collector's own table, and drops it when no holder remains. The mount id then gives a major:minor, and a file whose superblock the collector sends counts toward that filesystem. Nothing from these tables is sent. The namespace is checked before and after the read, as ADR-200 checks `ns/net` for the network tables. Bounds are in decision 10, the user's own processes' namespaces first (ADR-201). Measured: 9 such namespaces, 1.1 ms to read all their tables, which happens again only when one changes; 433 sandboxed files placed that would otherwise count as elsewhere.
   - **Elsewhere:** a regular file counts as `elsewhere` when its mount is in no table read (a memfd on the kernel's internal mount); when its superblock is one the collector does not send (a container's or sandbox's own tmpfs, a pseudo filesystem); when its mount id is unknown because a table was cut or a namespace's table was not read (decision 10); or when its `statx` was skipped or abandoned. The last case keeps GH #60's candidate fix, skipping `statx` for paths on network filesystems, from reopening this record: such files count as elsewhere.
   - **What a process carries:** `files`, its filesystems with a count of its regular files on each, ordered by count and then device, at most 32 (the most seen in one process was 3); and `elsewhere`, its other regular files, those past the 32 included.
   - **When:** every process, every relations scan. Sending every process costs about 5 bytes a link: about 1 KB on the measured desktop, a few KB at reference scale privileged. It lets a filesystem's panel list the processes holding files on it, which is why a disk will not unmount. A per-selection request would save those bytes, but would add a request path, a descriptor read per selection, and a wait of up to a scan. The viewer still draws the links for the selected process only (ADR-305 §10).
   - **What is kept:** no path, inode, offset or access mode of a file is kept or sent.
7. **Mapped-file links need nothing new.** Each region of a mapped file already travels with its device (SPEC §3.3), and that device is the superblock's, the filesystem's key in decision 2. On the measured desktop 98,231 of 102,338 file-backed regions matched a mount's device. The rest were memfds, device nodes and anonymous inodes, which link to no filesystem. The viewer draws a hairline from each file-backed card of the selected process to its filesystem. For a process in a container on an overlay, `maps` reports the real file's device, the host filesystem's, while its open files count toward the overlay or as elsewhere, so its two kinds of link can disagree.

   The concept sheet shows the storage objects the collector sends, the selected process's file links with their counts and its mapped-file links, what travels for each object and how often, and whose links go out in each mode:

   ![ADR-203 concept sheet: disks, a LUKS holder and filesystems on the storage slab, a FUSE plate with no usage, the selected process's file links labelled with counts and its file-backed cards' hairlines to the same filesystems; a table of each object's source, cadence, measured cost and bytes; and three panels for an unprivileged run, a privileged run and a privileged run under --conceal](figures/ADR-203-file-links.svg)
8. **Wire.** `PROTOCOL_VERSION` advances by one from what main carries when this lands. Firmware on bedrock (ADR-305 §11) took 5, the cores 6 and the sky's endpoints 8, so this takes 9. ADR-313's executable field (written as version 4 before ADR-402 took 4) and ADR-202's endpoints each advance it too: whichever lands next takes the one after.
   - **Snapshot:** every block device, filesystem (with its usage) and swap area whole; every disk's I/O totals; and each process's `files` and `elsewhere` when either is non-empty.
   - **Delta:** block devices and filesystems added or changed (whole) and removed (by device), in a scan where the device list or the mount table changed; usage of each filesystem whose figures changed, and changed swap areas, on scan ticks; I/O totals of each disk that moved, every tick; each process's file counts whole when they changed, on scan ticks only, as ADR-200 sends `Ends`.
   - **Size:** a block device about 22 bytes and 12 more a partition; a filesystem about 40 bytes and its mount points' text; a swap area about 16; I/O totals about 20 a disk; a usage update about 15; a file link about 5. On the measured desktop a snapshot gains about 4 KB (28 filesystems, 1.2 KB of it mount points), and a tick's delta at most about 100 bytes of I/O totals.
9. **Exposure.**
   - **Storage objects in every mode.** `/sys/block`, `/proc/partitions`, `/proc/diskstats`, `/proc/swaps` and a process's `mountinfo` are readable by every local user. They go out unconcealed in every mode, as ADR-401's test would allow: a user's own processes could read them without privilege.
   - **Usage, the one exception.** A filesystem's usage is readable by a user who can reach a mount point. A privileged run's walk passes directories the user cannot search: another user's `0700` home, root's `/var/lib/docker`. So by default it sends usage the user could not read unprivileged, as ADR-400's default sends what privilege reads. Under `--conceal` it withholds that usage (decision 3).
   - **Mount points, not withheld.** Mount points are sent as the kernel prints them, those naming a user or a volume included (`/run/media/USER/LABEL`, `/run/user/UID/doc`, another user's FUSE mount under their home), since every local user reads the same table. ADR-202 withheld other users' sound and input holdings because nothing else would tell a user who is using a microphone; a mount table is no such secret.
   - **File counts follow ADR-202's rule, as accepted.** Unprivileged, the scan reads only the user's own descriptors (ADR-200 decision 7), so only their processes carry file counts: the user sees what the user can see. Privileged, every user's processes carry them by default. Under `--conceal`, by ADR-401's test read stably through the pass, only the user's own processes carry them, so which other users' processes hold files on a removable disk is not sent.
   - **Why no class is withheld by default.** ADR-202 withholds other users' sound, video, input and USB holdings even by default, since they tell who is using a microphone, a camera or a keyboard right now. A file count has no such class. ADR-400's default already sends every other user's map with the path of every file it maps, a device and inode per region, so it says which filesystems and which files their processes use. A count of open files per filesystem says less than that, about the same processes. That includes counts on a removable disk or an encrypted FUSE mount, whose mapped files ADR-400 already names.
   - **Who receives it.** A privileged run serves all of this only to its restricted peer (ADR-402).
   - **Captures** (SPEC §11) hold mount points and file counts under their existing `0600` mode.
10. **Bounds and cost.**
    - **Reads** (SPEC §2):
      - each sysfs file stops at 4 KiB; at most 1,024 block devices, 4,096 partitions in all, and 16 slaves each;
      - the collector's `mountinfo` is read to its end and parsed as it streams, one line held at a time to 64 KiB; a longer line is read through and counted, not kept, and the table is marked cut. Every line that is not FUSE is kept, with no cap on their number or their text: in the collector's namespace only root makes such mounts, itself or through udisks2 and fstab `user` entries, and the kernel's `fs.mount-max` bounds them. FUSE lines are kept until their text passes 1 MiB for the user's own mounts and another 1 MiB for other users', then read through and only counted. Files on a mount not kept count as elsewhere. Mountinfo escapes a space or a backslash as four bytes in the mount point and the source, and libfuse takes the source from the user's `-o fsname=`, up to `PATH_MAX`. So one FUSE line can approach 32 KiB, and the 1,000 FUSE mounts `mount_max` allows other users by default about 32 MiB, all of it read through on each re-read;
      - re-reads of the collector's table are limited by their own cost: after a re-read that took a time T, the next waits until the lesser of 100 T and 30 s has passed, and the last table stands in between. The wait is a spacing, not a queue: the next re-read picks up every change made since the last, its pending flag (decision 2) kept set until then. A change is therefore read at most 30 s plus one relations interval after it is reported, since the re-read happens in the first scan after the wait, about 18 s in the worst case estimated below. On the measured desktop, 79 µs, nothing waits past the next scan. A table someone changes every scan is read again at most once in 100 times what reading it costs;
      - other namespaces' tables: at most 128 namespaces and 8 MiB in a scan, each table to 1 MiB, the namespaces of the user's own processes first (ADR-201); a file in a namespace not read counts as elsewhere;
      - `/proc/swaps` to 64 areas; `/proc/diskstats` to 1 MiB.

      Every number parsed is checked, and a malformed row is skipped.
    - **Strings:** a kernel name 32 bytes, a device-mapper name 128, a mount point 4 KiB, a network source 1 KiB, a FUSE subtype 64; a longer one is cut and marked so. The mount points and sources of all filesystems in one snapshot share 1 MiB of text; the filesystems past it carry only their count of mount points.
    - **Who fills the table.** Every line that is not FUSE is kept however many FUSE lines come before it, and the user's own FUSE mounts have a budget other users' cannot spend. So a USB disk mounted after any number of FUSE mounts is still read and kept, and other users' FUSE mounts cannot crowd it, or the user's own FUSE mounts, out of the table. What they can do is make each re-read slow, which the rate limit above bounds. Filesystems are sent, at most 1,024, in this order: every kind but `Fuse`, then the user's own FUSE mounts, then other users'. An administrator who raises `mount_max` raises the worst re-read in proportion, and the rate limit holds its share of a core.
    - **Worst case on the wire:** storage objects take at most about 1.5 MiB in a snapshot. That is about 250 KB of block devices and 48 KB of partitions, about 110 KB of filesystems' fixed fields and subtypes, the 1 MiB of text, and 20 KB of I/O totals. File counts take at most about 165 bytes a process. SPEC §2 gives relations' worst case the same way.
    - **Cost, measured unprivileged on the reference desktop:**
      - At start: `/sys/block` 150 µs (4 disks, 7 partitions) and `mountinfo` 79 µs.
      - Each relations scan: the `/proc/partitions` check 3 µs, the mount table's `poll` 0.1 µs, the usage walk 84 µs (17 filesystems, 35 lookups), `/proc/swaps` 1 µs, and the file counts no measurable time; about 0.1 ms in all. Other namespaces' tables add 1.1 ms (9 namespaces) in a scan where one has changed, and a `poll` each otherwise. A user who mounts and unmounts in a namespace of their own every scan forces its table to be read every scan. The worst case is 8 MiB parsed a scan across at most 128 namespaces, the user's own first.
      - The collector's own table, re-read after a change: 79 µs on the measured desktop. The worst a user can force is estimated, not measured: 1,000 FUSE lines near 32 KiB, about 32 MiB, at the measured 5.3 ns a byte, about 180 ms a re-read, more than the relations scan's own 42 to 70 ms. Skipping the FUSE lines past their budget saves the collector's parse, not the kernel's writing of the text, so the estimate keeps the measured rate. Under the rate limit, a FUSE mount made and removed every scan makes the collector re-read its table at most every 18 s: one relations scan in six at the default 3 s pays about 180 ms, about 1% of one core on average.
      - Each tick: `/proc/diskstats` 10 µs.
    - **Reporting:** `--dump` reports each read's time.
11. **Review.** The implementation widens what the collector sends and walks mount points it does not own. It gets a security review against SPEC §2 before it merges, as ADR-200's and ADR-202's do. The review covers:
    - the bounds, the strings' bounds, the order the table is filled in, and the rate limit on re-reading it;
    - the usage walk: a mount slipped onto a component between the table's read and the walk; NFS's revalidation of a root it steps onto, and the rule that steps onto a mount point only when its topmost mount in the table is `Local` or `Memory`, an autofs trigger with a filesystem on top included; the autofs premises in decision 3; the mount-id check at the end;
    - usage withheld under `--conceal`: the ACL check order, the `getxattr` call, and the parser failing closed;
    - the decoding of untrusted text (mount points, sources, subtypes, super options);
    - the reading of other namespaces' tables;
    - the type allowlist;
    - the exposure rule.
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
- A filesystem's panel can list who holds files on it, sandboxed applications included.
- No path, inode or label of any file travels. Nothing this record adds can stall a scan on a network or FUSE filesystem; the descriptor scan's existing `statx` still can on NFS, CIFS or 9p (GH #60).
- Everything new costs about 0.1 ms a scan and 10 µs a tick on the reference desktop, and about 1 ms more in a scan where another namespace's mount table changed.

### Negative

- A count says where a process has files open, not whether it uses them; a process holding a log open and idle reads the same as one writing to it.
- Memfds, and files on filesystems mounted only in another namespace, show only as `elsewhere`. On the measured desktop, about 1,700 of 4,956 regular files did so, most of them memfds.
- Overlays, network and FUSE filesystems show no usage of their own.
- A privileged run walks directories it does not own each scan, and reads other namespaces' mount tables.
- A user who changes the mount table every scan, by making and removing a FUSE mount, makes the collector's re-reads cost up to about 180 ms each (estimated) and spaces them up to about 18 s apart; a USB disk mounted meanwhile appears, and files on it are placed, only at the next re-read.
- A device-mapper rename that leaves `/proc/partitions` unchanged shows at the next change or restart.
- An overlay's `upperdir` or a swap file's path reached through a symbolic link can place it on the wrong filesystem, since placement is by text.
- Mount points naming users and removable volumes reach the viewer, any process of the user on an unprivileged socket, and captures.
- A privileged run sends which other users' processes hold files on each filesystem, unless `--conceal` is given.

### Neutral

- ADR-200 changes:
  - Decision 1 keeps a count of regular files per filesystem, as well as sockets and FIFOs, from the same `statx` with `STATX_MNT_ID` added.
  - Decision 10, as ADR-202 amended it, says "No path or inode travels". It becomes: no path of a file and no inode travels; mount points and network sources do.
- ADR-201 (proposed): its `statx` of each link with a path exists to learn whether it is a named FIFO, and now also counts regular files.
- SPEC §2 changes:
  - *Exposure:* "No path, inode … travels" gains the same exception for mount points and network sources.
  - *Bounded by design:* it gains decision 10's bounds and worst case.
- SPEC §3.3: the `Hello` version moves to 9 (decision 8), and Snapshot and Delta gain the storage objects and file counts.
- ADR-305 §10 follows when this is accepted: the file link is backed by the descriptor's mount id, not `st_dev`; a block device's model class is its kind from the kernel name; holder stacks come from `slaves`; and a FUSE filesystem's hairline to its daemon is inferred.
- SPEC §3 gains storage objects and per-process file counts, and SPEC §3.2's relations tier carries the counts.

## Alternatives Considered

- **File links by `st_dev`** (ADR-305 §10 as written). No new field, but on btrfs `st_dev` names the subvolume: 4,247 of 4,956 open files matched no mount's device on the measured desktop.
- **The mount id from each descriptor's `fdinfo`.** The same answer, at one more read per regular file (about 7 µs each, ADR-202's figure, so about 35 ms for 4,956), where `statx` returns it free.
- **File counts for the selected process only, on request** (ADR-305 §10's wording). Saves 1 to 4 KB a snapshot. It adds a request, a descriptor read per selection, and a wait for the first counts, and a filesystem's panel could not list its holders.
- **Each open file for the selected process, by path.** Answers "which files", but needs an exposure decision for another user's paths and a focus-tier request; left out of scope.
- **Per-process I/O from `/proc/PID/io` each tick.** The nearest cheap read to reading and writing as it happens, but it is per process, not per filesystem, and costs a read per process per tick. It waits for the access probe's answer.
- **Usage through one `openat2` of the whole mount point** (this record's first draft), skipping mount points under a network, FUSE or autofs mount in the table. The table is read before the walk, so a FUSE mount any user slips onto a component in between is looked up inside, and a stopped daemon stalls the scan.
- **The walk's mount ids by `statx(AT_STATX_DONT_SYNC)`.** 39 µs a pass against 84 µs by `fdinfo`, but `statx` calls into the directory's filesystem before the walk knows which filesystem that is; `fdinfo` never does.
- **Usage of overlays.** It repeats the upper filesystem's figures once per overlay (eight times on the measured desktop), and is the only reason to walk into `/var/lib/docker`.
- **Every mount namespace's table, each scan.** Simpler to reason about, but it reads tables no open file needs; the lazy read costs only where a file was opened through another namespace.
- **Counting files opened through other namespaces as elsewhere** (this record's first draft). No new read, but a flatpak's files under `/home` (433 on the measured desktop) went uncounted on a filesystem the collector sends.
- **Under `--conceal`, testing reach by the kernel**, with a helper thread that drops to the user's credentials. Exact, ACLs and LSMs included, but it needs a second credential set, which ADR-401 declined for the same reason; the kernel's ACL check order, applied to the xattr's short binary form, costs a `statx` and a `getxattr` per directory.
- **`statfs` of every filesystem on a thread with a timeout.** Gives network and FUSE usage, but a hung server parks a thread per mount and the figure arrives late or never.
- **Withholding mount points that name a user or a volume.** Hides nothing a local user cannot read in `/proc/self/mountinfo`, and loses the label ADR-305 draws.
- **Block-device changes by udev events on a netlink socket.** Immediate, but a socket and a parser for what a 3 µs check each scan catches.
- **Resolving mount sources and `upperdir` by `stat`.** Exact through `/dev/disk/by-uuid` and symbolic links, but a path walk per mount, through directories other users may own; the kernel prints canonical device names in mountinfo, so text covers the common case.
- **Disk activity per scan rather than per tick.** Cheaper by a few µs, but a disk's glow would move every three seconds while the towers move every second.

## Revisions

- **2026-10-15, before acceptance, after the code and security reviews of PR #111.**
  - The walk may pass through devtmpfs, so `/dev/shm` is measured; devtmpfs itself is never measured or sent. The set the walk passes through is now distinct from the set it measures and sends. (Decision 3.)
  - The walk never runs while a change to the mount table is pending, and polls the held `mountinfo` before each lookup and before `fstatfs`, giving up on any change: mount ids are reused, so a stale table could name a mount slipped in since. (Decision 3.)
  - Usage is measured on a thread of its own with a 100 ms deadline a scan; a filesystem whose walk overruns is stuck, sent with no usage and not walked again until its mounts change; filesystems on loop or network block devices are not measured. `fstatfs` can wait on I/O a user serves. This is not the alternative of `statfs` on a thread for network and FUSE filesystems, which stay unmeasured. (Decision 3.)
  - The version is 9, after main reached 8 with firmware, the cores and the sky's endpoints. (Decision 8.)

- **2026-10-15, before acceptance, after the review of PR #104.**
  - Usage is now taken by a walk one component at a time, with each directory's mount read from `fdinfo` before the next lookup. The single `openat2` could be stalled by a FUSE mount slipped onto a component after the table was read. (Decision 3; Alternatives.)
  - A privileged run's usage of mounts the user cannot reach is named, and withheld under `--conceal`. (Decisions 3 and 9.)
  - Overlays are no longer measured. (Decision 3.)
  - Files opened through another mount namespace are placed through that namespace's mount table, read lazily as ADR-200 reads network namespaces. (Decision 6, measured.)
  - The exposure default is argued from ADR-400. (Decision 9.)
  - A skipped or abandoned `statx` counts as elsewhere, so GH #60's fix does not reopen this record. (Decision 6.)
  - Neutral lists the changes to ADR-200 decision 10, ADR-201, and SPEC §2 and §3.3.
  - Re-review, the same day: the walk skips network mount points the table names, since NFS revalidates a root it lands on. The `--conceal` check evaluates the access ACL in the kernel's order, through `getxattr` on `/proc/self/fd/N`, with only `ENODATA` meaning no ACL. `mountinfo` is parsed as it streams, keeping every line that is not FUSE, so the stated fill order holds. The autofs premises and the per-namespace worst case are stated.
  - Third check, the same day: the walk judges a mount point by the topmost mount the table has there, so a mounted `x-systemd.automount` `/efi` or `/boot`, stacked on its autofs trigger, is measured; it had been refused with the trigger. The `--conceal` ACL check states that other decides only when no group-class entry matches, and fails closed on an ACL lacking the owner, owning-group or other entry. The 16 MiB read bound did not count mountinfo's escaping or a user's `fsname=`, so 1,000 FUSE mounts could pass it: the table is now read to its end, lines that are not FUSE are kept without a cap, the user's own FUSE mounts have a budget of their own, and re-reads are limited by their own cost, with the worst case estimated. (Decisions 2, 3 and 10; Negative.)
  - Fourth check, the same day: `poll` on mountinfo clears the change it reports, so a change reported during the rate limit's wait could be lost. The report now latches a pending flag, cleared only by a re-read, for the collector's table and other namespaces' tables alike; the wait is capped at 30 s; the Summary says the table is read again no more often than its cost allows. The `EIO` attribution is corrected: `posix_acl_valid` rejects an ACL lacking the owner or owning-group entry, and `EIO` comes only from a missing other entry or an unknown tag. (Summary; decisions 2, 3, 6 and 10.)
  - Strings and their decoding are bounded, the order the table fills in is stated, and a worst case of about 1.5 MiB is given. (Decisions 2 and 10.)
  - ZFS sources, overlay maps against open files, and the two type allowlists are named.

