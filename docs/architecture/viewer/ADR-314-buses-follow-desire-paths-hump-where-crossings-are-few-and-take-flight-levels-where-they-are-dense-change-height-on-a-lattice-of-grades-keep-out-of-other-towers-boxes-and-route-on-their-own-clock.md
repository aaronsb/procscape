---
contract: adr/v1
kind: decision
verb: change
capability: rendering
basis:
  - operator: aaronsb
    level: guided
    said: "Let's do it"
    via: "session question, agent-written: 'draft the routing record now, covering desire paths, flight levels, ramps, tower obstacles and off-thread routing, and proposing the 3-D graph as the fix for risers?'; relayed by the coordinating session"
  - operator: aaronsb
    level: directed
    said: "over longer distances, the bus lines just take the straightest path to the other system components. while this is factually correct, visually, it becomes distracting with so many lines. when a bus would take a long journey, I think we need to update our routing algorithim to afford better lane collation. There could be an algorithm that is known, that can apply to qualifying layouts. We don't want to obscure or reduce them, but lay them out in a way that chooses a candidate that acts as a desire path, then others of similar kind route along it."
    via: "session message after inspecting make preview on a live collector, with a screenshot of long parallel bus runs"
  - operator: aaronsb
    level: directed
    said: "another routing collision that might benefit from the angles. I believe this can be resolved by allowing routes to traverse at non collision levels. think 'flight levels' in air traffic space"
    via: "operator's words on a make preview screenshot of a live collector, quoted in GitHub issue #76's body"
  - operator: aaronsb
    level: directed
    said: "'non collision levels' means discreet levels that give visual space for the routes to generally travel in until they reach their destinations or origins. a vertical spacing array"
    via: "operator clarification quoted in a comment on GitHub issue #76"
  - operator: aaronsb
    level: directed
    said: "I'd like to add one new major routing rule. We can route at certain fixed vertical angles. For instance, a 45 degree angle along the broad axis of a path. I am almost considering a 0 30 60 90 rule instead of 0 45 90. thoughts?"
    via: "operator's proposal quoted in GitHub issue #73's body"
  - operator: aaronsb
    level: directed
    said: "Not quite because the crossing hump does help visualize the crossing. As for the flight levels that seems more helpful when there's a really busy environment. Ideally the combination of all the routing strategies including the demand path bundling should reduce the need for complex cross routing"
    via: "operator's answer to the levels probe, asked after the operator saw the ADR-314 concept sheet PNG; the first reply was 'Not quite', and this is the elaboration; relayed by the coordinating session"
  - operator: aaronsb
    level: guided
    said: "this would afford a less cluttered visual language when transitioning between vertical changes in unit connections"
    via: "operator's proposal quoted in GitHub issue #73's body"
  - operator: aaronsb
    level: directed
    said: "your callout for 60 vs 30 might be able to just be simplified. maybe it's 0 30 45 60 90"
    via: "operator's reply to the ramp concept sheets, quoted in a comment on GitHub issue #73"
  - operator: aaronsb
    level: directed
    said: "if the ramp can't reach it's destination with the angle, then the remainder of the path is horizontal or vertical"
    via: "operator refinement quoted in a comment on GitHub issue #73"
  - operator: aaronsb
    level: directed
    said: "we should make ramps ideally placed in the middle of the run if a ramp is needed, rather than the start or finish. in certain scenarios, the ramp will visually look like it has been placed at the beginning or end of the run, but this is just emergent from the geometry"
    via: "operator refinement quoted in a comment on GitHub issue #73"
  - operator: aaronsb
    level: guided
    said: "this way it's one unified rule that allows computation from both ends of transit"
    via: "operator on the 0/30/45/60/90 set, quoted in a comment on GitHub issue #73"
  - operator: aaronsb
    level: guided
    said: "it's ok if it's visually similar between the angles. the goal is to avoid the spaghetti of straight lines and avoid the spaghetti of too many lines"
    via: "operator on how much the grades look alike, quoted in a comment on GitHub issue #73"
  - operator: aaronsb
    level: directed
    said: "in one of your screenshots I see a pipe bundle routes through a process stack. let's use the selection bounding box for the process stack as the collision and routing boundry for connections, so they don't intersect another object's geometry"
    via: "operator on the bundled-routing screenshots of draft PR #89, quoted in GitHub issue #93's body"
  - operator: aaronsb
    level: guided
    said: "I found a routing case where a vertical run needs to dodge a horizontal run (or the horizontal run needs to dodge the vertical run)"
    via: "operator on a make preview screenshot of a live collector, quoted in GitHub issue #72's body"
  - operator: aaronsb
    level: directed
    said: "remember that routing isn't coupled to framerate, it's coupled to itself. we make the best effort to compute routes, and if a process is gone but a route remains, then the route will eventually catch up. this also brings up an interesting possibility of hashing a route and a process path/invocation, and only updating it's pid if its the same process again. this means that we can begin to ghost out routes and processes, and if we perform a hash check before re-routing the entire scene, probably save a bit of execution time"
    via: "operator's words quoted in GitHub issue #91's body (also ADR-313's basis)"
  - evidence: "Draft PR #89 (branch feat/bundled-routes, head 4db027a), offline measures, release build, trunk threshold 8, from should_print_routing_measures. Live capture of 948 towers and 1,000 relations, bundling/levels: off/off 254 bundled, 37,869 humps, 2,707 overlapping strand pairs (426 at risers), 70 box hits, 353.1 ms; off/on 3,178 humps, 8 levels (3 sets over the cap), 567 pairs (465 riser), 29 box hits, 466.8 ms; on/off 655 bundled, 46,762 humps, 1,611 pairs (441 riser), 76 box hits, 304.0 ms; on/on 655 bundled, 1,751 humps, 8 levels (5 over), 494 pairs (340 riser), 33 box hits, 436.7 ms. Ink (sum of tray extents) off/off 29,277, on/off 22,603, on/on 28,100; bus length 166,325 off/off, 166,286 on/on. Demo (97 relations): 0 pairs and 0 box hits in all four; humps 429 off/off, 1 with levels; 8 levels, none over. Dense seed 7 (297): 0 box hits in all four; on/on 18 pairs, all at risers. Before #93's obstacles, off/off was 3,522 pairs, 215 box hits and 58 ms, and on/on 1,234 pairs (980 riser), 78 box hits and 381 ms"
  - evidence: "Draft PR #89, live run of 74 s: one collector feeding a synchronous viewer at c2dca2e and an async viewer at 4db027a, 966 towers and 1,122 to 1,177 relations, bundling and levels on. Frames per second 43.1 before, 59.3 after; longest frame per 120-frame window, median/max, 619.5/1,158.2 ms before, 47.3/93.2 ms after; pass 571.7 ms median off the frame; latency from start to drawn 584.6 ms median, 939.4 ms max; routing's main-thread time 0.71 ms median, 1.78 ms max per frame; 0 of 32 triggers skipped by the fingerprint; 0 passes dropped; the frames of 50 ms or more fall on the frame a pass lands, mostly the terminals placing their rows again (7 to 26 ms) and mesh upload"
  - evidence: "Draft PR #89, perf profile of 20 passes over the live capture, on/on, graphs kept: about 43% in the desire-path search (search, relax, Grid::factor and its hash lookups of (edge, group)), 24% in levels::ramp_start, 15% in turns::nest; Grid::new does not show, and keeping each floor's graph between passes made no measurable difference (534.8 ms fresh, 535.7 ms kept)"
  - evidence: "Closed PR #90 and commit 2909d6f on feat/bundled-routes: sliding each riser along its run cost 638 ms against 54 ms at 900 relations, could fold a band back behind its run's start, and under flight levels cut riser overlaps on the live capture only from 928 to 914 strand pairs for about 70 ms a pass; a riser climbs through every level, so levels do not separate risers"
  - evidence: "Reading of feat/bundled-routes at 4db027a, crates/procscape/src/routes/ and buses/pass.rs: MIN_BUNDLED_LENGTH 40, SAME_GROUP 0.4, OTHER_GROUP 0.85, bare floor 1, TURN_COST 4, CROSS_COST 2 per bus crossed, DETOUR_CAP 1.3, routes longest first (bundle.rs); BOX_CLEAR 1.0, BLOCKED_DETOUR_CAP 3 and DETOUR_SLACK 26 (bundle.rs); LEVEL_PITCH 0.5, MAX_LEVELS 8, GRADES 30/45/60, RAMP_CLEAR 0.2, DSATUR over the floor runs' conflicts with trunk mates joined first (levels.rs); one level per strand, ramps only at ports, risers vertical; trays merge only with levels off (mod.rs, MERGE_ROUNDS 8 or 0); humps keep 45° slopes with levels on (hops.rs); the pass runs on AsyncComputeTaskPool from a copy of its inputs, one in flight, dropped by generation unless the drawn routing is behind, fingerprinted with a SipHash key drawn at startup (buses/pass.rs); route() lists rails in hash-map order, so rail order can differ between passes"
  - evidence: "The prototype agent's report on #89's flight-levels round: 'Metro-line lane ordering: tried and reverted. It broke 4 existing tests (77 overlaps with levels off) and didn't lower the level count.' No commit on feat/bundled-routes records it"
  - standard: "Pupyrev, Nachmanson, Bereg and Holroyd, 'Edge routing with ordered bundles' (Graph Drawing 2011): edges routed over a sparse graph, longest first, where stretches already used cost less, so later edges join earlier ones"
  - standard: "Brélaz, 'New methods to color the vertices of a graph' (CACM 1979): DSATUR colours next the vertex whose neighbours hold the most distinct colours"
  - standard: "Lee, 'An algorithm for path connections and its applications' (IRE Trans. Electronic Computers, 1961), and multi-layer grid routing in VLSI: layers are copies of one grid joined by via edges at grid nodes, searched as one graph, with each edge's capacity limiting how many wires take it"
  - upstream: "GitHub issue #48 (open), 'viewer: bus routing at collector density (overlaps, cost, nested radii)': overlaps at density, a merged tray landing on a tower's centre line, dense grids collapsing a floor into one tray; one global pass of 150 ms at 1,548 relations and about 900 ms at 3,545; 'Move the pass off the main thread (SPEC §4)'; reopen if a pass takes more than a frame at a few thousand relations. Commit caec5c7 adds: every route took one fixed shape, so long buses each took their own column and a live layout showed a comb of parallel verticals"
  - upstream: "GitHub issues #72 (riser through a raised run), #73 (ramps at fixed grades), #76 (flight levels), #86 (a port whose lane lies on its drop line turns its band edgewise), #88 (trunk membership per segment), #91 (routing on its own clock; asks that ADR-301's per-pass budget be restated as latency) and #93 (another tower's selection box as an obstacle), all open"
  - upstream: "Draft PR #75 (branch docs/ramp-grades-sheet): concept sheets comparing grade sets on one route a floor up, and the centring and vertical-remainder cases"
  - upstream: "SPEC §16: steady 60+ FPS, no frame over 33 ms from data updates; routing named the known exception at about 175 ms for 1,400 relations on the main thread"
  - precedent: ADR-301
  - precedent: ADR-313
  - precedent: ADR-303
