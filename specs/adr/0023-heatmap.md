# ADR-0023: Heatmaps as a `cell` mark shaded by the opacity of one theme role

- **Status:** Proposed
- **Date:** 2026-12-03

## Context

Analyst reports show a value at each pair of two categories as a matrix of shaded cells: cohort retention by signup month and months since signup, a correlation matrix, returns by month and year. A `merlion-chart/1` spec ([chart.md](../chart.md)) has no mark for this. Its marks place items along at least one continuous axis, and two `band` axes fail with `E021`. Hosts that need a matrix hand-draw an SVG, which loses the chart checker, the theme tokens, the outline and the exact values in `data-merlion-*`.

A matrix raises four questions the other marks do not:

- **Colour from a value.** Every other mark takes a categorical colour from its series. A cell's colour encodes its value, so the chart needs a continuous scale, and that scale must follow the theme: a page that switches to the dark theme switches every chart through CSS custom properties, without a render. The SVG contract allows no `color-mix` in presentation attributes, since librsvg and other CSS-less renderers ignore it, and a colour computed in the core for each cell would be fixed to one theme.
- **The domain.** A correlation runs from −1 to 1 whatever the data, and a retention rate from the least to the greatest value observed. A return diverges from zero, and the eye needs zero in the middle of the scale even when the losses are smaller than the gains.
- **Exact shades.** Shades computed from binary64 ratios round the wrong way at a half: `0.06` of the domain `[0, 0.4]` is a shade of exactly 13.5 steps, but `90 × 0.06 / 0.4` in binary64 is `13.499999999999998`.
- **Labels on any shade.** A cell label must stay legible on the lightest and the darkest cell in every theme. A label colour chosen by a shade threshold alone reaches no better than 3.3:1 at its worst cell across the light and dark themes, below the 4.5:1 that small text needs.

## Decision

`cell` is a mark type with `x`, `y` and `fill` fields and an optional `label` field. A chart whose mark is a `cell` holds that one mark, and its `x` and `y` are both `band` axes, the one chart where both may be. A top-level `fill` object sets the scale: `sequential` (default) or `diverging`, an optional authored `domain`, a diverging `mid` (default `0`) and a title. `series` and `height` are refused in a heatmap with `E021`, and two rows for one cell with `E022`.

A cell draws its role's colour, `accent` on a sequential scale and above a diverging midpoint, `danger` below it and `line` at it, as `currentColor` at a `fill-opacity` from 0.1 to 1. The role colour comes from the theme's custom property with a literal fallback, and the opacity blends it with whatever background the theme draws, so one SVG serves every theme. The shade is `10 + 90 × d / s` hundredths, rounded half up from the exact decimal ratio of the values as written. Without an authored domain, a sequential scale spans the least to the greatest value and a diverging scale spans the greatest distance from its midpoint on both sides; the ends print as written or in plain decimal.

A cell label is drawn in the foreground colour with a 3 px halo in the background colour, as an arc's inside label is, so its contrast is the theme's foreground-on-background contrast on a cell of any shade. Labels draw only when all of them fit their cells. The legend is a gradient strip that shades as the cells do, with the domain's ends and midpoint as printed. In the viewer, `interact-chart` loads `interact-cell.js` for a root that carries `data-merlion-fill-type`: pointing at a cell outlines it, reads out `{y} · {x}` and its value, and marks the value on the strip, and the arrow keys walk its row and column ([chart-interaction.md § Heatmaps](../chart-interaction.md#heatmaps)).

## Options considered

| Option | Buys | Costs |
|---|---|---|
| **Opacity of one theme role over the background** | Every theme recolours the chart through CSS; the colour of each shade follows the background the theme draws; no `color-mix`; one literal colour per role in each cell | A shade's hue is the role's own, so a scale has one hue per side; a translucent cell over a non-uniform host background shows that background |
| Colours mixed in the core, one literal per cell | Any ramp, including multi-hue ramps such as viridis | A dark-mode page shows light-theme cells until the host renders again with a dark palette; every cell carries a colour no theme token reaches |
| `color-mix()` per cell in CSS | Per-theme mixing in the browser | librsvg and other CSS-less renderers draw no fill, which the SVG contract forbids |
| Binned shades (five or seven steps) | A legend of discrete swatches; fewer distinct colours | The bins hide differences inside a step, and the bin edges become another choice the author must make |
| Label colour switched at a shade threshold, without a halo | Labels with no outline | 3.3:1 at the worst cell across light and dark, below 4.5:1 |
| Label in the foreground colour with a background halo | Foreground-on-background contrast on every cell and theme; the rule an arc label already follows | A light halo shows around dark text on the darkest cells |
| A separate `merlion-heatmap/1` format | Its rules stay apart from axis charts | A second reader, checker, error table and host entry point for one mark |

## Criteria

One SVG that follows a theme switch without a render, and output that librsvg draws, ruled out per-cell literal mixes and `color-mix`. Exact values in the output, which every chart keeps, ruled out binned shades and binary64 ratios. The 4.5:1 contrast for small text, met in every bundled theme, ruled out a threshold-only label colour. One host API and one error table ruled out a separate format.

## Consequences

- Easier: cohort tables, correlation matrices and calendars of returns are chart specs, checked like every other, with each cell's categories and value in its tooltip, its attributes and the outline.
- Easier: a theme or palette that sets `--merlion-accent`, `--merlion-danger` and `--merlion-line` sets the heatmap's scale with no heatmap-specific token.
- Harder: the spec reader returns a third kind of chart, and the rule that `x` and `y` are not both `band` has an exception.
- Expensive to reverse: the member names `fill`, `mid` and the mark type `cell`; the root attributes `data-merlion-fill-type`, `data-merlion-fill-domain` and `data-merlion-fill-mid`; the classes `merlion-chart-cell`, `merlion-chart-tile`, `merlion-chart-scale`, `merlion-chart-strip` and `merlion-chart-stop`.
- Unmeasured: no reader study compares a shade from 0.1 to 1 of one hue with a perceptually uniform multi-hue ramp for reading values back.
