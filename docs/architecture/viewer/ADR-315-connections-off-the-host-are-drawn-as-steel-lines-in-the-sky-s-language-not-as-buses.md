---
contract: adr/v1
kind: decision
verb: change
capability: rendering
amends:
  - ADR-304#decision
basis:
  - operator: aaronsb
    level: guided
    said: "we really need to get the bus desire path bundling to work. it's getting difficult to see whats going on. the network connections to off-host need to be a different style than the on system bus paths . previously I had shared an inspiration screengrab from tron (the original movie) where those were essentially the 'io towers' that reached outside the system, for example"
    via: "written session message, 2026-10-15, after a live privileged run, relayed verbatim by the coordinating session; it refers to a still from Tron (1982) the operator showed earlier (ADR-304's basis): a dark wireframe grid floor, a low wide dais with a raised lip, and from its centre one thin bright shaft rising to flat pale slabs floating high above against a magenta horizon. The still is kept out of the repository"
  - operator: aaronsb
    level: guided
    said: "it doesn't have to full on copy tron, nor does it need to be a beam of glowing light necessarily. we already discussed the cloud objects in our adrs. we just need to build those things."
    via: written session message, 2026-10-15, relayed verbatim by the coordinating session
  - operator: aaronsb
    level: guided
    said: "those off device paths need to take that design language we've already defined"
    via: written session message, 2026-10-15, relayed verbatim by the coordinating session
  - operator: aaronsb
    level: directed
    said: "remember that the off host endpoints are likely network based and the other network based endpoints and other items lke that don't need to be the same bus path. (the careful amount of effort we put into pipes and routiing etc). we're really looking for something lighter, like just a polyline/spline with some style to it"
    via: written session message, 2026-10-15, relayed verbatim by the coordinating session
  - operator: aaronsb
    level: directed
    said: "endpoints as objects, groupd by use or activity, maybe. we could have 'clouds' basically, like the tron landscape, regions up high where network nodes attach for their remote ip:port"
    via: written session answer, 2026-10-15, to what an off-host beam should end at; recorded first in ADR-304's basis
  - evidence: "Reading of the viewer on main at dc374a4: a beam is swept as one band of ADR-301's cross-section, per category, in the bus colour with the network kind's pattern and two-way arrow flags (beams/draw.rs), so on screen it carries the same band, colour, dots and marks as a floor bus; its collar is four steel bars; it is picked by its riser's and collar's boxes (select/pick.rs) and its inspector is tied at the riser's foot (inspector/mod.rs). Lines of constant pixel width are already drawn as retained gizmos: the terminals' dashed boxes (terminals/draw.rs) and the selection outline (select.rs). The camera has no HDR or bloom (camera.rs, scene.rs)"
  - precedent: ADR-304
  - precedent: ADR-305
  - precedent: ADR-202
  - precedent: ADR-303
  - precedent: ADR-311
observable:
  - "see: a process talking off the host (a browser, or an agent's node or claude process) shows a thin steel line leaving the +z face of its tower, running level to its riser spot and rising to a steel collar at the horizon; no band, colour of the process, dots or arrowheads on it"
  - "see: the floor's buses look as before, local TCP between two processes on this host included; from the default orbit the steel verticals and the coloured floor bands read as two kinds"
  - "see: a process with one off-host socket and one with sixteen differ in the width of their lines, 1.5 px against 3 px, at any zoom"
  - "see: with ADR-202's endpoints drawn, one steel curve per endpoint leaves the collar straight up and meets its endpoint in its cloud from below"
  - "try: click a riser from far away, where it is a pixel or two wide; its process's panel opens with the off-host section, tied at the foot of the riser, and the line and its fans turn the selection colour"
  - "run: frame time with every beam drawn as lines, at reference density, against the same scene with the beams hidden from the legend row"
agent:
  name: claude
  model: claude-opus-5-5
status: proposed
date: 2026-10-15
deciders:
  - aaronsb
related: []
---

# ADR-315: Connections off the host are drawn as steel lines in the sky's language, not as buses

## Summary