amends:
  - ADR-301#decision
observable:
  - "run: cargo test -p procscape -- routes:: buses:: — the property tests run under all six combinations of bundling (on, off) and levels (off, auto, on): no two bands touch except where one humps over another, no bus enters another tower's box, buses of different groups never cross on one level, heights change only at lattice grades, the demo traces alike reversed, a long route shares a stretch, a short hop keeps its shape, and no desire path exceeds its detour cap"
  - "run: PROCSCAPE_ROUTES=<live capture> cargo test --release -p procscape -- --ignored should_print_routing_measures --nocapture, bundling and levels on (every floor busy), on the live capture of #89 (1,000 relations). Decisions 1 to 5 hold at: overlapping strand pairs at most 494, of them at risers at most 340; box hits at most 33; humps at most 1,751; sets over the level cap at most 5. Demo and dense seed 7: 0 box hits, at most 8 levels and none over the cap; demo 0 overlapping pairs"
  - "run: the same measure with levels auto, the proposed default (not built), printing each floor's mode and crossing density: on the demo and dense seed 7 no floor is busy, no levels are used, and humps equal those with levels off (262 and 386), with 0 box hits and 0 overlapping pairs on the demo; on the live capture every floor at or over the busy threshold engages, its humps fall to what levels on gives that floor, and overlapping pairs stay at most 494 and box hits at most 33"
  - "see: in the demo, where no floor is busy, every crossing shows as a hump; on a live machine's dense floors, levels engage and the humps there drop"
  - "run: the same measure for decision 6 (not built): riser pairs 0 on the demo and dense seed 7, and on the live capture at most 34 (a tenth of 340) to earn acceptance, with 0 the target ADR-301's invariant asks; box hits 0 on all three"
  - "run: a live collector with two headless release viewers as in #89; the dev socket's state shows routing.latency_ms at most 1,000 median, main_ms at most 2 per frame, and frames at 55 per second or more with the longest frame per 120-frame window at most 50 ms median"
  - "try: at the dev socket, bundling off then on, and levels off, auto and on, in one live run: long buses gather into trunks; with auto, quiet floors keep their humps and busy floors pass at different heights"
  - "see: the concept sheet figures/ADR-314-routing.svg"
