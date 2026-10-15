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
  - operator: aaronsb
    level: directed
    said: "They attach from the middle and spread out as needed for each path so they don't overlap"
    via: session message on ports
  - operator: aaronsb
    level: directed
    said: "They can basically terminate where the selection box for a process stack is"
    via: session message on ports
  - operator: aaronsb
    level: directed
    said: "Routing looks good. Geometry of the paths needs help I don't see radiuses and there are visible junctions on the path but you may have an agent working on that. If we were clever we could \"stroke cross section geometry along a path\" which would arrange our normals and give us a chance to use a shader to visually subdivide a path that is combined by type (a striped foreground lane line as a shader). If there's only a single bus for that type no shader applies and that's the smallest bus geometry cross section"
    via: session reply to the first prototype screenshots
  - operator: aaronsb
    level: directed
    said: "If we pick one port per type on busy towers can we use a shader to akethe geometry split by count of grouped ports?"
    via: session reply to options for busy towers
  - operator: aaronsb
    level: directed
    said: "We should make an addressable threshold for bundling/grouping. I kind of enjoy seeing the wide pipe paths"
    via: session message on bundling
  - operator: aaronsb
    level: directed
    said: "It's a type of \"lod\" for processes that have so many paths that would clutter the visualization"
    via: session message on bundling, after \"Perhaps grouped paths take on a different path ratio\" and \"That way they're visually identified as many paths ina bundle\"
  - operator: aaronsb
    level: directed
    said: "As long as one path radius informs the next path radius so the strokes cross sections don't intersect"
    via: session message on bend radii
  - operator: aaronsb
    level: directed
    said: "That wide bundled channel looks great! It just needs shader lines that still show all the lines"
    via: session reply to trunk screenshots
  - evidence: "Survey of the reference implementation's routing (procinsh feat/space-structured-layout, routing.ts and scene.ts): one lane per category at 0.3 height and 0.3 sideways steps, runs merged per lane, crossings at equal height pass through each other, corners are quadratic Béziers sampled 3 times, the band hangs 6 to 9.6 below the lower endpoint's floor"
  - upstream: SPEC §5, layout (cells 9.6 × 13, floors 18 apart), and §9, connections
observable:
  - 'run: cargo test -p procscape -- routes:: sweep clear_of_every_other'
  - 'see: in the demo, every route shows at once as quiet bands in floor trays; no two bands touch except where one humps over another'
  - 'try: procscape dev trunks 3, then trunks 8: busy groups collapse into ruled trunks and spread back into side-by-side bands'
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
  - operator: aaronsb
    said: "Routing looks good."
    via: session reply to the first tray prototype screenshots
  - operator: aaronsb
    said: "That wide bundled channel looks great! It just needs shader lines that still show all the lines"
    via: session reply to trunk screenshots
status: accepted
date: 2026-10-14
deciders:
  - aaronsb
related: []
---

# ADR-301: Buses run in floor trays along the gaps and hump over each other at crossings

## Summary

- **Decided:** Every relation is drawn at all times, as a flat band (0.1 high, 0.3 wide) swept along one centreline from a port on the side of one endpoint's stack, down to the floor, through trays along the gaps between towers, and up into the other endpoint's port, like cable trays in a data centre laid on the floor. Within a tray, bands lie side by side in a fixed order (relation kind, then category). Routes are orthogonal, with bends of two kinds only (in-plane to turn, flatwise to climb), and bends that turn together nest. Where two bands cross on one plane, the one running in depth hops over the other. As a level of detail, a group of one kind and category reaching a threshold where it shares a port or a stretch of tray collapses into one trunk: thicker than a band, and ruled by the shader into one lane per bus. A route to another floor climbs a vertical riser.
- **Trades away:** Bands of one tray sit at one height, so a level side view shows the nearest band of a tray and hides those behind it; the count is read from above or at an angle. A busy junction shows a row of humps. A trunk shows its count only as lanes ruled across one band.
- **One-way?** No. Viewer-side geometry with no stored or wire state; reversible in one session.
- **Probes:** *Confident (trays):* you wanted every route visible at once and quiet, like cable trays; is a faint tray outline under each run of bands right, rather than bands alone? *Not confident (humps):* is one fixed rule, runs in depth hop over runs across, fine even where a busy junction shows a row of humps?
- **Inversion:** Between routing every bus at its own height so none can meet (the staircase this record first proposed) and routing every bus on its floor so they must meet and resolve each meeting locally. The answer takes the flat floor and resolves each crossing with a hump.

## Context

Relations between processes (sockets, pipes, shared resources) are drawn as buses between towers (SPEC §9). There are hundreds, so the drawing must stay readable with all of them showing: no bus may overlap another, and their order must not be a tangle. A first design gave each bus its own height on per-corridor staircases; it guaranteed separation but stepped at every corner, dropped beside every face and stood tall in busy gaps, and read as too articulated.

Towers stand in cells on floors 18 apart (SPEC §5). Gaps between cells are at least 3 across and about 6.6 typically; the floors are see-through.

## Decision

