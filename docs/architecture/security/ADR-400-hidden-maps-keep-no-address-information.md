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
  - evidence: "Issue #26: the security review of PR #24 recovered every absolute address of a rebased map from the fixed [vsyscall] region with a scratch probe"
  - evidence: "SPEC §7: towers do not draw address gaps; SPEC §15: the memory panel compresses them"
observable:
  - 'run: cargo test -p procscape-collector conceal'
  - 'see: in a privileged run, procscape-collector --dump shows every nonzero gap in another user''s map as one page'
agent:
  name: claude-code
  model: claude-opus-5-5
status: proposed
date: 2026-10-14
deciders:
  - aaronsb
related: []
---

# ADR-400: Hidden maps keep no address information

## Summary

- **Decided:** A map the collector hides is sent with its first region at zero and every nonzero gap replaced by one fixed synthetic gap of one page. Sizes, order, adjacency, permissions, offsets and files are kept, and every address and gap length is dropped.
- **Trades away:** Exact gap lengths in other users' maps, and the stability of their start addresses: a region growing, appearing or vanishing shifts every later start.
- **One-way?** No. It is a collector-side transform with no stored data; reversible in one session.
- **Probes:** *Confident (secrecy):* you wanted other users' address layouts kept from same-user clients; is losing their exact gap sizes in the view fine for that? *Not confident (slots):* is it fine if another user's towers reshuffle their cards more often until stable slots get a better key?
- **Inversion:** The choice sat between keeping layout fidelity (exact gaps within groups) and keeping secrecy. Since nothing drawn uses gap lengths, fidelity was worth nothing here, and the answer is at the secrecy end.

## Context

The collector reads every user's memory maps with its capabilities and serves them to any same-user client of its socket (SPEC §2). Absolute addresses of another user's process defeat that process's address-space randomization, so the collector hides them.

Hiding by shifting the map to start at zero proved reversible. A region at a fixed address, such as `[vsyscall]` at `0xffffffffff600000` on x86-64, gives the shift back, and with it every address. A first region at a conventional address (a non-PIE executable, a `MAP_FIXED` mapping) does the same. Gaps kept exactly also carry the differences between independently randomized bases (executable, brk heap, mmap base, stack, vDSO, and userspace mmap hints), so one leaked address elsewhere would place the rest.

Splitting the map into randomization groups and shifting each separately would keep exact gaps inside a group. Its safety depends on listing every randomization source correctly, and a missing source leaks silently.

## Decision

1. A hidden map's first region starts at zero.
2. Every gap of zero stays zero; every other gap becomes exactly one page (`0x1000`).
3. Every region keeps its length, permissions, file offset, device, inode, path and order. Fixed kernel regions such as `[vsyscall]` stay in the map as ordinary regions.
4. The transform is idempotent, so a stored map hidden again is unchanged.
5. A map is hidden under the existing rule (SPEC §2): the process's users differ from the collector's, or changed during the read, unless `--raw-addresses` is given.

## Consequences

### Positive

- No region's position depends on any address or gap length, so fixed regions, conventional first mappings and kept gaps reveal nothing.
- The rule needs no knowledge of how the kernel or a program randomizes its layout.
- Hidden maps encode smaller on the wire, since every gap is a short varint.

### Negative

- Adjacency is kept. Two independently randomized regions touch only by chance (for the brk heap after the executable, 1 in 8,192), and when they do, their relative offset of zero is visible.
- Start addresses in hidden maps shift whenever an earlier region grows, appears or disappears. Stable card slots (SPEC §7) key on start addresses, so another user's towers relay out more often until task #5(a) gives hidden maps a key that survives.
- The memory panel's address strip (SPEC §15) cannot show how far apart a hidden map's groups are.

### Neutral

- SPEC §2 changes from "relative to their first region" to this rule, and the protocol's documentation follows.

## Alternatives Considered

- **Shift each randomization group separately, splitting at gaps over 1 GiB and around `[heap]`, `[stack]`, `[vdso]`, `[vvar]` and `[vsyscall]`.** Keeps exact gaps within a group and more stable starts. Rejected: it is safe only while the list of randomization sources is complete, gaps under the threshold between independent bases (mmap top to stack can be under 1 GiB) still leak, and nothing drawn needs exact gaps.
- **The same split with fixed kernel regions dropped.** Rejected for the same reasons; dropping also makes hidden towers differ from visible ones by a card.
- **Quantize gaps (for example to a power of two).** Keeps a sense of scale in the address strip. Rejected: every bucket boundary leaks bits of a randomized offset.
- **Replace every gap, zero included.** Removes the adjacency residual. Rejected for now: the residual is a chance event of about 2⁻¹³, and adjacency is what lets the address strip show contiguous runs.
