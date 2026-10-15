---
contract: adr/v1
kind: decision
verb: add
capability: interaction
basis:
  - operator: aaronsb
    level: directed
    said: "the reference application had the ability to view individual memory slices. that should be a second inspector window patterned after the process inspector. I believe we wrote up a spec for that behavior"
    via: session message while inspecting make preview on a live collector
  - operator: aaronsb
    level: directed
    said: "the memory page inspector previously discussed ( a ui element with callout hairlines to the geometry at hand )"
    via: "written session message, 2026-10-15, as recorded in the basis of ADR-309 (on main) and of ADR-307 (proposed, draft PR #62, https://github.com/aaronsb/procscape/pull/62, branch adr/landscape-strata, not on main)"
  - operator: aaronsb
    level: directed
    said: "this 'ui panel that has callout and follows an element in the scene for information relationship' is a convention I'd like to use consistently when inspecting objects"
    via: "written session message, 2026-10-15, the same message, as recorded in the basis of ADR-309 and of ADR-307 (draft PR #62, not on main)"
  - operator: aaronsb
    level: directed
    said: "like I said, inspiration. but not untruthful and vibey. real and honest about memory pages and connections etc"
    via: "written session message, 2026-10-15, as recorded in the basis of ADR-307 (draft PR #62, https://github.com/aaronsb/procscape/pull/62, not on main)"
  - precedent: ADR-309
  - upstream: "ADR-307, 'Inspecting any object opens a panel that follows it, tied to its geometry by hairline callouts' (status proposed; draft PR #62, https://github.com/aaronsb/procscape/pull/62, branch adr/landscape-strata, not on main). Its decision 3 anchors a region's callout to 'the centre of that region's stripe as drawn, from its slot and the stripe's place in the card, not from its share of the addresses. A merged card orders its stripes by role and mark, so a region anchors to its role's stripe; a guard region drawn as one page anchors to that thin stripe; a region in a broken card's elided middle anchors to the translucent join and the panel says it is elided'. Its decision 8 makes the page inspector 'the card's part of the process's inspector': region rows in the process's panel calling out their stripes"
  - upstream: "SPEC §15: the details panel's address-space strip and region table, neither built; the hover tooltip's fields (object, role, permissions, size, address range, file offset, resident size when the focus tier has it). SPEC §7: one card per mapped object, striped by role and mark; merged cards past 64; broken cards; guard regions drawn as one page. SPEC §3.2: the focus tier, smaps per region for the selected process"
  - evidence: "Reading of the reference application ../procinsh (read for behaviour only, no code or text copied): commits 382ee40 and b55735d (2026-10-11) added a memory inspection view. Hovering a tower picked the region at the pointer's height and opened a panel drawn in the 3D scene to the camera's right of that point, joined to it by a straight leader line. The panel paged through all of the process's regions, three 'slices' per page by default (1 to 16), each headed by its address, permissions, name and size, and showed 128 bytes read from the process's memory around the pointed-at offset, as hex or as x86-64 disassembly for executable regions; unreadable regions showed no bytes, and failed reads named the cause. Wheel and keys paged; a click pinned the panel in place. Bytes came from a server endpoint reading the target with process_vm_readv, which needs ptrace-level access. The view was removed from the reference branch feat/space-structured-layout in 950c914, with no reason recorded, and restored only on branch restore/process-memory-inspection (7706abc). ADR-100 (draft PR #62) surveys procinsh's object coverage and does not cover this view"
  - evidence: "Reading of the viewer on main at 31c9b45: cards.rs makes one card per mapped object and widens a stripe while consecutive regions repeat its role and mark, so a stripe can stand for several regions; a merged card holds one stripe per role and mark in role order (Card::gathered). tower_parts.rs sizes each stripe by its share of the card's bytes and draws a broken card's stripes in the windows 0 to 0.3 and 0.7 to 1 of its height, with a translucent join between tinted by its largest stripe. inspector/mod.rs opens one panel for the selection, anchored on the lid or a terminal's end-piece, and tests hiding against every tower's box; inspector/place.rs places it by side with hysteresis and keeps nothing else clear. select.rs picks towers and end-pieces by box. The link thread mirrors each process's regions (start, end, permissions, offset, device, inode, path id) and the path table; the main thread holds only towers' boxes. procscape-protocol carries FocusDetail with resident, proportional, swapped and anonymous bytes per region, but the collector logs a focus request as 'focus tier not built yet' and the viewer never sends one"
  - precedent: ADR-300
  - precedent: ADR-400
