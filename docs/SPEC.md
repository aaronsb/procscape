# procscape — specification

procscape is a native Linux process landscape: every running process is a tower on a lit, structured floor plan, its memory map stacked inside it as cards, its sockets and pipes routed as colored buses beneath the floor. It is a clean-room successor to an experimental browser variant of procinsh. That variant proved the visual and layout ideas below; procscape keeps the ideas and none of the code.

Reference implementation (for behaviour and look only — **do not copy code**): `../procinsh`, branch `feat/space-structured-layout`, commits `56e32d6` (layout, color, routing, hulls, solid towers) and `afe5ae4` (pacing, pause, persistent layers). procinsh is MIT-licensed by its original author; reading it for ideas is fine, transcribing it is not.

---

## 1. Goals and non-goals

**Goals**

- Read the whole system at a glance (what kinds of processes exist, how they are grouped, who talks to whom) and read one process up close (its memory map, its connections, its family).
- Stay smooth while the data changes every second: 60+ FPS with ~1,000 processes, ~400,000 memory regions and ~7,000 connections, with no periodic hitches.
- Hold as little privilege as possible, for as short a time as possible, with no network exposure.

**Non-goals (for now)**

- Remote viewing over a network. The viewer runs on the machine it inspects.
- Platforms other than Linux x86-64.
- Writing to, signaling, or otherwise changing inspected processes. procscape is read-only.

## 2. Architecture

Two processes:

| Process | Privilege | Job |
|---|---|---|
| `procscape-collector` | Linux capabilities only, no root | Read `/proc`, resolve socket peers, run eBPF probes, stream snapshots and deltas |
| `procscape` (viewer) | Unprivileged | Layout, scene graph, rendering, UI |

- **Transport:** a Unix domain socket in `$XDG_RUNTIME_DIR/procscape/collector.sock`, directory mode `0700`, socket mode `0600`. The collector verifies the peer with `SO_PEERCRED` and accepts only the user that started it. No TCP listener exists.
- **Wire format:** a versioned binary encoding (e.g. `postcard` or `bincode` over length-prefixed frames). Never JSON: the reference variant spent 42 MB on its first snapshot and ~1 MB/s on deltas.
- **Privilege:** the collector needs `cap_sys_ptrace` and `cap_dac_read_search` for memory maps, environment and file descriptors; `cap_bpf` and `cap_perfmon` only for live activity (file I/O, IPC, signals, scheduling). Activity probes are optional and off unless requested. Recommended launch grants capabilities for one run (`setpriv`/ambient capabilities) instead of persistent file capabilities. The collector should stay small enough to audit by eye.
- **Language:** Rust for both. The viewer uses **Bevy** (ECS, PBR, shadows, wgpu on Vulkan) with **egui** (`bevy_egui`) for panels.

## 3. Data model

Process identity is `(pid, start_time_ticks)`; PID reuse is a new identity.

- **Process:** identity, parent identity, name (`comm`), command line, uid/euid with user names, RSS, thread count, state.
- **Memory map:** regions with start, end, permissions (r/w/x), offset, path or pseudo-path (`[heap]`, `[stack]`, …). Sorted by start address.
- **Descriptors and relations:** sockets, pipes, unix sockets, eventfds, files. A relation joins an endpoint (process, fd, resource) to a peer endpoint when the peer is known; flags for *shared* (same resource held by several processes) and *candidate* (peer inferred, not confirmed).
- **Network endpoints:** remote address, port, protocol, optional resolved host name.
- **Activity (optional, eBPF):** file reads/writes with bytes, IPC traffic between endpoints, signals sent, per-CPU scheduling. Activity drives particles and glows; it never changes layout.

**Streaming:** one full snapshot on connect, then deltas carrying only changed processes (with memory-map upserts/removals keyed by start address) and changed relations. In a measured second on a desktop: ~5 processes' maps change and several hundred relation records are re-sent, most unchanged in content. The protocol should send only real changes.

## 4. Scene graph and update model

Lesson from the reference: rebuilding everything per snapshot cost 150–250 ms and filled the heap with short-lived objects, causing a hitch every second. procscape must **update in place**.

- One ECS entity per process tower, memory card (or instanced card range), bus section, family hull, family line section, network marker and file tile.
- Data deltas map to component changes; Bevy change detection decides what is re-uploaded. A delta touching 5 processes touches 5 towers.
- Instanced draws for cards, bus sections and lids, with buffers reused and grown (×1.5) rather than reallocated.
- No per-frame allocation in steady state (glows, labels, particles reuse buffers).
- **Pacing:** apply deltas at most once per frame budget; coalesce bursts so only the newest state is applied.
- **Pause:** stop applying data; keep merging in the background; resume jumps to the latest state.

