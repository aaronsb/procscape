---
contract: adr/v1
kind: decision
verb: add
capability: rendering
basis:
  - operator: aaronsb
    level: guided
    said: "what we want to avoid is any bus line overlapping another one."
    via: session message on the bus design
  - operator: aaronsb
    level: guided
    said: "the reason for the wide but flat bus bands is so they're all visible (and enumeratable) from the side, while still giving actual volume to the shape and from a top down view they're visible clearly"
    via: session message on the bus cross-section
  - operator: aaronsb
    level: guided
    said: "the bus lines should order by their type so they're not all intermixed"
    via: session message on bus ordering
  - operator: aaronsb
    level: directed
    said: "0.1 × 0.3, 0.3 pitch (Recommended)"
    via: session question on the cross-section's scale, against twice that and against world units
  - operator: aaronsb
    level: directed
    said: "Wider, height fixed (Recommended)"
    via: session question on how a bundle shows its size, against thickening both ways
  - operator: aaronsb
    level: directed
    said: "On each floor, lanes rising (Recommended)"
    via: session question on where the band runs, against hanging it below each floor as the reference does
  - operator: aaronsb
    level: directed
    said: "your choice is good"
    via: session reply to ordering tracks by relation kind first, then category
  - evidence: "Survey of the reference implementation's routing (procinsh feat/space-structured-layout, routing.ts and scene.ts): one lane per category at 0.3 height and 0.3 sideways steps, runs merged per lane, crossings at equal height pass through each other, corners are quadratic Béziers sampled 3 times, the band hangs 6 to 9.6 below the lower endpoint's floor"
  - upstream: SPEC §9, connections
observable:
  - 'run: cargo test -p procscape routes'
  - 'see: in the demo, every bus is separately countable from the side and visible from above, and no two buses touch except where one passes over another'
agent:
  name: claude-code
  model: claude-opus-5-5
considered:
  - operator: aaronsb
    said: "No, rethink"
    via: session question on whether the articulated look is acceptable for guaranteed separation
  - operator: aaronsb
    said: "Corner steps, Face drops, Bends in general, Tall corridors,  I am working up some examples visually"
    via: session question on which parts of the articulated look are the problem
status: proposed
date: 2026-10-14
deciders:
  - aaronsb
related: []
---

# ADR-301: Buses run on per-corridor staircases that never overlap

## Summary

- **Decided:** Buses are flat bands, 0.1 high and 0.3 wide, that never overlap or pass through one another. Each gap between towers is a corridor whose tracks form a staircase, every track 0.3 further sideways and higher than the last, ordered by relation kind and then category. Runs along x and runs along z use interleaved heights, so every crossing passes over or under. Only routes of one kind and category that share a stretch merge, into one bus that widens.
- **Trades away:** Routes bend more than the reference's, taking a short vertical step at every corner and a drop beside every tower face. A busy corridor stands taller, and a gap too narrow for its staircase needs another remedy.
- **One-way?** No. Viewer-side geometry with no stored or wire state; reversible in one session.
- **Probes:** *Confident:* a bus that touches another anywhere but at a crossing, where one passes over, is a defect. *Not confident:* that ordering by kind before category reads better on real data than category first.
- **Inversion:** Between dense routing that lets buses share space (the reference) and fully separated routing that spends height and bends to keep every bus distinct. The answer leans to separation, with bundling as the one sanctioned sharing.

## Context

Connections between processes are drawn as buses in the gaps between towers (SPEC §9). With hundreds of relations, buses that share space stop being readable: the reference implementation gives each category one lane and merges whatever lands in it, and at a crossing two buses at the same height pass through each other. The operator's constraint is that no bus overlaps another, and the cross-section's purpose is that every band is countable from the side and visible from above.

A single staircase per gap is not enough. A route reaches its track by dropping beside the tower face and then running sideways onto the track. Coming from the staircase's low side, that spur passes over the lower tracks; coming from its high side, it would cut through them. A gap between two towers carries both kinds: routes leaving the tower on one side and routes arriving at the tower on the other.

## Decision

1. **Cross-section:** a bus is 0.1 high and 0.3 wide. A bundle widens with its member count; its height stays 0.1.
2. **Corridors:** a route leaves the +x face of its lower-identity endpoint and enters the −x face of the other, so A→B and B→A trace the same path. Its trunk runs along a column gap beside the first tower, along a row gap, and along a column gap beside the second. Each column gap is split in two: the half beside a tower holds the routes leaving or entering that tower. A row gap holds one corridor.
3. **Staircase tracks:** within a corridor, track k sits 0.3·k further from its anchoring edge (the tower side of a half, or the gap's edge for a row) and higher than track k−1. Tracks are assigned per corridor by interval colouring over the runs that use it, in a fixed order: relation kind first (unix socket, pipe, network, shared), then category. Routes of the same kind and category on overlapping stretches share one track as a bundle; no other two runs share a track where their stretches overlap.
4. **Direction layers:** runs along x sit at heights 0.15 + 0.6·k above their floor, runs along z at 0.45 + 0.6·k. A crossing therefore passes 0.3 over or under, 0.2 clear between bands.
5. **Joins:** a route drops beside its tower's face to its track's height, then runs sideways onto the track over the lower tracks, which lie nearer the face. Where a trunk turns from one corridor into another, it steps vertically at the point where its two track lines meet; only its own bundle shares those lines.
6. **Floors:** the band rises from the lower endpoint's floor, in the gaps. A route to another floor climbs a riser beside the face, as it drops for a join.
7. **Corners:** each bend is one curve that turns and steps at once, swept with the band's wide side kept horizontal (SPEC §9, ADR-301 implementation).

## Consequences

### Positive

- Every bus is separately visible from the side and from above, and the side view enumerates them in a fixed order.
- A route keeps its order relative to the others from corridor to corridor, so stacks look alike across the floor plan.
- Track count per corridor follows the kinds of route actually passing through it, so quiet corridors stay low.

### Negative

- Every corner carries a vertical step and every join a drop, so routes read as more articulated than the reference's.
- A busy corridor stands taller; a gap narrower than its staircase (gaps are about 3 beside the widest towers, usually about 6.6) overflows, and needs wider gaps or coarser bundling.
- Track assignment is a global pass over all routes, rerun when a layout or a relation changes; routes are cached per relation between passes.

### Neutral

- Relation data comes later from the collector under its own decision; until then the demo supplies synthetic relations.
- Light pipes (SPEC §10) and selection isolate buses by colour and brightness, not by moving them.

## Alternatives Considered

- **One lane per category, merged (the reference):** compact, but buses of different kinds merge and crossings intersect; it fails the constraint.
- **One global track per kind and category:** guarantees separation without per-corridor assignment, but the stack grows with every pair in the system (tens of tracks, taller than the floor pitch allows).
- **One staircase per gap:** spurs from the high side cut through lower tracks; it fails the constraint wherever a gap carries both leaving and arriving routes.
- **Hanging the band below each floor (the reference):** the ground floor is opaque, so its routes would be hidden; the operator chose bands on each floor.
