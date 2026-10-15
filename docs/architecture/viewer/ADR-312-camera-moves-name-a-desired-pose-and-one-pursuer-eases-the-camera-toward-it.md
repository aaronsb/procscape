---
contract: adr/v1
kind: decision
verb: add
capability: interaction
basis:
  - operator: aaronsb
    level: directed
    said: "in the control panel I'd like to add a camera option for flying to/from objects. if an object is double clicked, we can immediately (with no interpolation) focus on that object, or we can 'fly to' an object. fly to has a speed that can be controlled. I'd like to eventually be able to follow a bus line. this means that we can follow the bus to its origin or its destination. the camera should average it's target between looking at the bus and the farther destination. the camera should always interpolate it's current position to the animated following position. if the camera has to turn more than 180 degrees in a different direction to see the destination, then we allow a certain amount of orienting padding that gives time for the camera to swing around to its desired target view. this means that we need a generalized camera sequencing system that can be reusable"
    via: session message while inspecting make preview on a live collector
  - operator: aaronsb
    level: directed
    said: "a little addition when the bus following reaches its conclusion the camera lands on gazing at the destination"
    via: session message while inspecting make preview on a live collector, relayed by the coordinating session while this record was drafted
  - evidence: "Reading of the viewer on main at 31c9b45: camera.rs keeps the camera as an OrbitCamera (target, yaw, pitch, distance; pitch clamped to 0.05..1.5 rad and distance to 5..5000) whose transform apply_orbit derives when the orbit changes, and a FlyCamera (yaw, look pitch) inserted while F's fly mode runs, with switch_mode turning one into the other without moving the view (to_orbit lands the target on the floor point the view meets, or 40 ahead, and tilts a level or upward view down to the orbit's lowest pitch); follow_key_light points the key light from the camera's facing in either mode; orbit_input gives a gesture to whichever of panel or scene it was pressed over (PanelGesture). Nothing animates the camera: the layout's first fit (towers.rs fit) and the dev socket's orbit and look set it outright. towers.rs glides towers to new spots over 0.6 s after Rearrange (R, link.rs). select.rs turns a left press and release within 5 px into a SelectRequest and knows no double click. routes/mod.rs gives each routed relation a Strand: its centreline's corners from the lower identity's port to the other's, per-segment bus counts (a trunk's segments carry several), corner radii, and whether a pipe's data runs against the points' order; sweep.rs rounds the corners into in-plane bends (radius 0.5) on the floor and flatwise bends (0.2) where the band climbs. dev.rs offers state, orbit, look, fly, select and click; camera.rs is 498 lines"
  - evidence: "GitHub issue #71 (open; work on branch feat/bus-inspector, nothing pushed yet): clicking a bus selects it, its panel names both ends, the kind and a pipe's direction, lists a trunk's buses, and anchors at the point that was clicked. Issues #73 (ramps at fixed grades, 0/30/60/90) and #76 (crossings at flight levels instead of humps), both open, would change how a strand climbs; bundled routing is in progress on branch feat/bundled-routes"
  - upstream: "ADR-310, 'One control panel of window shades: the legend's rows become toggles, each control one state with three routes in' (status proposed; draft PR #74, https://github.com/aaronsb/procscape/pull/74, branch adr/control-panel, not on main): a View shade listing Fly (F), Rearrange (R), Fit all (Home), Dock inspector (I), Clear selection (Esc) and Fold panel (N); every control one value with three routes in (its row, its key where it has one, and the dev socket's `control <id> [<value>]`), named in one registry as `<shade>.<row>`; the panel's state saved to viewer.toml, unknown keys ignored and missing ones defaulted; changes from the dev socket kept out of the file; the camera not saved"
  - upstream: "ADR-311, 'Inspector panels hold a slot per kind: a part's panel ties to its parent's, an independent object's stands alone' (status proposed; draft PR #77, https://github.com/aaronsb/procscape/pull/77, branch adr/page-inspector at 61f93cd, not on main): three panel slots, process, memory (a slice of the selected tower, anchored at the centre of its stripe as drawn) and bus (independent of the process selection, opened by a click on any bus segment, anchored at the point on its centreline nearest the click and on the chosen bus's lane in a trunk, a trunk's buses listed in collapsible sections with a text filter, the chosen bus coloured along its whole route); `Esc` closes memory, then bus, then the selection; dev routes `bus <pid> <pid> <kind>` and `bus none`"
  - standard: "Jarke J. van Wijk and Wim A. A. Nuij, 'Smooth and efficient zooming and panning', Proc. IEEE Symposium on Information Visualization (InfoVis) 2003, pp. 15-22: the path between two views that zooms out and back in so the perceived speed stays constant, its length S in a metric of screen widths, a duration S/V, and the defaults rho = 1.42 and V = 0.9 its user tests suggested (as d3-interpolate's interpolateZoom and Polymaps carry them)"
  - standard: "Thomas Lowe, 'Critically Damped Ease-In/Ease-Out Smoothing', Game Programming Gems 4 (2004): a critically damped spring stepped by its exact solution, which follows a moving goal with no overshoot and gives the same motion at any frame rate"
  - precedent: ADR-301
  - precedent: ADR-302
  - precedent: ADR-309
