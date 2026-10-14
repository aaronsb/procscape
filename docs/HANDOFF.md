# procscape — handoff for a fresh session

Paste or point a new Claude session at this file (`read docs/HANDOFF.md`) to start.

## Continuation prompt

Continue work on **procscape** (`/home/aaron/Projects/viz/graph/procscape`), a native Linux process landscape in Rust. A small capability-holding collector streams `/proc` state over a user-private Unix socket to an unprivileged Bevy viewer. The viewer draws every process as a tower of memory cards on a floor plan laid out by process tree, with family hulls, labels and a legend. Read `docs/SPEC.md` (17 sections) first.

**BUILD.** `make check` runs fmt, clippy pedantic `-D warnings` on both feature sets, and 114 tests; it is green on `main`. Private GitHub repo `aaronsb/procscape`, licensed `MIT OR Apache-2.0`. Run `make hooks` once per clone; the pre-commit hook runs `make lint`. Run live with `cargo run -p procscape-collector`, then `make preview`. `procscape --demo` shows a synthetic 1,040-process machine without a collector. Headless frames come from `scripts/capture [--demo] OUT.png [dev request]`. `scripts/scenario-fly OUT_DIR` checks fly mode.

**HARD RULES.**
1. **Do not copy code** from procinsh. `../procinsh` branch `feat/space-structured-layout` is a reference for look and numbers only.
2. **No network listener.** Sockets go through `procscape_protocol::local_socket` (0700 dir, 0600 socket, flock, peer uid at both ends).
3. **Least privilege.** Only the collector holds capabilities, granted per run with `setpriv` ambient caps; the viewer is unprivileged.
4. **Update in place** (SPEC §4). The one allocation exception is egui's own per-frame work (legend, labels, future panels).

