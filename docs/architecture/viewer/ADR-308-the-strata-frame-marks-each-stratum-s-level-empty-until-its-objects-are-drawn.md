---
contract: adr/v1
kind: decision
verb: add
capability: rendering
basis:
  - operator: aaronsb
    level: guided
    said: "one of the things I'm pretty interested in is having an up/down reference (hence, 'procscape' )"
    via: "written session message, 2026-10-15, as recorded in the basis of ADR-304 (proposed, draft PR #62, https://github.com/aaronsb/procscape/pull/62)"
  - operator: aaronsb
    level: guided
    said: "up and down is likely local to objects and more global to flow. we can think of farthest down as data at rest - in storage, or nvram, or bios for example. up moves all the way to network endpoints and off the system. the middle ground is more dynamic - compute for example. this isn't a full list and we should likely reason this out more considering the entire landscape of a system"
    via: "written session answer, 2026-10-15, to the agent's question of what up and down should mean, as recorded in the basis of ADR-304 (draft PR #62, https://github.com/aaronsb/procscape/pull/62)"
  - operator: aaronsb
    level: guided
    said: "we already have a floor grid. no need to re-write everything right now."
    via: "written session message, 2026-10-15, as recorded in the basis of ADR-304 (draft PR #62, https://github.com/aaronsb/procscape/pull/62)"
  - operator: aaronsb
    level: directed
    said: "like I said, inspiration. but not untruthful and vibey. real and honest about memory pages and connections etc"
    via: "written session message, 2026-10-15, as recorded in the basis of ADR-304 (draft PR #62, https://github.com/aaronsb/procscape/pull/62)"
  - operator: aaronsb
    level: directed
    said: "I'd like to rough in the object families and get them sorted. my general goal is to have enough visual vertical space to get things in without feeling crowded."
    via: "written session message, 2026-10-15, the opening of a longer message, as recorded in the basis of ADR-304 (draft PR #62, https://github.com/aaronsb/procscape/pull/62)"
  - upstream: "ADR-304, 'The landscape's height orders objects from data at rest below to the network above' (status proposed; draft PR #62, https://github.com/aaronsb/procscape/pull/62, branch adr/landscape-strata, not on main): decision 3 gives the strata's bands in floor pitches from the highest floor F, the underground slabs and the held horizon and deck; decision 8 that nothing is drawn for decoration and that a form for something unknown says so"
  - upstream: "ADR-305, 'Landscape catalog: every object type's stratum, form and source' (status proposed; draft PR #62, https://github.com/aaronsb/procscape/pull/62, not on main): section 2 builds the strata frame first, and section 3 specifies it: an underground slab per stratum, the horizon as the ground's outline in grid colour, and one legend row per stratum"
  - evidence: "Reading of the viewer on main at c60cc8c: the floor is one Plane3d with an opaque StandardMaterial and default back-face culling, and its grid is unlit lines just above it, both sized by FloorBounds snapped to whole grid cells with a margin of 24 (scene.rs), so from below only the grid is drawn; the orbit's pitch stays between 0.05 and 1.5 above the floor and fly mode moves freely (camera.rs); labels are drawn in screen space, nearest first, a label that would overlap one already placed is skipped (labels.rs); the legend's rows are static swatches and the viewer's only toggles are keys (F for fly mode, R to rearrange); a full layout reaches the viewer as the feed's Reset (towers.rs); FLOOR_HEIGHT is 18 (procscape-layout)"
  - precedent: ADR-303
