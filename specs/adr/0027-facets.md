# ADR-0027: Small multiples as a root `facet` on shared scales, one panel group per value

- **Status:** Proposed
- **Date:** 2026-12-04

## Context

Analyst reports compare one measure across the values of a dimension by repeating a small chart per value: quarterly revenue with one panel per region, monthly active users with one panel per platform, a price with one panel per ticker. A `merlion-chart/1` spec ([chart.md](../chart.md)) draws one plot. Six regions as six series on one bar chart crowd each category with six bars and spend six colours of the eight; six specs rendered side by side each compute their own domain, so a region of $50m fills its plot as fully as one of $450m, and the reader compares tick labels instead of bars.

Repeating a chart raises five questions:

- **Scales.** Panels compare only when a value sits at the same place in each. A scale per panel shows each panel's shape better and hides the differences between panels.
- **Marks that read every row.** A waterfall's running sum runs through every row in order, a histogram's bins and their width come from every row, a box summarises every row of its category, a donut is one ring of the whole, and a heatmap is already a matrix of two categories.
- **Layout at phone widths.** Three columns of plots at 320 px leave each plot under 80 px wide, too narrow for four bars and their labels.
- **Cost.** A constant mark, such as a target rule, draws once per panel, and the panel titles and every panel's band ticks repeat text. The fuel and drawn-text limits must count each copy.
- **The viewer.** The chart module reads one plot box from the root, and with box plots it sits 8 bytes under its 3.5 KB budget.

## Decision

A root `facet` object names a field, and optionally the most `columns` (1–8) and the panel values in order (`domain`, 1–24). Each panel draws every mark with the rows of its value; a constant mark draws in every panel. Panels follow `domain`, else first appearance in `data`. A 25th value fails with `E022` at its first row; a value outside `domain` fails with `E022` once per value. `facet` in an arc chart or a heatmap, a waterfall, a histogram or a box plot in a faceted chart, `height` with `facet`, and a facet field that is null in every row fail with `E021`.

Every panel shares the chart's `x` and `y` scales, series and legend; there is no scale per panel. Stacks group by panel and key, so each panel's totals are its own, and stack diagnostics name the panel. Bubbles keep one size scale across the panels; its largest radius follows the column's width, by the rule a chart applies to its own width, so circles fit a panel's plot, and one size legend sits above the grid.

Every panel has the same plot box. The grid takes `columns`, by default the square root of the panel count rounded up, and drops a column while a plot would be under 120 px wide. A plot is two thirds of its column's width tall, from 110 to 260 px, or follows the categories on a band `y` axis. On a continuous `x` axis, a narrow plot keeps every second, fifth, tenth, … tick, so tick labels never touch. Panel titles sit above each plot; `y` tick labels appear in the first column only and `x` tick labels below the last panel of each column; the legend and axis titles appear once.

The SVG root carries `data-merlion-facet` in place of `data-merlion-plot`. Each panel is a `merlion-chart-panel` group carrying `data-merlion-panel` and its own `data-merlion-plot`, with its title, axes, marks and labels inside. The outline has one section per panel. In the viewer, `interact-chart` loads `interact-facet.js` for a root with `data-merlion-facet`: a crosshair per panel, a readout headed `{panel} · {key}`, a keyboard walk through every panel's keys, and the legend toggle across panels. The readout, legend and hit-test helpers live in `interact-chart-dom.js`, which both modules import beside the DOM-free `interact-chart-model.js`, so the facet module fits the 1.25 KB budget of an optional module. The loader for the facet module takes the chart module past 3.5 KB, so the chart module's budget is 4 KB.

## Options considered

| Option | Buys | Costs |
|---|---|---|
| **Root `facet`, shared scales, one plot box per panel** | Panels compare by position; one spec, one checker, one legend; the mark rules apply unchanged inside each panel | A plot is smaller than a full chart's; panels of small values show little shape |
| A scale per panel (`"y": "independent"`) | Each panel's shape fills its plot | Panels read alike whatever their size, and the reader must compare every tick label; each panel needs its own tick labels, which the grid otherwise shares |
| Series per value on one plot | No new member | Six regions crowd each category with six bars, spend six of eight colours, and overlap as lines |
| A host-side grid of separate specs | No change to the core | Each spec computes its own domain, so the scales differ unless the host computes and writes one; no shared legend or outline |
| Facets by two fields (`row` and `column`) | A matrix of panels | A second layout dimension and its rules for a case the single field with `columns` mostly covers |
| Crosshair inside `interact-chart.js` | No new module | A panel-aware crosshair costs several hundred bytes in a module that every axis chart loads |
| A facet module with its own copies of the helpers | No change to the chart module | About 1.8 KB gzipped, past the 1.25 KB optional-module budget |

## Criteria

Comparison across panels, the reason to draw small multiples, ruled out a scale per panel. One spec with one legend and outline ruled out series on one plot and host-side grids. Readable plots at 320 px set the 120 px floor that drops columns. The viewer budgets ruled out the crosshair in the chart module and a facet module that copies its helpers; only the facet module's loader goes into the chart module.

## Consequences

- Easier: regional, per-platform and per-ticker comparisons are one spec, checked like every other, with each panel's rows in its own outline section.
- Easier: a target, a release date or a threshold written once as a constant mark draws in every panel.
- Harder: layout places marks into one of several plot boxes, so each placement rule reads its bounds from the panel's frame; stacking groups by panel as well as key.
- Harder: `interact-chart-dom.js` is a third chart module, and two modules depend on its behaviour.
- Expensive to reverse: the member name `facet` and its `field`, `columns` and `domain`; the root attribute `data-merlion-facet`; the class `merlion-chart-panel` with `data-merlion-panel` and its own `data-merlion-plot`; the class `merlion-chart-panel-title`.
- Unmeasured: no reader study sets the 120 px floor or the two-thirds aspect of a panel's plot.
- Open: a histogram or box plot per panel needs bins or boxes grouped by panel as well as by category, with per-panel counts in the outline and tooltips; a faceted chart refuses both until then.
