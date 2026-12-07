# ADR-0025: Distributions as a `histogram` mark with exact bin edges

- **Status:** Proposed
- **Date:** 2026-12-04

## Context

Analyst reports show a distribution with a histogram: deal sizes across a quarter's closed deals, request latencies against a service-level target, the daily returns of an index. Each bar is a range of values, and its height is the number of rows whose value falls in it.

A `merlion-chart/1` spec ([chart.md](../chart.md)) cannot draw one today. A host can count rows into bins itself and draw `bar` marks on a band axis, but then the spec carries counts the author never wrote, the axis is a list of category labels in place of a number line, rules such as a median or a 95th percentile cannot sit at their value, and nothing checks that a value on an edge went into the right bin.

Four properties constrain the design:

- Bin membership is a comparison at the edges. In binary64, `0.1 + 0.2` is `0.30000000000000004`, so an edge computed as `0.1 × 3` misplaces a value written as `0.3`, and a decimal string longer than 17 digits loses the digits that place it above or below an edge.
- The cost of a value must stay bounded. A value can be written with thousands of digits; a comparison that reads every digit of every value against every edge costs the product of the row count, the bin count and the digit count.
- Edge labels must not overlap. A histogram has many more edges than a linear axis has ticks, and a chart can be 240 px wide.
- The viewer's chart module has about 20 bytes of its size budget left ([chart-interaction.md](../chart-interaction.md#performance-and-budgets)).

## Decision

`histogram` is a mark type on a linear `x` axis and a linear `y` axis. It takes one field, `x`; each row's value is one value. `bin.step` sets the width of every bin and `bin.anchor` a value that lies on an edge, so edges lie at `anchor + k × step` for every integer `k`. Without `step`, the step is the nice step (1, 2 or 5 × 10^e) for ⌈log₂ n⌉ + 1 bins over `n` values, Sturges' rule, raised to one unit of the last written digit of the most precise value and to four units in the last place of the extent's binary64 value, and made finer while an end edge would pass the binary64 range; so a default step never splits whole numbers into half-unit bins, and its edges always round to distinct, finite binary64 values. The bins cover the authored `x` domain, or every value drawn on `x`, rules and spans included. Each bin is `[a, b)`; the last is `[a, b]`.

Edges are exact decimals: the `k` of the first and last edges comes from exact floor and ceiling division by the step, whose coefficient is limited to 19 significant digits so that the division keeps a 64-bit divisor, and each edge from exact addition. A value's bin comes from binary search over the edges, comparing decimals digit by digit until the first digit that differs. A chart draws at most 200 bins, so a value costs at most 8 comparisons, each no longer than the value itself. Fuel counts one unit per value and one per bin, and every edge and count counts toward the drawn-text limit before its text is built.

The `y` axis counts rows: its ticks are whole numbers, and a chart with a histogram holds that one histogram, and rules and spans beside it. A bar covers its bin less 0.5 px at each side, so neighbouring bars stand 1 px apart. Tick labels sit at edges; the labelled edges are every `m`-th edge of the lattice for the smallest `m` of 1, 2, 5, 10, … whose labels keep 8 px apart.

The mark group carries `merlion-chart-bar`, and each bin carries its range in `data-merlion-x`, its upper edge in `data-merlion-x2` and its count in `data-merlion-y`, so the viewer's crosshair reads each bin as a bar entry: the readout is the range and the count. A range reads as no number, so linked hover passes a histogram by; the viewer change that makes a histogram decline to follow costs 6 bytes of its budget.

## Options considered

| Option | Buys | Costs |
|---|---|---|
| **Edges at `anchor + k × step`, exact decimals, binary search** | Every value counts in the bin a reader computes by hand, at any length; edges sit at round values the author chose | A 19-digit limit on the step, and exact division code in the core |
| Edges from `min + k × (max − min) / b` | No `step` to choose | Edges at values such as 13.87 that no reader would pick, and that move whenever a value is added |
| Binary64 edges and comparisons | Short code, no decimal arithmetic | A value written on an edge counts in the bin below when the edge rounds up; long decimal strings lose the digits that decide their bin |
| Counts precomputed by the host, drawn as `bar` marks | No new mark | Derived numbers in the spec, a category axis that holds no rule at a value, no check on edge membership |
| `series` with overlaid or side-by-side bins | Compares distributions in one chart | Overlaid bars hide each other without transparency, side-by-side bars halve every bin, and a stacked histogram shows the shape of the bottom series alone; small multiples compare distributions without these costs |
| `normalize` to share of rows | Compares distributions of different sizes | A second `y` meaning and percent formatting for one mark; the outline already gives every count |
| A log `x` axis | Shows long tails over decades | Equal steps of value draw at unequal widths, so bar area no longer tracks count; log bins need their own edge rule |
| Bars that touch | The common default in plotting tools | Two neighbouring bins of similar height read as one wide bar, and an empty bin between two bars is hard to see |
| A wider gap, as a bar chart's 28% | Separate bars | Reads as categories, not as a number line divided into ranges |
| Freedman–Diaconis or Scott's rule for the default step | Better bins for large samples | Needs quartiles or the standard deviation; Sturges needs only the count, and the result is rounded to a nice step either way |

## Criteria

Exactness at the edges decided the arithmetic: the chart's other forms keep values exact ([ADR-0022](0022-waterfall-mark.md)), and a histogram that miscounts a value on an edge is wrong in a way a reader cannot see. Bounded cost per value decided the bin limit and the search. Readability at 240 px decided the stride rule for edge labels and the 1 px gap. The viewer budget decided reusing `merlion-chart-bar` and the existing attributes over a new module.

## Consequences

- Easier: a distribution is a spec of the rows as recorded, with each bin's range and count in its tooltip, its attributes and the outline.
- Easier: a median, a percentile or a target sits on the same number line as the bins, as a `rule` or a `span`.
- Harder: comparing two distributions takes two charts.
- Harder: a step with more than 19 significant digits, or one that gives more than 200 bins, fails; the author widens the step.
- Expensive to reverse: the member `bin` with `step` and `anchor`, the range text `[a, b)` in `data-merlion-x`, and the rule that the last bin is closed.
- Unmeasured: no reader study compares a 1 px gap with touching bars, or Sturges' rule with other default steps, on these exhibits.
