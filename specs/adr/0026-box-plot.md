# ADR-0026: Box plots as a `boxplot` mark with exact type 7 quartiles and Tukey whiskers

- **Status:** Proposed
- **Date:** 2026-12-04

## Context

Analyst reports compare distributions across categories: salary bands by level, valuation multiples by sector, response times by region. A box plot summarises each category's values as a box from the first to the third quartile, a line at the median, whiskers to the furthest values inside a reach from the box, and the values beyond the whiskers as dots. The reader compares medians, spreads and tails at once, where a bar of means hides all three.

A `merlion-chart/1` spec ([chart.md](../chart.md)) cannot draw one today. A host can compute the five numbers and draw `interval`, `rule` and `dot` marks, but then the spec carries numbers the author never wrote, the reader cannot tell which quartile method produced them, and each box takes three marks whose tooltips name none of its statistics.

Four properties constrain the design:

- Quartiles have no single definition. Hyndman and Fan list nine; R's `quantile`, NumPy, pandas and Excel's `QUARTILE.INC` default to the one they call type 7, Excel's `QUARTILE.EXC` and Minitab use type 6, and Tukey's hinges are a tenth. For the values `6, 7, 15, 36, 39, 40, 41, 42, 43, 47, 49`, type 7 gives a first quartile of `25.5`, type 6 gives `15` and Tukey's hinge gives `25.5`. A chart that does not state its method shows a box no reader can reproduce.
- Every statistic is a value or a quarter-weighted mean of two neighbouring values, so it has an exact decimal form at most two fractional digits longer than its values. Computed in binary64, the median of `0.1` and `0.2` prints `0.15000000000000002`, and a fence compared in binary64 can classify a value on it as an outlier.
- A box summarises many rows, so its cost grows with the sort, not only the row count: `n log n` comparisons, each reading up to the shorter value's digits.
- Colour never carries meaning alone ([chart.md](../chart.md#series-and-colour)), so the median line must stand apart from the box's edges in greyscale.

## Decision

`boxplot` is a mark type on one `band` axis and one `linear` or `log` axis, in either orientation. It reads one raw value per row; rows that share a category, and with `series` a series, form one box. Boxes of several series in one category sit side by side in series order, as grouped bars do.

Quartiles are type 7: with `n` sorted values `x₀ … xₙ₋₁` and `h = (n − 1) × k / 4` for quartile `k`, the quartile is `x⌊h⌋ + (h − ⌊h⌋) × (x⌊h⌋₊₁ − x⌊h⌋)`. The median of an even count is the exact mean of the two middle values. Whiskers follow Tukey: each reaches the furthest value within 1.5 interquartile ranges of its box edge, and ends at the edge when no value lies between the fence and the edge. Values beyond the fences are outliers. Every statistic and fence is computed and compared as an exact decimal on the values as written, and prints in plain decimal notation with the mark's precision, the most fractional digits any of its values has, or more where a quarter weight needs them.

A box draws as a 20% fill of its colour with a 1.25 px outline from `q1` to `q3`, a 2.5 px median line across it, a 1.25 px whisker from each edge to its end with a cap half the box's width, and each outlier as a 3 px ring filled with the background colour. The mark group carries `merlion-chart-bar`, so each box is a crosshair entry keyed by its category and valued by its median, and the item carries `data-merlion-n`, `-min`, `-q1`, `-q3`, `-max`, `-lower` and `-upper`. The viewer's readout appends ` ({q1} – {q3})` to the median when an entry carries `data-merlion-q1`.

Each value costs one fuel unit plus `⌈log₂ R⌉` for its share of the sort, where `R` is the number of rows the mark draws.

## Options considered

| Option | Buys | Costs |
|---|---|---|
| **Raw values, type 7 quartiles, Tukey whiskers, exact decimals** | Every number reproduces in R, NumPy, pandas and a spreadsheet's `QUARTILE.INC`; no value or fence depends on binary64 rounding | One quartile method; a reader who expects type 6 or hinges sees different boxes on small samples |
| Precomputed statistics in the spec (`min`, `q1`, `median`, `q3`, `max` members) | The host's method, any method; no sort in the core | Numbers the author derived elsewhere, no outliers without their rows, and no check that the five agree with any data |
| Tukey's hinges (medians of the halves) | The original box plot | Differs from every spreadsheet and data-frame default the reader can check against |
| Type 6 (`QUARTILE.EXC`) | Minitab and SPSS agree | Excel returns an error for fewer than three values; R and NumPy disagree |
| Whiskers to the minimum and maximum | No outliers to explain | A single extreme value stretches the whisker and hides that it is one value |
| Whiskers at the 5th and 95th or 10th and 90th percentiles | Common in finance exhibits | A second quantile rule to state, and the dots beyond them are no longer outliers by any fixed reach |
| A `whisker` member setting the reach or the rule | Every convention at once | A member every reader must check before reading the chart; deferred until a report needs one |
| Binary64 arithmetic | Simpler code | A median of `0.1` and `0.2` prints `0.15000000000000002`, and a value on a fence can fall either side of it |
| A box plot module in the viewer | Space for a five-number readout | A fetch per box plot page; the crosshair's bar entries already key, light and walk the boxes |
| The quartiles in `data-merlion-y2` | No new attribute | The viewer reads `y2` as a range end and prints `median – q3` |

## Criteria

Reproducibility decided the method: a reader checking a box against a spreadsheet or a data frame gets the same numbers with the defaults of R, NumPy, pandas and `QUARTILE.INC`. Exact decimals decided the arithmetic, as for stacks and waterfalls: a value on a fence is inside, and a median prints the decimal the reader computes by hand. Reusing `merlion-chart-bar` keeps the crosshair, keyboard walk and legend for boxes at 14 bytes of viewer code.

## Consequences

- Easier: a box plot is a spec of the rows as collected, with every statistic in the box's tooltip, its attributes and the outline's box table, and every outlier's value as written in its own tooltip.
- Easier: a reader reproduces each box with the default quantile function of the tools analysts use.
- Harder: a host that already has five numbers per category, from a different method or from data too large to embed, cannot draw them as a box plot.
- Harder: on small samples the boxes differ from those of Tukey's hinges and type 6, which some statistics texts draw.
- Expensive to reverse: the mark type `boxplot`, type 7 and the 1.5 interquartile-range reach, the attributes `data-merlion-n`, `-min`, `-q1`, `-q3`, `-max`, `-lower` and `-upper`, and the classes `merlion-chart-box`, `merlion-chart-median`, `merlion-chart-whisker` and `merlion-chart-outlier`.
- Unmeasured: no reader study compares a 2.5 px median line on a 20% fill with a notch or a filled median marker.
