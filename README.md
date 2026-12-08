# Merlion

Merlion renders Mermaid flowcharts, sequence, state and Gantt diagrams, quadrant charts, and data charts and layer maps from JSON specs, to static, themeable, accessible SVG. The core (`crates/merlion-render`) is a `no_std` Rust library with zero dependencies; the same code runs as the `merlion` CLI and as a WebAssembly module, and native and WASM output are byte-identical. Labels are `<text>`, colours are CSS custom properties, so light, dark and custom themes switch with CSS alone, and every SVG carries `role="img"`, a `<title>` and a generated `<desc>`. The output is safe to inline without a sanitiser.

Documentation: <https://merlion.fractalbox.dev/> (source in [docs/](docs/)). Design and contracts: [specs/](specs/README.md).

## Guarantees

| Property | Contract |
|---|---|
| Output | One self-contained SVG per diagram: labels are `<text>`, colours are CSS custom properties over presentation-attribute defaults, with `role="img"`, `<title>` and a generated `<desc>` |
| Safety | The SVG can be inlined without a sanitiser even when the source or the stylesheet is untrusted: no scripts, no source or stylesheet CSS text, no selectors that reach the host page |
| Theming | Light, dark and custom themes switch by CSS alone; there is no re-render. One stylesheet themes roles and `classDef` colours on the page and, baked, in standalone SVG |
| Runtime | Renders without a DOM or a browser; server and browser output are byte-identical for the same source, options and layout hint |
| Dependencies | 0 runtime crates and 0 runtime npm packages |
| Stability | Given the previous render as a layout hint, nodes that keep their layer across an edit keep their order and move at most `stability` (default 2) positions; the hint is dropped when fewer than half the nodes survive |
| Fit | Layout takes the container width as an input; automatic orientation keeps the source direction when it fits and tries the other orientation before wrapping. `direction: "source"` fixes the direction |

## Status

