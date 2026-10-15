---
contract: adr/v1
kind: decision
verb: add
capability: interaction
basis:
  - operator: aaronsb
    level: guided
    said: "we should add a toggle for hulls too"
    via: "session message while inspecting make preview on a live collector, 2026-10-15, as recorded in issue #70 (https://github.com/aaronsb/procscape/issues/70)"
  - operator: aaronsb
    level: directed
    said: "before just 'adding a toggle' lets plan out control panel for things - might have collapsable window shades or something for future items"
    via: "session message while inspecting make preview on a live collector, 2026-10-15, the reply to the agent's plan to add a hull toggle"
  - operator: aaronsb
    level: directed
    said: "Legend becomes the panel (Recommended)"
    via: "the operator's choice in a session question on where the controls live, 2026-10-15, over 'Separate panel, legend stays' and 'Right-edge dock with inspector'. The option's label and description were written by the agent: one left-edge panel of window shades; the legend's groups become shades whose rows are live toggles (realising ADR-304's legend filters, draft PR #62); Layers, Routing and View shades alongside; the panel collapses to a thin strip"
  - operator: aaronsb
    level: directed
    said: "Persist to a config file (Recommended)"
    via: "the operator's choice in a session question on persistence, 2026-10-15, over 'Reset each run'. The option's label and description were written by the agent: saved under the user's config directory on change; the dev socket can still override for headless runs"
  - operator: aaronsb
    level: directed
    said: "Layers, Legend filters, Routing, View"
    via: "the operator's choice of all four options in a multi-select session question on the first slice's shades, 2026-10-15. The option labels and descriptions were written by the agent: Layers shows and hides buses, hulls, terminals, labels, slabs and the strata frame; Legend filters make the category, bus kind and stratum rows hide and show what they name; Routing holds the trunk threshold and the bundling switch; View holds fly mode, rearrange, camera reset and the inspector dock, with their keys shown"
  - upstream: "ADR-304, 'The landscape's height orders objects from data at rest below to the network above' (status proposed; draft PR #62, https://github.com/aaronsb/procscape/pull/62, branch adr/landscape-strata, not on main): its consequences give the legend a Strata group, 'one row per stratum, each a live filter that hides or shows its stratum (ADR-306's legend rule)'"
  - upstream: "ADR-306, 'Graphics style of the knowledge-graph-system web front end' (draft PR #62, https://github.com/aaronsb/procscape/pull/62, branch adr/landscape-strata, not on main), section 5: 'The legend is a live filter: collapsible sections, colour swatches or a gradient bar, and edge categories as checkboxes that hide their edges'"
  - evidence: "GitHub issue #69 (open): the inspector's following panel, standing at the window edge for an object out of view, can sit over the legend; the fix it names is to pass the legend's screen rect to the inspector's placement as an area to keep clear"
  - evidence: "Reading of the viewer on main at 31c9b45: legend.rs draws a static two-column egui area anchored at the bottom left, interactable so a click on it selects nothing, with the groups Processes and Strata, then Memory, Marked, Buses and Terminals; the viewer's controls are keys (F fly and Esc in camera.rs, R rearrange in link.rs, I dock in inspector/mod.rs, Esc clear in select.rs), the --trunk-at flag, and the dev socket's commands (trunks, fly, rearrange, select), which exist only in builds with the dev feature; buses.rs draws the bands of each kind and category as one mesh and keeps the last routing pass in Routed; hulls.rs draws a hull per family cluster with no way to hide it; the procscape crate depends on bevy, bevy_egui, clap and the two workspace crates, so serde and toml are not direct dependencies, though both are compiled into it through bevy (toml 1.1.8 through wesl); no code reads a config directory"
  - precedent: ADR-308
  - precedent: ADR-309
amends:
  - ADR-308#decision
