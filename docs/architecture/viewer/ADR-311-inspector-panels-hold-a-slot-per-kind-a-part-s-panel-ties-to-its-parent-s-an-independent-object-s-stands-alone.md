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
    said: "also, another inspector panel is necessary; which makes three: the first is our process, the second is memory, the third will be bus"
    via: operator direction in the session, relayed verbatim by the coordinating session
  - operator: aaronsb
    level: directed
    said: "Yes, all three at once (Recommended)"
    via: "session question 'With three inspector panels (process, memory, bus), can a bus panel be open at the same time as a process panel?'; chosen option's description: 'Each panel has its own slot. Clicking a bus opens the bus panel and leaves the process (and memory) panels open, so you can follow a connection from a process you're inspecting.'; rejected: 'Bus replaces process'; option labels were agent-written"
  - operator: aaronsb
    level: directed
    said: "I need to be able to click on any bus line and understand it. if the bus line is aggregated then we can aggregate that in the bus inspector, possibly by window shade and allow a user to enter a filter term (just simple text match) to reduce the clutter of the list in the panel."
    via: operator direction in the session, relayed verbatim by the coordinating session
  - operator: aaronsb
    level: directed
    said: "let's make it also so when a bus is selected, we highlight that bus with a change in it's color. this way the entire bus path is visually recognizable"
    via: operator direction in the session, relayed verbatim by the coordinating session
  - operator: aaronsb
    level: directed
    said: "Bytes are essential"
    via: "session question on this record's not-confident probe (contents): whether the slice panel should leave the memory's bytes out for now; chosen option's description: 'The slice panel should show contents in its first slice; needs a security decision first.'; rejected: 'Leave bytes out for now (Recommended)', 'Plan for bytes later'; option labels were agent-written"
  - operator: aaronsb
    level: directed
    said: "No disassembly"
    via: "session question on disassembly of executable slices, which needs an x86-64 decoder crate the workspace lacks; rejected: 'Hex first; evaluate a crate later', 'Evaluate now'; option labels were agent-written"
  - operator: aaronsb
    level: directed
    said: "Drop it until page size is read"
    via: "session question on the slice panel's 'span in 4 KiB pages' line; rejected: 'Keep, labelled as 4 KiB pages'; option labels were agent-written"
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
  - precedent: ADR-402
  - upstream: "ADR-307, 'Inspecting any object opens a panel that follows it, tied to its geometry by hairline callouts' (status proposed; draft PR #62, https://github.com/aaronsb/procscape/pull/62, branch adr/landscape-strata, not on main). Its decision 3 anchors a region's callout to 'the centre of that region's stripe as drawn, from its slot and the stripe's place in the card, not from its share of the addresses. A merged card orders its stripes by role and mark, so a region anchors to its role's stripe; a guard region drawn as one page anchors to that thin stripe; a region in a broken card's elided middle anchors to the translucent join and the panel says it is elided', and a bus's to 'the point on its centreline nearest the click, and for a trunk lane, that lane's centre'. Its decision 8 makes the page inspector 'the card's part of the process's inspector': region rows in the process's panel calling out their stripes"
  - upstream: "ADR-310, the control panel of window shades (status proposed; draft PR #74, https://github.com/aaronsb/procscape/pull/74, branch adr/control-panel, not on main): collapsible sections in a panel on the window's left edge. This record uses the same idiom inside the bus panel without depending on that record"
  - upstream: "GitHub issue #71 (open), 'viewer: the inspector inspects a bus', in progress on branch feat/bus-inspector, not on main: clicking a bus selects it, its panel shows both ends, the kind, a pipe's direction and whether it is inferred, and on a trunk lists the buses the clicked segment carries; the anchor sits where the bus was clicked"
  - upstream: "SPEC §15: the details panel's address-space strip and region table, neither built; the hover tooltip's fields. SPEC §7: one card per mapped object, striped by role and mark; merged cards past 64; broken cards; guard regions drawn as one page. SPEC §9: buses as swept bands, trunks ruled into lanes. SPEC §3.2: the focus tier"
  - evidence: "Reading of the reference application ../procinsh (read for behaviour only, no code or text copied): commits 382ee40 and b55735d (2026-10-11) added a memory inspection view. Hovering a tower picked the region at the pointer's height and opened a panel drawn in the 3D scene to the camera's right of that point, joined to it by a straight leader line. The panel paged through all of the process's regions, three 'slices' per page by default (1 to 16), each headed by its address, permissions, name and size, and showed 128 bytes read from the process's memory around the pointed-at offset, as hex or as x86-64 disassembly for executable regions; unreadable regions showed no bytes, and failed reads named the cause. Wheel and keys paged; a click pinned the panel in place. Bytes came from a server endpoint reading the target with process_vm_readv, which needs ptrace-level access. The view was removed from the reference branch feat/space-structured-layout in 950c914, with no reason recorded, and restored only on branch restore/process-memory-inspection (7706abc). ADR-100 (draft PR #62) surveys procinsh's object coverage and does not cover this view"
  - evidence: "Reading of the viewer on main at 31c9b45: cards.rs makes one card per mapped object and widens a stripe while consecutive regions repeat its role and mark, so a stripe can stand for several regions; a merged card holds one stripe per role and mark in role order (Card::gathered). tower_parts.rs sizes each stripe by its share of the card's bytes and draws a broken card's stripes in the windows 0 to 0.3 and 0.7 to 1 of its height, with a translucent join between tinted by its largest stripe. inspector/mod.rs opens one panel for the selection, anchored on the lid or a terminal's end-piece; inspector/place.rs places it by side with hysteresis and keeps nothing else clear. select.rs picks towers and end-pieces by box; buses cannot be picked. routes/mod.rs gives each relation one Strand whose counts say how many buses each segment carries, and buses.rs draws the bands of each kind and category as one mesh, a trunk ruled into lanes by the shader. The link thread mirrors each process's regions and every relation; the main thread holds only drawn geometry. The workspace has no x86-64 instruction decoder among its dependencies (Cargo.lock)"
  - precedent: ADR-300
  - precedent: ADR-400
