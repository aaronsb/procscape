# Visual guide

What each thing the viewer draws means, one sheet per topic. The sheets are isometric and schematic, seen from the side the default view looks from: a tower shows its top, its +x face (lower right) and its +z face (lower left). Colours, proportions and names follow the viewer's source.

## Towers and memory cards

![Towers and memory cards: a landscape of six processes, then rows on address order, one card per mapped object, the volume rule, broken cards, colour, and lids](figures/towers.svg)

A tower is one process standing on its cell of the floor. Its cards are its memory map in address order from the floor up, one card per mapped object, each sized by the volume rule. A card takes its role's colour blended halfway toward the process's category colour, which also colours the lid and the label. A process with no readable map, such as a kernel thread, is one solid block.

## Memory marks

![Memory marks: write + exec, deleted file, shared and address cage, each in place and close up, and a merged card](figures/marks.svg)

A mark is a pattern in a fixed ink over a card's own colour: amber rising stripes for write + exec, red cross-hatch for a deleted file, white dots for shared memory, pale blue upright stripes for an address cage. A region carries at most one, in that order of precedence.

## Buses

![Buses: four relations routed through the trays, then each kind's band close up, and a bus's port and bends](figures/buses.svg)

A bus is one relation between two processes, a flat band from a port on one tower to a port on the other, running in trays along the gaps between cells. It leaves from the process with the lower process ID and takes that process's category colour, muted 45% toward the floor's colour. Its kind is the pattern along it, in a lighter tone of that colour: unix sockets plain, pipes diagonal stripes, network sockets dots, shared resources crosshatch. The viewer draws the relations the collector reports, and `procscape --demo` draws synthetic ones. A relation the collector inferred rather than confirmed is drawn like any other but without direction marks, and the details panel names it inferred.

## Trunks

![Trunks: a hub's eight buses sharing one port, then bands side by side, a trunk ruled into lanes, and a bus leaving a trunk](figures/trunks.svg)

Buses of one kind and category sharing a port or a stretch of tray collapse into a trunk once there are 8 of them (`--trunk-at N`). A trunk is one band twice as thick, ruled into one lane per bus, and narrows behind each bus that leaves it.

## Direction marks

![Direction marks: pipes with arrowheads from writer to reader, sockets with pairs pointing apart, shared resources with none, and where marks sit along a band](figures/direction.svg)

A single band carries [ArchiMate's filled arrowheads](../architecture/viewer/ADR-302-bus-direction-marks-follow-archimate-s-flow-and-access-arrowheads.md): a pipe points from writer to reader, a unix or network socket carries pairs pointing apart, and a shared resource or an inferred relation carries none. Marks start 2 band widths from the band's origin and repeat every 8. A trunk carries none.

## Terminals

![Terminals: listening, unpaired and unplaced sockets in front of a tower's +z face, each class's end-piece close up, how counts step, and off-host connections counted in the details panel](figures/terminals.svg)

A socket that forms no bus ends in a [terminal](../architecture/viewer/ADR-303-sockets-without-a-peer-end-in-terminals-shaped-by-their-class.md): one per process and class, standing on the floor in front of the tower's +z face, which buses never use, on one stub per kind in that kind's bus pattern. A listening port ends in a faceted ball, a peer out of sight in a box drawn only in dashed edges, and sockets in a network namespace the collector could not read in a grey translucent cloud. An end-piece grows a step with each doubling of its count, and a class that empties holds its last count for 5 s. Terminals are labelled within 45 of the camera, and the selected process's at any distance; a listening label names up to three ports and never a UDP client's ephemeral port. Connections off the host have no shape yet: the details panel's Sockets section counts each process's, and the legend the landscape's.

## The legend

![The legend: the panel enlarged, each group beside what it colours in the scene, and where the panel sits in the window](figures/legend.svg)

The panel at the bottom left lists the process categories, the strata and the firmware's two shapes in one column, and the memory roles, marks, bus kinds, direction marks and terminals in the other.

## Strata

![Strata: the frame around a landscape, the heights in floor pitches, the held horizon, the frame from above and from below, and the legend's Strata rows](figures/strata.svg)

Height orders the landscape from data at rest below to leaving the host above ([ADR-308](../architecture/viewer/ADR-308-the-strata-frame-marks-each-stratum-s-level-empty-until-its-objects-are-drawn.md)). The viewer draws the frame of the strata before it draws anything to stand in them: of the six, the ground, storage and bedrock hold something, and every other label ends "not yet drawn", which stays true whether or not the collector reads that stratum's objects. Storage holds the disks, filesystems and swap areas and the selected process's file links ([ADR-305 §10](../architecture/viewer/ADR-305-landscape-catalog-every-object-type-s-stratum-form-and-source.md)), from what ADR-203 has the collector send; `B` looks at it from below the floor. Bedrock holds the firmware the collector read at its start ([ADR-305 §11](../architecture/viewer/ADR-305-landscape-catalog-every-object-type-s-stratum-form-and-source.md)): a steel tablet for the system firmware, the EFI variables, the CPUs' microcode, each GPU's video BIOS and each NVMe controller's firmware, and a cube for the TPM, in one row under the floor's centre, each labelled and opening its own panel. Below the ground each stratum is a plate, the floor's extent in steel at 4% with an outline in grid colour, the plates 36 apart: the machine's at −36, storage's at −72 and bedrock's at −108. The floor stays opaque, so from above the plates show only past its near edges; fly below the floor (`F`, then `Q`) to see them as sheets. The horizon is the floor's outline 3 floor pitches above the highest floor, at 18·(F+3), and the sky deck, 2 pitches higher at 18·(F+5), has no surface, only its label. Both are set at each full layout and move only when a newcomer's band would come within 2 of the horizon. Each label stands at the floor's rightmost corner in view where it reads whole, reads at any distance, and gives way to every tower and hull label it would overlap.

## Inspector

![Inspector: a selected tower's panel beside it, joined by a hairline to the centre of its lid; a terminal's panel; a selected bus in the selection colour with its panel; the leader's shape; a hidden object and one out of view; the docked panel; labels giving way](figures/inspector.svg)

Selecting an object opens its panel beside it ([ADR-309](../architecture/viewer/ADR-309-a-selected-object-s-panel-follows-it-tied-to-its-geometry-by-a-hairline.md)): a tower opens its process's details, and a click on a terminal's end-piece selects its process and opens that terminal's panel, with only what the last scan read of its class. A click on a bus selects it at the point clicked: its route turns the selection colour from port to port, and its own panel opens there beside any process's panel ([ADR-311](../architecture/viewer/ADR-311-inspector-panels-hold-a-slot-per-kind-a-part-s-panel-ties-to-its-parent-s-an-independent-object-s-stands-alone.md)), naming both ends, the kind, which way it runs and whether the relation was confirmed or inferred. Where the clicked stretch carries several buses, as in a trunk, the panel lists them by kind and by the end they share, all highlighted until one is chosen, and a text box narrows the list. Each panel keeps off those placed before it. The panel stands 40 px beside the object's outline on screen, on the side with the most room, keeps that side as the camera moves, and stays 12 px inside the window. A hairline 1.5 px wide in the process's colour runs from a dot on the centre of the tower's lid, or on the top of the end-piece, to the panel's side, level with the dot but no higher than the header. No label is drawn over the panel. A hidden object's hairline is dashed; an object out of view leaves its panel at the window's edge, the hairline ending in an arrowhead toward it. `I`, or the panel's dock button, docks the panels in one column at the window's top right, where they keep their hairlines. The memory slice's panel is the next slice, decided in ADR-311 as a panel tied to its stripe and to the process's.
