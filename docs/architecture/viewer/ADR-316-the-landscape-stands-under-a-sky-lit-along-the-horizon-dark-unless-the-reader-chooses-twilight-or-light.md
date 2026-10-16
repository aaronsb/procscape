---
contract: adr/v1
kind: decision
verb: add
capability: rendering
amends:
  - ADR-304#decision
basis:
  - operator: aaronsb
    level: guided
    said: "Although if I'm being honest, it would be slightly amusing to make that 'dark mode' and then 'light mode' is literally just an opressively bright arizona blue sky skybox"
    via: written session message in an earlier session, relayed verbatim by the coordinating session on 2026-10-15; its date was not recorded
  - operator: aaronsb
    level: guided
    said: "dark mode and light mode is like a religious preference - you have to just respect it and not impose. I suppose twilight could be the blend - sunset"
    via: written session message in an earlier session, relayed verbatim by the coordinating session on 2026-10-15; its date was not recorded
  - evidence: "Reading of the viewer on main at dc374a4: the scene clears to BACKGROUND, #03090e (scene.rs ClearColor, palette.rs), and nothing else stands behind the landscape; the camera is a default Camera3d, with no HDR or tonemapping set (camera.rs), whose perspective is Bevy 0.20's infinite reversed-z projection, its far plane of 1000 used only for culling; picking tests each kind's own boxes and line segments (select/pick.rs), never a mesh; the horizon is drawn as the floor's outline in GRID, #1c3c4c, at HeldHorizon's height (strata.rs, ADR-308); nothing in the viewer reads $XDG_CONFIG_HOME/procscape/settings/viewer.toml yet, so ADR-310's panel and settings file are decided and not built"
  - evidence: "The desktop's colour-scheme preference on Linux is the XDG desktop portal's org.freedesktop.appearance color-scheme, read over D-Bus. winit 0.30.13, the version Bevy 0.20 uses here, documents Window::theme as unsupported on X11 and returning only theme overrides on Wayland (src/window.rs), and Cargo.lock holds no D-Bus client (no zbus or dbus crate)"
  - evidence: "WCAG contrast against the band's peak, computed from the colours in this record: steel #9aa6b2 6.7:1 on the dark band #0c212c; 2.2:1 on light's band #e6f4ff and 1.0:1 on twilight's band #f08a4b. Grid #1c3c4c has relative luminance 0.040 against the dark band's 0.013"
  - precedent: ADR-304
  - precedent: ADR-308
  - precedent: ADR-310
  - precedent: ADR-313
observable:
  - "see: in procscape --demo with the camera low (dev socket `orbit 0.6 0.05 900`), a faint teal glow lies along the distance behind the skyline, the sky deepens to near-black above it, and the background below it is as before"
  - "see: from an orbit that looks down on the floor with no sky in view (`orbit 0.6 0.55 650`), the scene looks as it did before this decision"
  - "see: the horizon's outline stays visible where it crosses the band; towers, buses, off-host steel lines, ghosts and labels read against the band as against today's background"
  - "run: cargo test -p procscape sky — the dark sky deepens upward and keeps the background below the band; grid, steel and every category colour stay legible on the band and the zenith; the camera projection sends every direction to depth 0; the band follows the floor and the held horizon each alone, and an idle frame leaves the material unwritten"
agent:
  name: claude
  model: claude-opus-5-5
status: proposed
date: 2026-10-15
deciders:
  - aaronsb
related: []
---

# ADR-316: The landscape stands under a sky lit along the horizon, dark unless the reader chooses twilight or light

## Summary

- **Decided:** The flat background gives way to a sky drawn behind everything at infinite depth. In dark mode, the default and the only mode built now, it is near-black overhead, deepening from a faint lit band whose centre lies where the held horizon's plane (ADR-308) meets the floor's far reach, with today's background below the band, so a view that sees no sky looks as it did. Twilight (a sunset, "the blend") and light (the operator's "opressively bright arizona blue sky") are defined here and built later. A mode changes the sky alone: the floor, the towers and every colour that means something keep their palette. The reader's choice is a View control, `view.sky`, saved in ADR-310's settings file. With no choice the viewer would follow the desktop's preference, but on Linux that is not cheaply readable, so it starts dark. The sky lights nothing, casts and takes no shadow, has no prepass and is never picked. ADR-304 decision 8's lead sentence, "Every form and every motion stands for something the collector read", and its last item, "Nothing is drawn for decoration", gain one exception: this backdrop. It is not a form that stands for something read; it is what forms stand against, and its only varying part, the band, marks the held horizon.
- **Trades away:** A flat colour that marked nothing for a gradient that is mostly chosen for look. The band marks where the horizon lies, but the sky above and below it carries nothing the collector read. A second material and shader to keep. Contrast against the band is a little lower than against the flat background, for faint and translucent things such as ghosts. The desktop's preference is not followed yet.
- **One-way?** No. One module, one shader and three colours, with no stored state; reversible in one session. It becomes expensive to rename `view.sky` or its values once ADR-310's settings file is built and saves them.
- **Probes:** *Confident (look):* dark mode keeps today's dark scene and adds a sky: near-black overhead, with a faint glow along the distance behind the skyline that rises and falls with the horizon line. Twilight would be a sunset and light the bright Arizona-blue sky, and each changes only the sky. Is that the dark, twilight and light you had in mind? *Not confident (choice):* Linux does not hand the viewer the desktop's dark or light preference cheaply (it takes a D-Bus connection), so the viewer starts dark and keeps whatever you pick in its settings. Does starting dark respect the preference well enough, or should it read the desktop's setting even at the cost of that dependency?
- **Inversion:** One end keeps the flat clear colour: nothing imposed, and nothing marking the distance. The other end draws a physical sky, Bevy's atmosphere with a sun and scattering: real, but it lights the scene, sets a time of day and looks the same for every reader. The answer is a painted backdrop that marks only the held horizon, lights nothing, and is the reader's to choose.

