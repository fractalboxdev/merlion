# Performance and quality opportunities

Snapshot of 2026-12-23 at `732b3ac` (v0.7.1). Each entry was reproduced by a second, independent reviewer. The machine had 2 cores under heavy load, so read timings as ratios; fuel counts and output bytes are exact.

## Performance

| Priority | Opportunity | Evidence | Approach and catch |
|---|---|---|---|
| 1 | **A speed-optimised WASM for Node.** `merlion-rehype` and `merlion-astro` load the size-optimised browser module. | `opt-level = 3` renders the compat corpus 2.6–2.9× faster than `z`, with identical SVG. It is 1,025 KB gzip against 693 KB. | Ship a second module for Node only; the browser budget (720 KiB) rules out replacing the first. Costs packaging and a second determinism gate. The absolute saving is under 1.5 ms per typical diagram. |
| 2 | **Skip container-fit re-layouts that cannot fit** (`layout/pipeline.rs`, `split_layers` and `fit_steps`). | A 500-node DAG takes 87 ms at width 720 and 31 ms at width 100000, for byte-identical SVG. | Test a cheap lower bound on width and aspect ratio first. The bound must be conservative, and lower fuel use can change output near the limit. |
| 3 | **Cheaper crossing refinement** (`layout/order.rs`, `max_edge_crossings`, all segment pairs). | On a 500-node cyclic graph it charges over half the fuel; the default budget refuses a pass, and the SVG differs from the unlimited one. | Count per segment with a sweep and Fenwick tree. Changes the fuel model (ADR-0008), so output changes for diagrams at the limit. |
| 4 | **Fewer wrap widths in sequence fit** (`layout/sequence.rs`, `layout_sequence`). | 4,000 messages: 147 ms against 54 ms, identical SVG. A 200-message diagram takes 9 ms. | After the first miss, try the minimum wrap width; if it misses too, return the first layout. |
| 5 | **Label placement for many parallel labelled edges** (`layout/pipeline.rs`, `place_label`). | 64 parallel edges exhaust the fuel and leave 4 overlapping label pairs with no diagnostic. | Index placed boxes spatially, and report when an optional pass stops for lack of fuel. |
| 6 | **Scaling checks.** The corpus is small (p95 5 ms), so none of the above shows in the benchmark or CI. | No test sets a fuel or time ceiling on large inputs for these paths. | Generated large cases that assert `fuel_used` ceilings, which are deterministic on shared runners. |

## Rendering and API quality

| Priority | Defect | Where |
|---|---|---|
| 1 | Two or more labelled self-loops on one node stack their labels on each other and over the node. | `layout/pipeline.rs`, self-loop labels all take `y = cy` |
| 2 | A state note can cover a transition label, against [state.md](../state.md). | `layout/pipeline.rs`, edge label placement |
| 3 | The message label after `create participant` overlaps the new participant's box, against [sequence.md](../sequence.md). | `layout/sequence.rs` |
| 4 | The rehype figure caption disagrees with the SVG `<title>` in five cases, such as `title` in a sequence diagram. It re-parses the source in JavaScript. | `packages/merlion-rehype/session.js`, `diagramTitle`: read the title from the rendered SVG instead |
| 5 | An invalid `idPrefix` is silently replaced by the hash id, so two identical diagrams can collide. | CLI `--id-prefix`, WASM options |

## Product decisions

Both behave as specified, and both may surprise a user.

- `merlion check --strict` rejects `A-->B` because of `R005` (undeclared node), which fires in 147 of 384 rendered flowcharts in the compat corpus ([parser.md](../parser.md)).
- A Gantt chart with an explicit `tickInterval` keeps that cadence and ignores the container width; `1day` over 90 days gives a viewBox 8,658 wide, unreadable when scaled to a page ([gantt.md](../gantt.md)).

## Not measured

Browser load and interaction cost of `merlion-view`, including repeated layout reads in `gantt.js`; scaling of chart, layer-map and architecture renders; dark themes and stylesheets.
