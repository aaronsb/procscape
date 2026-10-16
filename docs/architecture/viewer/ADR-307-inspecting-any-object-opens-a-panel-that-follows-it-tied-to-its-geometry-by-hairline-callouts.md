---
contract: adr/v1
kind: decision
verb: add
capability: interaction
basis:
  - operator: aaronsb
    level: directed
    said: "I'd like to rough in the object families and get them sorted. my general goal is to have enough visual vertical space to get things in without feeling crowded. this might mean spreading out instead of our more cubiod grouping shape as we bring more components in. I'm ok with your choices on shapes - I prefer geometric shapes for known things. For endpoints that go outside our environment and other network endpoints, the local gates like we described for local items and the 'tron clouds' (not drifting, but just up there) somehow with a shape that is influenced by active networks. think tetrominoe inspired geometry - reflecting the same grid alignment as our floor. doesn't have to specifically be tetris, could have more 'squares' - and network endpoints touch vertex intersections in them. so, routing of connections, objects, and hopefully, the memory page inspector previously discussed ( a ui element with callout hairlines to the geometry at hand ) this 'ui panel that has callout and follows an element in the scene for information relationship' is a convention I'd like to use consistently when inspecting objects"
    via: written session message, 2026-10-15
  - operator: aaronsb
    level: directed
    said: "like I said, inspiration. but not untruthful and vibey. real and honest about memory pages and connections etc"
    via: written session message, 2026-10-15
  - evidence: ADR-306
  - evidence: "GitHub issue #40 (open): engineering-style callouts in screen space, a hairline leader with a dot at the anchor, a short horizontal tail, an angled run at 45° or 60° and a horizontal landing under the text, 1 px in the label's colour at reduced opacity, placed by labels.rs's greedy nearest-first pass so leaders neither cross nor cover labels"
  - evidence: "The session's task list carries 'Select slice 3: page inspector with hover picking and a hairline callout'; no record of it exists in the repository yet"
  - upstream: "SPEC §15: the details panel for the selected process (egui) with its memory section, an address-space strip linked to the tower so hovering either highlights both, and a region table; hover tooltips on cards; §4: egui's per-frame work is the one exception to no allocation, bounded by what it draws"
  - evidence: "Reading of the viewer on main at c60cc8c: labels.rs place() sorts label slots nearest first and drops any whose rectangle overlaps one already placed (lines 88-106); it never tests a leader for crossings and has nothing it may not drop. cards.rs orders a merged card's stripes by role (line 151) and draws a guard region as one page (lines 167-171); a broken card elides its middle. legend.rs paints its panel in inline colours, fill rgba(3, 9, 14, 200) and edge #1c3c4c (lines 162-164)"
  - precedent: ADR-303
  - precedent: ADR-304
observable:
  - "see: clicking a card, a bus, a terminal, an endpoint at a cloud's vertex or a device node opens a panel beside it, joined to the clicked spot by a hairline; orbiting the camera keeps the panel beside the object and the hairline on the spot"
  - "see: in the selected process's memory section, hovering a region row draws a hairline from the row to that region's place on its card; the card and the row highlight together"
  - "see: an object behind a tower keeps its panel, and the hairline's hidden part is dashed"
  - "see: a pinned panel stays while another object is clicked; a fifth pin unpins the oldest"
  - "see: an object that leaves the screen sends its panel to the nearest edge, its hairline ending in an arrowhead pointing where it went"
agent:
  name: claude
  model: claude-opus-5-5
status: accepted
date: 2026-10-15
deciders:
  - aaronsb
related: []
amends:
  - ADR-303#decision
considered:
  - operator: advisor
    said: "Yes, as proposed, for every object including the memory page inspector, with each callout ending where the thing is actually drawn."
    via: skeptic subagent (claude-opus-5-5) as advisor during the operator's overnight /goal run, 2026-10-15, judging the operator's quoted intent
    covers: [follow]
  - operator: advisor
    said: "Provisional: float the process inspector beside its tower like every other inspector, with docking one action away."
    via: skeptic subagent (claude-opus-5-5) as advisor during the operator's overnight /goal run, 2026-10-15, judging the operator's quoted intent
    covers: [dock]
  - operator: aaronsb
    said: "I reviewed the docs focusing mostly on the diagrams. In particular adr 307 was the most useful. They captured my intentions quite well, since a lot of this was discussed in previous sessions. Id say accept."
    via: "session message, 2026-10-15, after the operator read the draft records remotely, focusing on their diagrams; it answers the reading list of ADR-314, ADR-312, ADR-310 and ADR-304 to ADR-307 (PRs #99, #85, #74 and #62)"
  - operator: aaronsb
    said: "All on the reading list (Recommended)"
    via: "the operator's choice in a session question, 2026-10-15, 'Which records should I accept?', over 'Only the #62 strata set (304–307)'. The option labels and descriptions were written by the agent; the chosen one read: 'ADR-314 routing, ADR-312 camera/walk, ADR-310 control panel, and ADR-304–307 strata/catalog/inspector (#62). Merge each PR; close the ramp-sheet PR #75 as superseded by ADR-314.' The operator was remote"
