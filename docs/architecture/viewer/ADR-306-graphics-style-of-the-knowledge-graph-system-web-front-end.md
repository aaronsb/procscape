---
contract: adr/v1
kind: evidence
capability: rendering
considered:
  - operator: aaronsb
    said: "I reviewed the docs focusing mostly on the diagrams. In particular adr 307 was the most useful. They captured my intentions quite well, since a lot of this was discussed in previous sessions. Id say accept."
    via: "session message, 2026-10-15, after the operator read the draft records remotely, focusing on their diagrams; it answers the reading list of ADR-314, ADR-312, ADR-310 and ADR-304 to ADR-307 (PRs #99, #85, #74 and #62)"
  - operator: aaronsb
    said: "All on the reading list (Recommended)"
    via: "the operator's choice in a session question, 2026-10-15, 'Which records should I accept?', over 'Only the #62 strata set (304–307)'. The option labels and descriptions were written by the agent; the chosen one read: 'ADR-314 routing, ADR-312 camera/walk, ADR-310 control panel, and ADR-304–307 strata/catalog/inspector (#62). Merge each PR; close the ramp-sheet PR #75 as superseded by ADR-314.' The operator was remote"
status: accepted
date: 2026-10-15
deciders:
  - aaronsb
related: []
---

# ADR-306: Graphics style of the knowledge-graph-system web front end

A read-only survey, made on 2026-10-15, of the graphics rules in the operator's knowledge-graph-system web front end (`/home/aaron/Projects/ai/kg/knowledge-graph-system/web/src/`), the second source of style after procscape's own (SPEC §13 already borrows its faceted material).
The operator: "if it's not known we are likely borrowing more from our graphics styles from /home/aaron/Projects/ai/kg/knowledge-graph-system/web - but also new concepts we are developing here." Mechanisms are described here; code is not copied. Paths below are under `web/src/`.
The stack is three.js with react-three-fiber and drei, d3 for colour scales (`package.json`).

## 1. Colour

- **Dim toward the background, not black:** a dimmed element's colour is lerped toward the scene background by one minus its alpha (`ForceGraph/ForceGraph.tsx:335-352`), since multiplying toward black is luminance-dependent (lime barely changes, indigo vanishes).
- **Edges darken in the same hue:** facet edges are the face colour × 0.45, "dimmer, never black" (`ForceGraph/scene/facetedMaterial.ts:34, 50`).
- Node colour by ontology (a Turbo map over sorted names), by degree (Viridis) or by centrality (Plasma) (`explorers/common/nodeColors.ts:41-56`; `utils/colorScale.ts:38-49`). Edge colour by relationship category, a fixed twelve-colour table (`config/categoryColors.ts:16-36`).
- UI chrome is computed from one hue, saturation and lightness per mode (`index.css:60-172`, `lib/themeHarmony.ts:38-153`); 3D backgrounds `#ede8e4` light and `#1f1b19` dark (`explorers/common/styles.ts:54-57`).

## 2. Shape

- **One Platonic solid per type,** instanced: icosahedron, octahedron, tetrahedron and dodecahedron at their true face counts (`ForceGraph/scene/shapes.ts:25-30`). The force graph picks the solid by a hash of the ontology (`shapes.ts:37-46`); the document explorer maps types to solids by hand (`DocumentExplorer.tsx:56-60`).
- Node size 0.8 + √degree × 0.3, times a user factor (`Nodes.tsx:114`).
- **Two-tone faceted material:** only true edges (dihedral angle over 25°) darken, about 1.5 px at any zoom (`facetedMaterial.ts`); lighting is ambient 0.5 plus a camera-following key light (`Scene.tsx:43-52`). No glow, bloom, fog or emissive.
- **Edges:** one draw call of plain lines at opacity 0.7 (`ForceGraph/scene/Edges.tsx:79, 128-133`), no dashes.
- **Parallel edges fan out in 3D:** A→B and B→A share a bundle; each member is a quadratic curve of strength 0.22 × length, its plane rotated k/n · π about the edge's axis (`ForceGraph/scene/bundles.ts:18-63`). A single edge is straight.
- **Arrowheads:** instanced cones at the target, tip on the node's surface, length 1.8% of the edge clamped to 0.6-3 (`Arrows.tsx:23-30`).

## 3. Grouping

- **Hulls:** convex hulls per cluster in the group's colour at fill 0.06 and wireframe 0.12, double-sided, no depth write; none for noise or groups under 4 (`components/embeddings/EmbeddingScatter3D.tsx:361-431`).
- The force graph has no grouping; the document explorer groups by physics only.

## 4. States

- **Hover** keeps the hovered node and its 1-hop neighbours lit and dims everything else to alpha 0.6; **focus** does the same at 0.1 and overrides hover; one number per tier for every element kind (`ForceGraph/scene/dimModel.ts:40-43`).
- **Selected:** fixed-pixel corner brackets and a centre ring with a white glow, a label pill, neighbours scaled ×1.8 (`Overlays.tsx:44-106`; `Nodes.tsx:234`).
- Hidden elements scale to 0 and stay in the physics.
- **Inspector:** a card 280 to 400 px wide with an 8 px speech-bubble pointer, placed above its node (`explorers/common/NodeInfoBox.tsx:130-150`), drawn in an overlay that follows the node's world position every frame (`ForceGraph/scene/NodeInfoOverlay.tsx:33-57`).

## 5. Labels and legend

- Scene labels are canvas text, 32 px monospace, in the node's colour with a dark stroke, billboarded above the node; distance-culled within a radius (default 250), nearest first, at most 120 node and 80 edge labels, recomputed at 5 Hz (`ForceGraph/scene/NodeLabels.tsx:21-62`, `EdgeLabels.tsx:30-62`).
- **The legend is a live filter:** collapsible sections, colour swatches or a gradient bar, and edge categories as checkboxes that hide their edges (`explorers/common/Legend.tsx`).

## 6. Motion

The first fit waits 2 s, then turns to the layout's main plane in a 450 ms ease (`useOrientAndFrame.ts:23-43, 98`). Dimming and selection switch at once. No particles or flowing edges.

## 7. Not read

Physics and layout internals, tests, the settings and context-menu code, the catalog and profile panels, the inspector bodies, ADR-075, ADR-203, ADR-702 and ADR-710 of that project.
