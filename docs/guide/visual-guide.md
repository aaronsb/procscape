# Visual guide

What each thing the viewer draws means, one sheet per topic. The sheets are isometric and schematic, seen from the side the default view looks from: a tower shows its top, its +x face (lower right) and its +z face (lower left). Colours, proportions and names follow the viewer's source. `docs/scripts/visual-guide` draws every sheet; `docs/scripts/visual-guide --check` names any committed sheet that differs from what it draws.

## Towers and memory cards

![Towers and memory cards: a landscape of six processes, then rows on address order, one card per mapped object, the volume rule, broken cards, colour, and lids](figures/towers.svg)

A tower is one process standing on its cell of the floor. Its cards are its memory map in address order from the floor up, one card per mapped object, each sized by the volume rule. A card takes its role's colour blended halfway toward the process's category colour, which also colours the lid and the label. A process with no readable map, such as a kernel thread, is one solid block.

## Memory marks

![Memory marks: write + exec, deleted file, shared and address cage, each in place and close up, and a merged card](figures/marks.svg)

A mark is a pattern in a fixed ink over a card's own colour: amber rising stripes for write + exec, red cross-hatch for a deleted file, white dots for shared memory, pale blue upright stripes for an address cage. A region carries at most one, in that order of precedence.

## Buses

![Buses: four relations routed through the trays, then each kind's band close up, and a bus's port and bends](figures/buses.svg)

A bus is one relation between two processes, a flat band from a port on one tower to a port on the other, running in trays along the gaps between cells. Its colour is the category of the process it leaves from, drawn toward the floor. Its kind is the pattern along it, in a lighter tone of that colour: unix sockets plain, pipes diagonal stripes, network sockets dots, shared resources crosshatch.

## Trunks

![Trunks: a hub's eight buses sharing one port, then bands side by side, a trunk ruled into lanes, and a bus leaving a trunk](figures/trunks.svg)

Eight or more buses of one kind and category sharing a port or a stretch of tray collapse into a trunk (the threshold is `--trunk-at N`). A trunk is one band twice as thick, ruled into one lane per bus, and narrows behind each bus that leaves it.

## Direction marks

![Direction marks: pipes with arrowheads from writer to reader, sockets with pairs pointing apart, shared resources with none, and where marks sit along a band](figures/direction.svg)

A single band carries [ArchiMate's filled arrowheads](../architecture/viewer/ADR-302-bus-direction-marks-follow-archimate-s-flow-and-access-arrowheads.md): a pipe's point from writer to reader, a unix or network socket's come in pairs pointing apart, and a shared resource carries none. Marks start 2 band widths from the band's origin and repeat every 8. A trunk carries none.

## The legend

![The legend: the panel enlarged, each group beside what it colours in the scene, and where the panel sits in the window](figures/legend.svg)

The panel at the bottom left lists the process categories in one column, and the memory roles, marks, bus kinds and direction marks in the other.

Terminals for sockets with no visible peer, proposed in draft PR #55, join this guide when they are built.
