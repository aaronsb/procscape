---
contract: adr/v1
kind: decision
verb: add
capability: rendering
basis:
  - operator: aaronsb
    level: directed
    said: "remember that routing isn't coupled to framerate, it's coupled to itself. we make the best effort to compute routes, and if a process is gone but a route remains, then the route will eventually catch up. this also brings up an interesting possibility of hashing a route and a process path/invocation, and only updating it's pid if its the same process again. this means that we can begin to ghost out routes and processes, and if we perform a hash check before re-routing the entire scene, probably save a bit of execution time"
    via: session messages while inspecting make preview on a live collector
  - operator: aaronsb
    level: directed
    said: "so basically, we hash a process invocation (with params path etc), retained hashed pathing and ghost it for a while ( some number of rendering ticks...multiple seconds) and as soon as we've learned that it's an invalid object (a ghost) then we desaturate it and maybe make it transparent. (some sort of visual style). this goes for all object types. if a new scan finds an active instance of that, then the very first thing we do in a prioritized pipeline is turn it back solid again (unghost it) and then we can lazy update related pipe objects and other related objects (since they're hashed too) with new properties up to and including leaving related objects ghosted so they fall off anyway. (for instance, there's no guarantee that a processe will spawn the same pipes, endpoints, relationships, or even memory pages each time)"
    via: session messages while inspecting make preview on a live collector
  - operator: aaronsb
    level: guided
    said: "this would help with visual routing stability too (objects don't just disappear and come back from one sync to the next)"
    via: operator direction in the session, relayed verbatim by the coordinating session
  - operator: aaronsb
    level: directed
    said: "for instance, if we're running a cargo build process, there could be many many invocations, some of which are hashed identically (parameters, path) but actually do different things and are fully different items. visually, we're just going to see the item phasing in and out of existence, but if we inspect it, we're seeing things change. the relationships and connections update as fast as possible, and since the hashing of those reduces churn, we should save on trying to 'recompute the world' all the time"
    via: operator direction in the session, relayed verbatim by the coordinating session
  - operator: aaronsb
    level: guided
    said: "as soon as the revived tower gets a memory page update, it's memory stack is changing shape - probably rippling or jiggling as it's stack is different on every update. (while it alternates between ghosting and unghosting)"
    via: operator direction in the session, relayed verbatim by the coordinating session
  - operator: aaronsb
    level: guided
    said: "because the routes ghost too it's an honest disclosure of what's happening - certain things just happen way faster than they can be seen or sensed at human scale. the ghosting allows a persistence of vision"
    via: operator direction in the session, relayed verbatim by the coordinating session
  - operator: aaronsb
    level: guided
    said: "right we've got a minimum nyquist-ish awareness of whats going on anyway. there could be a lazy reader if we actually do collect this information somehow and propagate ghosts but that sounds like it could be a mess"
    via: operator direction in the session, relayed verbatim by the coordinating session
  - operator: aaronsb
    level: guided
    said: "you could add to that thing in alternative is a high resolution timer focus that would actually sample and backfill things. this is a high effort activity but it could be valuable."
    via: operator direction in the session, relayed verbatim by the coordinating session
  - operator: aaronsb
    level: guided
    said: "this 'focus' mode would need to follow conventions in normal real work. if I run strace on a process and want to see literally every event, (say I'm inspecting something) - that activity is focused on something i'm working on. you'd never strace...the whole system, it would grind to a halt"
    via: operator direction in the session, relayed verbatim by the coordinating session
  - evidence: "Reading of the code on main at 3d4343e. Protocol (procscape-protocol lib.rs, version 3): a process is identified by ProcessId { pid, start_ticks }; ProcessInfo carries parent: Option<ProcessId>, name (comm), cmdline (argv, cut at 64 KiB and ending in '[truncated]'), uid and euid; there is no executable path and no working directory, and the collector reads neither (procfs.rs). Under --conceal the collector conceals other users' map addresses and relations (state.rs, maps.rs conceal), and still sends their comm, argv, uids and region paths. Every collector tick advances the sequence number and sends one frame, a Delta (an empty one included: state.rs advance builds Delta::empty each tick) or, on a tick that compacts the path table, a Snapshot at the same sequence (server.rs tick), so the sequence counts scans, and each frame carries captured_at_ms; --interval defaults to 1 s and --relations-interval to 3 s (main.rs). A process absent from one tick is reported exited at once (state.rs retain), and #8 records that a transient stat failure does this to a live process. Viewer link thread (link.rs): Mirror::apply removes an exited process from processes, Placement and layouts in the same delta, and the tower feed despawns it (FeedEvent::Remove, towers.rs apply_feed); a resync snapshot removes whatever it does not list (Mirror::adopt). Placement::remove frees the spot and slot for later newcomers (procscape-layout placement.rs). Card slots (slots.rs Layout) are held by start address (held) or by address range (ranges, merged towers); a Card has only a start and stripes of role, mark and bytes (cards.rs). Routing (buses.rs follow) runs on the main thread inside Update whenever the Relations resource, the bus style, or a tower at the end of a relation changes, despawning and re-meshing every bus; RouteStats counts passes and the dev socket's state reports them (dev.rs). Terminals linger 5 s after a class empties and go at once with their process (terminals/linger.rs, LINGER_SECONDS). A family is keyed by parent ProcessId, category and family name (procscape-layout lib.rs Family, FamilyKey). The faceted material set already has alpha-blended variants for a broken card's join and the floor slabs (faceted.rs, AlphaMode::Blend)"
  - upstream: "GitHub issue #91 (open), 'viewer: routing runs on its own clock, keyed by stable identity, and skips work when nothing changed': asks for a decision record on what goes into identity, what concealment allows, and what counts as the same process again; measure how often consecutive passes have identical inputs, how often an exiting process returns with the same identity, and the latency of a full pass off-thread"
  - upstream: "GitHub issue #41 (open), 'viewer: ghost exited processes and revive them when they return': a ghost keeps its spot and tower; look translucent and desaturated; expiry at Rearrange, after a time limit, and by a cap; interplay with families, routes, labels and selection"
  - upstream: "GitHub issue #31 (open), 'viewer: stable card slots need a key that survives concealment': under --conceal starts shift, so slots should key on something address-free"
  - upstream: "GitHub issue #8 (open), 'collector: transient stat failure reports exit and re-add'"
  - upstream: "GitHub issue #84 (open), 'viewer: the floor heats where processes and memory churn, and cools off': counts process starts and exits and region changes as heat; states that a process living shorter than one scan is never seen"
  - upstream: "GitHub issue #48 (open), routing's cost; SPEC §16 records the pass at about 175 ms for 1,400 relations on the main thread"
  - upstream: "GitHub issue #76 (open), 'viewer: buses cross at flight levels instead of humping', and draft PR #89 (branch feat/bundled-routes), bundled bus routing: both couple routes to one another within one pass"
  - upstream: "ADR-310, the control panel of window shades (status proposed; draft PR #74, branch adr/control-panel, not on main): control ids `<shade>.<row>` reached by panel row, key and the dev socket's `control <id> [<value>]`; a bus with one end hidden stays, drawn faint (its colour mixed a further 70% toward the floor's); hidden objects keep updating and their routes; what is drawn can be picked"
  - upstream: "ADR-305, the landscape catalog (status proposed; draft PR #62, branch adr/landscape-strata, not on main): its 'Not now' list defers everything that needs eBPF; it does not name exec and exit events, which #84 refers to as belonging to that list"
  - upstream: "SPEC §3.2 and §3.3: the focus tier (smaps for one selected process) and ClientFrame::Focus exist in the protocol; the collector logs 'focus tier not built yet' (server.rs) and HANDOFF.md lists the focus tier as open work"
  - standard: "The Nyquist–Shannon sampling theorem: a signal sampled at interval T cannot show events shorter than T reliably; here an object living less than one scan interval may never be sampled"
  - precedent: ADR-300
  - precedent: ADR-301
  - precedent: ADR-303
  - precedent: ADR-308
  - precedent: ADR-309
  - precedent: ADR-311
  - precedent: ADR-400
  - precedent: ADR-401
  - precedent: ADR-402
