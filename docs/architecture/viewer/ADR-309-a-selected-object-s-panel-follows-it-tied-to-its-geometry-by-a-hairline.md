---
contract: adr/v1
kind: decision
verb: add
capability: interaction
basis:
  - operator: aaronsb
    level: directed
    said: "this 'ui panel that has callout and follows an element in the scene for information relationship' is a convention I'd like to use consistently when inspecting objects"
    via: "written session message, 2026-10-15, as recorded in the basis of ADR-307 (proposed, draft PR #62, https://github.com/aaronsb/procscape/pull/62)"
  - operator: aaronsb
    level: directed
    said: "the memory page inspector previously discussed ( a ui element with callout hairlines to the geometry at hand )"
    via: "written session message, 2026-10-15, the same message, as recorded in the basis of ADR-307 (draft PR #62, https://github.com/aaronsb/procscape/pull/62)"
  - upstream: "ADR-307, 'Inspecting any object opens a panel that follows it, tied to its geometry by hairline callouts' (status proposed; draft PR #62, https://github.com/aaronsb/procscape/pull/62, branch adr/landscape-strata, not on main): one panel kind for every object, beside it in screen space and joined by #40's hairline callouts; anchors read from the geometry as drawn; panels placed before labels; a hidden anchor's callout dashed and a departed one's ending in an arrowhead at the window edge; its advisor's answer on docking: 'float the process inspector beside its tower like every other inspector, with docking one action away'"
  - upstream: "ADR-305, 'Landscape catalog' (status proposed; draft PR #62, https://github.com/aaronsb/procscape/pull/62, not on main): section 2 builds the inspector second, after the strata frame, for the objects already drawn"
  - evidence: "GitHub issue #63 (open): ADR-303 decision 8's terminal hover, click-to-select and selection brightening are not built; it asks for click-to-select with the inspector convention"
  - evidence: "Reading of the viewer on main at dd68192: select.rs picks towers only, by a ray against each tower's box; details.rs draws the selected process's details in an egui window anchored at the window's top right, closed by its own button; labels.rs places labels nearest first by tier and drops any that overlaps one already placed; terminals/draw.rs keeps each drawn terminal's end-piece base and size for its label"
  - precedent: ADR-303
  - precedent: ADR-308
amends:
  - ADR-303#decision
observable:
  - "see: in procscape --demo, `select 790` (sshd) opens its details beside its tower, off the tower, joined by a hairline in the network colour from a dot on the centre of its lid to the panel's side"
  - "see: `select 790 listening`, or a click on sshd's ball, outlines sshd's tower and opens the listening port's panel, its count, ports and read state, beside the tower, with a hairline from the top of the ball"
  - "see: orbiting the camera keeps the panel beside its object on the same side; turning the object out of view sends the panel to the window edge, its hairline ending in an arrowhead pointing where the object went"
  - "see: `I` docks the panel at the window's top right, still joined to its object; `I` again floats it"
  - "run: cargo test -p procscape inspector, for the anchor, its projection, placement, the hairline's shape, hiding and the dock key; select, for a terminal click selecting its process with the terminal in focus; labels, for no label drawn over the panel"
  - "run: docs/scripts/visual-guide --check, with the inspector sheet and its mirrored values"
agent:
  name: claude
  model: claude-opus-5-5
considered:
  - operator: advisor
    said: "Yes, for the two objects this slice inspects. The operator asked for a 'ui panel that has callout and follows an element in the scene for information relationship' as 'a convention I'd like to use consistently when inspecting objects'; a card beside the tower or the terminal that moves with it, joined by a line that ends where the object is drawn, is that panel. The memory page inspector the second quote names, 'a ui element with callout hairlines to the geometry at hand', is the next slice, and this one should not be read as covering it."
    via: implementing agent (claude) as advisor during the operator's overnight /goal run, 2026-10-15, judging the operator's quoted intent
    covers: [follow]
  - operator: advisor
    said: "Provisionally float by default. 'Consistently when inspecting objects' reads as one kind of panel for every object, so the process's details should float beside their tower as the terminal's panel does; nothing quoted says where a docked panel belongs or which default the operator prefers, so keeping docking one key away leaves that choice open to the operator."
    via: implementing agent (claude) as advisor during the operator's overnight /goal run, 2026-10-15, judging the operator's quoted intent
    covers: [dock]
  - operator: aaronsb
    said: "lets accept adr-311. I like the visual layout proposed in the image. adr-402 captures what we discussed and my intentions. adr-309 is also accepted"
    via: session message after reading ADR-311, ADR-402 and the concept sheet
