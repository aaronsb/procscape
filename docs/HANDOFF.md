# procscape — handoff for a fresh session

Paste or point a new Claude session at this file (`read docs/HANDOFF.md`) to start.

## Continuation prompt

Continue work on **procscape** (`/home/aaron/Projects/viz/graph/procscape`), a native Linux process landscape in Rust: every process is a tower of memory cards on a lit, structured floor plan, with sockets and pipes routed as colored buses beneath the floor. It is a clean-room successor to an experimental browser variant of procinsh. Nothing runs yet beyond empty binaries. A git repository and an empty Cargo workspace exist; no tests yet.

**ORIGIN.** In the previous session (run from `../procinsh`), procinsh (an MIT-licensed, upstream browser-based process inspector by another author) was security-audited, then its 3D "space" view was reworked into the design described in `SPEC.md`: category colors, sub-cube and family-block layout, card-stack towers with stable memory slots, convex family hulls, routed buses with rounded corners, a two-tone faceted material borrowed from the user's own knowledge-graph project (`/home/aaron/Projects/ai/kg/knowledge-graph-system/web`, `src/explorers/ForceGraph/scene/facetedMaterial.ts`), fly mode, pause and pacing. Browser profiling showed the design works but a browser rebuilding everything per snapshot causes once-a-second GC hitches, and a localhost HTTP server exposing every process's memory and environment was judged too risky. Hence the rewrite.

**HARD RULES.**
1. **Do not copy code** from procinsh. Its branch `feat/space-structured-layout` (commits `56e32d6`, `afe5ae4`) in `../procinsh` is a reference for look and behaviour only. Ideas and numbers in `SPEC.md` are free to use; transcribing code is not.
2. **No network listener.** Collector and viewer talk over a Unix socket (`0600`, `SO_PEERCRED` check).
3. **Least privilege.** Only the small collector holds capabilities (`cap_sys_ptrace`, `cap_dac_read_search`; `cap_bpf` + `cap_perfmon` only when activity probes are on), granted per run via `setpriv`/ambient caps, not persistent `setcap`. The viewer is unprivileged. The previous session's procinsh binary had its file capabilities removed; keep it that way.
4. **Update in place.** Bevy ECS change detection; never rebuild the scene wholesale; no steady-state per-frame allocation. See SPEC §4 and §16.

**DECIDED (do not re-litigate).** Name `procscape` (free on crates.io). Stack: Rust for both processes; viewer on **Bevy** (PBR, shadows, wgpu/Vulkan) with **egui** via `bevy_egui`. Qt/C++ was considered and declined. Binary wire format (postcard/bincode, length-prefixed), never JSON.

**TASKS** — recreate these with the task list tool before starting; they are the working set (SPEC §17 milestones).

1. **[DONE] Set up the repository and workspace.** Cargo workspace (`crates/procscape-protocol`, `crates/procscape-collector`, `crates/procscape`), Bevy 0.20.0 + bevy_egui 0.43.1 pinned (MSRV 1.97.1), workspace lints forbid `unsafe` and warn on clippy pedantic, `make check` runs fmt, clippy `-D warnings` and tests.
**[DONE] Preview harness.** The viewer runs windowed or `--headless WxH` and renders a synthetic 1,040-tower field with grid floor, background, key light and shadows. The `dev` feature adds a user-only control socket (`ping`, `state`, `wait`, `screenshot`, `orbit`, `quit`) and `scripts/capture` does a one-shot headless capture. Use it to look at every visible change: capture, read the image, describe it.

