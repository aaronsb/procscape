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
    said: "your choice is good"
    via: session reply to ordering tracks by relation kind first, then category
  - operator: aaronsb
    level: directed
    said: "these are the angles I'd like to use"
    via: session message with three renders of a 3 × 1 bar bent 90°, flatwise (the easy way), edgewise (the hard way) and in-plane (laid flat, turning within its plane)
  - operator: aaronsb
    level: directed
    said: "Sticking with orthagonal bundled routes keeps the spaghetti away"
    via: session message on the route rethink
  - operator: aaronsb
    level: directed
    said: "If orthagonal routes intersect on the same plane let's add a 'hump\" so they don't collide like in wiring diagrams"
    via: session message on the route rethink
  - operator: aaronsb
    level: guided
    said: "We can keep inteleaving too but it can't be visually complex"
    via: session message on the route rethink
  - operator: aaronsb
    level: directed
    said: "I would like to reveal routing for all - it should be unobtrusive enough to stay visible..think wire trays in a data center except we can see through the floors"
    via: session reply to a proposal that selection highlight one process's routes
  - operator: aaronsb
    level: directed
    said: "Paths generally are horizontal on planes of processes and can transit vertically between layers"
    via: session message on the route rethink
  - operator: aaronsb
    level: directed
    said: "In our case the routes are floor based rather than overhead"
    via: session message on the route rethink
  - operator: aaronsb
    level: directed
    said: "The busses can \"attach\" perpendicular to a process memory stack along their sides then bend downwards to the floor, then route off to its other end."
    via: session message on the route rethink
  - evidence: "Survey of the reference implementation's routing (procinsh feat/space-structured-layout, routing.ts and scene.ts): one lane per category at 0.3 height and 0.3 sideways steps, runs merged per lane, crossings at equal height pass through each other, corners are quadratic Béziers sampled 3 times, the band hangs 6 to 9.6 below the lower endpoint's floor"
  - upstream: SPEC §5, layout (cells 9.6 × 13, floors 18 apart), and §9, connections
observable:
  - 'run: cargo test -p procscape routes'
  - 'see: in the demo, every route shows at once as quiet bands in floor trays; no two bands touch except where one humps over another'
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

# ADR-301: Buses run in floor trays along the gaps and hump over each other at crossings

## Summary

- **Decided:** Every relation is drawn at all times, as a flat band (0.1 high, 0.3 wide) that plugs into the side of each endpoint's stack, bends down to the floor, and lies in a tray there. Trays run along the gaps between towers, like cable trays in a data centre laid on the floor. Within a tray, bands lie side by side in a fixed order (relation kind, then category), and bands of one kind and category sharing a stretch merge into one band that widens. Routes are orthogonal, with 90° bends of two kinds only: in-plane to turn, flatwise to climb. Where two bands cross on the same plane, the one running in depth humps over the other. A route to another floor climbs a vertical riser.
- **Trades away:** Bands of one tray sit at one height, so a level side view shows the nearest band of a tray and hides those behind it; the count is read from above or at an angle. A busy junction shows a row of humps.
- **One-way?** No. Viewer-side geometry with no stored or wire state; reversible in one session.
- **Probes:** *Confident (trays):* you wanted every route visible at once and quiet, like cable trays; is a faint tray outline under each run of bands right, rather than bands alone? *Not confident (humps):* is one fixed rule, runs in depth hop over runs across, fine even where a busy junction shows a row of humps?
- **Inversion:** Between routing every bus at its own height so none can meet (the staircase this record first proposed) and routing every bus on its floor so they must meet and resolve each meeting locally. The answer takes the flat floor and resolves each crossing with a hump.

## Context

Relations between processes (sockets, pipes, shared resources) are drawn as buses between towers (SPEC §9). There are hundreds, so the drawing must stay readable with all of them showing: no bus may overlap another, and their order must not be a tangle. A first design gave each bus its own height on per-corridor staircases; it guaranteed separation but stepped at every corner, dropped beside every face and stood tall in busy gaps, and read as too articulated.