status: accepted
date: 2026-10-15
deciders:
  - aaronsb
related: []
---

# ADR-309: A selected object's panel follows it, tied to its geometry by a hairline

## Summary

- **Decided:** The selected object's panel stands in screen space beside the object, moves with it as the camera moves, and is joined to it by a hairline that ends where the object is drawn. This first slice covers the two objects the viewer can select: a tower opens its process's details, which float beside it instead of standing at the window's top right, and a click on a terminal's end-piece selects its process and opens that terminal's own panel. The panel is placed before any label, and no label is drawn over it. A hidden object's hairline is dashed; an object out of view leaves its panel at the window edge with an arrowhead pointing to it. `I`, or the panel's dock button, docks the panel at the top right, where it keeps its hairline. The memory page inspector is the next slice.
- **Trades away:** The panel covers the scene beside the object, and moves when the camera does; the details panel's fixed place becomes the docked option. Hover headers, pinned panels and every other object family wait for later slices of ADR-307.
- **One-way?** No. egui panels and screen-space lines, with no stored or wire state; reversible in one session.
- **Probes:** *Confident (follow):* you asked for a panel with a callout that follows an element, used every time an object is inspected. Is the selected tower's details card standing beside the tower with a thin line to its lid, and a clicked terminal's own card with a line to its end-piece, that convention? *Not confident (dock):* the process's details now float beside the tower rather than sit at the window's top right; `I` or the panel's dock button puts them back there, still joined by the line. Is floating the right default?
- **Inversion:** Between one fixed panel for whatever is selected (steady, but apart from what it describes) and text drawn on the geometry (close, but with no room). The panel keeps its room and stands beside the object, tied to it by a line; docking returns the steady place for a reader who wants it.

## Context