---

# ADR-307: Inspecting any object opens a panel that follows it, tied to its geometry by hairline callouts

## Summary

- **Decided:** Inspecting any object, of any type, opens one kind of panel: a card in screen space that stays beside the object as the camera moves, joined to the exact geometry it describes by hairline callouts in #40's shape. Hover shows the panel's first line with its callout; a click opens the whole panel. One panel follows the last clicked object; up to four more can be pinned, and any panel can dock to the window's side and keep its callout. The process details panel becomes the process's inspector, docked by default, and the memory page inspector is its card-level part: each region row or strip segment calls out its place on the card. What each panel shows per object type is in ADR-305's inspect field.
- **Trades away:** Panels cover part of the scene near what is inspected; callouts and following panels add egui work every frame; the details panel's fixed place becomes one docking option among others.
- **One-way?** No. egui panels and screen-space lines, with no wire or stored state; reversible in one session.
- **Probes:** *Confident (follow):* you asked for a panel that follows an element and calls out to its geometry, used for every object; is a card that stays beside what you clicked, with a thin leader line to the exact card, bus, endpoint or device, that convention, the memory page inspector included? *Not confident (dock):* today the process details sit docked at the side of the window; should they stay docked by default with a leader line to the tower, or float beside the tower like every other inspector?
- **Inversion:** Between one fixed panel for whatever is selected (stable, but far from the object it describes) and text drawn on the geometry itself (close, but with no room). The answer keeps a panel's room and puts it beside the object, tied to it by a line.

## Context

SPEC §15 has a details panel for the selected process, docked at the side, and hover tooltips on cards. ADR-304 and ADR-305 add a dozen object types across six strata, each with facts to read up close. The operator asked for one convention for all of them: a "ui panel that has callout and follows an element in the scene for information relationship", the same one planned for the memory page inspector.

Two precedents shape it. Issue #40 proposes engineering-style callouts in screen space. The knowledge-graph front end's node inspector is a card with a pointer that follows its node, with collapsible sections and label-left, value-right rows (ADR-306).

## Decision

1. **One inspector for every object.** A click on any pickable object (a card, a tower, a bus, a beam, a terminal, an endpoint, a cloud, a gate, a dais, a core, a device node, a slab of storage or firmware) opens its inspector. Hover shows the inspector's header line and its main callout, without opening it. Selection still brightens the object and its relations as SPEC §15 and ADR-306's hover tiers describe.
2. **What a panel holds.** A header with the object's legend icon, its name or label, and its stratum; then fact rows, label on the left and value on the right; then its relations as rows, each a link that inspects the object at its other end; then a source line naming the read behind the facts and when it was last read, and saying "inferred" or "not read" where ADR-304's honesty rule requires. Sections collapse. ADR-305 lists the facts and relations per family.
3. **Callouts.** A callout is #40's leader: a dot on the anchor, a short horizontal tail, a run at 45° or 60°, and a landing under the panel's header, 1 px in the object's colour at reduced opacity. Each object type has one anchor point, read every frame from the geometry as drawn:
   - a card: the centre of its face nearest the camera, at its own height in the tower;
   - a region in a card (the page inspector): the centre of that region's stripe as drawn, from its slot and the stripe's place in the card, not from its share of the addresses. A merged card orders its stripes by role and mark, so a region anchors to its role's stripe; a guard region drawn as one page anchors to that thin stripe; a region in a broken card's elided middle anchors to the translucent join and the panel says it is elided;
   - a bus or beam: the point on its centreline nearest the click, and for a trunk lane, that lane's centre;
   - an endpoint: the cloud vertex it sits on; a cloud: the centre of its oldest square;
   - a terminal, device node, core or gate: the top vertex or top face centre of its shape;
   - a dais or slab: the corner of its top face nearest the camera.

   A row in the panel can carry its own callout to its own geometry (a relation row to the bus it names, a region row to its stripe) while hovered, and at most eight row callouts show at once.
