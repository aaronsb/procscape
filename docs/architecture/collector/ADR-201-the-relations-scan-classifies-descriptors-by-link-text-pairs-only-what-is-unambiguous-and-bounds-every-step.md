---
contract: adr/v1
kind: decision
verb: change
capability: collection
amends:
  - ADR-200#Decision
basis:
  - precedent: ADR-200
  - precedent: ADR-401
  - evidence: "Code review and security review of PR #57 (https://github.com/aaronsb/procscape/pull/57), run in the session that built it: other users' processes could make pairing quadratic (one connection tuple shared by thousands of SO_REUSEADDR sockets, a FIFO opened read-write by thousands of processes), grow the relations a snapshot carries without limit (a fork chain of shared memfds), keep descriptors stored without limit, and move unpaired counts and star centres under --conceal; recvfrom without MSG_TRUNC could not see a datagram longer than its buffer, and a negative NLMSG_DONE status was taken as a whole dump. The findings were fixed in commits 3d9aefe, a83f986 and 864c33f on the PR's branch"
  - evidence: "Security re-review of PR #57, after those fixes: caps and budgets applied in process-id order and by object count let other users' processes crowd the user's own relations and descriptors out of the relation caps, the in-flight ceiling, the descriptor budget, the stored cap and the table budget, and a pass that spent its operation budget froze the user's own relations along with everyone else's"
  - evidence: "Live check on the reference desktop during the review of PR #57: stat through /proc/PID/fd/N of descriptors open on an sftp FUSE mount took up to 4.9 s per descriptor"
  - evidence: "Measurements of the built scan, unprivileged, and of hostile shapes run through the pairing tests; figures under Measurement below"
  - upstream: "statx(2): AT_STATX_DONT_SYNC takes whatever the system has cached if possible, so on a network filesystem the call may not involve a round trip to the server"
  - upstream: "proc_pid_fd(5): a socket's or pipe's link reads type:[inode]; a file's link is its path"
observable:
  - 'run: cargo test -p procscape-collector linear_time -- --nocapture'
  - 'see: procscape-collector --dump prints "left out by the caps N", with "(total cap reached)" once the cap on relations in all is reached; the time line marks the pairing figure as cut when the operation budget ran out (pair_cut); and the unix dump line reads "tables: N namespaces (M cut, K unread)", M counting the namespaces whose tables were cut, whose processes carry tables_cut in their ends'
agent:
  name: claude
  model: claude-opus-5-5
considered:
  - operator: advisor
    said: "Yes, provisional: your own processes first under every cap, as long as each left-out link stays counted on its ends and #61's privileged run sets the per-process cap so the system bus is not cut at normal scale."
    via: skeptic subagent (claude-opus-5-5) as advisor during the operator's overnight /goal run, 2026-10-15, judging quotes in ADR-200, ADR-400 and ADR-401
    covers: [own-first]
  - operator: advisor
    said: "Yes, acceptable: under --conceal, pair only among my own processes, and let a link into a namespace only other users are in count as off-host; its tooltip should say 'off host, or a namespace not read'."
    via: skeptic subagent (claude-opus-5-5) as advisor during the operator's overnight /goal run, 2026-10-15, judging quotes in ADR-200, ADR-400 and ADR-401
    covers: [conceal]
status: proposed
date: 2026-10-15
deciders:
  - aaronsb
related:
  - ADR-400
---

# ADR-201: The relations scan classifies descriptors by link text, pairs only what is unambiguous, and bounds every step

## Summary