amends:
  - ADR-300#decision
  - ADR-303#decision
  - ADR-311#decision
observable:
  - "see: in a live view, a process restarted with the same invocation (kill a respawning user service, or run the same command twice under one shell) turns ghost when it exits and is solid again in the same spot within one scan, its tower's pid updated; the dev socket's `state` names the same spot before and after"
  - "see: of the restarted process's pipes, one it opens again turns solid on the next relations scan; one it does not open stays ghost and fades out once its ghost life ends"
  - "run: with the scene unchanged for ten scans, the dev socket's `state` shows the routing pass counter unchanged and the skipped counter rising"
  - "run: a process missed for exactly one scan and then reported again (simulated by dropping it from one delta in a link test) causes no routing pass and no change in any other bus's lane, bundle or level"
  - "run: two consecutive instances with the same identity and the same libraries produce the same card slots, slot for slot, in a slots test"
  - "see: the concept sheet and the demo show the ghost look on a tower, its cards, a bus, a trunk, a terminal, a hull and a label"
agent:
  name: claude-code
  model: claude-opus-5-5
considered:
  - operator: aaronsb
    said: "10 s is about right"
    via: "session question on how long a ghost lasts before it expires (the lifetime probe); rejected options: 'Longer (e.g. 30 s)' and 'Shorter (e.g. 3-5 s)'; option labels were agent-written; relayed by the coordinating session"
    covers: [lifetime]
  - operator: aaronsb
    said: "Yes, R clears ghosts"
    via: "session question on whether pressing R (Rearrange) clears every ghost (the rearrange probe); rejected option: 'No, ghosts survive R'; option labels were agent-written; relayed by the coordinating session"
    covers: [rearrange]
  - operator: aaronsb
    said: "I agree with the adr. let's accept it"
    via: "session message after reading ADR-313 on branch adr/identity-ghosts (draft PR #92)"
