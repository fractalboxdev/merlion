---
title: Charts
description: Draw bar, line, area, dot, interval, candlestick, waterfall, histogram, rule, span, donut, pie and heatmap charts, and small multiples of them, from a JSON spec of rows, with the same fonts, themes and accessibility as Merlion diagrams.
---

A chart is data, so Merlion reads it as data: a `merlion-chart/1` JSON spec of rows, and marks that name the fields to draw. Each value is written once. The bar, its label, its tooltip and the text outline all show the same text, and the SVG carries it in `data-merlion-*` attributes so anyone can check a mark against its row. The full contract is in [specs/chart.md](https://github.com/fractalboxdev/merlion/blob/main/specs/chart.md).

## A dumbbell, step by step

Six teams' scores in January and June. The rows hold both values; three marks draw them:

```json
{
  "chart": 1,
  "title": "Scores fell most where the baseline was highest",
  "x": { "type": "linear", "label": "Score" },
  "y": { "type": "band" },
  "data": [
    { "team": "Atlas", "jan": 82, "jun": 61 },
    { "team": "Birch", "jan": 77, "jun": 70 },
    { "team": "Delta", "jan": 59, "jun": 41 }
  ],
  "series": { "domain": ["January", "June"] },
  "marks": [
    { "type": "interval", "y": "team", "x": "jan", "x2": "jun", "tone": "neutral" },
    { "type": "dot", "y": "team", "x": "jan", "series": { "value": "January" } },
    { "type": "dot", "y": "team", "x": "jun", "series": { "value": "June" }, "label": "jun" }
  ]
}
```

- `y` is a `band` axis, so each team gets a row; `x` is `linear`, so its domain covers every value drawn on it, widened to whole tick steps.
- The `interval` draws a grey segment from `jan` to `jun`. `tone: "neutral"` keeps context marks out of the series colours.
- Each `dot` mark names one series with `{ "value": … }`. Two series draw a legend; the `label` field writes June's value beside its dot, on the outer side of the segment.
- `title` becomes the SVG's `<title>`. The chart draws no visible title: the page around it does, where the text can wrap.

Render it:

```sh
merlion render --chart teams.json -o teams.svg
```

```js
import { initSync, renderChart } from "@fractalboxdev/merlion-wasm";
const { svg, outline, diagnostics } = renderChart(spec, { width: 640 });
```

`renderChart` accepts the spec as an object or as JSON text.

## Marks

| Mark | Draws |
|---|---|
| `bar` | A bar from zero on one band and one linear axis; several series sit side by side, or stack with `stack` |
| `line`, `area` | A series through its rows in `x` order; an area fills to zero or to `y2`, or stacks with `stack` |
| `dot` | A point on any axes, or with `size` a bubble whose area shows a third value |
| `interval` | A segment between two values: ranges, dumbbells, scenario bands |
| `candlestick` | Open, high, low and close per row: a wick from low to high and a body from open to close |
| `waterfall` | A bridge: one bar per row, each starting where the previous one ended, with totals from zero |
| `histogram` | A distribution: rows binned on a linear `x` axis, one bar per bin as tall as its count |
| `rule` | A reference line across the plot, with an optional note |
| `span` | A shaded window across the plot, with an optional note |
| `arc` | A donut or pie of one slice per row, in a chart without axes |
| `cell` | A heatmap: one shaded cell per row, on two band axes |
| `boxplot` | A box per category: quartiles, whiskers and outliers of the rows' values, on one band and one linear or log axis |

## Stacks

`"stack": true` on a `bar` or an `area` stacks its series: you write each part, and Merlion sums them. Series stack in the order of `series.domain`. Values at or above zero stack up from zero, negative values down from it. Each segment's tooltip, `data-merlion-*` attributes and outline line keep the value you wrote, never the running sum.

### A stacked area with a reference line

Monthly costs by category, with a dashed budget line on the same axis and a shaded window:

```json
{
  "chart": 1,
  "title": "Monthly costs stayed under budget",
  "x": { "type": "time", "format": "%b %Y" },
  "y": { "type": "linear", "label": "Cost, $k per month" },
  "data": [
    { "month": "2026-01", "category": "Staff", "cost": "118.0" },
    { "month": "2026-01", "category": "Rent", "cost": "38.0" },
    { "month": "2026-02", "category": "Staff", "cost": "118.9" },
    { "month": "2026-02", "category": "Rent", "cost": "46.5" },
    { "month": "2026-01", "budget": "180.0", "name": "Budget" },
    { "month": "2026-02", "budget": "180.0", "name": "Budget" }
  ],
  "series": { "domain": ["Staff", "Rent"] },
  "marks": [
    { "type": "span", "x": { "value": "2026-01-15" }, "x2": { "value": "2026-02" }, "text": "Office move" },
    { "type": "area", "x": "month", "y": "cost", "series": "category", "stack": true },
    { "type": "line", "x": "month", "y": "budget", "tone": "neutral", "dash": true, "label": "name" }
  ]
}
```

- Every series needs a value at every `x` of the stack. A missing month fails with `E022` naming the series and the month; write `0` where a series has nothing.
- The line is not stacked: it reads its own rows, and its `label` names it at its last point.

### Horizontal stacked bars with totals

Hours per team, split by activity, with each team's total beyond its bar:

```json
{
  "chart": 1,
  "title": "Build work takes the largest share of every team's hours",
  "x": { "type": "linear", "label": "Hours per week" },
  "y": { "type": "band" },
  "data": [
    { "team": "Platform", "activity": "Design", "hours": "12.5" },
    { "team": "Platform", "activity": "Build", "hours": "48.0" },
    { "team": "Platform", "activity": "Test", "hours": "16.25" },
    { "team": "Payments", "activity": "Design", "hours": "9.0" },
    { "team": "Payments", "activity": "Build", "hours": "36.5" },
    { "team": "Payments", "activity": "Test", "hours": "21.0" }
  ],
  "series": { "domain": ["Design", "Build", "Test"] },
  "marks": [
    { "type": "bar", "y": "team", "x": "hours", "series": "activity", "stack": true, "total": true }
  ]
}
```

- `total` prints the exact sum of the written values, `76.75` and `66.50` here: every total takes as many decimals as the most precise value in the mark, and the sum never passes through floating point.
- Segments sit 2 px apart, and only the outer end of each stack is rounded.
- A stacked bar takes no `label`: hover a segment for its value, or read the outline.

### Normalised stacks

`"stack": "normalize"` draws each stack from 0 to 100% of its own total, so each segment shows its share of the stack: a revenue mix, market share over time, survey answers by group. You still write the values themselves, such as revenue in $m, and Merlion computes every share:

```json
{
  "chart": 1,
  "title": "Cloud grew from two fifths to more than half of revenue in a year",
  "x": { "type": "band" },
  "y": { "type": "linear", "label": "Share of revenue; total, $m, above each bar" },
  "data": [
    { "quarter": "Q1 2025", "segment": "Cloud", "revenue": "412.6" },
    { "quarter": "Q1 2025", "segment": "Licences", "revenue": "388.2" },
    { "quarter": "Q1 2025", "segment": "Services", "revenue": "241.0" },
    { "quarter": "Q3 2025", "segment": "Cloud", "revenue": "502.8" },
    { "quarter": "Q3 2025", "segment": "Licences", "revenue": "352.0" },
    { "quarter": "Q3 2025", "segment": "Services", "revenue": "250.3" },
    { "quarter": "Q1 2026", "segment": "Cloud", "revenue": "618.0" },
    { "quarter": "Q1 2026", "segment": "Licences", "revenue": "318.4" },
    { "quarter": "Q1 2026", "segment": "Services", "revenue": "259.6" }
  ],
  "series": { "domain": ["Cloud", "Licences", "Services"] },
  "marks": [
    { "type": "bar", "x": "quarter", "y": "revenue", "series": "segment", "stack": "normalize", "total": true }
  ]
}
```

- Each segment's tooltip, outline line and `data-merlion-*` attributes keep the value you wrote, `412.6`, and add its share, `39.6%`, computed from the exact sum: one decimal, rounded half up, `<0.1%` for a sliver. The outline gains a `share` column.
- Every stack starts at exactly 0% and ends at exactly 100%, whatever its values. The `y` ticks end in `%`; set `"format": { "suffix": "" }` to drop it.
- `total` writes each stack's absolute total above it, `1041.8` here: the base of its shares, such as revenue or a respondent count.
- Other marks on the axis read in percent: `{ "type": "rule", "y": { "value": 50 } }` marks half.
- A negative value, or a stack whose values sum to zero, has no shares and fails with `E022` at that value's JSON path. An authored `domain` on the axis must be `[0, 100]`.
- On a horizontal chart, a normalised bar fills the width: survey answers by group, with each group's `n` beyond its bar.

## Candlesticks

Daily open, high, low and close, one candle per row:

```json
{
  "chart": 1,
  "title": "The sample index closed lower on Tuesday",
  "x": { "type": "time", "format": "%b %d" },
  "y": { "type": "linear", "label": "Index level" },
  "data": [
    { "day": "2026-03-02", "open": "100.00", "high": "100.38", "low": "98.37", "close": "99.35" },
    { "day": "2026-03-03", "open": "99.35", "high": "100.19", "low": "96.86", "close": "97.50" },
    { "day": "2026-03-04", "open": "97.50", "high": "98.31", "low": "97.10", "close": "97.50" },
    { "day": "2026-03-05", "open": "97.50", "high": "99.05", "low": "97.20", "close": "98.80" }
  ],
  "marks": [
    { "type": "candlestick", "x": "day", "open": "open", "high": "high", "low": "low", "close": "close" }
  ]
}
```

- A rising candle, close at or above open, is hollow in the `--merlion-ok` colour; a falling one is solid in `--merlion-danger`. The fill tells them apart without colour.
- The body is 60% of the spacing between candles, at most 12 px: the category step on a `band` axis, the closest two days here. The time axis extends half a day beyond the first and last candles, so their bodies stay inside the plot. A doji, open equal to close, still draws a body line.
- Hover a candle, or read the outline, for `2026-03-02 | open 100.00 | high 100.38 | low 98.37 | close 99.35`: all four values as written.
- A high below the open or close, or a low above them, fails with `E022` naming the cell.

## Donuts and pies

A part-to-whole split, one slice per row:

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
  "marks": [
    { "type": "arc", "theta": "pct", "series": "holder", "label": "pct", "centre": "77.8% founders" }
  ]
}
```

- An arc chart has no `x`, `y` or `height`, and holds one `arc` and no other mark. It sets its own height from the ring, its labels and the legend.
- `theta` names each slice's value, and `series` its name. Slices run clockwise from 12 o'clock in series order: the order of `series.domain`, else first appearance. Every value must be above zero, and each series has one slice.
- Each slice's angle is its exact share of the total, in hundredths of a degree. The largest slice takes the rounding remainder, so the slices always make one turn, and every slice keeps at least a hundredth of a degree. Shares print to one decimal, from the exact ratio: `<0.1%` for a sliver, never `0.0%`.
- `inner` sets the hole, as a fraction of the radius: `0.6` by default, `0` for a pie. `centre` writes text in the hole, and drops below the ring when the hole is too small to hold it with every word whole.
- A `label` sits in its slice when it fits there. Otherwise it moves to a column beside the ring with a leader line, so thin slices never draw overlapping text.
- `tone` names a field, not a value: a row whose field holds `"neutral"` draws grey, for slices such as "Other" or "Unassigned". The slice keeps its colour slot, so the other series keep their colours.
- Hover a slice, or read the outline, for `Founders | 77.8 | 77.8%`: the value as written and its share. The outline lists every slice and the exact total.

A pie is the same mark with `"inner": 0`; its labels sit in the slices that hold them.

## Waterfalls

A bridge from budget to actual, one bar per variance driver. Each bar starts where the previous one ended:

```json
{
  "chart": 1,
  "title": "Operating profit came in $3.1m under budget as freight and wages outran volume",
  "x": { "type": "linear", "label": "Operating profit ($m)" },
  "y": { "type": "band" },
  "data": [
    { "driver": "Budget", "delta": "48.0", "kind": "absolute" },
    { "driver": "Volume", "delta": "5.2", "note": "+5.2" },
    { "driver": "Price and mix", "delta": "1.9", "note": "+1.9" },
    { "driver": "Freight", "delta": "-4.6", "note": "-4.6" },
    { "driver": "Wages", "delta": "-3.8", "note": "-3.8" },
    { "driver": "Energy", "delta": "-1.2", "note": "-1.2" },
    { "driver": "Other", "delta": "-0.6", "note": "-0.6" },
    { "driver": "Actual", "kind": "total" }
  ],
  "marks": [
    { "type": "waterfall", "x": "delta", "y": "driver", "measure": "kind", "label": "note", "total": true }
  ]
}
```

- `measure` names a field that sets each row's role. `"relative"`, the default, adds the row's value to the running sum. `"absolute"` draws its value from zero and restarts the sum there: the opening figure. `"total"` draws the running sum from zero: a subtotal or the closing figure.
- Leave a total's value out and the bar draws the running sum, `44.9` here. Write it, and it must equal the running sum exactly, or the chart fails with `E022` naming the sum: a closing figure that disagrees with its steps never draws.
- Sums are exact decimals, so `"0.1"` and `"0.2"` reach `0.3`, and each sum prints with the most decimal places any value in the mark has.
- An increase is hollow in the `--merlion-ok` colour and a decrease solid in `--merlion-danger`, as candles are, so the fill tells them apart without colour. Totals and opening figures are solid grey and stand on the zero line. A thin grey connector joins each bar to the next at the running sum.
- `label` writes beyond each bar's far end, and `total: true` writes the sum of each total and opening bar in place of its label.
- Every row draws a bar, in row order: a missing category or value fails with `E022` instead of shifting every later bar. Write `0` for a driver with no change.
- A band `x` axis draws the bridge left to right, as the revenue walk in the gallery does; a band `y` axis draws it top to bottom, as here, for long driver names.
- Hover a bar for `Freight | change -4.6 | sum 50.5`: the change as written and the running sum after it. The outline lists the row as written, `Freight | -4.6 | - | -4.6`, and then every running sum in a `driver | sum` table, where this bar's line is `Freight | 50.5`.

## Histograms

Latency of 30 checkout requests, counted in 25 ms bins, with the response-time target marked:

```json
{
  "chart": 1,
  "title": "23 of 30 checkout requests finish within the 100 ms target; the slowest takes 340 ms",
  "x": { "type": "linear", "label": "Latency (ms)" },
  "y": { "type": "linear", "label": "Requests" },
  "data": [
    { "ms": 38 },
    { "ms": 41 },
    { "ms": 44 },
    { "ms": 45 },
    { "ms": 47 },
    { "ms": 48 },
    { "ms": 49 },
    { "ms": 51 },
    { "ms": 52 },
    { "ms": 53 },
    { "ms": 55 },
    { "ms": 56 },
    { "ms": 58 },
    { "ms": 61 },
    { "ms": 63 },
    { "ms": 66 },
    { "ms": 68 },
    { "ms": 72 },
    { "ms": 75 },
    { "ms": 79 },
    { "ms": 84 },
    { "ms": 91 },
    { "ms": 98 },
    { "ms": 112 },
    { "ms": 126 },
    { "ms": 148 },
    { "ms": 175 },
    { "ms": 210 },
    { "ms": 260 },
    { "ms": 340 }
  ],
  "marks": [
    { "type": "histogram", "x": "ms", "bin": { "step": 25 } },
    { "type": "rule", "x": { "value": 100 }, "text": "Target", "tone": "accent", "dash": true }
  ]
}
```

- `x` names the field; each row is one value. `bin.step` sets the width of every bin, and edges lie at multiples of it from `bin.anchor`, `0` unless you set it: `"anchor": 5` with a step of `10` gives edges at 5, 15, 25. Leave `bin` out and the step is a round number (1, 2 or 5 × 10^k) for about ⌈log₂ n⌉ + 1 bins over `n` values, never finer than the values are written: whole numbers take whole bins.
- Each bin holds the values from its lower edge up to, not including, its upper edge: `[75, 100)`. The last bin also holds its upper edge: `[325, 350]`. Values compare as exact decimals, so a request of exactly `100` ms counts in `[100, 125)`, and `"0.3"` sits on the edge `0.3` even though `0.1 + 0.2` is not `0.3` in floating point.
- The bins cover every value, every rule and span on `x`, and the authored `x` domain when there is one; a value outside an authored domain fails with `E022` at its cell. A missing or `null` value is not counted, and `merlion check` says how many rows it skipped.
- Bars stand 1 px apart, so two neighbouring bins of similar height still read as two counts. Tick labels sit on bin edges, on every edge when they fit and every 2nd, 5th or 10th edge when they do not; the count axis ticks at whole numbers.
- A chart holds one histogram, with `rule` and `span` marks for medians, percentiles and targets. To compare two distributions, draw two charts with the same `bin`.
- Hover a bar for `[75, 100) | count 5`. In [`<merlion-view>`](/guides/viewer/) the crosshair reads out each bin's range and count, and the arrow keys walk the bins. The outline lists every bin in an `ms | count` table, with the number of values counted on its first line.

## Heatmaps

A matrix of cells on two band axes, each shaded by its value. Cohort retention reads down a column for each month since signup:

```json
{
  "chart": 1,
  "title": "June's cohort keeps 7 points more customers by month 3 than May's",
  "x": { "type": "band", "label": "Months since signup", "domain": ["Month 1", "Month 2", "Month 3"] },
  "y": { "type": "band", "label": "Signup cohort" },
  "fill": { "label": "Customers still active (%)" },
  "data": [
    { "cohort": "May 2026", "month": "Month 1", "active": "67.2" },
    { "cohort": "May 2026", "month": "Month 2", "active": "53.9" },
    { "cohort": "May 2026", "month": "Month 3", "active": "45.5" },
    { "cohort": "Jun 2026", "month": "Month 1", "active": "70.3" },
    { "cohort": "Jun 2026", "month": "Month 2", "active": "59.7" },
    { "cohort": "Jun 2026", "month": "Month 3", "active": "52.5" },
    { "cohort": "Jul 2026", "month": "Month 1", "active": "70.9" },
    { "cohort": "Jul 2026", "month": "Month 2", "active": "60.3" }
  ],
  "marks": [
    { "type": "cell", "x": "month", "y": "cohort", "fill": "active", "label": "active" }
  ]
}
```

- A `cell` mark names three fields: `x` for the column, `y` for the row and `fill` for the value that sets the shade. Both axes are `band`, and the chart holds this one mark. Columns and rows follow each axis's `domain`, else first appearance.
- Each pair of categories holds one cell; a second row for the same pair fails with `E022`. A pair with no row, such as July's third month, stays empty.
- The top-level `fill` sets the scale. The default, `"sequential"`, shades one colour from light at the least value to full at the greatest. `"diverging"` shades out from a midpoint, `mid` (default `0`), in two colours: losses below it, gains above it. Without `domain`, a diverging scale reaches as far below the midpoint as above it, so zero sits in the middle of the scale.
- Set `domain` when the scale has fixed ends, such as `[-1, 1]` for a correlation. Every value must then lie inside it.
- Shades come from the exact ratio of the values as written, and each cell is its role's theme colour drawn at that shade over the background, so a heatmap follows the page's theme like every other chart.
- `label` writes a field's value in the middle of each cell, with a halo that keeps it legible on the lightest and the darkest cell. Labels draw only when every label fits its cell.
- The legend above the plot is a strip with the scale's ends as printed, and a diverging scale's midpoint. Ends too long to share a line take two. `legend: false` hides it.
- When a column label does not fit its column, every column label turns upright. When the columns are narrower than an upright label, every second, third or later column keeps its label, starting from the first.
- Hover a cell, or read the outline, for `Jun 2026 | Month 3 | 52.5`: the row, the column and the value as written.

## Bubbles

A scatter whose circles carry a third value in their area. A market map plots growth against margin and sizes each company by revenue:

```json
{
  "chart": 1,
  "title": "The largest platforms kept the widest margins",
  "x": { "type": "linear", "label": "Revenue growth", "format": { "suffix": "%" } },
  "y": { "type": "linear", "label": "Operating margin", "format": { "suffix": "%" } },
  "series": { "domain": ["Infrastructure", "Applications", "Security"] },
  "size": { "label": "Revenue, $bn" },
  "data": [
    { "company": "Corvane", "segment": "Infrastructure", "growth": "9.4", "margin": "31.2", "revenue": "48.6" },
    { "company": "Tessaract", "segment": "Applications", "growth": "11.2", "margin": "24.6", "revenue": "36.4" },
    { "company": "Lumen Ledger", "segment": "Applications", "growth": "17.5", "margin": "12.1", "revenue": "6.8" },
    { "company": "Palisade", "segment": "Security", "growth": "27.2", "margin": "16.9", "revenue": "8.9" },
    { "company": "Vaultline", "segment": "Security", "growth": "38.4", "margin": "-6.2", "revenue": "1.9" }
  ],
  "marks": [
    { "type": "dot", "x": "growth", "y": "margin", "size": "revenue", "series": "segment", "label": "company" }
  ]
}
```

- `size` names a field, or `{ "value": … }`, whose values are above zero. A circle's area is proportional to its size, so a company with four times the revenue draws twice the radius. The smallest circles keep a 3 px radius.
- Both axes must be linear, log or time. Each axis pads by the largest radius, so every circle stays inside the plot.
- The top-level `size` sets the scale: `label` titles the size legend, and `max` fixes the size drawn at the largest radius, so two charts can share a scale. A size above `max` fails with `E022`.
- The size legend under the series legend shows the largest size, a middle one and the smallest, each as written. `legend: false` hides it with the series legend.
- Within a mark, larger circles draw first, and each is translucent with an outline, so overlapping circles stay readable.
- A label sits beside its circle where it clears every circle and every other label; where it cannot, it is not drawn. Hover a bubble for `Corvane | Infrastructure: 9.4, 31.2, size 48.6`.
- A zero, negative or missing size fails or skips the row as other values do, and every bad size is reported at once.

## Box plots

One box per category, summarising every row's value in it. Sales cycles by segment, one row per closed deal:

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

- A `boxplot` mark names two fields: the category on the band axis and the value on the linear or log axis. Rows that share a category form one box. Add `series` to draw boxes of several series side by side in each category, such as p50 and p95 latency by region.
- The box runs from the first quartile to the third, and the thicker line across it is the median, so it stands out without colour. Enterprise's box runs from `60.75` to `86.75` days, with the median at `68.5`.
- Quartiles are the type 7 quantiles of R, NumPy, pandas and a spreadsheet's `QUARTILE.INC`, so a reader gets the same numbers from the same rows. The median of an even count is the mean of the two middle values: Mid-market's 8 deals have `33` and `35` in the middle, so its median is `34`.
- Each whisker reaches the furthest value within 1.5 interquartile ranges of the box. Values beyond that are outliers, drawn as rings at their values: SMB's 58-day deal and Enterprise's 180-day deal.
- Statistics are exact decimals, so the median of `"0.1"` and `"0.2"` is `0.15`, and each prints with the most decimal places any value in the mark has, plus up to two where a quartile falls between two values.
- A row without a value is skipped and counted in an `I041` note. A value that is not a number fails with `E022` naming its cell.
- Use a band `y` axis for horizontal boxes when category names are long, as the valuation multiples in the gallery are.
- Hover a box for `Enterprise | n 8 | min 48 | q1 60.75 | median 68.5 | q3 86.75 | max 180 | whiskers 48 to 95`, or an outlier for its row. The crosshair reads each box's median and quartiles, `68.5 (60.75 – 86.75)`. The outline lists every row as written, then a table of each box's count and seven statistics.

## Small multiples

One chart per value of a field, in a grid of panels on one set of scales. Monthly active users with one panel per platform, and the release date marked in each:

```json
{
  "chart": 1,
  "title": "Mobile users kept growing through the June redesign while web declined",
  "x": { "type": "time" },
  "y": { "type": "linear", "label": "Monthly active users (m)" },
  "facet": { "field": "platform", "domain": ["Android", "iOS", "Web", "Desktop"] },
  "data": [
    { "platform": "iOS", "month": "2026-05-01", "users": "3.96" },
    { "platform": "iOS", "month": "2026-06-01", "users": "4.11" },
    { "platform": "iOS", "month": "2026-07-01", "users": "4.25" },
    { "platform": "Android", "month": "2026-05-01", "users": "6.57" },
    { "platform": "Android", "month": "2026-06-01", "users": "6.75" },
    { "platform": "Android", "month": "2026-07-01", "users": "6.92" },
    { "platform": "Web", "month": "2026-05-01", "users": "3.47" },
    { "platform": "Web", "month": "2026-06-01", "users": "3.44" },
    { "platform": "Web", "month": "2026-07-01", "users": "3.40" },
    { "platform": "Desktop", "month": "2026-05-01", "users": "1.15" },
    { "platform": "Desktop", "month": "2026-06-01", "users": "1.15" },
    { "platform": "Desktop", "month": "2026-07-01", "users": "1.14" }
  ],
  "marks": [
    { "type": "line", "x": "month", "y": "users" },
    { "type": "rule", "x": { "value": "2026-06-01" }, "text": "Redesign", "dash": true, "tone": "neutral" }
  ]
}
```

- `facet.field` names the field that picks each row's panel. Every mark draws in every panel with that panel's rows, and a mark of constants, such as the rule here, draws once in each.
- Panels follow `facet.domain`, else the order values first appear in `data`. A chart holds up to 24 panels.
- Every panel shares the `x` and `y` scales, so Desktop's line sits as low in its panel as its users are few. There is no scale per panel: panels on one scale compare at a glance.
- `columns` sets the most columns; the default is the square root of the panel count, rounded up. On a narrow page the grid takes fewer columns, down to one, so no plot is narrower than 120 px.
- Each panel is titled with its value. `y` tick labels sit beside the first column and `x` tick labels below the last panel of each column; the legend and the axis titles appear once.
- Stacks and their totals belong to a panel, so stacked bars with `total` show each panel's own sums.
- Bubbles share one size scale across the panels, with one size legend above the grid, so a circle's size reads the same in every panel. Each bubble's label stays inside its panel's column.
- A waterfall, a histogram, a box plot, a donut or a heatmap cannot be faceted, and `height` does not apply: each panel's height follows its width.
- The outline has one section per panel, headed `platform: iOS`, with that panel's rows.

## A log axis

When values span orders of magnitude, `"type": "log"` gives equal ratios equal lengths. Two engines' throughput, each about ten times higher every two years:

```json
{
  "chart": 1,
  "title": "Both engines gained about a decade of throughput every two years",
  "x": { "type": "time", "format": "%Y" },
  "y": { "type": "log", "label": "Records per second" },
  "data": [
    { "year": "2010", "engine": "Batch", "rate": "120" },
    { "year": "2018", "engine": "Batch", "rate": "520000" },
    { "year": "2026", "engine": "Batch", "rate": "2600000000" },
    { "year": "2010", "engine": "Streaming", "rate": "3.5" },
    { "year": "2018", "engine": "Streaming", "rate": "27000" },
    { "year": "2026", "engine": "Streaming", "rate": "160000000" }
  ],
  "marks": [
    { "type": "line", "x": "year", "y": "rate", "series": "engine", "label": "engine" },
    { "type": "rule", "y": { "value": "1000000" }, "text": "Target", "dash": true }
  ]
}
```

- Ticks sit at powers of ten, with 2 and 5 between them when there is room. Labels go through `format`, so `0.002` prints as written and `1000000` as `1,000,000`.
- Without `domain`, the axis spans whole decades around the values; a short chart labels every second or fifth decade.
- A value written as a power of ten, such as `"1000000"` or the JSON number `1e6`, sits exactly on its grid line.
- Every value, and each end of `domain`, must be above zero. A `bar`, a stacked `area` and an `area` without `y2` draw from zero, which a log axis does not have; an `area` with `y2` draws the band between two values.

## Values that fail loudly

A chart that draws a wrong number is worse than one that does not draw. These fail with an error naming the JSON path:

- `"6,538.76"` on a linear axis (`E022`): write `"6538.76"`, and set `format` for thousands separators on the ticks.
- A field no row has, such as `"y": "chnage"` (`E021`).
- A member the spec does not define, such as `"colour"` (`E021`).
- A value outside an authored `domain` (`E022`): Merlion never clips a mark.
- A ninth series (`E023`): fold the smallest into "Other" or split the chart.
- A stack that reaches past an authored `domain` (`E022`): the message names the stack and the sum it reaches.
- `stack` without `series`, or on an area with `y2` (`E021`).
- A negative value or a stack that sums to zero under `"stack": "normalize"`, or a `domain` other than `[0, 100]` on its axis (`E022`).
- A candle whose high is below its open or close, or whose low is above them (`E022`).
- Zero or a negative value on a log axis (`E022`), or a bar on one (`E021`).
- A slice of zero, a negative value, or no value (`E022`): leave the row out, or fold it into another slice.
- Two rows with the same series in an `arc` (`E022`), or an `arc` beside another mark or under `x` and `y` (`E021`).
- A waterfall total whose written value differs from its running sum, a waterfall row without a category or value, or a category out of row order (`E022`).
- Two rows for the same cell of a heatmap, or a cell value outside `fill.domain` (`E022`); a `cell` mark beside another mark or on an axis that is not `band` (`E021`).
- A histogram `step` of zero or less, or one that gives more than 200 bins (`E022`): widen the step. A histogram beside a mark other than a rule or span, or on a log axis (`E021`).
- A 25th panel, or a panel value outside `facet.domain` (`E022`); `facet` on a donut or heatmap, or beside a waterfall, a histogram, a box plot or `height` (`E021`).

`merlion check --chart` and `checkChart` report every problem at once, each with its line and column.

## Interaction

Every item carries a `<title>` tooltip, but a tooltip shows one point at a time. Comparing two series in one month, or narrowing a year to a quarter, would otherwise mean replacing the SVG with a canvas chart. Inside [`<merlion-view>`](/guides/viewer/), a chart can be read and narrowed without that. The viewer reads the values the SVG already carries and never re-renders it:

```html
<script type="module">import "@fractalboxdev/merlion-view";</script>