Towers stand in cells on floors 18 apart (SPEC §5). Gaps between cells are at least 3 across and about 6.6 typically; the floors are see-through.

## Decision

1. **Always shown.** Every relation has a bus at all times. Buses and trays are drawn muted and low in contrast, so they read as infrastructure under the towers; selection brightens the selected process's buses (SPEC §15).
2. **Cross-section.** A bus is a band 0.1 high and 0.3 wide, wide side horizontal. A bundle widens with its member count; its height stays 0.1. A band never twists.
3. **Trays.** Each floor has a tray network on its plane: one tray along every gap between columns of cells and one along every gap between rows. A band's underside sits 0.1 above the floor. A tray's width is the sum of its bands' widths with 0.1 between bands, centred in its gap, and its outline is drawn faintly.
4. **Lanes.** Within a stretch of tray, bands are ordered across the tray by relation kind (unix socket, pipe, network, shared) and then category. Bands of the same kind and category whose stretches overlap merge into one bundle. Lanes are assigned by interval colouring over the stretches in that order, so a band keeps its lane as far as the tray carries it.
5. **Ports.** A bus attaches to the side of its tower's stack, perpendicular to the face, leaves it horizontally, and makes one flatwise bend down to the floor, then one flatwise bend out along the floor. A tower's ports on one face sit side by side across the face at one height, so their drops form a ribbon; more ports than fit across the face take a second row above, with stubs long enough that its drops pass outside the first row's.
6. **Paths.** A route leaves the +x face of its lower-identity endpoint and enters the −x face of the other, so A→B and B→A trace one path. From the port's drop it runs into the column tray beside that face, along it to a row tray, along that row, into the column tray beside the far tower, and up into its port. A route therefore has at most four turns on the floor.
7. **Bends.** A turn on the floor is a 90° in-plane bend, the band's face kept up, centreline radius 0.5 or half the band's width plus 0.2, whichever is larger. A climb is a 90° flatwise bend. No bend both turns and climbs.
8. **Crossings.** Where two bands cross on one plane, the band running along depth (z) humps over the band running across (x): a flatwise bend up, a straight run 0.3 above its tray across the other band, and a flatwise bend down. Adjacent humps in one tray merge into one longer hump. Humps never stack: a band humps over bands, never over another hump.
9. **Floors.** A route between floors runs on the lower endpoint's floor to the column tray beside the upper endpoint, climbs a vertical riser at that tray's end there, and enters the upper floor's tray. Risers beside one another bundle like bands in a tray.
10. **Interleaving** (direction-dependent heights so crossings pass without humps) is not used. It stays the remedy if humps prove busier than the steps it costs.

## Consequences

### Positive

- Every relation is on screen, in a fixed order, without tangling: from above the trays read as tidy runs, and selection picks one process out without hiding the others.
- Routes have at most four turns on the floor plus their ports and risers, with no steps at corners.
- Humps mark exactly where buses cross, as in a wiring diagram.

### Negative

- A level side view shows a tray's nearest band only.
- Busy junctions carry rows of humps, and a hump band can cross a tower's base where a junction sits beside it.
- A tray wider than its gap (about 7 bands in the narrowest gaps) overflows; the remedy is coarser bundling (kind only) in that stretch.
- Lane assignment is a global pass over all routes, rerun when a layout or a relation changes; routes are cached per relation between passes.

### Neutral

- Relation data comes later from the collector under its own decision; until then the demo supplies synthetic relations.
- Light pipes (SPEC §10) and selection change colour and brightness only, never paths.

## Alternatives Considered

- **One lane per category, merged, hanging below the floor (the reference):** compact, but buses of different kinds merge, crossings pass through each other, and the ground floor's band would be hidden under an opaque floor.
- **Per-corridor staircases, each track higher and further out, with x and z runs at interleaved heights (this record's first proposal):** guarantees separation without humps, but every corner steps and busy gaps stand tall. The operator rejected the look.
- **One global height per route:** no steps or humps, but crossing routes need distinct heights everywhere they go, so busy regions stand tall and one new relation reshuffles many heights.
- **Show buses only for the selected process:** simplest picture, but the operator wants every route visible.