status: accepted
date: 2026-10-15
deciders:
  - aaronsb
related: []
---

# ADR-313: Every drawn object has a stable identity, and one that disappears is ghosted, then revived or dropped

## Summary

- **Decided:** Every drawn object has an identity built from what it is, not from a transient id such as a pid or an address. Its life runs live, then ghost, then revived or expired.
  - **Ghosting:** when an object goes, it becomes a ghost. It keeps its place, its routes and any open panel, and it is drawn desaturated and see-through, a look that reads "was here".
  - **Revival:** when a scan finds a live instance with the same identity, the ghost is revived before anything else: solid again, in its old place, with the new pid. Its related objects (cards, buses, terminals) are then matched by identity as the collector delivers them. A related object that does not come back stays ghost and expires on its own clock.
  - **Expiry:** a ghost expires after ten scans by default, counted in collector scans, not frames. A newcomer may also evict the oldest ghost in its group when the group is full, and Rearrange clears every ghost.
  - **Routing:** routing moves off the frame onto its own clock. It hashes its inputs, keyed by identity, and skips a pass whose inputs did not change.
  - **Principle:** a ghost is an honest disclosure of activity too fast to see. It never stands in for something the collector did not read. The scan interval is the view's sampling rate.
- **Trades away:**
  - **Continuity is visual, not semantic.** A revived tower may be a different run doing different work, such as a rustc with the same arguments compiling another crate. The inspector says so.
  - **Fuller layouts during churn.** Ghosts hold slots, so a burst of short-lived processes spills newcomers sooner.
  - **Lag.** Routes, terminals and cards trail the processes by up to a relations scan, plus one routing pass.
  - **Protocol change.** The protocol must add the executable's path.
- **One-way?** No. The identity, the ghost state and the input hash are viewer state held in memory. They are never sent, stored or written to a capture. The protocol field is additive. Reversible in one session; see Reversibility.
- **Probes:**
  - *Not confident (lifetime):* you asked for ghosts to last "multiple seconds". The default is ten scans, about ten seconds at the usual one-second scan, long enough for a returning process's pipes to be read again. Is ten seconds about right, or should a build's flicker linger longer?
  - *Confident (rearrange):* pressing R repacks the floor and clears every ghost at once, so the fresh layout holds only what is live. Is that what you want R to do?
- **Inversion:** One end draws exactly what the last scan saw: honest about the instant, but objects blink and routes reshuffle on every flicker. The other end keeps everything ever seen: steady, but it lies about the present. The answer keeps what was seen for a bounded, visible while, marked as past, and lets identity, not pid, decide what is the same.

## Context

