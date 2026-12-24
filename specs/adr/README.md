# Architecture decision records

| ADR | Decision | Status |
|---|---|---|
| [0001](0001-rust-core.md) | Rust core, shipped as a CLI and as WASM | Accepted |
| [0002](0002-zero-runtime-dependencies.md) | Zero runtime dependencies | Accepted |
| [0003](0003-prerender-first.md) | Pre-rendering is the primary target | Accepted |
| [0004](0004-layout-implementation.md) | Port MSAGL.js layered layout (MIT) as the base | Proposed |
| [0005](0005-css-variable-theming.md) | CSS custom properties for theming, `<text>` labels | Accepted |
| [0006](0006-stable-layout.md) | Stable layout from a hint in the previous SVG, in M2 | Proposed |
| [0007](0007-reader-panel.md) | Reader-preference panel in the benchmark | Proposed |
| [0008](0008-deterministic-work-budget.md) | Layout work bounded by fuel, not by time | Proposed |
| [0009](0009-stylesheet.md) | One compiled stylesheet for web and standalone diagrams | Proposed |
| [0010](0010-hover-interaction.md) | Hover interaction in two layers: bounded CSS in the SVG, full behaviour in the viewer | Proposed |
| [0011](0011-continuous-container-fit.md) | Automatic orientation preserves continuous flow before wrapping | Proposed |
| [0012](0012-chart-spec.md) | Charts from a JSON spec rendered by the core, not new Mermaid syntax | Proposed |
| [0013](0013-quadrant-theme-variables.md) | Quadrant chart theme variables are fixed source colours | Proposed |
| [0014](0014-rings.md) | Single-cycle subgraphs and components are drawn as rings | Proposed |
| [0015](0015-chart-interaction.md) | Chart interaction reads its scale from the chart root | Proposed |
| [0016](0016-layer-map.md) | Layer maps from a JSON spec rendered by the core, not a flowchart mode or chart extension | Proposed |
| [0017](0017-candlestick-direction.md) | Candle direction in the `ok` and `danger` roles, with hollow and solid bodies | Proposed |
| [0018](0018-log-axis-positions.md) | Log axis positions from a fixed-point logarithm of the written decimal | Proposed |
| [0019](0019-architecture-map.md) | Architecture maps from a native grid spec, with Mermaid block and architecture sources as later adapters | Proposed |
| [0020](0020-arc-mark.md) | Part-to-whole splits as an `arc` mark in a chart without axes | Proposed |
| [0021](0021-normalised-stacks.md) | Normalised stacks as `"stack": "normalize"`, placed in exact billionths of each stack | Proposed |
| [0022](0022-waterfall-mark.md) | Bridges as a `waterfall` mark with a per-row measure and exact running sums | Proposed |
| [0023](0023-heatmap.md) | Heatmaps as a `cell` mark shaded by the opacity of one theme role | Proposed |
| [0024](0024-bubble-size.md) | Bubbles as a `size` channel on `dot`, with area proportional to the value | Proposed |
| [0025](0025-histogram-mark.md) | Distributions as a `histogram` mark with exact bin edges | Proposed |
| [0026](0026-box-plot.md) | Box plots as a `boxplot` mark with exact type 7 quartiles and Tukey whiskers | Proposed |
| [0027](0027-facets.md) | Small multiples as a root `facet` on shared scales, one panel group per value | Proposed |
| [0028](0028-scroll-steps.md) | Scroll steps bind host-page prose to the viewer's existing highlight model | Proposed |
| [0029](0029-local-crossing-minimisation.md) | Adjacent swaps for local crossing minimisation | Accepted |
| [0030](0030-cluster-sides.md) | A cluster-sides pass for long edges between sibling clusters | Accepted |
| [0031](0031-fuel-for-scaling-paths.md) | Cheaper charges on the scaling paths, and `I036` when fuel runs out | Proposed |
| [0032](0032-node-wasm-module.md) | A second, speed-optimised WASM module for Node | Proposed |

Follow-ups of ADR-0019: a Mermaid `block-beta` adapter and a Mermaid `architecture-beta` adapter onto the architecture-map model, and a view switcher in the viewer.

A superseding decision is a new ADR; the old one keeps its text and changes status to `Superseded by <link>`.