agent:
  name: claude-code
  model: claude-opus-5-5
considered:
  - operator: aaronsb
    said: "Drop at the tower's face"
    via: "session question on where a ramp's leftover drop goes (the remainder probe), asked after the operator saw the ADR-314 concept sheet PNG; rejected option: 'Drop in the middle', described as 'As the #75 sheets drew: vertical centred, ramps either side'; option labels were agent-written; relayed by the coordinating session"
    covers: [remainder]
  - operator: aaronsb
    said: "Not quite because the crossing hump does help visualize the crossing. As for the flight levels that seems more helpful when there's a really busy environment. Ideally the combination of all the routing strategies including the demand path bundling should reduce the need for complex cross routing"
    via: session question on whether crossing buses passing at different heights, with humps only past the eight-level cap, is the vertical spacing array meant (the levels probe), asked after the operator saw the ADR-314 concept sheet PNG; the first reply was 'Not quite', and this is the operator's elaboration; relayed by the coordinating session
    covers: [levels]
  - operator: aaronsb
    said: "I reviewed the docs focusing mostly on the diagrams. In particular adr 307 was the most useful. They captured my intentions quite well, since a lot of this was discussed in previous sessions. Id say accept."
    via: "session message, 2026-10-15, after the operator read the draft records remotely, focusing on their diagrams; it answers the reading list of ADR-314, ADR-312, ADR-310 and ADR-304 to ADR-307 (PRs #99, #85, #74 and #62)"
  - operator: aaronsb
    said: "All on the reading list (Recommended)"
    via: "the operator's choice in a session question, 2026-10-15, 'Which records should I accept?', over 'Only the #62 strata set (304–307)'. The option labels and descriptions were written by the agent; the chosen one read: 'ADR-314 routing, ADR-312 camera/walk, ADR-310 control panel, and ADR-304–307 strata/catalog/inspector (#62). Merge each PR; close the ramp-sheet PR #75 as superseded by ADR-314.' The operator was remote"
status: accepted
date: 2026-10-15
deciders:
  - aaronsb
related: []
---

# ADR-314: Buses follow desire paths, hump where crossings are few and take flight levels where they are dense, change height on a lattice of grades, keep out of other towers' boxes, and route on their own clock

## Summary

- **Decided:** This record changes how ADR-301's buses find their way. Trays, lanes, trunks, ports, bends and the rule that no two bands touch stay as they are.
  - **Desire paths:** a long route searches its floor's tray graph, where tray already carrying buses is cheaper, and most of all tray carrying its own kind. So the first long bus of a group lays a path and later ones join it, within a detour cap. Short routes keep ADR-301's fixed shape.
  - **Crossings:** a crossing humps by default, because a hump shows the crossing. Where a floor is busy (crossings dense along its trays, or humps stacking into a washboard on one run), its buses take flight levels instead: a stack of cruise heights at a fixed pitch, assigned by colouring their conflicts, with a trunk cruising as one. Hysteresis keeps a floor from flipping between the two.
  - **Order:** obstacles bound where buses go, and desire paths gather them, so fewer crossings remain. Humps show what remains, and levels are the escalation only where it is still dense.
  - **Ramps:** a bus changes height only at the grades 0, 30, 45, 60 and 90 degrees. It takes the gentlest grade that fits, centred on the free run, and finishes any remainder vertically at the tower's face. Both ends compute their ramps by the same rule.
  - **Obstacles:** every tower's selection box, grown by a clearance, is a hard obstacle for every other tower's buses.
  - **Own clock:** routing runs off the frame, and its cost is a latency budget of one collector scan (1 s), not a frame budget.
  - **Proposed, not built:** risers, the climbs between floors, will route over one 3-D graph, floor grids joined by riser edges, so risers, detours between floors and obstacles are solved together. A prototype must earn this part before it is accepted.