- **Decided:** A process's connections to other machines (ADR-304's beam and, with ADR-202's endpoints, its fan) are drawn as one light line in steel: the colour of the collar, the uplinks, the endpoints and the clouds the line leads to. The line runs from the tower's +z face to its riser spot, rises straight to its collar at the horizon, and goes on in one curve per endpoint, leaving the collar straight up and meeting its endpoint from below. It has a constant width on screen, 1.5 px for one connection, stepping by ADR-303's doubling rule to 3 px. It carries no band, no pattern, no direction marks and no lanes. It is never routed. Picking and the inspector treat it as a bus is treated, by pixel reach. ADR-304 decision 6 keeps its riser spots, collar, count label, hold, and the rule that the beam is not routed. Its band, bus colour, dots, two-way marks and lanes go. Scope: only connections to remote endpoints become lines. Relations between processes on this host stay buses, including TCP over loopback and connections to a local bridge's gate.
- **Trades away:** A line no longer shows the process's category; the tower it leaves, a few units away, does. Per-endpoint lanes on the riser go, so below the horizon the riser shows only a count, by its width and its collar's label. A thin line is harder to hit with the mouse than a band, which picking makes up for with the bus's pixel reach. Steel lines stand in front of some towers from some angles, where a band would have been hidden behind them.
- **One-way?** No. Viewer geometry and a retained gizmo, with no wire or stored state; reversible in one session.
- **Probes:** *Confident (look):* buses on the floor keep their colours, patterns and arrowheads, while each connection to another machine is now a thin steel line, the colour of the endpoints and clouds. It rises from in front of its program to a steel ring at the horizon and branches there into one curve per endpoint. Is that the lighter line in the design language you meant? *Not confident (scope):* only connections to other machines become lines. Connections between programs on this machine stay buses, even when they are network sockets over localhost or through a container's bridge. Is that the split you meant by network-based endpoints not needing the same bus path, or should local network connections become lines too?
- **Inversion:** One end draws every relation as a bus, the off-host ones included: one language, but a connection leaving the machine looks like one staying on it. The other end gives off-host connections a form of their own, such as a glowing shaft from a dais: unmistakable, but a fourth visual language for one relation. The answer takes the language the sky already has, steel lines and ADR-304's hairline, and extends it down to the tower.

## Context

ADR-304 decision 6 drew a process's off-host connections as a beam, a swept band of ADR-301's cross-section in the process's bus colour with the network kind's dots and two-way marks. PR #101 built it. On a live run it reads as one more bus. It has the same band, colour, dots and marks, and it is lost among the floor buses. The operator: "the network connections to off-host need to be a different style than the on system bus paths".

The sky family is already decided and is being built: endpoints as steel objects at the vertices of steel clouds (ADR-304 decisions 5 and 7, ADR-305 §4, ADR-202), a steel collar at the horizon, and steel uplinks. The operator asked that the off-host paths join that language rather than gain a new one: "those off device paths need to take that design language we've already defined". They also asked that the paths not carry the routing machinery of buses: "we're really looking for something lighter, like just a polyline/spline with some style to it". They showed a Tron still as reference only: "it doesn't have to full on copy tron, nor does it need to be a beam of glowing light necessarily".

## Decision

1. **What becomes a line.** A connection whose far end is off the host: ADR-200's `off_host` count per process, and ADR-202's service and client endpoints once they are drawn. Everything else stays a bus routed by ADR-301 and ADR-314. That covers unix sockets, pipes, shared resources, TCP and UDP between processes on this host (loopback included), and the links from a process to a local bridge's gate (ADR-304 decision 7).

