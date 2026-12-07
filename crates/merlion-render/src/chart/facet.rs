//! Small multiples (specs/chart.md#facets): one panel per value of a facet field, in a
//! grid, every panel on the same scales.
//!
//! Every panel has the same plot box. The scales, the gutters and the tick labels are
//! measured over every row of every panel, so a value sits at the same place in each
//! panel and panels compare at a glance. The first column carries the `y` tick labels,
//! and the panel at the foot of each column its `x` tick labels; the legend and the axis
//! titles appear once.

use alloc::string::String;
use alloc::vec::Vec;

use super::layout::{
    authored, bar_groups, bubble_max_radius, bubble_padding, candle_gap, column_wrap, continuous,
    continuous_ticks, data_domain, first_labels, font_sizes, gutters, has_candles, heading,
    largest_bubble, needs_zero, pad_for_bubbles, pad_for_candles, place, values_on, zeros,
    AxisTick, Band, ChartGeometry, Continuous, Frame, Measure, PanelGeom, BAR_SHARE, DOT_R,
    LABEL_GAP, MAX_BAR, MIN_ROW, PAD, TICK_GAP,
};
use super::resolve::Resolved;
use super::scale;
use super::spec::{MarkType, ScaleType, Spec};
use crate::diag::Diagnostics;
use crate::geometry::gantt::{Rect, TextGeom};
use crate::math::{clamp, max, min, round};
use crate::options::RenderOptions;
use crate::text::{self, LabelLayout};

/// Space between neighbouring panels: across, beyond the left panel's right gutter, and
/// down, below a row's tick labels.
pub const COLUMN_GAP: f64 = 16.0;
pub const ROW_GAP: f64 = 12.0;
/// The narrowest plot a column may have before the grid takes one column fewer.
pub const MIN_PLOT: f64 = 120.0;
/// Space between a panel's title and the plot below it.
pub const TITLE_GAP: f64 = 4.0;
/// The least space between neighbouring `x` tick labels on a continuous axis.
pub const TICK_CLEAR: f64 = 4.0;
/// The strides, in ticks, between the `x` ticks a panel keeps.
const STRIDES: [usize; 9] = [1, 2, 5, 10, 20, 50, 100, 200, 500];

/// The columns a grid of `panels` asks for: `facet.columns`, else the square root of the
/// panel count rounded up, and never more than the panels.
pub fn wanted_columns(panels: usize, authored: Option<u8>) -> usize {
    let n = panels.max(1);
    let c = match authored {
        Some(c) => usize::from(c),
        None => (1..=n).find(|c| c * c >= n).unwrap_or(n),
    };
    c.clamp(1, n)
}

/// The width of a column in a grid of `columns` across `width`.
fn column_width(width: f64, columns: usize) -> f64 {
    let gaps = (columns.saturating_sub(1)) as f64 * COLUMN_GAP;
    (width - 2.0 * PAD - gaps) / columns as f64
}

/// The height of a plot in a grid of `columns` across `width`: two thirds of a column's
/// width, from 110 to 260 px.
fn plot_height(width: f64, columns: usize) -> f64 {
    clamp(
        round(column_width(width, columns) * 2.0 / 3.0),
        110.0,
        260.0,
    )
}

/// The radius of a sized dot at the top of the size scale in a grid of `columns`: the
/// chart's rule applied to a column's width, so every panel draws one scale
/// (specs/chart.md#facets).
pub fn bubble_top(width: f64, columns: usize) -> f64 {
    bubble_max_radius(column_width(width, columns))
}

/// What sits left of the first column: category labels on a band `y` axis, or the `y`
/// tick labels, with the axis it was measured for.
struct LeftAxis {
    /// Width from the left margin to the plot, less the left gutter.
    width: f64,
    plot_h: f64,
    /// Ticks along `y` as `(value, label, text)`, or one per category on a band axis.
    ticks: Vec<(f64, LabelLayout, String)>,
    cont: Option<Continuous>,
    /// The category step on a band `y` axis.
    step: f64,
}

