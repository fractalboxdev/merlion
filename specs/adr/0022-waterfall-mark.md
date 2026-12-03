# ADR-0022: Bridges as a `waterfall` mark with a per-row measure and exact running sums

- **Status:** Proposed
- **Date:** 2026-12-03

## Context

Finance and analyst reports explain a change between two totals with a bridge: revenue from one quarter to the next by driver, EBITDA down to net income, budget to actual by variance. Each bar starts where the previous one ended, so the reader follows a running sum, and a total bar stands on zero.

A `merlion-chart/1` spec ([chart.md](../chart.md)) cannot draw one today. A stacked bar sums within a category, not across categories. A host can precompute each bar's start and end and draw `interval` marks, but then the spec carries numbers the author never wrote, the outline and tooltips show the derived ends instead of the changes, the colours come from a series field the host derives, and a closing total that disagrees with its steps draws without complaint.

Three properties constrain the design:

- A bridge is checked arithmetic. Readers trust it because the steps add up to the closing figure. Summed in binary64, `0.1` and `0.2` reach `0.30000000000000004`: the sum prints wrong, passes an authored bound of `0.3`, and differs from a written total of `0.3`.
- Skipping a row moves every bar after it. The rule that a mark skips a row with a missing value ([chart.md](../chart.md#values)) would silently misdraw a bridge.
- Colour never carries meaning alone ([chart.md](../chart.md#series-and-colour)). The `ok` and `danger` tokens that colour candles ([ADR-0017](0017-candlestick-direction.md)) have nearly the same luminance, so in greyscale an increase and a decrease of one fill look alike.

## Decision

`waterfall` is a mark type on one `band` and one `linear` axis. Every row is one bar, in row order. A `measure` field names each row's role: `relative` (the default) changes the running sum by the row's value, `total` draws the running sum from zero, and `absolute` draws its value from zero and sets the running sum to it. Running sums are exact decimal sums of the values as written; a position is the correctly rounded binary64 value of a sum, and every sum prints as plain decimal text.

A total's value is optional. Left out, the bar takes the running sum; written, it must equal the running sum exactly, or the chart fails with `E022` naming the sum. A row without a category or value fails with `E022`, and categories must follow row order on the band axis.

An increase draws hollow in the `ok` role and a decrease solid in the `danger` role, as rising and falling candles do; totals and absolute bars draw solid in the neutral `line` role and stand on the zero line. A 1 px `muted` connector joins each bar to the next at the running sum between them; none runs into an absolute bar. `total: true` writes each total and absolute bar's sum beyond its end.

The mark group carries `merlion-chart-bar` beside `merlion-chart-waterfall`, and each bar carries its change in `data-merlion-y` (`data-merlion-x` on a band `y` axis), its role in `data-merlion-measure` and its running sum in `data-merlion-sum`, so the viewer's crosshair reads each bar as a bar entry without a change to the viewer.

## Options considered

| Option | Buys | Costs |
|---|---|---|
| **A `waterfall` mark with a `measure` field, total checked when written** | The author writes the changes and the closing figure as reported; the chart checks the arithmetic and shows each value as written | One more mark type, a member name (`measure`) only it takes, and the rule that every row draws |
| Precomputed ends drawn with `interval` marks | No new mark | Derived numbers in the spec and the output, colours from a derived series, no check that the steps reach the total |
| `stack` across categories on a `bar` | Reuses a member | Overloads stacking, whose sums run within a category, and still needs a way to mark totals |
| Totals always computed, with any written `y` ignored | Simpler rule | A stale closing figure in the source draws without complaint, and the outline shows a value the chart did not draw |
| Totals always written | Every drawn number is in the spec | The author computes every total by hand before the chart can draw |
| Increase and decrease told apart by colour only | Matches common spreadsheet output | Fails the colour rule; `ok` and `danger` match in greyscale |
| New tokens for increase, decrease and total | Waterfall colours independent of diagram roles | Three more tokens for every theme to define, as [ADR-0017](0017-candlestick-direction.md) weighed for candles |
| A total in the `accent` role | A brand colour on the totals | `accent` has the same greyscale luminance as `danger`, so a total and a decrease of one height read alike |
| The running sum in `data-merlion-y2` | No new attribute | The viewer reads `y2` as a range and prints `change – sum`, which misreads the bar |

## Criteria

Checked arithmetic decided the core: the chart computes sums exactly and refuses a written total that disagrees, and refusing a missing value keeps every later bar in place. The colour rule and greyscale print decided the encoding, and reusing the candle encoding gives one rule for direction across the chart forms. Reusing `merlion-chart-bar` and the existing attributes leaves the viewer and its size budget as they are.

## Consequences

- Easier: a bridge is a spec of the rows as reported, with each change in its tooltip, its attributes and the outline, and each running sum in `data-merlion-sum` and the outline's sum table.
- Easier: a closing figure that does not match its steps fails before the chart is published.
- Harder: a waterfall reads every row, so a chart cannot share its rows between a waterfall and a mark that draws only some of them.
- Harder: `ok`, `danger`, `merlion-chart-hollow` and `merlion-chart-solid` mean increase and decrease on a waterfall as well as on a candle, so a theme that recolours candles recolours waterfalls too.
- Expensive to reverse: the member `measure` and its values `relative`, `total` and `absolute`, the attributes `data-merlion-measure` and `data-merlion-sum`, and the class `merlion-chart-connector`.
- Unmeasured: no reader study compares hollow and solid bars with colour alone, or grey totals with accent totals.