observable:
  - "see: procscape --demo opens with one panel at the window's top left, its Layers and Processes shades open and Buses, Terminals, Memory, Strata, Routing and View closed; no legend stands at the bottom left"
  - "see: H, or the Hulls row, hides every hull and its label and shows them again unchanged, in orbit and while flying"
  - "see: turning off the network row hides the network towers, their labels, terminals and hulls, and every bus between two network towers; a bus from a network tower to a tower still shown stays, drawn faint, and ends where the network tower stood; nothing else moves; the Processes header reads '1 hidden', and the closed shade still says so"
  - "see: once buses can be selected (#71), a click on a faint bus opens its panel, which names the end that is hidden and the row that hides it; the hidden tower stays unselected"
  - "see: N folds the panel to a strip at the left edge marked as hiding something while any filter hides anything; N again opens it as it was"
  - "see: a selected tower's panel, sent to the window's left edge by turning the camera away, stands clear of the control panel"
  - "see: quitting and starting again restores every toggle, the open shades, the trunk threshold and the dock; the camera starts from the layout's fit"
  - "run: procscape dev control layers.hulls off, then procscape dev control layers.hulls, which replies off; the saved file is unchanged"
  - "run: cargo test -p procscape controls, for every id's parse and format, the file read and written, a malformed file left as it is, and dev-socket changes kept out of the file; panel, for the panel's measured rect reserved and the inspector placed clear of it; visibility, for the cascade from a hidden category to its terminals, hulls and labels, for a bus dimmed with one end hidden and hidden with both, and for hidden objects left out of picking and dimmed buses kept in it"
  - "run: docs/scripts/visual-guide --check, with ADR-310's concept sheet"
agent:
  name: claude
  model: claude-opus-5-5
considered:
  - operator: aaronsb
    said: "Keep them, dimmed"
    via: "the operator's choice in a session question, 2026-10-15: 'When a process category is hidden, what happens to buses connecting its towers to categories still shown?', over 'Hide those buses too' (the draft's rule) and 'Keep them, ending at the empty spot'. The chosen option's description, written by the agent: 'Buses to hidden towers stay but drawn faint, as a hint of the connection.'"
    covers: [cascade]
  - operator: aaronsb
    said: "Yes, add toml + serde (Recommended)"
    via: the operator's choice in a session question on the dependencies persistence needs, 2026-10-15, over 'No, hand-written flat file'; the option labels were written by the agent
  - operator: aaronsb
    said: "Keys as proposed, work in flight"
    via: the operator's choice in a session question on the new keys (H hulls, N the panel, Home fit all), 2026-10-15, over 'Keys as proposed, not in flight'; the option labels were written by the agent
  - operator: aaronsb
    said: "Process categories, Bus kinds, Terminal classes, Strata (except ground)"
    via: the operator's choice of all four options in a multi-select session question on which legend rows are filters, 2026-10-15; the option labels were written by the agent
  - operator: aaronsb
    said: "the storage could be an xdg path for this application. settings could save there too (in a subdir in the app path)"
    via: "session message, 2026-10-15, on where procscape keeps its files, with snapshots (issue #79) in view"
  - operator: aaronsb
    said: "XDG split, one app name (Recommended)"
    via: "the operator's choice in a session question, 2026-10-15: 'XDG gives config and data separate homes. How should procscape lay out its files?', over 'One app tree under data' (everything under ~/.local/share/procscape/ with settings/ and snapshots/ subdirectories). The option labels and descriptions were written by the agent; the chosen one read: 'Settings in ~/.config/procscape/settings/viewer.toml; snapshots in ~/.local/share/procscape/snapshots/. Follows the spec, so backup and dotfile tools treat each correctly.'"
  - operator: aaronsb
    said: "taking a snapshot can be a control panel item perhaps"
    via: "session message, 2026-10-15, on issue #79's snapshots"
  - operator: aaronsb
    said: "actually a snapshot should be part of some sort of analysis panel not settings. that wouldnt make sense to take a snapshot in the settings panel"
    via: session message, 2026-10-15, correcting the earlier 'taking a snapshot can be a control panel item perhaps'
  - operator: aaronsb
    said: "I reviewed the docs focusing mostly on the diagrams. In particular adr 307 was the most useful. They captured my intentions quite well, since a lot of this was discussed in previous sessions. Id say accept."
    via: "session message, 2026-10-15, after the operator read the draft records remotely, focusing on their diagrams; it answers the reading list of ADR-314, ADR-312, ADR-310 and ADR-304 to ADR-307 (PRs #99, #85, #74 and #62)"
    covers: [panel]
  - operator: aaronsb
    said: "All on the reading list (Recommended)"
    via: "the operator's choice in a session question, 2026-10-15, 'Which records should I accept?', over 'Only the #62 strata set (304–307)'. The option labels and descriptions were written by the agent; the chosen one read: 'ADR-314 routing, ADR-312 camera/walk, ADR-310 control panel, and ADR-304–307 strata/catalog/inspector (#62). Merge each PR; close the ramp-sheet PR #75 as superseded by ADR-314.' The operator was remote"
