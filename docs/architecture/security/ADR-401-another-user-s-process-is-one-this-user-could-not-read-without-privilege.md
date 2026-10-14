---
contract: adr/v1
kind: decision
verb: change
capability: exposure
amends: ADR-400#Decision
basis:
  - evidence: "Issue #27, from the security review of PR #24: the conceal rule compared only real and effective uids, so setgid programs, file-capability programs, setuid programs that fully dropped back, and PR_SET_DUMPABLE=0 agents (ssh-agent, gpg-agent) went out with absolute addresses"
  - evidence: "A live test on Linux 7.2: a non-dumpable process's /proc/PID/status reports owner root while its /proc/PID directory keeps the effective uid, as task_dump_owner exempts world-readable per-process directories"
  - upstream: "ptrace(2), ptrace access mode checking: reading another process's maps needs matching real, effective and saved uids and gids and a dumpable target, unless the reader holds CAP_SYS_PTRACE"
  - precedent: ADR-400
observable:
  - 'run: cargo test -p procscape-collector -- wholly kernel_shields non_dumpable_process'
  - 'see: in a privileged run with --conceal, the operator''s own ssh-agent or gpg-agent shows a concealed map in --dump'
agent:
  name: claude-code
  model: claude-opus-5-5
status: proposed
date: 2026-10-14
deciders:
  - aaronsb
related: []
---

# ADR-401: Another user's process is one this user could not read without privilege

## Summary

- **Decided:** Under `--conceal`, a process counts as the collector's user's own only when the kernel would let that user read its map without privilege: all four uids are the user's, all four gids are the user's group, and the process is dumpable. Every other process's map is concealed, the user's own non-dumpable agents and setgid programs included.
- **Trades away:** The operator's own shielded processes (ssh-agent, gpg-agent, a setgid mail or game binary) show concealed towers under `--conceal`, with slots that shift as their maps change (#31).
- **One-way?** No. A rule inside the collector, with nothing stored; reversible in one session.
- **Probes:** *Confident (shielded):* you wanted `--conceal` to keep from same-user clients the layouts they could not read themselves; does that cover the processes the kernel already keeps from them, such as ssh-agent? *Not confident (own agents):* is it fine that your own agents' towers lose their real addresses under `--conceal`?
- **Inversion:** Between judging ownership by who a process says it runs as (its uids) and by what the kernel would let the user read. The answer takes the kernel's view, since the secret is whatever the kernel withholds.

## Context

`--conceal` exists to keep other users' address layouts from any process of the operator's user that reaches the collector's socket (ADR-400). The collector reads maps past the kernel's access checks, so the conceal rule must reproduce those checks or it hands out what the kernel withholds. The first rule compared only the real and effective uid, while the kernel also checks saved uids, all three gids, and whether the process is dumpable.

## Decision

1. Under `--conceal`, a process is the collector's user's own only when its real, effective, saved and filesystem uids all equal the collector's uid, its four gids all equal the collector's gid, and it is dumpable. Every other process is another user's, and its map is concealed as ADR-400 describes. This replaces the "real or effective user differs" test in ADR-400's decision 2.
2. Dumpability is read as the owner of the process's `/proc/PID/status` file, which the kernel reports as root while the process is not dumpable. The `/proc/PID` directory cannot serve, since it always shows the effective uid. A process stays non-dumpable after a setuid, setgid or file-capability exec, or `PR_SET_DUMPABLE`, until its next exec, so a program that drops back to the user's ids stays concealed.
3. The identity (ids and owner) is read before and after the map. If the two reads differ, or either fails, the map is treated as another user's, as ADR-400 already does for uids.

## Consequences

### Positive

- Under `--conceal`, no map goes out absolute that the user's own processes could not read from `/proc` themselves.
- One `fstat` on a file already opened covers file capabilities, setuid and setgid execs and `prctl`, with no list of program kinds to keep current.

### Negative

- The operator's own shielded processes show concealed towers under `--conceal`.
- A process that changes group with `newgrp` or `sg` counts as another user's, as the kernel treats it.

### Neutral

- Without `--conceal` nothing changes: every map is sent absolute.
- The protocol's `uid` and `euid` fields keep their meaning; the extra ids are read and judged inside the collector only.

## Alternatives Considered

- **The owner of `/proc/PID`, as issue #27 proposed.** Rejected: the kernel exempts that directory from the non-dumpable rule, so it misses every non-dumpable process. A live test showed it.
- **Real and effective uid only (ADR-400 as written).** Rejected: it sends setgid, file-capability and non-dumpable processes absolute.
- **Ask the kernel directly, by dropping the collector's capabilities in a helper thread and opening the map as the user.** Matches the kernel exactly, LSMs included, but needs a second credential set per thread and a second open per process; the ids and the owner reproduce the check that matters at one `fstat`.