The viewer mirrors the collector's state one scan at a time. A process that a scan does not report is removed in that delta. Its tower despawns and its placement slot is freed. Its relations end, the whole scene reroutes, and its terminals go at once (link.rs, towers.rs, buses.rs). A process that returns is a new `ProcessId` and is placed like any newcomer. During a build, a test run or a respawning service, towers blink, the floor plan fills and empties, and every exit and return moves every bus's lane. A torn read does the same to a process that never left (#8).

The operator, watching a live collector, framed the fix in three parts. Routing is coupled to itself, not to the frame rate. Objects are keyed by a hash of what they are, so a returning process takes back its old self with only its pid updated. And a hash check before rerouting saves the work of recomputing the world. Ghosting also steadies routing: objects stop vanishing and returning between syncs. The operator then named the principle: ghosting is "an honest disclosure of what's happening - certain things just happen way faster than they can be seen or sensed at human scale", a persistence of vision. That fits ADR-308's rule that nothing stands in for an object the collector does not read. A ghost shows something that was read and has since gone.

Two consequences of that framing set the limits. A run that ends and another that starts with the same invocation are, to the eye, one object phasing in and out, and the operator accepted this: inspecting it shows its facts changing. And the scan interval is a sampling rate: anything that lives and dies between two scans is never seen, so ghosting cannot disclose it.

What identifies a process today is its pid and start time, its parent's pid and start time, its `comm`, its argv (cut at 64 KiB), and its real and effective uid. The protocol carries no executable path and no working directory. Under `--conceal` the collector conceals other users' addresses and relations, but sends their names, argv, uids and region paths (ADR-400, ADR-401).

## Decision

### 1. Identity

Every drawn object has an identity built from what it is. A live object's transient ids (its pid and start time, a region's addresses) are properties of its current instance, and the identity outlives them.

| Object | Identity |
|---|---|
| Process | its class key plus an ordinal (below) |
| Bus | its two ends' process identities and its kind; for a pipe the ends are ordered writer then reader, for every other kind they are unordered |
| Terminal (ADR-303) | its process's identity and its class; each stub adds its kind. A listening terminal's ports are its contents, reconciled like a card's size, not part of its identity, since one terminal holds every port of its class |
| Card (SPEC §7) | its process's identity, its first stripe's role and mark, its backing (the decoded path for a file mapping, the name of a named anonymous region, otherwise "anonymous"), and an occurrence ordinal among the process's cards with the same role, mark and backing, in address order |
| Merged slot (ADR-300) | the identity of the card at the start of its range |
| Hull (SPEC §8) | its family key: the parent's process identity, the category, and the family name |
| Label | its object's identity |

- **A process's class key** is its executable path once the protocol carries it (below), its `comm`, its argv as sent, its real uid, and its parent's process identity, or "root" when its parent is not held. The parent is taken when the process is first seen and kept: a process re-parented to init or a subreaper when its parent exits keeps the identity it had. An exec replaces the executable, `comm` and argv, so the class key is recomputed on an exec. The object stays the same while it lives, and the new key is what a later return matches.
- **Left out of the class key:**
  - the working directory, which is not sent, needs ptrace-level access to read for another user's process, and changes under a live shell;
  - the effective uid, which a setuid program changes mid-life;
  - the layout family, which is derived from the name and changes when layout rules do;
  - every address.
- **Where it is computed:** on the viewer's link thread, from the fields the viewer already holds. The collector computes nothing new.
- **What the protocol must add:** `ProcessInfo` gains `exe: PathId`, the target of `/proc/PID/exe` sent through the path table, with `PathId::NONE` when it cannot be read and for kernel threads. That makes protocol version 4. The executable separates two programs that share an argv (two `python` interpreters running one script name), and it holds where argv is rewritten (`sshd: user [priv]`). The collector reads it under the same privilege as the map, so the field reveals nothing the map does not already name. Until version 4, the class key leaves the executable out. Identity is never stored, so adding the executable later changes only which future returns match.
- **The ordinal: two at once.** Two live processes can share a class key: two `bash` shells with the same argv under one terminal, or a pool of identical workers. Each live process of a class holds an ordinal, assigned when it is first seen, in start-time order.
  - A newcomer revives the ghost of its class with the lowest ordinal.
  - With no ghost of its class, it takes the lowest ordinal that no live process or ghost of its class holds.
  - Ordinals never shift while their holders live: when ordinal 0 exits, ordinal 1 stays 1.
  - So a pool whose worker 2 dies and respawns gets worker 2 back in worker 2's place.