status: accepted
date: 2026-10-15
deciders:
  - aaronsb
related: []
---

# ADR-310: One control panel of window shades: the legend's rows become toggles, each control one state with three routes in

## Summary

- **Decided:** The viewer gets one control surface: a panel at the window's left edge that takes the legend's place. It is a stack of window shades, collapsible sections each with its own open or closed state, and the whole panel folds to a thin strip. The legend's groups become shades, and every row that names a class of drawn objects (a process category, a bus kind, a terminal class, a stratum) hides and shows what it names. Layers, Routing and View shades sit beside them. Every control is one piece of state with three routes in: its row in the panel, its key where it has one (shown beside the row), and one dev-socket command, `control <id> [<value>]`, so headless runs and tests drive the same state. An object shows only while every control that names it says show. A hidden process category takes its towers' labels, terminals and hulls with it. A bus between two hidden towers is hidden; a bus with one end still shown stays, drawn faint, as a hint of the connection, and ends where the hidden tower stands. What is drawn, faint or not, can be picked; what is hidden cannot. Hiding never moves anything: hidden objects keep updating and come back current. The panel's state is saved to `$XDG_CONFIG_HOME/procscape/settings/viewer.toml` when it changes; the camera is not saved. The panel holds how the scene is shown, not analysis: taking a snapshot or recording a capture belongs to a future analysis panel apart from it, and what those make goes under `$XDG_DATA_HOME/procscape/`.
- **Trades away:** A strip of the window's left edge, up to 224 pt of it while the panel is open. A filter left on is saved, so a later run can start with things hidden; the panel says how many in every shade's header and on the strip. Faint buses to a hidden category stay in the scene, so hiding a category clears less than it could. Persistence adds `toml` and `serde` as direct dependencies of the viewer, which the operator agreed; both are already compiled into it through Bevy.
- **One-way?** No. An egui panel, Bevy resources and a small config file, with no wire or layout state; reversible in one session. Once people have saved files, the file's keys become a small compatibility surface. Ignoring unknown keys and defaulting missing ones keeps that cheap.
- **Probes:** *Confident (panel):* you chose for the legend to become the panel. The left edge now holds one panel of sections you can open and close: the legend's rows double as on and off switches, Layers, Routing and View sit beside them, each switch shows its key where it has one, and the whole panel folds to a thin strip. Is that the panel you had in mind? *Not confident (cascade):* turning off a process category hides its towers and also every bus that touches them, including buses from categories still shown, so no line runs to an empty spot. Would you rather those buses stay, ending where the hidden towers stand, so you can still see what connects to that category?
- **Inversion:** Between controls that live only in keys and flags (nothing on screen, but nothing to learn from either) and a settings window apart from the scene (easy to find, but a second list naming what the legend already names). The answer makes the legend itself the control surface. The names you read are the switches you press.

## Context

The viewer's controls are keys nobody can see (F, R, I, Esc), a command-line flag for the trunk threshold, and dev-socket commands that exist only in development builds. The legend at the bottom left names every category, bus kind, terminal class and stratum, but none of its rows does anything. ADR-308 left the legend's live filters "for an interaction decision", and ADR-304, proposed in draft PR #62, asks for them. ADR-306 there, the style of the knowledge-graph front end this project borrows from, makes the legend a live filter with collapsible sections. A request for one more toggle, to hide the family hulls that cover towers on a dense machine, raised the general question: where controls live, how they reach headless runs and tests, and whether they last between runs. The inspector's following panel can also stand over the legend (#69), so the two panels need a rule for sharing the screen.