4. **Following.** The panel stands in screen space beside its anchor's projection, on the side with the most free room, at a fixed distance of about 40 px. It moves with the anchor, and holds still while the anchor stays inside a dead zone around its last position, so orbiting does not make it shake. It never covers its own anchor and is clamped inside the window. Panels, callouts and labels share one placement pass, which is new work in labels.rs: today its `place()` drops any label that overlaps one already placed and tests nothing else. The pass places open panels first, which it may move but never drop, then labels around them nearest first, and gains a test that drops a label whose rectangle a leader crosses and moves a panel whose leader would cross another's (#40).
5. **Occlusion and leaving the view.** Where the anchor is hidden behind geometry, the panel stays and the callout's hidden part is dashed, as ADR-303 draws what exists out of sight. Where the anchor leaves the window or goes behind the camera, the panel moves to the nearest window edge and its callout ends in an arrowhead pointing where the object went.
6. **What changes in ADR-303.** Its decision 8 is amended: a click on a terminal opens that terminal's inspector and selects its process; the gateway is gone (ADR-304), and a gate opens its own inspector. Its decision 9's Sockets section becomes a section of the process's inspector, with the same rows.

7. **How many.** One panel follows the last clicked object; a click elsewhere replaces it, and `Esc` or a click on empty floor closes it. A pin keeps a panel open; at most four are pinned, and a fifth pin unpins the oldest. Any panel can dock to the window's side, where it keeps its callout. The process's inspector is the details panel of SPEC §15, docked by default, with its contents unchanged.
8. **The page inspector is the card's part of the process's inspector.** Hovering a region row, a segment of the address-space strip or a card in the tower draws a callout from the row to the region's stripe as drawn (decision 3), and highlights all three; clicking pins that region's row. The strip and the region table are SPEC §15's and are not yet built.
9. **Style.** The panel takes the knowledge-graph inspector's form (ADR-306 §4): a card 280 to 400 px wide with collapsible sections and label-left rows, which in that front end follows its node's world position every frame. It takes the legend's panel colours as legend.rs paints them inline (fill rgba(3, 9, 14, 200), edge `#1c3c4c`) and the legend's text sizes, and the callout replaces that inspector's pointer. Steel, `#9aa6b2`, is the concept sheets' tone for ADR-303's gateway, not a viewer constant yet.

The concept sheet shows two panels following their objects, the callout's parts, following, hiding and leaving the view, and the page inspector:

   ![ADR-307 concept sheet: panels following a card and an endpoint, the callout, the dead zone, a hidden anchor and an off-screen one, and the page inspector](figures/ADR-307-inspector.svg)

10. **Cost.** egui work per frame, within SPEC §4's exception, bounded by five panels and eight row callouts each; anchors are read from geometry the viewer already holds.

## Consequences

### Positive

- Every object type is read the same way, so a new family in ADR-305 needs only its facts and its anchor.
- The memory page inspector, the process details and every new object share one panel and one callout.
- A panel stays tied to its object while the camera moves, so a reader can orbit without losing what they are reading.

### Negative

- Panels cover the scene near the object; with four pinned, a busy view crowds.
- A panel moving with its anchor is harder to read during fast camera moves; the dead zone trades exactness for stillness.
- Callouts join labels in labels.rs's placement pass, which grows with the panels and rows open.

### Neutral

- SPEC §15 gains the inspector and its rules; its details panel keeps its contents and becomes the docked process inspector.
- #40's callout shape is settled here for inspectors; its use for crowded labels and route names follows the same shape.
- Hover tooltips on cards become the inspector's header line.

## Alternatives Considered

- **One fixed side panel for whatever is selected** (SPEC §15 as it stands, extended to every type). Stable and simple, but far from the object and with nothing tying the two.
- **Panels drawn in the scene,** as depth-tested billboards beside their object (the knowledge-graph front end's labels). Tied to the object by place, but their text scales and blurs with distance and they hide behind towers.
- **Tooltips only.** Close to the object, but gone when the pointer moves, and too small for a process's memory section.
- **One panel per neighbour opened automatically** when an object is inspected. Shows relations at once, but crowds the view and duplicates the relation rows.

## Revisions

- 2026-10-15, at acceptance: while this record waited in draft, part of its convention reached main through two later records, both accepted. The decision above stays as written.
  - **ADR-309** decided and built the first slice. A selected tower's panel (the process's details) and a clicked terminal's panel stand beside their object in screen space, joined by #40's hairline to the geometry as drawn (decisions 1, 3 and 4, for those two objects). A hidden anchor's hairline is dashed, and an object out of view leaves its panel at the window's edge with an arrowhead (decision 5). A click on a terminal selects its process and opens the terminal's panel (decision 6's change to ADR-303). Panels are placed before labels, and `I` or the panel's button docks it at the window's top right, where it keeps its hairline (parts of decisions 4 and 7). ADR-309 floats the process's panel by default, where decision 7 docks it.
  - **ADR-311** decided three panel slots, process, memory and bus, in place of decision 7's one following panel. It built the bus panel: any bus segment can be clicked, its panel stands alone with a hairline to the clicked point (decision 3's bus anchor), and a segment carrying many buses lists them. Its memory slot, a panel of its own tied to its stripe and to the process's panel, departs from decision 8's region rows inside the process's panel, and is not built.
  - **Not built under any record:** hover header lines, pinned panels, the dead zone, row callouts, the source line, and panels for every other object family (parts of decisions 1, 2, 4 and 7).
- 2026-10-15, figure redrawn (PR #101): the beam this record's figure shows a callout on borrows the visual guide's beam path, which ADR-304's revision of the same date corrects to turn into +z before the climb. The figure now draws that path; nothing in this decision changes.