observable:
  - "see: in procscape --demo, a double click on sshd's tower selects it as a single click does, and the camera flies to frame it, centred, from the side it was already looking from, in about a second; with the View shade's Camera › Double-click set to Snap, the same double click frames it in one frame"
  - "see: a drag or a scroll during a flight stops it where it is and the orbit carries on from there with no jump; Esc stops it and leaves the selection; F during a flight enters fly mode from where the camera is"
  - "see: Home flies to the layout's fit the same way, or snaps there under Snap"
  - "see (phase 2): with a pipe selected, the bus panel's Follow to destination brings the camera behind the clicked point, then rides 2 above and 4 behind the band to the reader's tower, looking mostly along the band and turning to the tower over the last stretch; pressing Follow to origin half way, the camera stops advancing while it swings round, then accelerates back to speed before the swing has quite finished; at the end it lands framing the destination tower and holds, the bus panel still open"
  - "run: cargo test -p procscape camera, with a fixed time step: the pursuer's frame-rate independence at 30, 60 and 144 Hz, a cut, a flight's duration and its clamps, a moving target, interruption and the hand-off to orbit without a jump, double-click detection, and framing for each object kind; in phase 2, the eye's averaged height over a riser and a ramp, the look blend's weight, padding holding progress past 90° and the clock's 0.6 s climb back to speed, the landing, and a follow re-resolved after a reroute"
  - "run: the dev socket's `time step 16.667`, `camera focus 790`, `wait 90`, then `camera`, which replies with the orbit driver and a target at sshd's tower's centre; in phase 2, `bus <pid> <pid> <kind>` (ADR-311, #71), `camera follow destination` and `camera` reporting the follow's progress and its clock rate"
  - "run: docs/scripts/visual-guide --check, with docs/scripts/visual-guide adr-312 drawing this record's concept sheet"
agent:
  name: claude
  model: claude-opus-5-5
considered:
  - operator: aaronsb
    said: "yes slow past 45 and hold past 90, and if the turn isnt completed in time, it's allowable to have some overlap as the position of the camera movement begins (finishing a turn while accelerating to follow the path)"
    via: written answer to ADR-312's not-confident probe (turnaround), whether slowing past 45 degrees and holding past 90 is the moment meant or only near-complete reversals; relayed verbatim by the coordinating session, 2026-10-15
    covers: [turnaround]
  - operator: aaronsb
    said: "Keep the bus selected (Recommended)"
    via: the operator's choice in a session question on whether a follow's landing selects the destination, over 'Select the destination'; the option labels were written by the agent; relayed by the coordinating session, 2026-10-15
  - operator: aaronsb
    said: "⅓ toward destination, full near the end"
    via: the operator's choice in a session question on the follow's look blend, over 'Even split all the way'; the option labels were written by the agent; relayed by the coordinating session, 2026-10-15
status: proposed
date: 2026-10-15
deciders:
  - aaronsb
related: []
---

# ADR-312: Camera moves name a desired pose and one pursuer eases the camera toward it

## Summary

