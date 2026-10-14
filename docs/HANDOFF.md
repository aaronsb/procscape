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

**STATUS (end of session 1).** Milestones 1 and 3 are merged; milestone 2 lacks only the fly camera. `cargo run -p procscape-collector` then `make preview` shows the live system laid out by process tree; `procscape --demo` shows a synthetic 1,040-process machine; `scripts/capture [--demo] out.png [dev request]` captures headless frames. `make check` is green (67 tests). `make hooks` enables a pre-commit hook that runs `make lint`.

**TASKS** — the working set; recreate them with the task list tool.

1. **[IN PROGRESS] Towers from memory cards, floor slabs, categories and hulls (milestones 4–5).** SPEC §7, §8, §13, §14. Towers are single solids today (`crates/procscape/src/towers.rs`; size from `link.rs` `Mirror::spec`, volume rule at process level). Build one card per mapped object (consecutive regions with the same dev+inode) striped by role, the per-card volume rule, broken cards, stable card slots, instanced draws, two-tone faceted material; slabs under stacked floors; legend, family hulls, labels. Category rules are a first cut in `category.rs`.
2. **[OPEN] Fly camera (finishes milestone 2).** SPEC §15; `camera.rs`; add a dev request to drive it.
3. **[OPEN] Connections and light pipes (milestones 6, 8).** Relations in the collector; buses beneath floors; eBPF activity.
4. **[OPEN] Interaction and capture journal (milestones 7, 9).** Picking, focus tier (collector already accepts `Focus`), egui details panel with the memory section, search, pause; capture journal.
5. **[OPEN, needs the operator] Privileged collector run** at reference scale with ambient `cap_sys_ptrace`, `cap_dac_read_search` via `setpriv`; never exercised.
6. **[OPEN] Issues #6, #7, #8, #10, #14** (collector performance and hardening, title allocation), each with a reopen condition.

**DECISIONS taken.**
1. Tower size follows a volume rule (SPEC §7): memory becomes card volume, and width (×0.6–×3.0 of nominal) and height both vary as a best fit, with tower height capped at 16. A card too tall even at full width is drawn broken, two clean ends joined by a translucent section, like a chart's broken axis. No tower may dwarf a nominal one by height alone.
2. The journal is an explicit capture to a file, off by default (SPEC §11). Replay is deferred.
4. Other users' map addresses are rebased by default; `--raw-addresses` opts in to absolute ones (SPEC §2).
5. Layout: survivors never move between full layouts; Rearrange is always the operator's action and glides; the title counts towers outside their block (SPEC §5).
3. After reviewing procinsh's memory path (SPEC §3.1–3.3, §7, §15): one region classifier shared by collector and viewer; a card per mapped object, striped by role; a landscape tier reading `maps` for every process and a focus tier reading `smaps` only for the selected one; changed processes resend their whole map, detected by hashing the raw file; no periodic full snapshot; a details panel with role totals, a gap-compressed address strip and a grouped region table.

**HOSTING.** Private GitHub repo `aaronsb/procscape`; licensed `MIT OR Apache-2.0`.

**CONVENTIONS.** Branch per feature, PR, review, then a regular merge commit (no squash or rebase merges for now). Markdown prose one line per paragraph. Commit messages: conventional commits focused on why, no attribution trailers. Measure before optimizing: named timing spans plus a profiler, against the real-scale data above.

**KEY FILES.** `docs/SPEC.md` (the spec, 17 sections). Reference only: `../procinsh` branch `feat/space-structured-layout` (`web/src/space/*.ts`), and the kg faceted material named above.

## What the previous session taught

- **Sharp edge:** full-scene rebuilds per data update looked fine in Node timings but hitched in the browser through GC. The tell: frame gaps once a second while orbiting, matching heap drops, with no long-running function to blame. Design the update path for zero garbage from the start.
- **Corrected assumption:** the stutter was first blamed on rendering or on procinsh inspecting itself; measurement showed rendering held ~90 FPS and the server ran in its own process. It was allocation churn in the client.
- **Corrected assumption:** an origin check on the localhost server felt like protection, but any local program could still read every process's environment with `curl`. A Unix socket with a peer-credential check is the real boundary.
- **Reusable technique:** a 15-second in-page probe (PerformanceObserver for long tasks and User Timing spans, plus a rAF frame-gap and heap-drop sampler) pinpointed the hitch source. Rebuild the equivalent for Bevy (frame-time histogram, per-system timings) early.
