---
contract: adr/v1
kind: decision
verb: add
capability: rendering
basis:
  - operator: aaronsb
    level: guided
    said: "on many paths the chevrons end up devolving into sort of just a pattern, so it's actually difficult to determine which way (or both ways) they pass. are there known standardized symbols for these?"
    via: session message with a screenshot of chevrons over diagonal-striped pipes
  - operator: aaronsb
    level: guided
    said: "it's possible that for each path geometry we need to ensure we're figuring out origin local to that with the shader"
    via: session message on the same screenshot
  - operator: aaronsb
    level: directed
    said: "I'd like to take an IEEE or IEC symbol adoption. I don't want to change the way our pipe geometry is rendered and I want to keep the shader that splits up the large pipes by lines to show the larger pipe layout."
    via: session message on standard symbols
  - operator: aaronsb
    level: guided
    said: "these seem more like electronics flow not data diagrams"
    via: session reply to the IEC 60617 propagation symbols
  - operator: aaronsb
    level: guided
    said: "I wonder if the open group or the linux foundation has an opinion on this"
    via: session message on standard symbols
  - operator: aaronsb
    level: directed
    said: "Archimate sounds quite close to our Chevron approach"
    via: session reply to an ArchiMate mapping of flow and access arrowheads onto relation kinds
  - standard: "The Open Group, ArchiMate 3.2: a flow relationship draws a filled arrowhead in the direction information passes; an access relationship draws an arrowhead toward each end data moves to (one end, both ends, or none when unspecified). Read from secondary sources (Visual Paradigm's ArchiMate guide, ServiceNow's connector reference); the specification text itself was not reached, so which end an access arrowhead means read or write is unconfirmed"
  - evidence: "Code review of PR #50: a mark centred on every whole period of a band's distance along always fell at the band's start, so half of a two-way mark was cut off at the port and the rest read as one-way"
  - evidence: "No diagram notation for data direction was found from the Linux Foundation or CNCF; IEC 60617's propagation symbols (one-way, two-way simultaneous, two-way alternate) are electrical, not data, notation"
  - precedent: ADR-301
observable:
  - 'see: in the demo, a pipe shows filled arrowheads pointing from its writer to its reader, a socket shows pairs pointing apart, a shared resource shows none, and no mark is cut off at a port'
  - 'see: on a striped pipe, the marks read as arrowheads from the default view, not as part of the stripes'
  - 'run: cargo test -p procscape -- should_match_the_shader'
  - 'run: cargo test -p procscape -- should_run_a_pipes_distance'
  - 'run: cargo test -p procscape -- should_bound_each_single_band'
  - 'run: cargo test -p procscape -- should_sweep_a_reversed'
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
  - operator: Aaron Bockelie
    said: "Sounds like we just need to be more consistent in the way we label the paths..maybe more sparse"
    via: session reply after the ArchiMate mapping
    covers: [spacing]
  - operator: aaronsb
    said: "Just need to find an origin for each pipe and make sure the offset is consistent"
    via: session message on mark placement
    covers: [spacing]
---

# ADR-302: Bus direction marks follow ArchiMate's flow and access arrowheads

## Summary

- **Decided:** A bus shows which way its data moves with ArchiMate's arrowheads, drawn by the shader on the band's wide faces: a one-way relation carries filled arrowheads pointing from writer to reader, a two-way relation carries pairs pointing apart, and a relation with no direction carries none. Marks are few, placed at a fixed offset and spacing from each band's own origin so every path is marked alike and none is cut off, and stand on ground cleared of the kind's pattern. A trunk carries none. Band geometry is unchanged; the band carries where each of its single-band stretches starts and ends as vertex color, and a taper is ruled with the larger of its two lane counts so either sweep direction draws it alike.
- **Trades away:** ArchiMate's line styles (dashed for flow, dotted for access), since the per-kind patterns already distinguish kinds; and any per-lane direction on a trunk, whose lanes are not tied to particular buses.
- **One-way?** No. The marks are a shader layer over unchanged band geometry, plus a vertex color the shader alone reads; reversible in one session.
- **Probes:** *Confident (direction):* pipes point writer to reader and sockets point both ways, which is what the operator asked to read at a glance. *Not confident (spacing):* whether marks every eight band widths are sparse enough to stop reading as a pattern on striped pipes, or so sparse that a short run between two turns shows none.
- **Inversion:** The choice sits between drawing direction as dense texture along every band (always present, easily lost in the pattern) and drawing it as a single label at each end (unmistakable, but far from most of the band). Sparse standard arrowheads placed from each path's own origin sit between: the answer is inside that framing.

