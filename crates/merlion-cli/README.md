# merlion-cli

Zero-dependency CLI rendering Mermaid diagrams, data charts, layer maps and architecture maps to static, themeable, accessible SVG — no headless Chromium or Node runtime required.

Full documentation, live playground and benchmarks: **[merlion.fractalbox.dev](https://merlion.fractalbox.dev/)**

## Install

```sh
cargo install --locked merlion-cli
```

Prebuilt binaries for Linux, macOS and Windows are attached to every [GitHub release](https://github.com/fractalboxdev/merlion/releases).

## Usage

```sh
echo 'flowchart LR
  a[Source] --> b{Valid?} -->|yes| c[Render]' | merlion render > diagram.svg

merlion render docs/page.md -o out/          # render every ```mermaid fence in Markdown
merlion check diagram.mmd --fix              # repair common syntax mistakes in place
merlion render diagram.mmd --json            # {svg, outline, diagnostics, fuel_used, error}
merlion render d.mmd --css site.css --theme dark -o d.svg
```

## Supported formats

- **Mermaid:** flowcharts (`flowchart` / `graph`), sequence diagrams, state diagrams (`stateDiagram-v2`), Gantt schedules, quadrant charts, and cycle rings.
- **JSON specs:** data charts (`merlion-chart/1`), layer maps (`merlion-layer-map/1`), and architecture maps (`merlion-architecture/1`).

## Licence

MIT. The embedded Inter subset is licensed under the SIL Open Font License 1.1.