## Context

The viewer clears to one dark colour, #03090e (SPEC §13). ADR-308 draws the strata frame: the horizon as the floor's outline at the held horizon's height, and a sky deck with no surface. Seen from low, the outline hangs over the towers against a flat black that gives the eye no distance. The operator joked that dark mode could be the scene as it is and light mode "literally just an opressively bright arizona blue sky skybox", and set the rule for any such choice: "dark mode and light mode is like a religious preference - you have to just respect it and not impose. I suppose twilight could be the blend - sunset".

ADR-304 decision 8 says nothing is drawn for decoration and the sky has no surface of its own. ADR-310 decides one control panel whose state is saved to `$XDG_CONFIG_HOME/procscape/settings/viewer.toml`, with a View shade. Neither is contradicted by a backdrop that has no surface, marks the horizon and is the reader's choice, but decision 8's wording would forbid it, so this record amends it.

## Decision

1. **A sky behind everything.** The sky is one mesh, a unit icosphere seen from inside, whose positions are directions from the eye. Its vertex shader projects each as a point at infinity (w = 0). Under the camera's infinite reversed-z projection that lands at depth 0, the far end, so the sky shows only where nothing else is drawn, wherever the camera goes. Its colour depends only on the direction and the eye's position. It replaces the clear colour on screen, and the clear colour stays as the fallback. This holds for Bevy's perspective projection with no oblique near plane, whose z row is (0, 0, 0, near), so every direction lands at depth exactly 0; a test pins that row. An oblique near plane rewrites the z row, which would give the sky a non-zero depth and let it hide geometry; the viewer sets none. An orthographic camera would drop the sky to the clear colour.