- **Decided:** A descriptor is classified from its link's text; only a link with a path is followed, with `statx(AT_STATX_DONT_SYNC)`, to learn whether it is a named FIFO. Shared memory leaves out anonymous inodes. A connection tuple or bound endpoint that more than four sockets share answers as one socket when the same processes hold them all, and otherwise pairs with nothing and counts as a terminal. Every step of a scan has a stated bound, each omission is counted in the ends of the processes it touches, and under every bound the user's own processes come first, so another user's input never displaces the user's own relations or descriptors. Under `--conceal`, other users' descriptors are not read and pairing runs over the user's own processes only. Namespace tables are read through one `/proc/PID` directory whose namespace is checked before and after. These amend ADR-200's Decision; its other parts stand.
- **Trades away:** A crowded tuple's real connections, such as an endpoint five or more `SO_REUSEPORT` sockets of different processes share, show as unpaired terminals instead of buses. Under pressure, links among other users' processes, system daemons included, are left out before any of the user's own. When a pass runs out of operations, other users' relations stay as the last complete scan left them for another interval. Under `--conceal`, a connection into a namespace that only other users' processes are in counts as off-host. NFS, CIFS and uncached 9p mounts can still block `statx` on a path.
- **One-way?** No. Reversible in one session while protocol 3 is unreleased. `Ends.relations_left`, `Ends.tables_cut` and `Ends.unpaired_stale` are wire fields, so removing them later takes a protocol bump, and becomes expensive once captures holding relations are kept.
- **Probes:** *Not confident (own-first):* you wanted to watch the live system, privileged processes included; when the collector must leave something out, it now drops links among other users' processes, such as a busy system daemon's, before any of yours. Is yours-first the right order? *Not confident (conceal):* under `--conceal` the collector now pairs only among your own processes, so a link from your program into a sandbox or container that only another user runs shows as off-host, as if it went to another machine. Is that acceptable in the concealed view?
- **Inversion:** Between pairing everything the kernel shows at whatever cost a hostile process sets, and a scan whose cost the collector fixes, with what it leaves out counted. The answer takes the fixed cost, spends it on the user's own processes first, and puts every omission in a count the viewer can draw.

## Context

ADR-200 fixed what relations are, how each kind pairs and what travels, and bounded the reads. Building it and reviewing the result showed that other users' processes set the collector's cost in places the read limits did not reach: the filesystems behind their descriptors, the sockets they share, the objects they map, and the size of what a snapshot carries. Once those were bounded, the bounds themselves became something another user could fill, pushing the user's own relations and descriptors out.

## Decision

1. **Descriptors are classified from their link text** (amends decision 1). Each `/proc/PID/fd/N` link is read with `readlinkat` on the directory the scan opened. `socket:[N]` and `pipe:[N]` count only when they are the whole text and `N` is all digits. The kernel gives every file with a path an absolute one, starting with `/`, so a file named `socket:[1]` reads as `/its/dir/socket:[1]` and cannot pass for a socket. Any link with a path may be a named FIFO, so every such link is followed, by `statx` with `AT_STATX_DONT_SYNC` for type and inode, which lets a FUSE or network filesystem answer from the inode the kernel holds instead of being waited on. Sockets and anonymous pipes cost no call into any filesystem. Narrowing which paths are followed, by filesystem type, belongs with the watchdog in #60.
2. **Shared memory leaves out anonymous inodes** (amends decision 3, *Shared*). A mapping whose path starts with `anon_inode:` is not shared memory: the kernel uses one anonymous inode for unrelated objects, so a KVM vcpu, a `perf_event` buffer or a BPF map would pair processes that share nothing.
3. **Pairing takes only what is unambiguous** (amends decisions 3 and 4).
   - An object that only one process holds, both ends included, forms no relation and does not count as unpaired.
   - A cross-namespace candidate needs both its tuple and the reverse tuple to occur exactly once across every namespace read, so the answer finds this socket and no other. A pair found from both ends counts once: pairs are deduplicated by the unordered pair of socket inodes.
   - A connected UDP socket pairs with a local bound server only when its remote address is loopback or a local address of its own namespace. The server is looked up bound to that address, then to its family's wildcard on that port, then to `::`.
   - A connection tuple, or a bound UDP endpoint, that more than four sockets share answers as its first socket when every one of them has the same holders, as a server's `SO_REUSEPORT` threads do, however many: the answer is one process's either way, and taking one socket costs nothing quadratic. Shared by sockets of different holders, it is ambiguous: it pairs with nothing, and its sockets count as unpaired, or as off-host when the remote address is not on this host. Up to four sockets pair one by one; past that, which socket of which process answers which cannot be told from the tables, and pairing each with each costs work quadratic in sockets any user can create.
   - A client's relation keys are united over every socket that answers it before they are counted, so a resolver with four `SO_REUSEPORT` threads answering one client makes one relation of count 1.