## 5. Layout

Coordinates: z is up. Units are arbitrary; the numbers below are the tuned values.

**Tower footprint:** nominal 2.2 × 2.2, height 8 (plus lid); section 7's volume rule varies both per card.

**Spacing:** neighbor pitch 9.6 (x) by 13 (y); gap between sibling blocks 6; gap between root trees 18; gap inside stacked blocks 18; gap between category sub-cubes 18. Doubled spacing was confirmed as more legible.

**Tree layout:** each process sits above-front of its children's block; children start one row (y pitch) behind the parent. Root trees wrap into staggered rows; `kthreadd` is placed first.

- **Leaf blocks:** a parent's childless children form one block that wraps into rows aiming for a square-ish footprint (row width target ≈ 1.4 × √area, at least 40).
- **Branch rows:** children that have their own children sit side by side; when a parent has 6 or more such branches they wrap into rows centered under the parent. The busiest socket hub is balanced toward the middle.
- **Category sub-cubes:** a leaf group of 24 or more splits by category (section 6), one sub-cube per category, ordered by the category list.
- **Family blocks:** within a category, childless siblings sharing a family name (3 or more) get their own contiguous block; the rest pool together.
- **Stacking toward a cube:** a block of 24+ leaves stacks onto floors (floor height 18 = tower 8 + gap 10). Floor count = ⌊∛(n · cell / floor²)⌋ where cell is the stacked pitch area; floors are filled evenly.
- **Stable placement:** between rearranges, surviving processes keep their positions; newcomers take the nearest free slot on their floor near their parent. A **Rearrange** action recomputes everything.

## 6. Categories and color

Each process gets a category from its name by ordered pattern rules (first match wins). Category colors drive tower tint, lids, labels, hulls, family lines and buses.