2. **[DONE, PR #4] Collector skeleton (milestone 1).** Protocol crate (wire types, splices, framing, classifier, private sockets), landscape tier on a thread pool with raw-maps hashing, socket server with hello/snapshot/delta/resync, `--dump`. Deferred review findings are issues #5–#8. Not yet exercised: a privileged run (`setpriv` with ambient `cap_sys_ptrace`, `cap_dac_read_search`) at the reference scale.
3. **[DONE except fly camera, PR #9] Viewer skeleton (milestone 2).** The viewer mirrors the collector in a background thread and keeps one tower per process in stable grid slots, updated in place; the window title shows the link state; `--demo` keeps the synthetic field. Remaining: fly camera (SPEC §15).
4. **[DONE, PR feat/layout] Layout (milestone 3).** `procscape-layout` crate: the reference's tree rules plus slot-grid placement so survivors never move and newcomers join their own group; Rearrange (`R`, dev `rearrange`) glides towers; floor follows the layout. Known looks to revisit: a very wide `kthreadd` tree (packs under 6 parts never wrap), and stacked floors without slabs (milestone 4).
5. **[OPEN] Towers, categories and hulls (milestones 4–5).** Card stacks with stable slots, faceted two-tone material with hard speculars and shadows, category classification and legend, clustered convex hulls, labels (SPEC §6–8, §13–14).
6. **[OPEN] Connections and light pipes (milestones 6, 8).** Relations in the collector; routing beneath floors with lanes, rounded corners and bundling; floor tinting; eBPF activity driving light-pipe pulses (SPEC §9–10).
7. **[OPEN] Interaction and journal (milestones 7, 9).** Selection, details panel, search, pause; capture journal, replay deferred (SPEC §11, §15).

**DO NEXT.** Task 2. Alternatives: (a) spike Bevy rendering of ~100k instanced cards with the two-tone faceted material first, to retire the biggest rendering risk early; (b) design the protocol types and delta semantics on paper before writing the collector.

**DECISIONS taken this session.**
1. Tower size follows a volume rule (SPEC §7): memory becomes card volume, and width (×0.6–×3.0 of nominal) and height both vary as a best fit, with tower height capped at 16. A card too tall even at full width is drawn broken, two clean ends joined by a translucent section, like a chart's broken axis. No tower may dwarf a nominal one by height alone.
2. The journal is an explicit capture to a file, off by default (SPEC §11). Replay is deferred.
3. After reviewing procinsh's memory path (SPEC §3.1–3.3, §7, §15): one region classifier shared by collector and viewer; a card per mapped object, striped by role; a landscape tier reading `maps` for every process and a focus tier reading `smaps` only for the selected one; changed processes resend their whole map, detected by hashing the raw file; no periodic full snapshot; a details panel with role totals, a gap-compressed address strip and a grouped region table.

**HOSTING.** Private GitHub repo `aaronsb/procscape`; licensed `MIT OR Apache-2.0`.

**CONVENTIONS.** Branch per feature, PR, review, then a regular merge commit (no squash or rebase merges for now). Markdown prose one line per paragraph. Commit messages: conventional commits focused on why, no attribution trailers. Measure before optimizing: named timing spans plus a profiler, against the real-scale data above.

**KEY FILES.** `docs/SPEC.md` (the spec, 17 sections). Reference only: `../procinsh` branch `feat/space-structured-layout` (`web/src/space/*.ts`), and the kg faceted material named above.

## What the previous session taught

- **Sharp edge:** full-scene rebuilds per data update looked fine in Node timings but hitched in the browser through GC. The tell: frame gaps once a second while orbiting, matching heap drops, with no long-running function to blame. Design the update path for zero garbage from the start.
- **Corrected assumption:** the stutter was first blamed on rendering or on procinsh inspecting itself; measurement showed rendering held ~90 FPS and the server ran in its own process. It was allocation churn in the client.
- **Corrected assumption:** an origin check on the localhost server felt like protection, but any local program could still read every process's environment with `curl`. A Unix socket with a peer-credential check is the real boundary.
- **Reusable technique:** a 15-second in-page probe (PerformanceObserver for long tasks and User Timing spans, plus a rAF frame-gap and heap-drop sampler) pinpointed the hitch source. Rebuild the equivalent for Bevy (frame-time histogram, per-system timings) early.