2. **Its path.** One polyline per process below the horizon, and one curve per endpoint above it.
   - **Stub.** It leaves the tower's +z face at mid-height, in the slot past the +x end of ADR-303's terminal row, as built in #101. It runs level along +z to its riser spot's depth, then along x to the spot, where it turns up into the riser.
     - **The jog goes.** ADR-304's revision of 2026-10-15 stopped the run along x 0.7 short of the spot's depth and turned into +z for the last stretch. That served only a band, whose flatwise climb keeps the width axis of its last level leg. A line has no face to keep, so its run along x lies at the spot's own depth, 5.65 or 5.95 from the cell's centre.
     - **The climb stays.** The run along x can still pass over the terminal row. In front of a wide tower a deep end-piece reaches past the spot's depth: up to 5.9 from the cell's centre, the widest selection box's 3.6 plus an end-piece's far side at most 2.3 from the face (the stub 0.4, a band's width 0.3 and a 0.8 box at scale 2, `terminals/place.rs`). Where the run along x passes over an end-piece taller than the stub's mid-height, the stub climbs in its slot, past the row's +x end where no end-piece stands, to 0.1 over the row's tallest end-piece, before it turns along x. This is main's rule from that revision, as built in #101.
   - **Riser.** Straight up from the riser spot through the centre of its collar on the horizon. The spots stay as ADR-304 decision 6 fixes them.
   - **Fan** (with ADR-202). One curve per endpoint, from the collar's centre to the endpoint: a cubic whose control points lie a third of the rise above the collar and a third below the endpoint. Every curve leaves its collar straight up, as a continuation of the riser, and reaches its endpoint from straight below, through its cloud's plane. Curves from one collar stay together near it and spread toward their clouds. Each curve is drawn as 16 straight segments.
   - The path is not routed and keeps ADR-304's exemption from the rule against overlap. Where the second spot row's stub crosses the first row's risers in a block of 13 or more floors, it crosses them as one line crosses another.

3. **Its style: the sky's steel, a hairline's width.**
   - **Colour.** Steel, `#9aa6b2` (ADR-305's neutral), for the stub, riser and fan alike. The line belongs to the connection, and what it reaches has no category (ADR-304 decision 8). The process it leaves is the tower beside it.
   - **Width.** Constant on screen, as ADR-304's hairlines are. The stub and riser are 1.5 px × (1 + 0.25 × ⌊log₂ n⌋), up to 3 px, where n is the count on the collar: ADR-303's doubling rule applied to a hairline. Each fan curve is 1.5 px. A line of constant pixel width reads at any distance, and never thickens into a band when the camera comes close.
   - **No pattern, no marks, no lanes.** Every off-host connection is a socket, two-way by kind. A two-way mark would say the same thing on every line, so it is left off, and the legend row says it. Lanes go: below the collar the count shows in the riser's width and the collar's label, and above it each endpoint has its own curve. The line is solid. Dashes keep the meanings this landscape already gives them: hidden (ADR-309), virtual or remote (ADR-305 §5, §10).
   - **Light.** The line is depth-tested, so a tower in front of it hides it. It casts no shadow and gives no glow. ADR-304 decision 8 stands: light and motion follow measured counters, and nothing here is measured beyond a count.
   - **Collar.** Unchanged: a steel square frame 1.2 across on the horizon, labelled `off host ×N` (ADR-305 §3).

   ![ADR-315 concept sheet: a floor bus between claude and konsole beside claude's steel off-host line from its +z face to its riser spot and up to a collar labelled off host ×6; above the horizon two collars fanning in steel curves to endpoints in a port 443 cloud and a port 22 cloud, one endpoint shared; the riser's width at 1, 4 and 16 connections and when selected; and the legend row's icon](figures/ADR-315-off-host-lines.svg)

4. **Selection, hiding and ghosts.** When its process or the line is selected, the stub, riser and fan take the selection colour, `#d1ffce`, and draw 1 px wider, as a chosen bus turns the selection colour along its route (ADR-311). The legend's `off host ×N` row hides and shows every line (ADR-310), and a hidden process category takes its towers' lines with it, as it takes their terminals. The hold is unchanged. A line whose count falls to none keeps its last count for 5 s. A process that exits takes its line at once, or, once ADR-313's ghosts are built, the line becomes a ghost with its tower.

5. **Picking and the inspector.** A line is picked as a bus is: the pointer's ray against its segments within the bus's pixel reach (`lines::hit`), plus the collar's box. A click on the stub, the riser or a fan curve selects the process with its beam in focus, as a click on the beam does today. A click on an endpoint opens the endpoint's own panel (ADR-305 §4). The panel stays tied at the foot of the riser (ADR-307, ADR-309). The box it keeps off is the stub, the riser and the collar. The object keeps its name, beam, in the catalog, the legend, the code and the dev socket's `select <pid> beam`.

6. **Drawing and cost.** All lines are one retained gizmo asset, rebuilt only when a line's shape, width or colour changes, as the beam meshes are now. The terminals' dashed boxes already draw this way. An estimate, unmeasured: 300 processes off the host with 3,000 endpoints between them make about 50,000 segments, within what Bevy's instanced line gizmos draw each frame. Picking is linear in segments, as for buses. Nothing is routed, so ADR-314's pass is untouched.

7. **What changes in ADR-304 decision 6.** Its "Up, a beam" item is amended as decisions 2 to 5 here say. The band of ADR-301's cross-section, the bus colour, the network dots, ADR-302's two-way marks, the 0.3 to 0.6 width and the lanes within 0.6 give way to the steel line. The fan's straight hairline in the category colour gives way to a steel curve. Of ADR-304's revision of 2026-10-15, the jog into +z goes, since it served only a band's flatwise face, and the climb in the slot over a taller end-piece stays. The riser spots, the collar and its label, the hold, the exemption from routing and from the rule against overlap, and "verticals and buses never share floor" stand. The "Down, hairlines" item is unchanged.

## Consequences

### Positive

- From any distance, a line leaving the floor in steel is a connection leaving the host, and a coloured band on the floor is one staying on it.
- The path from tower to endpoint is one language, steel lines ending at steel objects, so the sky's form starts at the tower that uses it.
- The stub loses its jog into +z, and the beam's mesh sweep goes, so the beams module gets simpler.
- Off-host connections stay out of ADR-301 and ADR-314's routing, as the operator asked, and add no work to it.

### Negative

- The beam no longer carries its process's colour. Telling whose a riser is from far away means following it down to its tower, or selecting it.
- A riser shows no per-endpoint lanes. Below the horizon, its count is in its width (three steps between 1 and 16 and above) and the collar's label.
- A process with many endpoints draws one curve for each, with no cap, so a busy collar can fan densely. The inspector lists the endpoints. A cap with a `+N` curve would be a later change.
- Steel lines in front of towers cross the towers' faces from some angles, where a depth-tested band was often hidden behind them.
- A deep end-piece in front of the widest tower reaches 5.9 from the cell's centre, into the riser spots' rows at 5.65 and 5.95, against ADR-304 decision 6's premise that terminals stop at 5.4. A riser can then pass through the end-piece. This predates this record and is tracked in issue #103; the line's climb in its slot keeps the stub clear, but not the riser.

### Neutral

- ADR-305 is to be updated in the same change that builds this record:
  - §4 **Beam**: the stub, riser and collar as decision 2 says, steel, 1.5 px stepping to 3 px, no lanes, dots or marks. The stub's text loses the jog and keeps the climb in its slot.
  - §4 **Fan**: a steel curve, 1.5 px, leaving the collar vertically and meeting its endpoint from below.
  - §12 **Shapes**: Beam becomes "steel line, riser and fan: [own] ADR-304's hairline, in the sky's steel".
  - §14's second hop: "line with a count, one curve per endpoint" in place of "beam with a count, trunk-ruled per endpoint".
  - The common rules' hairline colour gains the exception: off-host lines are steel.
- The legend's off-host row keeps its name and count. Its icon becomes a steel vertical line through a steel collar tick, in place of the dotted band.
- ADR-304's concept sheet, ADR-305's sky sheet and ADR-307's figure stay as published with their records. This record's sheet draws the new form.
- Bloom or any other glow would be a separate rendering decision. Nothing here needs HDR.

## Alternatives Considered

- **A glowing shaft from a pedestal** (an emissive, additive core and halo rising from a small plinth at the riser spot, after the Tron still). Unmistakable at a distance, but it adds a fourth visual language for one relation and puts light on something that measures no traffic, which ADR-304 decision 8 rules out. The operator declined it: "nor does it need to be a beam of glowing light necessarily".
- **Keep the band, recoloured steel without dots or marks.** The smallest change to the code, but it is still a swept band with a bus's cross-section, and from above it still reads as a bus, only grey. The operator asked for "something lighter, like just a polyline/spline".
- **Keep the category colour on a thin line.** Says whose it is, but a coloured thin line beside coloured bands reads as a thin bus, and it puts a category on the path to objects that have none.
- **One curve per endpoint from the riser spot itself, with no shared riser.** Each connection would be a single spline end to end. Below the horizon every curve would start at one spot and pass through one collar, so they would coincide anyway. Drawing them as one riser with a width is the same picture at a fraction of the segments.
- **Dashed or dotted line.** Some style at low cost. Dashes already mean hidden or virtual in this landscape, and a dotted line would echo the network bus's dots, the very likeness being removed.
- **Lines for every network relation, local TCP included.** Follows one reading of the operator's words about "other network based endpoints". But a local socket joins two towers on one floor, which is what buses and their routing exist for, and it would split relations between processes by protocol rather than by where they go. The scope probe asks.
