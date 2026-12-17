<div align="center">

<a href="https://merlion.fractalbox.dev/">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/hero-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="docs/assets/readme/hero-light.svg" />
    <img alt="Merlion — Diagrams and charts, drawn as plain SVG" src="docs/assets/readme/hero-light.svg" width="100%" />
  </picture>
</a>

<p>
  <a href="https://merlion.fractalbox.dev/"><strong>Documentation</strong></a> &nbsp;·&nbsp;
  <a href="https://merlion.fractalbox.dev/playground/"><strong>Playground</strong></a> &nbsp;·&nbsp;
  <a href="https://merlion.fractalbox.dev/gallery/"><strong>Gallery</strong></a> &nbsp;·&nbsp;
  <a href="https://merlion.fractalbox.dev/getting-started/"><strong>Getting started</strong></a> &nbsp;·&nbsp;
  <a href="https://merlion.fractalbox.dev/overview/"><strong>Guarantees &amp; benchmarks</strong></a>
</p>

<p>
  <strong>0</strong> runtime deps &nbsp;·&nbsp;
  <strong>98.2%</strong> corpus fit at 720 px &nbsp;·&nbsp;
  <strong>0.19 ms</strong> median render &nbsp;·&nbsp;
  <strong>CLI &amp; WASM</strong> byte-identical
</p>

</div>