- **Trades away:**
  - **Pass time.** A full pass on a live machine of 1,000 relations goes from 58 ms to about 440 ms. It now runs off the frame, so routes trail a change by about 0.6 s, and at most about 1 s.
  - **Two looks.** A floor's crossings read as humps or as levels depending on how busy it is, and a floor that crosses the threshold changes look in one pass.
  - **Ink and height on busy floors.** There, parallel trays stop merging, so they show more separate trays, and buses stack up to 3.5 above the floor, where a high one can cross in front of a tower's lowest cards.
  - **Simplicity.** A bus's path depends on its neighbours, so one new relation can move others.
  - **Riser overlaps remain** until decision 6 is built.
- **One-way?** No. Routing is viewer geometry held in memory, and nothing is sent, stored or captured. Decisions 1 to 5 are built behind runtime switches (`bundling on|off`, `levels on|off`); the adaptive `levels auto` is not built yet. Reversible in one session. Decision 6 graduates to expensive once built, since it replaces the per-floor graphs at the core of routing.
- **Probes:**
  - *Confident (levels):* buses that would cross now pass at different heights, half a unit apart, with up to eight heights above each floor. A bus takes its height near its port and keeps it to the far end, and humps appear only where a floor has used up its eight heights. Is that the "vertical spacing array" you meant?
  - *Not confident (remainder):* when a port is too close to the next crossing for a gentle ramp, the ramp sits centred on what room there is, and the rest of the drop goes straight down at the tower's face, beside the port. The sheets in #75 also drew that drop in the middle of the run. Does the drop at the face read right?
- **Inversion:** One end routes every bus alone in a fixed shape: cheap and stable, but long buses each take their own column and every crossing humps, the spaghetti of straight lines and of too many lines. The other end solves all buses at once as one optimisation in 3-D space: tidy, but costly, and one change reshuffles everything. The answer is a greedy, ordered search per floor, where shared tray is cheaper, crossings hump where they are few, and heights come from colouring only where they are dense. It runs on its own clock and reaches for a 3-D graph only where per-floor routing cannot see the problem, at risers.

## Context

