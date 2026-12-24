# Performance and quality opportunities

Snapshot of 2026-12-23 at `732b3ac` (v0.7.1). Each entry was reproduced by a second, independent reviewer. The machine had 2 cores under heavy load, so read timings as ratios; fuel counts and output bytes are exact.

## Performance

| Priority | Opportunity | Evidence | Approach and catch |
|---|---|---|---|
| 1 | **A speed-optimised WASM for Node.** `merlion-rehype` and `merlion-astro` load the size-optimised browser module. | `opt-level = 3` renders the compat corpus 2.6–2.9× faster than `z`, with identical SVG. It is 1,025 KB gzip against 693 KB. | Ship a second module for Node only; the browser budget (720 KiB) rules out replacing the first. Costs packaging and a second determinism gate. The absolute saving is under 1.5 ms per typical diagram. |

Items 2–6 are fixed ([ADR-0031](../adr/0031-fuel-for-scaling-paths.md)). Still open from them:

- Label placement among hundreds of edges at one node or node pair still scans every nearby box; several hundred parallel labelled edges still exhaust the default fuel and overlap (now reported as `I036`). A uniform grid was slower on parallel edges.
- Layer maps and architecture maps do not emit `I036`.
- A 500-node DAG and a 500-node cyclic graph still reach the default fuel.

## Rendering and API quality

| Priority | Defect | Where |
|---|---|---|
| 1 | The upper half of a `create`d head box taller than its creating row (a name of about five lines) can cover the preceding message label or fragment frame edge. | `layout/sequence.rs`, `mark` centres the box on the creating row |

## Product decisions

Both behave as specified, and both may surprise a user.

- `merlion check --strict` rejects `A-->B` because of `R005` (undeclared node), which fires in 147 of 384 rendered flowcharts in the compat corpus ([parser.md](../parser.md)).
- A Gantt chart with an explicit `tickInterval` keeps that cadence and ignores the container width; `1day` over 90 days gives a viewBox 8,658 wide, unreadable when scaled to a page ([gantt.md](../gantt.md)).

## Not measured

Browser load and interaction cost of `merlion-view`, including repeated layout reads in `gantt.js`; scaling of chart, layer-map and architecture renders; dark themes and stylesheets.
