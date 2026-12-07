//! Chart geometry from a resolved spec (specs/chart.md#layout).
//!
//! The width is the caller's `target_width`. Margins come from measured labels: the
//! widest value tick or category label sets the left margin, and labels drawn beside
//! marks get gutters, so no text overlaps the plot edge it belongs to. Every position is
//! a pure function of the spec and the options.

use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

use super::histogram;
use super::resolve::{Item, MarkData, Pos, Resolved, SizeData, Val};
use super::scale::{self, Step};
use super::spec::{Axis, MarkType, ScaleType, Spec, Tone};
use super::waterfall::{self, StepKind};
use crate::diag::Diagnostics;
use crate::geometry::gantt::{Rect, TextGeom};
use crate::layout::LayoutError;
use crate::math::{abs, ceil, clamp, floor, max, min, round, sqrt};
use crate::model::gantt::calendar;
use crate::options::RenderOptions;
use crate::text::{self, LabelLayout, TextStyle, Weight};

pub(super) const PAD: f64 = 8.0;
pub(super) const TICK_GAP: f64 = 6.0;
pub(super) const LABEL_GAP: f64 = 5.0;
const MAX_TICKS: usize = 64;
pub(super) const DOT_R: f64 = 4.5;
/// Space a histogram bar leaves at each side of its bin, so neighbouring bars keep 1 px
/// apart (specs/chart.md#histograms).
const BIN_INSET: f64 = 0.5;
/// Space between neighbouring tick labels at a histogram's bin edges.
const EDGE_CLEAR: f64 = 8.0;
/// Width a tick label wraps at, as on every linear axis.
const EDGE_WRAP: f64 = 200.0;
/// Share of a band step a bar fills; the rest separates neighbouring categories.
pub(super) const BAR_SHARE: f64 = 0.72;
/// Widest bar on a vertical chart, so two categories never draw as slabs.
pub(super) const MAX_BAR: f64 = 48.0;
pub(super) const MIN_ROW: f64 = 28.0;
/// Surface gap between adjacent fills of one group (specs/chart.md#marks).
const FILL_GAP: f64 = 2.0;
/// Share of the spacing between candles a candle's body fills, and its widest body.
const CANDLE_SHARE: f64 = 0.6;
const MAX_CANDLE: f64 = 12.0;
/// The smallest radius of a sized dot, so that every bubble stays visible
/// (specs/chart.md#bubbles).
pub const BUBBLE_MIN_R: f64 = 3.0;
/// Space between a size legend's circle and its value, and between its entries.
const SIZE_KEY_GAP: f64 = 4.0;
const SIZE_ENTRY_GAP: f64 = 12.0;

/// The radius of a sized dot at the top of its scale: `clamp(round(width / 30), 12, 24)`
/// px (specs/chart.md#bubbles).
pub fn bubble_max_radius(width: f64) -> f64 {
    clamp(round(width / 30.0), 12.0, 24.0)
}