amends:
  - ADR-309#decision
observable:
  - "see: in procscape --demo, `select 790` (sshd) opens its panel; a click on a stripe of sshd's tower opens a second panel under it, titled with the stripe's role, object and process, with its own hairline from a dot on that stripe and a tie down the panels' edge from the lid's hairline to the stripe's"
  - "see: hovering a stripe of the selected tower outlines it in the selection colour and shows the slice's title line; a guard stripe thinner than a pixel still picks within 3 px of its centre"
  - "see: a click on a stripe of a tower over 64 cards at its layout opens a slice of every region of that role and mark in the card's address range, listed in the panel"
  - "see: `I` docks both panels as one column at the window's top right, both hairlines and the tie kept; `Esc` closes the slice panel, and a second `Esc` the selection"
  - "see: under `--conceal`, another user's slice shows positions labelled as positions in the concealed map, never as addresses"
  - "run: cargo test -p procscape inspector, for the slice anchors (stripe centre, merged role stripe, guard stripe, elided join), the slice panel's placement candidates and the tie; select, for stripe picking with the 6 px minimum; link, for a slice followed across a resize, an unmap, a fresh layout and Rearrange"
  - "run: the dev socket's `select <pid> slice <address>`, `slice none`, `hover <x> <y>` and `state` reporting the open slice, driving a headless capture of both panels"
  - "run: docs/scripts/visual-guide --check, with the inspector sheet and docs/scripts/visual-guide adr-311 drawing this record's concept sheet"
agent:
  name: claude
  model: claude-opus-5-5
status: proposed
date: 2026-10-15
deciders:
  - aaronsb
related: []
---

# ADR-311: A nested object opens a second panel, tied by hairlines to its geometry and to its parent's panel

## Summary

- **Decided:** An object that is part of an inspected object opens a second panel of the same kind as the first. The second panel has its own hairline to its own geometry and a tie to its parent's panel. It opens only while its parent is selected and closes with it. The first such object is a memory slice: a click on a stripe of the selected process's tower opens that slice's panel. The panel shows what the collector's map says about the regions the stripe stands for: addresses (or positions under `--conceal`), size, permissions, role and mark, the backing file or "anonymous", offset, device and inode. It names what the collector does not read yet. The slice panel stacks under the process's panel where it fits, and `I` docks both as one column. This changes ADR-309's one-panel rule and its decision 9, and departs from ADR-307's draft decision 8, which put region rows inside the process's panel.
- **Trades away:** A second panel covers more of the scene. Reaching a slice takes two clicks, one on the tower and one on the stripe. Resident pages, per-page detail and the memory's contents are not shown. The collector does not read the first two yet (the focus tier), and reading the contents would take privilege procscape does not hold. The region table and address-space strip inside the process's panel stay unbuilt.
- **One-way?** No. egui panels, screen-space lines and a dev route, with no wire or stored state; reversible in one session.
- **Probes:** *Confident (second):* you asked for a second window, patterned after the process inspector, for looking at one memory slice. With a tower selected, a click on one band of colour opens a second panel under the process's own, with its own thin line to that band and a short line joining the two panels. Is that the window you meant? *Not confident (contents):* the reference application's slice view showed the bytes inside the memory, as hex and as disassembly. This panel shows what the kernel's memory map says about a slice: where it is, how big, who may read, write or run it, and which file backs it. It leaves the bytes out, because reading another process's memory takes more privilege than procscape asks for. Is leaving the bytes out right for now?
- **Inversion:** One end folds a slice into its process's panel as rows: a single panel, but the slice's facts compete with the process's and sit a scroll away from the stripe. The other end gives every object a free-standing panel: each one is tied to its geometry, but a slice loses its process. The answer is a second panel of the same convention, tied to both.

