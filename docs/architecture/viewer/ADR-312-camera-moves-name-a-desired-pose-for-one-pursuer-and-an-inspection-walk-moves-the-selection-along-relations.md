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
  - operator: aaronsb
    level: directed
    said: "clicking on a pipe I see the inspector and I think it's very usable. soemthing that ties in nicely with the flyto is this: double clicking on a process in the pipe list (that the other end of the pipe is connected to) can select/flyto that process. We need to have some navigation options that are enable/disableable and probably part of the general settings panel but as a small option right in the nav panes. if I select a process object, an option to select the largest set of related pipes to it (switching to a different pipe inspector) would be helpful. this way I'm not needing to do extra work to inspect the new thing. (this is an option, where we can retain the behavior we have now which is basically the default). then, in the pipe viewer, (especially for bundled pipes, but also for single pipes) the other end object (process, endpoint, open socket etc) should show in the pipe inspector. double clicking one of those travels or snaps to that, following the object. at the end of the travel, that new object is then selected, allowing the user to continue. we can amend the adr that holds the decision for selecting a destination object or not to allow this. this makes it so one can sort of just run a process pipe inspection walk when the options are activated."
    via: session message after using the bus inspector in make preview
  - operator: aaronsb
    level: guided
    said: "while probably implicit, our earlier choice of all pipes are splines that are then meshed with sections is probably what makes camera flight easy. something we might consider in the camera is interpolating some of the spline control points that are densly clustered, because 'riding the path on rails' for the camera view would visually look 'bumpy'"
    via: session message after using the bus inspector in make preview, relayed by the coordinating session while this record was revised
  - operator: aaronsb
    level: directed
    said: "the inspector window for the pipes could have a listing of various connectors to it's process too, if the user has already selected a process. (an intersection of selected process and pipes). If this intersection is valid then there's a list of other related pipe objects to that process. If the user picks one of those related pipe(s) (or bundles of pipes from the list) then that gets focused in the pipe inspector. this is an alternative way to navigate the pipes that are shown visually (they would be grouped/bundled the same way (and from the same data) that the viz bundles things). Since they're related objects, there shouldn't be a lot of visual churin in the inspector window.,"
    via: session message after using the bus inspector in make preview, relayed by the coordinating session while this record was revised
  - evidence: "Reading of the viewer on main at 3d4343e (after #82): camera.rs (554 lines) keeps the camera as an OrbitCamera (target, yaw, pitch, distance; pitch clamped to 0.05..1.5 rad and distance to 5..5000) whose transform apply_orbit derives when the orbit changes, and a FlyCamera (yaw, look pitch) inserted while F's fly mode runs, with switch_mode turning one into the other without moving the view; no light follows the camera any more, the sun and fill stand fixed (SPEC §13); every key binding runs only while egui does not hold the keyboard (keyboard_free); orbit_input gives a gesture to whichever of panel or scene it was pressed over (PanelGesture). Nothing animates the camera: the layout's first fit and the dev socket's orbit and look set it outright. select.rs keeps a process slot and a bus slot (SelectedBus), `Esc` closing the bus's before the process's, and turns a left press and release within 5 px into a SelectRequest; it knows no double click. routes/ keeps each relation as a Strand, a polyline whose corners stay sharp, with per-segment bus counts, nested corner radii and hops that add points over each crossing; sweep::samples rounds each corner into an arc of 5 straight pieces (radius 0.5 on the floor, 0.2 where the band climbs), and buses/lines.rs keeps those samples as each BusLine's drawn centreline beside its corners. BusKey is (a, b, kind), one relation per pair of processes and kind. inspector/bus.rs names a single bus's ends as plain labels (writer and reader for a pipe), and lists a stretch carrying several buses in sections by kind and then by hub, the end most of them share (the lower PID on a tie), each entry labelled with its other end; choosing an entry selects that bus. dev.rs offers `select bus <pid> <pid> [kind]` and `filter`. towers.rs glides towers to new spots over 0.6 s after Rearrange. egui 0.36's double-click delay defaults to 0.3 s"
  - evidence: "Measurement in this record's concept-sheet code (docs/scripts/visual_guide/camera_follow.py), on a route with a hop and four rounded bends, followed at 12 units per second under a fixed 1/60 s step: the drawn centreline turns at up to 6.2 rad per unit over any 0.25 of its length and the rail at up to 1.8, at most 0.78 from the centreline; the desired view's yaw accelerates at up to 107 rad/s² on the drawn line and 27 on the rail; after the pursuer, the camera's own yaw accelerates at about 5 to 6 rad/s² on either, and its eye's path turns at about 0.65 rad per unit on either"
  - evidence: "GitHub issues #73 (ramps at fixed grades, 0/30/60/90) and #76 (crossings at flight levels instead of humps, being prototyped), both open, would change how a strand climbs; bundled routing is in progress on branch feat/bundled-routes. The bus panel of #71 merged in #82, whose review fixed its headers to count the buses each list shows (64b0c2e). Issue #88 (open) has routing record a trunk id per segment, so the panel matches a stretch's buses by id rather than by geometry (`lines::carried` today)"
  - upstream: "ADR-310, 'One control panel of window shades: the legend's rows become toggles, each control one state with three routes in' (status proposed; draft PR #74, https://github.com/aaronsb/procscape/pull/74, branch adr/control-panel, not on main): a View shade listing Fly (F), Rearrange (R), Fit all (Home), Dock inspector (I), Clear selection (Esc) and Fold panel (N); every control one value with three routes in (its row, its key where it has one, and the dev socket's `control <id> [<value>]`), named in one registry as `<shade>.<row>`; the panel's state saved to viewer.toml, unknown keys ignored and missing ones defaulted; changes from the dev socket kept out of the file; a hidden category's buses with one end still shown drawn faint and pickable, a hidden object not"
  - standard: "Jarke J. van Wijk and Wim A. A. Nuij, 'Smooth and efficient zooming and panning', Proc. IEEE Symposium on Information Visualization (InfoVis) 2003, pp. 15-22: the path between two views that zooms out and back in so the perceived speed stays constant, its length S in a metric of screen widths, a duration S/V, and the defaults rho = 1.42 and V = 0.9 its user tests suggested (as d3-interpolate's interpolateZoom and Polymaps carry them)"
  - standard: "Thomas Lowe, 'Critically Damped Ease-In/Ease-Out Smoothing', Game Programming Gems 4 (2004): a critically damped spring stepped by its exact solution, which follows a moving goal with no overshoot and gives the same motion at any frame rate"
  - standard: "Cem Yuksel, Scott Schaefer and John Keyser, 'Parameterization and applications of Catmull-Rom curves', Computer-Aided Design 43(7), 2011: the centripetal parameterisation (alpha 0.5) of a Catmull-Rom curve never forms cusps or self-intersections within a segment and follows its control points more tightly than the uniform one"
  - precedent: ADR-301
  - precedent: ADR-302
  - precedent: ADR-309
  - precedent: ADR-311
amends:
  - ADR-311#decision
  - ADR-310#decision
