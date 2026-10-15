---
contract: adr/v1
kind: decision
verb: add
capability: rendering
basis:
  - operator: aaronsb
    level: guided
    said: "I think we should draw a termination node or something for open sockets - it would be good to see th ese don't you think?"
    via: written session message, 2026-10-14
  - operator: aaronsb
    level: guided
    said: "sockets without termination"
    via: written session message, 2026-10-14
  - operator: aaronsb
    level: guided
    said: "we need shapes that make sense for these (not just glyphs on the routes themselves)"
    via: written session message, 2026-10-14
  - operator: aaronsb
    level: directed
    said: "All four classes"
    via: "session multiple-choice prompt, 2026-10-14; the operator selected this label, whose description (listening, off-host, unpaired and unplaced each drawn, one terminal per process and class with a count) was the agent's wording"
  - operator: aaronsb
    level: directed
    said: "Listening ports too"
    via: "session multiple-choice prompt, 2026-10-14; the operator selected this label, whose description (listening terminals can be labelled with their protocol and port, such as tcp/22) was the agent's wording"
  - precedent: ADR-200
  - standard: "UML 2 ball-and-socket (lollipop) notation: a provided interface is drawn as a circle (ball) on a line from its classifier, a required interface as a half-circle (socket). Read from IBM's Rational modeler documentation; ArchiMate 3.2's own interface notation was not reached"
  - standard: "Technical drawing hidden lines: ISO 128 draws hidden outlines and edges, ones that exist but cannot be seen from the view, as a dashed narrow line (line type 02.1). Read from an excerpt of ISO 128-23 and secondary sources, not the standard's full text"
  - standard: "Network diagram cloud: a cloud stands for a network whose inside the diagram does not show (Cisco's topology icons and network diagrams generally). A de facto convention, not a published standard, and most often used for the internet"
  - evidence: "Reading of the viewer at 8917de8: bus ports exist only on the ±x faces of a tower's selection box (routes/mod.rs, ports.rs); a row tray lies on the cell's edge, 6.5 from the tower's centre in z, so at least 2.9 of floor lies between a tower's +z face and that edge; the default orbit (yaw 0.6) looks at the +z faces (camera.rs); labels.rs places labels nearest first and skips one that would overlap"
  - precedent: ADR-301
  - precedent: ADR-302
observable:
  - 'see: in the demo with synthetic ends, every terminal stands in front of its tower''s +z face, its stub carrying its kind''s pattern, and none touches a band, a rail or another terminal'
  - 'see: with a privileged collector, sshd shows a ball labelled tcp/22 (or tcp6/22) when the camera is within 45 of it; a browser''s off-host bus runs to the gateway at the landscape''s +x edge and passes through it'
  - 'see: a process whose UDP client sockets come and go between scans keeps its listening ball; only its "+N" changes'
  - 'see: the legend''s Terminals rows show the ball, the dashed box, the cloud and the gateway; the selected process''s details panel lists its sockets by class and kind and its listening ports with their scope'
  - 'run: routing at reference density with every process''s terminals placed: the pass''s time is unchanged except for the off-host relations it routes'
agent:
  name: claude
  model: claude-opus-5-5
status: accepted
date: 2026-10-14
deciders:
  - aaronsb
related: []
extends: ADR-301
considered:
  - operator: aaronsb
    said: "Yes, as proposed"
    via: "multiple-choice prompt, 2026-10-14: 'Do the shapes say what each class means: a ball for a port waiting for connections, a dashed outline for a peer that exists but can't be seen, and a small grey cloud for sockets whose network couldn't be read, standing in front of each tower?' (option label and description agent-written; answered after viewing the concept sheet)"
    covers: [shapes]
  - operator: aaronsb
    said: "One gateway at the edge"
    via: "multiple-choice prompt, 2026-10-14: 'Where should connections to other machines end?' (option label and description agent-written: all off-host buses run to one gate beyond the floor's edge, at the cost of long buses and more crossings)"
    covers: [gateway]
  - operator: aaronsb
    said: "I like rise to the sky. but keeping edge gateway for local device network items is a valuable convention to. a container network ( docker /podman) or kvm infrastructure (hosts, networks) need representation that doesn't ascend to the sky"
    via: "multiple-choice prompt, 2026-10-15, question: If off-host connections can rise to the sky, should ADR-303's edge gateway change? (option text agent-written)"
    covers: [gateway]
  - operator: aaronsb
    said: "advisor may answer and I accept adr 303."
    via: written, multiple-choice prompt while setting the overnight goal, 2026-10-15