## Decision

1. **One panel, in the legend's place.** The legend becomes the control panel: one egui area at the window's top left, 12 px in, one column 224 pt wide. It grows downward as shades open, up to the window's height less 24 px, and scrolls inside past that. Its header reads Controls, with the button and key that fold it. Folded, it is a strip 24 pt wide down the left edge, 12 px in, holding the button and key that open it, and a mark while any filter hides anything. The panel takes the pointer as the legend did: a click on it selects nothing, a scroll over it scrolls the panel, and a drag that starts on it is the panel's.

2. **Shades.** A shade is a titled section that opens and closes on its header. Its header always shows how many of its rows hide something ("2 hidden"), open or closed, and a filter shade's header has an *all* button that shows every row again. Top to bottom, with what each holds and whether it starts open:

   | Shade | Holds | Starts |
   |---|---|---|
   | Layers | whole layers on and off: buses, hulls (`H`), terminals, labels, slabs, the strata frame | open |
   | Processes | the categories, each row a filter | open |
   | Buses | the bus kinds, each row a filter; the direction marks and the inferred row, which describe | closed |
   | Terminals | the terminal classes, each row a filter; the off-host count | closed |
   | Memory | the memory roles and the marks, which describe | closed |
   | Strata | the strata, each row a filter but the ground's (decision 5) | closed |
   | Routing | Trunks at: the trunk threshold, a number of 2 or more, or off | closed |
   | View | the actions and their keys: Fly (`F`), Rearrange (`R`), Fit all (`Home`), Dock inspector (`I`), Clear selection (`Esc`), Fold panel (`N`) | closed |

3. **Rows that filter and rows that describe.** A row filters when it names a class of objects the viewer draws. A click on it hides that class and a second click shows it again. A hidden row keeps its place, its check box empties, and its swatch and name fade, so the legend still reads as a legend. A row describes when it names a colour or mark within an object (a memory role, a mark, a direction mark) or a count (off host). Such rows have no check box, since hiding them would hollow out an object rather than hide one. The operator chose these four kinds of filter rows: process categories, bus kinds, terminal classes and strata, the ground excepted. A family that brings new objects brings its rows under this same rule.

4. **One state, three routes in.** Each control is a value in a Bevy resource owned by what it governs: the layers and filters in their own resources, the trunk threshold in `BusStyle` as now, the dock in the inspector's `Docked` as now, and the panel's own state (folded, each shade open or closed) in the panel's. The drawing modules read their resource and know nothing of the panel. One registry names every control by an id, `<shade>.<row>`, each part being the name as the panel shows it in lower case with every other run of characters replaced by a hyphen: `layers.hulls`, `processes.shell-dev`, `buses.network-socket`, `terminals.peer-unseen`, `strata.machine`, `routing.trunks-at`, `view.dock-inspector`. The panel's own state is `panel` (open or folded) and `shade.<shade>` (open or closed). Three routes reach the same value:
   - **The panel:** the control's row.
   - **A key, where it has one,** shown at the right of its row: `H` hulls, `N` the panel, `Home` fit all, and `F`, `R`, `I` and `Esc` as before. New keys are given only where a control is used often enough to earn one. A key does nothing while egui takes the keyboard. `H` and `N` act while flying as well, since they need no pointer and hiding hulls matters most when flying low through them; the operator chose the keys working in flight. `I` keeps ADR-309's rule.
   - **The dev socket:** `control` replies with every id and its value; `control <id>` replies with one; `control <id> <value>` sets it. Values are `on` or `off` for a filter or layer, `open`, `closed` or `folded` for the panel and its shades, and a number or `off` for `routing.trunks-at`. Actions keep their own verbs (`fly`, `rearrange`, `select none`), and fit all gains `fit`. An action also has an id in the registry, so the panel and `control` list it, and takes the value `run`: `control view.rearrange run` does what `rearrange` does, and replies as it does. `trunks <n>|off` stays as another name for `control routing.trunks-at`. An unknown id or value gets an error naming the ids or values allowed. The dev socket exists only in builds with the `dev` feature, so a release build has the first two routes.

