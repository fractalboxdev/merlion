# ADR-0020: Part-to-whole splits as an `arc` mark in a chart without axes

- **Status:** Proposed
- **Date:** 2026-12-03

## Context

A `merlion-chart/1` spec ([chart.md](../chart.md)) draws marks on two axes. It has no way to show how one whole divides among a few parts: an ownership split, a budget by category, a vote share. Bars side by side show the parts but not that they sum to a whole; a stacked bar of one category shows the sum but reads as a quantity, not a share. Hosts that need a split hand-draw an SVG, which loses the chart checker, the theme tokens, the outline and the exact values in `data-merlion-*`.

A ring of slices has no axes, so it fits neither the spec's required `x` and `y` nor the layout, which sizes margins from tick labels and places every item by a scale. Mermaid's own `pie` diagram is on the compatibility roadmap ([roadmap.md](../roadmap.md)) and needs the same geometry.

Two numeric questions come with a ring. Slice angles computed one by one in binary64 drift from 360° in total, so the last slice either overlaps the first or leaves a gap. Shares printed from binary64 ratios can round the wrong way at a half: `1.005` of `10` is `10.05%`, but its binary64 ratio is just below that and prints `10.0%`.

## Decision

`arc` is a mark type, and a chart whose mark is an `arc` holds that one mark and has no axes: `x`, `y` and `height` are refused there with `E021`. Every row is a slice whose `theta` value is its size and whose `series` names it; slices take the series colours, and a row-level `tone` field turns context slices grey. The total and every ratio use exact decimal arithmetic on the values as written. Angles count in hundredths of a degree, and the largest slice takes the remainder, so the angles sum to exactly 360°. A label sits inside its slice when it fits and in a column beside the ring otherwise. The spec reader returns an arc chart as its own kind, and the arc path resolves, lays out and draws it apart from the axis charts.

## Options considered

| Option | Buys | Costs |
|---|---|---|
| **An `arc` mark in a chart without axes** | One spec format, one checker, one set of errors and one host API; series colours, the legend, the outline and `data-merlion-*` work as on other charts | The spec gains a second shape: `x` and `y` are required except in an arc chart, and an arc cannot share a chart with any other mark |
| A separate `merlion-pie/1` format | Each format's rules stay simple | A second reader, checker, error table and host entry point for one mark; hosts branch on the format before rendering |
| An arc on a band axis, with angles as a polar `y` | Keeps `x` and `y` required | Axes nobody draws: tick labels, margins and grid lines that the layout must suppress, and errors that name axes the author never wrote |
| A Mermaid `pie` diagram only | Mermaid-compatible source | Mermaid's `pie` has no field binding, no exact values in the output and no neutral slices; the roadmap adds it as a source later |
| Angles rounded one by one in binary64 | No decimal arithmetic | A total off 360° by rounding, so the ring shows a gap or an overlap |

## Criteria

One host API and one error table ruled out a separate format. Errors that name only what the author wrote ruled out a hidden band axis. Exact values in the output, which every chart keeps, ruled out binary64 ratios and the Mermaid-only route.

## Consequences

- Easier: a split is a chart spec with one mark, checked like every other, with each slice's value and share in its tooltip, its attributes and the outline.
- Easier: a Mermaid `pie` source can later map onto the same mark and geometry.
- Harder: the spec reader returns two kinds of chart, and every rule that reads `x` or `y` applies only to the axis kind.
- Expensive to reverse: the member names `theta`, `inner` and `centre`, and the classes `merlion-chart-slice`, `merlion-chart-leader`, `merlion-chart-inside` and `merlion-chart-centre`.
- Unmeasured: no reader study compares the inside-or-column label rule with a legend alone.