## Context

ADR-309 made one convention of inspecting: the selected object's panel stands beside the object and is joined to it by a hairline that ends where the object is drawn. Its decision 9 named the memory page inspector as the next slice, as "each region row of the process's panel calling out its stripe on its card", which needs SPEC §15's region table and address-space strip, neither built. ADR-307, proposed in draft PR #62 and not on main, gives the same shape in its decision 8 and gives the anchor rules for a region's callout in its decision 3.

The operator then asked for a second inspector window, patterned after the process inspector, for viewing individual memory slices, as the reference application had. That application's view showed a few regions at a time beside the tower, each with its address, permissions, name and size, and the bytes inside them. It opened on hover and drew in the 3D scene. This record departs from ADR-307's draft decision 8 and amends ADR-309's decision 9: a slice gets a panel of its own.

What the viewer can show comes from what it already holds. The link thread mirrors every process's regions as the collector reads them from `maps`: start, end, permissions, file offset, device, inode and path. It also holds the cards and slots each tower is drawn from (SPEC §7, ADR-300). The main thread holds only the towers' boxes. The protocol defines per-region resident, proportional, swapped and anonymous bytes for the focus tier (SPEC §3.2), but the collector does not read them yet, and the viewer does not ask. Under `--conceal`, another user's map arrives with synthetic positions in place of addresses (ADR-400).

Work in flight touches this record without blocking it. Issue #71 (branch `feat/bus-inspector`) adds bus selection to the inspector. A control-panel record drafted on branch `adr/control-panel` (ADR-310 there, not on main) replaces the legend with a panel on the window's left edge, which every inspector panel must keep off. Issue #69 asks the same for the legend.

## Decision

1. **A nested object's panel is a second panel.** An object that is part of an inspected object opens a second panel of ADR-309's kind. It has the same window, title, close and dock buttons, the same placement rules, and the same hairline and hidden and out-of-view treatment. Its hairline ties it to its own geometry, and a tie joins it to its parent's panel (decision 7). It exists only under its parent. Opening it selects the parent first, and closing or replacing the parent closes it. At most one nested panel is open; a click on another part of the same parent replaces it. ADR-309 decision 1's "one panel is open at a time" becomes one panel for the selection and at most one nested panel under it. A terminal's panel still replaces its process's panel, as ADR-309 decides; whether a terminal becomes a nested panel is left to the record that next changes terminals.

2. **What a memory slice is.** A memory slice is what one stripe, as drawn, stands for (SPEC §7, `cards.rs`):
   - in an unmerged card, a run of consecutive regions of one mapped object that share a role and mark, usually one region;
   - in a merged card (a tower over 64 cards at its layout, ADR-300), every region of that role and mark in the slot's address range.

   The panel inspects that set of regions, with one region in focus: the one at the picked point where the stripe stands for one run, otherwise the set's first by address. A slice of one region is that region. For a slice of several regions, the panel says so and lists them.

3. **How it opens.** A click on a stripe of the selected tower opens that stripe's slice panel. A click on an unselected tower selects it as ADR-309 decides and opens no slice: the first click picks the process, the second the slice. A click on the selected tower's lid closes the slice panel and keeps the process's. Once SPEC §15's region table and address-space strip are built in the process's panel, a click on a row or a segment opens the same slice panel for that region, and hovering one outlines its stripe. This record does not build them. A slice never opens without its process selected: the dev route (decision 11) selects the process and opens the slice in one step.