5. **What hiding means.**
   - **Composition.** An object shows only while every control naming it says show. A bus shows while the Buses layer and its kind's row are on and the category of at least one of its ends is on; with exactly one end's category off it is drawn faint (below). A row under a layer that is off keeps its own state and shows dimmed, so turning the layer on again restores each row as it was. Search by pid or name (SPEC §15), when built, filters in the same way.
   - **A hidden category hides what belongs to its processes.** That is their towers, their labels, their terminals and the hulls of their families (a family shares one category). A terminal stands at one tower's face and means nothing without it.
   - **A bus with one end hidden stays, drawn faint.** It keeps its route and still ends at the hidden tower's box, where the tower stood, so it says that something there connects to what is shown without drawing the tower. It keeps its pattern and marks, its colour mixed a further 70% toward the floor's, in a mesh of its own beside its kind and category's. A bus whose two ends are both hidden is hidden, since it connects nothing on screen. The Buses layer and the bus kind rows hide a bus outright, faint or not: faintness answers only to a hidden end.
   - **Strata.** A stratum's row hides its level as drawn (plate, outline and label) and, as families arrive, the objects standing in it. The ground's row is not a toggle: the Processes rows filter the ground's objects, and the floor is what every other level is read against.
   - **Hiding never moves anything.** Hidden objects keep their places in the layout and their routes. The floor's extent, the held horizon and the routing are computed over everything, so turning a filter off or on moves nothing else.
   - **Hidden objects keep updating.** They take every change from the feed, so they come back current, not as they were when hidden. Entities are hidden through `Visibility` and stay alive. An entity spawned under a hiding control spawns hidden. Buses, merged into one mesh per kind and category, are re-meshed from the last routing pass (`Routed`) without routing again, leaving out the strands a control hides and moving those it dims into their faint meshes.
   - **What is drawn can be picked; what is hidden cannot.** A click passes through a hidden object to what stands behind, the label pass skips it, and `select <pid>` on one replies with an error naming the control that hides it. A faint bus is drawn, so when buses become selectable (#71, in progress on its own branch) it can be picked like any other bus. The operator kept it as a hint of the connection, and its panel is how a reader follows that hint: the panel names both ends and says which is hidden and by which row, and picking it selects the bus, never the hidden tower. A faint bus that answered no click would be a line on screen a reader could not tell from a fault.
   - **A selection that gets hidden is cleared,** as `Esc` clears it, and its panel closes. A panel tied by its hairline to something no longer drawn would point at nothing. A selected bus that turns faint stays selected.

6. **Persistence.**
   - **What is saved:** whether the panel is folded, each shade open or closed, every layer and filter, the trunk threshold and the inspector's dock. The camera, fly mode and the selection are not: a camera saved against one run's layout lands nowhere useful in the next, and the layout's fit already frames the scene.
   - **The app's two homes.** procscape follows the XDG split under one app name. Its config home, `$XDG_CONFIG_HOME/procscape/` (or `$HOME/.config/procscape/` when that variable is unset), holds what the user prefers, its settings in `settings/`. Its data home, `$XDG_DATA_HOME/procscape/` (or `$HOME/.local/share/procscape/`), holds what the app makes. Backup and dotfile tools treat each home as the spec intends. `snapshots/` under the data home is reserved for #79's snapshots; this record decides nothing else about them. The control panel writes only to the config home.
   - **Where the settings go:** `$XDG_CONFIG_HOME/procscape/settings/viewer.toml`, or `$HOME/.config/procscape/settings/viewer.toml` when that variable is unset, or the path in `$PROCSCAPE_CONFIG`, which tests use.
   - **The format** is TOML, one table per shade and one key per row, named as in the ids:

     ```toml
     [panel]
     folded = false

     [shades]
     layers = "open"
     processes = "open"

     [layers]
     hulls = false

     [processes]
     kernel-core = false

     [routing]
     trunks-at = 8
     ```

     A missing key takes its default, and an unknown key is ignored with a warning, so a row renamed or added never hides anything new.
   - **Writing:** the file is written 1 s after the last change and at exit, through a temporary file renamed into place. A file that cannot be read is logged and left as it is, and the run starts from the defaults without writing, so a mistake in a hand edit is not overwritten.
   - **What writes:** the file holds what the panel and the keys last set. A change from the dev socket, or from `--trunk-at`, applies to the run but not to the file: the file keeps the values the panel and keys last gave those controls, so a scripted capture never rewrites the user's choices. A headless run reads the file only when `$PROCSCAPE_CONFIG` names one, and never writes it, so captures start from the defaults or from a named file.

7. **Sharing the screen.** Each frame the panel publishes the rectangle egui measured for it, open or folded, as an area reserved on screen. The inspector's panel keeps off reserved areas as it keeps off its object (ADR-309 decision 4). For an object out of view, the window's edge on a reserved area's side is that area's edge: the panel stands beside the area, its arrowhead at the area's edge, and slides along it as it would along the window's. This settles #69. Labels are not drawn under a reserved area, as they give way to the inspector's panel. The control panel is drawn first, then the inspector, then labels. Stratum labels keep ADR-308's 12 px from every edge and also keep off the reserved area. This replaces the bottom-left legend that ADR-308 decision 5 relied on.

8. **Reserved, not built.** Nothing is drawn for a shade or row until what it controls exists (ADR-304 decision 8 in draft PR #62: nothing drawn for decoration). These names and places are held:
   - **Collector**, above Layers: the link, the last scan and the collector's limits.
   - **One shade per new family** (endpoints, devices, filesystems and the like), between Memory and Strata, in their strata's order from the sky down.
   - **Bundled routes**, a switch in Routing, with the bundled-routing work in progress on its own branch.
   - **Activity**, after View, for showing and hiding what the activity probes draw.

   **Not in this panel: analysis.** The control panel holds how the scene is shown, the state its config-home file keeps. Taking a snapshot of what the viewer holds (#79) and recording a session to the capture journal (SPEC §11) make something to keep, study or load, in the data home; they are analysis, not settings. Both belong to a future analysis panel, apart from this one, named here and not designed. Snapshots are decided with #79, and that panel with them. The Capture shade this record first reserved moves there by the same reasoning: recording a session is something the reader does to study the system, not a choice of how it is drawn.
   - **Search**, at the top of the panel, under its header.

9. **Cost.** A toggle changes a resource. Visibility is applied only when a control or the set of entities changes. A toggle that touches buses re-meshes them from the last routing pass, the sweep's share of a pass and not the routing's. Faint buses at most double the bus meshes, one faint mesh beside each kind and category's. The panel is a fixed amount of egui work each frame, within SPEC §4's exception for egui.

10. **The concept sheet.** ![ADR-310 concept sheet: the control panel open with Layers and Processes shades expanded and the rest closed, the Buses, Routing and View shades opened alone, the panel folded to a strip, and one control's three routes in](figures/ADR-310-control-panel.svg)

### Implementation guidance

The panel replaces `legend.rs` as a module of its own (`panel/`), and the legend's row painters move into it unchanged. The registry and the file live apart from the panel (`controls/`: ids and values, parse and format; `controls/file.rs`: read, debounce, write), so the dev socket, the keys and the tests use the registry without the panel. Applying visibility is one small system per kind of object, each reading its own resource, so a new family adds a system and a resource without touching the others. Each file stays well under 500 lines.

## Consequences

### Positive

- Every control can be seen, named and reached three ways, and a test drives exactly what a click does.
- The legend's names and the switches are one list, so a reader learns one vocabulary and the dev socket's ids read the same.
- Hiding is honest: nothing moves when a filter changes, the panel always says how much is hidden, and a faint bus marks a connection to something hidden without drawing it.
- New families, the collector's status and capture each have a place to land without another decision on where controls go.
- The inspector and the panel share the screen by one rule, which settles #69.

### Negative

- The panel covers up to 224 pt of the window's left edge while open; folding it gives that back.
- A saved filter can surprise a later run; the counts on the headers and the strip are the only reminder.
- Faint buses to a hidden category still cross the scene. A reader who wants them gone hides their kind or the Buses layer, which hides the full-strength buses of that kind too.
- The procscape crate gains two direct dependencies, `toml` and `serde`, which the operator agreed. Both are already compiled into it through Bevy (toml 1.1.8 through wesl, serde through several crates), so no new crate enters `Cargo.lock`. They become ours to keep current.
- A toggle that touches buses costs a re-mesh, tens of milliseconds on a busy desktop.

### Neutral

- ADR-308 decision 6 is amended: the strata rows become filters, and the legend's place at the bottom left is the panel's at the top left. Decision 5's stratum labels keep off the panel's reserved area.
- SPEC §15's interaction list gains the panel, `N`, `H` and `Home` for fit all. Its Memory legend paragraph describes the panel's shades. The visual guide's legend sheet becomes the panel's.
- Issue #70's hull toggle is the Layers shade's Hulls row and `H`. That issue asked for a key that does nothing while flying; `H` acts while flying (decision 4), as the operator chose, and this record supersedes that bullet of #70.

## Alternatives Considered

- **A separate panel, the legend left as it is.** Kept the legend's look, but two lists would name the same categories, one to read and one to press, and a reader would toggle in one and look for the result in the other. The operator chose the legend as the panel.
- **A dock on the right edge with the inspector.** One side would carry both the controls and the docked inspector, so each would push the other down; the left edge was free.
- **Keys and flags only, adding `H`.** The least work, but thirteen categories, four bus kinds and six strata cannot each have a key, and a key cannot be seen.
- **A hidden category also hides every bus touching it.** This draft's first rule: no line runs to an empty spot, but where the hidden category connects is lost. The operator chose to keep those buses, faint.
- **Keep those buses at full strength, ending at the empty spot.** Shows the connection, but reads as though the tower were still there and draws the eye to nothing. The operator chose faint.
- **Dimming instead of hiding.** Keeps context, but does not clear the clutter, which is why a hull toggle was asked for. It could become a second mode of the same rows later.
- **Resetting each run.** No surprises at start, but every session would begin by switching the same things off again. The operator chose a file.
- **Saving the camera.** A view saved against one run's layout points at nothing useful when the layout differs, as it does on each machine and after Rearrange.
- **Saving changes from the dev socket.** Scripted captures and tests would rewrite the user's choices.
- **A hand-written flat file with no new dependency.** Viable, but it reads only the flat subset it writes, so a hand edit using any other TOML form would be refused. The operator chose `toml` and `serde`.
- **One app tree under the data home,** settings in `settings/` beside `snapshots/` under `$XDG_DATA_HOME/procscape/`. One place to find everything, but settings would sit where backup and dotfile tools expect generated data. The operator chose the XDG split under one app name.
- **Analysis actions in the control panel** (a Save snapshot item and a Capture shade). One panel for everything, but it would mix how the scene is shown with making things to keep. The operator placed snapshots in an analysis panel instead, and capture follows them.
- **RON or Bevy's reflection for the file.** RON is in the build too, but fewer people can edit it by hand, and reflection would tie the file to the resources' Rust shapes.

## Revisions

- 2026-10-15, while proposed, after the operator's answers under `considered`: a bus with one end in a hidden category now stays, drawn faint and ending where the hidden tower stands, and only a bus with both ends hidden is hidden (the draft hid every bus touching a hidden category); a faint bus can be picked once buses are selectable; the dependencies on `toml` and `serde` are agreed; the keys working in flight and the four kinds of filter rows are confirmed. The Summary's probes are kept as they were asked.
- 2026-10-15, while proposed, after the operator's answers on files and snapshots under `considered`: the settings file moves to `$XDG_CONFIG_HOME/procscape/settings/viewer.toml`; `$XDG_DATA_HOME/procscape/` is named as the app's data home, with `snapshots/` reserved for #79; actions take ids in the registry, run with `control <id> run`; and analysis (snapshots and capture) is placed in a future analysis panel apart from this one, so the reserved Capture shade leaves the control panel. A Save snapshot item was considered for the Capture shade and withdrawn on the operator's correction before it was committed.