4. **Every step of a scan is bounded** (amends decisions 6 and 8). The values, and how each was chosen:

   | Bound | Value | How chosen, and what happens past it |
   |---|---|---|
   | Sockets per tuple or bound endpoint | 4 | Decision 3. |
   | Pairing operations per scan | 2²² | About 46 ns per operation measured, so about 0.2 s at worst; 30 times the privileged figure expected from three times the unprivileged one. A pass that spends them is marked cut (`pair_cut`) and handled as decision 5 says. |
   | Relations per process and kind | 320 | Four times the busiest process measured unprivileged (80 pipe relations). Relations standing for the most objects are kept; each left out is counted in `Ends.relations_left` at both its ends. |
   | Relations per scan | 32,768 | About four times SPEC §16's 6,816 relations at the reference scale; at 38 bytes each, at most 1.2 MiB. Excess counted as for the cap per process. |
   | Relations made before the caps trim them | 131,072 | Four times the relations per scan, so the table the caps sort stays a fixed multiple of what may travel. Each relation not made is counted in `relations_left` at both ends. |
   | Listening ports per scan | 16,384 | 64 KiB at four bytes each. The rest are counted in `Ends.ports_left`. |
   | Descriptors read per scan | 262,144 | ADR-200 decision 6. |
   | Sockets and pipe ends stored across processes between scans | 262,144 | Equal to the descriptors one scan may read, so pairing never reads more than a scan could. Other users' sets are dropped first, then the oldest, and their processes marked not yet read. |
   | Table bytes per scan | 32 MiB | Twice one table's limit; about 130 times the 242 KB measured privileged for 18 namespaces. |
   | Namespaces per scan | 128 | About seven times the 18 measured privileged, at about 2 ms each. |
   | Bytes per table | 16 MiB | As for a `maps` file. A longer table is parsed up to the limit, cut at its last newline, and its namespace marked cut; the processes with a socket placed there carry `Ends.tables_cut`. |
   | One encoded relation | ≤ 38 bytes | Two identities at their widest, a kind, a count and a flag; a test encodes the widest values. |
   | One process's encoded ends | ≤ 360 bytes | With its identity and 64 ports; tested likewise. |

   The cap of 320 is provisional until a privileged run, where the system's `dbus-broker` is expected to hold the most relations of one kind, measures the busiest process (#61).
5. **Another user's input never displaces the user's own** (amends decision 6). "Own" is ADR-401's test.
   - Relations rank in three groups under each cap, per process and kind, per scan, and at the in-flight ceiling: first those between two own processes, then those between an own process and another user's, then those between other users' processes. Within a group, the relations standing for the most objects come first, then those already sent, so a tie at a cap keeps the same relations scan after scan instead of ending one and adding another, then by key. At the in-flight ceiling a relation between two own processes is always made, and any other new relation displaces the most recently made one of a worse group, or is not made; each relation left out is counted once at both its ends.
   - Own processes are read first under the descriptor budget and stored first under the stored cap; other users' sets are the first dropped. Listening ports go to own processes first.
   - The table budget and the namespace cap read the collector's own namespace first, then the namespaces of own processes, each of which may read what is left of the budget. Every other namespace may then read an equal share of what is left among the others still to read, recomputed as each is read so a share one leaves unused passes on, so no one namespace takes the rest.
   - A pass that runs out of operations is followed by a pass over own processes alone, with `--conceal`'s visibility (decision 6). Its relations, all between two own processes, are sent fresh, and so are the own processes' ends except their unpaired counts, which depend on other users' holdings that pass cannot see. Every other relation, one with an own end and a foreign end included, stays as the last complete scan left it, and other users' ends stay as they were; the fresh and the kept relations share no key, and the merged set is held to the same caps and ranking as a complete pass, so a snapshot's relations stay within their bound. An own process the last complete scan counted keeps that scan's unpaired counts and carries `Ends.unpaired_stale`; one that scan never counted, started since, takes the own-only pass's counts, which may count a peer held by another user's process as unpaired. `pair_cut` is reported, with `own_fallback` for the second pass; should that pass run out too (`fallback_cut`), everything stays as the last complete scan left it. Whatever the outcome, a process started on a scan tick, one that became the user's own on it, and one whose stored descriptors were dropped are sent with ends saying their descriptors are not yet read when the scan does not produce fresh ends for them. Those ends keep what they count, so a relation the merge leaves out is still counted at both its ends, and a delta carries each process's ends once, sorted. Exits still end their relations in the same delta.
6. **Under `--conceal`, pairing sees only the user's own processes** (amends decision 10). Other users' descriptors are not read, their shared mappings are removed before pairing, and only the network namespaces of own processes are read. How many hidden processes hold an object, or which of them started first, then moves no count and no star's centre, and the result is what an unprivileged collector finds among the user's own processes. Another user's process carries no ends.
   - A process that becomes the user's own between scans is sent with ends saying its descriptors are not yet read, until the next scan reads them.
   - Stored descriptors are dropped, and the process waits for the next scan, when its ownership, its identity or its exec fields change and the tick did not read them afresh: they were read for another program or another user.