observable:
  - "see: in procscape --demo, a double click on sshd's tower selects it as a single click does, and the camera flies to frame it, centred, from the side it was already looking from, in about a second; with the View shade's Camera › Double-click set to Snap, the same double click frames it in one frame"
  - "see: a drag or a scroll during a flight stops it where it is and the orbit carries on from there with no jump; Esc stops it and leaves the selection; F during a flight enters fly mode from where the camera is"
  - "see: Home flies to the layout's fit the same way, or snaps there under Snap"
  - "see (walk): with sshd selected and a bus of sshd's open, the bus panel names each bus's far end; with both Navigation options off, a double click on a far end flies there and changes neither panel; with Select on arrival on, the far end becomes the selection as the camera arrives; with Open related buses also on, the bus panel then lists that process's most numerous kind of bus, so double clicking again walks on"
  - "see (walk): a far end hidden by a filter shows dimmed and refuses the double click, naming the filter; Esc during a walk's flight stops it and nothing is selected"
  - "see (related buses): with bash selected and one of bash's buses open, the bus panel lists all of bash's buses, grouped as the scene groups them, their header counting what is listed; picking another entry or a group changes only the details and the highlight: the panel does not move or resize, its sections keep their order and open state, the list keeps its scroll and the filter its text, and the camera stays"
  - "see (follow): with a pipe chosen in the bus panel, Follow to destination brings the camera behind the clicked point, then rides 2 above and 4 behind on a rail that rounds bends and hops within 1 of the band, to the reader's tower, looking mostly along the band and turning to the tower over the last stretch; pressing Follow to origin half way, the camera stops advancing while it swings round, then accelerates back to speed before the swing has quite finished; at the end it lands framing the destination tower and holds"
  - "run: cargo test -p procscape camera, with a fixed time step: the pursuer's frame-rate independence at 30, 60 and 144 Hz, a cut, a flight's duration and its clamps, a moving target, interruption and the hand-off to orbit without a jump, double-click detection, and framing for each object kind"
  - "run: cargo test -p procscape walk: a walk step selecting on arrival or not, the bus panel opening on the arrival's largest set and its ties, Esc and a drag mid-flight selecting nothing, a far end that exits mid-flight, a hidden far end refused, a list entry's double click choosing and walking; the related-buses section shown only while the selected process is an end of what the panel shows, its groups and counts, and a pick leaving the panel's rect, sections' order and open state, scroll offset and filter text equal before and after while the details and highlight change"
  - "run: cargo test -p procscape follow, on a fixture with a hop, four bends and nested radii: the rail stays within 1.0 of the drawn centreline and turns at most 2 rad per unit over any 0.25 of its length; at 12 units per second the desired view's yaw accelerates at most 40 rad/s² and the camera eye's path turns at most 0.75 rad per unit; and the eye's averaged height over a riser and a ramp, the look blend's weight, padding holding progress past 90° and the clock's 0.6 s climb back to speed, the landing, and a follow re-resolved after a reroute"
  - "run: the dev socket's `time step 16.667`, `camera focus 790`, `wait 90`, then `camera`, which replies with the orbit driver and a target at sshd's tower's centre; `select bus 790 1201`, `navigation select-on-arrival on`, `walk 1201`, `wait 90`, then `state`, whose selected pid is 1201"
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
  - operator: aaronsb
    said: "Yes, that's the walk"
    via: the operator's choice in a session question on ADR-312's confident probe (walk), whether double clicking a far end in the pipe panel to fly there, select it on arrival and open its biggest group of pipes is the walk meant, over 'Not quite'; the option labels were written by the agent; relayed by the coordinating session, 2026-10-15
    covers: [walk]
  - operator: aaronsb
    said: "Kind it has most of"
    via: the operator's choice in a session question on ADR-312's not-confident probe (related), whether the largest set of related pipes is the kind of connection the process has most of or the busiest bundle leaving one side of its tower, over 'Busiest bundle on the tower'; the option labels were written by the agent; relayed by the coordinating session, 2026-10-15
    covers: [related]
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

# ADR-312: Camera moves name a desired pose for one pursuer, and an inspection walk moves the selection along relations

## Summary

- **Decided:**
  - **The camera:** one sequencing system. A *move* names where the camera should be each frame, as a desired pose; one *pursuer* eases the actual camera toward it with a critically damped spring, the same at any frame rate, turning no faster than 120°/s; a *sequence* chains moves (Cut, FlyTo, Follow, Hold, Orbit). Orbit and fly mode stay the user's drivers. A drag, a scroll, `F` or `Esc` stops a sequence where the camera stands.
  - **Double click** on any selectable object selects it as one click does and frames it, by snapping or flying at a set speed.
  - **The inspection walk:** navigation moves the selection along relations. The bus panel names each bus's far end; a double click on one travels there. Two options, both off by default so today's behaviour stays, make it a walk: *Select on arrival* makes the far end the selection when the camera arrives, and *Open related buses* opens the bus panel on a newly selected process's most numerous kind of bus. With both on, one double click after another walks process to process. The options live in the control panel's View shade and as small toggles in the panels' headers. While the selected process is an end of what the bus panel shows, the panel also lists all that process's buses, grouped as the scene groups them; picking one or a group moves the panel's selection and highlight there without moving the camera, and nothing else in the panel shifts.
  - **Following a bus** rides a camera rail: the drawn centreline thinned of clustered points and smoothed by a centripetal Catmull-Rom curve, within 1.0 of the band. The camera rides behind and above it, looks along a blend of the bus ahead and the destination, slows past a 45° turn and holds past 90°, accelerates back as the swing finishes, and lands framing the destination.
  - **Phases:** the camera core, then the walk, then Follow.
