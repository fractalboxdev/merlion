# Roadmap

Effort estimates are for one engineer working full time and are rough (±50%).

| Milestone | Scope | Exit criteria | Effort |
|---|---|---|---|
| M0 | Benchmark harness, corpora, baseline scores for mermaid (ELK and dagre), beautiful-mermaid, mmdr, MSAGL.js | Baseline report published; [ADR-0004](adr/0004-layout-implementation.md) confirmed or revised by MSAGL's scores; the p99 of every limit in [architecture.md](architecture.md#boundaries) over `docs` recorded, and each default at least 10× that p99; `W010 StyleRejected` count over `docs` recorded | 1–2 weeks |
| M1 | Flowchart: parser with repairs, Inter metric tables, layered layout (dominator layering, three-pass crossing minimisation, Brandes–Köpf, container fit, orthogonal routing, clusters), SVG contract, outline, CLI | 0 runtime dependencies in CI; `compat` pass rate for flowcharts ≥ 90%; layout quality at least equal to mermaid-ELK on crossings and stress; native and WASM output byte-identical on `compat`; every fuzz target in [security.md](security.md#fuzzing) in CI | 8–12 weeks |
| M2 | Stable layout ([ADR-0006](adr/0006-stable-layout.md)); `@fractalboxdev/merlion-wasm`; `@fractalboxdev/merlion-rehype`; `@fractalboxdev/merlion-astro` | Mean displacement across `edits` below mermaid-ELK's; WASM size recorded; fuel default calibrated ([ADR-0008](adr/0008-deterministic-work-budget.md)) | 3–4 weeks |
| M3 | `<merlion-view>`, semantic zoom; types with fixed geometry: gantt, quadrant, timeline, pie, XY, packet, kanban | Viewer ≤ 6 KB gzip; `compat` ≥ 90% for each new type | 4–6 weeks |
| M3b | Hover interaction ([ADR-0010](adr/0010-hover-interaction.md)): node and edge ids and the CSS layer in the core, `@fractalboxdev/merlion-view/interact` ([interaction.md](interaction.md)) | Every `compat` flowchart passes the hover, keyboard and popover acceptance tests; `interact` ≤ 3.5 KB gzip and the base viewer still ≤ 6 KB; no new axe violations; the `render` fuzz target checks the `#{id}:has(` rules | 2–3 weeks |
| M3c | Host-bound scroll steps for flowchart, sequence and state diagrams ([steps.md](steps.md), [ADR-0028](adr/0028-scroll-steps.md)) | Three-step browser regression restores earlier sets on reverse scroll; pins override steps; reduced motion has no transition; `steps.js` ≤ 1.5 KB gzip | 1 week |
| M4 | Sequence, state, class, ER | `compat` ≥ 90% for each | 4–6 weeks |
| M5 | Sleeve routing (`edge_style: spline`); first reader panel ([ADR-0007](adr/0007-reader-panel.md)) | Panel results published | 4–6 weeks |
| M5b | `merlion lsp`; `merlion-vscode` (VS Code Marketplace and Open VSX, serving Cursor); Zed extension for the language server | Extension renders every `compat` flowchart in the preview; theme follows the editor | 3–4 weeks |
| M6 | 1.0: stable public API, token names, hint format `v1`, WASM ABI | Reproducible release verified by a second build on a different runner image; `SECURITY.md` published | 2 weeks |

Charts from a JSON spec ([chart.md](chart.md)) sit outside the Mermaid milestones, as does their interaction in the viewer ([chart-interaction.md](chart-interaction.md)); `xychart` in M3 remains the Mermaid-compatible chart type. Layer maps and architecture maps from a JSON spec ([layer-map.md](layer-map.md), [architecture-map.md](architecture-map.md)) sit outside them too.

Mindmap, gitGraph, C4, architecture, block, sankey, requirement, journey, radar and treemap are outside 1.0. TODO(owner): rank them after M4 by frequency in the `docs` corpus.
