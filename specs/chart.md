# Charts

`render_chart` draws a data chart from a `merlion-chart/1` JSON spec: rows of values and the marks that draw them. Output follows the shared SVG contract ([svg-output.md](svg-output.md)): one self-contained SVG, labels as `<text>`, colours as CSS custom properties, `role="img"` with `<title>` and `<desc>`, no script, and byte-identical bytes from the native core and WASM. A chart is not Mermaid source; [ADR-0012](adr/0012-chart-spec.md) records why charts take JSON. Mermaid's own `xychart` header stays on the compatibility roadmap ([roadmap.md](roadmap.md)).

## Input

- The input is one UTF-8 JSON document (RFC 8259) of at most `limits.input_bytes` (1 MiB); a larger one fails with `E004`.
- Nesting deeper than `limits.nesting` (64) fails with `E020`.
- An object with more than 64 members, or an array with more than 10,000 items, fails with `E020` before the excess value is read. Schema-specific limits also apply.
- Invalid JSON fails with `E020` at the byte where reading stopped. A duplicate member name in one object fails with `E020`.
- A member the spec does not define fails with `E021` naming its JSON Pointer path (`/marks/0/colour`), so a misspelt member never draws a different chart.
- Every spec error carries its line, column and byte span in the input.

## Spec

| Member | Type | Required | Meaning |
|---|---|---|---|
| `chart` | the number `1` | yes | Format version |
| `title` | string, 1–200 characters | yes | The chart's accessible name, written into `<title>`. The chart draws no visible title: the host page draws the figure's frame (number, title, source, notes) as text it can wrap and select |
| `description` | string, at most 2,000 characters | no | Replaces the generated `<desc>` |
| `x`, `y` | axis object | yes, except in an arc chart | The two axes ([Axes](#axes)). An arc chart has none ([Arcs](#arcs)) |
| `data` | array of 1–10,000 row objects | yes | Each row maps at most 64 field names to a string, a number or `null` |
| `marks` | array of 1–16 mark objects | yes | Drawn in array order, except that `span` marks draw first ([Marks](#marks)) |
| `series` | `{ "domain": [...] }` | no | Series names in colour order, 1–8 of them |
| `legend` | boolean | no | Default: drawn when two or more series are drawn, and always in an arc chart and a heatmap |
| `height` | number, 120–2,000 | no | Total SVG height in px for a chart whose `y` axis is not `band`; a band `y` axis sets the height from its categories, and an arc chart from its ring |
| `fill` | fill scale object | no | Only in a heatmap: how cell values map to shades ([Heatmaps](#heatmaps)) |
| `facet` | facet object | no | Small multiples: one panel per value of a field, every panel on the chart's scales ([Facets](#facets)). Not in an arc chart or a heatmap, and not with `height` |

## Axes

| Member | Applies to | Meaning |
|---|---|---|
| `type` | all | `"band"` (categories), `"linear"` (numbers), `"log"` (numbers above zero on a logarithmic scale, [Log axes](#log-axes)) or `"time"` (UTC instants) |
| `label` | all | Axis title, at most 80 characters. The `y` title sits above the plot at the left edge; the `x` title sits below the tick labels, ending at the plot's right edge, or starting at the left margin when the plot is narrower than the title ([Layout](#layout)) |
| `domain` | all | Band: the categories in drawing order, 1–500, each once. Linear, log or time: `[min, max]` with `min` below `max` |
| `zero` | linear | `true` includes zero in the computed domain |
| `format` | linear, log | `{ "decimals": 0–6, "prefix": ≤ 8 chars, "suffix": ≤ 8 chars, "group": boolean }` for tick labels; `group` (default `true`) separates thousands with `,` |
| `format` | time | A D3 time format string the Gantt axis accepts ([gantt.md](gantt.md#directives-and-configuration)), such as `"%b %Y"` |

- `x` and `y` must not both be `band`, except in a heatmap ([Heatmaps](#heatmaps)), and must not both be `time` (`E021`).
- Without `domain`, a linear axis spans the values drawn on it, widened to whole tick steps; a log axis spans whole decades ([Log axes](#log-axes)); a time axis spans the values drawn on it exactly. A single value widens to ±1, or ±10% of a nonzero value; a single instant widens to ±1 day.
- A time axis that a candlestick draws on extends half the candle spacing, rounded up to a whole second, beyond its domain, computed or authored, at each end ([Candlesticks](#candlesticks)). With an authored domain, the drawn axis then runs past the authored ends; values are still checked against the authored domain, so the padding never rejects a value. A host that renders again with the drawn domain (`data-merlion-x-domain`) as an authored one sees it padded again.
- A linear `x` axis that a histogram draws on spans its first bin edge to its last, without widening; with an authored domain, the drawn axis runs out to the edges around the authored ends ([Histograms](#histograms)).
- With `domain`, every value drawn on the axis must lie inside it, or the chart fails with `E022`. A chart never clips a mark.
- An authored value domain for a bar or a waterfall, or the `y` domain for an area without `y2`, must include zero (`E022`).
- A band axis without `domain` lists categories in order of first appearance: marks in array order, rows in array order.

## Values

| Axis | A value is | Rejected with `E022` |
|---|---|---|
| Linear | A JSON number, or a string matching `-?[0-9]+(\.[0-9]+)?` | `"6,538.76"`, `"1e3"`, `"+1"`, `" 1"`, `"n/a"`, `"5%"` |
| Log | A linear value greater than zero | Every value a linear axis rejects, and `0`, `"0.00"`, `-2.5` |
| Time | A string: `YYYY`, `YYYY-MM`, `YYYY-MM-DD` or `YYYY-MM-DDTHH:MM[:SS]Z`, read as UTC | A JSON number, an impossible date, a time without `Z` |
| Band | A string, or a number's text as written | — |

- Every drawn item keeps the exact text its values were written as. The SVG carries it in `data-merlion-*` attributes and the outline prints it, so `"-2.40"` stays `-2.40` and a reader can check each mark against its row.
- Linear values must be representable as finite IEEE 754 binary64 numbers, including subnormal values. A nonzero value that rounds to zero, or a value that rounds to infinity, fails with `E022` before layout.
- A mark that names a field no row has fails with `E021`.
- A row whose field is missing or `null` for a mark is not drawn by that mark; the render adds one `I041` per mark with the count.

## Marks

| `type` | Members | Axes | Draws |
|---|---|---|---|
| `bar` | `x`, `y`; `series`, `label`, `tone`, `stack`, `total` | One `band`, one `linear` | A bar from zero to the value. The value axis always includes zero; `zero: false` on it fails with `E021`. Bars of several series in one category sit side by side in series order, or stack with `stack` ([Stacking](#stacking)) |
| `line` | `x`, `y`; `series`, `label`, `tone`, `dash` | `y` linear or log | One 2 px polyline per series through its rows in `x` order |
| `area` | `x`, `y`; `y2`, `series`, `tone`, `stack` | `y` linear, or log with `y2` | A filled region between `y` and `y2`, or between `y` and zero without `y2`, or one layer of a stack with `stack` |
| `dot` | `x`, `y`; `series`, `size`, `label`, `tone` | Any; with `size`, `x` and `y` linear, log or time | A circle of radius 4.5 px with a 1.5 px ring in the background colour; with `size`, a circle whose area is proportional to the size ([Bubbles](#bubbles)) |
| `interval` | `x`, `y`, and exactly one of `x2`, `y2`; `series`, `label`, `tone`, `thickness` | The `x2` or `y2` axis linear, log or time | A segment from the value to the second value, with round caps |
| `rule` | Exactly one of `x`, `y`; `text`, `tone`, `dash`, `thickness` | That axis linear, log or time | A line across the whole plot at the value |
| `span` | `x` and `x2`, or `y` and `y2`; `text` | That axis linear, log or time | A shaded band across the whole plot between the values |
| `candlestick` | `x`, `open`, `high`, `low`, `close`; `label` | `x` band or time, `y` linear | A wick from `low` to `high` and a body from `open` to `close` ([Candlesticks](#candlesticks)) |
| `waterfall` | `x`, `y`; `measure`, `label`, `total` | One `band`, one `linear` | One bar per row, each starting where the previous one ended, with totals from zero ([Waterfalls](#waterfalls)) |
| `histogram` | `x`; `bin`, `tone` | `x` linear, `y` linear | One bar per bin of `x` values, as tall as the number of rows in the bin ([Histograms](#histograms)) |
| `arc` | `theta`, `series`; `label`, `tone`, `inner`, `centre` | None | One ring of slices, one per row, each sized by its share of the total ([Arcs](#arcs)) |
| `cell` | `x`, `y`, `fill`; `label` | Both `band` | One cell per row, at its column and row, shaded by its `fill` value ([Heatmaps](#heatmaps)) |
| `boxplot` | `x`, `y`; `series`, `tone` | One `band`, one `linear` or `log` | One box per category, or per series in a category, summarising its rows' values as quartiles, whiskers and outliers ([Box plots](#box-plots)) |

- A position member (`x`, `y`, `x2`, `y2`, and a candlestick's `open`, `high`, `low`, `close`) is a field name, or `{ "value": … }` for a constant. A mark whose position members are all constants draws once; any field draws once per row.
- `series` is a field whose value names the item's series, or `{ "value": "<name>" }` naming one series for the whole mark. A mark with `series` must keep the default `tone`.
- `label` is a field; its value is drawn beside the item exactly as written. A bar labels outward from zero; an interval labels past its far end, to the right or above; a dot labels to the right, except that on a band `y` axis a dot at the low end of its row's dots and intervals labels to the left, so a dumbbell's labels sit outside its segment, and on a band `x` axis a dot in the first category labels to the left when a line has a point in that category, so a slope chart's labels sit outside its lines; a bubble labels beside its circle ([Bubbles](#bubbles)); a candlestick labels above its wick; a waterfall bar labels beyond its far end ([Waterfalls](#waterfalls)); a line labels its last point.
- When first-category dots label to the left, the band starts `max(0, (2nL − w) / (2n − 1))` px into the plot, where `n` is the number of categories, `w` the plot width and `L` the widest such label plus 9.5 px, so each label ends 5 px left of its dot and inside the plot. When that start is more than half the plot, the band starts at the plot's edge and those labels go to the right. Labels of close values in one category can still overlap.
- `tone` is `"series"` (default), `"neutral"` (the `line` role, for context marks) or `"accent"` (the `accent` role). On an arc, `tone` names a field instead, so each slice takes its own tone ([Arcs](#arcs)).
- `text` is the note of a rule or span, at most 80 characters. A rule's note wraps at 200 px, or at the chart's width inside its margins when that is narrower; in a faceted chart, at its panel's column ([Grid](#grid)). A rule across `x` writes its note in a one-line row above the plot, right of the line, or left of it when the right side is taken; a third note at the same place, or a note of more than one line, sits inside the plot at its top, moved left or right as far as needed to stay inside the margins or the panel's column. A rule across `y` writes its note above the line at the plot's right edge, wrapped to the plot's width. A span writes its note inside its top-left corner. Every note draws over a 3 px halo in the background colour, so it reads over any mark it crosses, such as the layers of a stacked area.
- `thickness` is the stroke width in px, 1–40. An interval defaults to 2 px when `neutral`, else 45% of the band width up to 12 px; a rule defaults to 1.25 px.
- A member a mark type does not accept fails with `E021`, as does a mark missing a required member.

## Stacking

`"stack": true` on a `bar` or an `area` stacks the mark's items: a stacked bar has one stack per category, a stacked area one per `x` value. Each stacked mark stacks only its own items. `"stack": "normalize"` stacks them the same way and scales each stack to 100% ([Normalised stacks](#normalised-stacks)).

- A stacked mark needs `series` (`E021` at `/marks/{i}/stack`). An area with `y2` cannot stack (`E021` at `/marks/{i}/stack`). `stack` on any other mark type fails with `E021`.
- Segments stack in series order ([Series and colour](#series-and-colour)). Values at or above zero stack up from zero and negative values stack down from zero, each side on its own.
- A segment runs from the sum of the values below it on its side to that sum plus its own value. Sums use exact decimal arithmetic on the values as written; a position is the correctly rounded binary64 value of its sum, so `0.1` and `0.2` end exactly on an authored bound of `0.3`. A sum beyond the finite binary64 range fails with `E022`.
- A stack holds one value per series. A second row of the same series at the same category or `x` fails with `E022` at that row.
- A stacked area needs every series it draws at every `x` that any of its series has. A missing point, from an absent row or a row the mark skips for a missing or `null` value, fails with `E022` naming the series and the first `x` it lacks. Write `0` where a series has nothing.
- Every segment keeps its own value: its `<title>`, its `data-merlion-*` attributes and its outline line carry the value as written, never a running sum.
- A computed value domain spans every stack. Every stack must lie inside an authored domain (`E022`, naming the stack and the sum it reaches). The zero rule of bars and areas without `y2` applies unchanged.
- A stacked bar takes its category's whole bar width. Segments next to each other in one stack are separated by a 2 px gap; the outermost segment on each side of zero has the rounded end and the others are square.
- A stacked area draws its layers in series order at 85% opacity, each outlined 1 px in the background colour, so the boundary between two layers shows.
- `"total": true` on a stacked bar writes each stack's total beyond the stack's end: the exact sum of all its values, both signs, in plain decimal notation with as many fractional digits as the mark's most precise value. Precision counts digits as written, including the exponent, so a value such as `0e-99` gives every total 99 fractional digits, and a total longer than the drawn-text limit fails with `E004`. A total at or above zero sits beyond the positive end, a negative total beyond the negative end. `total` without `stack: true` fails with `E021`; an area takes no `total`.
- A stacked bar takes no `label` (`E021` at `/marks/{i}/label`): its segments are too short to hold a label beside each, and their values are in the tooltips and the outline.
- `stack` other than `true`, `false` or `"normalize"` fails with `E021` at `/marks/{i}/stack`.

### Normalised stacks

`"stack": "normalize"` on a `bar` or an `area` draws each stack from 0 to 100% of its own total, so a segment's length is its value's share of the stack: a revenue mix by quarter, market share over time, survey answers by group. Every rule of [Stacking](#stacking) applies, except where this section states otherwise. [ADR-0021](adr/0021-normalised-stacks.md) records the choices.

```json
{
  "chart": 1,
  "title": "Cloud passed half of revenue in the second quarter of 2026",
  "x": { "type": "band" },
  "y": { "type": "linear", "label": "Share of revenue; total, $m, above each bar" },
  "data": [
    { "quarter": "Q4 2025", "segment": "Cloud", "revenue": "561.3" },
    { "quarter": "Q4 2025", "segment": "Licences", "revenue": "340.6" },
    { "quarter": "Q4 2025", "segment": "Other", "revenue": "387.7" },
    { "quarter": "Q2 2026", "segment": "Cloud", "revenue": "684.9" },
    { "quarter": "Q2 2026", "segment": "Licences", "revenue": "301.7" },
    { "quarter": "Q2 2026", "segment": "Other", "revenue": "374.4" }
  ],
  "marks": [{ "type": "bar", "x": "quarter", "y": "revenue", "series": "segment", "stack": "normalize", "total": true }]
}
```

- Shares exist only for parts at or above zero. A negative value fails with `E022` at its JSON path: `/data/{row}/{field}`, or `/marks/{i}/{x or y}/value` for a constant, reported once. A stack whose values sum to zero has no shares and fails with `E022` at the value of its first segment in series order.
- A stack's total is the exact sum of its values as written. A segment runs from the share of the values below it in series order to that share plus its own. Positions count in billionths of the total: each end is `10^9 × sum / total`, rounded half up from the exact ratio, and sits at that count divided by `10^7`, in percent, correctly rounded to binary64. Every stack starts at exactly 0 and ends at exactly 100, and neighbouring segments meet exactly. The ratio reads the 19 leading digits of the sum below a segment and of the total, and reads the rest only when the exact count lies within `2 × 10^-9` of a half, where the cut digits could decide the rounding.
- The value axis, `y`, or `x` for a bar on a band `y` axis, runs from 0 to 100. An authored `domain` there must be `[0, 100]`, compared exactly as written, so `[0, 1e2]` and `["0.0", "100.00"]` qualify; any other end fails with `E022` at `/{axis}/domain/{i}`. Ticks follow the linear rules ([Layout](#layout)) over 0 to 100.
- The axis takes the suffix `%` unless its `format` sets `suffix`: `"suffix": ""` drops it.
- Every other mark on that axis reads in percent: a `rule` at `{ "value": 50 }` draws at half. A value outside 0 to 100, or a plain stack that sums past 100, fails with `E022` naming the normalised mark (`/marks/{i}`).
- Each segment keeps its value as written in its `<title>`, its `data-merlion-*` attributes and the outline, and also carries its share. The `<title>` puts the share right after the value, on either axis: `Cloud: Q1 2025, 412.6 (34.4%)`, or on a horizontal bar `Raise a lot: 98 (31.4%), Banking`. The share is `100 × value / total` with one fractional digit, rounded half up from the exact ratio, then `%`, as for a slice ([Slices](#slices)). A value above zero whose share rounds to zero prints `<0.1%`; a zero value prints `0.0%` and draws an empty segment. Each share is rounded on its own, so the shares of a stack need not sum to `100.0%`.
- `"total": true` on a normalised bar writes the stack's absolute total, the exact sum as for a stacked bar, beyond its 100% end: above a vertical stack, right of a horizontal one. The totals read as the base of each stack's shares, such as revenue or a respondent count.

## Candlesticks

A `candlestick` mark draws one candle per row: a wick from `low` to `high` and a body from `open` to `close`.

- `x` must be on a `band` or `time` axis and the four values on a `linear` `y` axis; any other pair of axes fails with `E021` at `/marks/{i}`. A candlestick takes no `series` and no `tone` (`E021`): its direction sets its colour.
- `high` must be at or above `open` and `close`, and `low` must be at or below them. A value out of order fails with `E022` at its JSON path (`/data/{row}/{field}`, or `/marks/{i}/{member}/value` for a constant), naming the value it must bound.
- A candle rises when `close` is at or above `open`, and falls otherwise. The order check and the direction compare exact decimal values as written, so `"1"` is below `"1.00000000000000001"` and `"48.25"` equals `"48.250"`.
- A rising candle draws in the `ok` role (`--merlion-ok`) with a hollow body filled with the background colour; a falling candle draws in the `danger` role (`--merlion-danger`) with a solid body. The fill shows the direction without colour.
- The body is 60% of the spacing between candles, from 1 to 12 px wide, centred on the wick. The spacing is the category step on a band axis. On a time axis it is the distance between the two closest distinct instants of the chart's candles, or the domain's span when every candle sits at one instant, and the axis extends half the spacing, rounded up to a whole second, beyond its domain at each end, so the first and last bodies lie inside the plot and `data-merlion-x-domain` writes the drawn domain exactly.
- A body is at least 1 px tall: a doji, `open` equal to `close`, draws a body line centred on its value. The wick and the body outline are 1.25 px wide.
- `low` and `high` widen a computed `y` domain and must lie inside an authored one (`E022`); `open` and `close` lie between them.
- `label` writes its value above the wick, wrapped to the spacing less 4 px, from 24 to 160 px, and moved inward where it would cross the plot's left or right edge. The gutter above the plot holds the tallest candle label.
- A row missing any of the five values, or its `label`, is not drawn and counts toward the mark's `I041`.
- A candlestick adds no legend entry.

## Waterfalls

A `waterfall` mark draws a running sum one bar per row: a revenue bridge from one quarter to the next, a walk from EBITDA to net income, a budget-to-actual variance. Each bar starts where the previous one ended, and a total bar stands on zero. [ADR-0022](adr/0022-waterfall-mark.md) records why.

```json
{
  "chart": 1,
  "title": "Revenue rose 10.8% to $456.6m as new customers and expansion outran churn",
  "x": { "type": "band" },
  "y": { "type": "linear", "label": "Revenue ($m)" },
  "data": [
    { "step": "Q3 2026", "revenue": "412.0", "kind": "absolute" },
    { "step": "New customers", "revenue": "38.5", "note": "+38.5" },
    { "step": "Expansion", "revenue": "21.3", "note": "+21.3" },
    { "step": "Churn", "revenue": "-17.6", "note": "-17.6" },
    { "step": "Price", "revenue": "4.8", "note": "+4.8" },
    { "step": "FX", "revenue": "-2.4", "note": "-2.4" },
    { "step": "Q4 2026", "revenue": "456.6", "kind": "total" }
  ],
  "marks": [
    { "type": "waterfall", "x": "step", "y": "revenue", "measure": "kind", "label": "note", "total": true }
  ]
}
```

| Member | Required | Meaning |
|---|---|---|
| `x`, `y` | yes | Field names: each row's category on the band axis and its value on the linear axis |
| `measure` | no | A field whose value is `"relative"`, `"total"` or `"absolute"` in each row; a missing or `null` cell is `"relative"` |
| `label` | no | A field whose value is drawn beyond its bar's far end, exactly as written |
| `total` | no | `true` writes the sum of each total and absolute bar beyond its far end, in place of its label |

### Rows and sums

- One axis must be `band` and the other `linear`; any other pair fails with `E021` at `/marks/{i}`, a log value axis included. A band `x` axis draws the bars left to right, a band `y` axis top to bottom. `zero: false` on the value axis fails with `E021`.
- A waterfall takes no `series`, `tone` or `stack` (`E021`): each bar's role and direction set its colour. `x` and `y` are field names; `{ "value": … }` fails with `E021`.
- Every row is one bar, because skipping a bar would move every bar after it. A row whose category or value is missing or `null` fails with `E022` at `/data/{row}/{field}`, or at `/data/{row}` when the cell is missing; the one exception is a total's value. A waterfall adds no `I041`. A missing or `null` `label` cell draws no label.
- Bars draw in row order. Each row's category must come after the previous row's on the band axis. A repeated category, or an authored `domain` in another order, fails with `E022` at the row's category cell.
- The running sum starts at zero. Each row draws one bar and sets the running sum:

| `measure` | The bar runs from | to | The running sum becomes |
|---|---|---|---|
| `relative` | the running sum | the running sum plus the value | the running sum plus the value |
| `absolute` | zero | the value | the value |
| `total` | zero | the running sum | unchanged |

- A total's value is optional. Missing or `null`, the bar takes the running sum. Written, it must equal the running sum exactly, compared as decimals so `"456.6"` equals `"456.60"`, or it fails with `E022` at its cell, naming the sum.
- Sums use exact decimal arithmetic on the values as written, as a stack does ([Stacking](#stacking)); a position is the correctly rounded binary64 value of its sum. A sum beyond the finite binary64 range fails with `E022`.
- A sum prints in plain decimal notation with as many fractional digits as the mark's most precise value, a written total's value included.
- A computed value domain spans zero and every running sum. An authored one must include zero and every running sum; the first sum outside it fails with `E022`, naming the bar and the sum it reaches.

### Bars

- An increase, a `relative` value at or above zero, draws in the `ok` role as a hollow bar filled with the background colour. A decrease, a `relative` value below zero, draws in the `danger` role as a solid bar. A total or absolute bar draws solid in the neutral `line` role. The fill tells an increase from a decrease without colour, as a candle's body does ([Candlesticks](#candlesticks)), and a total or absolute bar stands on the zero line.
- A bar is 72% of its category step, at most 48 px on a vertical chart and 22 px on a horizontal one, and is centred on its category. Its stroke is 1.25 px wide and both ends are square. A bar shorter than 1 px draws 1 px long, centred between its ends.
- A 1 px connector in the `muted` role joins each bar to the next at the running sum between them, from the first bar's far side to the second bar's near side. No connector runs into an absolute bar, which does not start where the previous bar ended.
- A bar's far end is its end at the running sum after it: the top of a bar that runs up, the bottom of one that runs down, or right and left on a band `y` axis. A total or absolute bar runs from zero, so its far end is the one away from zero. A change of zero runs up.
- `label` writes its value 5 px beyond the far end. On a vertical chart it wraps to the category step less 4 px, from 24 to 160 px; on a horizontal chart, to 160 px. The gutter on each side of the plot holds the tallest or widest label on that side.
- `total` writes each total and absolute bar's sum beyond its far end, as a stack total sits ([Stacking](#stacking)).
- A waterfall adds no legend entry.
- A waterfall's value axis always spans zero, and a `total` sums every bar before it. A total of only some of the bars before it, stacked or grouped waterfall bars, and labels inside bars are out of scope.

## Box plots

A `boxplot` mark summarises each category's values as a box from the first to the third quartile, a line at the median, whiskers to the furthest values within 1.5 interquartile ranges of the box, and a ring for each value beyond them. Salary bands by level, valuation multiples by sector and response times by region are box plots. [ADR-0026](adr/0026-box-plot.md) records why the quartiles are type 7 and why every statistic is an exact decimal.

```json
{
  "chart": 1,
  "title": "Enterprise deals take twice as long to close as mid-market ones, 68.5 days against 34 at the median",
  "x": { "type": "band" },
  "y": { "type": "linear", "label": "Days from first meeting to signature" },
  "data": [
    { "segment": "SMB", "days": "14" },
    { "segment": "SMB", "days": "9" },
    { "segment": "SMB", "days": "21" },
    { "segment": "SMB", "days": "17" },
    { "segment": "SMB", "days": "12" },
    { "segment": "SMB", "days": "19" },
    { "segment": "SMB", "days": "58" },
    { "segment": "SMB", "days": "16" },
    { "segment": "Mid-market", "days": "31" },
    { "segment": "Mid-market", "days": "26" },
    { "segment": "Mid-market", "days": "38" },
    { "segment": "Mid-market", "days": "44" },
    { "segment": "Mid-market", "days": "29" },
    { "segment": "Mid-market", "days": "35" },
    { "segment": "Mid-market", "days": "41" },
    { "segment": "Mid-market", "days": "33" },
    { "segment": "Enterprise", "days": "62" },
    { "segment": "Enterprise", "days": "48" },
    { "segment": "Enterprise", "days": "95" },
    { "segment": "Enterprise", "days": "71" },
    { "segment": "Enterprise", "days": "57" },
    { "segment": "Enterprise", "days": "66" },
    { "segment": "Enterprise", "days": "84" },
    { "segment": "Enterprise", "days": "180" }
  ],
  "marks": [{ "type": "boxplot", "x": "segment", "y": "days" }]
}
```

| Member | Required | Meaning |
|---|---|---|
| `x`, `y` | yes | Field names: each row's category on the band axis and its value on the linear or log axis |
| `series` | no | A field whose value names the row's series; the rows of one category and one series form one box |
| `tone` | no | `"series"` (default), `"neutral"` or `"accent"`, as on other marks; only without `series` |

### Rows and boxes

- One axis must be `band` and the other `linear` or `log`; any other pair fails with `E021` at `/marks/{i}`. A band `x` axis draws vertical boxes left to right, a band `y` axis horizontal boxes top to bottom.
- `x` and `y` are field names; `{ "value": … }` fails with `E021`. A box plot takes no `label`, `stack` or `total` (`E021`): a box summarises many rows, so no one row's label belongs beside it.
- Each row with a category and a value is one value of its category's box, or with `series` of its category's and series' box. A row whose category or value is missing or `null` is not drawn and counts toward `I041`, as on other marks. A category with no value draws no box.
- A value must be a linear value ([Values](#values)), else `E022` at `/data/{row}/{field}`; on a log axis it must be above zero. Every value must lie inside an authored domain (`E022`), outliers included, since a chart never clips a mark.
- Boxes draw in category order, and within a category in series order.

### Statistics

- The `n` values of a box, sorted, are `x₀ … xₙ₋₁`. Quartile `k` of 1, 2 or 3 sits at `h = (n − 1) × k / 4`: it is `x⌊h⌋ + (h − ⌊h⌋) × (x⌊h⌋₊₁ − x⌊h⌋)`, the definition Hyndman and Fan call type 7 and the default of R's `quantile`, NumPy, pandas and Excel's `QUARTILE.INC`. The second quartile is the median; with an even `n` it is the exact mean of the two middle values. One value is every statistic of its box.
- The fences lie at `q1 − 1.5 × (q3 − q1)` and `q3 + 1.5 × (q3 − q1)`. The lower whisker ends at the least value at or above the lower fence, and the upper whisker at the greatest value at or below the upper fence. When that value lies inside the box, the whisker ends at the box's edge instead: values `0`, `10`, `10`, `10` have `q1 = 7.5`, the lower fence at `3.75` and no value between it and `7.5`, so the lower whisker ends at `7.5` and `0` is an outlier.
- Values below the lower fence or above the upper fence are outliers; a value on a fence is not.
- Statistics use exact decimal arithmetic on the values as written, as stacks and waterfalls do: values sort and compare as decimals, so `"48.25"` and `"48.250"` are equal, and a quartile's weights are quarters, so it has at most two more fractional digits than the values it lies between. A position is the correctly rounded binary64 value of its statistic.
- A statistic prints in plain decimal notation with the mark's precision, the most fractional digits any of the mark's values is written with, or more where its exact value needs them: values `"1.50"`, `"2"`, `"3"` and `"4"` print `q1` as `1.875` and the median as `2.50`. The minimum, the maximum and the whisker ends are values of the box and print with the same precision.

### Boxes

- A box's slot on the band axis is the slot of a bar: 72% of its category step, at most 48 px per series on a vertical chart and 22 px on a horizontal one. Boxes of several series in one category sit side by side in series order with a 2 px gap; a mark without `series` takes the whole slot. A chart that also draws bars gives bars and boxes the same slots.
- The box runs from `q1` to `q3` on the value axis, filled with its colour at 20% opacity under a 1.25 px outline of the colour. The median line crosses the box's full width at 2.5 px, twice the outline's width, so it stands apart from the box's edges without colour.
- A 1.25 px whisker runs from each box edge to its end, along the box's centre line, with a cap at the end half the box's width. A whisker that ends at the box's edge draws its cap on the edge.
- Each outlier is a ring of radius 3 px at its value on the box's centre line, filled with the background colour and stroked 1.25 px in the box's colour.
- A box plot adds no item labels. With `series`, the legend names each series, as for other marks.
- Precomputed statistics in place of rows, whisker rules other than 1.5 interquartile ranges, notches, jittered or swarmed values beside a box, and a box plot without a band axis are out of scope.

## Histograms

A `histogram` mark bins one value per row on a linear `x` axis and draws one bar per bin, as tall as the number of rows in the bin: deal sizes, request latencies, daily returns. Bins compare exact decimals, so a value written on an edge counts in the bin that starts there, at any length. [ADR-0025](adr/0025-histogram-mark.md) records why.

```json
{
  "chart": 1,
  "title": "Checkout API: the median request takes 48 ms, but 1 in 100 takes longer than 303 ms",
  "x": { "type": "linear", "label": "Latency (ms)" },
  "y": { "type": "linear", "label": "Requests" },
  "data": [
    { "request": 1, "ms": 41 },
    { "request": 2, "ms": 57 },
    { "request": 3, "ms": 303 }
  ],
  "marks": [
    { "type": "histogram", "x": "ms", "bin": { "step": 25 } },
    { "type": "rule", "x": { "value": 48 }, "text": "p50", "tone": "neutral" }
  ]
}
```

| Member | Required | Meaning |
|---|---|---|
| `x` | yes | A field name: each row's value, binned on the `x` axis |
| `bin` | no | An object with `step` and `anchor`, each a decimal string or number |
| `bin.step` | no | The width of every bin, above zero, with at most 19 significant digits. Without it, a nice step for ⌈log₂ n⌉ + 1 bins over `n` values (Sturges' rule), no finer than the values are written ([Bins](#bins)) |
| `bin.anchor` | no | A value that lies on an edge; defaults to `0` |
| `tone` | no | `"series"` (default), `"neutral"` or `"accent"`, as on every mark |

### Bins

- `x` must be `linear` and `y` `linear`; a log `x` axis, whose equal steps of value draw at unequal widths, and any other pair fail with `E021` at `/marks/{i}`. `zero: false` on `y` fails with `E021`.
- The `y` axis counts rows, which no other mark measures, so a chart with a histogram holds that one histogram and any `rule` and `span` marks. Any other mark, or a second histogram, fails with `E021` at `/marks/{j}`.
- A histogram takes `x`, `bin` and `tone` only; `y`, `series`, `label` and the other members fail with `E021`. `x` is a field name; `{ "value": … }` fails with `E021`. `bin` on another mark fails with `E021`.
- Each row's `x` cell is one value. A missing or `null` cell is not counted, with `I041`; a cell that is not a decimal fails with `E022` at `/data/{row}/{field}`.
- Edges lie at `anchor + k × step` for every integer `k`. The bins cover the authored `x` domain when there is one, else every value drawn on `x`: the histogram's values, the values of rules and spans across `x`, and zero with `zero: true`. The first edge is the greatest edge at or below the lowest of these, the last edge the least at or above the highest; equal values take one bin, from their edge to the next.
- A bin is `[a, b)`: it holds each value `v` with `a ≤ v < b`. The last bin is `[a, b]`, so it also holds its upper edge.
- `k` of the first and last edges comes from exact floor and ceiling division by the step, and each edge from exact decimal addition, as a stack's sums do ([Stacking](#stacking)). A value's bin is found by binary search over the edges, at most ⌈log₂ 201⌉ = 8 comparisons, each reading digits only until the first that differs, so a value never costs more than its own length per comparison.
- Without `step`, the step is the largest of three nice steps (1, 2 or 5 × 10^e):
  - the step for ⌈log₂ n⌉ + 1 bins over the extent, 1 bin for `n` ≤ 1, chosen as a linear axis's tick steps are ([Layout](#layout)), when the extent's ends differ as binary64 values;
  - one unit of the last written digit of the most precise value, so whole numbers take whole bins and `"2.50"` repeated takes `0.01`;
  - the least at or above four units in the last place of the extent's larger binary64 magnitude, and at or above 2⁻¹⁰²², so neighbouring edges round to distinct binary64 values: `100000000000000001` and `100000000000000003` take `100`.
- While the first or last edge of the default step lies past the finite binary64 range, the next finer nice step replaces it, down to the third bound: `1.5e308` and `1.79e308` take `1e306`. When none keeps both ends inside the range in at most 200 bins, the chart fails with `E022` at `/marks/{i}`; `bin.step` and `bin.anchor` then place the edges.
- An edge prints in plain decimal notation with as many fractional digits as the values of the step and the anchor have, so zeros written after the last nonzero digit add none: a step of `"0.5"` gives `-1.0`, `-0.5`, `0.0`, and an anchor of `0e-99999` adds no digit.
- `bin.step` at or below zero, or with more than 19 significant digits, fails with `E022` at `/marks/{i}/bin/step`; a `step` or `anchor` that is not a decimal fails with `E022` at its path. With `bin.step`, more than 200 bins fail with `E022` at `/marks/{i}/bin/step`, naming the count, as does an edge whose binary64 value does not exceed the previous edge's, so every bin has a width on the page. An edge past the finite binary64 range fails with `E022` at `/marks/{i}`, naming the end it lies beyond.
- An authored `x` domain must hold every value, compared as decimals: each value outside it fails with `E022` at its cell, and every one is reported.
- The `y` domain runs from zero to the largest count, and its ticks are whole numbers. An authored one must include zero, else `E022` at `/y/domain`; a count above it fails with `E022` at `/marks/{i}`, naming the bin.

### Bars

- The `x` axis runs from the first edge to the last, without widening. A bar covers its bin less 0.5 px at each side, so neighbouring bars stand 1 px apart and read as separate counts while the bins stay contiguous; a bin narrower than 2 px keeps half its width. A bar rises from zero to its count and both ends are square. A bin with no value is an item of zero height.
- Tick labels sit at edges. The labelled edges are those whose `k` is a multiple of the smallest stride of 1, 2, 5, 10, 20, 50, 100, 200 or 500 bins at which every label, moved inside the chart, keeps 8 px from the next and at most 64 are drawn; with no such stride, the first edge alone is labelled. Each label prints its edge text through the axis `format` and wraps at 200 px, breaking inside a number wider than that, as a linear axis's tick labels do; the row below the plot is as tall as the tallest edge label. Grid lines run from the labelled edges.
- A histogram adds no legend entry. Rules and spans draw as on any linear axis.

## Arcs

An `arc` mark draws how one whole divides among a few parts: an ownership split, a budget by category, a vote share. Each row is one slice of one ring, and each slice's angle is its value's share of the total. [ADR-0020](adr/0020-arc-mark.md) records why the ring is a mark in a chart without axes.

```json
{
  "chart": 1,
  "title": "Founders keep three quarters after the seed round",
  "data": [
    { "holder": "Founders", "pct": "77.8" },
    { "holder": "Lead investor", "pct": "10.8" },
    { "holder": "Employee pool", "pct": "8.6" },
    { "holder": "Angels", "pct": "2.8" }
  ],
  "marks": [{ "type": "arc", "theta": "pct", "series": "holder", "label": "pct", "centre": "77.8% founders" }]
}
```

| Member | Required | Meaning |
|---|---|---|
| `theta` | yes | The field holding each slice's value |
| `series` | yes | The field naming each slice's series |
| `label` | no | A field whose value is drawn beside its slice, exactly as written |
| `tone` | no | A field whose value is `"series"` or `"neutral"` in each row; a missing or `null` cell is `"series"`. A neutral slice draws in the `line` role, so a context slice such as "Other" or "Unissued" stays grey beside the subject |
| `inner` | no | The hole's radius as a share of the outer radius, from 0 to 0.9; default 0.6. `0` draws a pie |
| `centre` | no | Text drawn in the hole, at most 80 characters, written as given: a total or a headline |

### The chart

- A chart with an `arc` mark holds that one mark and no other. Any other mark, or a second arc, fails with `E021` at `/marks/{i}`.
- An arc chart has no axes. `x`, `y` or `height` on it fails with `E021` at its path.
- `theta`, `series`, `label` and `tone` are field names; `{ "value": … }` fails with `E021`. A field no row has fails with `E021`, as on every mark.
- `centre` with `inner: 0` fails with `E021` at `/marks/0/centre`: a pie has no hole to hold it.

### Slices

- Every row is a slice. Its `theta` value must be a linear value ([Values](#values)) above zero. Zero, a negative value, or a missing or `null` cell fails with `E022` at `/data/{row}/{field}`, or at `/data/{row}` when the cell is missing.
- Its `series` value names the slice: a string, or a number's text as written. A missing or `null` series fails with `E022`. Two rows of one series fail with `E022` at the second.
- Series order and colours follow [Series and colour](#series-and-colour): `series.domain` when given, else row order. A series outside the domain fails with `E022`, a ninth with `E023`. A slice takes `--merlion-series-{k}` for its series position `k`, or the `line` role when neutral. A neutral slice keeps its position, so making one slice neutral never recolours the others.
- A `tone` cell other than `"series"` or `"neutral"` fails with `E022`.
- Slices run clockwise from 12 o'clock in series order.
- The total is the exact sum of the values as written, as a stack sums ([Stacking](#stacking)), printed in plain decimal notation with as many fractional digits as the most precise value.
- Angles count in hundredths of a degree, 36,000 to the circle. Each slice but the largest takes `36000 × value / total`, rounded half up from the exact ratio, and at least 1. The largest slice, the first in series order among equal values, takes what the others leave, so the angles sum to exactly 360°.
- A slice's share is `100 × value / total` with one fractional digit, rounded half up from the exact ratio, followed by `%`: `77.8%`. A share that rounds to zero prints `<0.1%`. Each share is rounded on its own, so shares need not sum to `100.0%`.

### Geometry

- The legend sits above the ring, as on other charts, and lists every slice in series order; a neutral slice's swatch is grey. `legend: false` hides it.
- The ring's outer diameter is `clamp(round(0.45 × width), 120, 320)` px, reduced to the width left after an 8 px margin on each side and the label columns. The ring and its columns are centred across the chart as one group. The hole's radius is `inner` times the outer radius.
- Each slice is outlined 1 px in the background colour, so neighbouring slices separate in every theme.
- A label first tries its slice, centred at `max(0.62, (1 + inner) / 2)` of the outer radius: at the slice's middle angle, then at angles alternately after and before the middle in steps of 0.5°, staying inside the slice. It takes the first angle at which its box, grown 2 px on each side, lies inside the slice. An inside label draws with a 3 px halo in the background colour, so it reads on every series colour.
- A label that fits at no angle goes to a column beside the ring: right of the ring for a slice whose middle angle is below 180°, else left. Labels wrap to `clamp(0.22 × width, 48, 140)` px. Each column starts beyond the ring's widest point, so no label crosses the ring, and takes width only on its own side.
- In each column, labels keep their slices' order from top to bottom. Each label has an elbow 8 px beyond the ring at its slice's middle angle. Neighbouring elbows of a column keep 3 px apart in height: an elbow below 3 and 9 o'clock moves further out along its radius, away from the elbow above it, and an elbow above them moves out away from the elbow below it. An elbow moves at most 24 px further out, and never past the column's first lane.
- A label sits level with its elbow, and moves down only as far as it must to clear the label above it by 2 px.
- A leader joins each column label to its slice: a radial segment from 2 px outside the ring to the elbow, then a horizontal segment, then, for a label that moved down, a vertical segment and a horizontal one into the label. Each label in a column has its own vertical lane, the lanes 3 px apart and the topmost label's farthest from the ring, so leaders never cross the ring or each other.
- Columns take width from the ring, and a smaller ring can push another label out of its slice. Placement repeats until no further label leaves its slice.
- `centre` is drawn at the chart's `font_size`. It sits in the middle of the hole, wrapped to the widest width, in 4 px steps down from the hole's diameter less 4 px, at which no word breaks and its box, grown 2 px on each side, lies inside the hole. When no width fits, it sits below the ring and its labels, centred and wrapped to the chart's width less the margins.
- The chart's height holds the legend, the ring, its labels and the centre text, with an 8 px margin above and below.

## Heatmaps

A `cell` mark draws a matrix: one cell per pair of categories on two band axes, each shaded by its value. Cohort retention, a correlation matrix and returns by month and year are heatmaps. [ADR-0023](adr/0023-heatmap.md) records why the shade is an opacity of one theme role and why the scale's domain is computed exactly from the values as written.

```json
{
  "chart": 1,
  "title": "Only the dollar moved against equities",
  "x": { "type": "band" },
  "y": { "type": "band" },
  "fill": { "type": "diverging", "domain": [-1, 1], "label": "Correlation of monthly returns" },
  "data": [
    { "asset": "Equities", "versus": "Equities", "r": "1.00" },
    { "asset": "Equities", "versus": "US dollar", "r": "-0.38" },
    { "asset": "US dollar", "versus": "Equities", "r": "-0.38" },
    { "asset": "US dollar", "versus": "US dollar", "r": "1.00" }
  ],
  "marks": [{ "type": "cell", "x": "versus", "y": "asset", "fill": "r", "label": "r" }]
}
```

| Member | Required | Meaning |
|---|---|---|
| `x` | yes | The field naming each cell's column |
| `y` | yes | The field naming each cell's row |
| `fill` | yes | The field holding each cell's value, which sets its shade |
| `label` | no | A field whose value is drawn centred in its cell, exactly as written |

The chart's top-level `fill` object sets the scale:

| Member | Meaning |
|---|---|
| `type` | `"sequential"` (default): one role, from the lightest shade to the full colour. `"diverging"`: two roles, out from a midpoint in each direction |
| `domain` | `[min, max]`, two linear values ([Values](#values)) with `min` below `max`. Without it the domain is computed ([Shades](#shades)) |
| `mid` | Only with `"diverging"`: the midpoint, a linear value; default `0` |
| `label` | The scale's title, at most 80 characters, drawn above its strip |

### The chart

- A chart with a `cell` mark holds that one mark and no other. Any other mark, or a second cell mark, fails with `E021` at `/marks/{i}`.
- A heatmap is the one chart whose `x` and `y` are both `band`. Any other axis type fails with `E021` at `/marks/0`. Each axis takes `label` and `domain` as on other charts.
- `series` and `height` fail with `E021` at their path: the fill scale colours the cells, and the rows set the height. `fill` on a chart without a cell mark fails with `E021` at `/fill`, and `mid` on a sequential scale at `/fill/mid`. A `type` other than the two fails with `E021` at `/fill/type` alone: `mid` is then not judged against it.
- `x`, `y`, `fill` and `label` are field names; `{ "value": … }` fails with `E021`. A field no row has fails with `E021`, as on every mark.

### Cells

- Each row with a value in `x`, `y`, `fill` and, when given, `label` is one cell. A row missing one, or holding `null`, draws no cell, registers no category and counts toward `I041`.
- Columns and rows follow the axis `domain` when given, else the order of first appearance in the rows. A category outside an authored domain fails with `E022` at `/data/{row}`. Rows run from the top, columns from the left.
- Two rows with the same `x` and `y` fail with `E022` at the second: one cell holds one value.
- The `fill` value must be a linear value, else `E022` at `/data/{row}/{field}`. A pair of categories with no row has no cell, and the background shows in its place.

### Shades

- A shade counts in hundredths of its role's colour, from 10, the lightest, to 100, the full colour. A cell draws its role's colour at its shade as `fill-opacity` over the background, so its colour follows the theme's background and an empty cell stays distinct from the lightest one.
- Sequential: every cell takes the `accent` role. A value `v` takes the shade `10 + 90 × (v − min) / (max − min)`, rounded half up from the exact ratio of the values as written, so `min` takes 10 and `max` takes 100. When `min` equals `max`, every cell takes 100.
- Diverging: a value above `mid` takes the `accent` role and the shade `10 + 90 × (v − mid) / (max − mid)`; a value below it takes the `danger` role and the shade `10 + 90 × (mid − v) / (mid − min)`, each rounded the same way. A value equal to `mid` takes the `line` role at 10. Each side spans its own distance, so with an authored domain one side can be longer than the other. When every drawn value equals `mid`, the computed domain's ends equal `mid`, and every cell takes the `line` role at 10.
- Without `domain`, a sequential scale runs from the least drawn value to the greatest, each printed as written. A diverging scale runs `mid − d` to `mid + d`, where `d` is the greatest distance of a drawn value from `mid`, printed in plain decimal notation with as many fractional digits as the most precise of `mid` and the values: values `-0.25` and `1.5` around `0.5` print `-0.50` to `1.50`.
- With `domain`, a value outside it fails with `E022` at `/data/{row}/{field}`. A `domain` whose `min` is not below its `max` fails with `E022` at `/fill/domain`. A `mid` that is not a linear value fails with `E022` at `/fill/mid`; on a diverging scale with `domain`, a `mid` that is one but not strictly between the ends fails there too.
- Colour never carries a value alone: every cell's `<title>` and attributes carry its value as written, and `label` can draw it in the cell.

### Geometry

- Row labels sit left of the plot, 10 px from it, wrapped to 180 px or 32% of the width, whichever is less. The plot takes the width that remains after an 8 px margin on each side and a 12 px gutter on the right.
- Each column takes an equal share of the plot's width. A row is as tall as a column is wide, at most 48 px and at least 28 px or the tallest row label or cell label plus 8 px. Each cell fills its column and row less 2 px, centred, so neighbouring cells keep a 2 px gap and the plot box includes a 1 px gap at each outer edge.
- Column labels sit 6 px below the plot, centred on their column and wrapped between words to the column's width less 4 px. When one word of any column label is wider than that, every column label turns 90° counter-clockwise, reads upward from below its column, wraps to 160 px, and ends 6 px below the plot.
- Upright labels stand side by side, each as wide as its lines are tall. When the tallest label plus 4 px is wider than a column, only every `k`-th column from the first keeps its label, where `k` is the fewest columns that hold that width: with 14.5 px lines, 31 day columns 8 px wide keep the labels of days 1, 4, 7 and so on to 31. The other columns draw no label; their cells' `<title>`s and the outline still name them.
- A cell label is one line of small text, centred in its cell, in the foreground colour with a 3 px halo in the background colour, so it keeps the theme's foreground-on-background contrast on a cell of any shade. Labels draw only when every label, grown 2 px on each side, fits its cell; otherwise no label draws, so no cell shows a label its neighbour lacks.
- The scale legend sits above the plot at the left margin: the scale's `label`, then a 10 px strip `clamp(round(0.3 × width), 120, 240)` px long, longer if its end labels need it and at most the width less the margins, then the domain's ends as printed, `min` under the strip's left end and `max` under its right end. A diverging strip also prints `mid` at its place when it clears both ends by 8 px. `legend: false` hides the legend.
- When `min` and `max` with 8 px between them are wider than the width less the margins, they take two lines: `min` under the strip's left end, then `max` on the next line, ending at the strip's right end. Two-line ends print no `mid`.
- The strip shades as the cells do. Sequential: shade 10 at its left end to 100 at its right. Diverging: `danger` from 100 at its left end to 10 at the midpoint's place, then `accent` from 10 there to 100 at its right end. The midpoint's place is `(mid − min) / (max − min)` of the strip's length, rounded half up to thousandths. When `min` equals `max`, the strip takes one shade across, the one every cell takes: sequential `accent` at 100, diverging `line` at 10, and no `mid` is printed.
- The `y` title sits above the plot at the left edge and the `x` title below the column labels at the right edge, as on other charts. The chart's height holds the legend, the plot and the column labels, with an 8 px margin above and below.

## Bubbles

A `dot` mark with `size` draws a bubble chart: each dot is a circle whose area is proportional to its size, so a scatter shows a third measure. A market map of growth against margin sized by revenue, and countries by income against life expectancy sized by population, are bubble charts. [ADR-0024](adr/0024-bubble-size.md) records why the size sets the area, how the radius scale is fixed before the plot, and why the axes pad by the largest radius.

```json
{
  "chart": 1,
  "title": "The largest platforms kept the widest margins",
  "x": { "type": "linear", "label": "Revenue growth", "format": { "suffix": "%" } },
  "y": { "type": "linear", "label": "Operating margin", "format": { "suffix": "%" } },
  "size": { "label": "Revenue, $bn" },
  "data": [
    { "company": "Corvane", "growth": "9.4", "margin": "31.2", "revenue": "48.6" },
    { "company": "Tessaract", "growth": "11.2", "margin": "24.6", "revenue": "36.4" },
    { "company": "Palisade", "growth": "27.2", "margin": "16.9", "revenue": "8.9" },
    { "company": "Strata Data", "growth": "35.7", "margin": "-11.8", "revenue": "3.8" }
  ],
  "marks": [{ "type": "dot", "x": "growth", "y": "margin", "size": "revenue", "label": "company" }]
}
```

The chart's top-level `size` object sets the scale:

| Member | Meaning |
|---|---|
| `label` | The size legend's title, at most 80 characters |
| `max` | The size drawn at the largest radius, a linear value ([Values](#values)) above zero. Without it the scale's top is the largest size |

### The chart

- `size` on a `dot` is a field or `{ "value": … }`. On any other mark it fails with `E021` at `/marks/{i}/size`. A field no row has fails with `E021`, as on every mark.
- A sized dot needs a linear, log or time axis for both `x` and `y`: a band axis fails with `E021` at `/marks/{i}`. Dots without `size` may share the chart.
- The top-level `size` needs a dot mark with `size`. Without one, and in an arc chart or a heatmap, it fails with `E021` at `/size`.
- Every size is a linear value above zero. Zero, a negative value or text that is not a decimal fails with `E022` at `/data/{row}/{field}`, or at `/marks/{i}/size/value` for a constant: `` `/data/1/revenue`: a size needs a value greater than zero, found "0" ``. A row with a missing or `null` size draws no dot and counts toward `I041`.
- `max` that is not a linear value above zero fails with `E022` at `/size/max`. A size above `max` fails with `E022` at its path, compared exactly on the decimals as written: `` `/data/0/revenue`: 48.6 lies above `/size/max`, 40 ``. A constant is reported once.
- Each bad size is reported, not only the first.

### Scale

- The scale's top `M` is `max` when given, else the largest drawn size by exact comparison of the decimals as written; of equal sizes, the first in mark order, then row order, is printed. Every sized dot mark in the chart shares the scale.
- The largest radius is `R = clamp(round(width / 30), 12, 24)` px, from the chart width alone. A size `v` draws a circle of radius `max(3, R × √(v / M))`, so area is proportional to the size above the 3 px floor: a size a quarter of `M` draws half of `R`.
- Within a sized mark, circles draw largest first, so a smaller circle is never under a larger one. Circles of equal size keep row order.
- A bubble fills with its series colour at 0.6 opacity and has a 1 px outline in the same colour, so an overlapped circle's outline shows through the one above it.

### Axes

- Every linear, log or time axis of a chart with bubbles pads each end by `P = min(r, L / 4)`, where `r` is the largest drawn radius and `L` the axis length in px. Ticks and the domain are computed for the length `L − 2P`, then the domain widens by `(max − min) × P / (L − 2P)` at each end: in decades on a log axis, and on a time axis rounded up to whole seconds. Ticks stay those of the unpadded domain, and an authored domain widens too. So every circle lies inside the plot.
- `data-merlion-x-domain` carries the padded domain. On a log axis its ends are 10 to the padded decades, computed from a fixed series that returns `10^k` exactly for an integer `k`.

### Size legend

- The size legend sits under the series legend at the left margin, above the plot: the scale's `label`, wrapped to the width less the margins, then up to three hollow circles in the muted colour, largest first, each drawn at its value's radius with the value as written 4 px to its right. The title leaves 8 px and each entry 12 px before the next. Entries wrap to the chart's width; each row's entries are centred on one horizontal line, rows sit 4 px apart, and the `y` title and plot follow 10 px below the last row. `legend: false` hides it.
- Its values are `M`; the smallest drawn size, when it is below `M`; and between them the drawn size whose `√(v / M)` is nearest `(1 + √(s / M)) / 2`, where `s` is the smallest size, when within `(1 − √(s / M)) / 4` of it. Of equally near sizes, the first in mark and row order shows. Equal sizes show one circle.

### Labels

- A bubble's label sits 5 px right of its circle, else 5 px left of it, else above it, else below it: the first place where its box lies inside the plot, or reaches into the right gutter, keeps 2 px from every bubble's circle and from every bubble label placed before it. Labels are placed in drawing order: mark by mark, and within a mark largest circle first. A label with no such place is not drawn.
- Each label draws over a 3 px halo in the background colour, so it reads where it crosses another bubble.
- A bubble's `<title>` starts with its label, so a label that is not drawn still shows on hover: `Corvane | Infrastructure: 9.4, 31.2, size 48.6`.

## Facets

`facet` draws the chart once per value of a field, as a grid of panels: revenue by quarter with one panel per region, a price over time with one panel per ticker. Each panel draws every mark with the rows of its value, on the chart's scales, so a value sits at the same place in every panel and panels compare at a glance. [ADR-0027](adr/0027-facets.md) records the choices.

```json
{
  "chart": 1,
  "title": "Asia Pacific grew in Q2 while Latin America shrank",
  "x": { "type": "band" },
  "y": { "type": "linear", "label": "Revenue ($m)" },
  "facet": { "field": "region", "columns": 3 },
  "data": [
    { "region": "Europe", "quarter": "Q1", "revenue": "268.4" },
    { "region": "Europe", "quarter": "Q2", "revenue": "271.9" },
    { "region": "Asia Pacific", "quarter": "Q1", "revenue": "154.2" },
    { "region": "Asia Pacific", "quarter": "Q2", "revenue": "171.6" },
    { "region": "Latin America", "quarter": "Q1", "revenue": "61.8" },
    { "region": "Latin America", "quarter": "Q2", "revenue": "59.4" }
  ],
  "marks": [{ "type": "bar", "x": "quarter", "y": "revenue", "label": "revenue" }]
}
```

| Member | Required | Meaning |
|---|---|---|
| `field` | yes | The field whose value names each row's panel: a string, or a number's text as written |
| `columns` | no | The most columns, a whole number from 1 to 8. Default: the square root of the panel count, rounded up, so 4 panels take 2 columns and 6 take 3 |
| `domain` | no | The panel values in panel order, 1–24, each once. Without it, panels follow the first appearance of each value in `data` |

### Panels

- A row draws in the panel of its `field` value. A row whose value is missing or `null` draws in no panel and counts toward each mark's `I041`. A mark whose position members are all constants, such as a rule at a target, draws once in every panel.
- Every value of an authored `domain` is a panel, and draws an empty plot when no row has it. Without `domain`, a value is a panel when any row has it, even a row no mark draws. A value outside an authored `domain` fails with `E022` at `/data/{row}/{field}`, once per value, at its first row; a value listed twice in `domain` fails with `E021` at `/facet/domain/{i}`. A `field` that no row has, or that is null in every row, fails with `E021` at `/facet/field`.
- A chart draws at most 24 panels. A 25th value fails with `E022` at its first row, once; fold the smallest values together or split the chart.
- An arc chart or a heatmap takes no `facet` (`E021` at `/facet`): a ring has no axes to repeat, and a heatmap already lays out a matrix of categories. A waterfall in a faceted chart fails with `E021` at `/marks/{i}`, since its running sum runs through every row in order. So does a histogram, whose bins and their width come from every row, and a box plot, since each box summarises every row of its category: put the panel field on the band axis or in `series` instead. `height` fails with `E021` at `/height`: each panel's height follows its width.

### Scales

- Every panel shares the `x` and `y` scales. Band categories, computed domains and ticks span every row of every panel, and an authored domain applies to every panel. Series and colours are the chart's, and one legend above the grid names them.
- No panel has a scale of its own. On one scale, a panel of small values reads as small; on a scale per panel it would fill its plot like the largest.
- Bubbles share one size scale ([Bubbles](#bubbles)): its top `M` comes from every panel's rows, and its largest radius is `R = clamp(round(column width / 30), 12, 24)` px, with the column width as in [Grid](#grid), so a bubble's size reads the same in every panel and the circles fit a panel's plot. The size legend sits once above the grid, under the series legend, drawn at that `R`. Each panel's axes pad by the largest drawn radius as a chart's do, and a bubble's label keeps clear of the circles and labels of its own panel and stays inside its panel's column.
- Stacks are per panel: a stack holds one category's or one `x` value's segments within one panel, and its total is that panel's. The rules of [Stacking](#stacking) apply within each panel, so a stacked area needs every series it draws in a panel at every `x` of that panel. A stack diagnostic names the panel: `the stack at "Q1" in panel "EMEA"`.

### Grid

- Panels fill the grid row by row, from the left. The grid takes `columns` columns, or the default, and then one column fewer while a plot would be narrower than 120 px, down to one column.
- Every panel has the same plot box. The columns share the chart's width after the `y` tick labels at the left, the gutters beside each plot ([Layout](#layout)) and a 16 px gap between columns. On a chart whose `y` axis is not `band`, a plot is `clamp(round(2/3 × column width), 110, 260)` px tall, where a column is the chart's width less 16 px of margins and the gaps, divided by the columns; on a `band` `y` axis it follows the categories as on any chart.
- Above each plot sits the panel's title: its value as written, wrapped to the plot and its right gutter, with every line starting at the plot's left edge. Every row of panels gives its titles the height of the tallest. Rows of panels are 12 px apart.
- The `y` tick labels, or the category labels of a `band` `y` axis, sit left of the first column only. The `x` tick labels sit below each panel with no panel under it, so below the last row and below the last panel of each shorter column; in a single column every panel has them. Grid lines and the zero line run across every panel.
- Each panel keeps the `x` ticks and category labels of [Layout](#layout), with each label moved inside its column and the stride chosen so labels stay apart in every column.
- The legend, the size legend and the `y` title sit once above the grid, and the `x` title once below it, ending at the right edge of the last column's plot, or starting at the left margin when that plot is narrower than the title. Tick labels, notes and bubble labels stay inside their panel's column, which reaches halfway into the gap on each side.

## Log axes

`"type": "log"` places each value at `log10` of the value, so equal ratios take equal lengths. [ADR-0018](adr/0018-log-axis-positions.md) records why positions come from fixed-point arithmetic on the written decimal.

- Every value drawn on a log axis must be greater than zero. Zero or a negative value fails with `E022` naming its JSON path and the value as written: `` `/data/1/mwh`: a log axis needs a value greater than zero, found "0" ``.
- Both ends of a log axis `domain` must be greater than zero (`E022` at `/{axis}/domain/{i}`).
- The ends of a log axis `domain` must have distinct positions. Ends whose `log10` rounds to one binary64 value, such as `[100000, 100000.0000000001]`, fail with `E022` at `/{axis}/domain`, although the two values differ.
- A log axis must not set `zero` (`E021` at `/{axis}/zero`): it has no zero.
- `line`, `dot`, `interval`, `rule` and `span` draw on a log axis, and so does an `area` with `y2`, which fills between two values above zero. A `bar`, a stacked `area` and an `area` without `y2` draw from zero, so each fails with `E021` at `/marks/{i}` when its value axis is log. A `candlestick` takes no log axis ([Candlesticks](#candlesticks)).
- `x` and `y` may both be log.

### Positions

- A value's position, in decades, is `log10` of its text as written, a JSON number lexeme or a decimal string, never of its binary64 approximation. The integer part, `floor(log10)`, is exact. The fraction is `log10` of the first 19 significant digits, truncated, computed in integer arithmetic in units of 2^-64 decade and within 2^-59 decade of the exact value. The position is then rounded once to binary64.
- A value written as a power of ten (`0.001`, `1e-3`, `1000.0`) sits at its integer exponent exactly, on the tick of that power.
- A position never decreases as the value grows, across decade boundaries included.
- A value sits `(p − p0) / (p1 − p0)` of the plot from the domain start, where `p`, `p0` and `p1` are the positions of the value and the domain ends. A tick at 10^k in a domain from 10^e0 to 10^e1 sits at exactly `(k − e0) / (e1 − e0)` of the plot.
- Native and WASM output are byte-identical: no step calls a platform logarithm.

### Domain

- Without `domain`, a log axis spans whole decades, from the power of ten at or below the smallest value drawn on it to the power of ten at or above the largest. Each end then moves out to a multiple of the decade stride, so both ends are ticks. Moving the ends out lengthens the domain; while one stride then spans less than 56 px of a `y` axis or 90 px of an `x` axis, the stride takes the next step of 1, 2, 5, 10, … and the ends move out to its multiples. 1 to 1,000 over 84 px of height takes a stride of 5 decades and the domain 1 to 100,000.
- A single value fills its decade: 30 alone gives 10 to 100. A single power of ten widens one decade each way: 100 alone gives 10 to 1,000.
- An authored `domain` keeps its ends as written; they need not be ticks. Every value must lie inside it (`E022`), as on a linear axis, compared by position: `10.0000000000000001` lies outside `[1, 10]`, although its binary64 value is 10.

### Ticks

- The decade stride is the smallest of 1, 2, 5, 10, 20, 50, … decades that spans at least 56 px of a `y` axis or 90 px of an `x` axis, the per-tick lengths of a linear axis, and at most 10,000 decades. Powers of ten at multiples of the stride are ticks.
- With a stride of 1, ticks at 2 × 10^k and 5 × 10^k appear when `log10(2)` of a decade, the narrowest gap among 1, 2, 5 and 10, spans at least 56 px of a `y` axis or 90 px of an `x` axis.
- If fewer than two of these ticks fall inside an authored domain, the axis takes linear ticks over the domain's values, each at the position of its exact decimal. Equal steps in value narrow toward the top of a log axis, so the step is the linear step ([Layout](#layout)) or the next 1-2-5 step above it whose top gap spans at least 56 px of a `y` axis or 90 px of an `x` axis: `[30, 45]` over 600 px of width ticks at 30, 35, 40 and 45.
- Neighbouring ticks of a log axis are at least 56 px apart on a `y` axis and 90 px on an `x` axis.
- An axis has at most 64 ticks.
- A tick label prints through the axis `format` from the tick's integer significand and exponent, never from a binary fraction, so `0.001`, `0.002` and `1,000,000,000` print exactly. Without `decimals`, the label of m × 10^k has max(−k, 0) fractional digits.
- Each tick has a grid line carrying `data-merlion-value` with its label, as on a linear axis. A log axis has no zero line.

## Series and colour

- Series take colours `--merlion-series-1` … `-8` in order: `series.domain` when given, else first appearance in marks, then rows. A series name outside `series.domain` fails with `E022`.
- A ninth series fails with `E023`: the categorical palette has eight colours, and a generated colour would repeat or clash. Fold the smallest series into "Other" or split the chart.
- The legend lists every drawn series with a 10 px swatch, in series order, above the plot, wrapping to the chart width.
- Colour never carries meaning alone: with two or more series the legend names each one, and every item has a `<title>` naming its series and values. A candle's direction is also in its body's fill and its values.

## Layout

- The chart is `target_width` px wide (at least 240). The text of ticks, labels, notes, titles and the legend is drawn at 6/7 of `font_size` (12 px at the default 14 px) and measured with the same font tables as diagram labels ([text-measurement.md](text-measurement.md)).
- Margins come from measured text: the widest `y` tick label or category label sets the left margin, and a mark that labels beyond its end, including a stacked bar's totals, gets a gutter of its widest label on that side, so no label crosses the plot edge.
- A linear axis has about one tick per 56 px of height or 90 px of width, between 2 and 10, at the 1-2-5 steps of Heckbert's nice numbers. A tick label is printed from the integer multiple of its step, so it is exact. If widening to a whole step exceeds the finite binary64 range, the computed domain keeps that finite endpoint. A time axis uses the Gantt automatic interval for one tick per 90 px, aligned to UTC boundaries.
- A band axis divides its length evenly among categories. A bar fills 72% of its category's step, at most 48 px per series on a vertical chart and 22 px per series on a horizontal one, where a stacked bar counts as one series; bars of one category are separated by a 2 px gap. A horizontal chart gives each category at least 28 px. Category labels wrap: below a vertical chart to their step less 4 px, at least 24 px, breaking a longer word; beside a horizontal chart to 180 px or 32% of the width.
- A linear, log or time `x` axis keeps every tick, or every second, fifth, tenth, 20th, 50th, … tick from the first: the smallest stride at which neighbouring tick labels, each moved inside the chart, stay 4 px apart. A log axis whose decades are subdivided drops its 2 × 10^k and 5 × 10^k ticks first, then strides over the powers of ten. Grid lines run from the ticks kept; when no stride fits, only the first tick stays. A histogram's `x` axis ticks at bin edges instead ([Histograms](#histograms)).
- Category labels below a vertical chart sit centred on their categories, each moved inside the chart, or inside its column in a faceted chart. Labels that would overlap, where the 24 px wrap is wider than the step, keep every second, fifth, tenth, … label from the first: the smallest stride at which no two overlap. Every category keeps its place and its bars.
- The `x` title ends at the plot's right edge, or starts at the left margin when the plot is narrower than the title, so it never starts left of the chart.
- Without `height`, a chart whose `y` axis is not `band` has a plot of `clamp(round(0.45 × width), 180, 380)` px.
- Grid lines run from each tick of a linear, log or time axis across the plot. A zero line runs across the value axis of bars, waterfalls and areas, else across a linear `y` axis that spans zero. A log axis takes its ticks from [Log axes](#log-axes).

## SVG

- The root has `class="merlion merlion-chart"` and `data-merlion-chart="1"`. `<title>` holds `title`; `<desc>` holds `description` or a generated sentence naming the mark types (`stacked bar`, `stacked area` for stacked marks, `100% stacked bar`, `100% stacked area` for normalised ones), axes with their types (`y axis Run time (log)`), row count and series count. A sized dot is named `bubble`, and the sentence ends `, circle area by {size label}`, or by the size fields when the scale has no `label`.
- The root also carries the chart's scale, which the viewer's crosshair and brush read ([chart-interaction.md](chart-interaction.md), [ADR-0015](adr/0015-chart-interaction.md)):

| Root attribute | Value |
|---|---|
| `data-merlion-plot` | `{x} {y} {w} {h}`: the plot box in viewBox units, with the same two-decimal numbers as the geometry |
| `data-merlion-axes` | `{x type} {y type}`, each `band`, `linear`, `log` or `time` |
| `data-merlion-x-domain` | Present when `x` is `linear`, `log` or `time`: `{min} {max}`, the domain the chart draws with, after widening and after the padding of a chart with bubbles ([Bubbles](#bubbles)). Linear and log: in data units, the shortest decimal that reads back as the same binary64 value, never with an exponent; a computed log domain prints its ends as powers of ten (`10 10000000`), and is absent when an end lies outside the binary64 range. Time: `YYYY-MM-DDTHH:MM:SSZ`, UTC |
| `data-merlion-size-max` | Present in a chart with bubbles: the scale's top `M` as written ([Bubbles](#bubbles)) |

- An item's position along a linear or time `x` axis is `x + (v − min) / (max − min) × w` to the geometry's two decimals, with `v`, `min` and `max` read as numbers, or on a time axis as milliseconds since the Unix epoch. Along a log `x` axis it is `x + (lg v − lg min) / (lg max − lg min) × w` with `lg = log₁₀`, to the same two decimals.
- Each mark is a `<g class="merlion-chart-mark merlion-chart-{type}" data-merlion-mark="{index}">`. A waterfall's or a histogram's group also carries `merlion-chart-bar`, so the viewer reads its bars as bar entries ([chart-interaction.md](chart-interaction.md#model)), and so does a box plot's group, so the viewer reads each box as one. Each item inside is a `<g class="merlion-chart-item …">` with a `<title>` tooltip and these attributes:

| Attribute | Value |
|---|---|
| `data-merlion-row` | The row index, absent for a constant |
| `data-merlion-x`, `-y`, `-x2`, `-y2` | The value as written in the spec; on a waterfall total without a written value, its sum as printed; on a histogram bin, its range, count and upper edge as printed |
| `data-merlion-open`, `-high`, `-low`, `-close` | On a candle: the value as written in the spec |
| `data-merlion-measure` | On a waterfall bar: `relative`, `total` or `absolute` |
| `data-merlion-sum` | On a waterfall bar: the running sum after it, as printed |
| `data-merlion-series` | The series name |
| `data-merlion-share` | On a segment of a normalised stack, and on each point of a normalised area: its share of the stack, as printed ([Normalised stacks](#normalised-stacks)) |
| `data-merlion-size` | On a bubble: its size as written, after the position attributes ([Bubbles](#bubbles)) |
| `data-merlion-n` | On a box: the number of values it summarises |
| `data-merlion-min`, `-q1`, `-q3`, `-max` | On a box: the least value, the first and third quartiles and the greatest value, as printed ([Box plots](#box-plots)); its median is in `data-merlion-y`, or `data-merlion-x` on a band `y` axis |
| `data-merlion-lower`, `-upper` | On a box: the ends of its lower and upper whiskers, as printed |
| `data-merlion-points` | On a line or area path: the number of points |

- Each line or area path contains a `merlion-chart-point` group per source point with its row index, raw channel and series attributes, and value tooltip. A transparent circle of radius 6 px at the point exposes that tooltip without adding a visible mark; an area's tooltip includes `y2` when present. On a stacked area the circle sits on the layer's edge farther from zero, where its value ends.
- A stacked area's path has the class `merlion-chart-layer`; the stylesheet carries that rule only when the chart has a stacked area.
- The `<title>` of a normalised segment or point carries ` ({share})` right after its value: `Cloud: Q1 2025, 412.6 (34.4%)`, or on a horizontal bar `Raise a lot: 98 (31.4%), Banking`.
- A bubble item holds one `<circle class="merlion-chart-bubble">` with `fill-opacity="0.6"` and a 1 px `stroke`, both in its series colour. Its `<title>` is `{label} | {series}: {x}, {y}, size {size}`, without `{label} | ` when the mark has no `label` and without `{series}: ` when it has no series. Its label is `merlion-chart-label merlion-chart-halo`, with its halo as presentation attributes. The size legend is `<g class="merlion-chart-legend merlion-chart-sizes">`: the title as `merlion-chart-title`, then per value a `<g class="merlion-chart-size" data-merlion-value="{value}">` holding a `<circle class="merlion-chart-size-key">` and the value as `merlion-chart-key-text`. Its circles are not `merlion-chart-key`, so they toggle no series. The stylesheet carries the bubble, halo and size-key rules only in a chart with bubbles.
- A candle item has the class `merlion-chart-up` or `merlion-chart-down`, which sets `color` from `--merlion-ok` or `--merlion-danger`, in place of a series class. It holds a `<line class="merlion-chart-stroke">` wick, then a `<rect>` body stroked in `currentColor`: `merlion-chart-hollow`, filled with `--merlion-bg`, when rising; `merlion-chart-solid`, filled with `currentColor`, when falling. Its `<title>` is `{x} | open {o} | high {h} | low {l} | close {c}`. The stylesheet carries these four rules only when the chart draws a candle or a waterfall.
- A waterfall bar item has the class `merlion-chart-up` for an increase, `merlion-chart-down` for a decrease, or `merlion-chart-neutral` for a total or absolute bar. It holds one `<rect>` stroked in `currentColor`: `merlion-chart-hollow` for an increase, else `merlion-chart-solid`. Its `<title>` is `{category} | change {value} | sum {sum}` for a relative bar, and `{category} | total {value}` or `{category} | absolute {value}` otherwise. The connectors are one `<path class="merlion-chart-connector">` in the mark's group, before its items; the stylesheet carries its rule only when the chart draws a waterfall.
- A box item carries its series' or tone's class and holds a `<path class="merlion-chart-stroke merlion-chart-whisker">` with both whiskers and their caps, a `<rect class="merlion-chart-box">`, a `<line class="merlion-chart-stroke merlion-chart-median">`, then one `<g class="merlion-chart-outlier">` per outlier in value order. Its `<title>` is `{category} | n {n} | min {min} | q1 {q1} | median {median} | q3 {q3} | max {max} | whiskers {lower} to {upper}`, after `{series}: ` when the box has a series. An outlier group carries its row's `data-merlion-row`, position and series attributes, each as written, its row's tooltip as a dot's, and a `<circle>`. The stylesheet carries the box and outlier rules only when the chart draws a box. The generated `<desc>` names the mark `box plot`.
- A histogram bin item has no `data-merlion-row`. Its `data-merlion-x` is its range, `[a, b)`, or `[a, b]` for the last bin, `data-merlion-x2` its upper edge `b`, and `data-merlion-y` its count. It holds one `<path class="merlion-chart-fill">`, and its `<title>` is `{range} | count {n}`.
- Grid lines carry `data-merlion-value` with the tick label; the zero line carries `data-merlion-value="0"`. Tick labels are `merlion-chart-tick`, item labels `merlion-chart-label`, stack totals and waterfall sums `merlion-chart-label merlion-chart-total`, notes `merlion-chart-note`, each with a 3 px `stroke` in the background colour painted under its fill (`paint-order: stroke`, also written as attributes), axis titles `merlion-chart-title`. An item label carries its item's `data-merlion-series` when the item has a series.
- Items paint with `currentColor`. The class `merlion-chart-s{k}` sets `color` from `--merlion-series-{k}`; `merlion-chart-neutral` from `--merlion-line`; `merlion-chart-accent` from `--merlion-accent`. Every element also carries its literal colour as a presentation attribute. A `palette` bakes literals and a dark variant exactly as for diagrams.
- The outline is `Chart. {title}. {n} rows.`, the series list, then one line per row with the fields the marks read, band fields first, joined by ` | `, `-` for a missing value. A field a candlestick reads is prefixed with its role, `open`, `high`, `low` or `close`, so a candle's row reads `{x} | open {o} | high {h} | low {l} | close {c}`; a field read by several candlesticks takes the role of the first. Each normalised mark adds a `share` column after the fields, in mark order: a row's share of its stack, or `-` for a row the mark does not draw. Each stacked bar with `total` then adds a `{category field} | total` line and one `{category} | {total}` line per stack, in category order. Each waterfall then adds a `{category field} | sum` line and one `{category} | {sum}` line per bar, in row order. Each box plot then adds a `{category field} | n | min | q1 | median | q3 | max | lower whisker | upper whisker` line, with ` | {series field}` after the category field when it has `series`, or ` | series` for a constant series, and one line per box in drawing order. A chart with bubbles ends its first line with ` Size: {size fields}, circle area up to {M}.`, and its rows carry each size field after the position fields, as written. A histogram adds ` Histogram of {field}: {n} values in {b} bins of {step}.` to the first line, with `n` the values counted, prints its field in no row line, and adds a `{field} | count` line and one `{range} | {count}` line per bin, in edge order.

An arc chart ([Arcs](#arcs)) differs in these points:

- The root carries `data-merlion-total`, the total as printed, in place of `data-merlion-plot`, `data-merlion-axes` and `data-merlion-x-domain`, so the viewer reads it as an arc chart: no crosshair or brush, and a readout per slice ([chart-interaction.md § Arcs](chart-interaction.md#arcs)). The generated `<desc>` names the chart `Donut chart` or `Pie chart`, the `theta` and `series` fields, the slice count and the total.
- Each slice is a `merlion-chart-item` with `data-merlion-row`, `data-merlion-series`, `data-merlion-theta` (the value as written), `data-merlion-share` and `data-merlion-angles`. The angles are `{start} {end}` in degrees clockwise from 12 o'clock, printed from the hundredths: `0 280.08`. The item holds one `<path class="merlion-chart-slice">`, and its `<title>` is `{series} | {value} | {share}`.
- A slice label is `merlion-chart-label`, with `merlion-chart-inside` when drawn in its slice, and carries its slice's `data-merlion-series`. A leader is a `<path class="merlion-chart-leader">` carrying the same attribute. The centre text is `merlion-chart-centre`. The stylesheet carries these rules only in an arc chart.
- The outline is `Chart. {title}. {n} rows. Series: {series, in series order}. Total {total}.`, then a header line `{series field} | {theta field} | share`, with the label field before `share` when it is a third field, then one line per row in row order.

A heatmap ([Heatmaps](#heatmaps)) differs in these points:

- The root carries `data-merlion-plot`, the box of the cells, and `data-merlion-axes="band band"`, without `data-merlion-x-domain`. It also carries `data-merlion-fill-type` (`sequential` or `diverging`), `data-merlion-fill-domain` (`{min} {max}` as printed) and, on a diverging scale, `data-merlion-fill-mid`. The viewer reads `data-merlion-fill-type` as a heatmap: no crosshair or brush, and a readout per cell ([chart-interaction.md § Heatmaps](chart-interaction.md#heatmaps)). The generated `<desc>` is `Heatmap of {fill} by {y} and {x}, {n} cells in {r} rows and {c} columns, sequential scale from {min} to {max}.`, or `diverging scale from {min} through {mid} to {max}.`
- The mark is `<g class="merlion-chart-mark merlion-chart-cell" data-merlion-mark="0">`. Each cell is a `merlion-chart-item` with `data-merlion-row`, `data-merlion-x`, `data-merlion-y` and `data-merlion-fill`, each as written, its role's class `merlion-chart-accent`, `merlion-chart-danger` or `merlion-chart-neutral`, and that role's literal `color`. It holds a `<rect class="merlion-chart-tile">` filled with `currentColor` at its shade's `fill-opacity`, from `0.1` to `1`, then its label. Its `<title>` is `{y} | {x} | {value}`. Cells draw row by row from the top, each row from the left.
- A cell label is `merlion-chart-label merlion-chart-inside`, with its halo as presentation attributes.
- The legend is `<g class="merlion-chart-legend merlion-chart-scale">`: the scale's title, a `<linearGradient id="{id}-fill">` whose `<stop>`s carry `merlion-chart-stop` and the role's class, a `<rect class="merlion-chart-strip">` filled with `url(#{id}-fill)`, then the end labels and the midpoint label, each carrying `data-merlion-value` with the value as printed. The stylesheet carries the tile, stop and halo rules only in a heatmap.
- The outline is `Chart. {title}. {n} rows. Fill: {fill field}, {type}, {min} to {max}.`, with ` at {mid}` after a diverging type, then a header line `{y field} | {x field} | {fill field}`, with the label field last when it is a fourth field, then one line per row in row order, `-` for a missing value.

A faceted chart ([Facets](#facets)) differs in these points:

- The root carries `data-merlion-facet`, the facet field, in place of `data-merlion-plot`, and keeps `data-merlion-axes` and `data-merlion-x-domain` for the shared scales. The viewer reads `data-merlion-facet` as small multiples: a crosshair per panel, and no brush or linked hover ([chart-interaction.md § Facets](chart-interaction.md#facets)). The generated `<desc>` ends `, in {P} panels by {field}.`
- Each panel is `<g class="merlion-chart-panel" data-merlion-panel="{value}" data-merlion-plot="{x} {y} {w} {h}">`, with the value as written and the panel's plot box in the root's number format. It holds, in order, the title `<text class="merlion-chart-panel-title">`, the panel's spans, its axes group, its marks and its labels group. The legend, the size legend and the axis titles sit outside every panel. The stylesheet carries the panel title rule only in a faceted chart.
- Mark groups and items follow the rules above within each panel; a constant item repeats in every panel with the same attributes. A panel draws the tick labels it shows ([Grid](#grid)), and grid lines from every tick.
- The outline is `Chart. {title}. {n} rows.`, the series list, then `Panels by {field}: {values, in panel order}.`, then one section per panel: a line `{field}: {value}`, the header line, the panel's rows in row order, and its stacks' totals. Rows without a facet value follow in a last section, `{field}: -`.

## Diagnostics

| Code | Severity | Meaning |
|---|---|---|
| `E020` | Error | The input is not valid JSON, exceeds a nesting, object-member or array-item limit, or repeats a member name |
| `E021` | Error | The spec's shape: an unknown or missing member, a wrong type, a mark on the wrong axes, a field no row has, a stack without `series` or on an area with `y2`, a `stack` other than `true`, `false` or `"normalize"`, `total` without `stack` on a bar, `label` on a stacked bar; `zero` on a log axis, a bar, waterfall, stacked area or area without `y2` on a log axis; a constant `x` or `y` on a waterfall; an arc beside another mark, axes or `height` in an arc chart, `centre` on a pie; a cell mark beside another mark or off two band axes, `series` or `height` in a heatmap, `fill` outside one, `mid` on a sequential scale; a box plot off one band and one linear or log axis, or with a constant `x` or `y`; `size` on a mark other than `dot`, a sized dot on a band axis, a top-level `size` without a sized dot; a histogram off a linear `x` and a linear `y` axis, beside a mark other than a rule or span, with a constant `x`, or with `zero: false` on `y`; `bin` on another mark or with an unknown member; `facet` in an arc chart or a heatmap, a waterfall, a box plot or `height` in a faceted chart, `facet.columns` other than a whole number from 1 to 8, a `facet.field` that no row has or that is null in every row, a value listed twice in `facet.domain` |
| `E022` | Error | A value: not a decimal or date, outside an authored domain, a category or series outside its domain, zero or negative on a log axis, log domain ends that share one position; a stack outside an authored domain or past the binary64 range, two values of one series in one stack, a stacked area missing a series at an `x`; a negative value or a zero total in a normalised stack, an authored domain other than `[0, 100]` on its axis, a value on that axis outside 0 to 100; a candle whose high is below its open or close, or whose low is above them; a slice value that is missing, zero or negative, a slice without a series, two slices of one series, a `tone` cell other than `"series"` or `"neutral"`; a waterfall row without a category or value, a `measure` cell other than `"relative"`, `"total"` or `"absolute"`, a repeated or out-of-order category, a total that differs from its running sum, a running sum outside an authored domain or past the binary64 range; two cells with one `x` and `y`, a cell value outside `fill.domain`, a `fill.domain` whose minimum is not below its maximum, a midpoint not strictly inside `fill.domain`; a size or `size.max` that is not above zero, a size above `size.max`; a histogram step at or below zero or with more than 19 significant digits, more than 200 bins, a bin edge past the binary64 range or not above the previous edge in binary64, no default step that keeps the edges inside the binary64 range, a count above an authored `y` domain; a facet value outside `facet.domain`, a 25th facet value |
| `E023` | Error | More than eight series |
| `I041` | Info | Rows a mark skips for a missing or `null` value |

`strict` promotes warnings and repairs to errors as for diagrams; charts emit none of either.

## Limits

| Limit | Value |
|---|---|
| Input / nesting | `limits.input_bytes` / `limits.nesting` |
| Rows / fields per row | 10,000 / 64 |
| Marks | 16 |
| Categories per band axis | 500 |
| Series | 8 |
| Panels | 24 |
| Ticks per axis | 64 |
| Fuel | One unit per drawn item (each line or area point, each candle, each waterfall bar, each slice and each cell counts once), a box plot's value `⌈log₂ R⌉` more for its share of the sort, where `R` is the number of rows the mark draws, a second unit per item of a stacked mark for its sum, total and share, per waterfall bar for its running sum, per slice for its sum and shares, per cell for its shade and per bubble for its comparisons against the size scale, plus one per mark, against `fuel`; a histogram counts one unit per value and one per bin |
| Drawn item text | 8 MiB before XML escaping: position and series values, a candle's five values among them, count twice (attribute and tooltip), labels once, rule and span notes twice, a normalised segment's share twice at 6 bytes, stack totals and an arc's total once; a waterfall bar's measure counts twice as 8 bytes, and its running sum three times, once more where `total` writes it; a cell's `x`, `y` and `fill` values count twice, its label once, and a heatmap's domain ends and midpoint once; a box's seven statistics and its count count twice; a bubble's size counts twice and its label twice (label and tooltip), each size legend value twice, and the size scale's top once more for the root; a histogram's values count nothing, each bin edge eight times its printed length plus 8 bytes, and each count three times its length plus 8 bytes |

The fuel and drawn-text checks precede resolved-item allocation; exceeding either fails with `E004`. A total's length depends on its sum, so each stack total, each waterfall sum and an arc's total count toward the text limit once summed, before the text is built, as each box's statistics do once computed; each histogram edge and count counts once computed, before its text is built, and a histogram's bins take their fuel once counted, at most 200. A box plot sorts each box's values with a stable `O(n log n)` sort whose comparisons each read at most the shorter value's digits, so each level of the sort reads a value's digits a bounded number of times, and a value's `⌈log₂ R⌉` sort units cover its levels, as a sum's unit covers a pass over its digits. The text limit bounds repeated constants in SVG metadata and tooltips. Empty marks cost one unit; an all-constant mark costs two units. Missing or `null` fields consume no item unit. A share or a normalised position takes a fixed number of passes over the digits of its stack's sum, as the sum itself does, so its item's second unit covers it ([Normalised stacks](#normalised-stacks)). Resolved source text shares each constant across its rows; geometry and tooltip parts share that same text until SVG serialization. In a faceted chart ([Facets](#facets)) a row's items count once, in their panel, and a constant item once per panel; each panel costs one unit and its value's bytes twice (title and attribute), and every panel holds the band categories' ticks, so each category costs one unit and its bytes once per panel. A row without a facet value consumes nothing.

## Out of scope

Labels inside stack segments, a second value axis, log scales in a base other than 10 or across zero, and annotations other than `rule` and `span`. For arcs: more than one ring in a chart (nested or side by side), slices pulled out of the ring, a partial ring (a gauge), and a crosshair, brush or linked hover on a ring. For heatmaps: a ramp through more than one hue per side, a binned (quantized) scale, a fill scale on other marks, reordering or clustering rows and columns by value, and a crosshair, brush or linked hover on the matrix. For facets: a scale per panel, panels by two fields (one across, one down), panels of arcs, heatmaps, waterfalls, box plots or histograms, and a brush or linked hover across panels. For bubbles: `size` on marks other than `dot`, authored size legend values, leader lines or moving circles apart to fit labels, and a bubble's label in the crosshair readout. For histograms: a log `x` axis, bins of unequal width, several distributions in one chart (overlaid, stacked or side by side), a density, percentage or cumulative `y` axis, and linked hover. A second value axis is excluded by design: two measures with different units get two charts or an index to a common base.

## Validation

- `crates/merlion-render/tests/chart_acceptance.rs` renders every fixture in `tests/fixtures/chart/` strictly, checks byte-identical repeats, source values in `data-merlion-*` attributes and the outline, the root's plot box, axis types and `x` domain against the grid and the items, the series on item labels, the zero line, the legend rule, stack geometry and totals, candle geometry, direction and order, log tick positions against `(k − e0) / (e1 − e0)` by exact equality, log subdivisions, labels and computed domains, and each error code with its JSON path, including one fixture per stacking, candlestick, log-axis or arc error in `tests/fixtures/chart/invalid/`. For arcs it checks that slice angles sum to exactly 36,000 hundredths with the remainder on the largest slice, shares and totals from exact ratios, slice paths against their angles, and that labels clear each other, the ring and the chart's edges at widths from 240 to 960 px, 320 px among them. At 240 and 320 px, no two `x` tick or category labels of a plot or panel overlap and the `x` title lies inside the SVG, for every fixture with an `x` axis. It records each fixture's SVG and outline digest (FNV-1a 64, `data-merlion-version` blanked) in `tests/fixtures/chart-digests.txt`.
- `crates/merlion-render/tests/chart_normalize.rs` checks every normalised segment's ends against an independent exact ratio in billionths, that every stack starts at 0 and ends at exactly 100 with neighbours meeting, shares from exact ratios where binary64 rounds the other way, the `%` ticks and the `suffix` override, totals beyond the stack, the `[0, 100]` domain rule, other marks reading the axis in percent, each error with its JSON path from `tests/fixtures/chart/invalid/normalize-*.json`, and fuel and drawn-text charges.
- `crates/merlion-render/tests/chart_waterfall.rs` checks that each relative bar starts exactly where the previous bar ended and each total or absolute bar at zero, connectors at the running sum between two bars and none into an absolute bar, bar widths, exact sums at an authored bound and beyond binary64 precision, a total's check against its running sum, the direction classes and fills, values as written in attributes, tooltips and the outline, labels beyond each far end clear of bars and tick labels at widths from 240 to 960 px, the value domain, the crosshair markup, fuel and the text limit, and each error with its JSON path, with category errors and a total's error reported together.
- `crates/merlion-render/tests/chart_histogram.rs` checks bin membership for values on an edge written with up to 400 digits, a binary64 neighbour of an edge, a JSON number and a decimal string of one value, the closed last bin, negative values, anchors and long anchors, the default step and equal values, a default step no finer than the written digits or the binary64 spacing and with both end edges inside the binary64 range, anchors and steps written with trailing zeros, bins covering rules, spans and an authored domain, bar geometry with its 1 px gap and narrow bins, tick labels on edges that never overlap at widths from 240 to 960 px, long edge labels wrapped clear of the axis title, whole count ticks, values as printed in attributes, tooltips and the outline, the crosshair markup, fuel, the text limit and the 200-bin limit, and each error with its JSON path from `tests/fixtures/chart/invalid/histogram-*.json` and `bin-without-histogram.json`, with every value outside an authored domain reported.
- `crates/merlion-render/tests/chart_cell.rs` checks heatmaps: cell order and source values, shades against `10 + 90 × d / s` rounded half up in integer arithmetic, including values whose binary64 ratio rounds the other way, both sides of a diverging scale and computed domains, the scale legend and its gradient stops, a flat strip for a domain whose ends are equal, two-line scale ends, `I041` for a `null` value, upright column labels and every `k`-th kept label, cells, labels, ticks and scale ends kept apart on generated grids at widths from 240 to 960 px, some with ends of up to 19 digits, label and halo colours with their contrast in the `light`, `dark`, `harbour` and `lantern` themes, fuel and the drawn-text limit, and one fixture per heatmap error in `tests/fixtures/chart/invalid/`.
- `crates/merlion-render/tests/chart_bubble.rs` checks bubbles: every radius against `max(3, R × √(v / M))` at widths from 240 to 960 px, largest-first drawing with row order on ties, every circle inside the plot and on its centre through the root's padded `x` domain, linear and log, the size legend's values and that its title, circles and values clear each other and the series legend, labels clear of every circle and of each other, tooltips that carry the label, the slope chart's first-category labels inside the plot and clear of tick labels from 320 px and to the right at 240 px, every first-category label inside the chart when it goes right, the root, item, `<desc>` and outline contract, the exact comparison against `size.max` past binary64 precision, every bad size reported at once, a `size` that does not read reported once, `I041` for a missing size, fuel and the drawn-text limit, and one fixture per bubble error in `tests/fixtures/chart/invalid/`.
- `crates/merlion-render/tests/chart_boxplot.rs` checks every fixture box's statistics, attributes, tooltip and outline line against an independent type 7 computation in scaled integers, box tables after a stacked bar's totals table, outliers as exactly the values beyond the fences, as written, quartiles for one to eleven values, an even count's median as the exact mean, a value on a fence and one 10⁻¹⁹ beyond it, a whisker that ends at the box's edge, the mark's precision and equal values written differently, values that differ beyond binary64 precision and 2,000 values of 400 digits, box, median, whisker and outlier positions on linear and log scales, series slots, the stroke widths and rules, the crosshair markup, labels kept apart at widths from 240 to 960 px, fuel, the drawn-text limit, `I041`, and each error with its JSON path from `tests/fixtures/chart/invalid/boxplot-*.json`, with errors in several members reported together.
- `crates/merlion-render/tests/chart_facet.rs` checks small multiples: panel order from first appearance, an authored domain and number values, one plot box for every panel on a row-major grid, the authored and default column counts and the columns dropped below 120 px at widths from 240 to 960 px, the same ticks and the same scale in every panel, tick labels on the first column and at the foot of each column, panel titles, ticks, item labels, notes and the legend clear of each other and of the chart's edges at 240, 320 and 720 px, rule notes inside their panel's column from 240 to 960 px, bubbles on one size scale with every circle inside its plot and every label inside its column from 240 to 960 px, every line of a wrapped panel title starting at the plot's left edge, each panel's rows and every constant, stacks and totals per panel, a row without a facet value, the panel groups and root attributes, the summary and the outline sections, every facet error with its JSON path from `tests/fixtures/chart/invalid/facet-*.json` and every error of a spec reported together, facet errors among them when a mark error stops resolving early, the 24-panel cap, fuel per panel and per constant copy, and drawn text per panel title and per category copy.
- `crates/merlion-render/src/math.rs` tests the fixed-point `log10` against 80-digit reference values and checks that it never decreases.
- `packages/merlion-wasm/test/glue.test.mjs` renders a fixture through `renderChart` from a string and from an object, checks errors through `checkChart`, and renders every fixture in `chart-digests.txt` through the WASM build to the recorded native digests.
- `crates/merlion-cli/tests/cli.rs` checks that `merlion render --chart` writes the same bytes as the core.