- **Trades away:** flights and follows take time a cut would not, and flights pass through towers. A goal is trailed by about a quarter of a second. Double click joins the pointer's and the panels' vocabulary. The walk's options add two settings and two toggles per panel header. A Back step is left out. This amends ADR-311's bus panel (what it lists, and a new kind of bus selection), which is accepted.
- **One-way?** No. Camera and selection code, six setting rows and some dev routes, with no wire state; the settings' keys are ignored when unknown, so removing them is free. Reversible in one session.
- **Probes:** *Confident (walk):* you asked to be able to walk from process to process through the pipe panel. With the two new navigation options on, double clicking the other end's name in the pipe panel flies there (or jumps, by your camera setting), selects that process as the camera arrives, and opens its biggest group of pipes, so you can keep going; with them off, a double click only moves the camera and nothing else changes from today. Is that the walk you meant? *Not confident (related):* I read "the largest set of related pipes" as the kind of connection the process has most of, such as its 14 unix sockets, listed in the pipe panel, with ties going unix, pipe, network, shared. Is that the set you meant, or the single busiest bundle leaving one side of its tower?
- **Inversion:** Between a camera that only jumps (cheap, but every jump loses the reader's place) and one animated by per-feature tweens (smooth, but each feature solves its own easing, interruption and hand-off, and they fight). The answer splits the two: moves only say where the camera should be, one pursuer owns how it gets there, and selection rides on the same travel only when the reader asks it to.

## Context

The camera has two drivers today, both the user's: the orbit (drag, pan, scroll) and fly mode (`F`). Nothing moves the camera on its own except the layout's first fit and the dev socket, which set it outright. The operator asked for a camera that can fly to an object or snap to it on a double click at a controllable speed, and follow a bus to either end, always easing toward an animated goal and given time to swing round. That is a general need: the capture journal, guided tours and scripted captures all want the camera driven by something other than the mouse. So this record decides the mechanism, and its first clients.

The bus panel (ADR-311, accepted; #82, merged) made buses inspectable. Using it, the operator asked for navigation along them: double click the process at a bus's other end to travel there and, if asked, select it and open its buses, so an inspection can walk the graph without extra clicks. That generalises past buses: a panel that names a related object can take the reader to it. The operator also noted that riding a bus's centreline directly would look bumpy where its points cluster. The centreline is not a spline: routing keeps a polyline with sharp corners, the sweep rounds each corner into short straight pieces, and hops add more. So the camera rides a smoothed rail derived from it.

Pieces it touches are still in flight. Routing may change how strands climb (#73, #76) and bundle (branch `feat/bundled-routes`). The control panel is a proposed record on an open PR (ADR-310, draft PR #74), not on main. This record names its rows against that draft and holds if it changes shape.

## Decision

1. **The mechanism: move, desired pose, pursuer, sequence.**
   - **Pose.** A pose is an eye point, a look direction as yaw and look pitch (fly mode's convention: yaw as the orbit's, pitch negative looking down), and a focus distance, the distance to what is looked at. Up is the world's +y, always; the camera never rolls. Look pitch stays within fly mode's ±1.5 rad.
   - **Move.** A move is data: its kind and its parameters, such as a target object, a speed or a duration. Each frame it is given what it reads (the time step, the geometry it follows, read afresh, and the pursuer's current error) and returns the desired pose and whether it has finished. A move never writes the camera, and never changes the selection. Because moves are data, the dev socket can parse them, tests can build them, and a later recorder can save and replay them. A new kind adds one variant and one module; the runner and the pursuer do not change.
   - **Pursuer.** One system moves the actual camera toward the desired pose every frame. The eye point, the yaw (on the shorter way round), the look pitch and the focus distance each follow a critically damped spring stepped by its exact solution. With the goal at rest, the error `x` and velocity `v` advance over a step `dt` as `x' = (x + (v + ωx)·dt)·e^(−ω·dt)` and `v' = (v − ω(v + ωx)·dt)·e^(−ω·dt)`. So the motion is the same at 30 Hz as at 144 Hz, never overshoots, and eases in from a standstill. The time constant `1/ω` is 0.12 s by default: an eye at rest settles within 1% of a new goal in about 0.8 s, and trails a goal moving at steady speed by `2/ω`, 0.24 s of its travel. The view's turning speed is capped at 120°/s, so a sudden goal behind the camera is turned to, not whipped to. A Cut bypasses the springs: it sets the actual pose to the desired one and zeroes every velocity.
   - **Sequence.** A sequence is a list of moves run in order. The next move starts when the current one finishes, from wherever the actual camera then is, carrying the pursuer's velocities so the joins do not jerk. The sequence ends when its last move has finished and the camera has settled: the eye within 0.1% of the focus distance of its goal, the angles within 0.2°, and every speed near zero. Every sequence's last pose is one the orbit can hold (pitch 0.05 to 1.5 rad, distance 5 to 5000); a move whose end the orbit could not hold ends at the nearest pose it can, so the hand-off never jumps.
   - **Arrival.** A move that travels to an object (a FlyTo, a Cut, a Follow's landing) names it, and the runner announces an arrival, naming that object, when the move finishes. The camera knows nothing of selection; the selection's own system decides what an arrival does (decision 7).
   - **Drivers.** The camera has exactly one driver at a time: Orbit (the user's mouse), Fly (the user's keys and mouse look) or Sequence (the runner and pursuer). Orbit input runs only under Orbit, fly input only under Fly, and the pursuer only under Sequence, which writes the camera's transform directly. The lights stand fixed in the world (SPEC §13), so nothing about lighting depends on the driver. Every key named here acts only while egui does not hold the keyboard, as every key binding does.
   - **Hand-off.** A sequence starts from the actual pose, from Orbit or from Fly; starting one while flying leaves fly mode and frees the pointer. When it ends, or is stopped, the orbit is rebuilt from where the camera stands: its target is the point the camera looks at, at the pose's focus distance, and its yaw, pitch and distance are taken from there, clamped as fly mode's exit clamps them. A Follow or FlyTo names that point as its object's centre, so the orbit then turns about the object.
   - **Interruption.** User input that would move the camera stops a running sequence, the camera stays where it is, and no arrival is announced:
     - a drag the camera would take (one pressed over the scene, per `PanelGesture`), as soon as it strays past the click slop of 5 px;
     - a scroll over the scene;
     - `F`, which enters fly mode from the actual pose;
     - `Esc`, which stops the sequence and does nothing else. The next `Esc` does what it did before: leave fly mode, or close the inspector's panels in ADR-311's order.

     A new double click, a walk step, a follow or `Home` replaces the running sequence, starting from the actual pose with its velocities. A single click does not stop a sequence, since a click never moves the camera. Rearrange (`R`) does not stop one either, because moves read their geometry afresh each frame (decision 4).

2. **The moves.**

   | Move | Desired pose | Finishes |
   |---|---|---|
   | Cut | the goal pose, applied at once with no easing | at once |
   | FlyTo | along a zoom-out-and-in path to a framing (decision 4) | when its path ends |
   | Follow | riding a rail, behind and above it, looking ahead (decision 5) | at the rail's end |
   | Hold | the pose it starts from, or one it is given | after its duration, or once settled |
   | Orbit | a turntable about a point at a yaw rate, keeping pitch and distance | after its duration |
   | (fly mode) | not a move: the user's own driver, which a sequence takes over from and hands back to orbit | — |

   Orbit is defined here for tours and captures. Nothing in these phases uses it, and it is built with its first client.

3. **Double click focuses; one click still selects.**
   - **Detection in the scene.** Two clicks make a double click when each passes today's click test (released within 5 px of where it was pressed), the second press comes within 400 ms of the first release, it lies within 5 px of the first click, and both pick the same object. 400 ms sits within the range desktop environments ship as their default. The test is a pure function of press and release times and positions, beside `Press::step`, and the times come from the real clock, since a double click is a human gesture. Tests feed it times.
   - **Detection in panels.** A panel row's double click is egui's own, with egui's double-click delay raised from its default 0.3 s to the scene's 0.4 s, so one gesture has one timing wherever it is made.
   - **Coexistence.** The first click does what a single click does at once, with no wait to see whether a second follows, so nothing lags. The second click repeats it, which changes nothing, and then the double click acts. A second click on another object, or one too late, is a single click. A double click on empty floor clears the selection, as two clicks do, and moves nothing.
   - **What it does in the scene.** A double click on any selectable object (a tower, a terminal's end-piece, a bus, and, as they become selectable, a memory slice or a hull) starts a one-move sequence to that object's framing: a Cut under Snap, a FlyTo at the set speed under Fly. The panel opens as the single click opened it.
   - **`Home`** (ADR-310's fit all) goes through the same path to the layout's fit, the framing the first fit already computes, so it snaps or flies by the same setting.

4. **Framing an object, and FlyTo.**
   - **One rule.** Each object kind supplies a framing: a centre, a radius (its bounding sphere as drawn), and the yaw and pitch ranges it is best seen from. One function turns a framing and the current pose into a goal orbit. The yaw is the camera's current yaw moved into the kind's yaw range, if it has one; the pitch is the current pitch clamped into the kind's pitch range; the distance puts the sphere across 60% of the narrower field of view, `d = r / (0.6 · tan(fov/2))`, with the field of view read from the camera's projection, clamped to the orbit's 5 to 5000 and kept outside the object's box. The target is the centre. Keeping the current yaw means the camera arrives from the side it was already on, with the least turning.
   - **Per kind:**

     | Object | Centre | Radius | Seen from |
     |---|---|---|---|
     | Tower | its selection box's centre, half way up from floor to lid | half the box's diagonal | pitch 0.3 to 0.9 rad (17° to 52°); any yaw |
     | Terminal | its end-piece's centre | the end-piece's, at least 2, so its stub and the tower's face are in view | yaw within 60° of the tower's +z face, where terminals stand, so the tower never hides it; pitch 0.3 to 0.9 |
     | Bus | the point on its centreline the click picked (the bus panel's anchor) | half the straight piece holding that point, between 2 and 20 | yaw across the piece, from the side nearer the current yaw; pitch 0.6 to 1.1, since buses lie flat |
     | Memory slice (ADR-311) | the stripe's centre as drawn | the larger of its card's half-width and its half-height, at least 1.5 | pitch 0.1 to 0.5, onto the tower's side rather than its lid; any yaw |
     | Hull, once selectable | its footprint's centre, half way up its tallest member | half its bounding box's diagonal | pitch 0.5 to 1.0; any yaw |
     | Layout fit (`Home`) | the floor plan's middle | as `fit` in towers.rs computes now | the current yaw and pitch |

     A kind added later supplies a framing, and nothing else changes.
   - **The FlyTo path** follows van Wijk and Nuij's smooth zoom and pan. The camera's view is treated as a target point and a view width, `w = 2·d·tan(fov/2)` at distance `d`. The path between the start and the goal zooms out and back in so the perceived speed stays constant: a long hop rises and backs off to keep both ends in view, and a short one barely zooms. The curvature is ρ = 1.42. The path's length `S` is measured in screen widths and its duration is `S/V`, clamped to 0.3 to 6 s; the progress through it follows a cubic ease in and out, as d3's zoom transitions do. Yaw and pitch move from start to goal on the shorter way round, on the same eased progress. The goal is re-read every frame, keeping the progress, so a tower gliding after Rearrange is met where it ends up. When the object is gone (its process exited), the flight finishes at its last framing, announces no arrival, and hands off.
   - **Speed** is `V` in screen widths per second, scaled by the setting: the slider reads ×0.25 to ×4, default ×1, and ×1 is the paper's V = 0.9. A speed in screen widths keeps the setting's meaning at every scale: a hop between neighbours and a flight across the machine both feel like the same speed. A speed in world units would make short hops abrupt and long ones slow, and a fixed duration would make short hops sluggish and long ones whip.
   - **Geometry.** The path does not avoid towers, and an eye passing through one is drawn through, as fly mode already allows. This is accepted because the scene is open (convex boxes on a floor, no rooms or ceilings), the zoom-out lifts long flights above the towers, a flight lasts seconds, and the ends are clear by construction (the framing keeps the eye outside its object). A later change may raise the path's peak above the tallest box the straight path crosses. Its trigger is flights through towers being reported as confusing.

5. **Following a bus.**
   - **What is followed** is the one bus the bus panel shows: the bus a single-bus stretch carries, or the entry chosen from a list. Before an entry is chosen from a list, nothing is followed and the Follow buttons are disabled.
   - **What the centreline is.** Routing keeps a bus as a `Strand`, a polyline whose corners stay sharp. `sweep::samples` rounds each corner into an arc of 5 straight pieces, at radius 0.5 on the floor and 0.2 where the band climbs, nested where buses turn together, and hops add points 0.3 apart over each crossing. `BusLine::drawn` keeps those samples. So the centreline is a polyline whose points cluster at every bend and hop, not a spline. A camera riding it directly would have its goal jolted at each cluster.
   - **The camera rail.** A Follow rides a rail derived from the drawn centreline, built when the follow starts and again when its bus is rerouted:
     1. **Thin:** keep the first point, each next point at least 2.0 from the last kept, and the last. This drops the clustered points of bends, hop climbs and nested radii.
     2. **Fit:** a centripetal Catmull-Rom curve (α = 0.5) through the kept points. It passes through them, so the rail sits on the bus wherever the bus runs straight; the centripetal form never makes cusps or loops; and each piece depends only on four neighbouring points, so a local reroute changes the rail locally. A cubic B-spline was the alternative: smoother still, but it does not pass through its points, so it cuts further inside and needs a solve to bound how far.
     3. **Bound:** the rail stays within 1.0 of the drawn centreline everywhere. Where the fit strays further, the whole centreline is thinned again at three quarters of the spacing and refitted, until it holds (down to a spacing of 0.4). Thinning everywhere again, rather than putting back single points, keeps clusters from returning. From 4 behind and 2 above, the view spans about 3.7 units vertically at the bus, so a cut of 1.0 keeps the band in the middle half of the frame. The largest cuts come at a port's stub and drop.
     4. **Parametrise by arc length:** the curve is sampled every 0.1 into a table of cumulative length, so progress at the follow speed moves at a constant speed along the rail.

     The progress, the eye's position and height and the look-ahead point are all measured on the rail. The pursuer stays as the second filter. On the concept sheet's fixture (a hop and four bends), the rail turns at most 1.8 rad per unit against 6.2 for the drawn line, and the desired view's yaw accelerates at most 27 rad/s² against 107. The camera's own motion after the pursuer is about as smooth either way at the default time constant. The rail is what lets that constant stay short, and what keeps the goal smooth where nested bends and runs of hops cluster more points. Under flight levels (#76), the rail follows each cruise level and rounds the ramps' ends within the same bound, so climbs read as eased, not stepped.
   - **On a trunk** the strand still belongs to one relation, so the rail runs along the trunk's shared centreline while the bus is in it and leaves where the bus leaves.
   - **Direction.** A follow runs toward the destination or toward the origin. They are named as ADR-302 names a band's ends: the origin is a pipe's writer end, or otherwise the end the route starts from; the destination is the other end. For a socket or a shared resource both directions are equally valid, so the buttons name the processes ("Follow to origin · sshd 790").
   - **Progress** is distance along the rail from the point nearest the bus panel's anchor toward the chosen end. Without an anchor (the dev socket) it starts at the far end. It advances at the follow speed, in world units per second, times the clock's rate (decision 6). World units suit a follow because the camera rides at a fixed small offset, where world distance is what the eye sees go by. The default is 12 units per second, about a cell, and the range is 2 to 60.
   - **The eye** rides behind and above the progress point. Its plan position is the rail's plan, its horizontal projection, `B = 4` behind the progress point, so it trails round corners as a camera on rails would; before the rail's start it extends back along the first leg. Its height is `H = 2` above the mean height of the rail over the last `B` of progress. The mean smooths what the rail leaves of humps and flight-level steps, turns a ramp at #73's grades into a gentler climb and a riser into a crane shot: the eye waits behind the riser's foot in plan and rises with it, looking up the climb with its look pitch clamped to −1.0 to +0.6 rad, never straight up.
   - **The look direction** blends two directions seen from the eye: toward a point `A = 6` ahead on the rail, and toward the destination object's framing centre (the tower's box centre). It turns from the first toward the second by a weight that depends on the rail left to run, `r`. The weight is ⅓ while `r ≥ 24`, about two cells, and rises to 1 by a smoothstep as `r` falls to 0. Far out, the camera mostly watches the bus and leans a third of the way toward where it is going; over the last stretch it turns fully onto the destination. The blend is of angles, not points, because a point blend with a destination far away swings the view almost entirely toward it. The operator chose this blend.
   - **Landing.** When progress reaches the end, the camera lands gazing at the destination, as the operator added. The sequence goes on with a FlyTo to the destination object's framing, the framing a double click on it would give (decision 4), always flown and never cut so the follow does not end in a jump. It ends in a Hold on that framing until the camera settles, and control then returns to the orbit about the destination's centre. The blend has already turned the view fully onto the destination, so the landing is a short ease, not a swing.
   - **What the landing selects.** The landing FlyTo announces an arrival at the destination, which decision 7 handles like a walk step's. With Select on arrival off, the default, the selection stays as it was and the bus panel stays open on the bus, as the operator first chose ("Keep the bus selected"). With it on, the destination becomes the selection as the camera arrives. The operator later asked for exactly this revision ("we can amend the adr that holds the decision for selecting a destination object or not to allow this"), so it revises the landing rule rather than reversing that answer, which stays the default.
   - **The whole follow is one sequence:** an approach to the follow's first pose (a Cut or FlyTo by the double-click setting), the Follow, the landing FlyTo, and the Hold. Stopping it anywhere hands off as decision 1 says, with no arrival.
   - **When routing changes** during a follow (a reroute, Rearrange, the trunk threshold), the bus is looked up again by its relation (its two ends and kind), its rail is rebuilt, and progress keeps its share of the rail's length. A relation that has ended finishes the follow where the camera is, and control returns to the orbit.
   - **How a follow starts:** the bus panel's two buttons, "Follow to origin" and "Follow to destination", each naming its process; `G`, which follows the bus panel's bus toward the end set in the control panel and does nothing without one or while flying; and the dev socket (decision 9).

6. **Orienting padding.**
   - **The measure** is the yaw error: the difference between the actual camera's yaw and the desired pose's yaw, taken the shorter way round, so it lies between −180° and 180°. A turn of "more than 180 degrees" cannot be measured that way, so this record reads it as the desired view lying behind the camera: a yaw error past 90°. The operator agreed.
   - **Padding** is time a path's progress spends slowed or held so the camera can swing round. Progress advances at the follow speed times the clock's rate `r`, between 0 and 1. Each frame the yaw error gives a target rate `f`: 1 while the error is within 45°, falling linearly to 0 at 90°, and 0 beyond, so progress slows past 45° and holds past 90°.
   - **Slowing is immediate, resuming is eased.** When `f` is below `r`, `r` drops to `f` at once, so the travel never runs ahead of the swing. When `f` is above `r`, `r` climbs toward it at most `1/0.6` a second: from a hold to full speed takes 0.6 s of steady acceleration, 20 units per second² at the default speed. So once the yaw error falls back under 90°, progress resumes and accelerates while the swing finishes. Turn and travel overlap; the follow does not wait for the turn to complete before moving, as the operator allowed.
   - **Its length** follows from the swing, computed afresh each frame rather than planned ahead. The turn is capped at 120°/s, so a full reversal holds about 0.75 s before the error is back under 90°, then accelerates while the last of the swing completes.
   - **When it engages.** On the concept sheet's route, which doubles back through two right-angle corners 6.5 apart, at the default 12 units per second the yaw error stays under 30°, because the look-ahead and the blend start each turn early, so ordinary corners need no padding. From about 24 units per second the same corners slow the follow without holding it. A follow turned round half way (the other button pressed) needs a swing of about 175°: progress holds for 0.7 s, then accelerates, reaching full speed at 1.3 s, as the swing finishes. So in practice the padding is what makes fast follows, reversals and goals that jump (a reroute, a new follow) safe to watch, and it stays out of the way otherwise.
   - **It is the runner's, not Follow's.** Any move that has a path and a clock (Follow, and later tours and recorded paths) runs its clock at `r`; a move without a path ignores it. FlyTo plans its own turning, so its yaw error stays small and `r` stays 1.

7. **The inspection walk: navigation moves the selection along relations.**
   - **The principle.** An inspected object's panel names the objects it relates to. A double click on one travels the camera to it, by the same camera setting as any double click. Two options, both off by default, turn travel into a walk: *Select on arrival* makes the object reached the selection, and *Open related buses* opens the next set of relations to walk. Each step crosses one relation, and the panel that opens offers the next. The bus panel is the first panel to offer this. Another panel that names a related object (the details panel's parent process, a memory slice's backing file once files are drawn) adopts the same row and gesture, and nothing else changes.
   - **Far ends in the bus panel** (amending ADR-311 decision 7):
     - Each end of a bus is shown as an object row: its kind's mark (a process's category swatch), its name and its PID. Today every bus joins two processes (ADR-200 pairs processes, and a `BusKey` holds two process identities), so every far end is a process. Terminals (ADR-303) are sockets with no bus and stay on their towers. Endpoints, off-host peers and devices join as row kinds when a bus can end at them (ADR-305 in draft PR #62 proposes them), with the same row and the same gesture.
     - **Which end is "other":** when the selected process is one of a bus's ends, the other end is its far end. The row is marked "far end", and the selected end keeps ADR-311's mark in the selection colour. When neither end is the selected process, a single bus offers both ends alike. A list's entry offers the end that is not its section's hub, as entries already read ("to bash · 1201").
     - Aggregated or single, every far end the panel names can be double clicked.
   - **Gestures in the bus panel:**
     - A single click on an end row selects that process without moving the camera, as ADR-311 decision 7 has it.
     - A single click on a list entry chooses that bus, as #82 built.
     - A double click on an end row is a walk step to that end.
     - A double click on a list entry chooses the bus with its first click and walks to its far end with its second.
   - **A walk step** is a one-move sequence to the far end's framing, a Cut under Snap or a FlyTo under Fly, whose goal follows the object while it moves (a tower gliding after Rearrange). While the camera travels nothing about the selection changes: the process slot and the bus panel stay as they were.
   - **Arrival, with Select on arrival on** (`navigation.select-on-arrival`, default off): when the travel move finishes (before the camera settles, so the walk stays brisk), the object reached becomes the selection. For a process it takes the process slot, which closes a memory panel under ADR-311's rules, and the bus panel stays in its own slot unless Open related buses replaces it. A camera move still never selects on its own: an arrival selects only the object that the reader's own gesture named, and only with the option on. This is ADR-309's click selecting, deferred until the camera has arrived. **With it off,** arrival changes nothing; today's behaviour.
   - **Open related buses** (`navigation.open-related-buses`, default off). Whenever a process becomes the selection, by a click, a double click, an arrival or the dev socket, the bus panel opens on that process's largest set of related buses, replacing what the bus slot held. With both options on, a double click on a far end lands on the next process and shows its buses, and the walk goes on.
     - **The largest set** is the process's buses of one kind, the kind it has most of; ties go in tray order (unix sockets, pipes, network sockets, shared resources).
     - **Why not "kind and far end":** a `BusKey` is one relation per pair of processes and kind, so that group always holds one bus.
     - **Why not the busiest stretch at the process's port:** buses share one band only past the trunk threshold, so below it a port stretch carries one bus too.
     - **A new kind of bus selection** (amending ADR-311 decisions 7, 8 and 12): a set held by its process and kind rather than by a clicked stretch.
       - It is tied at the end of the port stub where the set's first bus, by far end's PID, leaves the tower.
       - It lists as an aggregated stretch does, gathered under the process as hub, and colours every bus it holds until one is chosen.
       - It follows its relations as they come and go and survives reroutes. It closes when the set empties or the process exits.
       - A process with no buses leaves the bus slot as it was.
   - **Edge cases:**
     - **Hidden far end:** a far end hidden by a filter (ADR-310's faint buses, once that record lands) shows dimmed, with the row that hides it, and refuses the double click. A hidden object cannot be picked or selected under ADR-310, and a walk to it would land on nothing drawn.
     - **Off host:** no bus ends off-host today (ADR-303 counts such sockets on terminals), so there is nothing to walk to. An off-host endpoint, once drawn as a bus end, has a framing and walks like any object.
     - **Exited mid-flight:** the flight finishes at its last framing and announces no arrival, so nothing is selected. The bus panel follows ADR-311's lifecycle as the relation ends.
     - **Concealed:** under `--conceal` (ADR-400) another user's map is concealed, not the process. Its far end is named and walkable as any, and its memory panel shows positions as ADR-311 says. A name the collector could not read shows as "?" with its PID, and stays walkable.
     - **Interrupted:** `Esc`, a drag or a scroll mid-flight stops the travel where the camera is. There is no arrival, so nothing is selected; the next `Esc` closes panels as before.
     - **Replaced:** another double click mid-flight starts a new step from where the camera is, and the earlier step's arrival is dropped.
     - **Already selected:** a double click on the selected process's own row frames it and changes nothing else.
   - **The selected process's buses in the bus panel** (amending ADR-311 decision 7). This is a second way through the buses the scene draws: across one process's connections, where a walk step crosses to the next process.
     - **When it shows:** a process is selected, and the bus panel's selection touches it. That is, the chosen bus has the process as an end, or the clicked stretch or held set includes a bus that has it. The panel then gains a section, below what it shows now, headed with the process and how many buses it lists ("bash · 1201's buses · 5"). It closes when either condition stops holding.
     - **What it lists:** every bus of that process, the ones the panel holds included and marked "held". Listing all of them, rather than only the others, keeps the list the same as the reader moves through it.
     - **Grouping:** the list is grouped as the scene groups the buses, from the same routing data. Buses that leave the process on one trunk, or one bundle under bundled routing, form one collapsible group, and a bus that runs alone is its own entry. The source is the trunk id that routing records per segment (#88) once it lands. Until then the list groups by kind, as the panel's aggregated list does today. That interim grouping is named as such in the code and in SPEC §15, and is replaced when #88 lands.
     - **Picking:**
       - A single click on an entry focuses that bus in the same panel: it becomes the panel's chosen bus and the highlight, and its details show.
       - A single click on a group's header focuses the group: the panel holds it as it holds a clicked trunk, every bus in it highlighted until one is chosen.
       - The camera does not move.
       - The panel's tie moves to where the focused bus, or the group's first bus, leaves the selected process's tower, the ground the list shares.
       - A double click on an entry is a walk step to its far end, under the walk's options like any other.
     - **Stable layout.** While the panel's selection moves within one process's buses, by this list or by the list above it, the panel stays put. Its screen position and size, docked or floating, are held. So are its sections' order and each one's open or closed state, the related list's scroll position, and the filter text. Only the details section and the highlight change. A pick counts as a choice within the panel's current selection, as choosing from a trunk's list does (it keeps the selection's number), so everything keyed to the selection is kept. The panel keeps the position it last took while that position passes ADR-311's placement test, rather than placing itself afresh when its tie moves. This holds the operator's "there shouldn't be a lot of visual churn".
     - **Relation to Open related buses:** that option picks a starting point, the process's largest set, when a process becomes selected. This list then lets the reader move among the rest of the process's buses without selecting anything again. With the option on, the panel opens on a set of the selected process's own buses, so the list shows at once. With it off, the list shows once the reader opens a bus of the selected process.
     - **Counts:** each header counts the entries its list shows, as #82's review settled for the aggregated list. With a filter, a header reads matched of total. The panel's one filter narrows both lists.
     - **Hidden buses:** a bus hidden by a filter (ADR-310, once it lands) is listed dimmed with the row that hides it, and cannot be focused. A faint bus, one end hidden, can be focused.
   - **History.** A Back step, returning to the previous step's selection, bus panel and view, is not in this record (see Alternatives). Recommended: defer it. Its trigger is walks of more than a few steps becoming common, or the capture journal recording walks, which would give a history to step back through. Until then a walk can be retraced by double clicking the far end it came from, which the arrival's set usually lists.

8. **The control panel.** Two groups in ADR-310's View shade hold this record's settings, each row a control under ADR-310's rules: one value, its row, a key where it has one, and the dev socket's `control <id> [<value>]`, saved in the settings file.

   | Group | Row | Id | Values | Default |
   |---|---|---|---|---|
   | Camera | Double-click | `camera.double-click` | `fly` or `snap` | `fly` |
   | Camera | Fly speed | `camera.fly-speed` | ×0.25 to ×4, a logarithmic slider | ×1 |
   | Camera | Follow speed | `camera.follow-speed` | 2 to 60 units per second | 12 |
   | Camera | Follow toward | `camera.follow-toward` | `destination` or `origin`, the end `G` follows to | `destination` |
   | Navigation | Select on arrival | `navigation.select-on-arrival` | `on` or `off` | `off` |
   | Navigation | Open related buses | `navigation.open-related-buses` | `on` or `off` | `off` |

   - **Inline toggles.** The process panel's and the bus panel's headers each carry the two Navigation controls as small icon toggles, with the option's name on hover. Each toggle is bound to the same control as its row, so turning one changes the other and the saved file. This is a fourth route in beside ADR-310's three, for options that matter where the reader is working.
   - **Dependencies on ADR-310.** This record does not change ADR-310 (draft). It needs that record to accept three things:
     - a group within a shade naming its rows by the group (`camera.*`, `navigation.*`);
     - toggles inside other panels as a route to a control;
     - the walk's options among its saved settings.

     If ADR-310 is accepted without the first, these rows take its rule as `view.camera-…` and `view.navigation-…`, and the file's keys follow. Until a control panel exists, the options live in a viewer resource, reached by the inline toggles and the dev socket, and are not saved.
   - **Keys and drawing.** The View shade also lists `G` (follow the bus panel's bus) beside its other keys. A row is not drawn until what it controls exists, as ADR-310 decision 8 holds back what has nothing to control.

9. **The dev socket, and time in tests.**
   - **Routes:**
     - `camera` replies with the driver (`orbit`, `fly` or `sequence`), the actual pose, the desired pose, the yaw error, and, in a sequence, its moves, the running one's index and kind, the object it travels to, and for a path its progress, length and clock rate;
     - `camera focus <pid> [<terminal class>]` focuses as a double click does, by the setting;
     - `camera cut <pid>` and `camera fly-to <pid> [<speed>]` force one or the other;
     - `camera fit` does what `Home` does;
     - `camera follow origin|destination [at <0..1>]` follows the bus panel's bus (opened by `select bus <pid> <pid> [kind]`), from a share of its length;
     - `camera hold <seconds>` and `camera turn <degrees per second> <seconds>` (Orbit);
     - `camera run <move>; <move>; ...` runs a sequence of those moves;
     - `camera stop` stops it, as `Esc` would;
     - `walk <pid>` double clicks that process's row in the bus panel: a walk step, with an error when no bus panel is open or it names no such end;
     - `walk bus <pid> <pid> [kind]` double clicks that entry in the bus panel's list, choosing it and walking to its far end, with an error when the list holds no such bus;
     - `related <pid> <pid> [kind]` picks that bus from the selected process's list in the bus panel, and `related group <kind>` picks a group (by kind until #88's trunk ids name groups), with an error when no such list or entry is shown;
     - `navigation [<option> [on|off]]` reads or sets `select-on-arrival` and `open-related-buses`, until ADR-310's `control` takes their ids;
     - `dblclick <x> <y>`, beside `click`, double clicks at a viewport point.

     `state` gains the camera's driver, the running move, and a `walk` member: the object travelled to, whether its arrival will select, and the two options. These routes exist only in builds with the `dev` feature, as the socket does.
   - **Time.** Moves and the pursuer read Bevy's `Time`, never the wall clock. Tests drive the real systems in a bare app with Bevy's `TimeUpdateStrategy::ManualDuration` set to a fixed step (1/60 s unless a test varies it) and call `update` frame by frame. The dev socket's `time step <ms>` sets the same strategy in a running viewer and `time real` restores the default, so a headless capture with `wait <frames>` sees the same camera motion every run. The pursuer, the FlyTo path, framing, the rail, the padding factor, the eye's height, the largest set and the double-click test are pure functions with unit tests of their own.

10. **Reuse.** The mechanism is built for clients beyond these, none built here:
    - **The capture journal** (SPEC §11) can record the camera beside the frames, as the sequence of moves, walk steps and user hand-offs, so a replay can fly the camera as it flew;
    - **guided tours**: a sequence of FlyTo, Hold and Orbit over chosen objects, such as a stratum's or a family's members;
    - **recorded sequences for headless captures**: a file of moves played under a fixed time step, with screenshots at marks, for documentation figures and visual regression.

11. **Code shape.**
    - **The camera:** `camera.rs` becomes a `camera/` module: the plugin, `OrbitCamera` and the driver in `mod.rs`; `orbit.rs` and `fly.rs` for the user's drivers, as now; `pursue.rs` for the springs and the turn cap; `sequence.rs` for the runner, the hand-offs, interruption, arrivals and padding; `framing.rs` for the framing rule; `rail.rs` for the rail, read from `BusLine::drawn`; and one file per move under `moves/`.
    - **Framings:** the objects' framings are supplied by the modules that own the objects, through one function per kind that reads their components, so the camera depends on a framing and not on towers, terminals or buses.
    - **The walk:** the walk's rows and gestures live with the bus panel in `inspector/bus.rs`. What an arrival selects, and the largest set, live with the slots in `select/`, which hears the camera's arrivals and depends on nothing in it but that message. The scene's double-click test lives with `Press` in `select.rs`.
    - **Size:** each file stays well under 500 lines.

12. **Phases.**
    - **Phase 1, the camera core:** the drivers and hand-offs, the pursuer, the runner with interruption and arrivals, Cut, FlyTo and Hold, framing for towers, terminals, buses and the layout fit, double click in the scene, `Home` through the same path, the Double-click and Fly speed settings, the dev routes for these, and the fixed-step tests. It needs nothing that is not on main; until the control panel lands, the dev socket's settings and the defaults stand in.
    - **Phase 2, the walk:** far-end rows and their gestures in the bus panel, panel double clicks, arrival selection, the largest set and its bus selection, the Navigation options with their inline toggles, `walk`, `navigation` and the tests. It needs phase 1.
    - **Phase 3, the follow:** the rail, Follow with its eye, blend, padding and landing, the Follow speed and Follow toward settings, `G`, the bus panel's Follow buttons and the `follow` route. It needs phase 1, and the landing's selection needs phase 2.
    - **Later:** the slice and hull framings as those objects become selectable, Orbit with its first client, a Back step on its trigger, and the clients in decision 10.

13. **Cost.**
    - **Per frame:** the pursuer steps four springs. A follow does a binary search in its rail's length table and a running mean over at most `B` of rail. A FlyTo solves its path's closed form.
    - **Per follow or reroute:** a rail is built only when a follow starts and when its bus is rerouted. The bound check measures each rail sample against the drawn centreline, about a millisecond for a long bus, and is repeated only when the bound fails.
    - **Per selection change:** the largest set counts the process's relations by kind.
    - **Allocation:** nothing allocates in steady state (SPEC §4).

The concept sheet shows:

- a follow from above and from the side, the rail beside the strand, and the eye riding behind and above it;
- the look blend, the padding curve, and the padding on a reversed follow;
- the landing;
- the flow from move to camera;
- a two-step inspection walk.

![ADR-312 concept sheet: a bus-follow from above with the eye's path, the look blend and the camera rail beside the strand; the same follow from the side over a hump, a ramp and a riser; the look weight and padding factor as curves; a reversed follow holding and accelerating; the landing framing the destination; move to desired pose to pursuer to camera; and a two-step inspection walk from sshd through bash to pipewire](figures/ADR-312-camera-sequencing.svg)

## Consequences

### Positive

- Every scripted camera motion, now and later, eases, stops and hands back the same way, because one pursuer moves the camera and one runner owns interruption.
- A double click gets the reader to an object without dragging and zooming, and the reader chooses whether the move is animated.
- Flights keep the reader's place: the zoom-out shows where the camera goes, and the speed means the same at every scale.
- With the Navigation options on, an inspection walks the graph: the next process and its buses are one double click away, and the camera carries the reader there instead of the reader hunting for it.
- With them off, nothing about selection changes from today.
- A bus can be read end to end from close up, through trunks and climbs, on a rail with no jolts, ending on what it connects to.
- Camera motion and walks are reproducible under a fixed step, so tests and headless captures can assert on them.

### Negative

- More code drives the camera and the selection: a runner, a pursuer, moves, framings, a rail, arrivals and a new kind of bus selection.
- A goal that moves is trailed by about a quarter of a second, so a follow sits slightly behind its own rule.
- Flights can pass through towers.
- The rail may cut a bend by up to 1.0, and the follow's constants (4 behind, 2 above, 6 ahead, a third of the way, two cells, 45° and 90°, 120°/s, a spacing of 2.0) are first choices to be tuned on live layouts.
- With Open related buses on, selecting a process replaces whatever the bus panel held, including a bus the reader had opened by hand.
- A double click now does something in the scene and in panels, so a reader who clicks twice to make sure gets a camera move.
- There is no Back step yet.

### Neutral

- ADR-311 decision 7 gains far-end rows and their double click, and a section of the selected process's buses under a stable-layout rule; decisions 8 and 12 gain a bus selection held by a process and kind. That record is accepted, so this record amends it.
- The related list's grouping is by kind until #88 lands, then by the trunk ids routing records, so the list and the scene group buses alike.
- SPEC §15 gains double click, the walk, the Camera and Navigation settings, `G` and the stopping rules once each phase is built; the visual guide gains a camera sheet then.
- ADR-310's View shade gains Camera and Navigation groups and `G`. Its id rule needs a case for groups within a shade, its routes a case for toggles in panels, and its saved settings these rows.
- The bus panel gains the two Follow buttons and keeps its anchor as the follow's start.
- Routing changes (#73, #76, bundled routes) need nothing from the follow beyond a drawn centreline per relation.

## Alternatives Considered

- **Each feature animates the camera itself.** The simplest for the first feature, but every later one would solve easing, interruption, hand-off and frame-rate independence again, and two of them could drive the camera at once. Rejected for one pursuer.
- **Moves write the camera directly, with easing in each move.** Keeps moves self-contained, but a jump in a move's goal (a reroute, a target that glides) becomes a jump on screen. The operator asked for the camera to always ease toward the animated goal.
- **Exponential smoothing instead of a spring.** One line and also frame-rate independent, but it starts at full speed, so every move begins with a jerk. The critically damped spring eases in and out and still never overshoots.
- **Moves as trait objects.** Open to new kinds without touching an enum, but moves could no longer be parsed, compared in tests or saved for replay without a parallel description. Moves as data keep one form for all three.
- **Fly mode as a move.** It is driven by the user's keys and pointer lock, not by a goal pose, so it stays a driver that a sequence takes over from.
- **Waiting after the first click to tell a double click from a single one.** Avoids acting on the way to a double click, but every single click would lag 400 ms. A double click's first half doing what one click does is what each double click here wants anyway.
- **A FlyTo speed in world units per second, or a fixed duration.** Covered under decision 4: the first makes short hops abrupt and long ones slow, the second the reverse.
- **A FlyTo path around the towers.** Possible with a clearance search, but costly for a motion that lasts seconds through an open scene; left with a trigger.
- **Riding the drawn centreline directly.** No rail to build, but the goal jolts at every cluster of points: on the sheet's fixture the desired view's yaw accelerates at 107 rad/s², four times the rail's. The operator foresaw the bumps.
- **Leaving the smoothing to the pursuer alone.** It hides the jolts only by lagging further behind; a shorter time constant, or a fixture with more clustered points, shows them again.
- **A uniform Catmull-Rom or a cubic B-spline for the rail.** The uniform form can loop and overshoot where kept points are unevenly spaced. The B-spline does not pass through its points, so it cuts further inside bends and needs a solve to bound the cut. The centripetal form avoids both.
- **Putting back single dropped points where the rail strays too far.** Tried in the sheet's code: the points put back form clusters again and bring back the kinks the rail removes. Thinning the whole line again at a smaller spacing does not.
- **The follow's eye on the bus, looking along it.** Nearer the operator's "follow the bus", but the band fills the view and the turns whip the camera. Riding behind and above shows the bus ahead and what it runs past.
- **Blending look points rather than directions.** Simpler, but with a destination 200 units off a third of the way toward it is almost all of the angle.
- **Planned padding: a hold inserted before each turn the path will make.** Explicit, but it plans from the path while the need comes from the camera's actual heading, which a user's interruption, a reroute or a gliding tower changes. A factor from the live yaw error pads exactly as long as the swing takes.
- **Waiting for the swing to finish before moving again.** Simplest to state, but the camera would sit still through the last of every long swing. The operator allowed the turn and the travel to overlap.
- **Resuming at full speed once the error is back under 90°.** No added constant, but the camera would lurch from a standstill. The 0.6 s climb accelerates steadily instead.
- **Always selecting on arrival.** Makes the walk the only behaviour, but every double click and every follow would replace the process being read. The operator asked for it as an option, with today's behaviour kept as the default.
- **Selecting when the travel starts rather than on arrival.** The panel would open tied to an object still off-screen or moving, and an interrupted travel would leave a selection the reader never reached.
- **A single click on a far end walks.** One click fewer, but every click on a panel row would move the camera, and ADR-311's single click selects without moving it.
- **The largest set as kind and far end, or as the busiest stretch at a port.** The first always holds one bus, since a relation is one per pair and kind. The second holds one bus below the trunk threshold, which is most ports. The kind a process has most of is the set a reader means by "its pipes".
- **A Back step now.** It would retrace a walk in one key, but it needs its own rule for what it restores (the selection, the bus panel and its filter, the view), and how that meets ADR-311's slots and a stopped flight. Deferred with a trigger (decision 7). The capture journal's recorded walks may supply the history it needs.

## Revisions

- 2026-10-15, while proposed, after the operator's answers under `considered`:
  - **Padding:** progress slows past 45° and holds past 90°, as drafted. Once the error is back under 90° it resumes and accelerates to speed over 0.6 s while the swing finishes, so turn and travel overlap; slowing stays immediate.
  - **Landing and blend:** the landing keeps the selection and the look blend stays ⅓ toward the destination, rising to full near the end, as the operator chose.
  - **ADR-311:** it is cited as revised to three panel slots (process, memory, bus). The followed bus is the bus panel's, and `Esc` follows that record's order once a sequence has stopped.
  - **Open points the agent settled:** `G` stays. The `camera.*` ids are recorded as a dependency on ADR-310, with the ids they take if ADR-310 keeps its rule.
  - **Probes:** the Summary's probes are kept as they were asked.
- 2026-10-15, while proposed, after the bus panel landed (#82, with ADR-309 and ADR-311 accepted) and two more operator messages, quoted under `basis`:
  - **The inspection walk** (decision 7): far-end rows in the bus panel, panel double clicks, Select on arrival, Open related buses and the largest set, their edge cases, a deferred Back step, and the Navigation options in the control panel and the panels' headers. This amends ADR-311's decision.
  - **The landing** (decision 5) now selects the destination when Select on arrival is on, as the operator asked; the operator's earlier "Keep the bus selected" stays the default.
  - **The camera rail** (decision 5): the operator's premise that pipes are stored as splines is corrected in the record, and a Follow rides a thinned, centripetal Catmull-Rom rail within 1.0 of the drawn centreline, parametrised by arc length.
  - **Phases** are now the camera core, the walk, then the follow; the follow no longer waits on bus selection, which landed.
  - **Main's changes:** the key light no longer follows the camera, keys act only while egui does not hold the keyboard, and the bus route is `select bus`.
  - **Probes:** the Summary's probes are new, for the walk. The earlier probes (focus, turnaround) were answered as recorded under `considered`.
- 2026-10-15, while proposed, after the operator answered the walk probes (`considered`) and asked for a related-buses listing (quoted under `basis`):
  - **The selected process's buses in the bus panel** (decision 7): shown while the selected process is an end of what the panel shows; grouped as the scene groups buses (by trunk id once #88 lands, by kind until then); a pick focuses a bus or a group in the same panel without moving the camera.
  - **Stable layout:** picks within one process's buses change only the details and the highlight.
  - **Relation to Open related buses:** that option gives the starting set, and the list moves among the rest.
  - **Counts:** headers count what they list.
  - **Probes:** no new probe; the request is specific enough to act on.
- 2026-10-15, at acceptance, after ADR-310 was accepted (PR #74):
  - **Control ids** (decision 8): ADR-310 as accepted names a control `<shade>.<row>` and has no case for a group within a shade. Decision 8's rows therefore take the ids this record named for that case, the group's name prefixed to the row's: `view.camera-double-click`, `view.camera-fly-speed`, `view.camera-follow-speed`, `view.camera-follow-toward`, `view.navigation-select-on-arrival` and `view.navigation-open-related-buses`. In the settings file they are keys of the `[view]` table under the same names. The `camera.*` and `navigation.*` ids in decision 8's table do not apply.
  - **The other two dependencies:** ADR-310 as accepted names neither toggles inside other panels as a route to a control nor these rows among what it saves. This record adds both, and so amends ADR-310's decisions 4 and 6: the inline toggles are a fourth route to a control beside ADR-310's three, and the six rows join what the settings file saves. A toggle writes the file as the control's row in the panel does.