| Category | Color | Examples (kernel / user space) |
|---|---|---|
| graphics | `#ff5fa8` | ttm, sdma, gfx, vcn, crtc, amdgpu / kwin, Xwayland, plasmashell, sddm |
| storage | `#f5b84a` | kblockd, btrfs-*, scsi_eh, nvme, writeback / udisksd, baloo, fuse, postgres |
| memory | `#a98bff` | mm_percpu_wq, kswapd, kcompactd, khugepaged, ksmd, zswap |
| network | `#4fa8ff` | netns, ipv6_addrconf, iwlwifi, cfg80211 / NetworkManager, sshd, avahi |
| devices | `#ff8f4d` | irq/*, acpi, AMD-Vi, hci, tpm / udevd, upowerd, bluetoothd, upsd |
| security | `#ff7a7a` | kauditd / gpg-agent, kwalletd, ksecretd, polkit, ssh-agent |
| message bus | `#3fd9b0` | dbus*, at-spi, xdg-*-portal, dconf |
| media | `#d6e65a` | pipewire, wireplumber, spotify |
| kernel core | `#93a4b8` | kworker, migration, ksoftirqd, cpuhp, rcu*, idle_inject |
| services | `#d8dee6` | systemd*, containerd, dockerd, cron, agetty |
| shell & dev | `#7ee07e` | zsh, bash, tmux, node, npm, python, make |
| apps | `#8be9fd` | chrome, firefox, steam, Discord, slack, dolphin |
| other | `#bef6e8` | anything unmatched |

On the reference machine these rules classified 1,080 of 1,085 processes.

**Family name:** the name with per-instance suffixes removed: text after the first `/` (`migration/12` → `migration`), a trailing `_N`/`-N`, or digits after a letter (`kswapd0` → `kswapd`). A dotted version (`python3.10`) is kept.

A legend lists the categories with their swatches.

## 7. Towers: stacks of memory cards

The look is an old mainframe's racks of memory cards, stacked and stylized, never skeuomorphic.

- Each memory region is one solid card; cards stack in address order from the floor, separated by a thin gap (0.12). Card size follows the volume rule below.
- Card color: the memory-type color (stack `#ab8add`, heap `#6cda92`, executable `#5ddad4`, writable `#347d91`, read-only `#244b5e`) blended 50/50 toward the tower's category color.
- **Stable slots:** a region that survives a delta (same start address) keeps its slot even if its size changed; an unmapped region leaves a gap; a new region fills the free gap nearest its address neighbor (minimum height 0.06); only when nothing fits is that tower laid out afresh. Activity at an address therefore lights the same spot every time.
- Towers with very many regions show a strided subset unless selected (cap ~64 cards).
- Kernel threads have no map: one solid card in their category color.
- A category-colored lid, slightly overhanging (+0.3), height 0.35.

**Volume rule.** Memory reads as card volume, so a large process grows fatter as well as taller and never stands a hundred times higher than a nominal one. Width and height both carry volume; the shape is a best fit within the bounds below, with neither dimension privileged. Starting values, all tunable:

- **Card volume:** `v = (size / ref)^γ`, with γ ≈ ⅓ compressing the ~10⁵× spread of region sizes into a range the scene can draw. `ref` is calibrated at each Rearrange so the median tower stands at the nominal height 8, then held fixed until the next Rearrange so sizes stay comparable over time.
- **Even growth by default:** a card grows evenly in all three directions, width multiplier `m = v^⅓` over the nominal 2.2 footprint and height `h = h₀ · v / m²` (minimum 0.06).
- **Width bounds:** `m` stays within 0.6–3.0. 0.6 (1.3 wide) keeps the thinnest card visible; 3.0 (6.6 wide) leaves clear space inside the 9.6 x-pitch. Where a width bound binds, height takes up the difference.
- **Broken cards:** a card still taller than 4 at its widest is drawn the way charts draw a broken axis: two clean solid ends joined by a short translucent section, together 4 tall. The translucent join, tinted in the card's color, marks the elided middle without a literal tear; the card's true size shows on hover and in the details panel. The other cards in the tower keep their true proportions.
- **Tower cap:** a tower's total height is capped at 16 so the tower and lid fit inside the 18 floor pitch of stacked blocks. A tower over the cap first widens its cards within the width bound, then breaks its largest cards; only if it is still over does it scale card heights down uniformly, and its lid then marks it as clipped.
- **Strided towers:** when a tower shows a strided subset, each shown card carries the summed volume of the regions it stands for.
- **Size source:** region size comes from `maps` (virtual size), which is free to read. Huge reservations (multi-TB address-space reservations by some runtimes) are what γ and the clamps must absorb. Per-region resident size needs `smaps`, which is far costlier at ~395k regions; adopt it only if measurement shows the collector can afford it.

## 8. Family hulls

- Childless siblings with the same family name and category, 3 or more, form a family.
- Each family is split into spatial clusters by linking members within one grid step (|dx| ≤ 30, |dy| ≤ 34, |dz| ≤ one floor). A stray member never stretches a hull; clusters of 3+ get one.
- The hull is the convex hull of the members' tower corners padded by 2 — slanted faces where rows are ragged. Translucent fill (~5%) and edges (~40%) in the category color.
- One label per hull: `family ×N`. Members show their own labels only when the camera is close (< 45) or they are selected.
- Members are ordered by PID and step through a narrow brightness ramp (±1/6 around the base) so identical towers read as a sequence.

## 9. Connections: buses beneath the floor

- Each peer connection leaves its tower face sideways into the nearest gap corner (offset half a pitch in x and y), drops to a bus band beneath the lower endpoint's floor (6 to ~9.3 below it, above any roofs on the floor below), runs along x then y through the gaps, and rises into the far corner.
- **Lanes:** each category gets its own height in the band (step 0.3) and a sideways shift (0.3) so adjacent bundles sit side by side.
- **Bundling:** runs sharing a lane merge into one bus section whose thickness grows with traffic (≈ 0.06 + 0.025·√n, capped at 0.3); color is the dominant category.
- **Rounded corners:** every bend is a short arc (radius ≤ 1.5, three segments) so a line leaving a bus visibly peels off; coincident corner pieces of bundled lines merge.
- **Orientation:** a route is computed from the endpoint on the +x face so a reversed relation follows the same path backwards.
- Routes are cached per relation and recomputed only when an endpoint moves.
- Connections without a peer get a short stub; shared and candidate relations draw thin and muted.
- **New:** the bus band sits on visible floor surfaces; bundles tint the floor beneath them in their category color.

## 10. Light pipes

Buses are the place to see data move. With activity probes on, each connection lights up as it carries traffic.

- A bus glows from within (emissive) in its category color when its members carry IPC traffic. Brightness follows throughput on a log scale and decays over about a second when traffic stops; idle pipes sit at their dim base color.
- Pulses travel along the route in the direction of the transfer, from the writing endpoint to the reading one: short bright segments moving at a steady speed, spaced by message rate.
- A bundled bus shows the sum of its members' traffic; selecting one connection isolates its pulses and dims the rest.
- Floor tinting under a bus brightens with the same signal, so busy corridors read from far away.
- A bloom pass gives glowing pipes a soft halo without washing out the solids.
- Network markers and file tiles use the same treatment for socket and file I/O.

## 11. Capture journal

The stream can be captured to a file so a moment can be kept and examined later. Capture is off by default.

- **Capture:** the user starts and stops a capture explicitly. While it runs, the viewer appends every received frame (full snapshots, deltas and activity) with its timestamp to the capture file. Frames are the wire format, so a later replayer can feed a capture through the same code path as a live socket.
- **Self-contained:** a capture begins with a full snapshot, so the file stands on its own. The collector supports a request for a fresh full snapshot for this purpose.
- **Visible state:** the UI shows clearly when a capture is running and how large it has grown.
- **Privacy:** captures contain command lines, environment-derived data and memory maps. They are written by the unprivileged viewer only, with mode `0600`, under the user's data directory, and never by the collector.
- **Replay is deferred.** Timeline playback, scrubbing, speed control and keyframe seeking are out of scope until captures exist and are in use; the format above keeps that path open.

## 12. Family lines

Parent→child lines run on the child's floor with right-angle bends (via the midpoint row), merged where they overlap; a child on a higher floor is reached by a riser from the parent's roof. They take the child's category color at 40% strength; selecting a process brightens its ancestors and descendants to full strength.

## 13. Visual style

From the knowledge-graph explorer this project borrows its look, re-implemented here:

- **Two-tone faceted solids:** opaque, lit, with the principal edges (dihedral angle above ~25°) darkened to 45% of the face color, about 1.5 px wide at any zoom. Face diagonals of a box never show.
- **Lighting:** ambient fill plus a key light that follows the camera, so faces toward the viewer are lit and far sides shade off.
- **New in procscape:** hard specular highlights on flat faces (PBR with low roughness on lids and cards), real shadows from the key light onto floors and neighbors, a subtle dark skybox in the current palette (background `#03090e`), a grid floor, and floor surfaces per floor level.
- Antialiasing (MSAA) on; render scale adapts downward only if FPS falls.

## 14. Labels

- Process labels sit above the lid in the category color.
- Unselected labels fade between 90 and 140 units from the camera.
- The same text is drawn at most once per 120 px of screen.
- Labels never overlap; nearer and selected labels win.

## 15. Interaction

- **Orbit** (drag), **pan** (right drag), **zoom** (scroll), **Fit all**.
- **Fly mode** (F): pointer-lock mouse-look; W/S along the view, A/D strafe, E/Q up/down, Shift ×4; speed scales with world size; Esc returns to orbit with the target placed ahead of the camera.
- **Select** a tower, bus, hull member, file tile or network marker; a details panel shows the process (PID, users, command line) and the memory card under the cursor.
- **Search** by PID or name filters what is drawn.
- **Pause (P)** and **Rearrange**.

## 16. Performance budget

Measured scale on the reference desktop: 1,068 processes, 395,116 memory regions, 6,816 relations. Targets on that machine:

- Steady 60+ FPS while orbiting, with no frame over 33 ms caused by data updates.
- Applying a typical delta: under 8 ms of main-thread time, spread across frames if needed.
- No steady-state heap churn; memory stable over an hour.

Lessons carried over: never rebuild the scene wholesale; reuse per-process derived data when the input is unchanged (memory-card layout was 200 ms → 20 ms with this alone); cache routes; measure with named spans before optimizing.

## 17. Milestones

1. **Collector skeleton:** read processes and memory maps; Unix socket with peer check; full snapshot + deltas; a CLI dump for testing.
2. **Viewer skeleton:** Bevy app, camera (orbit + fly), grid floor, skybox, towers as single solids from the snapshot.
3. **Layout:** tree layout, leaf/branch wrapping, sub-cubes, family blocks, stacking, stable placement, Rearrange.
4. **Towers:** memory cards with stable slots, tint, lids, two-tone faceted material, speculars, shadows.
5. **Categories and hulls:** classification, legend, family clusters, convex hulls, labels.
6. **Connections:** relations in the collector; routing, lanes, rounded corners, bundling; floor tinting.
7. **Interaction:** selection, details panel, search, pause.
8. **Activity:** eBPF probes in the collector; light pipes, pulses and glows.
9. **Capture journal:** start/stop capture to a file, beginning with a full snapshot. Replay comes later.
