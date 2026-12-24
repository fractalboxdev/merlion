---
title: Getting started
description: Install Merlion from npm, or the merlion CLI with Cargo, and render Mermaid with the CLI, the WebAssembly module, the rehype plugin or the Astro integration.
---

Merlion ships four ways in, all over the same core and all producing the same bytes for the same input: the `merlion` CLI, the `@fractalboxdev/merlion-wasm` module, the `@fractalboxdev/merlion-rehype` plugin and the `@fractalboxdev/merlion-astro` integration. The JavaScript packages install from npm, each version with provenance ([releases](/reference/specs/supply-chain/#releases)); the CLI installs with Cargo.

```mermaid
flowchart LR
  accTitle: The four ways in, over one core
  core["**merlion-render**<br/>no_std Rust core"]
  cli["**merlion** CLI<br/>files, stdin, Markdown"]
  wasm["**merlion-wasm**<br/>browser and Node"]
  rehype["**merlion-rehype**<br/>unified pipelines"]
  astro["**merlion-astro**<br/>Astro and Starlight"]
  core --> cli
  core --> wasm
  wasm --> rehype
  rehype --> astro
  class core accent
  class cli,wasm output
```

## Diagram types

Every way in takes the same diagram headers, so a `gantt` renders through the CLI, the WASM module, the rehype plugin and the Astro integration exactly as a flowchart does.

| Header | Draws |
|---|---|
| `flowchart` / `graph` | Nodes, edges, subgraphs, over the layered engine |
| `sequenceDiagram` | Participants, messages, activations, fragments, over a fixed geometry |
| `stateDiagram` / `stateDiagram-v2` | States, transitions, composite and concurrent states, notes, over the layered engine — [State diagrams](/guides/state-diagrams/) |
| `gantt` | Dated tasks, dependencies, sections and milestones, over a UTC time axis — [Gantt diagrams](/guides/gantt-diagrams/) |
| `quadrantChart` | Points on a two-axis grid of four labelled quadrants — [Quadrant charts](/guides/quadrant-charts/) |

Any other header returns `E003`.

## CLI

```sh
cargo install --locked --git https://github.com/fractalboxdev/merlion merlion-cli
echo 'flowchart LR
  a[Source] --> b{Valid?} -->|yes| c[Render]' | merlion render > diagram.svg
merlion render docs/page.md -o out/      # every ```mermaid block of a Markdown file
merlion check diagram.mmd --fix          # apply the parser's repairs to the file
merlion render diagram.mmd --json        # {svg, outline, diagnostics, fuel_used, error}
```

The first render writes this diagram:

```mermaid
flowchart LR
  a[Source] --> b{Valid?} -->|yes| c[Render]
```

- Re-rendering onto an existing output file uses it as the layout hint, so nodes keep their positions across edits ([Stable layout](/guides/stable-layout/)); `--no-hint` lays out from scratch.
- A Markdown input renders every ```` ```mermaid ```` block; block `n` of `page.md` lands in `out/page-n.svg`.
- `--font embed` inlines an Inter subset for standalone files; the default, `link`, expects the page to load `merlion-font.css` ([Theming](/guides/theming/#fonts)).
- Exit codes: `0` rendered, `1` failed, `2` usage error, `3` input over a limit ([Diagnostics](/guides/diagnostics/)).

## Stylesheet

```sh
merlion css site.css -o site.compiled.css  # page CSS: literal values, fixed selector shapes
merlion render d.mmd --css site.css --theme dark -o d.svg  # bake one theme into a standalone SVG
```

A stylesheet is a CSS subset that sets `--merlion-*` tokens for themes and roles. A page links only the compiled CSS; a standalone SVG carries the theme's literals baked in, so GitHub image embeds and librsvg draw it too. [Roles and stylesheets](/guides/roles-and-stylesheets/) covers the subset, and [the stylesheet flow](/how-it-works/stylesheet/) shows the compile and bake paths.

## WebAssembly

```sh
npm install @fractalboxdev/merlion-wasm
```

```js
import { readFileSync } from "node:fs";
import { initSync, render } from "@fractalboxdev/merlion-wasm";

initSync(readFileSync(new URL(import.meta.resolve("@fractalboxdev/merlion-wasm/merlion-node.wasm"))));
const { svg, diagnostics } = render("flowchart LR\n  a --> b\n", { width: 640, idPrefix: "d1" });
```

In a browser, `await init()` fetches `merlion.wasm` next to the module. `render` is synchronous after initialisation and bounded by fuel, not by a clock; for source the page does not control, run it in a Web Worker through the package's `worker.js`. Options and result shapes are in the package's `index.d.ts`, the JavaScript contract every package follows. The [playground](/playground/) runs this module in the page. In a checkout of the repository, `sh packages/merlion-wasm/scripts/build-wasm.sh` builds `merlion.wasm` in place, and the workspace links every package.

## rehype

```sh
npm install @fractalboxdev/merlion-rehype @fractalboxdev/merlion-wasm
```

```js
import { unified } from "unified";
import remarkParse from "remark-parse";
import remarkRehype from "remark-rehype";
import rehypeStringify from "rehype-stringify";
import rehypeMerlion from "@fractalboxdev/merlion-rehype";

const html = await unified()
  .use(remarkParse)
  .use(remarkRehype)
  .use(rehypeMerlion, { width: 720, cacheDir: ".merlion", fontCss: true })
  .use(rehypeStringify, { allowDangerousHtml: true })
  .process("```mermaid\nflowchart LR\n  a --> b\n```\n");
```

Each ```` ```mermaid ```` block becomes a `<figure>` holding the inline SVG inside `<merlion-view>`, a `<figcaption>` with the diagram's title when the source gives one, and the source in a collapsed `<details>`. A block that fails to parse stays a code block and its diagnostics land on the vfile. `width=<px>` after the language in the fence (```` ```mermaid width=1600 ````) sets that block's container width. `cacheDir` keeps each block's previous render as its layout hint; the stored SVG is never inlined. With `stylesheet: "diagram.css"` the plugin compiles the stylesheet once per build and exposes the page CSS as `file.data.merlion.css`. With `playground: "/playground/"` each figure also gets an **Edit in playground** link beside its source; the URL fragment carries the source and the block's width ([playground links](/reference/specs/integrations/#playground-links)).

## Astro

```sh
npm install @fractalboxdev/merlion-astro @fractalboxdev/merlion-rehype @fractalboxdev/merlion-themes @fractalboxdev/merlion-view @fractalboxdev/merlion-wasm
```

The integration's peers are the rehype plugin, the themes and the viewer, and the plugin's peer is the WebAssembly module, each at exactly the same version, so the five install together.

```js
// astro.config.mjs
import { defineConfig } from "astro/config";
import merlion from "@fractalboxdev/merlion-astro";

export default defineConfig({
  integrations: [merlion({ stylesheet: "src/styles/diagrams.css" })],
});
```

The integration registers the plugin with the configured Markdown processor: Astro 7's default Sätteri processor and `unified()` both get it at the front of their plugin list, so it claims mermaid blocks before a code highlighter such as Starlight's Expressive Code; Astro 5 and 6 read `markdown.rehypePlugins`. It imports `merlion-themes.css` and `merlion-font.css` on every page, compiles `stylesheet` once per build and imports the result after the theme tokens, and loads `<merlion-view>` only on pages that contain a diagram. Diagnostics go to the Astro logger with the Markdown file's line and column.

`.mdx` pages work the same way: `@astrojs/mdx` inherits the plugin from `markdown.rehypePlugins`. Passing `rehypePlugins` to `mdx()` replaces that inherited list, so a config that sets it lists `rehypeMerlion` itself: `mdx({ rehypePlugins: [[rehypeMerlion, { fontCss: true }], ...] })`.

This site is built that way. `docs/astro.config.mjs` registers the integration after Starlight with `stylesheet: "src/styles/diagrams.css"`, which maps Merlion's roles onto Starlight's colours, and `playground: "/playground/"`, which links each diagram to the [playground](/playground/); every diagram on the site, [the specs](/reference/specs/) included, is a ```` ```mermaid ```` block rendered at build time.

## Next

- [Theming](/guides/theming/): tokens, `data-theme`, per-container variables.
- [Roles and stylesheets](/guides/roles-and-stylesheets/): classes as roles, the stylesheet subset.
- [State diagrams](/guides/state-diagrams/): the `stateDiagram-v2` syntax, its diagnostics, theming and interaction.
- [Gantt diagrams](/guides/gantt-diagrams/): schedules, dependencies, milestones and deterministic dates.
- [Quadrant charts](/guides/quadrant-charts/): points on four labelled quadrants, styles and theme colours.
- [Charts](/guides/charts/): data charts from a `merlion-chart/1` JSON spec: bars, lines, areas, dots, ranges, candlesticks, waterfalls, box plots, histograms and stacks on band, linear, time and log axes, with values kept exactly as written.
- [Rings](/guides/rings/): a flowchart cycle drawn as a ring, for flywheels and loops.
- [Layer maps](/guides/layer-maps/): zones of ordered rows of cards in aligned columns, from a `merlion-layer-map/1` JSON spec.
- [Architecture maps](/guides/architecture-maps/): reference architectures with stage columns, nested zones, icons, routed flows and highlighted-path views, from a `merlion-architecture/1` JSON spec.
- [The viewer](/guides/viewer/): pan, zoom and fullscreen for any SVG; pinning and keyboard traversal for diagrams; a crosshair, legend toggle, brush and linked hover for charts.
- [How it works](/how-it-works/architecture/): the pipeline and every layout phase, drawn by Merlion.