/// The radius of a sized dot of value `v` on a scale whose top `max` takes `top` px: its
/// area is proportional to `v`, and it is at least [`BUBBLE_MIN_R`].
pub fn bubble_radius(v: f64, max_value: f64, top: f64) -> f64 {
    max(BUBBLE_MIN_R, top * sqrt(v / max_value))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// A bar whose data end is `end`; with `round`, that end is rounded. The baseline end,
    /// and both ends of a segment inside a stack, are square.
    Bar {
        rect: Rect,
        end: End,
        round: bool,
    },
    /// A line (`fill: false`) or an area outline (`fill: true`) in SVG path syntax; a
    /// `stacked` area is one layer of a stack.
    Path {
        d: String,
        fill: bool,
        stacked: bool,
        points: Vec<PointGeom>,
    },
    Dot {
        cx: f64,
        cy: f64,
        r: f64,
    },
    /// A sized dot: a translucent circle whose area is proportional to its size.
    Bubble {
        cx: f64,
        cy: f64,
        r: f64,
    },
    Segment {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        width: f64,
    },
    Shade {
        rect: Rect,
    },
    /// A candle: a wick at `x` from `high` to `low`, under a body from open to close that
    /// is hollow when `rising` and solid otherwise.
    Candle {
        x: f64,
        high: f64,
        low: f64,
        body: Rect,
        rising: bool,
    },
    /// A waterfall bar: hollow for an increase, solid for a decrease or a total.
    Step {
        rect: Rect,
        kind: StepKind,
    },
    /// A box plot's box, `width` across at `centre` on the band axis. Along the value
    /// axis: whiskers from `lower` to `q1` and from `q3` to `upper`, each capped at its
    /// end, a box from `q1` to `q3` and a median line across it. `horizontal` when the
    /// value axis is `x`. Each outlier is a point with its row's values.
    BoxPlot {
        horizontal: bool,
        centre: f64,
        width: f64,
        lower: f64,
        q1: f64,
        median: f64,
        q3: f64,
        upper: f64,
        outliers: Vec<PointGeom>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct PointGeom {
    pub row: Option<usize>,
    pub cx: f64,
    pub cy: f64,
    pub tip: Vec<Rc<str>>,
    pub data: Vec<(&'static str, Rc<str>)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ItemGeom {
    pub row: Option<usize>,
    pub series: Option<usize>,
    pub shape: Shape,
    pub label: Option<TextGeom>,
    /// The item's native tooltip text.
    pub tip: Vec<Rc<str>>,
    /// `data-merlion-*` attributes: the exact values the item was drawn from.
    pub data: Vec<(&'static str, Rc<str>)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MarkGeom {
    pub index: usize,
    pub kind: MarkType,
    pub tone: Tone,
    pub dash: bool,
    pub items: Vec<ItemGeom>,
    /// The mark's `text`, once per item for a rule or span.
    pub notes: Vec<TextGeom>,
    /// Stack totals of a stacked bar with `total`, beyond each stack's end, or the sums of
    /// a waterfall's total and absolute bars.
    pub totals: Vec<TextGeom>,
    /// A waterfall's connectors, `(x1, y1, x2, y2)`: each from a bar's end to the start of
    /// the next bar, at the running sum between them.
    pub connectors: Vec<(f64, f64, f64, f64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AxisTick {
    /// Pixel position along the axis.
    pub pos: f64,
    /// `data-merlion-value`: the tick's value as printed, or the category.
    pub value: String,
    pub text: TextGeom,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LegendItem {
    pub series: usize,
    pub swatch: Rect,
    pub text: TextGeom,
}

/// One panel of a faceted chart (specs/chart.md#facets): a plot on the chart's shared
/// scales that draws the rows of one facet value.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelGeom {
    /// The facet value as written.
    pub value: Rc<str>,
    pub title: TextGeom,
    pub plot: Rect,
    /// Every tick of each axis; grid lines run from them in every panel.
    pub x_ticks: Vec<AxisTick>,
    pub y_ticks: Vec<AxisTick>,
    /// The panel draws its `x` tick labels: no panel sits below it, or the grid has one
    /// column.
    pub x_labels: bool,
    /// The panel draws its `y` tick labels: it is in the first column.
    pub y_labels: bool,
    pub zero: Option<(f64, f64, f64, f64)>,
    pub marks: Vec<MarkGeom>,
}

/// One circle of the size legend, with its value as written beside it.
#[derive(Clone, Debug, PartialEq)]
pub struct SizeKey {
    pub value: Rc<str>,
    pub cx: f64,
    pub cy: f64,
    pub r: f64,
    pub text: TextGeom,
}

/// The size legend under the series legend (specs/chart.md#bubbles).
#[derive(Clone, Debug, PartialEq)]
pub struct SizeLegend {
    pub title: Option<TextGeom>,
    pub keys: Vec<SizeKey>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChartGeometry {
    pub width: f64,
    pub height: f64,
    pub font_size: f64,
    pub small: f64,
    /// The plot box; in a faceted chart, the first panel's.
    pub plot: Rect,
    pub x_ticks: Vec<AxisTick>,
    pub y_ticks: Vec<AxisTick>,
    /// Grid lines run across the plot from value-axis ticks; a band axis has none.
    pub x_grid: bool,
    pub y_grid: bool,
    /// The domain a linear, log or time `x` axis draws with, in data units; `None` on a
    /// band axis, and on a log axis whose computed ends lie outside the binary64 range.
    pub x_domain: Option<(f64, f64)>,
    pub x_title: Option<TextGeom>,
    pub y_title: Option<TextGeom>,
    /// The zero line of a linear value axis: (x1, y1, x2, y2).
    pub zero: Option<(f64, f64, f64, f64)>,
    pub legend: Vec<LegendItem>,
    /// The size legend of a chart with sized dots.
    pub sizes: Option<SizeLegend>,
    /// The marks; empty in a faceted chart, whose panels hold them.
    pub marks: Vec<MarkGeom>,
    /// The panels of a faceted chart, in panel order; empty otherwise.
    pub panels: Vec<PanelGeom>,
}

pub(super) struct Measure<'a> {
    pub(super) size: f64,
    pub(super) tolerance: f64,
    pub(super) diags: &'a mut Diagnostics,
}

/// The base font size of a chart and its small text size, 6/7 of it (specs/chart.md#layout).
pub(super) fn font_sizes(opts: &RenderOptions) -> (f64, f64) {
    let base = if opts.font_size.is_finite() && opts.font_size > 0.0 {
        opts.font_size
    } else {
        14.0
    };
    (base, base * 6.0 / 7.0)
}

/// The legend above the plot: a swatch and a name per entry `(series, name)`, wrapping to
/// the chart width. Returns the items and the top of what follows.
pub(super) fn legend(
    ms: &mut Measure,
    entries: &[(usize, &str)],
    width: f64,
) -> (Vec<LegendItem>, f64) {
    let mut legend = Vec::new();
    let mut top = PAD;
    if entries.is_empty() {
        return (legend, top);
    }
    let mut x = PAD;
    let mut row_h = 0.0f64;
    for &(k, name) in entries {
        let label = ms.text(name, 200.0);
        let w = 10.0 + 6.0 + label.width;
        if x > PAD && x + w > width - PAD {
            x = PAD;
            top += row_h + 4.0;
            row_h = 0.0;
        }
        let h = max(label.height, 10.0);
        legend.push(LegendItem {
            series: k,
            swatch: Rect {
                x,
                y: top + (h - 10.0) / 2.0,
                w: 10.0,
                h: 10.0,
            },
            text: TextGeom {
                x: x + 16.0 + label.width / 2.0,
                y: top + h / 2.0,
                label,
            },
        });
        row_h = max(row_h, h);
        x += w + 16.0;
    }
    (legend, top + row_h + 10.0)
}

/// The size legend at `top`: the scale's title, then a circle per legend value, largest
/// first, each with its value as written right of it, wrapping to the chart width.
/// Returns the legend and the top of what follows.
fn size_legend(
    ms: &mut Measure,
    size: &SizeData,
    top_r: f64,
    width: f64,
    top: f64,
) -> (SizeLegend, f64) {
    // Each entry: its width, its height, and a title or a key.
    type Entry<'v> = (
        f64,
        f64,
        Option<LabelLayout>,
        Option<(&'v Val, f64, LabelLayout)>,
    );
    let mut entries: Vec<Entry> = Vec::new();
    if let Some(t) = &size.label {
        let l = ms.text(t, width - 2.0 * PAD);
        entries.push((l.width, l.height, Some(l), None));
    }
    for v in &size.legend {
        let r = bubble_radius(v.pos.num(), size.max.pos.num(), top_r);
        let l = ms.text(
            &v.raw,
            max(width - 2.0 * PAD - 2.0 * r - SIZE_KEY_GAP, 24.0),
        );
        let (w, h) = (2.0 * r + SIZE_KEY_GAP + l.width, max(2.0 * r, l.height));
        entries.push((w, h, None, Some((v, r, l))));
    }
    // Rows: each entry left of the next, a row breaking before an entry that would cross
    // the right margin.
    let mut rows: Vec<Vec<(f64, usize)>> = alloc::vec![Vec::new()];
    let mut x = PAD;
    for (i, e) in entries.iter().enumerate() {
        let row = rows.last_mut().expect("a row");
        if !row.is_empty() && x + e.0 > width - PAD {
            rows.push(Vec::new());
            x = PAD;
        }
        rows.last_mut().expect("a row").push((x, i));
        let gap = if e.2.is_some() { 8.0 } else { SIZE_ENTRY_GAP };
        x += e.0 + gap;
    }
    let mut legend = SizeLegend {
        title: None,
        keys: Vec::new(),
    };
    let mut y = top;
    for row in rows {
        let h = row.iter().fold(0.0f64, |a, &(_, i)| max(a, entries[i].1));
        let mid = y + h / 2.0;
        for (x, i) in row {
            let (w, _, title, key) = core::mem::replace(&mut entries[i], (0.0, 0.0, None, None));
            if let Some(label) = title {
                legend.title = Some(TextGeom {
                    x: x + w / 2.0,
                    y: mid,
                    label,
                });
            }
            if let Some((v, r, label)) = key {
                legend.keys.push(SizeKey {
                    value: v.raw.clone(),
                    cx: x + r,
                    cy: mid,
                    r,
                    text: TextGeom {
                        x: x + 2.0 * r + SIZE_KEY_GAP + label.width / 2.0,
                        y: mid,
                        label,
                    },
                });
            }
        }
        y += h + 4.0;
    }
    (legend, y - 4.0 + 10.0)
}

impl Measure<'_> {
    pub(super) fn text(&mut self, s: &str, wrap: f64) -> LabelLayout {
        let style = TextStyle {
            font_size: self.size,
            weight: Weight::Regular,
            italic: false,
        };
        let mut l = text::layout_label(s, &style, wrap / self.tolerance, self.diags);
        l.width *= self.tolerance;
        l
    }
}

/// A continuous axis: its domain and, for a linear one, the tick step. A log axis holds
/// its domain in decades and its decade stride.
#[derive(Clone, Copy, Debug)]
pub(super) struct Continuous {
    pub(super) d0: f64,
    pub(super) d1: f64,
    pub(super) step: Option<Step>,
    pub(super) log: bool,
    /// The domain runs beyond its ticks' domain by the largest bubble's radius.
    pub(super) padded: bool,
}

impl Continuous {
    /// Where the value `n`, written as `v`, sits along the axis: `n`, or on a log axis
    /// `log10` of the text as written.
    fn coord(&self, v: &Val, n: f64) -> f64 {
        if self.log {
            let at = scale::log_coord(&v.raw);
            debug_assert!(
                at.is_some(),
                "resolve admits only decimals above zero on a log axis"
            );
            at.unwrap_or(self.d0)
        } else {
            n
        }
    }
}

/// Whether some bar, waterfall or area uses axis `x` (true) or `y` (false) as its value
/// axis.
pub(super) fn needs_zero(r: &Resolved, on_x: bool) -> bool {
    r.marks.iter().any(|m| match m.kind {
        MarkType::Bar | MarkType::Waterfall => m.horizontal == on_x,
        MarkType::Area => !on_x && m.items.iter().any(|it| it.y2.is_none()),
        MarkType::Histogram => !on_x,
        _ => false,
    })
}

/// The values drawn on axis `x` (true) or `y` (false); on a log axis, in decades.
pub(super) fn values_on(r: &Resolved, on_x: bool, log: bool) -> Vec<f64> {
    let mut out = Vec::new();
    for m in &r.marks {
        // A waterfall bar spans its running sums; its value is a change, not a position.
        let waterfall = m.kind == MarkType::Waterfall && m.horizontal == on_x;
        for it in &m.items {
            if waterfall {
                if let Some(s) = &it.step {
                    out.push(s.start);
                    out.push(s.end);
                }
                continue;
            }
            let vals = if on_x {
                [&it.x, &it.x2]
            } else {
                [&it.y, &it.y2]
            };
            for v in vals.into_iter().flatten() {
                if let Pos::Num(n) = v.pos {
                    if log {
                        out.extend(scale::log_coord(&v.raw));
                    } else {
                        out.push(n);
                    }
                }
            }
            // A stacked item spans its stack's extent along the value axis.
            if let Some(s) = it.segment.filter(|_| m.horizontal == on_x) {
                out.push(s.start);
                out.push(s.end);
            }
            // A candle spans its low to its high.
            if let Some(c) = it.ohlc.as_deref().filter(|_| !on_x) {
                for v in [&c.low, &c.high] {
                    out.push(v.pos.num());
                }
            }
        }
    }
    out
}

/// Bar and box slots per category: one per series, or one for a stacked bar.
pub(super) fn bar_groups(r: &Resolved) -> usize {
    r.marks
        .iter()
        .filter(|m| matches!(m.kind, MarkType::Bar | MarkType::Boxplot))
        .map(|m| if m.stack { 1 } else { m.series.len().max(1) })
        .max()
        .unwrap_or(1)
}

/// Whether some candlestick draws a candle.
pub(super) fn has_candles(r: &Resolved) -> bool {
    r.marks
        .iter()
        .any(|m| m.kind == MarkType::Candlestick && !m.items.is_empty())
}

/// The smallest gap between two distinct candle instants on the x axis, or `None` when
/// every candle sits at one instant.
pub(super) fn candle_gap(r: &Resolved) -> Option<f64> {
    let mut xs: Vec<f64> = r
        .marks
        .iter()
        .filter(|m| m.kind == MarkType::Candlestick)
        .flat_map(|m| m.items.iter())
        .filter_map(|it| it.x.as_ref().map(|v| v.pos.num()))
        .collect();
    xs.sort_by(f64::total_cmp);
    xs.windows(2)
        .map(|w| w[1] - w[0])
        .filter(|d| *d > 0.0)
        .reduce(min)
}

/// A time domain under candles extended by half the candle spacing at each end, rounded
/// up to a whole second so `data-merlion-x-domain` writes it exactly, and that spacing:
/// `gap`, or the domain's span for candles at one instant.
pub(super) fn pad_for_candles(c: Continuous, gap: Option<f64>) -> (Continuous, f64) {
    let gap = gap.unwrap_or(c.d1 - c.d0);
    let pad = ceil(gap / 2_000.0) * 1_000.0;
    let padded = Continuous {
        d0: c.d0 - pad,
        d1: c.d1 + pad,
        ..c
    };
    (padded, gap)
}

/// The wrap width of a label above a candle, or above or below a waterfall bar: the
/// candle spacing or category step less 4 px, from 24 to 160 px.
pub(super) fn column_wrap(spacing: f64) -> f64 {
    clamp(spacing - 4.0, 24.0, 160.0)
}

/// The width of a waterfall bar across its category: 72% of the step, at most 48 px on a
/// vertical chart and 22 px on a horizontal one, as a bar of one series.
fn step_width(step: f64, horizontal: bool) -> f64 {
    min(step * BAR_SHARE, if horizontal { 22.0 } else { MAX_BAR })
}

/// The extent of a waterfall bar along its value axis between two pixel positions, at
/// least 1 px: a bar shorter than that draws 1 px centred between them.
fn step_extent(a: f64, b: f64) -> (f64, f64) {
    let (lo, hi) = (min(a, b), max(a, b));
    if hi - lo < 1.0 {
        let mid = (lo + hi) / 2.0;
        (mid - 0.5, mid + 0.5)
    } else {
        (lo, hi)
    }
}

/// The tallest label above and below the bars of every vertical waterfall, each with its
/// gap, wrapped to `wrap`; `None` for a side without labels.
fn waterfall_label_heights(
    ms: &mut Measure,
    r: &Resolved,
    wrap: f64,
) -> (Option<f64>, Option<f64>) {
    let mut sides = (None, None);
    for m in r
        .marks
        .iter()
        .filter(|m| m.kind == MarkType::Waterfall && !m.horizontal)
    {
        for it in &m.items {
            let (Some(l), Some(s)) = (&it.label, &it.step) else {
                continue;
            };
            let h = ms.text(l, wrap).height + LABEL_GAP;
            let side = if s.up { &mut sides.0 } else { &mut sides.1 };
            *side = Some(max(side.unwrap_or(0.0), h));
        }
    }
    sides
}

/// `step`, or a step of 1 when it is finer: the ticks of an axis that counts rows are whole
/// numbers.
pub(super) fn whole(step: Step, whole: bool) -> Step {
    if whole && step.exponent < 0 {
        Step {
            mantissa: 1,
            exponent: 0,
        }
    } else {
        step
    }
}

/// A continuous axis over `values`, or over the `authored` domain. With `counts`, a linear
/// axis ticks at whole numbers only.
#[allow(clippy::too_many_arguments)]
pub(super) fn continuous(
    spec_zero: Option<bool>,
    scale_type: ScaleType,
    authored: Option<(f64, f64)>,
    values: &[f64],
    zero: bool,
    length: f64,
    per_tick: f64,
    counts: bool,
) -> Continuous {
    let count = clamp(round(length / per_tick), 2.0, 10.0);
    let log = scale_type == ScaleType::Log;
    if let Some((d0, d1)) = authored {
        let step = match scale_type {
            ScaleType::Linear => Some(whole(scale::domain_step(d0, d1, count), counts)),
            ScaleType::Log => Some(scale::decade_stride(length / (d1 - d0), per_tick)),
            _ => None,
        };
        return Continuous {
            d0,
            d1,
            step,
            log,
            padded: false,
        };
    }
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for &v in values {
        lo = min(lo, v);
        hi = max(hi, v);
    }
    if !lo.is_finite() {
        lo = 0.0;
        hi = 1.0;
    }
    if scale_type == ScaleType::Time {
        if hi <= lo {
            lo -= calendar::DAY_MS as f64;
            hi += calendar::DAY_MS as f64;
        }
        return Continuous {
            d0: lo,
            d1: hi,
            step: None,
            log,
            padded: false,
        };
    }
    if log {
        let (d0, d1, stride) = scale::log_domain(lo, hi, length, per_tick);
        return Continuous {
            d0,
            d1,
            step: Some(stride),
            log,
            padded: false,
        };
    }
    if zero || spec_zero == Some(true) {
        lo = min(lo, 0.0);
        hi = max(hi, 0.0);
    }
    // A count axis whose every bin is empty still runs up from zero.
    if counts {
        hi = max(hi, 1.0);
    }
    let (lo, hi) = scale::widen(lo, hi);
    let step = whole(scale::domain_step(lo, hi, count), counts);
    let (d0, d1) = scale::nice_domain(lo, hi, step);
    Continuous {
        d0,
        d1,
        step: Some(whole(scale::domain_step(d0, d1, count), counts)),
        log,
        padded: false,
    }
}

/// The padding of an axis `length` px long for bubbles of radius up to `radius`: that
/// radius, at most a quarter of the length (specs/chart.md#bubbles).
pub(super) fn bubble_padding(length: f64, radius: Option<f64>) -> f64 {
    radius.map_or(0.0, |r| min(r, length / 4.0))
}

/// `c` widened so that its domain, drawn across `length` px, ends `pad` px inside each
/// end of the axis: every circle of a radius up to `pad` then lies inside the plot. A
/// time axis widens by whole seconds, rounded up, so `data-merlion-x-domain` writes it
/// exactly. An end that would leave the binary64 range stays where it is.
pub(super) fn pad_for_bubbles(c: Continuous, length: f64, pad: f64, time: bool) -> Continuous {
    let span = c.d1 - c.d0;
    if pad <= 0.0 || !span.is_finite() {
        return c;
    }
    let mut e = span * pad / (length - 2.0 * pad);
    if time {
        e = ceil(e / 1_000.0) * 1_000.0;
    }
    let (d0, d1) = (c.d0 - e, c.d1 + e);
    Continuous {
        d0: if d0.is_finite() { d0 } else { c.d0 },
        d1: if d1.is_finite() { d1 } else { c.d1 },
        padded: true,
        ..c
    }
}

/// How far the first category of a band `x` axis sits from the plot's left edge so that
/// a label `l` px wide left of its centre stays inside the plot: the band starts
/// `max(0, (2nl − w) / (2n − 1))` px in, where `w` is the plot width and `n` the number
/// of categories. `None` when that is more than half the plot: the labels then go right
/// of their dots (specs/chart.md#marks).
fn first_band_inset(w: f64, n: usize, l: f64) -> Option<f64> {
    if l <= 0.0 {
        return Some(0.0);
    }
    let n = n as f64;
    let inset = max(0.0, (2.0 * n * l - w) / (2.0 * n - 1.0));
    (inset <= w / 2.0).then_some(inset)
}

/// The least space between neighbouring `x` tick labels on a continuous axis.
pub const TICK_CLEAR: f64 = 4.0;
/// The strides, in ticks, between the `x` ticks a narrow plot keeps.
const TICK_STRIDES: [usize; 9] = [1, 2, 5, 10, 20, 50, 100, 200, 500];

/// The smallest stride of 1, 2, 5, 10, … ticks, counting from the first, at which every
/// plot's kept `x` tick labels keep `clear` px apart: `spans(stride)` gives each plot's
/// kept labels as horizontal extents in axis order (specs/chart.md#layout). The tick count,
/// which keeps the first tick alone, when no stride fits.
pub(super) fn tick_stride(
    n: usize,
    clear: f64,
    spans: impl Fn(usize) -> Vec<Vec<(f64, f64)>>,
) -> usize {
    TICK_STRIDES
        .into_iter()
        .find(|&k| {
            spans(k)
                .iter()
                .all(|p| p.windows(2).all(|w| w[0].1 + clear <= w[1].0))
        })
        .unwrap_or(n.max(1))
}

/// Whether a log axis position, in decades, is a power of ten or one of its 2× and 5×
/// subdivisions: its fractional part is 0, `log10(2)` or `log10(5)`.
fn decade_or_subdivision(at: f64) -> (bool, bool) {
    let f = at - floor(at);
    let near = |v: f64| abs(f - v) < 1e-9;
    let power = near(0.0) || near(1.0);
    (
        power,
        power || near(core::f64::consts::LOG10_2) || near(1.0 - core::f64::consts::LOG10_2),
    )
}

/// `ticks` of a continuous `x` axis drawn with domain `c`, as `(value, label, text)`,
/// thinned to the [`tick_stride`] at which neighbouring labels, each moved inside its
/// edges, keep [`TICK_CLEAR`] px apart in every plot of `plots`, given as
/// `(x, width, edges)`. A log axis whose ticks subdivide its decades drops the 2× and 5×
/// ticks before it drops any power of ten, and then strides over the powers of ten.
pub(super) fn thin_x_ticks(
    ticks: Vec<(f64, LabelLayout, String)>,
    c: &Continuous,
    plots: &[(f64, f64, (f64, f64))],
) -> Vec<(f64, LabelLayout, String)> {
    let stride = x_tick_stride(&ticks, c, plots);
    if stride == 1 {
        return ticks;
    }
    let kinds: Vec<(bool, bool)> = ticks.iter().map(|t| decade_or_subdivision(t.0)).collect();
    let subdivided = c.log
        && kinds.iter().all(|k| k.1)
        && kinds.iter().any(|k| k.0)
        && kinds.iter().any(|k| !k.0);
    if subdivided {
        let powers: Vec<(f64, LabelLayout, String)> = ticks
            .into_iter()
            .zip(kinds)
            .filter(|(_, k)| k.0)
            .map(|(t, _)| t)
            .collect();
        let stride = x_tick_stride(&powers, c, plots);
        return powers.into_iter().step_by(stride).collect();
    }
    ticks.into_iter().step_by(stride).collect()
}

/// The [`tick_stride`] of `ticks` on a continuous `x` axis drawn with domain `c`.
fn x_tick_stride(
    ticks: &[(f64, LabelLayout, String)],
    c: &Continuous,
    plots: &[(f64, f64, (f64, f64))],
) -> usize {
    tick_stride(ticks.len(), TICK_CLEAR, |k| {
        plots
            .iter()
            .map(|&(x, w, (lo, hi))| {
                ticks
                    .iter()
                    .step_by(k)
                    .map(|(v, l, _)| {
                        let half = l.width / 2.0;
                        let at = clamp(scale::map(*v, c.d0, c.d1, x, x + w), lo + half, hi - half);
                        (at - half, at + half)
                    })
                    .collect()
            })
            .collect()
    })
}

/// The [`tick_stride`] at which category labels `labels` of a band `x` axis do not
/// overlap in any plot of `plots`, given as `(band start, step, edges)`: each label is
/// centred on its category and moved inside its edges. Each wraps to its step less 4 px,
/// so only a word wider than that, or an edge, brings two together.
pub(super) fn band_label_stride(
    labels: &[&LabelLayout],
    plots: &[(f64, f64, (f64, f64))],
) -> usize {
    tick_stride(labels.len(), 0.0, |k| {
        plots
            .iter()
            .map(|&(start, step, edges)| {
                labels
                    .iter()
                    .enumerate()
                    .step_by(k)
                    .map(|(i, l)| {
                        let at = band_label_x(start + step * (i as f64 + 0.5), l.width, edges);
                        (at - l.width / 2.0, at + l.width / 2.0)
                    })
                    .collect()
            })
            .collect()
    })
}

/// The centre of a category label `w` px wide at category centre `at`, moved inside
/// `edges` (specs/chart.md#layout).
pub(super) fn band_label_x(at: f64, w: f64, (lo, hi): (f64, f64)) -> f64 {
    clamp(at, lo + w / 2.0, hi - w / 2.0)
}

/// The centre of an `x` title `w` px wide that ends at `right`, or starts at the left
/// margin when that end would put its start further left (specs/chart.md#layout).
pub(super) fn x_title_centre(right: f64, w: f64) -> f64 {
    max(right - w / 2.0, PAD + w / 2.0)
}

/// The domain of `c` in data units: on a log axis the authored ends, or the powers of ten
/// at its whole-decade ends, when both are finite binary64 values above zero.
pub(super) fn data_domain(c: &Continuous, authored: Option<(f64, f64)>) -> Option<(f64, f64)> {
    if !c.log {
        return Some((c.d0, c.d1));
    }
    // A padded log axis ends between powers of ten.
    let (a, b) = match authored {
        _ if c.padded => (scale::exp10(c.d0), scale::exp10(c.d1)),
        Some(ends) => ends,
        None => (scale::scaled(1, c.d0 as i32), scale::scaled(1, c.d1 as i32)),
    };
    (a > 0.0 && b.is_finite()).then_some((a, b))
}

/// The authored domain as the axis places it: `values`, or on a log axis `log10` of each
/// end as written, in decades.
pub(super) fn authored(axis: &Axis, values: Option<(f64, f64)>) -> Option<(f64, f64)> {
    if axis.scale != ScaleType::Log {
        return values;
    }
    let d = axis.domain.as_ref()?;
    Some((
        scale::log_coord(&d.first()?.text)?,
        scale::log_coord(&d.get(1)?.text)?,
    ))
}

/// Tick positions and labels of a continuous axis: values, or decades on a log axis.
/// `values` is the authored domain of a log axis, for its linear ticks when too few
/// powers of ten fall inside it.
pub(super) fn continuous_ticks(
    c: &Continuous,
    spec: &Axis,
    length: f64,
    per_tick: f64,
    values: Option<(f64, f64)>,
) -> Vec<(f64, String)> {
    match (spec.scale, c.step) {
        (ScaleType::Linear, Some(step)) => scale::ticks(c.d0, c.d1, step, MAX_TICKS)
            .into_iter()
            .map(|t| (t.value, scale::tick_label(t, step, &spec.format)))
            .collect(),
        (ScaleType::Log, Some(stride)) => scale::log_ticks(
            (c.d0, c.d1),
            stride,
            (length, per_tick),
            values,
            &spec.format,
            MAX_TICKS,
        ),
        (ScaleType::Time, _) => scale::time_ticks(
            c.d0 as i64,
            c.d1 as i64,
            length * 120.0 / 90.0,
            spec.time_format.as_deref(),
            MAX_TICKS,
        )
        .into_iter()
        .map(|t| (t.ms as f64, t.label))
        .collect(),
        _ => Vec::new(),
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Band {
    pub(super) start: f64,
    pub(super) step: f64,
    pub(super) width: f64,
}

impl Band {
    pub(super) fn centre(&self, i: usize) -> f64 {
        self.start + (i as f64 + 0.5) * self.step
    }
}

/// The legend, the size legend and the `y` title above the plot, which a chart draws once
/// however many panels it has. Returns them and the top of what follows.
pub(super) fn heading(
    ms: &mut Measure,
    spec: &Spec,
    r: &Resolved,
    width: f64,
    bubble_top: f64,
) -> (Vec<LegendItem>, Option<SizeLegend>, Option<TextGeom>, f64) {
    // Legend: every series a mark draws, in series order.
    let mut drawn: Vec<usize> = r
        .marks
        .iter()
        .flat_map(|m| m.series.iter().copied())
        .collect();
    drawn.sort_unstable();
    drawn.dedup();
    let show_legend = spec.legend.unwrap_or(drawn.len() >= 2) && !drawn.is_empty();
    let entries: Vec<(usize, &str)> = if show_legend {
        drawn
            .iter()
            .map(|&k| (k, r.series.get(k).map_or("", AsRef::as_ref)))
            .collect()
    } else {
        Vec::new()
    };
    let (legend, mut top) = legend(ms, &entries, width);
    // Sized dots: one scale and its legend under the series legend (specs/chart.md#bubbles).
    let sizes = match &r.size {
        Some(size) if spec.legend != Some(false) => {
            let (g, next) = size_legend(ms, size, bubble_top, width, top);
            top = next;
            Some(g)
        }
        _ => None,
    };

    let y_title_label = spec
        .y
        .label
        .as_deref()
        .map(|l| ms.text(l, width - 2.0 * PAD));
    let y_title = y_title_label.map(|label| {
        let g = TextGeom {
            x: PAD + label.width / 2.0,
            y: top + label.height / 2.0,
            label,
        };
        top += g.label.height + 6.0;
        g
    });
    (legend, sizes, y_title, top)
}

/// Whether an item sits in the first category of a band `x` axis.
pub(super) fn at_first(it: &Item) -> bool {
    matches!(
        &it.x,
        Some(Val {
            pos: Pos::Cat(0),
            ..
        })
    )
}

/// On a band x axis, a labelled dot in the first category labels to the left when a line
/// has a point in that category, so a slope chart's labels sit outside its lines; the band
/// then starts far enough in to hold those labels (specs/chart.md#marks). Returns whether
/// such labels exist and the widest of them with its dot and gap.
pub(super) fn first_labels(ms: &mut Measure, r: &Resolved) -> (bool, f64) {
    let first_left = r.x.scale == ScaleType::Band
        && r.marks
            .iter()
            .any(|m| m.kind == MarkType::Line && m.items.iter().any(at_first));
    if !first_left {
        return (false, 0.0);
    }
    let w = r
        .marks
        .iter()
        .filter(|m| m.kind == MarkType::Dot)
        .flat_map(|m| m.items.iter())
        .filter(|it| at_first(it))
        .filter_map(|it| it.label.as_ref())
        .fold(0.0f64, |a, l| {
            max(a, ms.text(l, 160.0).width + DOT_R + LABEL_GAP)
        });
    (true, w)
}

/// The largest radius of the chart's sized dots, by which every continuous axis pads, on a
/// scale whose top takes `top_r` px (specs/chart.md#bubbles); `None` without sized dots.
pub(super) fn largest_bubble(r: &Resolved, top_r: f64) -> Option<f64> {
    let size = r.size.as_ref()?;
    Some(
        r.marks
            .iter()
            .flat_map(|m| m.items.iter())
            .filter_map(|it| it.size.as_ref())
            .fold(BUBBLE_MIN_R, |a, v| {
                max(a, bubble_radius(v.pos.num(), size.max.pos.num(), top_r))
            }),
    )
}

/// Room for the text beside each side of the plot: labels beyond a mark's end, stack
/// totals and notes of rules across `x`. Measured over every item of every mark, so every
/// panel of a faceted chart has the same plot box.
pub(super) struct Gutters {
    pub(super) left: f64,
    pub(super) right: f64,
    pub(super) top: f64,
    pub(super) bottom: f64,
}

pub(super) fn gutters(ms: &mut Measure, spec: &Spec, r: &Resolved, line_h: f64) -> Gutters {
    let horizontal = r.y.scale == ScaleType::Band;
    let (first_left, _) = first_labels(ms, r);
    let label_width = |ms: &mut Measure, m: &MarkData, positive: Option<bool>| -> f64 {
        let mut w = 0.0f64;
        for it in &m.items {
            if let Some(l) = &it.label {
                let sign_ok = match positive {
                    None => true,
                    Some(p) => value_sign(m, it) == p,
                };
                if sign_ok {
                    w = max(w, ms.text(l, 160.0).width);
                }
            }
        }
        w
    };

    // Right gutter: labels drawn after the end of a mark, rule notes, line end labels.
    let mut right_gutter = 0.0f64;
    let mut left_gutter = 0.0f64;
    let mut top_gutter = 0.0f64;
    let mut bottom_gutter = 0.0f64;
    for m in &r.marks {
        if m.totals.is_empty() {
            continue;
        }
        let side_width = |ms: &mut Measure, negative: bool| {
            m.totals
                .iter()
                .filter(|t| t.negative == negative)
                .fold(None, |w: Option<f64>, t| {
                    Some(max(w.unwrap_or(0.0), ms.text(&t.text, 1e9).width))
                })
        };
        if m.horizontal {
            if let Some(w) = side_width(ms, false) {
                right_gutter = max(right_gutter, w + LABEL_GAP);
            }
            if let Some(w) = side_width(ms, true) {
                left_gutter = max(left_gutter, w + LABEL_GAP);
            }
        } else {
            if m.totals.iter().any(|t| !t.negative) {
                top_gutter = max(top_gutter, line_h + LABEL_GAP);
            }
            if m.totals.iter().any(|t| t.negative) {
                bottom_gutter = max(bottom_gutter, line_h + LABEL_GAP);
            }
        }
    }
    for m in &r.marks {
        if !m.has_labels {
            continue;
        }
        match (m.kind, horizontal || m.horizontal) {
            (MarkType::Bar, true) => {
                right_gutter = max(right_gutter, label_width(ms, m, Some(true)) + LABEL_GAP);
                left_gutter = max(left_gutter, label_width(ms, m, Some(false)) + LABEL_GAP);
            }
            (MarkType::Bar, false) => {
                if m.items
                    .iter()
                    .any(|it| it.label.is_some() && value_sign(m, it))
                {
                    top_gutter = max(top_gutter, line_h + LABEL_GAP);
                }
                if m.items
                    .iter()
                    .any(|it| it.label.is_some() && !value_sign(m, it))
                {
                    bottom_gutter = max(bottom_gutter, line_h + LABEL_GAP);
                }
            }
            (MarkType::Interval | MarkType::Candlestick, false) => {
                top_gutter = max(top_gutter, line_h + LABEL_GAP)
            }
            // A waterfall labels beyond each bar's far end: right of a bar that runs right.
            (MarkType::Waterfall, true) => {
                let side = |ms: &mut Measure, up: bool| {
                    m.items
                        .iter()
                        .filter(|it| it.step.as_ref().is_some_and(|s| s.up == up))
                        .filter_map(|it| it.label.as_ref())
                        .fold(None, |w: Option<f64>, l| {
                            Some(max(w.unwrap_or(0.0), ms.text(l, 160.0).width))
                        })
                };
                if let Some(w) = side(ms, true) {
                    right_gutter = max(right_gutter, w + LABEL_GAP);
                }
                if let Some(w) = side(ms, false) {
                    left_gutter = max(left_gutter, w + LABEL_GAP);
                }
            }
            // Above and below a vertical waterfall, labels wrap to the category step, so
            // the gutters follow the plot width ([`waterfall_label_heights`]).
            (MarkType::Waterfall, false) => {}
            (MarkType::Dot, true) => {
                let w = label_width(ms, m, None) + DOT_R + LABEL_GAP;
                right_gutter = max(right_gutter, w);
                left_gutter = max(left_gutter, w);
            }
            // A dot whose label goes left of the first category takes no width on the right.
            (MarkType::Dot, false) if first_left => {
                let w = m
                    .items
                    .iter()
                    .filter(|it| !at_first(it))
                    .filter_map(|it| it.label.as_ref())
                    .fold(0.0f64, |a, l| max(a, ms.text(l, 160.0).width));
                right_gutter = max(right_gutter, w + 8.0);
            }
            _ => right_gutter = max(right_gutter, label_width(ms, m, None) + 8.0),
        }
    }

    // Notes of rules across the x axis sit in a row above the plot, clear of every mark.
    let x_rule_notes = spec
        .marks
        .iter()
        .any(|m| m.kind == MarkType::Rule && m.x.is_some() && m.text.is_some());
    if x_rule_notes {
        top_gutter = max(top_gutter, line_h + 6.0);
    }
    Gutters {
        left: left_gutter,
        right: right_gutter,
        top: top_gutter,
        bottom: bottom_gutter,
    }
}

/// Lays out `spec`. Mark order is drawing order, except that spans draw first.
pub fn layout(
    spec: &Spec,
    r: &Resolved,
    opts: &RenderOptions,
    diags: &mut Diagnostics,
) -> Result<ChartGeometry, LayoutError> {
    if r.panels.is_some() {
        return Ok(super::facet::layout(spec, r, opts, diags));
    }
    let (base, small) = font_sizes(opts);
    let width = max(opts.target_width, 240.0);
    let mut ms = Measure {
        size: small,
        tolerance: text::width_tolerance(opts.font),
        diags,
    };

    let bubble_top = bubble_max_radius(width);
    let (legend, sizes, y_title, top) = heading(&mut ms, spec, r, width, bubble_top);
    let line_h = ms.text("0", 1e9).height;
    let horizontal = r.y.scale == ScaleType::Band;
    // A histogram's bins set its x axis and its counts make the y axis whole.
    let bins = r.marks.iter().find_map(|m| m.bins.as_deref());
    let bubble_r = largest_bubble(r, bubble_top);
    let (first_left, first_label_w) = first_labels(&mut ms, r);
    let x_zero = needs_zero(r, true);
    let y_zero = needs_zero(r, false);
    let xs = values_on(r, true, r.x.scale == ScaleType::Log);
    let ys = values_on(r, false, r.y.scale == ScaleType::Log);
    let x_authored = authored(&spec.x, r.x_domain);
    let y_authored = authored(&spec.y, r.y_domain);
    let plot: Rect;
    let height: f64;
    let mut x_ticks = Vec::new();
    let mut y_ticks = Vec::new();
    let mut x_cont = None;
    let mut y_cont = None;
    let mut x_band = None;
    let mut y_band = None;
    // The spacing between candles in px (specs/chart.md#candlesticks).
    let mut candle_spacing = None;

    let Gutters {
        left: left_gutter,
        right: right_gutter,
        top: top_gutter,
        bottom: mut bottom_gutter,
    } = gutters(&mut ms, spec, r, line_h);

    let x_title_label = spec
        .x
        .label
        .as_deref()
        .map(|l| ms.text(l, width - 2.0 * PAD));
    let x_title_h = x_title_label.as_ref().map_or(0.0, |l| l.height + 4.0);

    if horizontal {
        // Categories down the left; value axis along the bottom.
        let wrap = min(180.0, width * 0.32);
        let cats: Vec<LabelLayout> = r.y.categories.iter().map(|c| ms.text(c, wrap)).collect();
        let cat_w = cats.iter().fold(0.0f64, |a, l| max(a, l.width));
        let cat_h = cats.iter().fold(0.0f64, |a, l| max(a, l.height));
        let groups = bar_groups(r);
        let step = max(max(MIN_ROW, cat_h + 10.0), groups as f64 * 12.0 / BAR_SHARE);
        let n = r.y.categories.len().max(1);
        let plot_y = top + max(top_gutter, small / 2.0);
        let plot_h = step * n as f64;
        let plot_x = PAD + cat_w + 10.0 + left_gutter;
        let plot_w = max(width - plot_x - max(right_gutter, 12.0) - PAD, 40.0);
        let bottom = TICK_GAP + line_h + x_title_h + PAD;
        height = plot_y + plot_h + bottom;
        plot = Rect {
            x: plot_x,
            y: plot_y,
            w: plot_w,
            h: plot_h,
        };
        let band = Band {
            start: plot.y,
            step,
            width: min(step * BAR_SHARE, 22.0 * groups as f64),
        };
        for (i, label) in cats.into_iter().enumerate() {
            y_ticks.push(AxisTick {
                pos: band.centre(i),
                value: r
                    .y
                    .categories
                    .get(i)
                    .map_or_else(String::new, |s| String::from(s.as_ref())),
                text: TextGeom {
                    x: plot.x - left_gutter - 10.0 - label.width / 2.0,
                    y: band.centre(i),
                    label,
                },
            });
        }
        y_band = Some(band);
        let c = continuous(
            spec.x.zero,
            r.x.scale,
            x_authored,
            &xs,
            x_zero,
            plot.w,
            90.0,
            false,
        );
        let ticks = continuous_ticks(&c, &spec.x, plot.w, 90.0, r.x_domain)
            .into_iter()
            .map(|(v, s)| (v, ms.text(&s, 200.0), s))
            .collect();
        for (v, label, s) in thin_x_ticks(ticks, &c, &[(plot.x, plot.w, (0.0, width))]) {
            let pos = scale::map(v, c.d0, c.d1, plot.x, plot.x + plot.w);
            let half = label.width / 2.0;
            x_ticks.push(AxisTick {
                pos,
                value: s,
                text: TextGeom {
                    x: clamp(pos, half, width - half),
                    y: plot.y + plot.h + TICK_GAP + label.height / 2.0,
                    label,
                },
            });
        }
        x_cont = Some(c);
    } else {
        let total = spec
            .height
            .unwrap_or_else(|| top + clamp(round(width * 0.45), 180.0, 380.0) + 3.0 * line_h);
        let mut plot_y = top + max(top_gutter, small / 2.0);
        // The spacing between candles as a share of the plot width: one category step, or
        // the candle gap over the padded time domain.
        let candle_share = has_candles(r).then(|| match r.x.scale {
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
        // y ticks depend on the plot height, which depends on the x labels below it, whose
        // wrap width depends on the left margin set by the y ticks: two passes settle it.
        // A histogram's edge labels wrap at EDGE_WRAP; the tallest sets the row below the plot.
        let tick_h = bins.map_or(line_h, |b| {
            b.edges.iter().fold(line_h, |h, e| {
                max(
                    h,
                    ms.text(&scale::plain_label(e, &spec.x.format), EDGE_WRAP)
                        .height,
                )
            })
        });
        let mut bottom = TICK_GAP + tick_h + x_title_h + PAD + bottom_gutter;
        let mut y_labels: Vec<(f64, LabelLayout, String)> = Vec::new();
        let mut c_y = None;
        let mut plot_x = PAD;
        let mut plot_w = width - 2.0 * PAD;
        let mut x_labels: Vec<LabelLayout> = Vec::new();
        let waterfall_labels = r
            .marks
            .iter()
            .any(|m| m.kind == MarkType::Waterfall && m.has_labels && !m.horizontal);
        let bottom_base = bottom_gutter;
        for _pass in 0..2 {
            let plot_h = max(total - plot_y - bottom, 60.0);
            // Ticks span the length left inside the bubbles' padding.
            let inner = plot_h - 2.0 * bubble_padding(plot_h, bubble_r);
            let c = continuous(
                spec.y.zero,
                r.y.scale,
                y_authored,
                &ys,
                y_zero,
                inner,
                56.0,
                bins.is_some(),
            );
            y_labels = continuous_ticks(&c, &spec.y, inner, 56.0, r.y_domain)
                .into_iter()
                .map(|(v, s)| (v, ms.text(&s, 200.0), s))
                .collect();
            let tick_w = y_labels.iter().fold(0.0f64, |a, l| max(a, l.1.width));
            plot_x = PAD + tick_w + 8.0;
            plot_w = max(width - plot_x - max(right_gutter, 12.0) - PAD, 40.0);
            // First-category labels that the band cannot hold on the left go right, and
            // take the right gutter other dot labels take. A narrower plot holds them no
            // better, so the choice stands.
            let n = r.x.categories.len().max(1);
            if first_left && first_band_inset(plot_w, n, first_label_w).is_none() {
                let gutter = max(right_gutter, first_label_w - DOT_R - LABEL_GAP + 8.0);
                plot_w = max(width - plot_x - max(gutter, 12.0) - PAD, 40.0);
            }
            // Candle labels wrap to the candle spacing; the tallest sets the top gutter.
            let mut above = None;
            if let Some(share) = candle_share {
                let wrap = column_wrap(plot_w * share);
                let tallest = r
                    .marks
                    .iter()
                    .filter(|m| m.kind == MarkType::Candlestick)
                    .flat_map(|m| m.items.iter())
                    .filter_map(|it| it.label.as_ref())
                    .fold(0.0f64, |h, l| max(h, ms.text(l, wrap).height + LABEL_GAP));
                above = Some(max(top_gutter, tallest));
            }
            // Waterfall labels wrap to the category step; the tallest on each side sets
            // that side's gutter.
            if waterfall_labels && r.x.scale == ScaleType::Band {
                let n = r.x.categories.len().max(1);
                let (up, down) =
                    waterfall_label_heights(&mut ms, r, column_wrap(plot_w / n as f64));
                above = Some(max(above.unwrap_or(top_gutter), up.unwrap_or(0.0)));
                bottom_gutter = max(bottom_base, down.unwrap_or(0.0));
            }
            if let Some(above) = above {
                plot_y = top + max(above, small / 2.0);
            }
            if r.x.scale == ScaleType::Band {
                let n = r.x.categories.len().max(1);
                let inset = first_band_inset(plot_w, n, first_label_w).unwrap_or(0.0);
                let wrap = max((plot_w - inset) / n as f64 - 4.0, 24.0);
                x_labels = r.x.categories.iter().map(|s| ms.text(s, wrap)).collect();
                let h = x_labels.iter().fold(line_h, |a, l| max(a, l.height));
                bottom = TICK_GAP + h + x_title_h + PAD + bottom_gutter;
            }
            c_y = Some(c);
        }
        let c = c_y.unwrap_or(Continuous {
            d0: 0.0,
            d1: 1.0,
            step: None,
            log: false,
            padded: false,
        });
        let plot_h = max(total - plot_y - bottom, 60.0);
        let c = pad_for_bubbles(
            c,
            plot_h,
            bubble_padding(plot_h, bubble_r),
            r.y.scale == ScaleType::Time,
        );
        height = plot_y + plot_h + bottom;
        plot = Rect {
            x: plot_x,
            y: plot_y,
            w: plot_w,
            h: plot_h,
        };
        for (v, label, s) in y_labels {
            let pos = scale::map(v, c.d0, c.d1, plot.y + plot.h, plot.y);
            y_ticks.push(AxisTick {
                pos,
                value: s,
                text: TextGeom {
                    x: plot.x - 8.0 - label.width / 2.0,
                    y: pos,
                    label,
                },
            });
        }
        y_cont = Some(c);
        let label_top = plot.y + plot.h + bottom_gutter + TICK_GAP;
        if r.x.scale == ScaleType::Band {
            let n = r.x.categories.len().max(1);
            let groups = bar_groups(r);
            let inset = first_band_inset(plot.w, n, first_label_w).unwrap_or(0.0);
            let step = (plot.w - inset) / n as f64;
            let band = Band {
                start: plot.x + inset,
                step,
                width: min(step * BAR_SHARE, MAX_BAR * groups as f64),
            };
            // Category labels that would overlap keep every second, fifth, … label, each
            // inside the chart.
            let stride = band_label_stride(
                &x_labels.iter().collect::<Vec<_>>(),
                &[(band.start, step, (0.0, width))],
            );
            for (i, label) in x_labels.into_iter().enumerate().step_by(stride) {
                x_ticks.push(AxisTick {
                    pos: band.centre(i),
                    value: r
                        .x
                        .categories
                        .get(i)
                        .map_or_else(String::new, |s| String::from(s.as_ref())),
                    text: TextGeom {
                        x: band_label_x(band.centre(i), label.width, (0.0, width)),
                        y: label_top + label.height / 2.0,
                        label,
                    },
                });
            }
            x_band = Some(band);
        } else if let Some(bins) = bins {
            // A histogram's axis runs from its first edge to its last, ticked at edges.
            let c = Continuous {
                d0: bins.at[0],
                d1: bins.at[bins.at.len() - 1],
                step: None,
                log: false,
                padded: false,
            };
            x_ticks = edge_ticks(&mut ms, bins, &spec.x, (plot, width), label_top);
            x_cont = Some(c);
        } else {
            let pad = bubble_padding(plot.w, bubble_r);
            let inner = plot.w - 2.0 * pad;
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
            let ticks = continuous_ticks(&c, &spec.x, inner, 90.0, r.x_domain)
                .into_iter()
                .map(|(v, s)| (v, ms.text(&s, 200.0), s))
                .collect();
            let c = pad_for_bubbles(c, plot.w, pad, r.x.scale == ScaleType::Time);
            for (v, label, s) in thin_x_ticks(ticks, &c, &[(plot.x, plot.w, (0.0, width))]) {
                let pos = scale::map(v, c.d0, c.d1, plot.x, plot.x + plot.w);
                let half = label.width / 2.0;
                x_ticks.push(AxisTick {
                    pos,
                    value: s,
                    text: TextGeom {
                        x: clamp(pos, half, width - half),
                        y: label_top + label.height / 2.0,
                        label,
                    },
                });
            }
            x_cont = Some(c);
        }
        candle_spacing = candle_share.map(|share| plot.w * share);
    }

    let x_title = x_title_label.map(|label| TextGeom {
        x: x_title_centre(plot.x + plot.w, label.width),
        y: height - PAD - label.height / 2.0,
        label,
    });

    let (zero_x, zero_y, zero) = zeros(r, (x_cont, y_cont), plot, (x_zero, y_zero));
    let frame = Frame {
        plot,
        x_band,
        y_band,
        x_cont,
        y_cont,
        zero_x,
        zero_y,
        candle_spacing,
        bounds: (PAD, width - PAD),
        bubble_top,
        slope_left: first_left
            && first_band_inset(plot.w, r.x.categories.len().max(1), first_label_w).is_some(),
    };
    let marks_geom = place(&frame, &mut ms, spec, r, None);

    Ok(ChartGeometry {
        width,
        height,
        font_size: base,
        small,
        plot,
        x_ticks,
        y_ticks,
        x_grid: r.x.scale != ScaleType::Band,
        y_grid: r.y.scale != ScaleType::Band,
        x_domain: x_cont.and_then(|c| data_domain(&c, r.x_domain)),
        x_title,
        y_title,
        zero,
        legend,
        sizes,
        marks: marks_geom,
        panels: Vec::new(),
    })
}

/// Where one plot sits and how its axes place values.
pub(super) struct Frame {
    pub(super) plot: Rect,
    pub(super) x_band: Option<Band>,
    pub(super) y_band: Option<Band>,
    pub(super) x_cont: Option<Continuous>,
    pub(super) y_cont: Option<Continuous>,
    /// Where zero sits on a linear axis that spans it.
    pub(super) zero_x: Option<f64>,
    pub(super) zero_y: Option<f64>,
    /// The spacing between candles in px (specs/chart.md#candlesticks).
    pub(super) candle_spacing: Option<f64>,
    /// The horizontal extent notes of rules across `x` and bubble labels stay inside.
    pub(super) bounds: (f64, f64),
    /// The radius of a sized dot at the top of the size scale.
    pub(super) bubble_top: f64,
    /// Labels of dots in the first category of a band `x` axis go left of their dots.
    pub(super) slope_left: bool,
}

/// A zero line, `(x1, y1, x2, y2)`.
pub(super) type ZeroLine = (f64, f64, f64, f64);

/// Where zero sits on each linear axis that spans it, and the zero line: on the value
/// axis of the chart's bars or areas, else on the linear `y` axis, else on the linear `x`
/// axis.
pub(super) fn zeros(
    r: &Resolved,
    (x_cont, y_cont): (Option<Continuous>, Option<Continuous>),
    plot: Rect,
    (x_zero, y_zero): (bool, bool),
) -> (Option<f64>, Option<f64>, Option<ZeroLine>) {
    let horizontal = r.y.scale == ScaleType::Band;
    let zero_x = x_cont
        .filter(|c| r.x.scale == ScaleType::Linear && c.d0 <= 0.0 && c.d1 >= 0.0)
        .map(|c| scale::map(0.0, c.d0, c.d1, plot.x, plot.x + plot.w));
    let zero_y = y_cont
        .filter(|c| r.y.scale == ScaleType::Linear && c.d0 <= 0.0 && c.d1 >= 0.0)
        .map(|c| scale::map(0.0, c.d0, c.d1, plot.y + plot.h, plot.y));
    let zero = if horizontal || (x_zero && !y_zero) {
        zero_x.map(|x| (x, plot.y, x, plot.y + plot.h))
    } else {
        zero_y
            .map(|y| (plot.x, y, plot.x + plot.w, y))
            .or_else(|| zero_x.map(|x| (x, plot.y, x, plot.y + plot.h)))
    };
    (zero_x, zero_y, zero)
}

/// Places every mark's items in `frame`: in a faceted chart, the items of `panel` and
/// every constant; otherwise every item. Mark order is drawing order.
pub(super) fn place(
    frame: &Frame,
    ms: &mut Measure,
    spec: &Spec,
    r: &Resolved,
    panel: Option<usize>,
) -> Vec<MarkGeom> {
    let Frame {
        plot,
        x_band,
        y_band,
        x_cont,
        y_cont,
        zero_x,
        zero_y,
        candle_spacing,
        bounds,
        bubble_top,
        slope_left,
    } = *frame;
    // A sized dot's radius on the chart's one size scale (specs/chart.md#bubbles).
    let radius_of = |v: &Val| {
        r.size.as_ref().map_or(DOT_R, |s| {
            bubble_radius(v.pos.num(), s.max.pos.num(), bubble_top)
        })
    };
    let horizontal = r.y.scale == ScaleType::Band;
    let keep = |row: Option<usize>| match (panel, &r.panels) {
        (Some(p), Some(ps)) => ps.holds(p, row),
        _ => true,
    };
    let px = |v: &Val| -> f64 {
        match (v.pos, &x_band, &x_cont) {
            (Pos::Cat(i), Some(b), _) => b.centre(i),
            (Pos::Num(n), _, Some(c)) => {
                scale::map(c.coord(v, n), c.d0, c.d1, plot.x, plot.x + plot.w)
            }
            _ => plot.x,
        }
    };
    let py = |v: &Val| -> f64 {
        match (v.pos, &y_band, &y_cont) {
            (Pos::Cat(i), Some(b), _) => b.centre(i),
            (Pos::Num(n), _, Some(c)) => {
                scale::map(c.coord(v, n), c.d0, c.d1, plot.y + plot.h, plot.y)
            }
            _ => plot.y + plot.h,
        }
    };
    // A stack extent on a continuous axis.
    let pxn = |n: f64| match &x_cont {
        Some(c) => scale::map(n, c.d0, c.d1, plot.x, plot.x + plot.w),
        None => plot.x,
    };
    let pyn = |n: f64| match &y_cont {
        Some(c) => scale::map(n, c.d0, c.d1, plot.y + plot.h, plot.y),
        None => plot.y + plot.h,
    };
    let totals = |ms: &mut Measure, m: &MarkData| -> Vec<TextGeom> {
        let mut out = Vec::with_capacity(m.totals.len());
        for t in m
            .totals
            .iter()
            .filter(|t| t.panel.is_none() || t.panel == panel)
        {
            let label = ms.text(&t.text, 1e9);
            let geom = if m.horizontal {
                let Some(band) = &y_band else { continue };
                let e = pxn(t.end);
                let off = LABEL_GAP + label.width / 2.0;
                TextGeom {
                    x: if t.negative { e - off } else { e + off },
                    y: band.centre(t.category),
                    label,
                }
            } else {
                let Some(band) = &x_band else { continue };
                let e = pyn(t.end);
                let off = LABEL_GAP + label.height / 2.0;
                TextGeom {
                    x: band.centre(t.category),
                    y: if t.negative { e + off } else { e - off },
                    label,
                }
            };
            out.push(geom);
        }
        out
    };
    let mut note_boxes: Vec<(f64, f64)> = Vec::new();
    // On a chart with categories down the side, a labelled dot at the low end of its
    // row's dots and intervals labels to the left, so a dumbbell's labels sit outside.
    let mut row_extent: Vec<(f64, f64)> =
        alloc::vec![(f64::INFINITY, f64::NEG_INFINITY); r.y.categories.len()];
    if horizontal {
        for m in r
            .marks
            .iter()
            .filter(|m| matches!(m.kind, MarkType::Dot | MarkType::Interval))
        {
            for it in m.items.iter().filter(|it| keep(it.row)) {
                let Some(Val {
                    pos: Pos::Cat(c), ..
                }) = &it.y
                else {
                    continue;
                };
                for v in [&it.x, &it.x2].into_iter().flatten() {
                    if let Some(e) = row_extent.get_mut(*c) {
                        e.0 = min(e.0, v.pos.num());
                        e.1 = max(e.1, v.pos.num());
                    }
                }
            }
        }
    }

    // Every bubble's circle in this panel, and the bubble labels placed so far in drawing
    // order: mark by mark, each mark's largest circle first (specs/chart.md#bubbles).
    let circles: Vec<(f64, f64, f64)> = r
        .marks
        .iter()
        .filter(|m| m.kind == MarkType::Dot)
        .flat_map(|m| m.items.iter())
        .filter(|it| keep(it.row))
        .filter_map(|it| {
            let v = it.size.as_ref()?;
            Some((px(it.x.as_ref()?), py(it.y.as_ref()?), radius_of(v)))
        })
        .collect();
    let mut placed: Vec<Rect> = Vec::new();
    let mut marks_geom = Vec::with_capacity(r.marks.len());
    for (index, m) in r.marks.iter().enumerate() {
        // A panel draws its own rows and every constant (specs/chart.md#facets).
        let items: Vec<&Item> = m.items.iter().filter(|it| keep(it.row)).collect();
        let mut g = MarkGeom {
            index,
            kind: m.kind,
            tone: m.tone,
            dash: m.dash,
            items: Vec::new(),
            notes: Vec::new(),
            totals: Vec::new(),
            connectors: Vec::new(),
        };
        let name = |k: Option<usize>| k.and_then(|k| r.series.get(k)).cloned();
        let data_of = |it: &Item| {
            let mut d: Vec<(&'static str, Rc<str>)> = Vec::new();
            if let Some(v) = &it.x {
                d.push(("data-merlion-x", v.raw.clone()));
            }
            if let Some(c) = &it.ohlc {
                d.push(("data-merlion-open", c.open.raw.clone()));
                d.push(("data-merlion-high", c.high.raw.clone()));
                d.push(("data-merlion-low", c.low.raw.clone()));
                d.push(("data-merlion-close", c.close.raw.clone()));
            }
            if let Some(v) = &it.y {
                d.push(("data-merlion-y", v.raw.clone()));
            }
            if let Some(v) = &it.x2 {
                d.push(("data-merlion-x2", v.raw.clone()));
            }
            if let Some(v) = &it.y2 {
                d.push(("data-merlion-y2", v.raw.clone()));
            }
            if let Some(v) = &it.size {
                d.push(("data-merlion-size", v.raw.clone()));
            }
            if let Some(s) = &it.step {
                d.push(("data-merlion-measure", Rc::from(s.measure.as_str())));
                d.push(("data-merlion-sum", s.sum.clone()));
            }
            if let Some(s) = name(it.series) {
                d.push(("data-merlion-series", s));
            }
            if let Some(s) = &it.share {
                d.push(("data-merlion-share", s.clone()));
            }
            d
        };
        let tip_of = |it: &Item| {
            let mut t = Vec::new();
            // `{bin} | count {n}`: the bin's range as printed and its count.
            if m.kind == MarkType::Histogram {
                if let (Some(x), Some(y)) = (&it.x, &it.y) {
                    t.extend([x.raw.clone(), Rc::from(" | count "), y.raw.clone()]);
                }
                return t;
            }
            // `{x} | open {o} | high {h} | low {l} | close {c}`, each value as written.
            if let Some(c) = &it.ohlc {
                if let Some(x) = &it.x {
                    t.push(x.raw.clone());
                }
                for (word, v) in [
                    (" | open ", &c.open),
                    (" | high ", &c.high),
                    (" | low ", &c.low),
                    (" | close ", &c.close),
                ] {
                    t.push(Rc::from(word));
                    t.push(v.raw.clone());
                }
                return t;
            }
            // `{category} | change {v} | sum {s}`, `{category} | total {v}` or
            // `{category} | absolute {v}`, each value as written or summed.
            if let Some(s) = &it.step {
                let (cat, value) = if m.horizontal {
                    (&it.y, &it.x)
                } else {
                    (&it.x, &it.y)
                };
                if let Some(c) = cat {
                    t.push(c.raw.clone());
                }
                t.push(Rc::from(match s.measure {
                    waterfall::Measure::Relative => " | change ",
                    waterfall::Measure::Total => " | total ",
                    waterfall::Measure::Absolute => " | absolute ",
                }));
                if let Some(v) = value {
                    t.push(v.raw.clone());
                }
                if s.measure == waterfall::Measure::Relative {
                    t.push(Rc::from(" | sum "));
                    t.push(s.sum.clone());
                }
                return t;
            }
            if matches!(m.kind, MarkType::Rule | MarkType::Span) {
                if let Some(note) = &m.text {
                    t.push(Rc::from(note.as_str()));
                    t.push(Rc::from(": "));
                }
            }
            // A bubble's tooltip leads with its label, which can give way to another's.
            if let (Some(_), Some(l)) = (&it.size, &it.label) {
                t.push(Rc::from(l.as_str()));
                t.push(Rc::from(" | "));
            }
            if let Some(s) = name(it.series) {
                t.push(s);
                t.push(Rc::from(": "));
            }
            // A normalised segment's share follows its value, on whichever axis carries it:
            // `Cloud: Q1, 12.5 (41.3%)`, or on a horizontal bar `Raise a lot: 98 (31.4%), Banking`.
            let value = if m.horizontal { 0 } else { 2 };
            let mut written = 0;
            for (slot, v) in [&it.x, &it.x2, &it.y, &it.y2].into_iter().enumerate() {
                let Some(v) = v else { continue };
                if written > 0 {
                    t.push(Rc::from(if written == 1 { ", " } else { " to " }));
                }
                written += 1;
                t.push(v.raw.clone());
                if let Some(s) = it.share.as_ref().filter(|_| slot == value) {
                    t.push(Rc::from(" ("));
                    t.push(s.clone());
                    t.push(Rc::from(")"));
                }
            }
            if let Some(v) = &it.size {
                t.push(Rc::from(", size "));
                t.push(v.raw.clone());
            }
            t
        };
        match m.kind {
            MarkType::Bar => {
                let groups = if m.stack { 1 } else { m.series.len().max(1) };
                for it in items.iter().copied() {
                    let (Some(xv), Some(yv)) = (&it.x, &it.y) else {
                        continue;
                    };
                    let slot = it
                        .series
                        .filter(|_| !m.stack)
                        .and_then(|s| m.series.iter().position(|&k| k == s))
                        .unwrap_or(0);
                    let (band, cat, value) = if m.horizontal {
                        (&y_band, yv, xv)
                    } else {
                        (&x_band, xv, yv)
                    };
                    let Some(band) = band else { continue };
                    let centre = if m.horizontal { py(cat) } else { px(cat) };
                    let sub = band.width / groups as f64;
                    let gap = if groups > 1 { FILL_GAP } else { 0.0 };
                    let a = centre - band.width / 2.0 + slot as f64 * sub + gap / 2.0;
                    let thick = max(sub - gap, 1.0);
                    let positive = value.pos.num() >= 0.0;
                    // A segment spans its stack extent; neighbouring segments leave a
                    // FILL_GAP between them, taken half from each.
                    let along = |z: f64, e: f64| match it.segment {
                        None => (z, e),
                        Some(s) => {
                            let dir = if e >= z { 1.0 } else { -1.0 };
                            let half = FILL_GAP / 2.0;
                            let a = z + if s.inner { dir * half } else { 0.0 };
                            let b = e - if s.outer { dir * half } else { 0.0 };
                            if (b - a) * dir < 0.0 {
                                let mid = (z + e) / 2.0;
                                (mid, mid)
                            } else {
                                (a, b)
                            }
                        }
                    };
                    let round = it.segment.is_none_or(|s| !s.outer);
                    let (rect, end, label) = if m.horizontal {
                        let (z, e) = match it.segment {
                            Some(s) => along(pxn(s.start), pxn(s.end)),
                            None => (zero_x.unwrap_or(plot.x), px(value)),
                        };
                        let rect = Rect {
                            x: min(z, e),
                            y: a,
                            w: max((e - z).abs(), 0.0),
                            h: thick,
                        };
                        let label = it.label.as_ref().map(|l| {
                            let label = ms.text(l, 160.0);
                            let x = if positive {
                                e + LABEL_GAP + label.width / 2.0
                            } else {
                                e - LABEL_GAP - label.width / 2.0
                            };
                            TextGeom {
                                x,
                                y: a + thick / 2.0,
                                label,
                            }
                        });
                        (rect, if positive { End::Right } else { End::Left }, label)
                    } else {
                        let (z, e) = match it.segment {
                            Some(s) => along(pyn(s.start), pyn(s.end)),
                            None => (zero_y.unwrap_or(plot.y + plot.h), py(value)),
                        };
                        let rect = Rect {
                            x: a,
                            y: min(z, e),
                            w: thick,
                            h: max((e - z).abs(), 0.0),
                        };
                        let label = it.label.as_ref().map(|l| {
                            let label = ms.text(l, 160.0);
                            let y = if positive {
                                e - LABEL_GAP - label.height / 2.0
                            } else {
                                e + LABEL_GAP + label.height / 2.0
                            };
                            TextGeom {
                                x: a + thick / 2.0,
                                y,
                                label,
                            }
                        });
                        (rect, if positive { End::Top } else { End::Bottom }, label)
                    };
                    g.items.push(ItemGeom {
                        row: it.row,
                        series: it.series,
                        shape: Shape::Bar { rect, end, round },
                        label,
                        tip: tip_of(it),
                        data: data_of(it),
                    });
                }
                g.totals = totals(&mut *ms, m);
            }
            MarkType::Waterfall => {
                // Each bar between its running sums, centred on its category.
                let mut bars: Vec<(Rect, &waterfall::Step)> = Vec::with_capacity(m.items.len());
                for it in items.iter().copied() {
                    let Some(s) = it.step.as_deref() else {
                        continue;
                    };
                    let cat = if m.horizontal { &it.y } else { &it.x };
                    let Some(cat) = cat else { continue };
                    let (rect, label) = if m.horizontal {
                        let Some(band) = &y_band else { continue };
                        let thick = step_width(band.step, true);
                        let c = py(cat);
                        let (a, b) = step_extent(pxn(s.start), pxn(s.end));
                        let rect = Rect {
                            x: a,
                            y: c - thick / 2.0,
                            w: b - a,
                            h: thick,
                        };
                        let label = it.label.as_ref().map(|l| {
                            let label = ms.text(l, 160.0);
                            let off = LABEL_GAP + label.width / 2.0;
                            TextGeom {
                                x: if s.up { b + off } else { a - off },
                                y: c,
                                label,
                            }
                        });
                        (rect, label)
                    } else {
                        let Some(band) = &x_band else { continue };
                        let thick = step_width(band.step, false);
                        let c = px(cat);
                        let (a, b) = step_extent(pyn(s.start), pyn(s.end));
                        let rect = Rect {
                            x: c - thick / 2.0,
                            y: a,
                            w: thick,
                            h: b - a,
                        };
                        let label = it.label.as_ref().map(|l| {
                            let label = ms.text(l, column_wrap(band.step));
                            let off = LABEL_GAP + label.height / 2.0;
                            TextGeom {
                                x: c,
                                y: if s.up { a - off } else { b + off },
                                label,
                            }
                        });
                        (rect, label)
                    };
                    bars.push((rect, s));
                    g.items.push(ItemGeom {
                        row: it.row,
                        series: None,
                        shape: Shape::Step {
                            rect,
                            kind: s.kind(),
                        },
                        label,
                        tip: tip_of(it),
                        data: data_of(it),
                    });
                }
                // A connector runs at the running sum from one bar's far side to the next
                // bar's near side.
                for w in bars.windows(2) {
                    let [(r0, s0), (r1, s1)] = w else { continue };
                    if !s1.joined {
                        continue;
                    }
                    g.connectors.push(if m.horizontal {
                        let x = pxn(s0.end);
                        (x, r0.y + r0.h, x, r1.y)
                    } else {
                        let y = pyn(s0.end);
                        (r0.x + r0.w, y, r1.x, y)
                    });
                }
                g.totals = totals(&mut *ms, m);
            }
            MarkType::Histogram => {
                // Each bar fills its bin less BIN_INSET at each side, from zero to its count;
                // a bin narrower than 2 px keeps half its width.
                let base = zero_y.unwrap_or(plot.y + plot.h);
                for it in &m.items {
                    let (Some(xv), Some(x2), Some(yv)) = (&it.x, &it.x2, &it.y) else {
                        continue;
                    };
                    let (a, b) = (pxn(xv.pos.num()), pxn(x2.pos.num()));
                    let inset = min(BIN_INSET, (b - a) / 4.0);
                    let top = py(yv);
                    let rect = Rect {
                        x: a + inset,
                        y: min(top, base),
                        w: max(b - a - 2.0 * inset, 0.0),
                        h: (base - top).abs(),
                    };
                    g.items.push(ItemGeom {
                        row: None,
                        series: None,
                        shape: Shape::Bar {
                            rect,
                            end: End::Top,
                            round: false,
                        },
                        label: None,
                        tip: tip_of(it),
                        data: data_of(it),
                    });
                }
            }
            MarkType::Boxplot => {
                // Boxes of one category sit side by side in series order, in the slots
                // bars of several series take.
                let (band, cats) = if m.horizontal {
                    (&y_band, &r.y.categories)
                } else {
                    (&x_band, &r.x.categories)
                };
                let Some(band) = band else { continue };
                let groups = m.series.len().max(1);
                let sub = band.width / groups as f64;
                let gap = if groups > 1 { FILL_GAP } else { 0.0 };
                let thick = max(sub - gap, 1.0);
                let along = |v: &Val| if m.horizontal { px(v) } else { py(v) };
                for b in &m.boxes {
                    let slot = b
                        .series
                        .and_then(|s| m.series.iter().position(|&k| k == s))
                        .unwrap_or(0);
                    let centre =
                        band.centre(b.category) - band.width / 2.0 + (slot as f64 + 0.5) * sub;
                    let outliers = b
                        .outliers
                        .iter()
                        .filter_map(|&i| {
                            let it = m.items.get(i)?;
                            let at = along(if m.horizontal {
                                it.x.as_ref()?
                            } else {
                                it.y.as_ref()?
                            });
                            let (cx, cy) = if m.horizontal {
                                (at, centre)
                            } else {
                                (centre, at)
                            };
                            Some(PointGeom {
                                row: it.row,
                                cx,
                                cy,
                                tip: tip_of(it),
                                data: data_of(it),
                            })
                        })
                        .collect();
                    let category: Rc<str> = cats
                        .get(b.category)
                        .cloned()
                        .unwrap_or_else(|| Rc::from(""));
                    let n: Rc<str> = Rc::from(alloc::format!("{}", b.n));
                    // `{category} | n {n} | min {min} | q1 {q1} | median {median} | q3 {q3}
                    // | max {max} | whiskers {lower} to {upper}`, after the series.
                    let mut tip = Vec::with_capacity(20);
                    if let Some(s) = name(b.series) {
                        tip.push(s);
                        tip.push(Rc::from(": "));
                    }
                    tip.push(category.clone());
                    tip.push(Rc::from(" | n "));
                    tip.push(n.clone());
                    for (word, v) in [
                        (" | min ", &b.min),
                        (" | q1 ", &b.q1),
                        (" | median ", &b.median),
                        (" | q3 ", &b.q3),
                        (" | max ", &b.max),
                        (" | whiskers ", &b.lower),
                        (" to ", &b.upper),
                    ] {
                        tip.push(Rc::from(word));
                        tip.push(v.raw.clone());
                    }
                    // The category and the median take the position attributes, so the
                    // crosshair keys a box by its category and reads its median.
                    let (x, y) = if m.horizontal {
                        (b.median.raw.clone(), category)
                    } else {
                        (category, b.median.raw.clone())
                    };
                    let mut data: Vec<(&'static str, Rc<str>)> = alloc::vec![
                        ("data-merlion-x", x),
                        ("data-merlion-y", y),
                        ("data-merlion-n", n),
                        ("data-merlion-min", b.min.raw.clone()),
                        ("data-merlion-q1", b.q1.raw.clone()),
                        ("data-merlion-q3", b.q3.raw.clone()),
                        ("data-merlion-max", b.max.raw.clone()),
                        ("data-merlion-lower", b.lower.raw.clone()),
                        ("data-merlion-upper", b.upper.raw.clone()),
                    ];
                    if let Some(s) = name(b.series) {
                        data.push(("data-merlion-series", s));
                    }
                    g.items.push(ItemGeom {
                        row: None,
                        series: b.series,
                        shape: Shape::BoxPlot {
                            horizontal: m.horizontal,
                            centre,
                            width: thick,
                            lower: along(&b.lower),
                            q1: along(&b.q1),
                            median: along(&b.median),
                            q3: along(&b.q3),
                            upper: along(&b.upper),
                            outliers,
                        },
                        label: None,
                        tip,
                        data,
                    });
                }
            }
            MarkType::Line | MarkType::Area => {
                let mut keys: Vec<Option<usize>> = Vec::new();
                for it in items.iter().copied() {
                    if !keys.contains(&it.series) {
                        keys.push(it.series);
                    }
                }
                // Layers of a stack draw in series order, as they stack.
                if m.stack {
                    keys.sort_unstable();
                }
                for key in keys {
                    let mut pts: Vec<&Item> = items
                        .iter()
                        .copied()
                        .filter(|it| it.series == key)
                        .collect();
                    pts.sort_by(|a, b| {
                        let va = a.x.as_ref().map_or(0.0, |v| v.pos.num());
                        let vb = b.x.as_ref().map_or(0.0, |v| v.pos.num());
                        va.total_cmp(&vb)
                    });
                    let coords: Vec<(f64, f64, f64)> = pts
                        .iter()
                        .filter_map(|it| {
                            let (x, y) = (it.x.as_ref()?, it.y.as_ref()?);
                            if let Some(s) = it.segment {
                                return Some((px(x), pyn(s.end), pyn(s.start)));
                            }
                            let base = match (&it.y2, zero_y) {
                                (Some(y2), _) => py(y2),
                                (None, Some(z)) => z,
                                (None, None) => plot.y + plot.h,
                            };
                            Some((px(x), py(y), base))
                        })
                        .collect();
                    if coords.is_empty() {
                        continue;
                    }
                    let mut d = String::new();
                    for (i, (x, y, _)) in coords.iter().enumerate() {
                        d.push(if i == 0 { 'M' } else { 'L' });
                        crate::numfmt::push_num(&mut d, *x);
                        d.push(' ');
                        crate::numfmt::push_num(&mut d, *y);
                    }
                    let fill = m.kind == MarkType::Area;
                    if fill {
                        for (x, _, b) in coords.iter().rev() {
                            d.push('L');
                            crate::numfmt::push_num(&mut d, *x);
                            d.push(' ');
                            crate::numfmt::push_num(&mut d, *b);
                        }
                        d.push('Z');
                    }
                    let last = pts.last().copied();
                    let label = last.and_then(|it| {
                        let l = it.label.as_ref()?;
                        let (x, y, _) = *coords.last()?;
                        let label = ms.text(l, 160.0);
                        Some(TextGeom {
                            x: x + 8.0 + label.width / 2.0,
                            y,
                            label,
                        })
                    });
                    let mut data = Vec::new();
                    if let Some(s) = name(key) {
                        data.push(("data-merlion-series", s));
                    }
                    data.push((
                        "data-merlion-points",
                        Rc::from(alloc::format!("{}", coords.len())),
                    ));
                    let points = pts
                        .iter()
                        .zip(&coords)
                        .map(|(it, &(cx, cy, _))| PointGeom {
                            row: it.row,
                            cx,
                            cy,
                            tip: tip_of(it),
                            data: data_of(it),
                        })
                        .collect();
                    g.items.push(ItemGeom {
                        row: None,
                        series: key,
                        shape: Shape::Path {
                            d,
                            fill,
                            stacked: m.stack,
                            points,
                        },
                        label,
                        tip: alloc::vec![name(key).unwrap_or_else(|| Rc::from(spec.title.as_str()))],
                        data,
                    });
                }
            }
            MarkType::Dot => {
                // Larger circles draw first, so smaller ones stay visible on top of them;
                // equal sizes keep row order.
                let mut order: Vec<&Item> = items.clone();
                let size = |it: &Item| it.size.as_ref().map_or(0.0, |v| v.pos.num());
                order.sort_by(|a, b| size(b).total_cmp(&size(a)));
                for it in order {
                    let (Some(xv), Some(yv)) = (&it.x, &it.y) else {
                        continue;
                    };
                    let (cx, cy) = (px(xv), py(yv));
                    let low_end = match yv.pos {
                        Pos::Cat(c) => row_extent
                            .get(c)
                            .is_some_and(|e| e.0 < e.1 && xv.pos.num() <= e.0),
                        Pos::Num(_) => slope_left && at_first(it),
                    };
                    let rad = it.size.as_ref().map_or(DOT_R, radius_of);
                    let label = it.label.as_ref().and_then(|l| {
                        let label = ms.text(l, 160.0);
                        let off = rad + LABEL_GAP + label.width / 2.0;
                        if it.size.is_none() {
                            return Some(TextGeom {
                                x: if low_end { cx - off } else { cx + off },
                                y: cy,
                                label,
                            });
                        }
                        // A bubble's label sits right of its circle, else left, above or
                        // below it: the first place inside the plot, or in the right gutter
                        // within the bounds (a faceted chart's panel column), 2 px clear of
                        // every circle and of every bubble label placed before.
                        let (hw, hh) = (label.width / 2.0, label.height / 2.0);
                        let down = rad + LABEL_GAP + hh;
                        let at = |(x, y): (f64, f64)| Rect {
                            x: x - hw,
                            y: y - hh,
                            w: label.width,
                            h: label.height,
                        };
                        let (x, y) = [
                            (cx + off, cy),
                            (cx - off, cy),
                            (cx, cy - down),
                            (cx, cy + down),
                        ]
                        .into_iter()
                        .find(|&c| {
                            let b = at(c);
                            b.x >= plot.x
                                && b.x + b.w <= bounds.1
                                && b.y >= plot.y
                                && b.y + b.h <= plot.y + plot.h
                                && circles.iter().all(|&o| clears(&b, o))
                                && placed.iter().all(|p| apart(p, &b))
                        })?;
                        placed.push(at((x, y)));
                        Some(TextGeom { x, y, label })
                    });
                    let shape = if it.size.is_some() {
                        Shape::Bubble { cx, cy, r: rad }
                    } else {
                        Shape::Dot { cx, cy, r: DOT_R }
                    };
                    g.items.push(ItemGeom {
                        row: it.row,
                        series: it.series,
                        shape,
                        label,
                        tip: tip_of(it),
                        data: data_of(it),
                    });
                }
            }
            MarkType::Interval => {
                let band_w = if m.horizontal {
                    y_band.as_ref().map(|b| b.width)
                } else {
                    x_band.as_ref().map(|b| b.width)
                };
                let default = if m.tone == Tone::Neutral {
                    2.0
                } else {
                    min(band_w.unwrap_or(20.0) * 0.45, 12.0)
                };
                let width = m.thickness.unwrap_or(default);
                for it in items.iter().copied() {
                    let (Some(xv), Some(yv)) = (&it.x, &it.y) else {
                        continue;
                    };
                    let (x1, y1, x2, y2) = if m.horizontal {
                        let Some(x2v) = &it.x2 else { continue };
                        let y = py(yv);
                        (px(xv), y, px(x2v), y)
                    } else {
                        let Some(y2v) = &it.y2 else { continue };
                        let x = px(xv);
                        (x, py(yv), x, py(y2v))
                    };
                    let label = it.label.as_ref().map(|l| {
                        let label = ms.text(l, 160.0);
                        if m.horizontal {
                            TextGeom {
                                x: max(x1, x2) + width / 2.0 + LABEL_GAP + label.width / 2.0,
                                y: y1,
                                label,
                            }
                        } else {
                            TextGeom {
                                x: x1,
                                y: min(y1, y2) - LABEL_GAP - label.height / 2.0,
                                label,
                            }
                        }
                    });
                    g.items.push(ItemGeom {
                        row: it.row,
                        series: it.series,
                        shape: Shape::Segment {
                            x1,
                            y1,
                            x2,
                            y2,
                            width,
                        },
                        label,
                        tip: tip_of(it),
                        data: data_of(it),
                    });
                }
            }
            MarkType::Candlestick => {
                let spacing = candle_spacing.unwrap_or(plot.w);
                let body_w = clamp(spacing * CANDLE_SHARE, 1.0, MAX_CANDLE);
                for it in items.iter().copied() {
                    let (Some(xv), Some(c)) = (&it.x, &it.ohlc) else {
                        continue;
                    };
                    let x = px(xv);
                    let (open, close) = (py(&c.open), py(&c.close));
                    // A doji, open equal to close, still draws a 1 px body line.
                    let (top, h) = if (open - close).abs() < 1.0 {
                        ((open + close) / 2.0 - 0.5, 1.0)
                    } else {
                        (min(open, close), (open - close).abs())
                    };
                    let body = Rect {
                        x: x - body_w / 2.0,
                        y: top,
                        w: body_w,
                        h,
                    };
                    let high = py(&c.high);
                    // Above the wick, moved inward where it would cross the plot's side.
                    let label = it.label.as_ref().map(|l| {
                        let label = ms.text(l, column_wrap(spacing));
                        let half = label.width / 2.0;
                        TextGeom {
                            x: clamp(x, plot.x + half, plot.x + plot.w - half),
                            y: min(high, top) - LABEL_GAP - label.height / 2.0,
                            label,
                        }
                    });
                    g.items.push(ItemGeom {
                        row: it.row,
                        series: None,
                        shape: Shape::Candle {
                            x,
                            high,
                            low: py(&c.low),
                            body,
                            rising: c.rising,
                        },
                        label,
                        tip: tip_of(it),
                        data: data_of(it),
                    });
                }
            }
            MarkType::Rule => {
                let width = m.thickness.unwrap_or(1.25);
                // A note wraps to fit between the bounds, which in a faceted chart are its
                // panel's column (specs/chart.md#grid).
                let wrap = min(200.0, bounds.1 - bounds.0);
                for it in items.iter().copied() {
                    let (shape, note) = if let Some(xv) = &it.x {
                        let x = px(xv);
                        let note = m.text.as_ref().map(|t| {
                            let label = ms.text(t, wrap);
                            let w = label.width;
                            // Right of the line, else left of it, in the one-line row above
                            // the plot; a third note at the same place, or a note of several
                            // lines, drops inside the plot, moved into the bounds.
                            let right = (x + 4.0, x + 4.0 + w);
                            let left = (x - 4.0 - w, x - 4.0);
                            let free = |b: (f64, f64)| {
                                label.lines.len() <= 1
                                    && b.0 >= bounds.0
                                    && b.1 <= bounds.1
                                    && !note_boxes
                                        .iter()
                                        .any(|o: &(f64, f64)| b.0 < o.1 + 6.0 && o.0 < b.1 + 6.0)
                            };
                            let (b, inside) = if free(right) {
                                (right, false)
                            } else if free(left) {
                                (left, false)
                            } else {
                                let shift = min(bounds.1 - right.1, 0.0);
                                let lo = max(right.0 + shift, bounds.0);
                                ((lo, lo + w), true)
                            };
                            if !inside {
                                note_boxes.push(b);
                            }
                            let y = if inside {
                                plot.y + 2.0 + label.height / 2.0
                            } else {
                                plot.y - 4.0 - label.height / 2.0
                            };
                            TextGeom {
                                x: (b.0 + b.1) / 2.0,
                                y,
                                label,
                            }
                        });
                        (
                            Shape::Segment {
                                x1: x,
                                y1: plot.y,
                                x2: x,
                                y2: plot.y + plot.h,
                                width,
                            },
                            note,
                        )
                    } else if let Some(yv) = &it.y {
                        let y = py(yv);
                        let note = m.text.as_ref().map(|t| {
                            // Right-aligned with the plot and wrapped to its width, so it
                            // stays clear of the y tick labels beside the plot.
                            let label = ms.text(t, min(wrap, plot.w));
                            TextGeom {
                                x: plot.x + plot.w - label.width / 2.0,
                                y: y - 3.0 - label.height / 2.0,
                                label,
                            }
                        });
                        (
                            Shape::Segment {
                                x1: plot.x,
                                y1: y,
                                x2: plot.x + plot.w,
                                y2: y,
                                width,
                            },
                            note,
                        )
                    } else {
                        continue;
                    };
                    if let Some(n) = note {
                        g.notes.push(n);
                    }
                    g.items.push(ItemGeom {
                        row: it.row,
                        series: None,
                        shape,
                        label: None,
                        tip: tip_of(it),
                        data: data_of(it),
                    });
                }
            }
            MarkType::Span => {
                for it in items.iter().copied() {
                    let rect = match (&it.x, &it.x2, &it.y, &it.y2) {
                        (Some(a), Some(b), _, _) => {
                            let (a, b) = (px(a), px(b));
                            Rect {
                                x: min(a, b),
                                y: plot.y,
                                w: (b - a).abs(),
                                h: plot.h,
                            }
                        }
                        (_, _, Some(a), Some(b)) => {
                            let (a, b) = (py(a), py(b));
                            Rect {
                                x: plot.x,
                                y: min(a, b),
                                w: plot.w,
                                h: (b - a).abs(),
                            }
                        }
                        _ => continue,
                    };
                    if let Some(t) = &m.text {
                        let label = ms.text(t, max(rect.w - 8.0, 40.0));
                        g.notes.push(TextGeom {
                            x: rect.x + 4.0 + label.width / 2.0,
                            y: rect.y + 4.0 + label.height / 2.0,
                            label,
                        });
                    }
                    g.items.push(ItemGeom {
                        row: it.row,
                        series: None,
                        shape: Shape::Shade { rect },
                        label: None,
                        tip: tip_of(it),
                        data: data_of(it),
                    });
                }
            }
        }
        marks_geom.push(g);
    }
    marks_geom
}

/// Tick labels at a histogram's bin edges (specs/chart.md#histograms): the edges whose
/// `k` in `anchor + k × step` is a multiple of the smallest stride of 1, 2, 5, 10, … bins
/// at which neighbouring labels, each moved inside the chart, keep `EDGE_CLEAR` px apart.
/// When no stride leaves a label, the first edge takes one.
fn edge_ticks(
    ms: &mut Measure,
    bins: &histogram::Bins,
    axis: &Axis,
    (plot, width): (Rect, f64),
    label_top: f64,
) -> Vec<AxisTick> {
    let last = bins.at.len() - 1;
    let (d0, d1) = (bins.at[0], bins.at[last]);
    let labels: Vec<(f64, String, LabelLayout)> = bins
        .edges
        .iter()
        .zip(&bins.at)
        .map(|(e, &v)| {
            // Wrapped as a linear axis's tick labels are, so no label is wider than 200 px.
            let s = scale::plain_label(e, &axis.format);
            let label = ms.text(&s, EDGE_WRAP);
            (scale::map(v, d0, d1, plot.x, plot.x + plot.w), s, label)
        })
        .collect();
    // A label's box once moved inside the chart.
    let span = |k: usize| {
        let (pos, _, label) = &labels[k];
        let half = label.width / 2.0;
        let c = clamp(*pos, half, width - half);
        (c - half, c + half)
    };
    let picked = histogram::STRIDES
        .iter()
        .map(|&m| {
            (0..=last)
                .filter(|&k| (bins.phase + k as u64) % m == 0)
                .collect::<Vec<usize>>()
        })
        .find(|ks| {
            !ks.is_empty()
                && ks.len() <= MAX_TICKS
                && ks
                    .windows(2)
                    .all(|w| span(w[0]).1 + EDGE_CLEAR <= span(w[1]).0)
        })
        .unwrap_or_else(|| alloc::vec![0]);
    picked
        .into_iter()
        .map(|k| {
            let (pos, s, label) = labels[k].clone();
            let half = label.width / 2.0;
            AxisTick {
                pos,
                value: s,
                text: TextGeom {
                    x: clamp(pos, half, width - half),
                    y: label_top + label.height / 2.0,
                    label,
                },
            }
        })
        .collect()
}

/// Whether a label box keeps at least 2 px from the circle `(cx, cy, r)`.
fn clears(b: &Rect, (cx, cy, r): (f64, f64, f64)) -> bool {
    let dx = max(max(b.x - cx, cx - (b.x + b.w)), 0.0);
    let dy = max(max(b.y - cy, cy - (b.y + b.h)), 0.0);
    let reach = r + 2.0;
    dx * dx + dy * dy >= reach * reach
}

/// Whether two label boxes keep at least 2 px between them.
fn apart(a: &Rect, b: &Rect) -> bool {
    a.x + a.w + 2.0 <= b.x
        || b.x + b.w + 2.0 <= a.x
        || a.y + a.h + 2.0 <= b.y
        || b.y + b.h + 2.0 <= a.y
}

/// Whether the item's value end is at or above zero (bars label outward from zero).
fn value_sign(m: &MarkData, it: &Item) -> bool {
    let v = if m.horizontal { &it.x } else { &it.y };
    v.as_ref().is_none_or(|v| v.pos.num() >= 0.0)
}
