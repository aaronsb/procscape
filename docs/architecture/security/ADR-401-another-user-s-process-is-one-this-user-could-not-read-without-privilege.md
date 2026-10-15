---
contract: adr/v1
kind: decision
verb: change
capability: exposure
amends: ADR-400#Decision
basis:
  - evidence: "Issue #27, from the security review of PR #24: the conceal rule compared only real and effective uids, so setgid programs, file-capability programs, setuid programs that fully dropped back, and PR_SET_DUMPABLE=0 agents (ssh-agent, gpg-agent) went out with absolute addresses"
  - evidence: "A live test on Linux 7.2: a non-dumpable process's /proc/PID/status reports owner root while its /proc/PID directory keeps the effective uid, as task_dump_owner exempts world-readable per-process directories"
  - upstream: "ptrace(2), ptrace access mode checking: reading another process's maps needs matching real, effective and saved uids and gids and a dumpable target, unless the reader holds CAP_SYS_PTRACE; the commoncap check then also requires the target's permitted capabilities to be within the reader's, and the reader to be in the target's user namespace or capable over it"
  - evidence: "Security and code reviews of PR #44: systemd --user on the operator's host holds CAP_WAKE_ALARM in CapPrm, is dumpable with every id the operator's, and its maps are unreadable to the operator; the ids-and-owner rule judged it the operator's own"
  - precedent: ADR-400
observable:
  - 'run: cargo test -p procscape-collector -- wholly kernel_shields non_dumpable_process kernel_keeps'
  - 'see: in a privileged run with --conceal, the operator''s own ssh-agent or gpg-agent shows a concealed map in --dump'
agent:
  name: claude-code
  model: claude-opus-5-5
considered:
  - operator: aaronsb
    said: "1. Conceal should be a simplified non revealing view so yes non conceal shows everything 2. That's fine. I believe conceal won't be my default mode"
    via: session reply to ADR-401's two probes
    covers: [shielded, own agents]
status: accepted
date: 2026-10-14
deciders:
  - aaronsb
related: []
---

# ADR-401: Another user's process is one this user could not read without privilege

## Summary

- **Decided:** Under `--conceal`, a process counts as the collector's user's own only when the kernel would let that user read its map without privilege: all four uids are the user's, all four gids are the user's group, it holds no permitted capabilities, it is dumpable, and it shares the collector's user namespace. Every other process's map is concealed, the user's own non-dumpable agents, setgid programs, capability-holding services and sandboxes included.
- **Trades away:** The operator's own shielded processes (ssh-agent, gpg-agent, a setgid binary, the user's service manager with its capabilities) and processes in user namespaces the operator created (browser sandboxes, Flatpak) show concealed towers under `--conceal`, with slots that shift as their maps change (#31).
- **One-way?** No. A rule inside the collector, with nothing stored; reversible in one session.
- **Probes:** *Confident (shielded):* you wanted `--conceal` to keep from same-user clients the layouts they could not read themselves; does that cover the processes the kernel already keeps from them, such as ssh-agent? *Not confident (own agents):* is it fine that your own agents' towers lose their real addresses under `--conceal`?
- **Inversion:** Between judging ownership by who a process says it runs as (its uids) and by what the kernel would let the user read. The answer takes the kernel's view, since the secret is whatever the kernel withholds.

## Context

`--conceal` exists to keep other users' address layouts from any process of the operator's user that reaches the collector's socket (ADR-400). The collector reads maps past the kernel's access checks, so the conceal rule must reproduce those checks or it hands out what the kernel withholds. The first rule compared only the real and effective uid, while the kernel also checks saved uids, all three gids, and whether the process is dumpable.

## Decision

1. Under `--conceal`, a process is the collector's user's own only when its real, effective, saved and filesystem uids all equal the collector's uid, its four gids all equal the collector's gid, its permitted capabilities are empty, it is dumpable, and its user namespace is the collector's. Every other process is another user's, and its map is concealed as ADR-400 describes. This replaces the "real or effective user differs" test in ADR-400's decision 2. The filesystem ids are checked although the kernel does not check them; the stricter rule costs nothing a user runs.
2. The baseline is the collector's own uid and gid, standing for every client of its socket: clients are the operator's processes, which hold no capabilities. A client running under another group (after `newgrp`) is treated as the collector's group.
3. Dumpability is read as the owner of the process's `/proc/PID/status` file, which the kernel reports as root of the process's user namespace while it is not dumpable. The `/proc/PID` directory cannot serve, since it always shows the effective uid. A setuid, setgid or file-capability exec, or a change of credentials, makes a process non-dumpable until its next exec or `PR_SET_DUMPABLE`, so a program that drops back to the user's ids stays concealed.
4. The user namespace is compared by the inode of `/proc/PID/ns/user`. A namespace that cannot be read counts as different. A namespace the operator created is readable to the operator, but it is treated as another user's all the same: telling it from one root created needs the namespace's owner, which can follow later.
5. The identity (ids, capabilities, owner, namespace) is read before and after the map, and so are the addresses an exec replaces (the stack's and heap's starts, the argument area's bounds and the environment's start). If any differ, or a read fails, the map is treated as another user's: an exec that changed identity and changed it back between the reads still shows.

## Consequences

### Positive

- Under `--conceal`, no map goes out absolute that the user's own processes could not read from `/proc` themselves, short of a Linux security module confining the client.
- The rule reads what the kernel itself checks (ids, capabilities, dumpability, namespace), with no list of program kinds to keep current. A test compares it with the running kernel's answer for every process on the machine, standing in for the collector's privilege where the namespace is unreadable.

### Negative

- The operator's own shielded processes, and processes in namespaces the operator created, show concealed towers under `--conceal`.
- A confined client (an AppArmor or SELinux profile, a snap reaching the socket) can still receive maps its confinement would deny it.
- A process that changes group with `newgrp` or `sg` counts as another user's, as the kernel treats it.

### Neutral

- Without `--conceal` nothing changes: every map is sent absolute.
- The protocol's `uid` and `euid` fields keep their meaning; the extra ids are read and judged inside the collector only.

## Alternatives Considered

- **The owner of `/proc/PID`, as issue #27 proposed.** Rejected: the kernel exempts that directory from the non-dumpable rule, so it misses every non-dumpable process. A live test showed it.
- **Ids and dumpability only (this record's first version).** Rejected: a process holding capabilities with the user's ids stays dumpable when it was started with ambient capabilities, as a service manager or a `setpriv` launch is, and went out absolute.
- **Accept user namespaces the operator owns (`NS_GET_OWNER_UID`, walking parents).** Matches the kernel for sandboxes. Deferred: it needs ioctls on namespace files and a parent walk, and concealing sandboxes fails safe meanwhile.
- **Real and effective uid only (ADR-400 as written).** Rejected: it sends setgid, file-capability and non-dumpable processes absolute.
- **Ask the kernel directly, by dropping the collector's capabilities in a helper thread and opening the map as the user.** Matches the kernel exactly, LSMs included, but needs a second credential set per thread and a second open per process; the ids and the owner reproduce the check that matters at one `fstat`.