SPEC §15 shows the selected process's details in an egui window at the window's top right, with nothing tying it to the tower it describes. Terminals (ADR-303) cannot be clicked yet (#63). ADR-307, proposed in draft PR #62, makes one convention of inspecting: a panel beside the object, joined to its geometry by hairline callouts, for every object type and for the memory page inspector. That record waits on the strata decisions around it. This record takes its first slice on main for what the viewer already draws and selects, so the convention can be seen and judged before it spreads to every family.

## Decision

1. **One panel, for the selected object.** A click on a tower selects its process and opens its panel. A click on a terminal's end-piece selects the terminal's process, outlined and focused on as a tower click would, and opens that terminal's panel: ADR-303 decision 8, "clicking a terminal selects its process", is amended to also open the terminal's panel. Picking tests the ray against each tower's box and each drawn end-piece's box, and the nearest wins. One panel is open at a time; a click elsewhere replaces it, and `Esc`, a click on empty floor or the panel's close button closes it and clears the selection. A terminal that stops being drawn while its panel is open gives way to its process's panel.
2. **What a panel shows: only what was read.** The process's panel holds SPEC §15's details, unchanged. A terminal's panel holds its class's count from the collector's last scan and its counts by kind, a listening terminal's ports with protocol, port and scope, whether the descriptors were read, and the notes the details panel's Sockets section gives for that class. An end-piece still standing at its last count after its class emptied (ADR-303 decision 6) shows no count; its panel says that the end-piece holds its last count for 5 s, and, only where the last scan read the process's descriptors, that there were none in it, or, where the scan stopped at the collector's limit, that none were found before it.
3. **Anchors, read every frame from the geometry as drawn.** A tower's hairline ends at the centre of its lid's top face, at its root's position plus the height of its box as drawn. A terminal's ends at the centre of the top of its end-piece as placed.
4. **Placement.** The panel stands 40 px beside the object's outline on screen: the projected bounds of the tower's box, or for a terminal of its end-piece and its tower's box together, so the panel never covers the process it belongs to, clipped to the window so the panel does not jump as the object crosses its edge. A side must keep the panel off the object; where no side does, as when the camera is close, off the anchor. It takes the side with the most room for it (right, left, below or above) that passes, and holds that side while the side still passes the same test, so orbiting does not flip it, nor does a close object moving a few pixels. Beside the object, its header stands level with the anchor. It stays 12 px inside the window, moving along its side where it must. Contents taller than the window scroll inside the panel.
5. **The hairline.** A 1.5 px line in the process's category colour at 90% opacity, with a 3 px dot on the anchor. It takes #40's leader shape: a 10 px level tail out of the anchor, a run at 45°, or at 60° where 45° would overshoot, and a level landing into the panel; too steep for 60°, it runs straight. It lands on the panel's side toward the anchor, level with the anchor but no higher than the header line, 14 pt below the panel's top; with the anchor above or below the panel, on its top or bottom edge.
6. **Panels before labels.** The panel is placed in each frame before any label and is never dropped. No label is drawn over it, the selected tower's included. Labels crossed by the hairline are not tested in this slice; #40's crossing test arrives with label callouts.
7. **Hidden and out of view.** Where a tower's box stands between the camera and the anchor, the panel stays and the whole hairline is dashed, 4 px dashes with 3 px gaps, its dot hollow. The hairline is drawn in screen space, so this slice dashes all of it rather than only the hidden part. Where the anchor leaves the window or goes behind the camera, the panel moves to the window edge toward the object, and its hairline runs to that edge and ends in a 9 px arrowhead pointing where the object went.
8. **Docking.** `I`, or the panel's dock button, docks the panel at the window's top right, 12 px in, where the details panel stood before; the hairline stays. The same key or button floats it again. The key does nothing while flying or while egui takes the keyboard.
9. **Not in this slice.** The memory page inspector is the next slice: each region row of the process's panel calling out its stripe on its card, which needs SPEC §15's region table and address-space strip, not yet built. Hover header lines, pinned panels, the dead zone, keeping off the legend, and panels for buses, hulls and the strata frame follow ADR-307 as each object becomes selectable.
10. **Cost.** Per frame, one projection of the object's eight corners, one ray against the towers' boxes, and the egui panel, within SPEC §4's exception for egui.

## Consequences

### Positive

- The details sit next to the tower they describe, and a reader can orbit without losing which tower they read.
- Terminals can be clicked, and their panel reads what the collector reported of that class rather than a tooltip's summary.
- The panel, its placement and its hairline are one module with tests over literal values, ready for the memory page inspector and the families that follow.

### Negative

- The panel covers part of the scene beside the object and moves with the camera; a reader who wants it still docks it.
- A tall details panel scrolls when the window is short.
- A hidden object's whole hairline is dashed, not only the hidden part.

### Neutral

- SPEC §15 now describes the details panel as floating beside its tower, docked on `I`.
- ADR-303's hover tooltips and selection brightening stay with #63.

## Alternatives Considered

- **Keep the details docked by default, joined by a hairline.** The panel stays steady, but a long line crosses the scene to it and the details stay apart from their tower; the operator's words ask for a panel that follows the element. Kept as the docked option.
- **Place the panel by the anchor point alone.** Simpler, but a tower near the camera is wider than the gap, and the panel covered its own tower.
- **A dashed segment only where the hairline passes behind geometry.** Truer, but it needs the occluder's outline on screen; dashing the whole line says the same thing at a fraction of the work.
- **Panels drawn in the world beside the object.** Tied by place, but their text scales and blurs with distance and hides behind towers.