Pre-1.0 ([roadmap](specs/roadmap.md)). Flowcharts, sequence diagrams, state diagrams, [Gantt schedules](docs/src/content/docs/guides/gantt-diagrams.md) and [quadrant charts](docs/src/content/docs/guides/quadrant-charts.md); any other header returns `E003`. A flowchart cycle that makes up a whole subgraph, or a whole group of connected nodes, is drawn as a [ring](docs/src/content/docs/guides/rings.md). [Charts](docs/src/content/docs/guides/charts.md) render from a `merlion-chart/1` JSON spec ([specs/chart.md](specs/chart.md)); inside `<merlion-view>` they get a crosshair readout, a legend toggle, a brush event and linked crosshairs ([specs/chart-interaction.md](specs/chart-interaction.md)). [Layer maps](docs/src/content/docs/guides/layer-maps.md) — zones of ordered rows of cards in aligned columns — render from a `merlion-layer-map/1` JSON spec ([specs/layer-map.md](specs/layer-map.md)). [Architecture maps](docs/src/content/docs/guides/architecture-maps.md) — stage columns of nested zones and icon items, with flows routed through the gutters and highlighted-path views — render from a `merlion-architecture/1` JSON spec ([specs/architecture-map.md](specs/architecture-map.md)). The npm packages publish to npm as `@fractalboxdev/merlion-*` ([releases](specs/supply-chain.md#releases)). Over the 390 flowcharts of the mermaid 12.0.0 corpus, Merlion renders 384, fits 98.2% of them in 720 px (mermaid-dagre 81.0%, mermaid-elk 82.3%) and moves surviving nodes less after a one-line edit than either (mean 0.054, p95 0.253), per [bench/results/2026-09-22-round2.md](bench/results/2026-09-22-round2.md) at commit `5392e69`.

| Package | Path |
|---|---|
| `merlion-render` (core) | `crates/merlion-render` |
| `merlion` CLI | `crates/merlion-cli` |
| `@fractalboxdev/merlion-wasm` | `crates/merlion-wasm`, `packages/merlion-wasm` |
| `@fractalboxdev/merlion-rehype` | `packages/merlion-rehype` |
| `@fractalboxdev/merlion-astro` | `packages/merlion-astro` |
| `@fractalboxdev/merlion-view` (`<merlion-view>` pan and zoom) | `packages/merlion-view` |
| `@fractalboxdev/merlion-themes` | `packages/merlion-themes` |

## Quick start

The same commands, with what each produces, are in [Getting started](docs/src/content/docs/getting-started.md).

### CLI

```sh
cargo install --locked --git https://github.com/fractalboxdev/merlion merlion-cli
echo 'flowchart LR
  a[Source] --> b{Valid?} -->|yes| c[Render]' | merlion render > diagram.svg
merlion render docs/page.md -o out/      # every ```mermaid block of a Markdown file
merlion check diagram.mmd --fix          # apply the parser's repairs to the file
merlion render diagram.mmd --json        # {svg, outline, diagnostics, fuel_used, error}
```

Re-rendering onto an existing output file uses it as the layout hint, so nodes keep their positions across edits. `--font embed` inlines an Inter subset for standalone files. Exit codes: `0` rendered, `1` failed, `2` usage error, `3` input over a limit.

Diagrams are coloured by default: decisions take `warn`, stores `store`, terminals `ok`, and each top-level subgraph the next series tint; `--no-auto-tone` draws everything neutral. Roles given with `class` or `:::` and one compiled stylesheet colour the rest ([roles and stylesheets](https://merlion.fractalbox.dev/guides/roles-and-stylesheets/)).

### Stylesheet

```sh
merlion css site.css -o site.compiled.css  # page CSS: literal values, fixed selector shapes
merlion render d.mmd --css site.css --theme dark -o d.svg  # bake one theme into a standalone SVG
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

### rehype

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

### Astro

```sh
npm install @fractalboxdev/merlion-astro @fractalboxdev/merlion-rehype @fractalboxdev/merlion-themes @fractalboxdev/merlion-view @fractalboxdev/merlion-wasm
```

```js
// astro.config.mjs
import { defineConfig } from "astro/config";
import merlion from "@fractalboxdev/merlion-astro";

export default defineConfig({
  integrations: [merlion({ stylesheet: "src/styles/diagrams.css" })],
});
```

The docs site in [docs/](docs/) is an Astro Starlight site built this way: every diagram on it, including the ones in [specs/](specs/README.md), is a ```` ```mermaid ```` block rendered by Merlion at build time.

## Tests

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

sh packages/merlion-wasm/scripts/build-wasm.sh
pnpm install --ignore-scripts
pnpm test                                               # every JS package over the built merlion.wasm, and README/docs alignment
```

## Docs site

```sh
sh packages/merlion-wasm/scripts/build-wasm.sh
pnpm install --frozen-lockfile --ignore-scripts
pnpm --filter docs dev                                  # http://localhost:4321/
pnpm --filter docs build                                # docs/dist/
pnpm --filter docs run deploy                           # build, then wrangler deploy to Cloudflare Workers
```

`docs/scripts/prepare.mjs` runs before every dev server and build: it copies `merlion.wasm` and its glue into `docs/public/` for the playground generates the gallery pages from the test fixtures and the benchmark corpus, renders the landing page's tiles listed in `docs/src/gallery/landing.json` and the examples that open each format guide, listed in `docs/src/gallery/guides.json`, charts, layer maps and architecture maps included. A guide's ```` ```json ```` block that holds a whole chart, layer map or architecture map spec is drawn above the spec when the site builds. Deploying by hand needs `pnpm --filter docs exec wrangler login` or `CLOUDFLARE_API_TOKEN` (Account → Workers Scripts:Edit) with `CLOUDFLARE_ACCOUNT_ID`.

For automatic deployment, connect this repository to the `merlion-docs` Worker in Settings → Builds using these [Workers Builds settings](https://developers.cloudflare.com/workers/ci-cd/builds/configuration/):

| Setting | Value |
|---|---|
| Production branch | `main` |
| Root directory | `docs` (contains `wrangler.jsonc`) |
| Build command | `sh ../scripts/cf-build.sh` |
| Deploy command | `pnpm exec wrangler deploy` |
| Preview command (enable non-production branch builds) | `pnpm exec wrangler versions upload` |
| Build variable `NODE_VERSION` | `22` (matches GitHub CI; Astro requires ≥22.12) |
| Build variable `PNPM_VERSION` | `10.14.0` (matches `packageManager`) |
| Build variable `SKIP_DEPENDENCY_INSTALL` | `true` |

The build script runs from the repository root, installs the Rust toolchain and WASM target pinned in `rust-toolchain.toml`, compiles `merlion.wasm`, installs the workspace with `--frozen-lockfile --ignore-scripts`, and builds `docs/dist`. [Skipping Cloudflare's automatic dependency install](https://developers.cloudflare.com/workers/ci-cd/builds/build-image/#skip-dependency-install) keeps installation under the script's control. Workers Builds supplies deployment credentials through its build connection; GitHub CI builds and dry-runs the Worker without deployment credentials. Production builds deploy on pushes to `main`; other branches upload a version for review without changing production traffic.

## Benchmark and determinism

The harness in [bench/](bench/README.md) scores Merlion against mermaid (dagre and ELK) on crossings, bends, stress, fit, compatibility and stability ([specs/benchmark.md](specs/benchmark.md)).

```sh
cargo build --release -p merlion-cli
cd bench
pnpm install --ignore-workspace
pnpm bench run --renderers merlion,mermaid-dagre,mermaid-elk
pnpm bench report
pnpm bench determinism [--corpus <name>] [--font link|embed|system]   # CLI --batch vs WASM, byte for byte
pnpm bench authoring generate --provider claude-cli --model <m>       # record one model's answers
pnpm bench authoring score                                            # Mermaid against SVG, same diagrams
```

`pnpm bench determinism` renders a corpus with `merlion render --batch` and through the WASM module and fails on any difference. Nine corpora: `compat`, `compat-sequence`, `compat-state`, `compat-gantt` and `compat-quadrant` from the Mermaid sources, plus `sequence`, `state`, `gantt` and `quadrant`, the core's own fixtures. CI runs every corpus in all three font modes.

`pnpm bench authoring` measures the premise the project rests on: that a model asked for a diagram should write Mermaid rather than SVG. Eighteen diagrams stated in prose beside the graph each one means are asked of a model in both formats, under the same readability requirement, and the answers are scored on cost, validity, fidelity to the declared graph and whether the labels fit — the last measured in Chromium, because text advance is the quantity a model writing SVG cannot compute ([specs/benchmark.md](specs/benchmark.md#authoring), evidence in [specs/research/llm-authoring.md](specs/research/llm-authoring.md)).

Two models are recorded. Writing SVG instead of Mermaid costs both of them about **nine times the source** (9.5× for `claude-sonnet-5`, 9.2× for `google/gemma-4-31b`), and, where the provider counts one completion rather than a whole agentic run, **13× the output tokens**. Fidelity moves the other way with model size: the frontier model keeps every edge right in both formats and loses only node fidelity in SVG (0.918 against 1.000), while `google/gemma-4-31b`, run locally, loses 0.088 of edge fidelity in Mermaid and 0.130 in SVG, and leaves 24 of 253 labels outside their shapes against Sonnet's 1 of 257. Stating a graph degrades gently as the model shrinks; placing geometry degrades faster, which is the case for the renderer, per [bench/results/2026-09-24-authoring.md](bench/results/2026-09-24-authoring.md).

## Licence

MIT. The embedded Inter subset is under the SIL Open Font License 1.1; see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) and [specs/licensing.md](specs/licensing.md).