- **Decided:** The camera gets one sequencing system. A *move* says where the camera should be each frame, as a desired pose: an eye point and a look direction, with up always the world's up. A single *pursuer* moves the actual camera toward that pose with a critically damped spring, the same at any frame rate, and caps how fast the view may turn. A *sequence* chains moves. The moves are Cut (snap, no easing), FlyTo (to an object's framing, along a zoom-out-and-in path at a set speed), Follow (along a path), Hold and Orbit (a turntable). Orbit and fly mode stay the user's own drivers; a sequence takes over from either and hands back to the orbit when it ends. Any drag or scroll in the scene, `F` or `Esc` stops a sequence where the camera stands. A double click on any selectable object selects it, as one click does, and focuses it; a View-shade setting chooses snap or fly. Each object kind supplies a framing (centre, radius and the angles it is best seen from), and one rule turns a framing into a pose. Following a bus is the first path client: the camera rides behind and above the bus's own centreline toward the end chosen, looks along a blend of a point ahead on the bus and the end's tower, slows while the turn it needs passes 45° and holds past 90°, then accelerates back to speed as the swing finishes, so turn and travel overlap; it lands framing the destination and holds. Phase 1 is the pursuer, Cut, FlyTo, Hold, double click and the settings; phase 2 is Follow and its padding, once buses can be selected (#71).
- **Trades away:** Flights and follows take time a cut would not. Flights pass through towers rather than around them. The pursuer lags a moving goal by about a quarter of a second, so a follow trails its bus a little. Double click joins the pointer's vocabulary. The camera module grows from one file to a small tree.
- **One-way?** No. A camera module, four setting rows and some dev routes, with no wire state; the four keys it adds to ADR-310's settings file are ignored when unknown, so removing them is free. Reversible in one session.
- **Probes:** *Confident (focus):* you asked that double clicking an object either jumps straight to it or flies there at a speed you set. A double click on anything you can click centres it, seen from the side you were already looking from, and a choice in the control panel's View section picks jump or fly, with a speed slider for flying. Is that it? *Not confident (turnaround):* you said that when the camera has to turn more than 180 degrees to see the destination, it should get time to swing around. A turn can be measured only the short way round, which is never more than 180 degrees, so I read you as meaning "when what the camera should look at is behind it". The follow slows once the needed turn passes 45 degrees and stops advancing past 90 degrees until the camera has swung round. Is that the moment you meant, or only for near-complete reversals?
- **Inversion:** Between a camera that only jumps (cheap, but every jump loses the reader's place) and one animated by per-feature tweens (smooth, but each feature solves its own easing, interruption and hand-off, and they fight). The answer splits the two: moves only say where the camera should be, and one pursuer owns how it gets there.

## Context

The camera has two drivers today, both the user's: the orbit (drag, pan, scroll) and fly mode (`F`). Nothing moves the camera on its own except the layout's first fit and the dev socket, which set it outright. The operator asked for a camera that can fly to an object or snap to it on a double click at a controllable speed, and later follow a bus to either end, always easing toward an animated goal and given time to swing round when the goal turns behind it. That is a general need: the capture journal, guided tours and scripted captures all want the camera driven by something other than the mouse. So this record decides the mechanism, and focus and bus-following are its first clients.

The pieces it touches are partly in flight. Bus selection, with a panel anchored where the bus was clicked, is being built for #71. Routing may change how strands climb (#73, #76) and bundle (branch `feat/bundled-routes`). The control panel is a proposed record on an open PR (ADR-310, draft PR #74), as are the inspector's three panel slots for a process, a memory slice and a bus (ADR-311, draft PR #77). Neither is on main. This record names its rows and framings against those drafts and holds if they change shape.

## Decision

1. **The mechanism: move, desired pose, pursuer, sequence.**
   - **Pose.** A pose is an eye point, a look direction as yaw and look pitch (fly mode's convention: yaw as the orbit's, pitch negative looking down), and a focus distance, the distance to what is looked at. Up is the world's +y, always; the camera never rolls. Look pitch stays within fly mode's ±1.5 rad.
   - **Move.** A move is data: its kind and its parameters, such as a target object, a speed or a duration. Each frame it is given what it reads (the time step, the geometry it follows, read afresh, and the pursuer's current error) and returns the desired pose and whether it has finished. A move never writes the camera. Because moves are data, the dev socket can parse them, tests can build them, and a later recorder can save and replay them. A new kind adds one variant and one module; the runner and the pursuer do not change.
   - **Pursuer.** One system moves the actual camera toward the desired pose every frame. The eye point, the yaw (on the shorter way round), the look pitch and the focus distance each follow a critically damped spring stepped by its exact solution. With the goal at rest, the error `x` and velocity `v` advance over a step `dt` as `x' = (x + (v + ωx)·dt)·e^(−ω·dt)` and `v' = (v − ω(v + ωx)·dt)·e^(−ω·dt)`. So the motion is the same at 30 Hz as at 144 Hz, never overshoots, and eases in from a standstill. The time constant `1/ω` is 0.12 s by default: an eye at rest settles within 1% of a new goal in about 0.8 s, and trails a goal moving at steady speed by `2/ω`, 0.24 s of its travel. The view's turning speed is capped at 120°/s, so a sudden goal behind the camera is turned to, not whipped to. A Cut bypasses the springs: it sets the actual pose to the desired one and zeroes every velocity.
   - **Sequence.** A sequence is a list of moves run in order. The next move starts when the current one finishes, from wherever the actual camera then is, carrying the pursuer's velocities so the joins do not jerk. The sequence ends when its last move has finished and the camera has settled: the eye within 0.1% of the focus distance of its goal, the angles within 0.2°, and every speed near zero. Every sequence's last pose is one the orbit can hold (pitch 0.05 to 1.5 rad, distance 5 to 5000); a move whose end the orbit could not hold ends at the nearest pose it can, so the hand-off never jumps.
   - **Drivers.** The camera has exactly one driver at a time: Orbit (the user's mouse), Fly (the user's keys and mouse look) or Sequence (the runner and pursuer). Orbit input runs only under Orbit, fly input only under Fly, and the pursuer only under Sequence, which writes the camera's transform directly. The key light keeps following the camera's facing, whoever drives it.
   - **Hand-off.** A sequence starts from the actual pose, from Orbit or from Fly; starting one while flying leaves fly mode and frees the pointer. When it ends, or is stopped, the orbit is rebuilt from where the camera stands: its target is the point the camera looks at, at the pose's focus distance, and its yaw, pitch and distance are taken from there, clamped as fly mode's exit clamps them. A Follow or FlyTo names that point as its object's centre, so the orbit then turns about the object.
   - **Interruption.** User input that would move the camera stops a running sequence, and the camera stays where it is:
     - a drag the camera would take (one pressed over the scene, per `PanelGesture`), as soon as it strays past the click slop of 5 px;
     - a scroll over the scene;
     - `F`, which enters fly mode from the actual pose;
     - `Esc`, which stops the sequence and does nothing else. The next `Esc` does what it did before: leave fly mode, or close the inspector's panels in their order (under ADR-311, if accepted, the memory panel, then the bus panel, then the selection).
     A new double click, a follow or `Home` replaces the running sequence, starting from the actual pose with its velocities. A single click does not stop a sequence, since a click never moves the camera. Rearrange (`R`) does not stop one either, because moves read their geometry afresh each frame (decision 4).

2. **The moves.**

   | Move | Desired pose | Finishes |
   |---|---|---|
   | Cut | the goal pose, applied at once with no easing | at once |
   | FlyTo | along a zoom-out-and-in path to a framing (decision 4) | when its path ends |
   | Follow | riding a path, behind and above it, looking ahead (decision 5) | at the path's end |
   | Hold | the pose it starts from, or one it is given | after its duration, or once settled |
   | Orbit | a turntable about a point at a yaw rate, keeping pitch and distance | after its duration |
   | (fly mode) | not a move: the user's own driver, which a sequence takes over from and hands back to orbit | — |

   Orbit is defined here for tours and captures. Nothing in phases 1 and 2 uses it, and it is built with its first client.

3. **Double click focuses; one click still selects.**
   - **Detection.** Two clicks make a double click when each passes today's click test (released within 5 px of where it was pressed), the second press comes within 400 ms of the first release, it lies within 5 px of the first click, and both pick the same object. 400 ms sits within the range desktop environments ship as their default. The test is a pure function of press and release times and positions, beside `Press::step`, and the times come from the real clock, since a double click is a human gesture. Tests feed it times.
   - **Coexistence.** The first click selects at once, as now, with no wait to see whether a second follows, so selecting never lags. The second click selects the same object again, which changes nothing, and then the focus starts. A second click on another object, or one too late, is a single click. A double click on empty floor clears the selection, as two clicks do, and moves nothing.
   - **What it does.** A double click on any selectable object (a tower, a terminal's end-piece, and, as they become selectable, a bus, a memory slice or a hull) starts a one-move sequence to that object's framing: a Cut under Snap, a FlyTo at the set speed under Fly. The panel opens as the single click opened it.
   - **`Home`** (ADR-310's fit all) goes through the same path to the layout's fit, the framing the first fit already computes, so it snaps or flies by the same setting.

4. **Framing an object, and FlyTo.**
   - **One rule.** Each object kind supplies a framing: a centre, a radius (its bounding sphere as drawn), and the yaw and pitch ranges it is best seen from. One function turns a framing and the current pose into a goal orbit. The yaw is the camera's current yaw moved into the kind's yaw range, if it has one; the pitch is the current pitch clamped into the kind's pitch range; the distance puts the sphere across 60% of the narrower field of view, `d = r / (0.6 · tan(fov/2))`, with the field of view read from the camera's projection, clamped to the orbit's 5 to 5000 and kept outside the object's box. The target is the centre. Keeping the current yaw means the camera arrives from the side it was already on, with the least turning.
   - **Per kind:**

     | Object | Centre | Radius | Seen from |
     |---|---|---|---|
     | Tower | its selection box's centre, half way up from floor to lid | half the box's diagonal | pitch 0.3 to 0.9 rad (17° to 52°); any yaw |
     | Terminal | its end-piece's centre | the end-piece's, at least 2, so its stub and the tower's face are in view | yaw within 60° of the tower's +z face, where terminals stand, so the tower never hides it; pitch 0.3 to 0.9 |
     | Bus | the point on its centreline the click picked (#71's anchor) | half the straight piece holding that point, between 2 and 20 | yaw across the piece, from the side nearer the current yaw; pitch 0.6 to 1.1, since buses lie flat |
     | Memory slice (ADR-311, draft) | the stripe's centre as drawn | the larger of its card's half-width and its half-height, at least 1.5 | pitch 0.1 to 0.5, onto the tower's side rather than its lid; any yaw |
     | Hull, once selectable | its footprint's centre, half way up its tallest member | half its bounding box's diagonal | pitch 0.5 to 1.0; any yaw |
     | Layout fit (`Home`) | the floor plan's middle | as `fit` in towers.rs computes now | the current yaw and pitch |

     A kind added later supplies a framing, and nothing else changes.
   - **The FlyTo path** follows van Wijk and Nuij's smooth zoom and pan. The camera's view is treated as a target point and a view width, `w = 2·d·tan(fov/2)` at distance `d`. The path between the start and the goal zooms out and back in so the perceived speed stays constant: a long hop rises and backs off to keep both ends in view, and a short one barely zooms. The curvature is ρ = 1.42. The path's length `S` is measured in screen widths and its duration is `S/V`, clamped to 0.3 to 6 s; the progress through it follows a cubic ease in and out, as d3's zoom transitions do. Yaw and pitch move from start to goal on the shorter way round, on the same eased progress. The goal is re-read every frame, keeping the progress, so a tower gliding after Rearrange is met where it ends up. When the object is gone (its process exited), the flight finishes at its last framing and hands off.
   - **Speed** is `V` in screen widths per second, scaled by the setting: the slider reads ×0.25 to ×4, default ×1, and ×1 is the paper's V = 0.9. A speed in screen widths keeps the setting's meaning at every scale: a hop between neighbours and a flight across the machine both feel like the same speed. A speed in world units would make short hops abrupt and long ones slow, and a fixed duration would make short hops sluggish and long ones whip.
   - **Geometry.** The path does not avoid towers, and an eye passing through one is drawn through, as fly mode already allows. This is accepted because the scene is open (convex boxes on a floor, no rooms or ceilings), the zoom-out lifts long flights above the towers, a flight lasts seconds, and the ends are clear by construction (the framing keeps the eye outside its object). A later change may raise the path's peak above the tallest box the straight path crosses. Its trigger is flights through towers being reported as confusing.

5. **Following a bus (phase 2).**
   - **What is followed** is the one bus the bus panel shows: the bus a single-bus segment carries, or the entry chosen from a trunk's list. That panel is ADR-311's bus slot (draft) and #71's work, independent of the process selection. Before an entry is chosen from a trunk's list, nothing is followed and the Follow buttons are disabled.
   - **The path** is that relation's own strand, sampled as `sweep.rs` rounds it, so the camera rides the curve that is drawn. The sampler moves out of the mesher so both share it. On a trunk the strand still belongs to one relation (`routes/mod.rs` keeps one per routed relation and only counts the buses a segment carries), so the camera rides the trunk's shared centreline while its bus is in it and leaves where the bus leaves.
   - **Direction.** A follow runs toward the destination or toward the origin. They are named as ADR-302 names a band's ends: the origin is a pipe's writer end, or otherwise the end the route starts from; the destination is the other end. For a socket or a shared resource both directions are equally valid, so the buttons name the processes ("Follow to origin · sshd 790").
   - **Progress** is distance along the path from the bus panel's anchor toward the chosen end. The anchor is the point on the centreline nearest the click, on the chosen bus's lane in a trunk (ADR-311). Without an anchor (the dev socket) it starts at the far end. It advances at the follow speed, in world units per second, times the padding factor (decision 6). World units suit a follow because the camera rides at a fixed small offset, where world distance is what the eye sees go by. The default is 12 units per second, about a cell, and the range is 2 to 60.
   - **The eye** rides behind and above the progress point. Its plan position is the path's plan, its horizontal projection, `B = 4` behind the progress point, so it trails round corners as a camera on rails would; before the path's start it extends back along the first leg. Its height is `H = 2` above the mean height of the path over the last `B` of progress. The mean smooths the 0.15 humps of today's crossings and #76's flight-level steps away. It turns a ramp at #73's grades into a gentler climb and a riser into a crane shot: the eye stays behind the riser's foot in plan and rises with it, looking up the climb with its look pitch clamped to −1.0 to +0.6 rad, never straight up.
   - **The look direction** blends two directions seen from the eye: toward a point `A = 6` ahead on the path, and toward the destination object's framing centre (the tower's box centre). It turns from the first toward the second by a weight that depends on the path left to run, `r`. The weight is ⅓ while `r ≥ 24`, about two cells, and rises to 1 by a smoothstep as `r` falls to 0. Far out, the camera mostly watches the bus and leans a third of the way toward where it is going; over the last stretch it turns fully onto the destination. The blend is of angles, not points, because a point blend with a destination far away swings the view almost entirely toward it.
   - **Landing.** When progress reaches the end, the camera lands gazing at the destination, as the operator added. The sequence goes on with a FlyTo to the destination object's framing, the framing a double click on it would give (decision 4), always flown and never cut so the follow does not end in a jump. It ends in a Hold on that framing until the camera settles, and control then returns to the orbit about the destination's centre. The blend has already turned the view fully onto the destination, so the landing is a short ease, not a swing.
   - **The selection stays as it was.** The landing does not select the destination process or open its panel; the bus panel stays open, tied to the bus. A camera move that changed the selection would break ADR-309's rule that only a click, `Esc` or the object's exit changes it. Under ADR-311's slots it would also replace the process the reader was reading, which a follow is a side trip from. The landing frames the destination, so one click selects it. The operator chose this.
   - **The whole follow is one sequence:** an approach to the follow's first pose (a Cut or FlyTo by the double-click setting), the Follow, the landing FlyTo, and the Hold. Stopping it anywhere hands off as decision 1 says.
   - **When routing changes** during a follow (a reroute, Rearrange, the trunk threshold), the strand is looked up again by its relation (its two ends and kind) and progress keeps its share of the path's length. A relation that has ended finishes the follow where the camera is, and control returns to the orbit.
   - **How a follow starts:** the bus panel's two buttons, "Follow to origin" and "Follow to destination", each naming its process; `G`, which follows the bus panel's bus toward the end set in the control panel and does nothing without one or while flying; and the dev socket (decision 8).

6. **Orienting padding.**
   - **The measure** is the yaw error: the difference between the actual camera's yaw and the desired pose's yaw, taken the shorter way round, so it lies between −180° and 180°. A turn of "more than 180 degrees" cannot be measured that way, so this record reads it as the desired view lying behind the camera: a yaw error past 90°.
   - **Padding** is time a path's progress spends slowed or held so the camera can swing round. Progress advances at the follow speed times the clock's rate `r`, between 0 and 1. Each frame the yaw error gives a target rate `f`: 1 while the error is within 45°, falling linearly to 0 at 90°, and 0 beyond, so progress slows past 45° and holds past 90°.
   - **Slowing is immediate, resuming is eased.** When `f` is below `r`, `r` drops to `f` at once, so the travel never runs ahead of the swing. When `f` is above `r`, `r` climbs toward it at most `1/0.6` a second: from a hold to full speed takes 0.6 s of steady acceleration, 20 units per second² at the default speed. So once the yaw error falls back under 90°, progress resumes and accelerates while the swing finishes. Turn and travel overlap; the follow does not wait for the turn to complete before moving, as the operator allowed.
   - **Its length** follows from the swing, computed afresh each frame rather than planned ahead. The turn is capped at 120°/s, so a full reversal holds about 0.75 s before the error is back under 90°, then accelerates while the last of the swing completes.
   - **When it engages.** The concept sheet runs these rules under a fixed step on a route that doubles back through two right-angle corners 6.5 apart. At the default 12 units per second the yaw error never passes 32°, because the look-ahead and the blend start each turn early, so ordinary corners need no padding. From about 24 units per second the same corners slow the follow without holding it. A follow turned round half way (the other button pressed) needs a 174° swing: progress holds for 0.7 s, then accelerates, reaching full speed at 1.3 s, as the swing finishes. So in practice the padding is what makes fast follows, reversals and goals that jump (a reroute, a new follow) safe to watch, and it stays out of the way otherwise.
   - **It is the runner's, not Follow's.** Any move that has a path and a clock (Follow, and later tours and recorded paths) runs its clock at `r`; a move without a path ignores it. FlyTo plans its own turning, so its yaw error stays small and `r` stays 1.

7. **The control panel.** A Camera group in ADR-310's View shade holds four rows, each a control under ADR-310's rules: one value, its row, a key where it has one, and the dev socket's `control <id> [<value>]`, saved under `[camera]` in the settings file.

   | Row | Id | Values | Default |
   |---|---|---|---|
   | Double-click | `camera.double-click` | `fly` or `snap` | `fly` |
   | Fly speed | `camera.fly-speed` | ×0.25 to ×4, a logarithmic slider | ×1 |
   | Follow speed | `camera.follow-speed` | 2 to 60 units per second | 12 |
   | Follow toward | `camera.follow-toward` | `destination` or `origin`, the end `G` follows to | `destination` |

   - **A dependency on ADR-310.** ADR-310 (draft) names a row by its shade, `<shade>.<row>`. These rows sit in a group within the View shade and are named by the group, `camera.*`, which needs ADR-310 to let a group within a shade name its rows. This record does not change ADR-310. If ADR-310 is accepted without that allowance, these rows take its rule as `view.camera-double-click`, `view.camera-fly-speed`, `view.camera-follow-speed` and `view.camera-follow-toward`, and the settings file keys follow.
   - The View shade also lists `G` (follow the bus panel's bus) beside its other keys. The rows of phase 2 (follow speed and toward) are not drawn until Follow exists, as ADR-310 decision 8 holds back what has nothing to control.

8. **The dev socket, and time in tests.**
   - **Routes:**
     - `camera` replies with the driver (`orbit`, `fly` or `sequence`), the actual pose, the desired pose, the yaw error, and, in a sequence, its moves, the running one's index and kind, and for a path its progress, length and padding factor;
     - `camera focus <pid> [<terminal class>]` focuses as a double click does, by the setting;
     - `camera cut <pid>` and `camera fly-to <pid> [<speed>]` force one or the other;
     - `camera fit` does what `Home` does;
     - `camera follow origin|destination [at <0..1>]` follows the bus panel's bus (opened by ADR-311's `bus <pid> <pid> <kind>`), from a share of its length;
     - `camera hold <seconds>` and `camera turn <degrees per second> <seconds>` (Orbit);
     - `camera run <move>; <move>; ...` runs a sequence of those moves;
     - `camera stop` stops it, as `Esc` would;
     - `dblclick <x> <y>`, beside `click`, double clicks at a viewport point.
     `state`'s camera member gains the driver and, in a sequence, the running move. These routes exist only in builds with the `dev` feature, as the socket does.
   - **Time.** Moves and the pursuer read Bevy's `Time`, never the wall clock. Tests drive the real systems in a bare app with Bevy's `TimeUpdateStrategy::ManualDuration` set to a fixed step (1/60 s unless a test varies it) and call `update` frame by frame. The dev socket's `time step <ms>` sets the same strategy in a running viewer and `time real` restores the default, so a headless capture with `wait <frames>` sees the same camera motion every run. The pursuer, the FlyTo path, framing, the padding factor, the eye's height and the double-click test are pure functions with unit tests of their own.

9. **Reuse.** The mechanism is built for clients beyond these two, none built here:
   - **The capture journal** (SPEC §11) can record the camera beside the frames, as the sequence of moves and user hand-offs, so a replay can fly the camera as it flew;
   - **guided tours**: a sequence of FlyTo, Hold and Orbit over chosen objects, such as a stratum's or a family's members;
   - **recorded sequences for headless captures**: a file of moves played under a fixed time step, with screenshots at marks, for documentation figures and visual regression.

10. **Code shape.** `camera.rs` becomes a `camera/` module: the plugin, `OrbitCamera` and the driver in `mod.rs`; `orbit.rs` and `fly.rs` for the user's drivers, as now; `pursue.rs` for the springs and the turn cap; `sequence.rs` for the runner, the hand-offs, interruption and padding; `framing.rs` for the framing rule; and one file per move under `moves/`. The objects' framings are supplied by the modules that own the objects, through one function per kind that reads their components, so the camera depends on a framing and not on towers, terminals or buses. The double-click test lives with `Press` in `select.rs`. Each file stays well under 500 lines.

11. **Phases.**
    - **Phase 1:** the drivers and hand-offs, the pursuer, the runner with interruption, Cut, FlyTo and Hold, framing for towers, terminals and the layout fit, double click, `Home` through the same path, the Double-click and Fly speed rows, the dev routes but `follow`, and the fixed-step tests. It needs nothing that is not on main, apart from the two rows, which wait for the control panel; until it lands, the dev socket's settings and the defaults stand in.
    - **Phase 2:** Follow with its eye, blend, padding and landing, the shared centreline sampler, the bus framing, the Follow speed and Follow toward rows, `G`, the bus panel's buttons and the `follow` route. It waits for bus selection (#71).
    - **Later:** the slice and hull framings as those objects become selectable, Orbit with its first client, and the clients in decision 9.

12. **Cost.** The pursuer steps four springs a frame. A follow samples one strand: its cumulative lengths are computed once per routing pass, and each frame does a binary search and a running mean over at most `B` of path. A FlyTo solves its path's closed form once a frame. Nothing allocates in steady state (SPEC §4).

The concept sheet shows a follow from above and from the side, the eye riding behind and above the strand, the look blend, the padding at a doubling-back, the landing, and the flow from move to camera:

![ADR-312 concept sheet: a bus-follow from above with the eye's path, the look blend and the padding held at a doubling-back; the same follow from the side over a hump, a ramp and a riser; the look weight and padding factor as curves; the landing framing the destination; and move to desired pose to pursuer to camera](figures/ADR-312-camera-sequencing.svg)

## Consequences

### Positive

- Every scripted camera motion, now and later, eases, stops and hands back the same way, because one pursuer moves the camera and one runner owns interruption.
- A double click gets the reader to an object without dragging and zooming, and the reader chooses whether the move is animated.
- Flights keep the reader's place: the zoom-out shows where the camera goes, and the speed means the same at every scale.
- A bus can be read end to end from close up, through trunks and climbs, ending on what it connects to.
- Camera motion is reproducible under a fixed step, so tests and headless captures can assert on it.

### Negative

- More code drives the camera: a runner, a pursuer, moves and framings where there were two input systems.
- A goal that moves is trailed by about a quarter of a second, so a follow sits slightly behind its own rule; lowering the time constant tightens it at the cost of smoothness.
- Flights can pass through towers.
- The follow's constants (4 behind, 2 above, 6 ahead, a third of the way, two cells, 45° and 90°, 120°/s) are first choices to be tuned on live layouts.
- A double click now does something, so a reader who clicks twice to make sure gets a camera move.

### Neutral

- SPEC §15 gains double click, the Camera rows, `G` and the stopping rules once each phase is built; the visual guide gains a camera sheet then.
- ADR-310's View shade gains a Camera group and `G`, and its id rule a case for groups within a shade.
- #71's bus panel gains the two Follow buttons and keeps its anchor as the follow's start.
- Routing changes (#73, #76, bundled routes) need nothing from the follow beyond a strand per relation.

## Alternatives Considered

- **Each feature animates the camera itself.** The simplest for the first feature, but every later one would solve easing, interruption, hand-off and frame-rate independence again, and two of them could drive the camera at once. Rejected for one pursuer.
- **Moves write the camera directly, with easing in each move.** Keeps moves self-contained, but a jump in a move's goal (a reroute, a target that glides) becomes a jump on screen. The operator asked for the camera to always ease toward the animated goal.
- **Exponential smoothing instead of a spring.** One line and also frame-rate independent, but it starts at full speed, so every move begins with a jerk. The critically damped spring eases in and out and still never overshoots.
- **Moves as trait objects.** Open to new kinds without touching an enum, but moves could no longer be parsed, compared in tests or saved for replay without a parallel description. Moves as data keep one form for all three.
- **Fly mode as a move.** It is driven by the user's keys and pointer lock, not by a goal pose, so it stays a driver that a sequence takes over from.
- **Waiting after the first click to tell a double click from a single one.** Avoids selecting on the way to a double click, but every single click would lag 400 ms. A double click's first half selecting is what a focus wants anyway.
- **A FlyTo speed in world units per second, or a fixed duration.** Covered under decision 4: the first makes short hops abrupt and long ones slow, the second the reverse.
- **A FlyTo path around the towers.** Possible with a clearance search, but costly for a motion that lasts seconds through an open scene; left with a trigger.
- **The follow's eye on the bus, looking along it.** Nearer the operator's "follow the bus", but the band fills the view and the turns whip the camera. Riding behind and above shows the bus ahead and what it runs past.
- **Blending look points rather than directions.** Simpler, but with a destination 200 units off a third of the way toward it is almost all of the angle.
- **Planned padding: a hold inserted before each turn the path will make.** Explicit, but it plans from the path while the need comes from the camera's actual heading, which a user's interruption, a reroute or a gliding tower changes. A factor from the live yaw error pads exactly as long as the swing takes.
- **Waiting for the swing to finish before moving again.** Simplest to state, but the camera would sit still through the last of every long swing. The operator allowed the turn and the travel to overlap.
- **Resuming at full speed once the error is back under 90°.** No added constant, but the camera would lurch from a standstill. The 0.6 s climb accelerates steadily instead.
- **Selecting the destination on landing.** Puts the destination's panel up at once, but a camera move would change the selection and replace the process the reader was reading. One click does it when wanted. The operator chose to keep the selection.

## Revisions

- 2026-10-15, while proposed, after the operator's answers under `considered`:
  - **Padding:** progress slows past 45° and holds past 90°, as drafted. Once the error is back under 90° it resumes and accelerates to speed over 0.6 s while the swing finishes, so turn and travel overlap; slowing stays immediate.
  - **Landing and blend:** the landing keeps the selection and the look blend stays ⅓ toward the destination, rising to full near the end, as the operator chose.
  - **ADR-311:** it is cited as revised to three panel slots (process, memory, bus). The followed bus is the bus panel's, and `Esc` follows that record's order once a sequence has stopped.
  - **Open points the agent settled:** `G` stays. The `camera.*` ids are recorded as a dependency on ADR-310, with the ids they take if ADR-310 keeps its rule.
  - **Probes:** the Summary's probes are kept as they were asked.