observable:
  - "see: in procscape --demo, seen from above and far off, the horizon's outline in grid colour hangs over the floor's extent, three faint plates stack below the floor and show past its near edge, and each stratum's label reads at a corner: sky, horizon, ground, machine, storage, bedrock, every one but the ground ending 'not yet drawn'"
  - "see: in fly mode below the floor, the plates of the machine, storage and bedrock read as translucent sheets 36 apart with the towers above them through the floor, each labelled at a corner"
  - "see: from any orbit the floor still hides what lies below it; towers, cards, the grid, slabs, buses, hulls and their labels look as they did before, a stratum label giving way wherever it would overlap one"
  - "see: the legend's Strata rows, under the categories, list the six strata top to bottom, each outlined in grid colour, the ground's swatch in the floor's colour and the five not yet drawn dimmed with an empty swatch"
  - "run: cargo test -p procscape-layout strata, for the bands from F and the floor pitch and for the held horizon; cargo test -p procscape strata, for the frame's parts, heights, materials and labels; cargo test -p procscape towers, for the horizon held through the feed's resets and newcomers; cargo test -p procscape labels, for stratum labels placed after every other label and kept whole in the view"
  - "run: docs/scripts/visual-guide --check, with the strata sheet and its mirrored values"
agent:
  name: claude
  model: claude-opus-5-5
considered:
  - operator: advisor
    said: "Yes. The quotes ask for 'an up/down reference', with 'farthest down as data at rest' and 'up ... all the way to network endpoints and off the system', and forbid the 'untruthful and vibey'. Labelled empty levels that say 'not yet collected' give that reference without drawing anything the collector has not read, and 'we already have a floor grid. no need to re-write everything right now.' is kept: the floor is unchanged."
    via: implementing agent (claude) as advisor during the operator's overnight /goal run, 2026-10-15, judging quotes in ADR-304's basis
    covers: [frame]
  - operator: advisor
    said: "Provisionally keep the faint sheet. The quotes favour reserving room that can be seen ('enough visual vertical space to get things in without feeling crowded') and honesty ('real and honest'), and a sheet that marks a level without standing for an object is consistent with both; but no quote says how much an empty level should show from the default view, so the choice between a faint sheet and a label alone is left to the operator."
    via: implementing agent (claude) as advisor during the operator's overnight /goal run, 2026-10-15, judging quotes in ADR-304's basis
    covers: [plates]
  - operator: advisor
    said: "Yes: each level drawn empty and labelled 'not yet collected' is honest. It gives the up and down reference without inventing objects, and the floor is unchanged."
    via: skeptic subagent (claude-opus-5-5) as independent advisor during the operator's overnight /goal run, 2026-10-15, judging quotes in ADR-308's basis
    covers: [frame]
  - operator: advisor
    said: "Provisionally keep the faint floor-sized sheet with its label. If, from above, the stack below the near edge reads as the floor's thickness, fall back to the label alone until the stratum's first objects arrive."
    via: skeptic subagent (claude-opus-5-5) as independent advisor during the operator's overnight /goal run, 2026-10-15, judging quotes in ADR-308's basis
    covers: [plates]
status: proposed
date: 2026-10-15
deciders:
  - aaronsb
related: []
---

# ADR-308: The strata frame marks each stratum's level, empty until its objects are drawn

## Summary

- **Decided:** The viewer draws the frame of the landscape's strata (ADR-304 and ADR-305 in draft PR #62) before it draws anything to stand in them. Heights follow the floor pitch, 18, and the highest floor F: the sky deck at 18·(F+5), the horizon at 18·(F+3), the ground from 0 to 18·F + 16, and slabs topped at −36 (machine), −72 (storage) and −108 (bedrock). The horizon and deck are set at each full layout and move only when a newcomer would stand within 2 of the horizon. The horizon is drawn as the floor's outline at its height, and each stratum below the ground as an empty plate the size of the floor: a faint translucent sheet with an outline, visible from below in fly mode and past the floor's edge from above. The sky deck has no surface. Every stratum is labelled with its name and what will live there, and each whose objects the viewer does not draw yet says "not yet drawn". The legend gains Strata rows under the categories. Nothing drawn before changes, and nothing stands in for an object the collector does not read.
- **Trades away:** Lines, sheets and labels around a landscape whose new strata are all still empty; a taller scene whose sky and horizon labels float above the towers; and a label that can move from one corner to another as the camera turns. The legend's rows are not yet the live filters ADR-304 asks for.
- **One-way?** No. Viewer drawing, a module of constants and a rule in the layout, with no stored or wire state. Reversible in one session; ADR-304 notes that once families are built against the bands, moving the bands gets expensive.
- **Probes:** *Confident (frame):* you asked for an up and down reference and for nothing untruthful. Until the viewer draws something below or above the floor, the landscape shows each level as an empty, labelled sheet (or, for the horizon, an outline) that says "not yet drawn", rather than leaving it out or drawing stand-ins. Does that read as honest to you? *Not confident (plates):* while a level is empty its sheet spans the whole floor, faintly, so from above its edges show past the floor's near edge as a stack and from below it reads as a sheet. Would you rather an empty level show only its label until its first objects arrive?
- **Inversion:** Between drawing nothing until a stratum has objects (honest, but no up and down to read until the first family lands) and drawing stand-in objects (a full picture, but untrue). The answer draws the levels themselves, which the layout's bounds and the held horizon back, and says plainly what is missing.