amends:
  - ADR-309#decision
observable:
  - "see: in procscape --demo, `select 790` (sshd) opens its panel; a click on a stripe of sshd's tower opens the memory panel under it, titled with the stripe's role, object and process, with its own hairline from a dot on that stripe and a tie down the panels' edge from the lid's hairline to the stripe's"
  - "see: a click on a bus while sshd is selected opens the bus panel beside the bus and leaves sshd's process and memory panels open; the bus turns the selection colour along its whole route, and the end that is sshd is marked in the bus panel"
  - "see: a click on a trunk lists every bus it carries in collapsible sections by kind with counts, all of them in the selection colour; typing part of a process name in the filter narrows the list, the headers showing matched and total counts; choosing one entry leaves only that bus coloured and shows its details"
  - "see: hovering a stripe of the selected tower outlines it in the selection colour and shows the slice's title line; a guard stripe thinner than a pixel still picks within 3 px of its centre"
  - "see: with a privileged collector that started this viewer (ADR-402), the memory panel shows 128 bytes of any process as hex and ASCII from the region's start, with previous and next, and says plainly that any process can be read; started unprivileged, it shows bytes where the kernel allows and says the kernel refused elsewhere; under `--conceal`, it says contents are withheld"
  - "see: `I` docks the open panels as one column at the window's top right, process, memory, bus from the top, every hairline and the tie kept; `Esc` closes the memory panel, then the bus panel, then the selection"
  - "run: cargo test -p procscape inspector, for the slice anchors (stripe centre, merged role stripe, guard stripe, elided join), the three slots' placement order and fallbacks, the tie, the docked column's heights and the Esc order; select, for stripe and bus picking with the 6 px minimum; link, for a slice followed across a resize, an unmap, a fresh layout and Rearrange, and a bus panel's list as relations end"
  - "run: the dev socket's `select <pid> slice <address>`, `slice none`, `bus <pid> <pid> <kind>`, `bus none`, `hover <x> <y>` and `state` reporting every open slot, driving a headless capture of all three panels"
  - "run: docs/scripts/visual-guide --check, with the inspector sheet and docs/scripts/visual-guide adr-311 drawing this record's concept sheet"