1. **Always shown.** Every relation has a bus at all times. Buses and trays are drawn muted and low in contrast, so they read as infrastructure under the towers; selection brightens the selected process's buses (SPEC §15).
2. **One swept band per bus.** A bus is a cross-section 0.1 high and 0.3 wide, wide side horizontal, swept along one centreline from port to port, so it has no joints. A band never twists: its width stays horizontal through every bend.
3. **Trays.** Each floor has a tray network on its plane: one tray along every gap between columns of cells and one along every gap between rows. A band's centre sits 0.15 above the floor. A tray's width is the sum of its lanes' widths with 0.1 between lanes, centred in its gap, and its two edges are drawn as faint rails. Parallel trays that would run into each other (their stretches overlap and their widths reach across the space between them) are laid out as one, at the mean of the gap lines it joins. A route whose two columns meet in one tray runs straight along it from port to port.
4. **Lanes.** Within a tray, bands are ordered across it by relation kind (unix socket, pipe, network, shared) and then category. Bands of one kind and category whose stretches overlap share a lane, side by side in slots 0.04 apart. Lanes and slots are assigned by interval colouring; a lane never takes a stretch that another group's lane member overlaps. Slots are handed out from the side most buses come in from, farthest entry along the travel first, so buses turning in together nest instead of crossing.
5. **Trunks: a level of detail.** Where a group sharing a port, or a lane, reaches the trunk threshold (8 by default; `--trunk-at N`, or `trunks N|off` at the dev socket), its buses share one centreline as a trunk instead of lying side by side. A trunk is twice a band's thickness and wider than one band by half a band for each doubling of its count, at most 1.2. The shader rules its wide faces into one lane per bus, with lines that thin but stay drawn at any distance. A bus leaves a trunk where its way parts, and the trunk tapers behind it. A single bus is never ruled.
6. **Ports.** A bus plugs into its tower perpendicular to the face, at the face of the tower's selection box and at mid-height, leaves it horizontally, and makes one flatwise bend down to the floor and one out along it. A face's ports start at its middle and spread out across it as more are needed, one bundle per group, bundles ordered by the direction their routes head; a bundle below the threshold lays its ports side by side, and one at or above it shares one port.
7. **Paths.** A route leaves the +x face of its lower-identity endpoint and enters the −x face of the other, so A→B and B→A trace one path. From the port's drop it runs into the column tray beside that face, along it to a row tray, along that row, into the column tray beside the far tower, and up into its port: at most four turns on the floor.
8. **Bends.** A turn on the floor is an in-plane bend of centreline radius 0.5; a climb is a flatwise bend of radius 0.2. Buses turning together at one junction nest: each bend's radius is the junction's base radius plus the bus's distance from the junction's inside, measured on whichever leg puts it nearer, so the bends share a centre where the buses lie as far apart on both legs and otherwise stay at least their spacing apart. Where the legs are too short for every nested radius, the junction's base shrinks; where even that cannot fit, every member takes one shared radius, and the bends run as offset copies of one arc. Each leg is shared between the bends at its two ends in proportion to what they ask.
9. **Crossings.** Where two bands cross on one plane, the band running along depth (z) hops over the band running across (x): a slope up, a run above it with 0.15 clear of both bands, and a slope down. Hops close together merge. A hop near a turn may begin before the turn and climb through it, and covers the swing of a crossed bus's nearby bend. A hop never stacks on another.
10. **Floors.** A route between floors runs on the lower endpoint's floor to the column tray beside the upper endpoint, takes a short run across into a riser, climbs, and runs across again into the upper floor's tray, so both of its bends stay flatwise.
11. **Interleaving** (direction-dependent heights so crossings pass without hops) is not used. It stays the remedy if hops prove busier than the steps it costs.

## Consequences

### Positive

- Every relation is on screen, in a fixed order, without tangling: from above the trays read as tidy runs, and selection picks one process out without hiding the others.
- Routes have at most four turns on the floor plus their ports and risers, with no steps at corners.
- Humps mark exactly where buses cross, as in a wiring diagram.
- Busy processes stay readable: their buses collapse into trunks whose lanes still count them, and the threshold is a level of detail the operator can turn up or down while watching.

### Negative

- A level side view shows a tray's nearest band only.
- Busy junctions carry rows of humps, and a hump band can cross a tower's base where a junction sits beside it.
- A tray wider than its gap (about 7 bands in the narrowest gaps) overflows; a lower trunk threshold narrows it.
- With trunks switched off, a port's floor run, which belongs to no tray, can lie along another bus's lane (#46).
- Routing is a global pass over all routes, rerun when a tower moves or a relation changes: about 2 ms for the demo's hundred relations and 150 ms for 1,500 (a release build), so a collector's relations will want the pass off the main thread and a per-route cache.

### Neutral

- Relation data comes later from the collector under its own decision; until then the demo supplies synthetic relations.
- Light pipes (SPEC §10) and selection change colour and brightness only, never paths.
- The sweep gives the shader each point's place along and across a band, which direction marks (chevrons for one-way pipes, a two-way mark for sockets), activity flicker and labels can use later.

## Alternatives Considered

- **One lane per category, merged, hanging below the floor (the reference):** compact, but buses of different kinds merge, crossings pass through each other, and the ground floor's band would be hidden under an opaque floor.
- **Per-corridor staircases, each track higher and further out, with x and z runs at interleaved heights (this record's first proposal):** guarantees separation without humps, but every corner steps and busy gaps stand tall. The operator rejected the look.
- **One global height per route:** no steps or humps, but crossing routes need distinct heights everywhere they go, so busy regions stand tall and one new relation reshuffles many heights.
- **Show buses only for the selected process:** simplest picture, but the operator wants every route visible.
- **Bundles as one wider band throughout, at any size:** tidy, but the operator prefers seeing separate wide pipes until a group grows busy, hence the threshold.
- **Stacking a group's buses vertically instead of side by side:** narrower trays and ribbons, at the cost of height and of the view from above. Left as a possible second style beside the threshold.