Merlion renders Mermaid diagrams and JSON-spec charts, layer maps and architecture maps to static, themeable, accessible SVG from one `no_std` Rust core (`crates/merlion-render`) — plain `<text>` labels, CSS custom properties, safe to inline without a sanitiser. Every diagram below is drawn by Merlion itself; full guides, live editing and benchmarks live at **[merlion.fractalbox.dev](https://merlion.fractalbox.dev/)**.

## Drawn from Mermaid

Standard Mermaid syntax in a Markdown fence or `.mmd` file — flowcharts, sequence, state, Gantt, quadrant charts and rings (a cycle inside a subgraph draws as a ring with no extra syntax).

<table>
  <tr>
    <td width="50%" align="center">
      <a href="https://merlion.fractalbox.dev/gallery/fixtures/#microservices">
        <picture>
          <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/mermaid-flowchart-dark.svg" />
          <source media="(prefers-color-scheme: light)" srcset="docs/assets/readme/mermaid-flowchart-light.svg" />
          <img alt="Flowchart: Microservices in tinted groups" src="docs/assets/readme/mermaid-flowchart-light.svg" width="100%" />
        </picture>
      </a>
    </td>
    <td width="50%" align="center">
      <a href="https://merlion.fractalbox.dev/gallery/sequence-diagrams/#checkout-order">
        <picture>
          <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/mermaid-sequence-dark.svg" />
          <source media="(prefers-color-scheme: light)" srcset="docs/assets/readme/mermaid-sequence-light.svg" />
          <img alt="Sequence diagram: Checkout with a retry loop" src="docs/assets/readme/mermaid-sequence-light.svg" width="100%" />
        </picture>
      </a>
    </td>
  </tr>
  <tr>
    <td align="center"><a href="https://merlion.fractalbox.dev/guides/flowcharts/"><strong>Flowchart</strong></a> · Microservices in tinted groups</td>
    <td align="center"><a href="https://merlion.fractalbox.dev/guides/sequence-diagrams/"><strong>Sequence</strong></a> · Checkout with a retry loop</td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <a href="https://merlion.fractalbox.dev/guides/rings/">
        <picture>
          <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/mermaid-ring-dark.svg" />
          <source media="(prefers-color-scheme: light)" srcset="docs/assets/readme/mermaid-ring-light.svg" />
          <img alt="Ring: A PDCA loop drawn as a ring" src="docs/assets/readme/mermaid-ring-light.svg" width="100%" />
        </picture>
      </a>
    </td>
    <td width="50%" align="center">
      <a href="https://merlion.fractalbox.dev/gallery/state-diagrams/#media-player">
        <picture>
          <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/mermaid-state-dark.svg" />
          <source media="(prefers-color-scheme: light)" srcset="docs/assets/readme/mermaid-state-light.svg" />
          <img alt="State diagram: Media player states" src="docs/assets/readme/mermaid-state-light.svg" width="100%" />
        </picture>
      </a>
    </td>
  </tr>
  <tr>
    <td align="center"><a href="https://merlion.fractalbox.dev/guides/rings/"><strong>Ring</strong></a> · A PDCA loop drawn as a ring</td>
    <td align="center"><a href="https://merlion.fractalbox.dev/guides/state-diagrams/"><strong>State</strong></a> · Media player states</td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <a href="https://merlion.fractalbox.dev/gallery/gantt-diagrams/#calendar">
        <picture>
          <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/mermaid-gantt-dark.svg" />
          <source media="(prefers-color-scheme: light)" srcset="docs/assets/readme/mermaid-gantt-light.svg" />
          <img alt="Gantt diagram: Working days and release markers" src="docs/assets/readme/mermaid-gantt-light.svg" width="100%" />
        </picture>
      </a>
    </td>
    <td width="50%" align="center">
      <a href="https://merlion.fractalbox.dev/gallery/quadrant-charts/#campaigns">
        <picture>
          <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/mermaid-quadrant-dark.svg" />
          <source media="(prefers-color-scheme: light)" srcset="docs/assets/readme/mermaid-quadrant-light.svg" />
          <img alt="Quadrant chart: Campaign reach and engagement" src="docs/assets/readme/mermaid-quadrant-light.svg" width="100%" />
        </picture>
      </a>
    </td>
  </tr>
  <tr>
    <td align="center"><a href="https://merlion.fractalbox.dev/guides/gantt-diagrams/"><strong>Gantt</strong></a> · Working days and release markers</td>
    <td align="center"><a href="https://merlion.fractalbox.dev/guides/quadrant-charts/"><strong>Quadrant</strong></a> · Campaign reach and engagement</td>
  </tr>
</table>

## Drawn from a JSON spec

Versioned JSON specs for formats Mermaid has no syntax for: architecture maps (`merlion-architecture/1`), data charts (`merlion-chart/1`) and layer maps (`merlion-layer-map/1`).

<table>
  <tr>
    <td align="center">
      <a href="https://merlion.fractalbox.dev/guides/architecture-maps/">
        <picture>
          <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/json-architecture-dark.svg" />
          <source media="(prefers-color-scheme: light)" srcset="docs/assets/readme/json-architecture-light.svg" />
          <img alt="Architecture map: A data platform, zone by zone" src="docs/assets/readme/json-architecture-light.svg" width="100%" />
        </picture>
      </a>
    </td>
  </tr>
  <tr>
    <td align="center"><a href="https://merlion.fractalbox.dev/guides/architecture-maps/"><strong>Architecture map</strong></a> · A data platform, zone by zone</td>
  </tr>
</table>

<table>
  <tr>
    <td width="50%" align="center">
      <a href="https://merlion.fractalbox.dev/guides/charts/">
        <picture>
          <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/json-chart-bars-dark.svg" />
          <source media="(prefers-color-scheme: light)" srcset="docs/assets/readme/json-chart-bars-light.svg" />
          <img alt="Chart: Plan against actual, by quarter" src="docs/assets/readme/json-chart-bars-light.svg" width="100%" />
        </picture>
      </a>
    </td>
    <td width="50%" align="center">
      <a href="https://merlion.fractalbox.dev/guides/charts/#donuts-and-pies">
        <picture>
          <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/json-chart-donut-dark.svg" />
          <source media="(prefers-color-scheme: light)" srcset="docs/assets/readme/json-chart-donut-light.svg" />
          <img alt="Chart: Ownership after the seed round, as a donut" src="docs/assets/readme/json-chart-donut-light.svg" width="100%" />
        </picture>
      </a>
    </td>
  </tr>
  <tr>
    <td align="center"><a href="https://merlion.fractalbox.dev/guides/charts/"><strong>Chart</strong></a> · Plan against actual, by quarter</td>
    <td align="center"><a href="https://merlion.fractalbox.dev/guides/charts/#donuts-and-pies"><strong>Chart</strong></a> · Ownership after the seed round, as a donut</td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <a href="https://merlion.fractalbox.dev/guides/charts/">
        <picture>
          <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/json-chart-range-dark.svg" />
          <source media="(prefers-color-scheme: light)" srcset="docs/assets/readme/json-chart-range-light.svg" />
          <img alt="Chart: A rate inside its forecast band" src="docs/assets/readme/json-chart-range-light.svg" width="100%" />
        </picture>
      </a>
    </td>
    <td width="50%" align="center">
      <a href="https://merlion.fractalbox.dev/guides/charts/#a-dumbbell-step-by-step">
        <picture>
          <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/json-chart-dumbbell-dark.svg" />
          <source media="(prefers-color-scheme: light)" srcset="docs/assets/readme/json-chart-dumbbell-light.svg" />
          <img alt="Chart: Scores from January to June" src="docs/assets/readme/json-chart-dumbbell-light.svg" width="100%" />
        </picture>
      </a>
    </td>
  </tr>
  <tr>
    <td align="center"><a href="https://merlion.fractalbox.dev/guides/charts/"><strong>Chart</strong></a> · A rate inside its forecast band</td>
    <td align="center"><a href="https://merlion.fractalbox.dev/guides/charts/#a-dumbbell-step-by-step"><strong>Chart</strong></a> · Scores from January to June</td>
  </tr>
</table>

<table>
  <tr>
    <td align="center">
      <a href="https://merlion.fractalbox.dev/guides/layer-maps/">
        <picture>
          <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme/json-layer-map-dark.svg" />
          <source media="(prefers-color-scheme: light)" srcset="docs/assets/readme/json-layer-map-light.svg" />
          <img alt="Layer map: A product's layers, column by column" src="docs/assets/readme/json-layer-map-light.svg" width="100%" />
        </picture>
      </a>
    </td>
  </tr>
  <tr>
    <td align="center"><a href="https://merlion.fractalbox.dev/guides/layer-maps/"><strong>Layer map</strong></a> · A product's layers, column by column</td>
  </tr>
</table>

<p align="center">
  <a href="https://merlion.fractalbox.dev/gallery/"><strong>Browse 100+ rendered diagrams in the gallery →</strong></a> &nbsp;·&nbsp;
  <a href="https://merlion.fractalbox.dev/playground/"><strong>Edit live in the playground →</strong></a>
</p>

## Quick start

### CLI

```sh
cargo install --locked --git https://github.com/fractalboxdev/merlion merlion-cli
echo 'flowchart LR
  a[Source] --> b{Valid?} -->|yes| c[Render]' | merlion render > diagram.svg
merlion render docs/page.md -o out/      # every ```mermaid block of a Markdown file
merlion check diagram.mmd --fix          # apply the parser's repairs to the file
merlion render diagram.mmd --json        # {svg, outline, diagnostics, fuel_used, error}
```

### WebAssembly

```sh
npm install @fractalboxdev/merlion-wasm
```

```js
import { readFileSync } from "node:fs";
import { initSync, render } from "@fractalboxdev/merlion-wasm";

initSync(readFileSync(new URL(import.meta.resolve("@fractalboxdev/merlion-wasm/merlion.wasm"))));
const { svg, diagnostics } = render("flowchart LR\n  a --> b\n", { width: 640, idPrefix: "d1" });
```

Also ships as `@fractalboxdev/merlion-rehype`, `@fractalboxdev/merlion-astro`, `@fractalboxdev/merlion-view` and `@fractalboxdev/merlion-themes` — see **[Getting started](https://merlion.fractalbox.dev/getting-started/)** for integrations, stylesheets and theming.

## Documentation

Read the full documentation at **[merlion.fractalbox.dev](https://merlion.fractalbox.dev/)**:

| Guide | Covers |
|---|---|
| [Getting started](https://merlion.fractalbox.dev/getting-started/) | CLI, WebAssembly, rehype, Astro and stylesheets |
| [Format guides](https://merlion.fractalbox.dev/guides/flowcharts/) | Flowcharts, sequence, state, Gantt, quadrant, rings, charts, layer maps and architecture maps |
| [Theming & roles](https://merlion.fractalbox.dev/guides/theming/) | CSS tokens, light/dark themes, stylesheets and [the viewer](https://merlion.fractalbox.dev/guides/viewer/) (`<merlion-view>` pan, zoom and chart interaction) |
| [Overview & benchmarks](https://merlion.fractalbox.dev/overview/) | Output contract, safety guarantees and benchmark results against mermaid-dagre and mermaid-elk |
| [How it works](https://merlion.fractalbox.dev/how-it-works/architecture/) | Workspace packages, render pipeline, layout phases and [design specs](https://merlion.fractalbox.dev/reference/specs/) |

Contributing, running workspace tests, regenerating README assets or deploying the docs site: see [docs/README.md](docs/README.md), [specs/](specs/README.md) and [bench/](bench/README.md).

## Local CI

Use `shachi-ci` on your PATH, Node 22.12+, rustup, the pinned pnpm and Rust toolchains and ShellCheck.
Both commands run the [manifest](.shachi-ci.json) on your machine in a clean copy of `HEAD`. Only run trusted code.

- `pnpm run ci:fast` builds the CLI, WASM and docs, checks types and size budgets, and runs the Rust and JavaScript tests during development.
- `pnpm run ci:local` runs the full suite before merge. It also installs Chromium through Playwright and runs determinism, browser, stylesheet parity and compatibility checks. Install `rsvg-convert` for the pixel comparisons.

Append `--dry-run` to either command to inspect the plan. For uncommitted changes, `shachi-ci` runs the full suite in place. It updates the tracked WASM checksum in `packages/merlion-wasm/package.json` and writes dated Gantt and quadrant baselines under `bench/results/`, including any tracked files with the same date.

## Licence

MIT. The embedded Inter subset is under the SIL Open Font License 1.1; see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) and [specs/licensing.md](specs/licensing.md).
