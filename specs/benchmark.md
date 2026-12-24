# Benchmark

The benchmark measures how closely Merlion matches Mermaid, how readable and stable the layouts are, and how much work each render takes.

## Authoring

The [authoring benchmark](../bench/results/2026-09-24-authoring.md) compares two ways to draw [18 flowcharts](../bench/corpus/authoring/tasks.json). Each model gets the same description twice.

- **Mermaid** — The model writes the graph. Merlion lays it out.
- **Standalone SVG** — The model writes the graph and positions every element.

Merlion also renders JSON specs for [charts](chart.md), [layer maps](layer-map.md) and [architecture maps](architecture-map.md). These formats fall outside the flowchart comparison. For JSON output, `merlion render diagram.mmd --json` writes one object with `svg`, `outline`, `diagnostics`, `fuel_used` and `error`.

| Measure | What the score means |
|---|---|
| Cost | Source bytes and output tokens per diagram. The report separates reasoning tokens when available. |
| Validity | A Mermaid answer counts if Merlion renders it. A standalone SVG answer counts if it contains an opening `<svg` tag, even if Chromium fails to measure it. The report checks Mermaid 12.0.0 acceptance separately. |
| Fidelity | Node and edge F1 against the reference graph, matching nodes by label. The scorer checks edge labels separately. |
| Legibility | Chromium measures label overflow, overlapping shapes and clipping outside the SVG `viewBox`. The report counts unmeasurable drawings separately. |

The scorer reads the graph from Merlion's SVG data attributes. For standalone SVG, it infers the graph from shapes, text and paths. The **reader ceiling** measures how accurately that inference recovers known graphs from Merlion's reference drawings.

Run `pnpm bench authoring score` from `bench/` to [rescore recorded answers](../bench/README.md#authoring-mermaid-or-svg) without calling a model.

## Baselines

Mermaid 12.0.0 runs in headless Chromium. Dagre provides the compatibility reference. ELK provides a second layout for comparison. The [stylesheet parity test](../bench/README.md#stylesheet-parity) also checks SVG output with librsvg.

## Corpora

The [compatibility corpora](../bench/README.md#corpora) come from Mermaid's MIT-licensed examples, documentation and tests. Extraction decodes HTML entities as the browser does.

| Corpus | Inputs | What must match |
|---|---:|---|
| `compat` | 390 flowcharts | Node labels, edge count and nonempty edge labels |
| `compat-sequence` | 216 sequence diagrams | Participants, message count, message labels and notes |
| `compat-state` | 117 state diagrams | State labels, counts of pseudo-states and transitions, transition labels and notes |
| `compat-gantt` | 64 Gantt charts | Task order, dates, flags, sections, visible marks and time scale |
| `compat-quadrant` | 24 quadrant charts | Titles, labels, placement, point coordinates and explicit styles |

Flowchart compatibility ignores whitespace and counts duplicate labels. A match alone does not verify edge endpoints. CI requires at least 90% compatibility on the full Gantt corpus and 95% on the full quadrant corpus.

The `edits` corpus contains 106 pairs of flowcharts. Each edit adds a node, adds or removes an edge, or renames a label.

## Metrics

| Measure | What the benchmark records |
|---|---|
| Layout | Total crossings, maximum crossings on one edge, bends, edge length, area, label overlaps and edges through other labels |
| Stress | How closely distances between nodes in the drawing match shortest paths in the graph |
| Fit | Aspect ratio and share of drawings at most 720 px wide |
| Stability | Mean and p95 movement of surviving nodes as a fraction of the original drawing's diagonal. Merlion uses the previous SVG as a layout hint. |
| Speed | Median and p95 render time, plus Merlion's fuel usage per diagram |
| Determinism | Native and both WebAssembly builds (`bench determinism`; `bench run` checks the browser module) must produce identical SVG bytes or both fail for each input in each font mode (`link`, `embed`, `system`). |
| Stylesheet parity | SVGs with embedded styles, presentation attributes alone and librsvg output must match the Chromium reference with linked CSS. |

The [benchmark harness](../bench/README.md#metrics) defines the formulas, tolerances and checks for each diagram type.

## Comparing two builds

Run this command from `bench/` with the two result files.

```sh
pnpm bench compare --base results/base.json --candidate results/candidate.json
```

The report compares `compat` and `edits` separately. It counts increases, ties and decreases in total crossings, maximum crossings per edge and fuel. It lists new render failures and diagrams whose [maximum crossings per edge](adr/0029-local-crossing-minimisation.md#criteria) rose. The p95 render time excludes edits because their timings include process startup.

## Reader preference

[ADR-0007](adr/0007-reader-panel.md) proposes a blind comparison with at least 20 readers. Readers choose the clearer drawing and answer reachability questions. The proposed report includes win rates with 95% confidence intervals, response times and accuracy.

## Output

From `bench/`, `pnpm bench run` writes `results/<date>-<commit>.json`. `pnpm bench report --input results/<date>-<commit>.json` writes the Markdown summary beside it. [Recorded reports](../bench/results/) include per-diagram failures.
