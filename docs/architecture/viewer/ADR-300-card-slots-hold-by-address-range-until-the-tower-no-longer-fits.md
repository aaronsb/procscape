---
contract: adr/v1
kind: decision
verb: change
capability: rendering
basis:
  - operator: aaronsb
    level: directed
    said: "Address-range groups (Recommended)"
    via: session question on merged card groups, against keeping count-based merging
  - operator: aaronsb
    level: directed
    said: "Keep its height (Recommended)"
    via: session question on what an unmapped card's slot does until Rearrange, against collapsing it
  - operator: aaronsb
    level: directed
    said: "Re-lay that tower (Recommended)"
    via: session question on a tower that outgrows its cap or gets a newcomer with no hole, against re-fitting sizes on every change
  - evidence: "Churn measurement of 274-282 of the operator's processes, three runs at +1 s and +10 s: 64-66% of towers exceed 64 cards (median 320 among them); over 10 s 99.8-100% of pre-cap card starts survive, but in a tower whose card count changed only 25-30% (as low as 3%) of post-cap starts survive; changes sit in the middle of the address space (allocator arenas), never in the heap, thread stacks or libraries"
  - upstream: SPEC §7, stable slots
observable:
  - 'run: cargo test -p procscape slots'
  - 'see: in a live view, a browser tower keeps its cards in place while its arenas churn, and shows gaps where cards unmapped until R'
agent:
  name: claude-code
  model: claude-opus-5-5
status: proposed
date: 2026-10-14
deciders:
  - aaronsb
related: []
---

# ADR-300: Card slots hold by address range until the tower no longer fits

## Summary

- **Decided:** A tower's card slots are fixed at its layout and hold until Rearrange or until the tower no longer fits. Merged slots own address ranges, an unmapped card leaves a hole of its height, and sizing is frozen, with a tenth of the cap left to grow into, so a slot changes height only when its own memory does.
- **Trades away:** Merged groups drift uneven between Rearranges, holes show as gaps in towers, and a tower that outgrows its cap re-lays all at once.
- **One-way?** No. Viewer-side layout with no stored or wire state; reversible in one session.
- **Probes:** *Confident (spot):* you wanted activity at an address to light the same spot each time; is a tower carrying gaps until R fine for that?
- **Inversion:** The choice sat between a tower that always looks freshly packed and one whose spots hold still. Spots hold, and R repacks on demand.

## Context

SPEC §7 says a card keeps its slot while its first region's start survives, and that more than 64 cards merge evenly by count. The viewer laid every tower out afresh on each map change, so nothing held.

Measured on a desktop, card identity is stable before the cap but not after it: two-thirds of towers exceed 64 cards, and one card arriving or leaving re-cuts every count-based group, so a changed tower kept as few as 3% of its slot identities. The churn is allocator arenas in the middle of browser and Electron address spaces.

## Decision

1. **Layout.** A tower is laid out when it first appears, on Rearrange, and when it no longer fits (below). Its cards merge to at most 64 slots evenly by count, as before. In a merged tower each slot records the start of its first card and owns addresses from there to the next slot's start; the first slot also owns everything below. The fit (widening factor, break height and scale) is recorded with it, fitted to nine tenths of the tower cap so cards have room to grow.
2. **Merged towers** (over 64 cards at layout). On a map change, every card joins the slot whose range holds its start. A slot left with no card is a hole. A merged slot shows one stripe per role in role order and keeps its range's start, so the same members always draw alike whichever of them is first.
3. **Unmerged towers.** Each slot records the start of the card it holds now. A card whose start matches a slot keeps that slot; a slot whose card is gone is a hole. Newcomers between two surviving cards take the holes between them in address order, lowest first, and from then on hold those slots like any other card. When there are more newcomers than holes there, the tower is laid out afresh.
4. **Heights.** Occupied slots are sized under the frozen fit from their own bytes. A hole keeps the height of the card it last held and draws nothing.
5. **Overflow.** A tower whose height under the frozen fit exceeds the tower cap is laid out afresh. The tenth of the cap a layout leaves free lets the tallest towers, the busiest, absorb growth without re-laying on every change.
6. **Rearrange** recalibrates the volume reference and lays every tower out afresh.

## Consequences

### Positive

- Card starts in towers over the cap survive churn: a group keeps its identity as long as its address range does.
- A slot's height depends only on its own memory, so cards above it move only when something below grows, shrinks or is re-laid.

### Negative

- Groups drift uneven: an arena that grows many cards inside one range makes that slot dense while others empty.
- Holes accumulate in churning towers until R.
- A tower re-laid for overflow or a crowded gap jumps all at once.

### Neutral

- The link keeps one layout per process, dropped when the process exits or a resync no longer lists it, and when its map goes empty or unreadable; all are cleared on every full layout and on the first calibration.
- A fresh layout stands at most nine tenths of the cap, so the tallest towers are a little shorter than before.
- Concealed maps (ADR-400) shift starts when an earlier region changes, so their towers re-lay often (#31).

## Alternatives Considered

- **Keep count-based merging.** Stable slots only under the cap. Rejected: the towers over it are the busiest ones.
- **Collapse holes.** Order kept and towers never show gaps, but every unmap drops the cards above. Rejected for spots that move.
- **Re-fit sizing on every change.** Today's widen, break and scale fit per change keeps order but moves every height when any card grows. Rejected for the same reason.
- **Group by mapped object instead of address range.** Merging by object identity would keep a library's card intact, but arena regions have no object to key on, and they are what churns.