agent:
  name: claude
  model: claude-opus-5-5
considered:
  - operator: aaronsb
    said: "Bytes are essential"
    via: "session question on ADR-311's not-confident probe: 'The reference app's slice view showed the actual bytes in memory (hex / disassembly), which needs ptrace-level privilege. ADR-311's panel shows what the kernel's memory map says about the slice (address, size, permissions, backing file, role) and leaves the bytes out. Is that right for now?'; chosen option's description: 'The slice panel should show contents in its first slice; needs a security decision first.'; rejected: 'Leave bytes out for now (Recommended)', 'Plan for bytes later'; option labels were agent-written"
    covers: [contents]
  - operator: aaronsb
    said: "Two clicks: tower, then stripe"
    via: "session question on how a slice panel opens; rejected: 'One click on any stripe'; option labels were agent-written"
  - operator: aaronsb
    said: "Slice first, then selection"
    via: "session question on what Esc closes while a slice panel is open; rejected: 'Esc clears everything'; option labels were agent-written"
  - operator: aaronsb
    said: "Drop it until page size is read"
    via: "session question on the slice panel's 'span in 4 KiB pages' line; rejected: 'Keep, labelled as 4 KiB pages'; option labels were agent-written"
  - operator: aaronsb
    said: "also, another inspector panel is necessary; which makes three: the first is our process, the second is memory, the third will be bus"
    via: operator direction in the session, relayed verbatim by the coordinating session
  - operator: aaronsb
    said: "Yes, all three at once (Recommended)"
    via: "session question 'With three inspector panels (process, memory, bus), can a bus panel be open at the same time as a process panel?'; chosen option's description: 'Each panel has its own slot. Clicking a bus opens the bus panel and leaves the process (and memory) panels open, so you can follow a connection from a process you're inspecting.'; rejected: 'Bus replaces process'; option labels were agent-written"
  - operator: aaronsb
    said: "I need to be able to click on any bus line and understand it. if the bus line is aggregated then we can aggregate that in the bus inspector, possibly by window shade and allow a user to enter a filter term (just simple text match) to reduce the clutter of the list in the panel."
    via: operator direction in the session, relayed verbatim by the coordinating session
  - operator: aaronsb
    said: "let's make it also so when a bus is selected, we highlight that bus with a change in it's color. this way the entire bus path is visually recognizable"
    via: operator direction in the session, relayed verbatim by the coordinating session
  - operator: aaronsb
    said: "No disassembly"
    via: "session question on disassembly of executable slices, which needs an x86-64 decoder crate the workspace lacks; rejected: 'Hex first; evaluate a crate later', 'Evaluate now'; option labels were agent-written"
  - operator: aaronsb
    said: "lets accept adr-311. I like the visual layout proposed in the image. adr-402 captures what we discussed and my intentions. adr-309 is also accepted"
    via: session message after reading the record and its sheet
    covers: [second]
status: accepted
date: 2026-10-15
deciders:
  - aaronsb
related: []
---

# ADR-311: Inspector panels hold a slot per kind: a part's panel ties to its parent's, an independent object's stands alone

## Summary

- **Decided:** The inspector holds three panels at once, one per slot.
  - **Process:** the selected process, or one of its terminals, as ADR-309 decides.
  - **Memory:** a memory slice, the part of the selected process's tower that one stripe stands for. It is tied by its own hairline to its stripe and by a tie to the process's panel, and opens only under its process.
  - **Bus:** a bus, independent of the process selection. It has its own hairline to the clicked point and no tie.

  The general rule: a part's panel ties to its parent's, and an independent object's panel stands alone. The memory panel shows what the collector's map says of the slice, and its contents as hex where the collector may read them (ADR-402); otherwise it says why it cannot. Any bus segment can be clicked. A segment carrying many buses lists them in collapsible sections with a text filter. The chosen bus changes colour along its whole route. The three panels claim room in that order, dock as one column in that order, and `Esc` closes memory, then bus, then the selection. This amends ADR-309's one-panel rule and its decision 9, and departs from ADR-307's draft decision 8, which put region rows inside the process's panel.