ADR-301 routes every relation through floor trays in one fixed shape: the column beside the first tower, a row, and the column beside the second. Crossings hump. On a live machine that drew a comb of parallel long buses, each in its own column (#48), and a washboard of humps where trunks crossed busy trays, with humps running into the bands beside them (#76). Risers passed through other buses' raised runs (#72). Buses cut through other towers (#93). And the global pass stalled frames for hundreds of milliseconds on the main thread (#48, #91).

The operator asked for four things. Long buses should be laid out so that one "acts as a desire path, then others of similar kind route along it" (#48). Where crossings are dense they should pass at "flight levels", "a vertical spacing array" (#76), but humps stay where they are few, since "the crossing hump does help visualize the crossing". Height should change on a small lattice of grades, centred, by "one unified rule that allows computation from both ends of transit" (#73). Each tower's selection box should be "the collision and routing boundry for connections" (#93). The goal throughout is to "avoid the spaghetti of straight lines and avoid the spaghetti of too many lines". Routing is "coupled to itself", not to the frame rate (#91, ADR-313).

Draft PR #89 prototypes decisions 1 to 5 behind runtime switches and measures them on a live capture. The four combinations of the switches, release build, trunk threshold 8, 948 towers and 1,000 relations:

| bundling / levels | bundled | humps | levels (sets over cap) | overlapping pairs (at risers) | box hits | trays | ink | ms |
|---|---|---|---|---|---|---|---|---|
| off / off | 254 | 37,869 | – | 2,707 (426) | 70 | 208 | 29,277 | 353.1 |
| off / on | 254 | 3,178 | 8 (3) | 567 (465) | 29 | 327 | 40,701 | 466.8 |
| on / off | 655 | 46,762 | – | 1,611 (441) | 76 | 234 | 22,603 | 304.0 |
| on / on | 655 | 1,751 | 8 (5) | 494 (340) | 33 | 314 | 28,100 | 436.7 |

Each row forces a switch on or off for every floor. The adaptive mode this record proposes as the default, levels only on busy floors, sits per floor between the off and on rows, and is not measured yet. Over the whole scene with bundling on and levels off, crossings per unit of tray (humps over ink) are 0.06 on the demo (262 over 4,334), 0.02 on the dense fixture (386 over 23,301) and 2.07 on the live capture (46,762 over 22,603).

Before obstacles (#93), off/off had 3,522 overlapping pairs and 215 box hits at 58 ms. On the demo and the dense fixture, every combination has 0 box hits, and the demo has 0 overlapping pairs. On a live run with routing off the frame, both on, the viewer drew 59.3 frames per second against 43.1 before. The longest frame per window fell from a median of 620 ms to 47 ms, and routes trailed changes by 585 ms median.

With both switches on, risers carry 340 of the 494 remaining overlaps. A riser climbs through every level, so levels cannot separate it. Sliding risers along their runs (#90) cost about 70 ms a pass and cut riser overlaps by about 1.5%. The cause is structural. Each floor's graph is searched and laned on its own, so nothing sees a riser against the runs of the floors it passes. Decision 6 proposes a structure that can see it.

![ADR-314 concept sheet: one floor where long buses gather along a desire-path trunk; a crossing that humps on a quiet floor beside crossings at different flight levels on a busy one; a port ramp on the 0/30/45/60/90 lattice, centred on the free run with the remainder vertical at the face; a bus routing round another tower's selection box grown by its clearance; and an inset of two floor grids joined by riser edges, the proposed 3-D graph](figures/ADR-314-routing.svg)

## Decision

The values below are the prototype's (#89, 4db027a). They are settings, and a later pass may tune them without a new record. The rules are the decision.

### 1. Desire paths

- **Which routes search.** A route on one floor whose port columns lie at least 40 apart (about four cells across or three deep) searches its floor's tray graph. Shorter routes keep ADR-301's fixed shape, whose two turns sit beside their own towers. So does any route whose search finds nothing within its cap.
- **The graph.** Every gap line beside a tower on the floor, columns and rows, crossing at nodes. The stretches between neighbouring nodes are its edges.
- **Costs, per unit of length.** An edge already carrying a bus of the route's own group (kind and category) costs 0.4. One carrying other groups only costs 0.85, and bare floor costs 1. A turn costs 4, about half a cell, so a route takes two extra turns to join a path only where it shares at least a cell and a half of it. Passing straight across a busy tray costs 2 for each bus crossed, so a path through busy trays pays for what it crosses.
- **Order and cap.** Routes search longest first, so the first long bus of a group lays the path and later ones join it. Routes that do not search are marked on the graph first, so long routes join them too. No searched route runs longer than 1.3 times its Manhattan distance.
- **Shared stretches** go through ADR-301's lanes and trunks unchanged. A desire path reads as one trunk that narrows as buses peel off.

### 2. Crossings: humps by default, flight levels where a floor is busy

- **The order of strategies.** Each strategy acts only on what the ones before it leave. Obstacles (decision 4) bound where any bus may go. Desire paths (decision 1) gather long buses, which removes crossings before they are drawn. A crossing that remains humps, since a hump shows it as a crossing. Flight levels are the escalation for what remains where crossings are still dense, and a hump returns there only past the level cap.
- **Humps by default.** On a floor that is not busy, crossings hump as ADR-301 §9 draws them, with slopes on the lattice (decision 3). Parallel trays merge as ADR-301 §3 lays them, except that a merge that would bring a tray's line within a grown box (decision 4) is not made.
- **Busy, per floor.** The pass first lays each floor's routes on its tray plane and counts the crossings humps would draw there, as it already does. A floor is busy when either holds:
  - **density:** its crossings per unit of tray length (crossings over the floor's ink) reach 0.5, one crossing every two units of tray;
  - **washboard:** any one run would hump 3 or more times within 4.8 of its length, half a cell.
- **Hysteresis.** A busy floor stays busy until its density falls below 0.3 and no run would washboard. The mode is kept per floor index between passes, and a floor seen for the first time starts quiet. A floor that changes mode reroutes whole, in the pass that measured the change.
- **The stack, on a busy floor.** Cruise levels above the floor's tray plane, 0.5 apart: five band thicknesses, so a band reads as its own layer from the side, and a trunk keeps 0.3 clear above the one below. The cap is 8 levels, which keeps the stack under a typical port, about 4 up.
- **Conflicts.** On a busy floor, two routes conflict where their floor runs cross, or lie over one another on one axis. Buses of one group on one centreline (trunk mates) always share a level. Side-by-side buses of one group along a desire path share a level unless something else forbids it.
- **Assignment.** Sets of routes are coloured by DSATUR over the busy floor's conflict graph. The next set is the one whose conflicts already hold the most distinct levels, then the one with the most conflicts, then the longest. Each takes the lowest free level.
- **The fallback.** A set with no free level under the cap takes the level it conflicts with least and is counted, and where it still crosses a bus on that level it humps. Trunk mates that part and cross on their shared level hump the same way.
- **Trays on a busy floor.** Parallel trays that would run into each other take different levels instead of merging into one tray at their mean line, so merging never moves a tray onto a tower there (#48).
- **Where modes meet.** A floor's mode covers the runs on its tray plane. A route keeps one level on every busy floor it runs on, and runs on the tray plane of a quiet floor. A route between a quiet floor and a busy one changes height in its riser, which is vertical and already climbs between them, so the meeting needs no extra ramp. Decision 6 may let a route change level at a riser.
- **The switch.** `levels` takes `auto`, the proposed default, beside `on` (every floor busy) and `off` (every floor quiet), at the dev socket and in the routing style. The prototype built `on` and `off`; `auto` is not built or measured yet.
- **The thresholds are settings.** 0.5 and 0.3 sit between the scene-wide densities measured so far: about 0.06 on the demo and 0.02 on the dense fixture, against 2.07 on the live capture. Per-floor densities are to be measured with `auto`, and the values tuned against what the floors show.

### 3. Ramps

- **The lattice.** A bus changes height only at 0°, 30°, 45°, 60° or 90°. Telling the grades apart is not a goal. Fewer long straight climbs and fewer separate lines are.
- **The rule.** Each height change takes the gentlest of 30°, 45° and 60° whose ramp fits the free run. The free run is the part of the run that no other band crosses within the heights the ramp passes, less 0.2 of clearance from the nearest crossing band and room for the far corner's turn. The ramp is centred on the free run, with level stretches on both sides. Where it seems to sit at one end, that comes from the geometry, not from the rule.
- **The remainder.** Where even 60° cannot finish the change, the ramp takes the whole free run at 60°, and the rest of the change is vertical at the tower's face, beside the port. A route never steepens partway through a ramp. This replaces the placement the #75 concept sheets drew, with the vertical centred and ramps either side.
- **Both ends alike.** Each end computes its own ramp by the same rule, from its own port. A relation and its reverse trace the same geometry.
- **Where it applies.** It covers a port's climb to its level on a busy floor, and every hump. A riser between floors is the lattice's 90°. Ramping a whole floor's climb (31.2 of run at 30°) is not decided here.
- **The band.** It keeps its wide face up on every grade. A change of grade is a flatwise bend (ADR-301 §2, §8).

### 4. Obstacles

- **The rule.** Every tower's selection box, the box picking uses, grown by a clearance of 1.0 in plan, is a hard obstacle for every bus that is not its own. This covers floor runs, trays, port stubs and drops, ramps, cruise levels and risers. A bus routes round another tower's box and never through it.
- **On the tray graph.** An edge whose line passes within the grown box is closed.
- **Blocked routes.** A route whose fixed shape crosses a closed edge is searched round it, whether or not it is long or bundling is on. Clearing a box outranks the detour cap: the cap becomes 3 times the Manhattan distance plus 26, two cells' depth.
- **Between floors.** A route between floors steps round on the floor where a leg is blocked, leaving and rejoining that leg's line.
- **Known gap.** The clearance is fixed, so a tray wide enough to reach past it still enters a box. Decision 6 counts each tray's width instead.

### 5. Routing on its own clock

This record holds ADR-313's decision 5 as built in #89.

- **Off the frame.** The pass runs as a background task from a copy of the endpoints, the relations and the style. It routes, sweeps the bands into meshes and builds the lines for picking off the frame. The frame keeps drawing the last pass that finished. When a pass lands, the frame swaps the bus entities, the routing and the lines in together, so picking, the selection, `follow_bus` and the terminals always read one routing.
- **One pass in flight.** Changes made while a pass runs coalesce into one pass after it. A result that finishes behind newer inputs is dropped by generation. The exception is when the drawn routing is already behind (nothing drawn yet, or the last result dropped): then the result lands anyway, so routes keep catching up while inputs change faster than a pass runs.
- **Input hash.** A trigger whose inputs hash the same as the newest seen, or as the drawn routing's, runs no pass. The hash is keyed, as ADR-313 sets out.
- **Kept graphs.** Each floor's tray graph is kept between passes while that floor's footprint is unchanged. What is kept never changes the routing.
- **The budget, restated.** ADR-301 gave routing's cost as time per pass, which SPEC §16 counted against a 33 ms frame. Routing's cost is now latency, the time from a change to its routes drawn. The budget is one collector scan interval, 1 s by default, at a live machine's scale (about 1,000 relations), plus at most 2 ms of routing work on the main thread per frame. The live measure was 585 ms median and 939 ms at most, with 1.8 ms at most on the main thread. Latency over one scan interval is also ADR-313's trigger for per-route reuse.

### 6. Risers over one 3-D graph (proposed, not built)

**Not built.** The prototype must earn this part before it is accepted.

- **The graph.** Every floor's tray graph, as in decision 1, joined by riser edges. A riser edge links a node on one floor to the node at the same place in plan on the floor above, where both floors have one. A route between floors searches this one graph, so it chooses where to climb rather than climbing on its fixed row. It may also make a detour on any floor it passes.
- **Width when blocking.** An edge's capacity is how many lanes fit between its line and the nearest grown box. A tray at capacity takes no more buses, and a riser edge's slots are its lanes, standing vertically. This replaces the fixed clearance of decision 4 wherever it falls short.
- **Solved together.** A riser's slot, the levels of the runs it passes, and the obstacles on each floor are all edges and capacities of one graph. A riser therefore meets a run only where the search allowed it, and resolves the meeting by its slot or by the run's level.
- **Earning it.** The prototype must bring riser overlaps on the live capture to at most 34 (a tenth of today's 340), with 0 the target that ADR-301's invariant asks for. It must bring them to 0 on the demo and dense fixtures, and box hits to 0 on all three. It must do this within decision 5's latency budget. If it cannot, risers keep today's placement, and #72 stays open with what the attempt measured.

### 7. What stays from ADR-301

- Every relation drawn at all times.
- One swept band per bus, 0.1 by 0.3, never twisting.
- Trays and their rails.
- Lanes ordered by kind and then category, by interval colouring.
- Trunks at the threshold, ruled into one lane per bus.
- Ports at mid-height on the selection box's face, spreading from the middle.
- Bends: in-plane radius 0.5, flatwise 0.2, nested where they turn together.
- The invariant: no two bands touch except where one humps over another.

This record amends ADR-301's decision in these places. §3: trays no longer merge on a busy floor, and never into a grown box. §7: long and blocked routes search the tray graph instead of taking the fixed shape. §9: crossings still hump, on the lattice, and on a busy floor they pass at different levels, with a hump only past the cap. §10: risers, by decision 6 once it is built. §11: flight levels on busy floors are the remedy §11 kept in reserve, by colouring rather than by direction.

### 8. Measures

- **The table is the observable.** The four-combination live table above, with `levels auto` added as the proposed default to be measured beside its two ends, from `should_print_routing_measures` on a live capture, covers overlapping pairs and those at risers, box hits, humps and levels over the cap. Latency, main-thread time and frames per second come from the dev socket's `state` on a live run. The observable field gives the targets for acceptance.
- **Property tests.** They run under all six combinations of bundling (on, off) and levels (off, auto, on), so each mode keeps working on its own and the old behaviour stays reachable for comparison.
- **The clutter goal.** "Avoid the spaghetti of straight lines and avoid the spaghetti of too many lines" is measured by two counts: routes bundled onto shared tray, and trays and ink.

### 9. Reversibility

Reversible. Routes are viewer geometry held in memory, rebuilt on every pass, and never sent, stored or written to a capture. `bundling off` and `levels off` restore the fixed shape and humps everywhere at runtime, and `levels on` puts every floor on levels. Decision 6 becomes expensive once built: it replaces each floor's graph with one graph for all floors, and backing it out means restoring per-floor routing and riser placement.

## Consequences

### Positive

- **Fewer, clearer lines.** Long buses of one kind gather into trunks along shared paths instead of a comb of parallel columns. Live, 655 routes take shared tray against 254, and with levels off the tray ink falls by nearly a quarter.
- **Crossings stay visible where they are few, and stop being a washboard where they are many.** On a quiet floor each crossing is a hump, as on the demo's 262. With levels on, the live capture's humps fall from 46,762 to 1,751 (bundling on), and `auto` aims for that on its busy floors. From the side, levels show a busy floor's buses as separate layers, which eases ADR-301's trade that a level side view shows only a tray's nearest band.
- **No bus through a tower** on the demo or dense fixtures, under any combination of switches. Live box hits fall from 215 before obstacles to 33.
- **Smooth frames.** A busy machine's routing no longer stalls frames: the longest frame per window fell from about 620 ms to about 47 ms.
- **Testable height changes.** One rule computes every height change from either end, so a relation and its reverse trace alike, and a test can check the grades.

### Negative

- **More compute.** A pass costs about 440 ms on a live machine instead of 58 ms, and routes trail changes by about 0.6 s. The search, the ramps and the nesting take most of it (43%, 24% and 15%).
- **Two modes and a threshold.** A floor near the threshold may change look between scans, and the change reroutes the floor. Hysteresis bounds it, and the thresholds are guesses until per-floor densities are measured.
- **More trays on busy floors.** Trays stop merging there (314 against 234 with desire paths alone, all floors on levels), and the ink rises.
- **Buses higher off busy floors.** There they can cross in front of a tower's lowest cards.
- **Coupled routes.** A route depends on the routes searched before it and on every conflict's colour, so one change can move others' paths and levels. ADR-313's hash skips only unchanged scenes.
- **Overlaps remain.** On the live capture, 494 overlapping pairs remain, 340 at risers (decision 6), and 33 box hits from trays wider than the fixed clearance.
- **Frames still spike when a pass lands.** Those of 50 ms or more fall there: the terminals place their rows again (ADR-303) and the new meshes upload.

### Neutral

- Both switches stay at the dev socket, `levels` with `auto` added, and `routes <path>` dumps routing's input, so a live layout can be measured offline.
- Once built, this changes SPEC §9 (paths, levels, ramps, obstacles), SPEC §16 (the latency budget replaces routing's frame-time exception) and the visual guide's bus sheets.
- `route()` lists rails in hash-map order, so two passes over the same inputs can differ in rail order. Drawing is unaffected, and the tests compare rails as a set.

## Open questions

- **Per floor or per region.** A floor is the unit of busyness because it is stable between passes and needs no new keys. If live floors mix a dense core with quiet edges, regions of a floor's tray graph are the refinement, keyed by the tray lines that bound them.
- **The level cap on dense floors.** Live, a floor uses all 8 levels, and 5 sets go over the cap. More levels, a smaller pitch, or levels per region of a floor are the candidates. The cap also bounds how high buses stand.
- **Metro-line ordering.** Keeping buses in one order across a shared stretch, as ordered bundles do, was tried on the prototype and reverted. It broke 4 existing tests (77 overlaps with levels off) and did not lower the level count. The prototype's report records this; no commit does. Whether to try it again, and against what measure, is open.
- **#86.** A tray lane on a port's drop line, or a riser's foot on its row point, turns a band edgewise. The route plan owns the fix, and decision 6's riser placement must not reintroduce it.
- **#88.** Routing should emit a trunk id per segment, so the bus panel and the selection highlight match ids instead of geometry. Levels and decision 6 move points after trunk counts are taken, which makes this more pressing.
- **Where pass time goes.** The search (43%, mostly per-edge hash lookups of (edge, group)), `levels::ramp_start` (24%) and `turns::nest` (15%). Keeping the graphs did not help. A dense per-group edge table and spatial bucketing of ramps and turns are the first candidates. Decision 6 adds riser edges and capacities to the search, so it must be measured against the budget.
- **The landing frame.** Placing terminals again after each pass costs 7 to 26 ms on the frame it lands. That keeps SPEC §16's 33 ms out of reach on that frame.

## Alternatives Considered

- **Keep ADR-301's fixed shape and humps.** Cheapest and most stable, but it draws the comb of parallel long buses and the washboard of humps that prompted this. Rejected.
- **Flight levels everywhere, humps only past the cap** (this record's first draft). Removes nearly every hump, but a hump shows a crossing, and the operator wants that kept where crossings are few. Levels became the escalation for busy floors instead.
- **Two levels by axis** (#76's first proposal, the two-layer Manhattan rule): runs along x at one height, along z at another. No crossing needs a hump, but opposite directions and trunk peel-offs still meet, and it is not the operator's "vertical spacing array". Replaced by colouring.
- **Interleaving by direction** (ADR-301 §11's reserve): fixed heights per heading. Like the two-level split, it separates by rule instead of by conflict, so it uses more height where nothing meets. Rejected.
- **Grid search for every route.** Applies the same cost model everywhere, but short hops would wander off the turns beside their towers, and every pass would pay to search them. Rejected for short routes. Blocked routes do search.
- **Ordered-bundle routing in full** (Pupyrev et al., with metro-line ordering): orders buses consistently along shared stretches. Tried and reverted on the prototype: it broke 4 existing tests (77 overlaps with levels off) and did not lower the level count. Kept as an open question.
- **Sliding risers along their runs** (#90): about 70 ms a pass for about 1.5% fewer riser overlaps, and it could fold a band back. Rejected.
- **Risers in vertical trays at gap intersections, laned on their own** (#72's next approach): gives risers slots, but still sees each floor's runs separately from the risers through them. Decision 6 includes it as riser-edge capacity inside one graph.
- **Routing on the main thread with per-route caching.** Bundling, lanes and levels couple routes, so per-route reuse needs a dependency model of the pass (ADR-313). Off the frame, the whole pass fits the latency budget. Deferred to ADR-313's trigger.

## Revisions

- 2026-10-15, at acceptance: the operator accepted the record ("Id say accept", then "All on the reading list", under `considered`). The split between decisions 1 to 5 and decision 6 is the record's own. Decisions 1 to 5 are accepted as written. Their prototype is built behind `bundling on|off` and `levels on|off`. Decision 2's `levels auto`, the default it decides, is accepted but not built. Decision 6 stays proposed and not built until its prototype meets the bar in its "Earning it" paragraph: riser overlaps at most 34 on the live capture, 0 on the demo and dense fixtures, 0 box hits on all three, within decision 5's latency budget.
- 2026-10-16, as #89 lands decisions 1 to 5, after its review: what was built, and where it still differs from the record. The decisions above stay as written.
  - **`levels auto` is built and is the default**, as decision 2 decides; `levels` takes `off`, `auto` and `on` at the dev socket and in the routing style, and the property tests sweep all six combinations. The pass lays every floor quiet first and counts each floor's crossings as humps would draw them. With no busy floor that layout is the routing, the same as `levels off`. Otherwise it settles again with merging off on the busy floors and takes levels, ramps and lattice humps there only. A floor seen for the first time starts quiet, and the busy floors of the last landed routing carry over.
  - **The thresholds, tuned as decision 2 says they would be.** Measured per floor, the demo and dense seed 7 sit at 0.10 crossings per unit of tray or less, and every floor of the live capture that crosses at all at 0.28 to 2.70. At 0.5, three live floors (0.28 to 0.34) stayed quiet and the capture went past this record's bounds, 604 overlapping pairs and 45 box hits. The busy threshold is now 0.2, and a busy floor turns quiet below 0.12. The washboard counts hops close enough to merge into one hump once, as `hops::raise` draws them, centre to centre within 4.8.
  - **Measures** (release, trunk threshold 8, `should_print_routing_measures`, which now prints each floor's density, washboard peak and mode under `auto`). Bundling on:

    | scene | levels | humps | levels (over cap) | overlapping pairs (at risers) | box hits | ms |
    |---|---|---|---|---|---|---|
    | demo | off | 262 | – | 0 | 0 | 11.2 |
    | demo | auto | 262 | – (no floor busy) | 0 | 0 | 11.2 |
    | demo | on | 1 | 8 (0) | 0 | 0 | 12.0 |
    | dense seed 7 | off | 389 | – | 0 | 0 | 23.6 |
    | dense seed 7 | auto | 389 | – (no floor busy) | 0 | 0 | 23.7 |
    | dense seed 7 | on | 1 | 8 (0) | 0 | 0 | 23.5 |
    | live capture | off | 48,419 | – | 1,302 (92) | 53 | 291.3 |
    | live capture | auto | 1,619 | 8 (5), floors 0–3 busy | 362 (219) | 32 | 432.5 |
    | live capture | on | 1,619 | 8 (5) | 362 (219) | 32 | 407.8 |

    Auto stays within the observable's bounds: on the live capture at most 494 pairs, 340 at risers, 33 box hits, 1,751 humps and 5 sets over the cap; on the fixtures no floor busy and humps equal to `levels off`. Every live floor that crosses is busy, so on this capture auto draws as `on`; a sparser live floor would keep its humps. With bundling off, the demo's ground floor washboards (a column humps three times within 4.8) and takes levels. On a live run of the user's own processes (943 towers, 1,169 relations, levels auto, a headless viewer), `state` sampled every two seconds showed routing's latency at 569 ms median and 585 ms at most, routing's main-thread work at most 0.6 ms per frame, and 59 to 62 frames per second; an earlier run of 1,210 relations peaked at 984 ms.
  - **Built beside the record, since review:** lanes take a total order (group, start, route, leg) and a riser shaft's rows gather floor by floor, so one input routes one way; the skip hash is keyed per run (ADR-313 §5); `state` reports `latency_ms` and `pending`, and `frame_ms_max` counts every frame's routing work since the last `state`; any tower moving, resizing or going triggers a pass, since every box is an obstacle; trays never merge into a grown box on a quiet floor; terminal placement (ADR-303) counts a band up to the top of the level stack as on its floor.
  - **Still differs from the record:**
    - **Stale results land.** Decision 5 drops a result that finishes behind newer inputs, by generation, unless the drawn routing is already behind. As built, every finished pass lands, and the pass for the newer inputs starts the next frame. The landed routing is consistent in itself, and its readers look up towers by key, so a tower that has gone does no harm. Dropping is deferred until the latency observable shows landing stale passes costs more than it saves.
    - **Kept graphs are not built.** Each pass builds every floor's tray graph anew. The prototype measured no gain from keeping them (534.8 ms fresh, 535.7 ms kept), so this waits on the per-edge cost the open question on pass time names.
    - **Riser placement changed before decision 6.** Decisions 6 and 7 keep ADR-301 §10's riser placement until the 3-D graph is built. #89 places them already: a riser stands off the column it lands at by half the widest tray on that gap line across the floors it passes, plus a riser's run, and a row a riser climbs from shares lanes with the rows on its gap line on every floor the riser passes (a shaft). It lands because it cut riser overlaps without the 3-D graph (live, both on, 340 to 219, with dense seed 7 from 18 to 0). Decision 6 still owns riser placement and replaces this when built.
    - **The quiet floors of a busy pass are drawn from a second layout.** A busy floor's riser rows keep their own lines, and a shaft's lanes span floors, so a quiet floor's trays in the drawn routing can differ slightly from the layout its crossings were counted on. Hysteresis judges a floor by the counted layout.
    - **Forcing a mode clears the memory.** `levels on` or `off` keeps no busy floors, so returning to `auto` starts every floor quiet.
    - **Humps on quiet floors keep ADR-301's 0.3 slopes**, off the lattice decisions 2 and 3 put them on (#134).
  - **Filed, not built:** humps on the lattice (#134); tests for coalescing passes, stable bus entities and dense-scene overlaps (#135); buses measured against beam riser spots (#136); the job's scheduling split from the system, and the routing tests from `routes/mod.rs` (#137).