7. **A namespace's tables are read through one `/proc/PID` directory** (amends decision 2). The scan opens the directory once, checks its `ns/net` inode against the namespace before and after, and opens each table relative to it with `openat`. A pid that exits fails to open, and a reused pid is a new directory whose namespace fails the check, so tables from two namespaces never merge under one key.
8. **What cannot be placed is counted, never guessed** (amends decisions 2 and 9). A socket of a process whose namespace's tables were not read, because every read failed or the namespace was past the cap, counts as unplaced. A socket inode above `u32::MAX` is refused and counted in `--dump`: the unix dump carries 32-bit inodes, so such a socket could alias a dumped one. `sock_diag` replies are received with `MSG_TRUNC`, so a datagram longer than the buffer is an error, and a negative status in `NLMSG_DONE` fails the dump.

## Measurement

Unprivileged, on the reference desktop with about 970 processes: 41 ms of reader time per scan, of which descriptors 27.8 ms, the unix dump 0.6 ms, tables 10.5 ms, and pairing 2.1 ms for 43,462 operations; 1,421 relations, 30 KB on the wire.

Hostile shapes cost operations linear in their size (`cargo test -p procscape-collector linear_time -- --nocapture`): a connected UDP tuple and its reverse each shared by K `SO_REUSEADDR` sockets, for K of 1,000, 2,000 and 4,000, cost 8,001, 16,001 and 32,001 operations and pair nothing; one FIFO opened read-write by 2,000, 4,000 and 8,000 processes costs 11,999, 23,999 and 47,999.

## Consequences

### Positive

- A scan's cost and the size of what it sends have ceilings no other user's processes can raise, and the user's own view survives whatever those processes hold.
- The viewer can tell a short count from a complete one, process by process.

### Negative

- An NFS mount with weak revalidation, a CIFS mount or an uncached 9p mount can still block `statx` on a path. A per-tick watchdog is #60.
- An address five or more `SO_REUSEPORT` sockets of different processes share, and its clients, show unpaired terminals in place of buses.
- A process past 320 relations of a kind loses buses to those standing for more objects, until #61 settles the cap.
- A cut pass costs a second, smaller pass in the same tick.
- Under `--conceal`, a connection into a namespace only other users' processes are in counts as off-host, privileged or not.

### Neutral

- SPEC §2, §3, §3.2 and §3.3 describe these rules and bounds on the same branch; the own-first ordering joins them with its code.
- `Ends` gains `relations_left`, `tables_cut` and `unpaired_stale` within protocol 3, which has not shipped, so the protocol version stays 3.
- ADR-200's privileged measurement still describes the privileged cost; the figures above are unprivileged.

## Alternatives Considered

- **`stat` through every link, as ADR-200 decided.** Reads type and identity from the kernel for every descriptor, but waits on each file's filesystem: 4.9 s per descriptor on an sftp mount, and indefinitely on a hung one. ADR-200 rejected classifying by link text because it parsed text and missed named FIFOs; the kernel's names cannot be forged by a path, and following every path keeps named FIFOs.
- **Pair a crowded tuple anyway, all with all or as a star.** Keeps a bus for a crowd spread over several processes, but the tables cannot say which socket answers which, so every bus is a guess, and all with all costs work quadratic in sockets any user can create. A crowd one set of processes holds does pair, as one socket.
- **Apply the caps and budgets in process-id order and by object count alone**, as first built. Simplest, and treats every process alike, but another user who holds many objects or low pids decides which of the user's own relations and descriptors are left out.
- **Pair over every process under `--conceal` and withhold afterwards**, ADR-200's rule. Pairs links into namespaces only other users are in, but hidden holders move unpaired counts and star centres, which tells the user about processes they could not read.
- **An `FdState::Withheld` for other users' processes under `--conceal`.** Would tell the viewer why a process has no terminals, but adds an ends entry to every snapshot for each of another user's processes and contradicts the rule that another user's process carries no ends; declined.
- **A watchdog that abandons a `statx` running past a deadline in each tick.** Covers the filesystems `AT_STATX_DONT_SYNC` does not, at the cost of a thread per blocked call; deferred to #60.