- **Trades away:**
  - **Screen space:** up to three panels cover more of the scene, and room-finding for three can fail in a small window.
  - **Clicks:** reaching a slice takes two clicks, one on the tower and one on the stripe.
  - **Exposure:** contents of most processes need a collector started privileged, which then reads any process its privilege reaches, root's included, and serves its whole view, memory included, only to the viewer it was started for (ADR-402).
  - **Pages and disassembly:** page counts wait for the collector to read the page size. Contents are hex and ASCII only; the operator declined disassembly.
- **One-way?** No. egui panels, screen-space lines, a colour change and dev routes; the memory reads are ADR-402's and reversible too.
- **Probes:**
  - *Confident (second):* you asked for a second window, patterned after the process inspector, for looking at one memory slice. With a tower selected, a click on one band of colour opens a second panel under the process's own, with its own thin line to that band and a short line joining the two panels. Is that the window you meant?
  - *Not confident (contents):* this asked whether the panel should leave the memory's bytes out. The operator answered "Bytes are essential". The panel now shows them under ADR-402's conditions, and says why when it cannot.
- **Inversion:** One end is ADR-309's single panel, replaced by every click: steady, but a reader following a connection loses the process. The other end opens a panel per click, unbounded and unrelated. The answer is a fixed slot per kind, a part's panel tied to its parent's, an independent object's panel standing alone.

## Context

ADR-309 made one convention of inspecting: the selected object's panel stands beside the object and is joined to it by a hairline that ends where the object is drawn. One panel is open at a time. Its decision 9 named the memory page inspector as the next slice, as region rows of the process's panel calling out their stripes, which needs SPEC §15's region table and address-space strip, neither built. ADR-307, proposed in draft PR #62 and not on main, gives the same shape in its decision 8, and gives the anchors for a region's and a bus's callout in its decision 3.

The operator asked instead for a second inspector window, patterned after the process inspector, for viewing individual memory slices, as the reference application had. Then for a third, for buses, open alongside the other two, so a connection can be followed from a process being read. The bus panel must make any bus line understandable when clicked, including a trunk that carries many. It gathers them in collapsible sections with a simple text filter, and the selected bus changes colour along its whole path. The operator also answered that the memory's bytes are essential, and that a page count waits until the page size is read.

The reference application's slice view showed a few regions beside the tower, each with its address, permissions, name and size, and 128 bytes read from the process's memory as hex or disassembly. Reading those bytes needs ptrace-level access; ADR-402 decides when the collector may do it.

The viewer already holds what the panels show, apart from contents. The link thread mirrors every process's regions (start, end, permissions, file offset, device, inode, path) and every relation (its ends, kind, object count and whether it is inferred). Routing records, for each relation's strand, how many buses each segment carries. The protocol defines per-region resident sizes for the focus tier (SPEC §3.2), but the collector does not read them yet. Under `--conceal`, another user's map arrives with synthetic positions in place of addresses (ADR-400).