4. **Picking and hover.** Only the selected tower's stripes are picked. The ray is tested against each stripe's box as drawn, in the tower's own coordinates. Each drawn stripe box carries its slot and stripe index, so picking needs no regions on the main thread, and the link thread turns a picked slot and stripe into its regions.
   - **Thin stripes:** a stripe drawn thinner than 6 logical pixels on screen picks across 6 pixels centred on it, measured at its distance. Where such bands overlap, the stripe whose centre is nearest the pointer wins.
   - **Broken cards:** a broken card's translucent join picks the stripe that holds the card's middle byte, since the join stands for the middle of its bytes. A stripe that lies wholly in the elided middle cannot be picked on the tower. It opens from the region table once that is built, or by the dev route.
   - **Hover:** hovering a stripe of the selected tower outlines it, 1 px in the selection colour and at least 6 px tall on screen, and shows the slice panel's title line beside the pointer. The inspected stripe keeps its outline while its panel is open.

5. **What the panel shows: only what the collector read.** Data the collector does not send is a gap, and nothing stands in for it.

   | Item | Shown as | Source |
   |---|---|---|
   | Address range | start and end in hex, for the focused region and the slice's span | existing: each region's start and end |
   | Position under `--conceal` | for another user's map, "position in the concealed map", never an address, with a note that the gaps between objects were replaced (ADR-400) | existing: the hello's raw-addresses flag and the process's users; #66 would make it explicit per process |
   | Size | binary units and bytes; for several regions, their sum and count | existing |
   | Span in 4 KiB pages | the size in units of x86-64's base page, labelled as such | existing, by arithmetic; the region's own page size is a gap (below) |
   | Permissions | `r-xp`, and spelled out: read, write, execute, private or shared | existing |
   | Role and mark | the legend's swatch and pattern, with their names | existing: the shared classifier and the mark rule |
   | Backing | the decoded path; "anonymous"; a named anonymous region's name; a pseudo-path such as `[heap]`; "file deleted since it was mapped"; the object kind (library, file, named anonymous, pseudo, anonymous) | existing: the path table and the classifier |
   | File offset, device, inode | hex offset for a file-backed region; major:minor; inode | existing |
   | Its card | "card k of n, stripe s of m"; a merged card's region count and address range; a broken card drawn shorter than its true height, and "in the elided middle" where it is; a guard region "holds no memory, drawn as one page"; a cage's reservation size | existing: the viewer's layout |
   | Resident, proportional, swapped and anonymous bytes | rows that appear once read | gap: the protocol carries them; the collector does not read `smaps` yet, and the viewer does not request focus (SPEC §3.2) |
   | Page size, clean and dirty pages, referenced, locked, huge-page eligibility, `VmFlags` | not shown | gap: not in the protocol; needs collector and protocol work |
   | Which pages are resident | not shown | gap: needs a per-page read such as `/proc/PID/pagemap`, privilege for other users' processes, and protocol work |
   | Contents, as bytes or disassembly | not shown | gap: needs ptrace-level reads of another process's memory, a protocol route, and a security decision under ADR-400 and ADR-401; this record does not take it |
   | Activity at the slice | not shown | gap: the activity probes (SPEC §2) |

   A slice of several regions adds a scrolling table with one row per region: address or position, size, permissions, offset and path. A row click moves the focus to that region. Rows are drawn only as they scroll into view. The panel's foot names its source, the map as of the link's last applied frame, and says that resident sizes are not read until the focus tier reads them.

6. **The slice's hairline and its anchor.** The hairline is ADR-309's: 1.5 px in the process's category colour, #40's leader, and a 3 px dot. Its anchor is read every frame from the geometry as drawn, by ADR-307 decision 3's rules, restated here because that record is not on main:
   - a slice anchors at the centre of its stripe as drawn, worked out from the stripe's slot and its place in the card by bytes, not from its share of the addresses. The dot sits on the stripe's face turned most toward the camera, so it lands on what is seen;
   - in a merged card, which orders its stripes by role and mark, a region anchors to the stripe of its role and mark;
   - a guard region, drawn as one page, anchors to that thin stripe, however thin it is on screen;
   - a region in a broken card's elided middle anchors to the centre of the translucent join, and the panel says it is elided. A stripe only partly elided anchors to the centre of its larger visible part.

   The anchor counts as hidden when another tower's box, or another card of its own tower, stands between the camera and it. Its own tower's box holds every stripe, so that box is not tested. A hidden anchor dashes its hairline and an anchor out of view sends the panel to the window's edge, as ADR-309 decision 7 decides.