<merlion-view link="costs">
  <svg class="merlion merlion-chart" …>…</svg>  <!-- renderChart(costs) -->
</merlion-view>
<merlion-view link="costs">
  <svg class="merlion merlion-chart" …>…</svg>  <!-- renderChart(headcount) -->
</merlion-view>
```

- **Crosshair.** Point at the plot and a guide snaps to the nearest month. The readout lists every series at that month, with each value exactly as the spec wrote it: `118.0`, not `118`. On a normalised stack each row adds the segment's share: `412.6 (39.6%)`. On a chart with a band `y` axis, such as the dumbbell above, the guide is horizontal and snaps to a team. With the chart focused, arrow keys move it point by point, and a screen reader announces each readout.
- **Linked charts.** The two charts share `link="costs"`, so pointing at March on the costs chart moves the headcount chart's crosshair to March too.
- **Small multiples.** Point at a panel and the guide snaps within that panel; the readout is headed with the panel and the key, `iOS · 2026-06-01`. Arrow keys walk each panel's keys in turn, and a legend entry hides its series in every panel.
- **Legend.** Click a legend entry, or press `1` to `8`, to hide that series with its labels. Axes and stacks keep their place, so a hidden stack segment leaves a gap. **Show all** brings every series back.
- **Brush.** Drag across a `time`, `linear` or `log` x axis and the host receives a `merlion-brush` event with the range in data units. The viewer does not redraw the chart. Your page re-renders it with that range as the domain:

```js
host.addEventListener("merlion-brush", (e) => {
  // `detail` is null when a tap or Esc clears the brush: draw every month again.
  const range = e.detail && [e.detail.from, e.detail.to]; // "2026-03-01T00:00:00Z", "2026-06-15T00:00:00Z"
  const [lo, hi] = range ? range.map(Date.parse) : [-Infinity, Infinity];
  const data = costs.data.filter((row) => Date.parse(row.month) >= lo && Date.parse(row.month) <= hi);
  const x = range ? { ...costs.x, domain: range } : costs.x;
  const { svg } = renderChart({ ...costs, data, x }, { width: 640 });
  if (!svg) return; // nothing left in the range, or a rule or span outside it: keep the chart
  host.querySelector("svg").replaceWith(new DOMParser().parseFromString(svg, "image/svg+xml").documentElement);
});
```

`from` and `to` are numbers on a `linear` or `log` axis and UTC instants on a `time` axis, the forms `x.domain` accepts. On a `log` axis the range follows the axis: a drag across its middle third spans the middle third of its decades. An authored domain must hold every value the chart draws, so the handler keeps only the rows inside the range; a `rule` or `span` at a constant position outside it still fails, and the handler then keeps the chart as drawn. It replaces only the `<svg>`, so the host keeps its controls and state. Zoomed in, a drag pans instead of brushing. With JavaScript off, the chart is the static SVG with its tooltips. The exact rules are in [chart-interaction.md](/reference/specs/chart-interaction/).

A donut or pie has no axes, so it has no crosshair or brush. Point at a slice, its label or its legend entry and the readout shows its value and share while the other slices dim; with the chart focused, arrow keys walk the slices clockwise. The legend hides a slice as it hides a series, and the ring keeps a gap where it was. The donut and the pie [above](#donuts-and-pies) work this way.

A heatmap has no crosshair or brush either. Point at a cell or its label and the readout shows its row, its column and its value, the cell takes an outline, and a line on the legend's strip marks where the value sits on the scale. With the chart focused, the left and right arrow keys walk the cell's row and the up and down keys its column. The [heatmap above](#heatmaps) works this way.
