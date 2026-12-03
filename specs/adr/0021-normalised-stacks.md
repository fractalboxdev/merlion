# ADR-0021: Normalised stacks as `"stack": "normalize"`, placed in exact billionths of each stack

- **Status:** Proposed
- **Date:** 2026-12-03

## Context

A stacked bar or area ([chart.md § Stacking](../chart.md#stacking)) shows how a total splits and how the total moves. Analyst reports also need the split alone: a revenue mix by quarter, market share over time, survey answers by group. There, each stack is a whole, and a segment's length must be its share of that stack, whatever the stack's size.

Without a normalised stack, an author divides each value by its stack's total before writing the spec. That loses the values the reader came for: the tooltips, `data-merlion-*` attributes and outline print `34.4` instead of `412.6`. Shares written to one decimal rarely sum to 100, so stacks end at 99.9 or 100.1 and the top edge of the chart is ragged. The author also has to recompute every share when one value changes.

Computing the shares in the renderer raises the questions arcs raised ([ADR-0020](0020-arc-mark.md)). A segment's ends are ratios of exact decimal sums, and binary64 ratios computed one by one drift, so neighbouring segments overlap or leave gaps and a stack's end misses 100. A share printed from a binary64 ratio can round the wrong way at a half. A share is undefined for a negative part or a stack that sums to zero.

## Decision

`stack` takes a third value, `"normalize"`, on the marks that already stack. A normalised stack keeps every rule of a stack and adds these:

- Each stack's total is the exact decimal sum of its values as written. Each segment end is the exact cumulative share, counted in billionths of the total and rounded half up once, then divided by `10^7` into percent. The first end is 0 and the last is 100 exactly, and each segment starts where the one below it ends, because both read the same count.
- A ratio reads the 19 leading digits of each value and decides the rounding from them, unless the exact count, in `n` units, lies within `2n × 10^-18` of a half; then one exact remainder corrects the estimate. Each end is computed once, and the next segment starts from it. A normalised item takes a fixed number of passes over the digits of its stack's sum, as a plain stacked item does, and costs the same two fuel units.
- Shares are defined only for parts at or above zero. A negative value and a stack that sums to zero fail with `E022` at the JSON path of the value.
- The value axis is a 0 to 100 percent axis. An authored `domain` there must equal `[0, 100]` exactly. Its tick labels take the suffix `%` unless the axis `format` sets `suffix`. Other marks on that axis read in percent, so a reference rule at 50 marks half.
- Each segment keeps its value as written, and carries its share beside it in `data-merlion-share`, its `<title>`, the outline's `share` column and the viewer's crosshair readout. The share is printed by the rule for arc slices: one decimal, rounded half up from the exact ratio, `<0.1%` above zero.
- `total` writes the absolute total beyond the 100% end, so a survey chart shows each group's respondent count.

## Options considered

| Option | Buys | Costs |
|---|---|---|
| **`"stack": "normalize"`** | One member chooses how a mark stacks; every stacking rule, error and test applies unchanged; the keyword is the one Vega-Lite uses | `stack` holds a boolean or a string |
| A separate `normalize: true` member | `stack` stays a boolean | A member that means nothing without `stack: true`, and a fourth error for that pair |
| Shares written by the author | No renderer change | Values lost from the output, ragged 100% edges, shares recomputed by hand |
| Ends as binary64 ratios, `cum / total × 100` | No ratio arithmetic | Neighbouring segments meet only when two independent roundings agree; shares can round the wrong way at a half |
| Ends as the correctly rounded binary64 value of the exact rational | One rounding instead of two | Rational-to-binary64 rounding for every end; no position differs at the geometry's two decimals, since 10^-7 percent of a 2,000 px plot is 2 × 10^-6 px |
| Negative parts allowed, normalised by absolute value or per side | Diverging survey scales | A share of a mixed-sign stack has no single meaning; a diverging stack is its own form |
| A 0 to 1 axis with a percent format | Shares as fractions, as Vega-Lite places them | Rules and domains written as fractions while ticks, tooltips and shares print percent |
| Any authored domain on the axis | Zooming into a band of shares | A chart never clips a mark ([chart.md § Axes](../chart.md#axes)), and every stack reaches 100 |
| Each count by binary search over exact products | Short code, no estimate to prove | About 70 products of the whole sum per segment; sums of `1e307` and `1e-323` span 631 digits, and 10,000 such items take 17× the plain stack |

## Criteria

Values as written in the output, which every chart keeps, ruled out author-computed shares. Exact ends that meet and finish at 100, from one computation per end, ruled out binary64 ratios; the extra rounding of the billionths count is invisible at two decimals and keeps every end an integer count a test can check exactly. One unit on the axis, the ticks, the shares and the readout chose percent over fractions.

## Consequences

- Easier: a mix or share chart is a stack spec with one changed member, and its values, shares and totals are all checkable in the SVG and the outline.
- Easier: the arc slice and the normalised segment print shares by one function, so the two forms agree on every value.
- Harder: a spec's units on the value axis depend on its marks. A mark beside a normalised stack must be written in percent, and a plain stack on the same axis is checked against 100.
- Expensive to reverse: the keyword `"normalize"`, the attribute `data-merlion-share` on axis-chart items, the outline's `share` column and the readout's ` ({share})` suffix.
- Unmeasured: no reader study compares the totals beyond the stack with totals in a separate column or in the category labels.