**LANDED** (all merged to `main`, green):
- Earlier sessions: spec, protocol, collector, live viewer, layout (#1–#15).
- **#16** memory-card towers. One card per mapped object, striped by role, sized by the per-card volume rule. Boxes are instanced through one mesh and the `MeshTag` color. A two-tone faceted WESL material. Slabs under stacked floors.
- **#18** family hulls (clustered prisms) and the egui legend.
- **#20** labels: process names and `family ×N`, fade, overlap and repeat rules.
- **#21** the flaky tests (#17, #19). The collector keeps the last map on a torn read, and malformed lines are reported by number, with no addresses.
- **#24** the setuid race (#22): uids are re-read after `maps`, and a known process that becomes foreign is rebased in place.
- **#25** fly camera, which finishes milestone 2: F, WASD/EQ, Shift; Esc lands on the floor point in view.

**STATE — IN FLIGHT.** Nothing parked; `main` is clean.

**INVARIANTS / GOTCHAS.**
- **Same-frame entities:** an entity spawned through `Commands` earlier in a batch isn't queryable yet. Write to it with ordered `insert`s; see `towers.rs` `restyle`/`move_root`.
- **Rebuild systems:** hull and slab rebuilds run in Update `.after(FeedApplied)`, so new entities are visible in the frame they appear. PostUpdate is too late, after visibility has run.
- **`MeshTag`:** it carries the sRGB color in bits 0–23 and the edge flags in bits 24–25. The WESL shader converts the color to linear.
- **Torn reads:** a torn maps read is normal. Three in a row report a fixed reason, never an address.
- **Unprivileged runs:** other users' maps are unreadable and draw as small blocks.
- **Stacked PRs:** retarget dependents to `main` before merging with `--delete-branch`.
- **Shell:** zsh doesn't word-split unquoted vars. Write scratch scripts in bash, and never chain `cmd | tail; git commit`.
- **`/tmp` space:** `/tmp` is a 61 GB tmpfs shared with other sessions. An agent-ways session's cargo `target/` once filled it, and every Bash call failed with ENOSPC. Don't delete other sessions' scratchpads; ask the operator.

**TASKS** — recreate these with the task list tool before starting; they are the working set.
1. **[OPEN, security] [gh#26] Make hidden maps irreversible (needs an ADR, changes SPEC §2).** `rebase` subtracts the first region's start. `[vsyscall]` sits at the fixed address `0xffffffffff600000`, so a client recovers the base and every absolute address (proven by a review probe). Non-PIE first mappings and kept inter-group gaps leak the same way. Proposed fix: drop or move fixed kernel regions, and rebase each randomization group separately, splitting at gaps over about 1 GiB and replacing each with one fixed synthetic gap. Write the decision record first, then update SPEC §2, then fix `maps.rs`, then a security review.
2. **[OPEN, security] [gh#27] Treat setgid, capability and non-dumpable processes as foreign.** "Foreign" checks real and effective uid only (`state.rs` `hide`, `procfs.rs` `parse_uids`). Fix: also compare the owner of `/proc/PID` (one `statx`; `task_dump_owner` reports root for non-dumpable tasks). Optionally parse all four Uid fields and Gid. Add a synthetic absorb test, then a security review.
3. **[IN PROGRESS] #5 Finish milestones 4–5.**
   - (a) **Stable card slots** (SPEC §7). A card keeps its slot while its first region's start survives. An unmapped card leaves a hole until Rearrange. A new card takes the nearest empty slot, else that tower is laid out afresh. Today `cards::stack` relays out on every map change. Keep the previous stack per process in the link mirror, keyed by `Card.start`.
   - (b) **Family brightness ramp** (SPEC §8): ±1/6 by PID order. Needs the family order in `TowerSpec`; the link has `Mirror.families`.
   - (c) **Expanded selected tower.** Blocked by task 4.
4. **[OPEN] #7 Interaction and capture journal (milestones 7, 9).**
   - Picking in tower-local coordinates (`Tower` has id, at, category, width, height).
   - Selection and the focus tier; `server.rs` ignores `ClientFrame::Focus` today.
   - egui details panel with the memory section; search; pause.
   - Capture journal to a 0600 file.
   - From the #25 review: gate fly keys on egui keyboard focus once search exists, coordinate Esc with deselect, and consider splitting `camera.rs`. A pointer-taking panel needs `run_if(not(egui_wants_any_pointer_input))` on `orbit_input`.
5. **[OPEN, needs the operator] #11 Privileged collector run at reference scale.** `setpriv` ambient `cap_sys_ptrace` + `cap_dac_read_search`, preserving `XDG_RUNTIME_DIR`. Then: confirm maps are read and other users' addresses hidden (after tasks 1 and 2); measure `--dump` at about 1,070 processes and 395k regions; check issue #10; watch viewer fps.
6. **[OPEN] #6 Connections and light pipes (milestones 6, 8).** Relations in the collector; buses beneath floors with lanes, rounded corners and bundling; floor tinting; eBPF activity (SPEC §9–10).
7. **[OPEN] [gh#23] Validate a maps file before interning its paths.** Low: a torn read sends orphan paths, bounded by the read cap and by compaction.
8. **[OPEN] Issues #6, #7, #8, #10, #14** (labelled `tasklist`): collector performance and hardening, and title allocation. Each has a reopen condition.

**DO NEXT.** Task 1 (#26): draft the decision record for irreversible hiding, then implement it, as it defeats SPEC §2 today. Alternatives:
- (a) Task 2 (#27), a small statx-based fix that can land first.
- (b) Task 3a, stable card slots.
- (c) Task 5, if the operator is present with sudo.

**DECISIONS** (numbered, for the operator):
1. #26: drop `[vsyscall]` and other fixed kernel regions from hidden maps, or keep them at a synthetic position? And what gap threshold should split randomization groups (proposed 1 GiB)?
2. Packs of fewer than 6 never wrap (reference rule), and the kthreadd tree is very wide. Keep that, or wrap when a row exceeds a width target?

**CONVENTIONS.**
- Branch per change → PR → `code-reviewer` subagent review. Collector changes also get a security review.
- The reviewer reads via `git diff` and builds in a `git archive` export, so the main checkout stays free.
- Fix every finding, and run a positive control per fix: plant the defect, see red, restore, see green.
- Regular merge, delete the branch.
- Conventional commits explaining why, with no attribution. Markdown one line per paragraph.
- Visual changes are verified from headless captures, read as images (dev socket: `ping`, `state`, `wait`, `screenshot`, `orbit`, `look <pid>`, `fly`, `rearrange`, `quit`).
- Flakes are measured by looping the test binary and reporting N/runs.

**KEY FILES.**
- Docs: `docs/SPEC.md`.
- Viewer, `crates/procscape/src/`:
  - data: `cards.rs`, `link.rs`, `demo.rs`;
  - rendering: `towers.rs`, `tower_parts.rs`, `faceted.rs` + `faceted.wesl`, `slabs.rs`;
  - overlays: `hulls.rs`, `labels.rs`, `legend.rs`;
  - control: `camera.rs`, `dev.rs`.
- Collector: `crates/procscape-collector/src/{procfs,maps,state,server}.rs`.
- Layout: `crates/procscape-layout/src/{lib,pack,placement}.rs` (`families()`, `Placement::upper_floors()`).
- Protocol: `crates/procscape-protocol/src/{lib,regions,classify,local_socket}.rs`.
- Scripts: `scripts/capture`, `scripts/scenario-fly`, `scripts/probe-proc.py`.

## What the second session taught

- **Sharp edge:** Bevy `Commands` spawns aren't visible to queries until the next sync point. Updating a tower spawned earlier in the same batch silently did nothing. The tell is `get_mut` returning `Err` on an entity you just created. Fix it with ordered inserts.
- **Sharp edge:** a rebuild in PostUpdate, after visibility, leaves new entities hidden for a frame (a blink). Rebuild in Update, ordered after the feed.
- **Sharp edge:** baking a fading alpha into egui galleys defeats egui's layout cache every frame. Lay out with `PLACEHOLDER` and color at paint time.
- **Corrected assumption:** rebasing to the first region was believed to hide another user's layout. It doesn't: `[vsyscall]` is at a fixed address (#26).
- **Corrected assumption:** a torn maps read was treated as an unreadable map. It is ordinary and says nothing about the map, and its error text leaked an address.
- **Corrected assumption:** "foreign" by real and effective uid misses setgid, capability and non-dumpable processes (#27).
- **Reusable tools:**
  - `look <pid>` and `fly` dev requests, `scripts/scenario-fly`.
  - The plant-and-restore control pattern (a tiny `plant.py` that does an exact string replace).
  - Flake measurement by looping the test binary.
