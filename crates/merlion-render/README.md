# merlion-render

`no_std`, zero-dependency Rust renderer that turns Mermaid diagrams and versioned JSON specs into static, themeable, accessible SVG.

Full documentation, live playground and benchmarks: **[merlion.fractalbox.dev](https://merlion.fractalbox.dev/)**

## Features

- **Zero runtime dependencies** (`#![no_std]`, `#![forbid(unsafe_code)]`, `alloc` only)
- **Mermaid formats:** flowcharts (`flowchart` / `graph`), sequence diagrams, state diagrams (`stateDiagram-v2`), Gantt schedules, quadrant charts, and cycle rings
- **JSON specs:** data charts (`merlion-chart/1`), layer maps (`merlion-layer-map/1`), and architecture maps (`merlion-architecture/1`)
- **Themeable & accessible SVG:** plain `<text>` labels, CSS custom properties, `role="img"`, `<title>`, and generated `<desc>`, safe to inline without a sanitiser
- **Deterministic & bounded:** identical bytes on native and WebAssembly; work bounded by fuel

## Quick start

```rust
use merlion_render::{render, RenderOptions};

let result = render("flowchart LR\n  a[Source] --> b[Render]\n", &RenderOptions::default());
let svg = result.svg.expect("rendered SVG");
```

For command-line use, install [`merlion-cli`](https://crates.io/crates/merlion-cli). For browser, Node.js, rehype or Astro use, see the [`@fractalboxdev/merlion-*`](https://merlion.fractalbox.dev/getting-started/) npm packages.

## Licence

MIT. The embedded Inter subset is licensed under the SIL Open Font License 1.1.
