# ADR-0024: Bubbles as a `size` channel on `dot`, with area proportional to the value

- **Status:** Proposed
- **Date:** 2026-12-04

## Context

Analyst reports plot three measures of one entity on a scatter: companies by revenue growth against operating margin sized by revenue, countries by income against life expectancy sized by population. A `merlion-chart/1` spec ([chart.md](../chart.md)) draws every dot at 4.5 px, so the third measure has nowhere to go but a label. A bubble chart raises five questions a plain scatter does not:

- **What the size sets.** Readers compare circles by area. A radius proportional to the value makes a value twice another look four times as large.
- **The circular dependency.** The plot box depends on the margins and legend, the legend shows reference circles, and a circle's radius would naturally depend on the plot box.
- **Circles at the plot edge.** A domain fitted to the centres leaves half of each extreme circle outside the plot, over the tick labels.
- **Overlap.** Large circles cover small ones and labels collide, and a dense chart cannot label every circle at 240 px.
- **Exact limits.** A spec can bound the scale with a maximum, and a value just above it must fail even where binary64 reads both as the same number.

Slope charts, a line through two categories with labelled dots at both ends, share the label question: a label right of a first-column dot crosses its own line.

## Decision

`size` is a channel on `dot`, a field or a constant, whose values are linear values above zero. A sized dot draws a circle of radius `max(3, R × √(v / M))`, where `M` is the scale's top and `R = clamp(round(width / 30), 12, 24)` px depends on the chart width alone, so area is proportional to the value and the size legend is laid out before the plot. A top-level `size` object takes a legend `label` and an optional `max`; without `max`, `M` is the largest size by exact decimal comparison. A size above `max` fails with `E022` at its JSON path, compared on the decimals as written, and every bad size is reported in one check.

Each continuous axis of a chart with bubbles pads both ends by the largest drawn radius, at most a quarter of its length: ticks and domain are computed for the inner length, then the domain widens in proportion. A padded log domain is written to the root through a fixed-series `10^x` that returns exact powers of ten for integer exponents. Within a mark, circles draw largest first at 0.6 fill opacity with a 1 px outline in the series colour. Each label tries right, left, above and below its circle and takes the first place that stays in the plot and keeps 2 px from every circle and every earlier label; a label with no place is not drawn, and the bubble's tooltip leads with it.

The size legend shows the top, the smallest drawn size and the drawn size whose radius is nearest the middle of those two, each as written. The viewer reads a bubble as a dot entry and appends `, size {size}` to its readout.

For slope charts, a labelled dot in the first category of a band `x` axis labels to the left when a line has a point there, and the band starts `max(0, (2nL − w) / (2n − 1))` px in so those labels stay inside the plot. When that is more than half the plot, the labels go right as before.

## Options considered

| Option | Buys | Costs |
|---|---|---|
| **Area proportional to the value** | Circles compare as readers judge them | Small values need a floor radius to stay visible, which breaks proportionality below it |
| Radius proportional to the value | One multiplication | A value twice another draws four times the ink |
| **Largest radius from the width** | Radii and the legend are known before the plot box, in one pass | A tall, narrow chart draws the same circles as a short, wide one |
| Largest radius from the plot box | Circles scale with the plot | Legend height depends on radii, which depend on the plot, which depends on the legend: an iteration with no bound on its passes |
| **Pad every continuous axis by the largest radius** | Every circle inside the plot at every width, ticks unchanged | The authored domain widens; the padded log ends need an exact `10^x` |
| Clip circles at the plot edge | Domain as authored | A clipped circle misstates its area |
| **Drop labels that find no place** | No overlapping text at any width | A dense chart at 240 px names few circles; the tooltip and outline carry the rest |
| Leader lines or force-moved labels | More labels drawn | Many more passes, a layout that changes with every value, and crossing leaders |
| Legend values chosen by the author | Round numbers | Another member to validate; the drawn values as written already state the data |

## Criteria

Determinism and byte-identical native and WASM output ruled out iterative layouts: the radius scale, the padding and label placement each take one pass in a fixed order. Exact values in the output ruled out a binary64 comparison against `max`. Labels do not overlap at 240 and 320 px, which ruled out labelling every circle, and a check reports every bad size, not only the first.

## Consequences

- Easier: market maps and country comparisons are chart specs, checked like every other, with each bubble's size as written in its attribute, tooltip and the outline.
- Easier: a slope chart's first-column labels sit outside its lines from 320 px.
- Harder: a chart with bubbles pads its axes, so its `data-merlion-x-domain` is wider than the data or the authored domain.
- Expensive to reverse: the member names `size`, `size.label` and `size.max`; the root attribute `data-merlion-size-max`; the item attribute `data-merlion-size`; the classes `merlion-chart-bubble`, `merlion-chart-halo`, `merlion-chart-sizes`, `merlion-chart-size` and `merlion-chart-size-key`.
- Open: slope labels of close values in one category still overlap each other. Fixing that needs labels moved apart along `y` with leaders back to their dots, as arc labels in one column are, and a rule for when the moved labels no longer fit the plot's height.
- Unmeasured: no reader study checks the 0.6 fill opacity against other values for reading overlapped circles.