7. **The tie to the parent's panel.** A 1.5 px tie in the same colour joins the two panels. Where the slice panel stands stacked under its parent, the tie runs along their tower-facing edges, from the point where the parent's hairline lands to the point where the slice's lands, so lid line, tie and stripe line read as one bracket. Elsewhere it is a straight line between the panels' nearest edges. The slice panel's title also names its parent, for example `code · libc.so.6 · sshd 790`. The parent's panel does not move or change when a slice opens.

8. **Placement when both are open.** The parent panel stands where ADR-309 decision 4 places it, unchanged. The slice panel tries these positions in order:
   1. stacked under the parent panel, flush with its tower-facing edge, 8 px below it;
   2. stacked above the parent panel;
   3. ADR-309's four sides of its own tower's outline, most room first.

   A position passes when:
   - it lies 12 px inside the window;
   - it keeps 8 px off the tower's outline and off the parent panel;
   - it keeps off every reserved area;
   - its hairline crosses neither panel.

   The slice panel keeps the position it last took while that position still passes, as ADR-309 holds a side. Where no position passes, it takes the first, moved inside the window. The reserved areas are the legend today (#69) and the left-edge control panel if the draft on branch `adr/control-panel` is accepted. Placement takes them as a list of rectangles to keep off, which the parent's placement uses too, so the list can grow without a new rule. Labels give way to both panels (ADR-309 decision 6).

9. **Docking.** `I`, or either panel's dock button, docks both panels as one column at the window's top right: the parent at the top and the slice panel 8 px under it, both keeping their hairlines and the tie. The column fits the window: the slice panel takes at most half the window's height and scrolls past that, and the parent's scroll area takes what is left. `I` again floats both.

10. **Lifecycle.**
    - **Closing:** selecting another process, clearing the selection, or the process exiting closes the slice panel. Its own close button closes it alone. `Esc` closes the slice panel first and the selection on the next press, which amends ADR-309 decision 1's `Esc`.
    - **Identity:** a slice is held by its focused region's start address and its stripe's role and mark, never by slot or stripe index. The link re-resolves it after each frame it applies. A region whose size or permissions change in place stays in focus, and its anchor moves to the stripe that now holds it.
    - **Unmapped:** where the focused region's start is gone, a region with the same device, inode, file offset, size and permissions, nearest the old start, counts as the same region. Otherwise the slice is unmapped. The panel says so above its last facts, its hairline runs dashed to the centre of the empty slot ADR-300 keeps, and the panel closes when that slot goes.
    - **Concealed maps:** under `--conceal`, an anonymous region's position shifts whenever an earlier region changes (#31). Such a slice may read as unmapped while the region lives on, and the panel's note says that it may.
    - **Fresh layouts:** when the tower is laid out afresh (overflow, a crowded gap, or Rearrange; ADR-300), the slice follows its region to its new slot and stripe. A tower that now merges turns the slice into the merged stripe that holds its region, with the focus kept.

11. **The dev socket.** These routes let tests and headless capture drive the slice panel:
    - `select <pid> slice <address>`, the address in hex with `0x` or in decimal and, under `--conceal`, a position, selects the process and opens the slice that holds the address. It replies with an error when no region holds the address or the region is empty.
    - `slice none` closes the slice panel.
    - `hover <x> <y>` moves the pointer to a viewport point for hover outlines and title lines.
    - `state` reports the open slice: its pid, the focused region's start, its role and mark, and its slot and stripe.
    - `click <x> <y>` on a stripe of the selected tower opens it, as a click would.

12. **Not in this record.** These stay out:
    - SPEC §15's region table, address-space strip and linked hover;
    - the row callouts from inside the process's panel that ADR-307's draft describes;
    - pinned panels;
    - the focus tier;
    - SPEC §7's expansion of the selected tower to one card per region. Under that expansion each stripe of the selected tower stands for one run of regions, and decision 2 holds unchanged.

13. **Cost.**
    - **Pointer moves:** with a tower selected, each pointer move tests one ray against that tower's stripe boxes, a few hundred at most.
    - **Applied frames:** after each frame it applies, the link re-resolves one slice by a binary search over one process's regions.
    - **Drawing:** each frame adds one anchor projection, one egui window and three line pieces, within SPEC §4's exception for egui.

The concept sheet shows a tower with both panels open, the anchor rules, picking a thin stripe, and the docked column:

![ADR-311 concept sheet: a selected tower with its process panel and a memory slice panel stacked under it, hairlines to the lid and to one stripe and a tie between the panels; the slice anchors; the pick band of a thin stripe; both panels docked](figures/ADR-311-slice-panel.svg)

## Consequences

### Positive

- A slice is read in a panel of its own beside its process's panel, both tied to the tower, so the reader can see which band of colour the facts belong to.
- The rule covers any part of an inspected object, so the next nested object needs only its geometry and its facts.
- Placement gains areas to keep off, which #69 and the control panel need anyway.
- The panel shows only facts the collector read and lists what it does not read, so it never claims more than the map says.

### Negative

- Two panels cover more of the scene than one. In a small window the slice panel may find no free position, and it then stands where it overlaps.
- A slice takes two clicks, and a stripe wholly inside a broken card's elided middle cannot be clicked on the tower until the region table exists.
- Until the focus tier lands, the panel holds static map facts, much of what SPEC §15's hover tooltip would also show.
- Under `--conceal`, an anonymous slice of another user's process can read as unmapped while the region lives on (#31).

### Neutral

- ADR-309's decision 1 (one panel, and `Esc`) and decision 9 (the shape of the next slice) are amended.
- SPEC §15 and the visual guide describe the slice panel once it is built. The inspector sheet's line on what comes next now points here.
- A bus (#71) joins two processes, so it is no process's part. Its panel is a first panel under ADR-309. A lane picked out of a trunk could be a nested object under this rule, if that work wants one.
- Showing memory contents would need its own security decision; this record leaves the way open and takes no step toward it.

## Alternatives Considered

- **Region rows inside the process's panel, each calling out its stripe** (ADR-309 decision 9; ADR-307 decision 8, draft). One panel and no new placement. Rejected because the operator asked for a second window. The process's panel is already tall enough to scroll, the rows need the region table built first, and a callout from a row deep in a scrolled list crosses the panel's other rows.
- **A free-standing slice panel, opened by one click on any tower's stripe.** One click fewer. Rejected because every tower click would then have to choose between the process and a stripe, slices of unrelated towers could be open at once, and a slice read apart from its process loses whose it is and whether its addresses are concealed.
- **The slice panel placed on its own, by room alone.** Simpler to state. Rejected because the two panels drift apart and their lines cross as the camera orbits, and the reader loses which panel belongs to which. Kept as the third position the slice panel tries.
- **The two panels on opposite sides of the tower.** Both panels keep their full height, but the reader's eye crosses the tower between them and the tie would cross the tower. Kept within the third position when the stacked ones fail.
- **The reference application's form: a panel drawn in the scene, opened on hover, paging through every region.** Rejected for the reasons ADR-309 gives against panels in the world: text there scales, blurs and hides behind towers. A panel that opens on hover changes as the pointer crosses a tower. Paging through every region belongs to the region table.
- **Showing memory contents, as the reference application did.** Rejected here. Reading another process's bytes needs ptrace-level access, which runs against SPEC §1's least privilege and ADR-400's exposure rules. Taking it would be a security decision of its own, recorded in the security domain.