2. **The band.** The band's centre lies at the elevation where the held horizon's plane meets a wall standing at the floor's far reach from the eye: atan2(H − eye height, d + r), where H is the held horizon's height (ADR-308's `HeldHorizon`), d the eye's horizontal distance to the floor's centre and r the floor's half-diagonal. The wall is beyond every tower from any eye. From below the horizon the band lies above eye level, and from above it lies below. From far off it nears eye level, as a horizon does. Its elevation follows the eye, the held horizon and the floor: it holds still as the camera turns in place, rises and falls as the eye moves, and its uniform changes only when the held horizon or the floor's extent changes. The glow falls off as e^(−θ/w) at θ from the centre, with w = 0.07 rad (about 4°) above and 0.018 rad (about 1°) below. Above the glow the sky blends from its low colour to its zenith colour, along a smoothstep of the share of the way to straight up. Below the glow it is the ground colour.

   ![ADR-316 concept sheet: the dark sky in perspective behind a stacked block and a row of towers, with the lit band in the distance under the horizon's outline, a steel riser to its collar and a cloud on the deck; a section showing where the band's centre stands for an eye below and above the horizon; and the same landscape under the dark, twilight and light skies](figures/ADR-316-sky.svg)

3. **The modes.** Each mode is four colours, overhead to below the band. Mixing is in linear light.

   | Mode | Zenith | Low (above the glow) | Band peak | Ground (below the band) | State |
   |---|---|---|---|---|---|
   | dark | `#010306` | `#040c13` | `#0c212c` | `#03090e`, today's background | default, built |
   | twilight | `#121640` | `#4a2a5e` | `#f08a4b` | `#160d16` | defined, built later |
   | light | `#0b5bd3` | `#4a9cf0` | `#e6f4ff` | `#d9c29b` | defined, built later |

   A mode changes the sky alone. The floor, grid, towers, buses, terminals, steel, labels and panels keep their colours in every mode, since their colours mean something (ADR-304 decision 8). A lighter scene would be a palette decision, ADR-308's legend and palette, not a sky.

4. **The reader's choice.** The mode is one control in ADR-310's View shade, id `view.sky`, with the values `desktop`, `dark`, `twilight` and `light`. It has its row and the dev socket's `control view.sky <value>`, but no key. It is saved in `viewer.toml` like every other control, and its default is `desktop`. The mode is chosen in this order:
   - the reader's saved choice, when it names a mode;
   - otherwise the desktop's colour-scheme preference, when the viewer can read it: prefer-light gives light, and prefer-dark or no preference gives dark. Twilight is never inferred; only the reader chooses it;
   - otherwise dark.

   The desktop's preference is not read now. On Linux it sits behind the XDG desktop portal over D-Bus. winit 0.30.13 does not report it on X11 and reports only overrides on Wayland, and the dependency tree holds no D-Bus client. The trigger for reading it is either a D-Bus client entering the tree for another reason or winit or Bevy reporting the system theme on Linux. Until ADR-310's panel and settings file are built, the viewer draws dark and reads no choice.

5. **What stands against the sky stays legible.** Against a mode's band, its brightest part in dark mode, the horizon's outline in grid colour stays brighter than the band. Steel, the colour ADR-304 decision 8 gives remote endpoints, firmware, cores, gates and uplinks and the strata frame's labels, and every category colour keep at least 4.5:1, WCAG's contrast for text, against the band and against the zenith. Tests check this for dark. Ghosts (ADR-313), 35% opaque and desaturated, blend with whatever lies behind them, and the sky is no different. Against the dark band they read as they would against a slightly lighter background. A mode is built only after its colours pass the same checks against its band and its zenith. Twilight's and light's bands fail them for steel today (1.0:1 and 2.2:1). Where a colour with a meaning fails in a mode, that mode gives the object a dark edge. It never changes the colour.

6. **No effect on picking, light or shadow.** The sky's material has no prepass and no shadow pass. Its entity casts and takes no shadow and is never frustum-culled. The pickers test their own boxes and segments and never see a mesh, so the sky cannot catch a click. The sky is not an environment map and lights nothing. The sun, the fill and the ambient light are unchanged.

7. **Cost.** One draw of a 1,280-triangle icosphere. Per pixel where the sky shows, an asin, an atan2, an exp and two mixes. Bevy bins opaque draws rather than sorting them by depth, so the draw order is not guaranteed. Where the sky draws after the geometry, the depth test rejects it on covered pixels; in the worst case, when it draws first, it is shaded once across the whole screen. Its uniform is rewritten only when the floor's extent or the held horizon changes. This is an estimate, not measured.

8. **What changes in ADR-304 decision 8.** Its lead sentence, "Every form and every motion stands for something the collector read", and its last item, "Nothing is drawn for decoration. The horizon is the ground's outline and its collars, and the sky has no surface of its own", gain one exception: the backdrop this record decides. It is not a form that stands for something read; it is what forms stand against, and its only varying part, the band, marks the held horizon. It changes only with the reader's mode, the eye and the held horizon. It has no surface, so the deck still has none. The rest of decision 8 stands.

## Consequences

### Positive

- Seen from low, the skyline and the horizon's outline stand against a distance rather than a flat colour, and the band says where the horizon lies even when its outline is off screen.
- Views that look down on the floor, the common ones, are unchanged, since the ground colour below the band is today's background.
- Twilight and light can be built later as colours alone, behind a control ADR-310 already places.

### Negative

- A second custom material and shader, with a vertex stage of its own, to keep working across Bevy upgrades.
- Faint and translucent objects lose a little contrast where they cross the band.
- Until the desktop's preference can be read, a reader whose desktop is light still starts dark.

### Neutral

- ADR-310's View shade gains the `view.sky` row when the panel is built, and its settings file a `view.sky` key.
- The visual guide mirrors the dark sky's colours and glow from the source, so `visual-guide --check` catches drift.
- The demo's default fit at 1,040 towers puts the camera about 996 from its target, near the far plane of 1,000, which culls most of the landscape. That is a camera matter, and the sky draws either way.

## Alternatives Considered

- **Keep the flat clear colour.** Nothing to build and nothing imposed. It also leaves the distance unmarked, and it leaves the operator's light and twilight modes with nothing to change.
- **Bevy's `Skybox` with a generated cubemap.** It draws at infinite depth for free, but a fixed image places the band at eye level. To follow the held horizon it would have to regenerate six faces whenever the eye's height changes, which is every orbit or zoom.
- **Bevy's atmosphere (physical scattering).** A real sky with a sun. It lights the scene, so every object's look would change, it sets a time of day, and its gradient comes from physics rather than from the strata. That is decoration in ADR-304's sense, and costly.
- **A large dome at a finite radius around the camera.** A plain unlit mesh with no custom vertex stage. It must sit inside the culling far plane, 1,000, and hides anything beyond its radius, so it trades one limit for another.
- **A full-screen pass before the opaque pass.** The same picture, at the cost of render-graph code where a material does the work.
- **The band at eye level, a horizon at infinity.** Simpler, but it ignores the strata. The band would sit at the same height whatever the held horizon, and would not say where the horizon is.
- **Light mode re-themes the whole viewer** (a pale floor, dark text, light panels). That is a palette decision across every colour with a meaning, ADR-308's to make. The operator's words frame light mode as the sky alone.
- **Infer the mode from the time of day.** Twilight at dusk would be charming, but it chooses for the reader, which the operator ruled out: "respect it and not impose".