/// Lays out a faceted chart: `r.panels` holds at least the panels' values.
pub(super) fn layout(
    spec: &Spec,
    r: &Resolved,
    opts: &RenderOptions,
    diags: &mut Diagnostics,
) -> ChartGeometry {
    let (base, small) = font_sizes(opts);
    let width = max(opts.target_width, 240.0);
    let mut ms = Measure {
        size: small,
        tolerance: text::width_tolerance(opts.font),
        diags,
    };
    let values = r.panels.as_ref().map_or(&[][..], |p| p.values.as_slice());
    let authored_columns = r.panels.as_ref().and_then(|p| p.columns);
    let n = values.len().max(1);

    let line_h = ms.text("0", 1e9).height;
    let horizontal = r.y.scale == ScaleType::Band;
    let x_zero = needs_zero(r, true);
    let y_zero = needs_zero(r, false);
    let xs = values_on(r, true, r.x.scale == ScaleType::Log);
    let ys = values_on(r, false, r.y.scale == ScaleType::Log);
    let x_authored = authored(&spec.x, r.x_domain);
    let y_authored = authored(&spec.y, r.y_domain);
    let g = gutters(&mut ms, spec, r, line_h);
    let x_title_label = spec
        .x
        .label
        .as_deref()
        .map(|l| ms.text(l, width - 2.0 * PAD));
    let x_title_h = x_title_label.as_ref().map_or(0.0, |l| l.height + 4.0);
    // Labels of dots in a slope chart's first category go right of their dots in panels, so
    // the right gutter holds them as well (specs/chart.md#marks).
    let (first_left, first_label_w) = first_labels(&mut ms, r);
    let right = match first_left {
        true => max(max(g.right, first_label_w - DOT_R - LABEL_GAP + 8.0), 12.0),
        false => max(g.right, 12.0),
    };
    let groups = bar_groups(r);

    // Category labels down a band `y` axis wrap as on a chart without panels.
    let cat_labels: Vec<LabelLayout> = if horizontal {
        let wrap = min(180.0, width * 0.32);
        r.y.categories.iter().map(|c| ms.text(c, wrap)).collect()
    } else {
        Vec::new()
    };
    let left_axis = |ms: &mut Measure, columns: usize| -> LeftAxis {
        if horizontal {
            let cat_w = cat_labels.iter().fold(0.0f64, |a, l| max(a, l.width));
            let cat_h = cat_labels.iter().fold(0.0f64, |a, l| max(a, l.height));
            let step = max(max(MIN_ROW, cat_h + 10.0), groups as f64 * 12.0 / BAR_SHARE);
            return LeftAxis {
                width: cat_w + 10.0,
                plot_h: step * r.y.categories.len().max(1) as f64,
                ticks: Vec::new(),
                cont: None,
                step,
            };
        }
        let plot_h = plot_height(width, columns);
        // Ticks span the length left inside the bubbles' padding.
        let pad = bubble_padding(plot_h, largest_bubble(r, bubble_top(width, columns)));
        let inner = plot_h - 2.0 * pad;
        let c = continuous(
            spec.y.zero,
            r.y.scale,
            y_authored,
            &ys,
            y_zero,
            inner,
            56.0,
            false,
        );
        let ticks: Vec<(f64, LabelLayout, String)> =
            continuous_ticks(&c, &spec.y, inner, 56.0, r.y_domain)
                .into_iter()
                .map(|(v, s)| (v, ms.text(&s, 200.0), s))
                .collect();
        let c = pad_for_bubbles(c, plot_h, pad, r.y.scale == ScaleType::Time);
        let tick_w = ticks.iter().fold(0.0f64, |a, t| max(a, t.1.width));
        LeftAxis {
            width: tick_w + 8.0,
            plot_h,
            ticks,
            cont: Some(c),
            step: 0.0,
        }
    };
    let plot_width = |left: f64, columns: usize| {
        let gaps = (columns - 1) as f64 * COLUMN_GAP;
        (width - 2.0 * PAD - left - columns as f64 * (g.left + right) - gaps) / columns as f64
    };

    // The most columns, up to the wanted number, whose plots are at least MIN_PLOT wide.
    let mut columns = wanted_columns(n, authored_columns);
    let mut axis = left_axis(&mut ms, columns);
    while columns > 1 && plot_width(axis.width, columns) < MIN_PLOT {
        columns -= 1;
        axis = left_axis(&mut ms, columns);
    }
    let plot_w = max(plot_width(axis.width, columns), 40.0);
    let plot_h = axis.plot_h;
    // One size scale for every panel, and its legend above the grid.
    let top_r = bubble_top(width, columns);
    let bubble_r = largest_bubble(r, top_r);
    let (legend, sizes, y_title, top) = heading(&mut ms, spec, r, width, top_r);
    let rows = n.div_ceil(columns);
    // A panel draws its x tick labels when no panel sits below it, and every panel does in
    // a single column, where each panel reads as a chart of its own.
    let x_labels = |i: usize| columns == 1 || i + columns >= n;

    // The x axis, the same in every panel.
    let candle_share = (has_candles(r) && !horizontal).then(|| match r.x.scale {
        ScaleType::Band => 1.0 / r.x.categories.len().max(1) as f64,
        _ => {
            let c = continuous(
                spec.x.zero,
                r.x.scale,
                r.x_domain,
                &xs,
                x_zero,
                width,
                90.0,
                false,
            );
            let (c, gap) = pad_for_candles(c, candle_gap(r));
            gap / (c.d1 - c.d0)
        }
    });
    let mut x_cont = None;
    let mut x_step = 0.0;
    let mut x_labels_text: Vec<(f64, LabelLayout, String)> = Vec::new();
    if r.x.scale == ScaleType::Band {
        let k = r.x.categories.len().max(1);
        x_step = plot_w / k as f64;
        let wrap = max(x_step - 4.0, 24.0);
        for (i, c) in r.x.categories.iter().enumerate() {
            x_labels_text.push((i as f64, ms.text(c, wrap), String::from(c.as_ref())));
        }
    } else {
        let pad = bubble_padding(plot_w, bubble_r);
        let inner = plot_w - 2.0 * pad;
        let c = continuous(
            spec.x.zero,
            r.x.scale,
            x_authored,
            &xs,
            x_zero,
            inner,
            90.0,
            false,
        );
        let c = match candle_share {
            Some(_) => pad_for_candles(c, candle_gap(r)).0,
            None => c,
        };
        for (v, s) in continuous_ticks(&c, &spec.x, inner, 90.0, r.x_domain) {
            x_labels_text.push((v, ms.text(&s, 200.0), s));
        }
        x_cont = Some(pad_for_bubbles(
            c,
            plot_w,
            pad,
            r.x.scale == ScaleType::Time,
        ));
    }
    let x_label_h = x_labels_text
        .iter()
        .fold(line_h, |a, (_, l, _)| max(a, l.height));

    // The gutter above each plot holds labels above marks, notes of rules across x, and
    // the tallest candle label wrapped to the candle spacing.
    let mut above = g.top;
    if let Some(share) = candle_share {
        let wrap = column_wrap(plot_w * share);
        let tallest = r
            .marks
            .iter()
            .filter(|m| m.kind == MarkType::Candlestick)
            .flat_map(|m| m.items.iter())
            .filter_map(|it| it.label.as_ref())
            .fold(0.0f64, |h, l| max(h, ms.text(l, wrap).height + LABEL_GAP));
        above = max(above, tallest);
    }
    let above = max(above, small / 2.0);

    // Panel titles wrap to the plot and its right gutter; the tallest sets the title row.
    let titles: Vec<LabelLayout> = values.iter().map(|v| ms.text(v, plot_w + right)).collect();
    let title_h = titles.iter().fold(0.0f64, |a, l| max(a, l.height)) + TITLE_GAP;

    // Rows from the top: title, gutter, plot, gutter, tick labels where a panel draws them.
    let mut row_tops = Vec::with_capacity(rows);
    let mut y = top;
    for row in 0..rows {
        row_tops.push(y);
        let labelled = (0..columns).any(|col| {
            let i = row * columns + col;
            i < n && x_labels(i)
        });
        y += title_h + above + plot_h + g.bottom;
        if labelled {
            y += TICK_GAP + x_label_h;
        }
        y += ROW_GAP;
    }
    let height = y - ROW_GAP + x_title_h + PAD;
    let column_x = |col: usize| {
        PAD + axis.width + g.left + col as f64 * (g.left + plot_w + right + COLUMN_GAP)
    };
    // Each panel's text stays in its own column: halfway into the gap to the next.
    let column_edges = |col: usize| {
        let x = column_x(col);
        (
            if col == 0 {
                0.0
            } else {
                x - g.left - COLUMN_GAP / 2.0
            },
            if col + 1 == columns {
                width
            } else {
                x + plot_w + right + COLUMN_GAP / 2.0
            },
        )
    };
    // On a continuous `x` axis a narrow plot keeps every second, fifth, tenth, … tick,
    // starting from the first: the smallest stride at which neighbouring labels, each moved
    // inside its column, keep TICK_CLEAR px apart in every column (specs/chart.md#grid).
    if let Some(c) = x_cont.filter(|_| x_labels_text.len() > 1) {
        let fits = |stride: usize| {
            (0..columns).all(|col| {
                let x = column_x(col);
                let (lo, hi) = column_edges(col);
                let spans: Vec<(f64, f64)> = x_labels_text
                    .iter()
                    .step_by(stride)
                    .map(|(v, l, _)| {
                        let half = l.width / 2.0;
                        let at = clamp(
                            scale::map(*v, c.d0, c.d1, x, x + plot_w),
                            lo + half,
                            hi - half,
                        );
                        (at - half, at + half)
                    })
                    .collect();
                spans.windows(2).all(|w| w[0].1 + TICK_CLEAR <= w[1].0)
            })
        };
        let stride = STRIDES
            .into_iter()
            .find(|&k| fits(k))
            .unwrap_or(x_labels_text.len());
        x_labels_text = x_labels_text.into_iter().step_by(stride).collect();
    }

    let mut panels = Vec::with_capacity(values.len());
    for (i, (value, title)) in values.iter().zip(titles).enumerate() {
        let (row, col) = (i / columns, i % columns);
        let plot = Rect {
            x: column_x(col),
            y: row_tops[row] + title_h + above,
            w: plot_w,
            h: plot_h,
        };
        // Each panel's text stays in its own column: halfway into the gap to the next.
        let first = col == 0;
        let last = col + 1 == columns;
        let lo = plot.x - g.left - COLUMN_GAP / 2.0;
        let hi = plot.x + plot_w + right + COLUMN_GAP / 2.0;
        let bounds = (
            if first { PAD } else { lo },
            if last { width - PAD } else { hi },
        );
        let edges = (if first { 0.0 } else { lo }, if last { width } else { hi });

        let x_band = (r.x.scale == ScaleType::Band).then_some(Band {
            start: plot.x,
            step: x_step,
            width: min(x_step * BAR_SHARE, MAX_BAR * groups as f64),
        });
        let y_band = horizontal.then_some(Band {
            start: plot.y,
            step: axis.step,
            width: min(axis.step * BAR_SHARE, 22.0 * groups as f64),
        });
        let (zero_x, zero_y, zero) = zeros(r, (x_cont, axis.cont), plot, (x_zero, y_zero));
        let frame = Frame {
            plot,
            x_band,
            y_band,
            x_cont,
            y_cont: axis.cont,
            zero_x,
            zero_y,
            candle_spacing: candle_share.map(|s| plot.w * s),
            bounds,
            bubble_top: top_r,
            slope_left: false,
        };
        let marks = place(&frame, &mut ms, spec, r, Some(i));

        let label_top = plot.y + plot.h + g.bottom + TICK_GAP;
        let x_ticks = x_labels_text
            .iter()
            .map(|(v, label, s)| {
                let pos = match (&x_band, &x_cont) {
                    (Some(b), _) => b.centre(*v as usize),
                    (None, Some(c)) => scale::map(*v, c.d0, c.d1, plot.x, plot.x + plot.w),
                    (None, None) => plot.x,
                };
                let half = label.width / 2.0;
                AxisTick {
                    pos,
                    value: s.clone(),
                    text: TextGeom {
                        x: if x_band.is_some() {
                            pos
                        } else {
                            clamp(pos, edges.0 + half, edges.1 - half)
                        },
                        y: label_top + label.height / 2.0,
                        label: label.clone(),
                    },
                }
            })
            .collect();
        let y_ticks = match (&y_band, &axis.cont) {
            (Some(b), _) => cat_labels
                .iter()
                .enumerate()
                .map(|(k, label)| AxisTick {
                    pos: b.centre(k),
                    value: r
                        .y
                        .categories
                        .get(k)
                        .map_or_else(String::new, |s| String::from(s.as_ref())),
                    text: TextGeom {
                        x: plot.x - g.left - 10.0 - label.width / 2.0,
                        y: b.centre(k),
                        label: label.clone(),
                    },
                })
                .collect(),
            (None, Some(c)) => axis
                .ticks
                .iter()
                .map(|(v, label, s)| {
                    let pos = scale::map(*v, c.d0, c.d1, plot.y + plot.h, plot.y);
                    AxisTick {
                        pos,
                        value: s.clone(),
                        text: TextGeom {
                            x: plot.x - 8.0 - label.width / 2.0,
                            y: pos,
                            label: label.clone(),
                        },
                    }
                })
                .collect(),
            (None, None) => Vec::new(),
        };
        panels.push(PanelGeom {
            value: value.clone(),
            title: TextGeom {
                x: plot.x + title.width / 2.0,
                y: row_tops[row] + title.height / 2.0,
                label: title,
            },
            plot,
            x_ticks,
            y_ticks,
            x_labels: x_labels(i),
            y_labels: first,
            zero,
            marks,
        });
    }

    let first_plot = panels.first().map_or(
        Rect {
            x: column_x(0),
            y: top,
            w: plot_w,
            h: plot_h,
        },
        |p| p.plot,
    );
    // The x title ends at the last column's plot, and starts no further left than the
    // margin when that plot is narrower than the title.
    let x_title = x_title_label.map(|label| TextGeom {
        x: max(
            column_x(columns - 1) + plot_w - label.width / 2.0,
            PAD + label.width / 2.0,
        ),
        y: height - PAD - label.height / 2.0,
        label,
    });
    ChartGeometry {
        width,
        height,
        font_size: base,
        small,
        plot: first_plot,
        x_ticks: Vec::new(),
        y_ticks: Vec::new(),
        x_grid: r.x.scale != ScaleType::Band,
        y_grid: r.y.scale != ScaleType::Band,
        x_domain: x_cont.and_then(|c| data_domain(&c, r.x_domain)),
        x_title,
        y_title,
        zero: None,
        legend,
        sizes,
        marks: Vec::new(),
        panels,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_default_to_the_square_root_rounded_up() {
        for (n, c) in [
            (1, 1),
            (2, 2),
            (3, 2),
            (4, 2),
            (5, 3),
            (6, 3),
            (9, 3),
            (10, 4),
            (24, 5),
        ] {
            assert_eq!(wanted_columns(n, None), c, "{n}");
        }
        assert_eq!(wanted_columns(6, Some(4)), 4);
        assert_eq!(wanted_columns(3, Some(8)), 3);
    }
}