- **Successive instances are one object.** A newcomer whose identity matches a ghost revives it even when it is a different run doing different work: rustc invocations with identical argv and parent, for example. The tower, its slot and its place in routing are reused. Its contents (cards, regions, relations, terminals) are reconciled from the new instance as fast as each scan delivers them. The same process missing one scan and returning (#8) is the trivial case: same `ProcessId`, same object.
- **Hashing.** Each identity is reduced to a 64-bit hash with a key drawn at random when the viewer starts. The hash is used to look objects up and to fingerprint routing's inputs (decision 5). A lookup that hits compares the full identity, so a collision can never merge two objects. The hash is never sent, logged, written to a capture or shown.
  - **Why keyed.** Other users' processes control their argv, so an unkeyed hash invites crafted collisions that slow every lookup (SPEC §2's rule that what other users control is bounded). And a per-run key makes a hash that escapes, in a screenshot of a debug dump or a future log, useless against any other run.

### 2. Concealment

Identity uses only what the viewer is allowed to see, so the hash can never be an oracle for a concealed field.

- Under `--conceal` (ADR-400, ADR-401), the class key, the bus key and the card key use only fields the collector sends in clear to every viewer: name, argv, uid, parent, region role, mark and backing path, and the executable once sent. No address enters any identity, concealed or not.
- A field the viewer may not see never enters an identity, keyed or not. A keyed hash of a hidden field still tells the viewer whether two processes share it (the same working directory, the same environment), and equality is itself a disclosure. A future input must be one the viewer already receives in clear.
- The card identity is address-free, so it is the key #31 asks for. This record uses it to keep a revived tower's cards in their slots (decision 4). Whether live towers under `--conceal` also match slots by it is left to #31's fix, which it makes cheap: the viewer still cannot tell which maps are concealed.

### 3. The ghost lifecycle

- **When.** An object turns ghost the moment the viewer learns it is gone:
  - a process listed in a delta's exits, or absent from a resync snapshot;
  - a relation in a delta's ended relations, other than one ended because its ends are ghosts (it ghosts with them);
  - a terminal class that empties;
  - a card that unmaps;
  - a hull whose members are all ghosts.

  A process that turns ghost takes its buses, terminals, cards, hull share and label with it.
- **What a ghost keeps.** A ghost keeps its tower slot and placement, its card slots, its routes, its lanes and its inspector panel. It takes no updates, since none arrive. Its stack keeps the shape it had when last seen, so a tower flickering between ghost and solid moves only when real content changes.
- **The look: was here, never is here.** One style for every object type:
  - **Colour:** desaturated to a fifth of its chroma (mixed 80% toward its own luminance grey).
  - **Opacity:** see-through at 35%, through the alpha-blended material the broken card's join already uses.
  - **Shadow and edges:** casts no shadow; keeps its principal edges, at the same opacity.
  - **Patterns and marks:** kept, at the same opacity.
  - **Labels:** drawn in the same treatment at half their alpha, ranked after every live label.

  The style is used for nothing else. ADR-310's faint bus (its colour mixed a further 70% toward the floor's, still opaque) means "connects to something hidden", and the two compose: a ghost bus with one hidden end is drawn faint and ghosted, a bus with both ends hidden is hidden, and hiding wins over ghosting. At expiry a ghost fades to nothing over 0.6 s, the Rearrange glide's time, and is then removed as an exit is removed today.
- **Expiry, in scans.** A ghost expires after a number of collector scans, counted by the collector's sequence number, which advances once per scan, in the deltas and snapshots the viewer applies. It is never counted in rendered frames or wall time.
  - **Default:** 10 seconds, rounded up to whole scans of the collector's interval; ten scans at the default 1 s.
  - **Paused or stalled:** applies no deltas, so ghosts age only while the view advances.
  - **Related objects:** buses, terminals and cards, ghosted with a process that is then revived, live at least until the first relations scan that reads the revived process (its ends no longer "not yet read"). Their own clock may be shorter than one relations interval, and they must get one chance to return.
  - **Setting it:** `--ghost-seconds N` on the viewer sets the lifetime, and `0` restores today's behaviour (no ghosts). Once ADR-310 lands it is the control `layers.ghost-seconds`, beside a Layers row `layers.ghosts` that hides ghosts without changing their lifecycle, since hiding moves nothing.