Work in flight touches this record without blocking it. Bus selection (#71) is being built as its own slot beside the process's panel, on branch `feat/bus-inspector`, not on main. The control-panel draft (ADR-310, PR #74, not on main) replaces the legend with a panel on the window's left edge and introduces window shades; every inspector panel must keep off it, as #69 asks for the legend.

## Decision

1. **Slots.** The inspector holds one panel per slot, each of ADR-309's kind: the same window, title, close and dock buttons, the same hairline, and the same hidden and out-of-view treatment.
   - **Process:** the selected process's panel, or its terminal's, as ADR-309 decides.
   - **Memory:** a part of the selected process, its memory slice. A part's panel ties to its parent's (decision 8). It exists only under its parent: opening it selects the parent first, and closing or replacing the parent closes it.
   - **Bus:** an object independent of the process selection. Its panel stands alone, with no tie, and selecting or clearing a process leaves it open.

   A click on another object of a slot's kind replaces that slot's panel and leaves the others. ADR-309 decision 1's "one panel is open at a time" becomes one panel per slot. A later kind of object takes a slot by the same test: a part of an inspected object nests under it, and anything else stands alone.

2. **What a memory slice is.** A memory slice is what one stripe, as drawn, stands for (SPEC §7, `cards.rs`):
   - in an unmerged card, a run of consecutive regions of one mapped object that share a role and mark, usually one region;
   - in a merged card (a tower over 64 cards at its layout, ADR-300), every region of that role and mark in the slot's address range.

   The panel inspects that set, with one region in focus: the one at the picked point where the stripe stands for one run, otherwise the set's first by address. For a slice of several regions, the panel says so and lists them.

3. **How panels open.**
   - **Memory:** a click on a stripe of the selected tower opens that stripe's memory panel. A click on an unselected tower selects it as ADR-309 decides and opens no slice: the first click picks the process, the second the slice. A click on the selected tower's lid closes the memory panel and keeps the process's. Once SPEC §15's region table and strip are built, a row or segment opens the same panel. A slice never opens without its process selected; the dev route selects both in one step.
   - **Bus:** a click on any drawn bus segment opens the bus panel for what that segment carries. The process and memory panels stay as they are.
   - **Floor:** a click on empty floor closes every panel, as ADR-309's click on the floor clears the selection.

4. **Picking and hover.** Picks the ray enters first win among towers, terminal end-pieces, the selected tower's stripes and bus segments.
   - **Stripes:** only the selected tower's stripes are picked, against each stripe's box as drawn. Each drawn stripe box carries its slot and stripe index, and the link thread turns them into regions.
   - **Bus segments:** every drawn bus segment is pickable, a single band or a trunk, against the band's swept boxes.
   - **Thin targets:** a stripe or band drawn thinner than 6 logical pixels on screen picks across 6 pixels centred on it, measured at its distance. Where such bands overlap, the one whose centre is nearest the pointer wins.
   - **Broken cards:** a broken card's translucent join picks the stripe that holds the card's middle byte. A stripe that lies wholly in the elided middle cannot be picked on the tower; it opens from the region table once built, or by the dev route.
   - **Hover:** hovering a stripe of the selected tower outlines it, 1 px in the selection colour and at least 6 px tall on screen, and shows the memory panel's title line beside the pointer. The inspected stripe keeps its outline while its panel is open.

5. **What the memory panel shows: only what the collector read.** Data the collector does not send is a gap, and nothing stands in for it.

   | Item | Shown as | Source |
   |---|---|---|
   | Address range | start and end in hex, for the focused region and the slice's span | existing |
   | Position under `--conceal` | for another user's map, "position in the concealed map", never an address (ADR-400) | existing; #66 would make it explicit per process |
   | Size | binary units and exact bytes; for several regions, their sum and count | existing |
   | Permissions | `r-xp`, and spelled out | existing |
   | Role and mark | the legend's swatch and pattern, with their names | existing |
   | Backing | the decoded path; "anonymous"; a named anonymous region's name; a pseudo-path; "file deleted since it was mapped"; the object kind | existing |
   | File offset, device, inode | hex offset; major:minor; inode | existing |
   | Its card | "card k of n, stripe s of m"; a merged card's count and range; "in the elided middle" for a broken card; a guard "holds no memory, drawn as one page"; a cage's reservation | existing: the viewer's layout |
   | Contents | decision 6 | read on demand under ADR-402 |
   | Resident, proportional, swapped and anonymous bytes | rows that appear once read | gap: in the protocol, not read by the collector yet (SPEC §3.2) |
   | Page size and page counts | not shown | gap: needs the kernel's page size per region (`smaps` `KernelPageSize`) in the protocol |
   | Dirty, referenced, locked, huge-page eligibility, `VmFlags`, which pages are resident | not shown | gap: not in the protocol; collector and protocol work |
   | Activity at the slice | not shown | gap: the activity probes (SPEC §2) |

   A slice of several regions adds a scrolling table, one row per region: address or position, size, permissions, offset and path. A row click moves the focus. The panel's foot names its source, the map as of the link's last applied frame.

6. **Contents.** The memory panel shows the focused region's memory, read on demand as ADR-402 decides.
   - **Window:** 128 bytes from the focused region's start, with previous and next moving 128 bytes within the region, never past either end. Each move is one request. Nothing is read until the panel is open, and nothing is read again on a timer. A "read again" button re-reads the window shown, and the panel says when the bytes were read.
   - **Display:** as hex, 16 bytes a row, with each row's offset into the region and its printable ASCII beside it. Where a read stops short at a page that cannot be read, the panel shows the bytes it got and says where and why it stopped.
   - **Withheld:** when contents are withheld, the panel says why in one line, from the collector's reason:
     - (a viewer that reaches a privileged collector by path, not as the viewer it started, receives nothing at all until it gives the collector's per-launch code, ADR-402; the link says so before any panel opens)
     - the kernel refused for lack of privilege;
     - `--conceal`;
     - the region cannot be read: no read permission, a guard, a kernel page, a device or other special mapping;
     - the region changed or the process exited.

     Nothing stands in for missing bytes.
   - **Holding:** the viewer holds the bytes of the window on screen only. It drops them when the window moves or the panel closes, and never writes them to a capture (SPEC §11) or a log.
   - **No disassembly:** executable slices show hex and ASCII like any other. The operator declined disassembly, so no decoder dependency is added.
   - **Reach:** `Hello` says what reading is available, unprivileged, privileged or withheld under `--conceal`, so the panel can say what is missing before a read. Under a privileged collector the panel says plainly that any process can be read, root's and other users' included.

7. **The bus panel.**
   - **Single bus:** a segment carrying one bus shows that bus's details directly:
     - each end's name and PID;
     - the kind;
     - a pipe's direction, writer to reader;
     - how many kernel objects the relation stands for;
     - whether it is confirmed or inferred (ADR-200's candidate).
   - **Aggregated segment:** a segment carrying several buses, a trunk or a bundled stretch, lists them in collapsible sections, one per kind, each header with its count. This is the window-shade idiom of the control-panel draft (ADR-310, PR #74), used here without depending on it.
   - **Filter:** a text field at the top narrows the list by case-insensitive substring match over each entry's text (its ends' names and PIDs and its kind), and the section headers then show matched and total counts.
   - **Choosing:** choosing an entry shows that bus's details under the list. It does not change the process selection; a click on an end's name selects that process.
   - **Ends:** an end that is the selected process is marked in the panel, in the selection colour. There is no extra hairline.
   - **Missing data:** per-object detail, such as descriptors, inodes and socket addresses, is not sent (ADR-200), and traffic waits for the activity probes; the panel shows neither.

8. **Highlight of a selected bus.** A selected bus changes colour along its entire route: it is drawn in the selection colour, its pattern in a darker tone of it, from port to port across floors.
   - **Trunks:** inside a trunk, only its own lane changes colour, where the trunk's lane ruling places it; where the ruling cannot place it, the trunk keeps its colour along that stretch.
   - **Aggregated clicks:** a click on an aggregated segment colours every bus that segment carries until one entry is chosen. Choosing narrows the colour to that bus.
   - **Deselecting:** closing the bus panel restores every colour.

9. **Hairlines, anchors and the tie.** Every hairline is ADR-309's (1.5 px, #40's leader, a 3 px dot). The process and memory hairlines are in the process's category colour, and the bus's in its own. Anchors are read every frame from the geometry as drawn, by ADR-307 decision 3's rules, restated here because that record is not on main:
   - **Slice:** a slice anchors at the centre of its stripe as drawn, from its slot and its place in the card by bytes, not its share of the addresses. The dot sits on the stripe's face turned most toward the camera.
   - **Merged card:** a region anchors to the stripe of its role and mark.
   - **Guard region:** drawn as one page, it anchors to that thin stripe.
   - **Elided middle:** a region in a broken card's elided middle anchors to the centre of the join, and the panel says it is elided. A partly elided stripe anchors to the centre of its larger visible part.
   - **Bus:** a bus anchors at the point on its centreline nearest the click, on the chosen bus's lane in a trunk once one is chosen.

   A slice's anchor counts as hidden when another tower's box, or another card of its own tower, stands between it and the camera. A bus's counts as hidden when a tower's box does.

   The tie joins the memory panel to its parent's. It is a 1.5 px line in the process's colour from where the process hairline lands to where the memory hairline lands, down their tower-facing edges where the panels are stacked, and otherwise straight between their nearest edges. The memory panel's title names its process, for example `code · libc.so.6 · sshd 790`.

10. **Placement.** The panels claim room in slot order: process, then memory, then bus. The order goes from the panel the others depend on to the one that moves with each click. Each later panel keeps off the panels already placed, and every panel keeps off the reserved areas: the legend today (#69), and the control panel if ADR-310 is accepted. Placement takes those areas as a list of rectangles to keep off.
    - **Process:** the process panel stands where ADR-309 decision 4 places it.
    - **Memory:** the memory panel tries these positions in order:
      1. stacked under the process panel, flush with its tower-facing edge, 8 px below;
      2. stacked above it;
      3. ADR-309's four sides of its tower's outline, most room first.
    - **Bus:** the bus panel tries ADR-309's four sides of its anchor, keeping 8 px off a small box around the anchor, most room first. Where none passes, it stacks under the lowest panel of the process column, then falls back to its best side moved inside the window.

    A position passes when it lies 12 px inside the window, keeps 8 px off its object's outline and off the panels already placed, keeps off the reserved areas, and its hairline crosses no other panel. Each panel keeps the position it last took while it still passes, as ADR-309 holds a side. Labels give way to every panel (ADR-309 decision 6).

11. **Docking.** `I`, or any panel's dock button, docks every open panel as one column at the window's top right, 12 px in. From the top the order is process, memory, bus, each 8 px under the one before, keeping every hairline and the tie. The column fits the window: with n panels open, each panel after the first takes at most a 1/n share of the window's height and scrolls past it, and the first takes what is left. `I` again floats them all.

12. **Lifecycle.**
    - **`Esc` order:** `Esc` closes the memory panel, then the bus panel, then clears the selection, one per press. This amends ADR-309 decision 1's `Esc`. The memory panel goes first because it depends on the process. The bus panel goes before the selection because following a connection is a side trip from the process being read, which goes last.
    - **Close buttons:** each panel's close button closes its own slot, and the process panel's closes the memory panel with it.
    - **Process changes:** selecting another process, or the process exiting, closes the memory panel and leaves the bus panel.
    - **Slice identity:** a slice is held by its focused region's start address and its stripe's role and mark, never by slot or stripe index. The link re-resolves it after each frame it applies.
      - A region whose size or permissions change in place stays in focus. Where its start is gone, a region with the same device, inode, file offset, size and permissions, nearest the old start, counts as the same.
      - Otherwise the slice is unmapped. The panel says so above its last facts, its hairline runs dashed to the empty slot ADR-300 keeps, and it closes when that slot goes.
      - Under `--conceal` an anonymous slice may read as unmapped while it lives on (#31).
      - Through a fresh layout or Rearrange, the slice follows its region to its new slot and stripe.
    - **Bus identity:** a bus panel is held by the relations the clicked segment carried, never by geometry, so rerouting keeps it.
      - A relation that ends leaves the list.
      - A chosen bus that ends returns the panel to its list.
      - The panel closes when nothing it listed remains.

13. **The dev socket.** These routes let tests and headless capture drive every slot:
    - `select <pid> slice <address>` selects the process and opens the slice holding that address, a position under `--conceal`;
    - `slice none` closes the memory panel;
    - `bus <pid> <pid> <kind>` opens the bus panel for that relation, and `bus none` closes it;
    - `hover <x> <y>` moves the pointer;
    - `state` reports every open slot: the process, the slice's region start, role, mark, slot and stripe, and the bus's relation and chosen entry;
    - `click <x> <y>` picks as a click would.

    The bus routes follow whatever #71's work names them, if it differs. A viewer serving as a privileged collector's restricted peer opens no dev socket (ADR-402, decision 3), so these routes drive unprivileged runs and the demo.

14. **Not in this record.** These stay out:
    - SPEC §15's region table, address-space strip and linked hover;
    - row callouts from inside a panel;
    - pinned panels and more than one panel per slot;
    - the focus tier;
    - SPEC §7's expansion of the selected tower to one card per region; under it each stripe stands for one run, and decision 2 holds;
    - disassembly, declined by the operator.

15. **Cost.**
    - **Pointer moves:** with a tower selected, each pointer move tests one ray against that tower's stripe boxes, a few hundred.
    - **Bus clicks:** a bus pick tests the ray against the drawn segments' boxes once per click.
    - **Colour changes:** a highlight rewrites one strand's colour tag, or a trunk lane's, when the selection changes, never per frame.
    - **Applied frames:** after each frame it applies, the link re-resolves one slice and one bus panel's list.
    - **Drawing:** each frame adds up to two anchor projections, two egui windows and a few line pieces, within SPEC §4's exception for egui.

The concept sheet shows all three panels open on one tower and one bus, the anchor rules, a thin stripe's pick band, and the docked column:

![ADR-311 concept sheet: a selected tower with its process panel and its memory panel stacked under it, hairlines to the lid and to one stripe and a tie between them; a bus in the selection colour with its own panel; the slice anchors; the pick band of a thin stripe; the three panels docked](figures/ADR-311-panel-slots.svg)

## Consequences

### Positive

- A reader can keep a process open while reading one of its slices and following one of its connections, each panel tied to what it describes.
- The slot rule covers later kinds: a part nests under its parent, anything else stands alone.
- A trunk becomes readable: every bus it carries is listed, filtered, and shown along its whole route.
- Placement gains areas to keep off, which #69 and the control panel need anyway.
- The memory panel never claims more than was read, and says why when it shows no bytes.

### Negative

- Up to three panels cover much more of the scene, and in a small window the bus panel may end up overlapping.
- A slice takes two clicks, and a stripe wholly inside a broken card's elided middle cannot be clicked until the region table exists.
- Most processes' contents appear only under a privileged collector, which then serves only the viewer it started (ADR-402), so the memory panel is unavailable to a second viewer or a script.
- A bus coloured in a trunk shows only where the lane ruling can place it.
- Under `--conceal`, an anonymous slice can read as unmapped while it lives on (#31).

### Neutral

- ADR-309's decision 1 (one panel, and `Esc`) and decision 9 are amended. Its terminal panel keeps the process slot.
- SPEC §15, SPEC §9 (the selected bus's colour) and the visual guide change once this is built; the inspector sheet's next-slice line points here.
- The bus slot's implementation is the work in progress for #71.

## Alternatives Considered

- **Region rows inside the process's panel, each calling out its stripe** (ADR-309 decision 9; ADR-307 decision 8, draft). Rejected: the operator asked for a separate window, the process panel already scrolls, and a callout from a row deep in a list crosses the panel.
- **A bus replaces the process panel, as one selection.** This was this record's first draft. Rejected by the operator's answer: following a connection from a process needs both open.
- **A free-standing slice panel opened by one click on any stripe.** Rejected, by the operator's answer and because a slice apart from its process loses whose it is and whether its addresses are concealed.
- **Panels placed by room alone, in no order.** Rejected: panels drift apart and their lines cross as the camera orbits. Each slot's own sides stay as its later fallbacks.
- **The most recently opened panel closes first on `Esc`.** Rejected for an order the reader can predict without remembering what they opened last.
- **Colouring a selected bus by brightening its own colour.** Rejected: a brighter category colour can match another category's, while the selection colour already means "selected" on the tower outline.
- **The reference application's form: a panel in the scene, opened on hover, paging through every region.** Rejected for ADR-309's reasons against panels in the world; paging through regions belongs to the region table.
- **Disassembly of executable slices.** Declined by the operator ("No disassembly"), against hex first with a decoder crate evaluated later, or evaluated now. It would have needed an x86-64 decoder crate the workspace lacks.
- **A page count in 4 KiB units.** Dropped by the operator's answer until the collector reads the real page size.
