# Performance and quality opportunities

Snapshot of 2026-12-23 at `732b3ac` (v0.7.1). Each entry was reproduced by a second, independent reviewer. The machine had 2 cores under heavy load, so read timings as ratios; fuel counts and output bytes are exact.

## Performance

| Priority | Opportunity | Evidence | Approach and catch |
|---|---|---|---|
| 1 | **A speed-optimised WASM for Node. Measured, not worth it as proposed.** `merlion-rehype` and `merlion-astro` load the size-optimised browser module. | A second `opt-level = 3` module is 1.7–1.8× faster only once V8 has warmed up. A build rendering 1–10 diagrams takes 5–30 ms longer, 50–100 is about equal, and 811 saves 23–32%. It adds about 1 MB to each install. | Not shipped. `opt-level = "s"` did as well or better from about 10 diagrams and is smaller (835 KiB gzip); measure that first. |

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