## Context

ADR-301 draws every relation as a flat band and leaves its direction unspecified. A pipe has a writer and a reader, and a socket carries data both ways, so a reader of the scene needs to tell them apart. A first pass drew thin open chevrons every four band widths from each band's start. On striped pipes they blended into the stripes, and a mark at the band's very start lost half of a two-way pair to the port.

The operator asked for an adopted standard rather than an invented mark. IEC 60617 and IEEE 315 define direction-of-flow symbols, but for electrical signal and energy. ArchiMate, The Open Group's architecture modelling language, is a data-diagram notation whose flow and access relationships carry exactly this meaning.

## Decision

1. **Notation: ArchiMate's arrowheads.** A relation kind's direction maps to an ArchiMate relationship:

   | Kind | ArchiMate | Mark |
   |---|---|---|
   | pipe | flow, one direction | filled arrowheads pointing from writer to reader |
   | unix socket, network socket | access, both directions | filled arrowheads in pairs pointing apart |
   | shared resource | access, unspecified | none |

   A relation whose kind gains a direction later takes the mark of its ArchiMate relationship.
2. **Drawn by the shader, on the existing band.** The marks are drawn on a band's wide faces from its distance along and across, on ground cleared of the kind's pattern. The band's geometry is unchanged; its vertices carry, as vertex color, where the single-band stretch each wide face lies in starts and ends along the band. The trunk's lane ruling is kept; a taper takes the larger of its two lane counts.
3. **Placed from each path's own origin.** Each band has an origin: a pipe's writer end, and otherwise the end its route starts from. The first mark sits a fixed distance from the origin and the rest follow at a fixed spacing, all in band widths, so every path is marked alike. A mark that would cross out of its single-band stretch, past an end or into a trunk, is left out, never cut, so a stretch too short for one carries none.
4. **Single bands only.** A trunk's lanes are not tied to particular buses, and its buses may run either way, so a trunk carries no marks; each bus shows its direction where it runs alone.

## Consequences

### Positive

- Direction reads the way it does in architecture diagrams, and the legend can name the notation.
- No mark is cut at a port or where a bus meets a trunk, so a two-way pair is never halved into a one-way mark.
- Sparse filled heads stand out from the stripes, dots and crosshatch the kinds use.

### Negative

- ArchiMate's line styles are not adopted; a reader who knows the notation sees arrowheads without the dashed or dotted line that usually carries them.
- A bus that runs only inside trunks shows its direction only on its single stretches near its ends.
- Which arrowhead end ArchiMate assigns to read and to write is unconfirmed; the marks do not depend on it today, but a future read-only or write-only mark would.
- **A deliberate departure:** ArchiMate may draw access with a small open arrowhead on a dotted line; sockets here take the same filled heads as pipes, since filled heads stay legible over the kinds' patterns at a distance. Scope: socket marks only. Ends when the operator prefers open heads for access, or the specification, once read, shows access heads filled.

### Neutral

- Light pipes (SPEC §10) can light the marks in the direction data moved, since the marks already point the way data flows.
- The collector must report a pipe's writer and reader (issue #28's protocol work); until then the demo makes directions up.

## Alternatives Considered

- **IEC 60617 / IEEE 315 propagation symbols** (open arrowheads; `><` for simultaneous two-way, `<>` for alternate): standard, but for electrical signal and energy flow; the operator judged them electronics rather than data notation.
- **ASME A13.1 pipe-marker arrows** (an arrow beside a label band at intervals): a physical piping standard, not a data one.
- **Keep thin open chevrons every four band widths:** no standard behind them, and they read as part of the striped pattern.
- **A mark only at each end of a bus:** unambiguous at the ends, but nothing along a long run, and it competes with the port.
- **Per-lane marks on trunks:** a trunk's lanes are not tied to buses, so the marks would claim directions the lanes do not carry.
