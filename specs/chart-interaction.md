# Chart interaction

`@fractalboxdev/merlion-view/interact-chart` makes a `merlion-chart/1` SVG inside `<merlion-view>` interactive:

- a crosshair reads out every series at one `x`;
- a tap on a legend key hides or shows that series;
- a drag across a `time`, `linear` or `log` x axis reports the range in data units;
- charts that share a `link` attribute move their crosshairs together;
- on a donut or pie, pointing at a slice reads out its value and share ([Arcs](#arcs));
- on a heatmap, pointing at a cell reads out its row, column and value, and marks the value on the scale ([Heatmaps](#heatmaps)).
- on small multiples, a crosshair per panel reads out that panel's entries at one key ([Facets](#facets)).

Interaction is presentation only. The viewer never re-renders. Every class, element and attribute it adds to the SVG is removed when it clears, so `svg.outerHTML` after clearing equals its value before the first interaction. A host that wants the brushed range drawn re-renders the chart with that `domain` itself ([Brush](#brush)).

The module reads the plot box, the axis types and the `x` domain from the chart's root ([chart.md § SVG](chart.md#svg)). It reads values and series from the `data-merlion-*` attributes of items and points, and positions from their geometry. [ADR-0015](adr/0015-chart-interaction.md) records why the root carries the scale.

## Loading

- `<merlion-view>` imports `./interact-chart.js` the first time it adopts an SVG with the classes `merlion` and `merlion-chart`. It imports `./interact.js` for any other Merlion SVG ([viewer.md](viewer.md#interaction)). `interactive="off"` runs neither module. `import "@fractalboxdev/merlion-view/interact-chart"` loads the chart module eagerly.
- The chart module activates for an SVG whose root carries `data-merlion-plot` and `data-merlion-axes` with valid values. For an arc chart, whose root carries `data-merlion-total` in their place ([chart.md § SVG](chart.md#svg)), it imports `./interact-arc.js` and activates that instead, so a page of axis charts never fetches the arc module. For a heatmap, whose root carries `data-merlion-fill-type`, it imports `./interact-cell.js` and activates that instead, so a page of other charts never fetches the heatmap module. For small multiples, whose root carries `data-merlion-facet` in place of `data-merlion-plot`, it imports `./interact-facet.js` and activates that instead, so a page of single-plot charts never fetches the facet module. Any other chart SVG still gets pan, zoom and fullscreen, but no chart interaction. `interact.js` never activates on a chart SVG.
- The model is built the first time it is needed while the SVG is rendered: the first pointer move over the host, key press, tap or linked move. Building it reads each entry's bounding box once, so it costs O(E) for E entries. Adopting an SVG reads only the root's attributes. An SVG that is not rendered (inside an element with `display: none`, such as a closed tab, where every bounding box is empty) builds no model and shows no crosshair; it builds one on the first move after it is rendered.
- A late extension registration does not restart the module on hosts already on the page, so the crosshair, the hidden series and the brush survive another module loading.

## Model

| Term | Definition |
|---|---|
| Plot box `P` | `data-merlion-plot` = `{x} {y} {w} {h}`, in viewBox units |
| Index axis | `y` when `data-merlion-axes` names `y` as `band`, else `x`. The guide is perpendicular to it: vertical for `x`, horizontal for `y` |
| Entry | Each item of a `bar` or `dot` mark (`.merlion-chart-bar > .merlion-chart-item`, `.merlion-chart-dot > .merlion-chart-item`), and each `.merlion-chart-point` of a `line` or `area` mark |
| Key of an entry | The text of its index-axis attribute: `data-merlion-x`, or `data-merlion-y` for index axis `y` |
| Value of an entry | The text of the other position attribute (`data-merlion-y`, or `data-merlion-x` for index axis `y`), followed by ` – {y2}` when the entry carries `data-merlion-y2`, and by ` ({share})` when it carries `data-merlion-share`, as a segment of a normalised stack does ([chart.md § Normalised stacks](chart.md#normalised-stacks)): `98 (31.4%)`, and by `, size {size}` when it carries `data-merlion-size`, as a bubble does ([chart.md § Bubbles](chart.md#bubbles)): `36.5, size 31.9` |
| Series of an entry | `data-merlion-series` of the entry, or of the item that holds the point; absent for a mark without `series` |
| Key position | The midpoint, along the index axis, of the union of the bounding boxes of the key's visible entries. A category's bars sit centred on the category, and points and dots sit on it, so on a `band` axis this is the category centre and on a continuous axis it is the circle centre |
| Keys | The distinct keys with at least one visible entry, ordered by position |

- Items of `interval`, `rule` and `span` marks are not entries. They stay drawn under the guide, and the readout never names them.
- A `waterfall` mark's group also carries `merlion-chart-bar` ([chart.md § SVG](chart.md#svg)), so each waterfall bar is an entry, keyed by its category and valued by its change as written. Its running sum is in `data-merlion-sum`, which the readout does not show, and its connectors are not entries.
- A bubble, a dot with `size`, is a dot entry, keyed by its `x` value. The readout shows its series, `y` and size, not its label, which its `<title>` carries. The size legend's circles are not entries and never light.
- A `boxplot` mark's group also carries `merlion-chart-bar` ([chart.md § SVG](chart.md#svg)), so each box is an entry, keyed by its category and valued by its median as printed, followed by ` ({q1} – {q3})` from `data-merlion-q1` and `data-merlion-q3`: `22.6 (17.7 – 28.35)`. Its other statistics are in the box's `<title>` and attributes, which the readout does not show. Its outliers sit inside the box's item, so a hidden series hides them with the box, and they are not entries.
- A `histogram` mark's group also carries `merlion-chart-bar`, so each bin is an entry, keyed by its range as printed, `[a, b)` or `[a, b]`, and valued by its count. A bin with no value is an entry too, at its bin's centre. The readout is the range and `■ {count}`.
- Every attribute value is used as text, exactly as written. The readout shows `-2.40` for a value written `"-2.40"`.

## Crosshair

- With a mouse or pen pointer inside `P`, the crosshair moves to the key whose position is nearest the pointer along the index axis. On a tie it takes the key earlier in order. Pointer coordinates map to viewBox units through the SVG's screen transform, so the snap holds at every zoom level and in fullscreen.
- Moving the pointer out of `P`, or out of the host, hides a crosshair the pointer placed. It does not hide one the keyboard placed.
- A tap inside `P` moves the crosshair to the nearest key and keeps it there when the pointer leaves, so a touch pointer shows it with a tap. A tap outside `P` that is not on a legend key hides the crosshair.
- While it shows, a `<line class="merlion-chart-guide">` appended to the SVG runs across `P` at the key's position. Every visible entry of the key has the class `merlion-lit`. A lit point's hit circle fills with its series colour, so the point the readout names is visible.
- **Readout.** The base popover (`host.tip`, [interaction.md § Placement](interaction.md#placement)) anchors to the guide, so it sits beside a vertical guide and below or above a horizontal one. It is built with `textContent`:
  - the heading, in bold, is the key's text;
  - then one row per visible entry of the key, in document order. A row is a swatch `■` in the entry's computed `color`, then `{series}: {value}`, or `{value}` when the entry has no series. Rows with the same colour and text show once, so a line drawn with dots on its points reads out once.
- The readout is `aria-hidden` like every popover. A keyboard move announces it through the live region (`host.say`) as the key, then each row's text after `. `. Pointer moves and linked moves announce nothing.

## Keyboard

`<merlion-view>` stays the single tab stop. The module handles `keydown` on the host in the capture phase when no modifier key is held. It calls `preventDefault` on every key it consumes, so the base viewer skips those keys ([viewer.md § Extension hook](viewer.md#extension-hook)).

| Key, host focused | Action |
|---|---|
| `ArrowRight`, `ArrowDown` | Move the crosshair to the next key; from none, to the first. Wraps from the last to the first |
| `ArrowLeft`, `ArrowUp` | Move it to the previous key; from none, to the last. Wraps |
| `1`–`8` | Toggle the series of the n-th legend key; with fewer than n keys, the key is not consumed |
| `Esc` | Hide the crosshair and clear the brush; with neither shown, the key passes to the base viewer, which closes fullscreen |
| `Shift` + arrow keys, `+`, `-`, `0`, `Tab` | Unchanged: pan, zoom, reset, leave the chart |

## Legend

- A tap on a `.merlion-chart-key` toggles its series, named by the key's `data-merlion-series`. So does a digit key ([Keyboard](#keyboard)).
- While a series is hidden:
  - every element inside a `.merlion-chart-mark` or the `.merlion-chart-labels` group whose own `data-merlion-series` names it has the class `merlion-hidden` (`display: none`). This covers a line's or area's points and an item's label;
  - its legend key has the class `merlion-chart-off` (opacity 0.4) and stays a tap target.
- Each toggle announces `{series} hidden` or `{series} shown` through the live region.
- Axes, domains, grid lines, stack positions and stack totals stay as rendered. A stacked bar with a hidden series keeps a gap where its segment was, and its total stays the sum of every series, as the outline prints it. A normalised stack keeps its shares of the whole stack: hiding a series rescales nothing.
- Hidden entries leave the readout. A key whose entries are all hidden leaves the keys, and a crosshair on it hides.
- While any series is hidden, the host has `data-merlion-hidden`, so the base viewer shows **Show all**. Clicking it (`merlion-show-all`) shows every series.

## Arcs

A donut or pie has no axes, so it has no plot box, crosshair or brush. Each slice (`.merlion-chart-arc > .merlion-chart-item`) is an entry and a key of its own: a series names one slice only ([chart.md § Arcs](chart.md#arcs)).

- **Pointer.** With a mouse or pen pointer on a slice, on a label or leader carrying its `data-merlion-series`, or on its legend key, that slice is lit: it has the class `merlion-lit`, and the host has `data-merlion-state`, under which every other slice dims to `var(--merlion-dim-opacity, .35)`. Moving the pointer off them, or out of the host, clears a slice the pointer lit.
- **Tap.** A tap on a slice or its label lights the slice and keeps it lit when the pointer leaves, so a touch pointer shows it with a tap. A tap on a legend key toggles the series ([Legend](#legend)). A tap anywhere else clears the slice.
- **Readout.** The base popover anchors to the lit slice. Its heading, in bold, is the slice's `data-merlion-series`; one row follows: a swatch `■` in the slice's computed `color`, then `{data-merlion-theta} ({data-merlion-share})`, each as written: `■ 10.8 (10.8%)`.
- **Keyboard.** The keys of [Keyboard](#keyboard) apply, with slices for keys: `ArrowRight` and `ArrowDown` walk the visible slices in document order, which is clockwise from 12 o'clock, and wrap; `ArrowLeft` and `ArrowUp` walk back. A keyboard move announces `{series}. {value} ({share})` through the live region. `Esc` clears the lit slice, or passes to the base viewer when none is lit. Digits toggle series.
- **Legend.** As for axis charts: a hidden series' slice, label and leader take `merlion-hidden`, its key `merlion-chart-off`, and **Show all** restores them. The other slices keep their angles and shares, so a hidden slice leaves a gap in the ring, as a hidden stack segment does. A lit slice that is hidden clears with its readout.
- An arc chart joins no `link` group and dispatches no `merlion-brush`.

## Heatmaps

A heatmap's two axes are both `band` and it has no series, so it has no crosshair, brush or legend toggle. Each cell (`.merlion-chart-cell > .merlion-chart-item`) is an entry and a key of its own: one `x` and `y` name one cell only ([chart.md § Heatmaps](chart.md#heatmaps)).

- **Pointer.** With a mouse or pen pointer on a cell or its label, that cell is lit: it has the class `merlion-lit`, under which its tile draws a 2 px outline in the foreground colour, and the host has `data-merlion-state`. The other cells keep their shades, so the lit cell can be compared with its neighbours. Moving the pointer off every cell, or out of the host, clears a cell the pointer lit.
- **Tap.** A tap on a cell lights it and keeps it lit when the pointer leaves, so a touch pointer shows it with a tap. A tap anywhere else clears it.
- **Readout.** The base popover anchors to the lit cell. Its heading, in bold, is `{data-merlion-y} · {data-merlion-x}`; one row follows with `data-merlion-fill` as written: `2020 · Mar` over `-12.4`.
- **Scale.** While a cell is lit, a `<line class="merlion-chart-guide">` crosses the legend's strip 2 viewBox units beyond each edge, at `x + (v − min) / (max − min) × w` of the strip, with `v`, `min` and `max` from `data-merlion-fill` and `data-merlion-fill-domain` read as numbers and the position clamped to the strip. The strip shades linearly across the domain, so the line meets the strip where its shade matches the cell. A domain whose ends are equal shades the strip in one shade, the cells' own, and places the line at the strip's centre.
- **Keyboard.** `ArrowRight` and `ArrowLeft` walk the lit cell's row, and `ArrowDown` and `ArrowUp` its column, in document order, wrapping at each end and skipping pairs with no cell. With no cell lit, `ArrowRight` or `ArrowDown` lights the first cell and `ArrowLeft` or `ArrowUp` the last. Every arrow key announces `{y} · {x}: {value}` through the live region, including one that stays on the lit cell, such as `ArrowDown` in a column of one cell. `Esc` clears the lit cell, or passes to the base viewer when none is lit.
- A heatmap joins no `link` group and dispatches no `merlion-brush`. Its legend is a scale, not a list of series, so it hides nothing and the digit keys do nothing.

## Facets

Small multiples ([chart.md § Facets](chart.md#facets)) draw one plot per panel: each `.merlion-chart-panel` group carries its value in `data-merlion-panel` and its plot box in `data-merlion-plot`. Within each panel, entries, keys and key positions follow [Model](#model), with the panel's plot box as `P` and the root's `data-merlion-axes` for the index axis.

- **Pointer.** With a mouse or pen pointer inside a panel's plot box, the crosshair moves to that panel's key nearest the pointer along the index axis; on a tie it takes the key earlier in order. Moving the pointer out of every plot box, between panels, over a panel's title or out of the host, hides a crosshair the pointer placed. Pointer coordinates map to viewBox units as for one plot.
- **Tap.** A tap inside a plot box moves the crosshair to the nearest key there and keeps it when the pointer leaves. A tap on a legend key toggles its series; a tap anywhere else hides the crosshair.
- **Guide and readout.** While it shows, one `<line class="merlion-chart-guide">`, appended to the panel's group, runs across the panel's plot box at the key's position, and every visible entry of the key in that panel has `merlion-lit`. The readout's heading is `{panel} · {key}`, with the panel's value as written; its rows follow [Crosshair](#crosshair) for the panel's entries only.
- **Keyboard.** The keys of [Keyboard](#keyboard) walk one list: the first panel's keys in order of position, then the next panel's, in panel order. `ArrowRight` and `ArrowDown` move to the next key, from a panel's last key to the next panel's first, and wrap from the last panel to the first; `ArrowLeft` and `ArrowUp` move back. A keyboard move announces `{panel} · {key}`, then each row's text after `. `. `Esc` hides the crosshair, or passes to the base viewer when none shows. Digits toggle series.
- **Legend.** As for one plot ([Legend](#legend)): a series hides in every panel at once, its key dims, the readout drops its entries, and a key whose entries are all hidden leaves the list. Each key moves to the middle of its visible entries, and each panel's keys are ordered again by position, so the walk keeps to the axis. **Show all** restores `svg.outerHTML` byte for byte.
- Small multiples join no `link` group and have no brush: a key or a range in one panel names no place in another panel's rows. A plot drag pans when the view is zoomed in, as on any SVG. Pan, zoom and fullscreen are the base viewer's.

## Brush

- A brush is available when `data-merlion-axes` names `x` as `linear`, `log` or `time` and the root carries a valid `data-merlion-x-domain`. A `log` domain is valid when both ends are above zero.
- A drag brushes when all of these hold:
  - it is a primary mouse or pen drag with no modifier key;
  - it starts inside `P` and not on `<text>`;
  - the drawing fits the box (the host has no `pannable` attribute).
- On a pannable drawing a drag pans, as for diagrams. A touch pointer never brushes: one finger scrolls the page or pans.
- The pointer-down of a brush prevents its default action, so the drag selects no text, and focuses the host. Once the pointer has moved 4 CSS px from where it went down, a `<rect class="merlion-chart-brush">` appended to the SVG spans `P`'s height between the two `x` positions, clamped to `P`.
- On release, the brushed range `[a, b]` (`a < b`, in viewBox units) converts to data units through the `x` domain `[d0, d1]`: `v(p) = d0 + (p − P.x) / P.w × (d1 − d0)`, or on a `log` axis `v(p) = 10^(lg d0 + (p − P.x) / P.w × (lg d1 − lg d0))` with `lg = log₁₀`. A position past `P` counts as `P`'s nearer edge.
  - On a `linear` axis, `from` and `to` are numbers with `k` decimals: the decimals of one viewBox unit, `k = clamp(⌈−log₁₀((d1 − d0) / P.w)⌉, 0, 20)`. A domain of 0–100 over 600 units gives `k = 1`.
  - On a `log` axis, `from` and `to` are numbers above zero with `g` significant digits: the digits one viewBox unit resolves. One unit spans `u = (lg d1 − lg d0) / P.w` decades, which multiplies a value by `10^u`, and `g = clamp(1 + ⌈−log₁₀(10^u − 1)⌉, 1, 17)`. A domain of 10 to 10,000,000 over 600 units gives `u = 0.01` and `g = 3`.
  - On a `linear` or `log` axis, `from` rounds down and `to` rounds up at that precision, so the range holds every value the brush covers: 16.67 to 33.33 reports 16.6 to 33.4. A value within 10⁻¹⁴ of its own magnitude from a rounding step takes that step, so float error never widens a range. An end at or past `P`'s edge reports that end of `data-merlion-x-domain` exactly: a brush to the right edge of a domain ending at 316.2 reports `to: 316.2`, not 316.
  - On a `time` axis, `from` and `to` are instants as `YYYY-MM-DDTHH:MM:SSZ` strings, rounded to the nearest second.
- After the conversion, the host dispatches a `merlion-brush` `CustomEvent` that bubbles and is composed, with `detail: { from, to }`. These are the forms an `x.domain` accepts ([chart.md § Axes](chart.md#axes)), so a host may re-render with `"domain": [from, to]`. The rect stays drawn.
- If `from` equals `to` after rounding, or the pointer is cancelled, no event is dispatched and the previous brush, if any, stays drawn.
- A tap inside `P` or `Esc` clears an existing brush and dispatches `merlion-brush` with `detail: null`. A new brush replaces the old one with a single event carrying the new range.

## Linked hover

- Charts whose hosts have the same non-empty `link` attribute form a group. Values are compared as exact strings. A host without `link` belongs to no group.
- When the crosshair of a chart in a group moves by pointer, tap or keyboard, every other chart in the group moves its crosshair to the source key, as follows:
  - **`band` index axis:** to the key with the same text, or hides when it has none.
  - **Continuous index axis:** reads the source key's text as a number (`linear`), `log₁₀` of a number above zero (`log`), or a UTC instant (`time`), and moves to its own key nearest that reading, so on a `log` axis the nearest in decades. It hides when the text does not read on its axis, or the reading lies outside its `x` domain on an `x` index axis. A histogram's keys are ranges, which read as no number: a histogram follows no source, and its own keys move no follower.
- When the source's crosshair hides, every follower's crosshair hides. So does removing the source chart while its crosshair shows.
- A chart propagates only a crosshair placed on it. A legend toggle on a chart propagates only when it hides the key that chart's own crosshair was on; a chart with no crosshair, or one placed by a linked move, moves nothing.
- A follower draws its guide, lit entries and readout. It announces nothing and does not propagate the move.
- The group is read at each move, so changing `link` takes effect on the next move.

## Rendering

The module changes only class tokens on SVG elements and attributes on the host, and appends the guide and the brush rect while they show. Each is removed when it clears:

| Where | Token or element | Meaning |
|---|---|---|
| Host | `data-merlion-interactive` | The module is active |
| Host | `data-merlion-state` | The crosshair shows |
| Host | `data-merlion-hidden` | A series is hidden; the base shows **Show all** |
| Entries of the crosshair's key, the lit slice or the lit cell | class `merlion-lit` | Read out |
| Elements of a hidden series | class `merlion-hidden` | Not drawn |
| Legend key of a hidden series | class `merlion-chart-off` | Dimmed |
| SVG | `<line class="merlion-chart-guide">` | The crosshair |
| Heatmap legend | `<line class="merlion-chart-guide">` | The lit cell's value on the scale |
| SVG | `<rect class="merlion-chart-brush">` | The brushed range |

The rules live in the base element's light-DOM sheet (`MerlionView.style`), which applies under a CSP without `'unsafe-inline'`:

```css
[data-merlion-interactive] .merlion-chart-key{cursor:pointer}
.merlion-hidden{display:none}
.merlion-chart-off{opacity:.4}
.merlion-chart-guide,.merlion-chart-brush{pointer-events:none;vector-effect:non-scaling-stroke}
.merlion-chart-guide{stroke:var(--merlion-fg,#1f2328);stroke-opacity:.5}
.merlion-chart-brush{fill:var(--merlion-highlight,var(--merlion-accent,#0969da));fill-opacity:.12;stroke:var(--merlion-highlight,var(--merlion-accent,#0969da));stroke-opacity:.6}
.merlion-chart-point.merlion-lit>circle{fill:currentColor;stroke:var(--merlion-bg,#fff);stroke-width:2}
```

The arc module adds one rule to the same sheet when it loads:

```css
[data-merlion-state] .merlion-chart-arc>.merlion-chart-item:not(.merlion-lit){opacity:var(--merlion-dim-opacity,.35)}
```

The heatmap module adds two rules when it loads:

```css
.merlion-chart-cell>.merlion-lit>rect{stroke:var(--merlion-fg,#1f2328);stroke-width:2;vector-effect:non-scaling-stroke}
.merlion-chart-scale>.merlion-chart-guide{stroke-opacity:1}
```

- The guide and the brush rect take no pointer events, so the items' native `<title>` tooltips and the snap keep working under them.
- A lit point keeps its series colour from its item's `color`. Bars and dots are not restyled; the guide marks their category.
- The guide and the brush rect keep a 1 px stroke at every zoom level (`vector-effect: non-scaling-stroke`).

## Security

- The module adds no markup from chart text. It creates elements with `createElement` and `createElementNS` and fills them with `textContent`. Attribute values are compared as strings and parsed as numbers. They are never interpolated into a selector, a style or markup.
- The module makes no request and reads no URL. It writes only:
  - class tokens on the SVG's elements, and the guide and brush rect, which it removes;
  - the host's attributes;
  - the base element's popover and live region;
  - the shared light-DOM sheet;
  - `merlion-brush` events, whose `detail` holds only numbers, strings or `null`.

## Performance and budgets

| Item | Budget |
|---|---|
| `@fractalboxdev/merlion-view/interact-chart`, minified + gzip | ≤ 4 KB, enforced by `scripts/size.mjs`. Every axis chart form reads out through this module, so each one that adds a readout term adds to it, and it loads the arc, heatmap and facet modules |
| Its arc module, loaded only for an arc chart | ≤ 1.25 KB, enforced by the same script |
| Its heatmap module, loaded only for a heatmap | ≤ 1.25 KB, enforced by the same script |
| Its facet module, loaded only for small multiples | ≤ 1.25 KB, enforced by the same script. It imports the pure logic in `interact-chart-model.js` and the crosshair's readout, legend and hit-test helpers in `interact-chart-dom.js`, both of which the chart module has already loaded and counts, so the script counts the facet module's own bytes only |
| Model | Built once per adopted SVG on first use, O(E) bounding-box reads for E entries |
| Per pointer move | One screen-transform read, a binary search over the key positions cached when the keys change, class changes on the previous and the new key's entries, one popover placement |
| Per linked move | The same, in each follower |

## Determinism

The render is unchanged as a function: the root's chart attributes depend on the spec and the target width only, and native and WASM output stay byte-identical. Interaction state never reaches the SVG's bytes, the outline or the chart id.

## Testing

**Unit (`node --test`, no DOM), on `interact-chart-model.js`, which names no DOM API; the DOM side shared with the facet module lives in `interact-chart-dom.js`:**

- the nearest-key search: empty, one key, ties, and pointer positions before the first key and after the last;
- the keyboard walk: from no key in either direction, and wrapping at both ends;
- the conversion from viewBox units to data units: the `k` rule at domain spans from 0.001 to 10⁹, the `g` rule and the conversion in decades on a `log` axis, rounding a `time` range to whole seconds, and the ISO form;
- reading values on a `log` axis as `log₁₀`, and rejecting zero, negative values and a domain end at or below zero;
- reading each `time` value form (`YYYY`, `YYYY-MM`, `YYYY-MM-DD`, `YYYY-MM-DDTHH:MM[:SS]Z`) as a UTC instant;
- linked matching: exact text on `band`, the nearest key on a continuous axis, in decades on a `log` axis, and a value outside the domain or not a number;
- a histogram's bin ranges, which neither find a key nor are found;
- parsing the root attributes, where a missing or malformed value leaves the module inactive;
- a key's position as the middle of its entries, and the hit test of a plot box, edges included;
- the model's source naming no DOM API.

**Acceptance (Playwright, headless Chromium, chart fixtures rendered by `merlion render --chart` and inlined in `<merlion-view>`):**

- On a line chart with a `time` x axis, hovering at a point's `x` shows one guide and a readout. The readout's heading and rows equal the points' `data-merlion-x` and `{series}: {data-merlion-y}`.
- On grouped bars, hovering anywhere in a category's step shows that category. On bars with a `band` y axis, the guide is horizontal.
- On `normalize-revenue-mix`, `normalize-market-share` and `normalize-survey`, the readout rows equal `{series}: {value} ({data-merlion-share})`, and on `normalize-survey` the first key reads out and announces each answer's count and share.
- On `bubble-software`, on a linear `x` axis, and `bubble-countries`, on a log `x` axis, the readout rows equal `{series}: {y}, size {data-merlion-size}`. On `bubble-software`, `ArrowRight` reads out and announces `3.6. Infrastructure: 22.9, size 31.9`, and no circle of the size legend is lit.
- `ArrowRight` walks the keys in order and announces each readout. `Esc` hides the crosshair, and a second `Esc` in fullscreen closes the dialog.
- A tap on a legend key hides exactly the elements carrying its series and dims the key. **Show all** restores `svg.outerHTML` byte for byte. Digit `2` toggles the second series.
- A drag across a `time` axis dispatches one `merlion-brush` whose range matches the dragged positions to one second. A tap then dispatches `detail: null`. Zoomed in, the same drag pans and dispatches nothing.
- A drag across the `log` x axis of `log-scatter` dispatches numbers whose `log₁₀` lies within two viewBox units, in decades, of the dragged positions.
- Two charts with the same `link` mirror the crosshair. A third with another `link` value does not move.
- After every interaction is cleared, `svg.outerHTML` equals its value before the first one.
- On `arc-ownership`, an axis chart page fetches no arc module and the donut page does. Pointing inside a slice reads out its series and `■ {value} ({share})`, lights it alone and dims the other slices to 0.35; its legend key and its outside label light it too; leaving the host clears it. A tap keeps it lit after the pointer leaves, and a tap in the hole clears it. The arrow keys walk the slices clockwise with wrapping and announce each, and `Esc` clears without panning.
- On `arc-budget`, a legend key hides exactly the elements carrying its series and clears the lit slice; the walk skips the hidden slice; digit `2` toggles the second series; **Show all** restores `svg.outerHTML` byte for byte.
- On `histogram-deal-sizes` and `histogram-returns`, pointing at a bin reads out its range and count. On `histogram-latency`, the arrow keys walk every bin in edge order, empty bins included, each readout is the range and `■ {count}`; linked with dots on a linear `x` axis whose keys lie inside its domain, neither chart's crosshair moves the other's.
- On `waterfall-revenue` and the horizontal `waterfall-budget`, pointing at each category reads out its bar's change as written. On `waterfall-ebitda` and `waterfall-budget`, the arrow keys walk the bars in row order with wrapping, each readout is the category and `■ {change}`, one bar is lit at a time, and no connector is lit; `Esc` restores `svg.outerHTML` byte for byte.
- On `boxplot-salaries`, `boxplot-multiples` and the horizontal `boxplot-latency`, pointing at each category reads out each box's median and quartiles as `{median} ({q1} – {q3})`. On `boxplot-salaries` and `boxplot-latency`, the arrow keys walk the categories with wrapping, each readout is the category and `■ {median} ({q1} – {q3})` per box, with `{series}: ` before the median, each move announces the readout, only boxes are lit, and `Esc` restores `svg.outerHTML` byte for byte. On `boxplot-latency`, digit `2` hides the `p95` boxes with their outliers, the readout shows only `p50`, and a second `2` restores `svg.outerHTML` byte for byte.
- On `cell-returns`, an axis chart page fetches no heatmap module and the heatmap page does. Pointing at a cell reads out `{y} · {x}` and its value, outlines that cell alone, and marks the strip at the value's place; its label lights it too; leaving the host clears it and restores `svg.outerHTML`. A tap keeps it lit after the pointer leaves, and a tap off every cell clears it.
- On `cell-retention`, the arrow keys walk a row and a column with wrapping, stay on a column of one cell and announce it again there, and announce each cell; `Esc` clears without panning and restores `svg.outerHTML`.
- On a heatmap whose every value equals its diverging midpoint, pointing at a cell places the strip's line at the strip's centre.
- On `facet-revenue-regions`, a single-plot chart page fetches no facet module and the faceted page does. Pointing at a key in a panel draws one guide, inside that panel's group, across that panel's plot box at the key, and reads out `{panel} · {key}` and the panel's value; between panels or over a title the crosshair hides and `svg.outerHTML` is restored. A tap keeps the key after the pointer leaves, and a tap off every plot clears it.
- On a faceted dot chart where hiding a series moves a key past its neighbour, the arrow keys walk each panel's keys in order along the axis after the series hides.
- On `time-lines`, a pointer move that stays on the lit key builds no array: the search runs over the cached key positions.
- On the horizontal `facet-channel-years`, the arrow keys walk the first panel's keys, cross into the second panel and wrap at both ends, announcing `{panel} · {key}` and each row; digit `2` hides one series in both panels and drops it from the readout; **Show all** restores `svg.outerHTML`; fullscreen keeps the crosshair, and zoom and `Shift` + arrow keys move the drawing.

TODO(owner): run axe-core over the acceptance pages once it is recorded in [licensing.md](licensing.md), as [interaction.md](interaction.md#testing) also requires.

## Out of scope

- A brush on `y` or on a `band` axis, and zooming to the brushed range inside the viewer.
- A crosshair on `interval`, `rule` and `span` marks.
- Streaming data, canvas rendering and editing.
- Focusing legend keys one by one with `Tab`.
- A brush or linked hover on small multiples, and a key that moves the crosshair to the same key in the next panel.
- Selecting a heatmap row or column, or a range of cells. The digit keys toggle series instead, and the host stays the single tab stop.
