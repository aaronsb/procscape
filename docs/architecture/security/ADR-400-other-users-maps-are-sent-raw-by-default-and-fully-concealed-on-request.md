---
contract: adr/v1
kind: decision
verb: change
capability: exposure
basis:
  - operator: aaronsb
    level: directed
    said: "Uniform gaps (Recommended)"
    via: session question on issue #26, choosing among uniform gaps, groups split at 1 GiB, and groups split with [vsyscall] dropped
  - operator: aaronsb
    level: directed
    said: "1. to be honest, I'd rather have clarity of other address layouts if whoever is using the tool has root rights already."
    via: session reply to the ADR-400 probes, then choosing 'Raw by default' over 'Conceal, flag for raw (Recommended)' after being told that any process of the user can read the socket
  - evidence: "Issue #26: the security review of PR #24 recovered every absolute address of a rebased map from the fixed [vsyscall] region with a scratch probe"
  - evidence: "SPEC §7: towers do not draw address gaps; SPEC §15: the memory panel compresses them"
  - evidence: "Security review of PR #29, probing the operator's own processes: keeping every zero gap chained aligned regions (2 MiB-aligned libraries, 64 MiB-aligned glibc arenas) to their neighbours, recovering ld.so's base mod 2 MiB in 163 of 260 maps; keeping only file-piece adjacency left no such chain (0 of 260)"
observable:
  - 'run: cargo test -p procscape-collector conceal'
  - 'see: in a privileged run, procscape-collector --conceal --dump --pid <another user''s pid> shows one page at every boundary except consecutive pieces of one file mapping'
agent:
  name: claude-code
  model: claude-opus-5-5
considered:
  - operator: aaronsb
    said: "1. to be honest, I'd rather have clarity of other address layouts if whoever is using the tool has root rights already. 2. if we're considering the position of item 1, that would mean less shuffling because it's not randomized"
    via: session reply to the ADR-400 probes, followed by choosing 'Raw by default' over 'Conceal, flag for raw (Recommended)'
    covers: [secrecy, slots]
status: accepted
date: 2026-10-14
deciders:
  - aaronsb
related: []
---

# ADR-400: Other users' maps are sent raw by default and fully concealed on request

## Summary

- **Decided:** By default the collector sends every process's map with absolute addresses, other users' included. With `--conceal`, another user's map is sent with its first region at zero, consecutive pieces of one file mapping still touching, and one page at every other boundary; sizes, order, permissions, offsets and files are kept, and every address, gap length and other adjacency is dropped.
- **Trades away:** By default, other users' address-space randomization against every process of the operator's user while the collector runs. Under `--conceal`, exact gap lengths, stable start addresses, and small deltas (#30, #31).
- **One-way?** No. A collector flag and a collector-side transform with no stored data; reversible in one session.
- **Probes:** *Confident (secrecy):* you wanted other users' address layouts kept from same-user clients; is losing their exact gap sizes in the view fine for that? *Not confident (slots):* is it fine if another user's towers reshuffle their cards more often until stable slots get a better key?
- **Inversion:** The choice sat between the operator's clarity and other users' secrecy from the operator's other processes. The operator who grants the collector its capabilities already holds root, so the default serves clarity, and concealment is there for runs where the operator's session is not trusted.

## Context

The collector reads every user's memory maps with its capabilities and serves them to any process of the operator's user that connects to its socket (SPEC §2). The socket cannot tell the viewer from any other such process. Absolute addresses of another user's process defeat that process's address-space randomization.

Granting the capabilities takes root (`sudo setpriv`), so the operator could read those maps anyway. What the collector adds is a standing channel: while it runs, every process of the operator's user, a compromised one included, can read root daemons' layouts.

The earlier rule hid other users' maps by default, shifting each to start at zero. That shift proved reversible: a region at a fixed address, such as `[vsyscall]` at `0xffffffffff600000` on x86-64, gives it back, and with it every address. A first region at a conventional address (a non-PIE executable, a `MAP_FIXED` mapping) does the same. Gaps kept exactly also carry the differences between independently randomized bases (executable, brk heap, mmap base, stack, vDSO, and userspace mmap hints).

## Decision

1. By default every map is sent with absolute addresses.
2. With `--conceal`, a map is concealed when the process's real or effective user differs from the collector's, or changed during the read. A known process that becomes another user's has its stored map concealed at once.
3. A concealed map's first region starts at zero. A region that continues the file mapping before it (touching, same device and inode, file offset carrying on) still touches it; every other boundary, touching or not, becomes exactly one page (`0x1000`). A file's pieces sit at distances its own layout fixes, so their adjacency is no secret. Any other adjacency can chain an aligned region to randomized neighbours.
4. Every region keeps its length, permissions, file offset, device, inode, path and order. Fixed kernel regions such as `[vsyscall]` stay in the map as ordinary regions.
5. Concealing is idempotent, so a stored map concealed again is unchanged.

## Consequences

### Positive

- Default runs show every process's real layout, and start addresses there are stable, so card slots hold.
- Under `--conceal`, no region's position depends on any address, gap length or chance adjacency, so fixed regions, conventional first mappings, kept gaps and alignment chains reveal nothing. The rule needs no knowledge of how the kernel or a program randomizes its layout.

### Negative

- By default, any process of the operator's user can read other users' layouts while the collector runs. Running with `--conceal` is the remedy when the operator's session is not trusted.
- Under `--conceal`, order and region sizes still depend weakly on randomization: in a few tenths of a percent of fresh processes, a hole above an aligned library is small enough to change allocation order, which places the mmap base within a few pages mod 2 MiB. A canonical order would remove it, at the cost of address order in the tower.
- Under `--conceal`, "another user's" means a different real or effective uid. Same-uid processes the kernel shields (non-dumpable agents, setgid and file-capability programs) still go out absolute until #27 lands.
- Under `--conceal`, start addresses shift whenever an earlier region grows, appears or disappears. Stable card slots (SPEC §7) key on start addresses, so another user's towers relay out more often (#31), and a delta resends every region after the change (#30).
- The memory panel's address strip (SPEC §15) cannot show how far apart a concealed map's groups are, and the hover tooltip's address range shows synthetic addresses.

### Neutral

- When activity probes land (SPEC §2), any per-address event for a concealed process must be concealed the same way or withheld.
- "Foreign" (#27) matters only under `--conceal`.
- SPEC §2, the protocol's `Hello.raw_addresses` documentation and the collector's help follow this rule.

## Alternatives Considered

- **Conceal by default, `--raw-addresses` for clarity.** The earlier default, with this transform. Rejected by the operator: whoever grants the capabilities already holds root, and wants the clear view without a flag.
- **Shift each randomization group separately, splitting at gaps over 1 GiB and around `[heap]`, `[stack]`, `[vdso]`, `[vvar]` and `[vsyscall]`.** Keeps exact gaps within a group and more stable starts. Rejected as the concealed rule: it is safe only while the list of randomization sources is complete, gaps under the threshold between independent bases (mmap top to stack can be under 1 GiB) still leak, and nothing drawn needs exact gaps.
- **The same split with fixed kernel regions dropped.** Rejected for the same reasons; dropping also makes concealed towers differ from raw ones by a card.
- **Quantize gaps (for example to a power of two).** Rejected: every bucket boundary leaks bits of a randomized offset.
- **Keep every zero gap.** Lets the address strip show every contiguous run. Rejected: alignment rules make some regions anchors, and touching chains carry their alignment to randomized neighbours (see the basis).
- **Replace every gap, zero included.** Rejected: a file's pieces touching reveals nothing, and keeping them lets the address strip show a library as one object.