## Context

ADR-304 (proposed in draft PR #62) gives height in the landscape one meaning, from data at rest below to leaving the host above, and ADR-305 builds the strata frame first, before any family that stands in it. The operator wanted "an up/down reference" and room: "enough visual vertical space to get things in without feeling crowded". The operator also asked to keep what exists ("we already have a floor grid. no need to re-write everything right now.") and to stay "real and honest". Nothing below the floor or above the towers is collected yet, so the frame has to show where the strata will be without suggesting anything is there.

## Decision

1. **The bands.** Heights are in floor pitches, P = 18 (`FLOOR_HEIGHT`), against F, the highest floor of the held horizon (decision 2). A stratum's band of objects is 16 tall, one tower cap, with at least a pitch of clear air above it. These constants live in `procscape-layout`, beside the floor pitch:

   | Stratum | Level drawn | F = 0 | F = 1 | What will live there |
   |---|---|---|---|---|
   | Sky | the deck, 18·(F+5); no surface | 90 | 108 | remote endpoints |
   | Horizon | the floor's outline at 18·(F+3), 38 above the ground's top | 54 | 72 | network interfaces |
   | Ground | today's floor; band to 18·F + 16 | 0 | 0 | processes |
   | Machine | plate topped at −36 | −36 | −36 | cores, memory, device nodes |
   | Storage | plate topped at −72 | −72 | −72 | disks, filesystems |
   | Bedrock | plate topped at −108 | −108 | −108 | firmware, EFI variables, TPM |

2. **The held horizon.** Each full layout (the feed's reset: the first snapshot and Rearrange) sets F to the layout's highest floor, even when that is lower than before. A newcomer on floor f leaves it alone unless its band's top, 18·f + 16, would come within 2 of the horizon; then F rises a floor at a time until the horizon stands 20 above it. A newcomer one floor above the layout's highest stands 20 below the horizon, so the horizon and the deck stay put; one two floors above moves them by 18, and each further floor by 18 more.

3. **The frame drawn.** Everything drawn before stays as it is: the floor, its grid, towers, slabs, buses, hulls, their labels and the legend's groups. The frame is added over the floor's extent as drawn (the towers' bounds, a margin of 24, snapped to grid cells), so it grows with the floor.
   - The horizon is the floor's outline at its height: a 1 px line in grid colour (ADR-305 §3). Its collars wait for beams.
   - The sky deck has no surface of its own (ADR-304 decision 8); only its label marks it until clouds stand on it.
   - Each stratum below the ground is, while empty, a plate: the floor's extent at its slab's top, filled in steel (`#9aa6b2`, the neutral for what no category classifies, defined as `STEEL` in the viewer's `palette.rs` and mirrored in the visual guide's `values.py`, whose ADR-303 sheet first drew it) at 4% opacity, unlit, drawn from both sides, casting and taking no shadow, with a 1 px outline in grid colour just above it. When a family puts objects in a stratum, that family's decision replaces the empty plate with ADR-304's slab under its objects.

4. **How the frame shows.** The floor stays opaque from above, so from any orbit the plates show only where they reach past the floor's edge in perspective, a stack below the near edge. From below, in fly mode, the floor draws only its grid, and the plates read as sheets 36 apart with the towers seen above them. The orbit is unchanged; fly mode is the way below.

5. **Labels.** Each stratum gets one label in the existing label pass (SPEC §14): screen-space text skipped where it would overlap a label already placed. Stratum labels are placed after every tower and hull label, nearest first among themselves, so the frame never displaces an existing label. A label reads `name · what will live there`, with ` · not yet drawn` for each stratum whose objects the viewer does not draw yet, in steel at 14 px, and never fades, so it reads at landscape distance. It stands at a corner of its level over the floor's extent, the rightmost on screen among the corners where the label, as wide as its text at the current zoom, fits whole with 12 px to spare from every edge, which also keeps it clear of the legend at the bottom left. A view too small for the label gets none, and so does a corner below the ground that the floor hides from above.

6. **Legend.** A Strata group under the categories lists the six strata by name, top to bottom; what each will hold is on its label in the scene, which keeps the legend's two columns narrow. Each swatch is outlined in grid colour, as the scene outlines a level; a stratum not yet drawn is dimmed with an empty swatch, and the ground's swatch is filled in the floor's colour. A note under the rows says dimmed means not yet drawn. The rows are not toggles: the legend has no interactive rows and the viewer's toggles are keys, so the live filter ADR-304 asks for waits for the legend's first interactive rows.

7. **Honesty.** Nothing stands in for an object the collector does not read. The frame is backed by the layout: its extent by the floor's bounds, its heights by the held horizon. A label says "not yet drawn", not "empty", because the machine has cores and disks whether or not the viewer reads them, and not "not yet collected", because the collector may read a stratum's objects (as ADR-202, in draft PR #62 on branch adr/landscape-strata and not on main, would read remote endpoints) before the viewer draws them.

8. **The visual guide** gains a Strata page whose sheet draws only what this decision adds to what main draws.

## Consequences

### Positive

- The landscape has an up and down to read before any new family is built, and each family lands in a place already labelled for it.
- The bands and the horizon rule live in one module of the layout with literal tests, so later families build against fixed numbers.
- The floor, its grid and everything on it are unchanged.

### Negative

- Until families arrive the frame is mostly empty, and five labels say so.
- The sky and horizon labels float above the towers with little near them, and a label can jump to another corner as the camera turns.
- From above, the plates past the floor's near edge add a grey stack that a reader may first take for the floor's thickness.

### Neutral

- The live filters on the legend's rows wait for an interaction decision.
- Each family's decision turns its stratum's "not yet drawn" off, and replaces the empty plate with its slab.

## Alternatives Considered

- **Draw nothing until a stratum has objects.** The most literal reading of "slabs under objects only", but the landscape would have no up and down until the first family lands, which is the reference the operator asked for.
- **Stand-in objects** (a placeholder core, a sample disk). A fuller picture, and untrue: the viewer has not read them.
- **The upper floors' slab material for the empty plates** (55% opacity, faceted). Reads as a solid object under nothing, and three of them stacked hide the towers from below.
- **Outline only.** Faint from below and does not read as a plane; the outline stays, with a faint fill.
- **Labels at one fixed corner.** At the default fit that corner is often off screen; the label instead takes the rightmost corner in view.
- **Labels drawn in the world as text meshes.** The viewer has no text mesh, and a new dependency would be needed; the screen-space pass already handles overlap.
- **A key to show and hide the frame.** A new interaction for a frame drawn faintly; the per-stratum filter belongs in the legend when its rows become interactive.
- **A translucent ground floor** so the strata show from the default view. Reworks the floor the operator asked to keep.

## Revisions

- 2026-10-15, while proposed, after the code review of PR #64: the label and legend wording changed from "not yet collected" to "not yet drawn", and the title from "collected" to "drawn", since the collector can read a stratum's objects before the viewer draws them; stratum labels are placed after every other label instead of joining the nearest-first order; a label's inset follows its width at the current zoom instead of a fixed 200 px; the legend's swatches take the scene's grid outline and floor fill; and decision 3 names where steel is defined. The answers under `considered` were given to the record as it stood before this revision, and quote its wording.