---

# ADR-303: Sockets without a peer end in terminals shaped by their class

## Summary

- **Decided:** Each process with sockets in a class that forms no bus gets one terminal for that class, with its count. Listening, unpaired and unplaced terminals stand on the floor in front of the tower's +z face, a face buses never use, each at the end of a short stub band that carries its kind's pattern like a bus. Each class has its own end-piece: a listening port is a faceted ball (UML's sign for an interface offered for connection), labelled with its ports such as tcp/22 up close; an unpaired peer is a box drawn only in dashed edges (the drafting sign for something present but out of sight); unplaced sockets end in a small grey cloud (the network-diagram sign for a network whose inside is not shown). Connections off the host run as ordinary network buses to one gateway, a portal standing at the landscape's +x edge, and pass through it. An end-piece grows a step with each doubling of its count; the exact count shows on its label, its tooltip and the details panel.
- **Trades away:** A busy row of end-pieces in front of towers, in floor space family lines and row trays also use; long off-host buses that cross the landscape and add humps to the routing pass; and a cloud that a reader who knows network diagrams may first take for the internet.
- **One-way?** No. Viewer geometry, labels and panels, with no wire or stored state; reversible in one session.
- **Probes:** *Confident (shapes):* you asked for shapes that make sense for sockets with no visible other end; does a ball for a port waiting for connections, a dashed outline for a peer that exists but can't be seen, and a small grey cloud for sockets whose network couldn't be read say that, standing in front of each tower? *Not confident (gateway):* connections to other machines all run to one gate at the edge of the landscape, so the processes that talk outside read together at a glance, at the cost of long buses and more crossings; would you rather each process show them beside itself, as a cable dropping through a hole in the floor?
- **Inversion:** Between marking each socket on the tower or its buses (compact, but glyphs on what is already there) and giving each socket an object of its own (exact, but thousands of objects). The answer groups a process's sockets by class into one object each, and gathers the one class that leaves the host into a single object for the whole landscape.

## Context

A bus joins two processes (ADR-301). Many sockets join none: a server's listening sockets, connections to other machines, connections whose peer the collector could not see, and sockets in a network namespace it could not read. On a desktop of about 1,000 processes these run to hundreds, and they say what a process exposes and whom it talks to off the host. The collector reports them per process as counts in four classes, with each listening inet socket's protocol, port and bind scope, and no remote address (ADR-200). The operator asked for them to be drawn as shapes of their own rather than as marks on the buses.

## Decision

1. **One terminal per process and class.** For each class with a non-zero count in a process's ends, the viewer draws one terminal standing for that class's sockets together. Listening, unpaired and unplaced terminals are local to their tower; off-host connections go to the gateway (decision 5). A process hidden by search hides its terminals and its off-host bus.
2. **Local terminals stand in front of the tower.** A local terminal plugs into the +z face of the tower's selection box, the face toward the default view, which buses never use. Its port follows ADR-301's: at mid-height, a 0.4 stub out of the face, a flatwise bend down to the floor and a run out along +z to the end-piece. A process's terminals stand in a row across the face, centred on it, in class order listening, unpaired, unplaced from −x to +x, 0.3 apart. The end-piece's far side stands at most 1.8 from the face. Terminals are placed after routing, in time linear in their number, and keep ADR-301's 0.1 gap from every band and rail: where a band or the row tray's near rail comes closer, the floor run shortens, and with no room on the floor the end-piece sits on the stub's end against the face.
3. **Stubs speak the bus language.** A stub is a band of ADR-301's cross-section in the tower's bus color. A terminal holding several kinds (listening unix and inet; unpaired unix, pipe and inet) takes one stub per kind, side by side at ADR-301's pitch in tray order, each with its kind's pattern. Unplaced sockets are of unknown kind, so their single stub is plain and neutral grey. Stubs carry no direction marks, since a class does not say which way its sockets carry data, and no lane ruling, since its count is of sockets, not buses.
4. **End-pieces, one shape per class**, in the faceted material with its darkened edges (SPEC §13), at the tower's bus color unless stated:
   - *Listening:* a ball 0.8 across, an icosahedron subdivided once so its facets and edges show, resting on the floor with the stub entering its side. From above it reads as a line ending in a circle, UML's provided interface: the process offers a connection here.
   - *Unpaired:* a box 0.8 wide, 1.2 tall and 0.8 deep drawn as its twelve edges only, dashed, in the bus's pattern ink, with no faces; the stub runs into its near face and stops. Dashes are about 6 px with 4 px gaps and 1.5 px wide at any distance, like the faceted edges. The box stands for the peer that exists out of sight, drawn as drafting draws a hidden edge.
   - *Unplaced:* a low cloud of three overlapping faceted spheres, neutral grey and translucent, about 1.2 across and 0.7 tall: a network the viewer cannot see into.

   The concept sheet draws each class's shape beside its main alternative, in place and close up, with the gateway and the count steps:

   ![ADR-303 concept sheet: where terminals stand and the gateway; listening, unpaired, unplaced and off-host shapes beside their alternatives; the legend icons](figures/ADR-303-terminals.svg)

5. **Off-host connections run to one gateway.** The landscape has one gateway: a portal of two square posts 0.6 thick and a lintel, 6 wide along z and 8 tall, in a neutral steel tone, standing on the ground floor one cell (9.6) beyond the floor's +x edge and centred on the ground floor's z extent. Each process with off-host connections has one network bus to it, routed by ADR-301 like any other: to the router the gateway is an endpoint whose identity sorts after every process, so every such bus enters its −x side, with its face on the portal's far plane and its port height near the floor, so the bands run through the opening at floor height and end flush with its far side. These buses carry the inet pattern and ADR-302's two-way marks, and bundle into trunks where they meet. The gateway moves with each full layout and when the floor grows past it; moving it reroutes only in the global pass ADR-301 already runs. It is drawn only while at least one off-host bus shows.
6. **Counts.** An end-piece's size steps by doubling: its scale is 1 + 0.25 × ⌊log₂ n⌋, at most 2 (1 for one socket, 1.5 from four, 2 from sixteen), so a count that moves within a power of two leaves it unchanged. The exact count is on the terminal's label, its tooltip and the details panel. A terminal whose class empties stays at its last count for 5 s and goes if the class is still empty, so a socket that is gone in one scan and back in the next does not make its terminal blink; it goes at once with its process.
7. **Labels.** Terminal labels are screen-space text in the tower's category color, drawn by labels.rs's pass after process labels, nearest first and skipped where they would overlap; with #40's callouts they lead from the end-piece to open space. A terminal is labelled when the camera is within 45 of it (SPEC §8's member distance), and every terminal of the selected process is labelled at any distance.
   - *Listening:* up to three ports in the order the collector sends them, as `tcp/22`, `tcp6/22`, `udp/5353`, each loopback-only port followed by `local`; then `+N` for the rest, with `ports_left`; then `unix ×n` for unix listeners. A UDP port in Linux's default ephemeral range (32768–60999) is never named on the drawn label and counts into `+N`, so a resolver's changing client ports change only that number.
   - *Unpaired:* `unseen ×n`. *Unplaced:* `unplaced ×n`.
   - The gateway carries `off host ×N`, N the connections from every process, at hull-label distances (250–400).
8. **Hover and selection.** Terminals and the gateway are picked like towers. A terminal's tooltip names its class and its counts by kind, and for listening every port the collector sent with its scope in words (local, any address, a specific address) and `ports_left`. Clicking a terminal selects its process. Selection brightens the process's terminals and its off-host bus as it brightens its buses. The gateway's tooltip gives its connections and processes; clicking it brightens every off-host bus and opens no panel.
9. **Details panel.** The selected process's panel gains a Sockets section: one row per class, with the class's legend icon, its count, and its counts by kind; then its listening ports as a table of protocol, port and scope, with `and N more` from `ports_left`; then whether its descriptors were read, cut, unreadable or not yet read, and when unplaced, that its network namespace could not be read. The unpaired row says the peer could not be read, is concealed, or lies in another namespace, since the count does not tell which.
10. **Legend.** legend.rs gains a Terminals group under Buses, each row a 10 px icon painted as the shape is seen from the default view: a filled circle on a stub (listening port), a dashed square (peer unseen), grey lobes (unplaced), a portal (off host).
11. **Density.** A process has at most three local terminals, six stubs and one off-host bus. At about 1,000 processes that bounds the scene at 3,000 end-pieces and 6,000 stubs, with hundreds expected, most unpaired; more under `--conceal` or unprivileged, where links to other users' processes become unpaired. End-pieces are instanced per class, and stubs join their kind and category's bus mesh (SPEC §4). Local terminals never enter the routing pass, so #48's cost and overlap work sees only the off-host relations: one per process with off-host connections, tens on the reference host against about 1,200 relations. Those buses are long and cross many column trays, so they add humps; #48's spatial bucketing of crossings applies to them as to any route. Terminal labels are bounded by their 45 reach like member labels.
12. **Notation.** ADR-302's ArchiMate arrowheads stay on every bus, the off-host ones included. ArchiMate offers no element for a connection end without a peer, so the end-pieces borrow from conventions that have one: UML's ball for an offered interface, drafting's dashed hidden edge, and the network diagram's cloud. ArchiMate's interface element may also be drawn as a ball on a line; that was not confirmed from its specification.

## Consequences

### Positive

- A process's listening ports, connections to other machines, unseen peers and unreadable sockets show without selecting it, each class by its outline.
- Which processes talk to other machines reads as one convergence on the gateway, and the space beyond the gateway is where remote endpoints could stand if the collector ever reports them (SPEC §3's network markers).
- Stubs reuse the bus band and patterns, so a terminal reads as a bus that ends rather than a new kind of object.
- The routing pass is untouched except for one relation per process that talks off the host.
- Counts that churn between scans move the label's number and leave the shapes still.

### Negative

- Terminals take floor in front of towers that family lines and busy row trays also use; next to a busy tray an end-piece stands closer to its face or sits on its stub.
- Off-host buses run from each process across the landscape to its +x edge, lengthening routes and adding crossings, humps and routing time.
- The cloud is the usual sign for the internet in network diagrams; until the legend is read, an unplaced terminal may be taken for an off-host one.
- Dashed edges and a translucent cloud are faint at landscape distance; past about 150 the classes are told apart by size and color more than by outline.
- A terminal held for 5 s after its class empties shows a count the collector no longer reports; the details panel shows the current one.
- Bind scope shows in the label and panel only, not in the shape.

### Neutral

- SPEC §9 gains a terminals paragraph, §14 the terminal labels, and §15 the Sockets section and the legend's Terminals group, when this is accepted.
- The demo needs synthetic ends for every class until the collector reports them.
- Light pipes (SPEC §10) can light an off-host bus and its trunk at the gateway with traffic, like any bus.

## Alternatives Considered

- **Listening as an open cup**, a square frustum with its mouth up, like a jack waiting for a plug. Physically apt, but UML draws the cup as a *required* interface, the client's side, so it says the opposite to a reader of that notation, and its mouth is seen only from above.
- **Off-host as a floor grommet beside each tower:** the stub dives through a framed dark cutout in the floor, like a cable leaving a data centre's raised floor. Local, with no routing cost and no long buses, but who talks outside is scattered across the landscape, and nothing marks the host's boundary.
- **Off-host as a wall along the landscape's edge** with the buses passing through slots. States the boundary literally, at far more geometry than one portal.
- **Unpaired as a frosted screen** standing across the stub's end: the peer is behind it. Close in meaning, but a translucent pane is nearly invisible at a distance and looks like the floor slabs.
- **Unpaired as a capped or severed end.** Reads as terminated or broken, while the peer exists.
- **Unplaced as a frosted cube.** Says "cannot see into", but it is another box beside the dashed one, and the two read alike at a distance.
- **Unplaced as a stub that fades out with no end-piece.** Says "unknown destination" cheaply, but it is a treatment of the band, which the operator asked to avoid.
- **Counts as stub lanes, ruled like a trunk.** Reuses the trunk's ruling, but a trunk's lanes count buses, and a class's sockets could join one hidden peer, so lanes would claim buses that may not exist.
- **Counts as stacked elements** (rings or discs, one per socket). Countable up close, but a stack is the tower's language, and at hundreds of sockets the stack needs a cap anyway.
- **Bind scope in the shape**, such as a raised ball for a port reachable from other machines. Puts exposure in the landscape view, at one more variant to learn; left to the label and panel until the operator wants it seen from afar.
- **Terminals on the tower's face, with no stub.** No floor taken, but a shape hung on a face is a glyph on the tower, and it loses the tie to the bus language.
- **One terminal per process, class and kind.** Exact per kind, but up to six objects per process where three carry the same through their stubs.

## As built

Appended on 2026-10-15, after acceptance, as the viewer's first slice of terminals landed. The decisions above stand as written; these notes say where the build differs from them or has not reached them yet.

- **The listening ball is matte.** It takes the faceted material with high roughness and low reflectance rather than the glossy finish of lids and cards (SPEC §13), so a facet facing the key light, which follows the camera, shows no flat white highlight.
- **An end-piece's far side can stand up to 2.3 from the face.** Decision 2's 1.8 holds for an end-piece that leaves a floor run within it. A deeper one stands just past the stub's 0.4 and a band width's 0.3, so at its largest (scale 2, 1.6 deep) its far side stands 2.3 from the face.
- **Stubs are drawn in meshes of their own, one per kind and category,** not in their kind and category's bus mesh as decision 11 has it. Bus meshes are rebuilt with each routing pass, while terminals are placed after it and change on their own; the shader draws both alike. End-pieces are entities sharing one mesh and one material per class, which the renderer batches.
- **The gateway (decision 5) is deferred.** Off-host connections have no shape: the details panel counts each process's and the legend the landscape's, with no gateway label (decision 7) and no portal icon (decision 10). The strata decision pending in PR #62 (branch `adr/landscape-strata`), ADR-304 there, would send them up to endpoints in the sky and replace the gateway.
- **Hover, click-to-select and selection brightening (decision 8) are not built.** Terminals and the gateway are not picked yet, and selection does not brighten terminals; #63 tracks them.
- **Click-to-select is built (2026-10-15, with ADR-309).** A click on a terminal's end-piece selects its process and, as ADR-309 amends decision 8, opens the terminal's own panel beside it. Hover tooltips and selection brightening are still not built; #63 keeps them.
- **The lights are world-fixed (2026-10-15, PR #80).** No light follows the camera any more: a fixed sun casts the shadows and a fixed fill from the opposite side lights the far faces (SPEC §13). The matte listening ball still stands, for a new reason. A glossy faceted ball would now flash white on whichever facet faces the sun or the fill toward the viewer, and the flash would hop from facet to facet as the camera orbits.
- **ADR-304 is accepted (2026-10-15, PR #62).** The strata decision the gateway item names as pending is on main as ADR-304, which replaces the gateway with beams to endpoints in the sky. It is not built yet, so off-host connections still have no shape.