- **Bounds.**
  - **Full group:** a newcomer whose own group has no free slot evicts that group's oldest ghost instead of spilling outside its block.
  - **Cap:** at most 1,024 ghost towers stand at once, and past that the oldest expire first.
  - **Rearrange** expires every ghost, so a fresh layout holds only what is live.
  - **New connection:** a connection's first snapshot carries no ghosts over, since a new connection may be another collector.
- **Selection and panels.**
  - **Selecting ghosts:** a ghost is drawn, so it can be picked and selected (ADR-310's rule).
  - **A selected process that ghosts stays selected.** Its panel heads with "exited N s ago" from the collector's capture times, shows its facts as last read with the live figures marked "as last read", and stops the focus request.
  - **The memory panel** stays on its slice with ADR-311's withheld reason "the process exited".
  - **The bus panel** lists a ghost bus marked "gone N s ago" and closes when nothing it lists remains.
  - **Expiry** clears a selection as an exit does today.
- **Churn heat (#84).** A ghosting counts as an exit and a revival as a start, so a process flickering in and out heats its floor as a churning one should. Expiry is not an event.

### 4. Revival, in priority order

When a delta or a resync snapshot reports a process whose identity matches a ghost, the link thread revives it in this order, ahead of every other change in that frame:

1. **Unghost.** The ghost is solid again, in its old placement slot, with its open panels, its pid and start time rebound to the new instance. The feed sends revivals first, inside the existing per-frame event budget (`EVENTS_PER_FRAME`), so a burst of newcomers never delays one. The process panel then shows the new instance's facts and heads with "revived: new instance, pid N (was M)" for the ghost life, or "missed one scan" when the `ProcessId` is the same. The focus request follows the new pid.
2. **Cards, in the same tick.** A revived process arrives whole, its map included, so its cards are reconciled at once:
   - **Matched by identity, not address.** Card slots are matched by card identity (decision 1). libc's card, the heap card and the stack keep their slots across instances although every address moved. The tower's held starts, or a merged tower's range starts, are then rebased to the new instance's addresses, and ADR-300's address rule holds from there.
   - **Out of order:** if the rebased starts are not in increasing address order, the tower is laid out afresh, as ADR-300 does when it no longer fits.
   - **Unmatched old cards** turn ghost in their slots and expire on their own clock.
   - **New cards** take free slots between their matched neighbours, as ADR-300 gives newcomers holes, without displacing a matched card, and grow in from nothing.
   - **Size changes:** every slot whose size changes eases to its new height and width over 0.6 s rather than snapping, and the slots above follow its eased top. The target sizes are the volume rule's under the tower's frozen fit (ADR-300), so easing is drawing only, and picking and anchors read the geometry as drawn (ADR-311).
3. **Buses and terminals, lazily.** These arrive only on a relations scan (SPEC §3.2). On that delta, each ghost bus or terminal whose identity reappears is revived and takes its new properties: count, candidate flag, ports. Those that do not reappear stay ghost and expire on their own clock, since a process need not open the same pipes or endpoints twice. Lazy means as the collector delivers, not spread over frames: each reconciliation is a lookup by identity per delivered object, within the frame that applies it.
4. **Routing, on its own clock.** The next routing pass picks the revival up (decision 5). Until then the revived process's routes stand as they were drawn.

### 5. Routing on its own clock

- **Off the frame.** The routing pass runs as a background task from a copy of its inputs, at most one in flight. When inputs change during a pass, one more pass runs after it on the latest inputs, and changes in between coalesce. A frame always draws the last finished routing, and the pass's meshes are uploaded when it lands. A route to an object that has gone stays, ghosted, until a pass catches up. Routing's cost becomes latency (how far routes trail the towers), not frame time. Terminals are still placed after each landed pass (ADR-303).
- **Keyed by identity.** The pass's inputs and outputs are keyed by identity, not `ProcessId`. A rebound pid changes neither, and picking and the dev socket map identities to current pids when they ask.
- **Skip unchanged inputs.** The pass hashes its inputs:
  - every endpoint by identity, with its spot, floor, half-width, top and category;
  - every relation by bus identity, with its kind and candidate flag;
  - the style (the trunk threshold, and the bundling and level switches once they exist).

  A trigger whose hash equals the last finished pass's runs nothing. A ghost's look is not an input: ghosting or unghosting re-meshes from the last pass, as ADR-310's faint buses do, without routing. Ghost buses keep their routes and stay in the input set, so a flicker leaves the hash unchanged and is never rerouted. Expiries fall on scan boundaries and leave the input set together, so they cost one pass per scan at most.
- **Coupled routes.** Bundling (#89) and flight levels (#76) tie each route to its neighbours, so a change to one relation can move others' lanes, bundles and levels. The skip is therefore all or nothing for the scene, and any input change reruns the whole pass, which those couplings need anyway. Because ghosts keep their place in the inputs, a process missed for one scan, or restarted within its ghost life, changes no hash and reshuffles no neighbour's lane, bundle or level.
- **Observable cost.** `RouteStats` gains `skipped` (triggers whose hash matched) and `pending` (whether a pass is in flight), reported by the dev socket's `state` beside `passes` and `ms`.

### 6. Layout

A ghost keeps its placement slot (ADR-300's hole, SPEC §5's lattice slot) until it expires. A revival therefore lands in place, and a newcomer of another identity cannot take a ghost's slot while it lasts, except by evicting its group's oldest ghost when the group is full (decision 3). Hulls keep a ghost member in their outline, so a flicker does not reshape them. Their label counts live members, and a hull whose members are all ghosts is drawn as a ghost.

### 7. The sampling limit

The collector's scan interval is the view's sampling rate. An object that lives and dies between two scans is never read, so it is never drawn, ghost or not. This is a property of the design, the same limit #84's churn heat states, and the panel and guide say so. Ghosting shows what was sampled for long enough to be seen. It does not reconstruct what fell between samples. Seeing shorter lives needs a faster sample or the transitions themselves (Alternatives).

### 8. Reversibility

Reversible. Identities, ghosts, ordinals and the routing hash live in the viewer's memory, and none is sent, stored or written to a capture. Ghosting turns off with `--ghost-seconds 0`. The executable path is one additive protocol field and a version bump, coordinated between collector and viewer, with nothing persisted. It would become expensive only if an identity were ever written into captures (SPEC §11), which this record forbids.

The concept sheet shows a process going live, ghost and revived, one of its pipes returning and one fading, the scans against the expiry, and the order of revival:

![ADR-313 concept sheet: a tower and its pipes live, then ghosted (desaturated and see-through), then revived solid in the same place with one pipe solid again and one still ghost and fading; a timeline of scans against the ghost life; the revival pipeline from unghost through cards, buses and terminals to routing](figures/ADR-313-ghosts.svg)

## Consequences

### Positive

- Short-lived and respawning processes stop blinking, and their routes, lanes, bundles and levels stop reshuffling, both for a real restart and for a torn read (#8).
- An unchanged scene costs no routing, and a churning one costs at most one pass per scan, off the frame. The view stops recomputing the world on every flicker.
- Routing cost moves from frame time to latency, so a large machine's pass no longer stalls a frame (#48).
- A revived tower keeps its card slots, so libraries, heap and stack sit where they did and only real changes in size move the stack, eased.
- The ghost discloses activity too fast to follow, marked as past. A selected process that exits stays readable for its ghost life.
- The address-free card identity is ready for #31.
- One rule covers every object type, and a later type gets an identity and the same lifecycle.

### Negative

- Continuity is visual, not semantic. A revived tower may be a different run doing different work, and only the panel's "new instance" line says so. The ordinal is a convention, not a fact about which worker is which.
- Ghosts hold slots, so during heavy churn, a large build for example, groups fill and newcomers evict ghosts or spill outside their blocks sooner. More ghost geometry is drawn and more translucent passes are blended.
- Translucent boxes need sorting. Overlapping ghosts of one tower can draw in the wrong order at some angles.
- Routes, terminals and cards trail the processes by up to a relations scan and a routing pass.
- The protocol goes to version 4, and a collector and viewer of different versions refuse each other, as today.
- Anything shorter than one scan stays invisible (decision 7).

### Neutral

- ADR-300 is amended in three places:
  - a hole draws its card as a ghost for the ghost life before it draws nothing;
  - a revived tower's slots match by card identity before address;
  - slot sizes ease.
- ADR-303 decision 6's 5 s linger at full strength becomes the ghost lifecycle: an emptied class, or the terminals of a process that exits, ghost instead.
- ADR-311 decision 12 is amended: a selected process that exits stays selected as a ghost until it expires, and its memory panel stays with its withheld reason.
- SPEC §3.3 (the executable field), §4 and §16 (routing off the frame), §5 (a ghost keeps its slot), §7, §9, §15 and the visual guide change once this is built.
- #84 is complementary. Heat counts ghostings and revivals, and nothing here depends on it.
- The demo should run a respawning worker, a pool with ordinals, and a process missed for one scan.

## Alternatives Considered

- **Identity in the collector.** The collector computes the hash and sends it. This would reach fields the viewer does not receive, but it would make the hash an oracle for them (equality leaks), and it adds collector work and wire bytes for what the viewer can compute. Rejected.
- **Unkeyed or stable hashes.** Comparable across runs, so they could be logged and diffed, but other users control argv, and a stable hash of argv is a dictionary target. Rejected, and identity is never persisted.
- **Revive only a true restart.** Match only where the new instance is provably the same work, by its executable's inode and argv plus its working directory or environment. This needs fields the viewer may not see, and the operator chose visual continuity: identical invocations phase as one object. Rejected.
- **Pick the most recently ghosted, rather than the lowest ordinal, among ghosts of one class.** It favours the process that just died, but it lets ordinals drift and makes a pool's places depend on exit order. Rejected for the deterministic rule.
- **Ghosts for processes only.** Simpler, but a revived tower would then have no routes, terminals or card slots to keep, and the operator asked for all object types. Rejected.
- **Expire by frames or wall time.** Frames tie the lifetime to the render rate, and wall time runs on while the view is paused or the link stalls. Rejected for scans.
- **Grace in the collector for #8 (keep an entry one tick before reporting it exited).** Fixes the torn read only, delays every real exit by a tick for every viewer, and does nothing for restarts. Ghosting covers it in the viewer. #8 can still be fixed in the collector if its blinking matters to other clients.
- **Per-route reuse.** Reroute only the routes whose own inputs changed. Bundling, lanes and flight levels couple routes, so a route's inputs are its neighbours' too, and per-route reuse needs a dependency model of the pass. Deferred. The trigger: on a live machine the whole-scene skip catches fewer than half of all triggers, while a full pass's latency exceeds one scan interval at that machine's scale.
- **Ghosts from captured exec and exit events.** A lazy reader that propagates objects seen only between scans, from an event stream. Deferred. The operator's reservation: "there could be a lazy reader if we actually do collect this information somehow and propagate ghosts but that sounds like it could be a mess". The trigger: an activity probe for exec and exit landing, an eBPF item of the kind ADR-305 (draft PR #62) leaves for later. It needs its own record.
- **A high-resolution focus that samples and backfills.** For an object being inspected, the collector samples at a much shorter interval and backfills what it saw between normal scans as short-lived ghosts, raising the sampling rate locally rather than everywhere. Deferred.
  - **Costs:** high effort; a per-scan cost that rises with the rate; the collector's bounded-by-design rules (SPEC §2) apply to every extra read; and the focus tier it would extend is not built (SPEC §3.2: `ClientFrame::Focus` exists, and the collector logs "focus tier not built yet").
  - **Sampling against events:** sampling sees state, so it can still miss what lives between its samples. Events see transitions and miss nothing they are subscribed to, but carry no state. The two are complementary.
  - **Scoping rule.** Any future record for a focus tier is held to this rule, from the operator: focus follows the convention of `strace -p` or `perf -p`. It is always scoped to what the operator is inspecting, one process or its family or subtree, and never the whole system. The scope is explicit and visible on screen, and it ends when the inspection ends or the operator turns it off. Per-event tracing needs ptrace, BPF or perf capabilities, so it falls under ADR-402's privilege differential.
  - **Trigger:** the focus tier landing. It needs its own record.
