//! Checks every cell against its axis and resolves marks to drawable values
//! (specs/chart.md#values).
//!
//! A linear value is a JSON number or a decimal string (`"-3.15"`); a time value is an
//! ISO 8601 date in UTC; a band value is a string or a number lexeme. Every drawn value
//! keeps the exact text it came from, which the SVG carries in `data-merlion-*`
//! attributes and the outline prints, so a reader can check a mark against its source.

use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

use super::decimal::Dec;
use super::json;
use super::spec::{
    Axis, Cell, Channel, Lit, Mark, MarkType, NumberFormat, Row, ScaleType, Spec, Tone,
};
use crate::diag::{Diagnostics, Severity};
use crate::fuel::Fuel;
use crate::model::gantt::calendar;
use crate::RenderError;

pub const E_VALUE: &str = "E022";
pub const E_SERIES: &str = "E023";
pub const I_SKIPPED: &str = "I041";
/// Raw item text before XML escaping, including attribute and tooltip occurrences.
pub const MAX_DRAWN_TEXT_BYTES: usize = 8 << 20;
/// The longest share text, `100.0%` (specs/chart.md#normalised-stacks).
const MAX_SHARE_BYTES: usize = 6;
/// A normalised stack's positions count in billionths of its total; one unit is 10^-7
/// percent (specs/chart.md#normalised-stacks).
const NORMALISED_UNITS: u32 = 1_000_000_000;
const UNITS_PER_PERCENT: f64 = 10_000_000.0;

/// A value placed on an axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pos {
    /// Index into the axis categories.
    Cat(usize),
    /// A linear value, or UTC milliseconds on a time axis.
    Num(f64),
}

impl Pos {
    pub fn num(self) -> f64 {
        match self {
            Pos::Cat(i) => i as f64,
            Pos::Num(v) => v,
        }
    }
}

/// A resolved value and the text it was written as.
#[derive(Clone, Debug, PartialEq)]
pub struct Val {
    pub pos: Pos,
    pub raw: Rc<str>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// The data row, or `None` for a constant (`{"value": …}`) rule or span.
    pub row: Option<usize>,
    pub x: Option<Val>,
    pub y: Option<Val>,
    pub x2: Option<Val>,
    pub y2: Option<Val>,
    /// Index into [`Resolved::series`].
    pub series: Option<usize>,
    /// A sized dot's size value, above zero (specs/chart.md#bubbles).
    pub size: Option<Val>,
    pub label: Option<String>,
    /// Where the item sits in its stack, for an item of a stacked mark.
    pub segment: Option<Segment>,
    /// The item's share of its stack, for an item of a normalised stack: `41.3%`.
    pub share: Option<Rc<str>>,
    /// A candlestick's values, for an item of a candlestick mark.
    pub ohlc: Option<Box<Ohlc>>,
    /// A bar's extent and running sum, for an item of a waterfall mark.
    pub step: Option<Box<super::waterfall::Step>>,
}

/// One candle (specs/chart.md#candlesticks): `low` at or below `open` and `close`, and
/// `high` at or above them.
#[derive(Clone, Debug, PartialEq)]
pub struct Ohlc {
    pub open: Val,
    pub high: Val,
    pub low: Val,
    pub close: Val,
    /// `close` is at or above `open`, compared exactly as written.
    pub rising: bool,
}

/// A stacked item's extent along the value axis (specs/chart.md#stacking): the correctly
/// rounded binary64 values of the exact sums before and after it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment {
    pub start: f64,
    pub end: f64,
    /// A nonzero segment lies between this one and zero.
    pub inner: bool,
    /// A nonzero segment lies beyond this one.
    pub outer: bool,
}

/// The sum of one stacked bar, written beyond the end of its stack, or of one waterfall
/// bar drawn from zero.
#[derive(Clone, Debug, PartialEq)]
pub struct StackTotal {
    /// Index into the category axis.
    pub category: usize,
    /// The panel the stack draws in, in a faceted chart; `None` for every panel.
    pub panel: Option<usize>,
    /// The exact sum of the stack's written values.
    pub text: String,
    /// The end of the stack on the side of the total's sign.
    pub end: f64,
    pub negative: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MarkData {
    pub kind: MarkType,
    pub tone: Tone,
    pub items: Vec<Item>,
    /// Series indices this mark draws, in series order (bar groups are laid out by it).
    pub series: Vec<usize>,
    /// A bar or interval whose category axis is `y`.
    pub horizontal: bool,
    pub text: Option<String>,
    pub thickness: Option<f64>,
    pub dash: bool,
    pub has_labels: bool,
    pub stack: bool,
    /// Each stack runs from 0 to 100% of its own total.
    pub normalize: bool,
    /// Stack totals, in category order, for a stacked bar with `total`; the sums of the
    /// total and absolute bars, in row order, for a waterfall with `total`.
    pub totals: Vec<StackTotal>,
    /// A box plot's boxes, in category order and then series order.
    pub boxes: Vec<super::boxplot::Summary>,
    /// A histogram's edges and counts, once binned; its items are then its bins.
    pub bins: Option<Box<super::histogram::Bins>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AxisData {
    pub scale: ScaleType,
    /// Band categories in drawing order.
    pub categories: Vec<Rc<str>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    pub x: AxisData,
    pub y: AxisData,
    pub marks: Vec<MarkData>,
    pub series: Vec<Rc<str>>,
    /// Fields any mark reads, in first-use order (the outline's columns).
    pub fields: Vec<String>,
    /// The axis domains authored in the spec, resolved.
    pub x_domain: Option<(f64, f64)>,
    pub y_domain: Option<(f64, f64)>,
    /// The size scale, for a chart with a sized dot.
    pub size: Option<SizeData>,
    /// The panels of a faceted chart.
    pub panels: Option<Panels>,
}

/// The panels of a faceted chart (specs/chart.md#facets): one per value of the facet
/// field, each drawing the rows that hold its value.
#[derive(Clone, Debug, PartialEq)]
pub struct Panels {
    /// The facet field.
    pub field: String,
    /// Each panel's value as written, in drawing order.
    pub values: Vec<Rc<str>>,
    /// The panel of each data row; `None` for a row without a facet value.
    pub rows: Vec<Option<usize>>,
    /// The most columns, as authored.
    pub columns: Option<u8>,
}

impl Panels {
    /// Whether an item from `row` draws in panel `p`: a row in its own panel only, and a
    /// constant, which has no row, in every panel.
    pub fn holds(&self, p: usize, row: Option<usize>) -> bool {
        row.is_none_or(|r| self.rows.get(r).copied().flatten() == Some(p))
    }

    /// The panel an item from `row` draws in; `None` for a constant or a row in no panel.
    pub fn of(&self, row: Option<usize>) -> Option<usize> {
        row.and_then(|r| self.rows.get(r).copied().flatten())
    }
}

/// A row whose facet value has no panel, reported once the spec's other errors are known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PanelMiss {
    /// The value is not in `facet.domain`: the first row with it.
    Outside(usize),
    /// The value would be panel number `MAX_PANELS + 1`.
    Excess(usize),
}

/// Assigns every row to the panel of its facet value: `facet.domain` in order, else the
/// values in the order they first appear in `data`. A row without a value has no panel.
fn assign_panels(spec: &Spec) -> Option<(Panels, Vec<PanelMiss>)> {
    let f = spec.facet.as_ref()?;
    let mut values: Vec<Rc<str>> = Vec::new();
    if let Some(d) = &f.domain {
        for l in d {
            if !values.iter().any(|v| v.as_ref() == l.text) {
                values.push(Rc::from(l.text.as_str()));
            }
        }
    }
    let explicit = f.domain.is_some();
    let mut rows = Vec::with_capacity(spec.data.len());
    let mut misses = Vec::new();
    let mut outside: Vec<&str> = Vec::new();
    for (ri, row) in spec.data.iter().enumerate() {
        let Some((text, _)) = row.get(&f.field).and_then(|(c, ..)| cell_text(c)) else {
            rows.push(None);
            continue;
        };
        let panel = match values.iter().position(|v| v.as_ref() == text) {
            Some(p) => Some(p),
            // Each value outside the domain is reported once, at its first row.
            None if explicit => {
                if !outside.contains(&text) {
                    outside.push(text);
                    misses.push(PanelMiss::Outside(ri));
                }
                None
            }
            None if values.len() == super::spec::MAX_PANELS => {
                if !misses.iter().any(|m| matches!(m, PanelMiss::Excess(_))) {
                    misses.push(PanelMiss::Excess(ri));
                }
                None
            }
            None => {
                values.push(Rc::from(text));
                Some(values.len() - 1)
            }
        };
        rows.push(panel);
    }
    Some((
        Panels {
            field: f.field.clone(),
            values,
            rows,
            columns: f.columns,
        },
        misses,
    ))
}

/// The size scale of a chart's sized dots (specs/chart.md#bubbles): a circle's area is
/// proportional to its value, and `max` takes the largest radius.
#[derive(Clone, Debug, PartialEq)]
pub struct SizeData {
    /// `size.max` as written, or the largest drawn size value.
    pub max: Val,
    /// The legend's values, largest first: `max`, then a middle and the smallest drawn
    /// value when they differ from it.
    pub legend: Vec<Val>,
    /// The legend's title, `size.label`.
    pub label: Option<String>,
}

/// `-?[0-9]+(\.[0-9]+)?`: the decimal grammar of a value written as a string.
pub fn decimal(s: &str) -> Option<f64> {
    let b = s.as_bytes();
    let mut i = usize::from(b.first() == Some(&b'-'));
    let int = i;
    while b.get(i).is_some_and(u8::is_ascii_digit) {
        i += 1;
    }
    if i == int {
        return None;
    }
    if b.get(i) == Some(&b'.') {
        i += 1;
        let frac = i;
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        if i == frac {
            return None;
        }
    }
    if i != b.len() {
        return None;
    }
    s.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn two(b: &[u8], at: usize) -> Option<u8> {
    let d = |k: usize| b.get(k).filter(|c| c.is_ascii_digit()).map(|c| c - b'0');
    Some(d(at)? * 10 + d(at + 1)?)
}

/// `YYYY`, `YYYY-MM`, `YYYY-MM-DD`, or `YYYY-MM-DDTHH:MM[:SS]Z`, as UTC milliseconds.
pub fn iso_time(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    let year = s.get(0..4)?.parse::<i32>().ok().filter(|y| *y >= 1)?;
    if !b.get(0..4)?.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let (month, day, rest) = match b.len() {
        4 => (1, 1, 4),
        _ => {
            if b.get(4) != Some(&b'-') {
                return None;
            }
            let month = two(b, 5)?;
            if b.len() == 7 {
                (month, 1, 7)
            } else {
                if b.get(7) != Some(&b'-') {
                    return None;
                }
                (month, two(b, 8)?, 10)
            }
        }
    };
    let days = calendar::days_from_civil(year, month, day)?;
    if day > calendar::month_days(year, month)? {
        return None;
    }
    let mut ms = days.checked_mul(calendar::DAY_MS)?;
    if rest == b.len() {
        return Some(ms);
    }
    if rest != 10 || b.get(10) != Some(&b'T') || b.last() != Some(&b'Z') {
        return None;
    }
    let hour = two(b, 11)?;
    if b.get(13) != Some(&b':') {
        return None;
    }
    let minute = two(b, 14)?;
    let second = match b.len() {
        17 => 0,
        20 if b.get(16) == Some(&b':') => two(b, 17)?,
        _ => return None,
    };
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    ms += (i64::from(hour) * 3_600 + i64::from(minute) * 60 + i64::from(second)) * 1_000;
    Some(ms)
}

pub(super) struct Ctx<'a> {
    positions: json::Positions<'a>,
    diags: &'a mut Diagnostics,
    pub(super) errors: usize,
}

impl Ctx<'_> {
    pub(super) fn error(&mut self, code: &'static str, start: usize, end: usize, message: String) {
        self.errors += 1;
        self.diags.emit_lazy(Severity::Error, code, || {
            (self.positions.span(start, end), message)
        });
    }
}

/// The text a cell is written as, or `None` for null.
pub(super) fn cell_text(c: &Cell) -> Option<(&str, bool)> {
    match c {
        Cell::Null => None,
        Cell::Str(s) => Some((s, false)),
        Cell::Num(n) => Some((n, true)),
    }
}

/// Reads `text` as a value on `axis` (categories are resolved later).
pub(super) fn read_value(
    cx: &mut Ctx,
    axis: &Axis,
    text: &str,
    is_number: bool,
    at: (usize, usize),
    path: &str,
) -> Option<Val> {
    let pos = match axis.scale {
        ScaleType::Band => Pos::Cat(usize::MAX),
        ScaleType::Linear | ScaleType::Log => {
            let v = if is_number {
                text.parse::<f64>().ok().filter(|v| v.is_finite())
            } else {
                decimal(text)
            };
            let v = v.filter(|v| {
                *v != 0.0
                    || !text
                        .split(['e', 'E'])
                        .next()
                        .unwrap_or("")
                        .bytes()
                        .any(|b| matches!(b, b'1'..=b'9'))
            });
            match v {
                Some(v) if axis.scale == ScaleType::Log && v <= 0.0 => {
                    cx.error(
                        E_VALUE,
                        at.0,
                        at.1,
                        alloc::format!(
                            "`{}`: a log axis needs a value greater than zero, found \"{}\"",
                            path,
                            crate::diag::excerpt(text)
                        ),
                    );
                    return None;
                }
                Some(v) => Pos::Num(v),
                None => {
                    cx.error(
                        E_VALUE,
                        at.0,
                        at.1,
                        alloc::format!(
                            "`{}`: expected a finite binary64 number or decimal string without underflow such as \"-3.15\", found \"{}\"",
                            path,
                            crate::diag::excerpt(text)
                        ),
                    );
                    return None;
                }
            }
        }
        ScaleType::Time => match (!is_number).then(|| iso_time(text)).flatten() {
            Some(ms) => Pos::Num(ms as f64),
            None => {
                cx.error(
                    E_VALUE,
                    at.0,
                    at.1,
                    alloc::format!(
                        "`{}`: expected an ISO 8601 date such as \"2026-11-20\" (UTC), found \"{}\"",
                        path,
                        crate::diag::excerpt(text)
                    ),
                );
                return None;
            }
        },
    };
    Some(Val {
        pos,
        raw: Rc::from(text),
    })
}

fn lit_value(cx: &mut Ctx, axis: &Axis, lit: &Lit, path: &str) -> Option<Val> {
    read_value(
        cx,
        axis,
        &lit.text,
        lit.is_number,
        (lit.start, lit.end),
        path,
    )
}

/// Which axis a mark channel reads.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ch {
    X,
    Y,
    X2,
    Y2,
    Open,
    High,
    Low,
    Close,
}

/// Every position channel, in the order fields are first used.
const CHANNELS: [Ch; 8] = [
    Ch::X,
    Ch::Y,
    Ch::X2,
    Ch::Y2,
    Ch::Open,
    Ch::High,
    Ch::Low,
    Ch::Close,
];

impl Ch {
    fn name(self) -> &'static str {
        match self {
            Ch::X => "x",
            Ch::Y => "y",
            Ch::X2 => "x2",
            Ch::Y2 => "y2",
            Ch::Open => "open",
            Ch::High => "high",
            Ch::Low => "low",
            Ch::Close => "close",
        }
    }
}

fn channel(mark: &Mark, ch: Ch) -> Option<&Channel> {
    match ch {
        Ch::X => mark.x.as_ref(),
        Ch::Y => mark.y.as_ref(),
        Ch::X2 => mark.x2.as_ref(),
        Ch::Y2 => mark.y2.as_ref(),
        Ch::Open => mark.open.as_ref(),
        Ch::High => mark.high.as_ref(),
        Ch::Low => mark.low.as_ref(),
        Ch::Close => mark.close.as_ref(),
    }
}

/// Axis-role rules of each mark type (specs/chart.md#marks).
fn check_roles(cx: &mut Ctx, spec: &Spec, i: usize, m: &Mark) -> bool {
    use MarkType::*;
    let (xs, ys) = (spec.x.scale, spec.y.scale);
    let path = alloc::format!("/marks/{}", i);
    let fail = |cx: &mut Ctx, msg: &str| {
        cx.error(
            super::spec::E_SPEC,
            m.start,
            m.end,
            alloc::format!("`{}`: {}", path, msg),
        );
        false
    };
    let continuous = |s: ScaleType| s != ScaleType::Band;
    match m.kind {
        Bar => {
            if (xs == ScaleType::Band && ys == ScaleType::Log)
                || (ys == ScaleType::Band && xs == ScaleType::Log)
            {
                return fail(cx, "a bar draws from zero, which a log axis does not have");
            }
            let ok = (xs == ScaleType::Band && ys == ScaleType::Linear)
                || (ys == ScaleType::Band && xs == ScaleType::Linear);
            if !ok {
                return fail(cx, "a bar mark needs one band axis and one linear axis");
            }
            let value = if xs == ScaleType::Band {
                &spec.y
            } else {
                &spec.x
            };
            if value.zero == Some(false) {
                return fail(
                    cx,
                    "a bar mark draws from zero, so its value axis cannot set `zero: false`",
                );
            }
        }
        Line | Area => {
            if ys != ScaleType::Linear && ys != ScaleType::Log {
                return fail(cx, "a line or area mark needs a linear or log y axis");
            }
            if m.kind == Area && ys == ScaleType::Log && m.stack {
                return fail(
                    cx,
                    "a stacked area stacks from zero, which a log axis does not have",
                );
            }
            if m.kind == Area && ys == ScaleType::Log && m.y2.is_none() {
                return fail(
                    cx,
                    "an area without `y2` fills to zero, which a log axis does not have",
                );
            }
            if m.kind == Area && spec.y.zero == Some(false) && m.y2.is_none() {
                return fail(
                    cx,
                    "an area without `y2` fills to zero, so the y axis cannot set `zero: false`",
                );
            }
        }
        Dot => {
            if m.size.is_some() && (xs == ScaleType::Band || ys == ScaleType::Band) {
                return fail(
                    cx,
                    "a sized dot needs a linear, log or time axis for both x and y",
                );
            }
        }
        Interval => {
            let end_axis = if m.x2.is_some() { xs } else { ys };
            if !continuous(end_axis) {
                return fail(cx, "an interval runs along a linear, log or time axis");
            }
        }
        Rule | Span => {
            let axis = if m.x.is_some() { xs } else { ys };
            if !continuous(axis) {
                return fail(cx, "a rule or span sits on a linear, log or time axis");
            }
        }
        Candlestick => {
            if !matches!(xs, ScaleType::Band | ScaleType::Time) || ys != ScaleType::Linear {
                return fail(
                    cx,
                    "a candlestick mark needs a band or time x axis and a linear y axis",
                );
            }
        }
        Waterfall => {
            if (xs == ScaleType::Band && ys == ScaleType::Log)
                || (ys == ScaleType::Band && xs == ScaleType::Log)
            {
                return fail(
                    cx,
                    "a waterfall draws totals from zero, which a log axis does not have",
                );
            }
            let ok = (xs == ScaleType::Band && ys == ScaleType::Linear)
                || (ys == ScaleType::Band && xs == ScaleType::Linear);
            if !ok {
                return fail(
                    cx,
                    "a waterfall mark needs one band axis and one linear axis",
                );
            }
            let value = if xs == ScaleType::Band {
                &spec.y
            } else {
                &spec.x
            };
            if value.zero == Some(false) {
                return fail(
                    cx,
                    "a waterfall draws totals from zero, so its value axis cannot set `zero: false`",
                );
            }
        }
        Histogram => {
            if xs == ScaleType::Log {
                return fail(
                    cx,
                    "a histogram's bins are equal steps of value, which a log axis does not draw at equal widths",
                );
            }
            if xs != ScaleType::Linear || ys != ScaleType::Linear {
                return fail(
                    cx,
                    "a histogram needs a linear x axis, which it bins, and a linear y axis, which counts rows",
                );
            }
            if spec.y.zero == Some(false) {
                return fail(
                    cx,
                    "a histogram's bars stand on zero, so its y axis cannot set `zero: false`",
                );
            }
        }
        Boxplot => {
            let value = |s: ScaleType| matches!(s, ScaleType::Linear | ScaleType::Log);
            if !((xs == ScaleType::Band && value(ys)) || (ys == ScaleType::Band && value(xs))) {
                return fail(
                    cx,
                    "a box plot needs one band axis and one linear or log axis",
                );
            }
        }
    }
    if m.series.is_some() && m.tone != Tone::Series {
        return fail(
            cx,
            "`series` colours a mark by series; drop it or drop `tone`",
        );
    }
    true
}

fn row_based(mark: &Mark) -> bool {
    CHANNELS
        .iter()
        .any(|&c| matches!(channel(mark, c), Some(Channel::Field(_))))
        || matches!(mark.size, Some(Channel::Field(_)))
}

fn complete_row(mark: &Mark, row: &Row) -> bool {
    let present = |field: &str| row.get(field).is_some_and(|(c, ..)| cell_text(c).is_some());
    CHANNELS
        .iter()
        .all(|&ch| !matches!(channel(mark, ch), Some(Channel::Field(f)) if !present(f)))
        && !matches!(&mark.series, Some(Channel::Field(f)) if !present(f))
        && !matches!(&mark.size, Some(Channel::Field(f)) if !present(f))
        && mark.label.as_deref().is_none_or(present)
}

fn item_text_bytes(mark: &Mark, row: Option<&Row>) -> usize {
    // A histogram draws its bins, not its values; each bin is charged as it is built.
    if mark.kind == MarkType::Histogram {
        return 0;
    }
    let channel_bytes = |c: &Channel| match c {
        Channel::Const(l) => l.text.len(),
        Channel::Field(f) => row
            .and_then(|r| r.get(f))
            .and_then(|(c, ..)| cell_text(c).map(|(t, _)| t.len()))
            .unwrap_or(0),
    };
    // A size is written twice too, in its attribute and its tooltip.
    let positions_and_series = CHANNELS
        .into_iter()
        .map(|ch| channel(mark, ch))
        .chain([mark.series.as_ref(), mark.size.as_ref()])
        .flatten()
        .map(channel_bytes)
        .fold(0usize, |sum, bytes| {
            sum.saturating_add(bytes.saturating_mul(2))
        });
    // A bubble writes its label in its tooltip as well.
    let label = mark
        .label
        .as_ref()
        .and_then(|f| row.and_then(|r| r.get(f)))
        .and_then(|(c, ..)| cell_text(c))
        .map_or(0, |(t, _)| t.len())
        .saturating_mul(if mark.size.is_some() { 2 } else { 1 });
    // A normalised segment's share is written twice, attribute and tooltip.
    let share = if mark.normalize {
        2 * MAX_SHARE_BYTES
    } else {
        0
    };
    // A waterfall bar writes its measure in its attribute and its tooltip.
    let measure = if mark.kind == MarkType::Waterfall {
        2 * super::waterfall::MEASURE_BYTES
    } else {
        0
    };
    positions_and_series
        .saturating_add(label)
        .saturating_add(share)
        .saturating_add(measure)
        .saturating_add(mark.text.as_ref().map_or(0, |t| t.len().saturating_mul(2)))
}

/// Charges every mark and drawable row before allocating resolved items or copying
/// source values. Missing cells do not consume an item unit.
pub fn resolve(
    src: &str,
    spec: &Spec,
    diags: &mut Diagnostics,
    fuel: &mut Fuel,
) -> Result<Option<Resolved>, RenderError> {
    let mut text_bytes = 0usize;
    // In a faceted chart a row draws only in its panel, and a constant in every panel
    // (specs/chart.md#facets).
    let panels = assign_panels(spec);
    let in_panel = |ri: usize| {
        panels
            .as_ref()
            .is_none_or(|(p, _)| p.rows.get(ri).copied().flatten().is_some())
    };
    let copies = panels.as_ref().map_or(1, |(p, _)| p.values.len().max(1));
    for mark in &spec.marks {
        fuel.burn(1)
            .map_err(|_| RenderError::TooLarge { what: "fuel" })?;
        // A stacked item's second unit covers its running sum and its share of the total; a
        // waterfall bar's covers its running sum; a sized dot's reads its size exactly
        // against the scale's ends. A box plot's value takes one unit per halving of the
        // rows its mark draws, for its share of the sort.
        let waterfall = mark.kind == MarkType::Waterfall;
        let per_item = if mark.stack || waterfall || mark.size.is_some() {
            2
        } else if mark.kind == MarkType::Boxplot {
            let drawn = spec.data.iter().filter(|r| complete_row(mark, r)).count();
            1 + super::boxplot::sort_units(drawn)
        } else {
            1
        };
        let mut charge_item = |row: Option<&Row>| {
            fuel.burn(per_item)
                .map_err(|_| RenderError::TooLarge { what: "fuel" })?;
            text_bytes = text_bytes.saturating_add(item_text_bytes(mark, row));
            if text_bytes > MAX_DRAWN_TEXT_BYTES {
                return Err(RenderError::TooLarge { what: "chart text" });
            }
            Ok(())
        };
        if row_based(mark) {
            // A waterfall draws every row, or fails.
            for (ri, row) in spec.data.iter().enumerate() {
                if waterfall || (in_panel(ri) && complete_row(mark, row)) {
                    charge_item(Some(row))?;
                }
            }
        } else {
            for _ in 0..copies {
                charge_item(None)?;
            }
        }
    }
    // Each panel costs one unit for its axes and title, and draws its value twice: in its
    // title and in its group's attribute.
    if let Some((p, _)) = &panels {
        for v in &p.values {
            fuel.burn(1)
                .map_err(|_| RenderError::TooLarge { what: "fuel" })?;
            text_bytes = text_bytes.saturating_add(v.len().saturating_mul(2));
            if text_bytes > MAX_DRAWN_TEXT_BYTES {
                return Err(RenderError::TooLarge { what: "chart text" });
            }
        }
    }
    // A total's length depends on its sum, so totals draw on what the items leave of the
    // text limit, each checked before it is built.
    let mut budget = TextBudget {
        left: (MAX_DRAWN_TEXT_BYTES - text_bytes) as u64,
        exceeded: false,
    };
    let resolved = resolve_values(src, spec, diags, &mut budget, panels);
    if budget.exceeded {
        return Err(RenderError::TooLarge { what: "chart text" });
    }
    // Every panel holds a tick per band category, and draws their labels where it draws
    // its tick labels: one unit and the category's bytes per category in each panel.
    if let Some((r, p)) = resolved
        .as_ref()
        .and_then(|r| Some((r, r.panels.as_ref()?)))
    {
        let (count, bytes) =
            r.x.categories
                .iter()
                .chain(&r.y.categories)
                .fold((0u64, 0u64), |(n, b), c| {
                    (n + 1, b.saturating_add(c.len() as u64))
                });
        let copies = p.values.len() as u64;
        fuel.burn(count.saturating_mul(copies))
            .map_err(|_| RenderError::TooLarge { what: "fuel" })?;
        if bytes.saturating_mul(copies) > budget.left {
            return Err(RenderError::TooLarge { what: "chart text" });
        }
    }
    // A histogram's bins are known once its values are counted; there are at most
    // `MAX_BINS` of them.
    for bins in resolved
        .iter()
        .flat_map(|r| r.marks.iter())
        .filter_map(|m| m.bins.as_deref())
    {
        fuel.burn(bins.counts.len() as u64)
            .map_err(|_| RenderError::TooLarge { what: "fuel" })?;
    }
    Ok(resolved)
}

/// Drawn item text left for stack totals and waterfall sums.
pub(super) struct TextBudget {
    pub(super) left: u64,
    pub(super) exceeded: bool,
}

fn resolve_values(
    src: &str,
    spec: &Spec,
    diags: &mut Diagnostics,
    budget: &mut TextBudget,
    panels: Option<(Panels, Vec<PanelMiss>)>,
) -> Option<Resolved> {
    let mut cx = Ctx {
        positions: json::Positions::new(src),
        diags,
        errors: 0,
    };
    // Facet errors are independent of the marks, so they report beside the passes that
    // stop resolving early.
    let panels = panels.map(|(p, misses)| {
        check_panels(&mut cx, spec, &p, &misses);
        p
    });
    if spec.x.scale == spec.y.scale && matches!(spec.x.scale, ScaleType::Band | ScaleType::Time) {
        cx.error(
            super::spec::E_SPEC,
            spec.y.start,
            spec.y.end,
            alloc::format!(
                "`/y`: x and y cannot both be {} axes",
                spec.x.scale.as_str()
            ),
        );
        return None;
    }
    let mut roles_ok = true;
    for (i, m) in spec.marks.iter().enumerate() {
        roles_ok &= check_roles(&mut cx, spec, i, m);
    }
    roles_ok &= histogram_company(&mut cx, spec);
    if !roles_ok {
        return None;
    }

    // Every referenced field must exist in at least one row: a misspelt field would
    // otherwise draw an empty mark.
    let mut fields: Vec<String> = Vec::new();
    for (i, m) in spec.marks.iter().enumerate() {
        let mut names: Vec<(&str, &str)> = Vec::new();
        for ch in CHANNELS {
            if let Some(Channel::Field(f)) = channel(m, ch) {
                names.push((ch.name(), f));
            }
        }
        if let Some(Channel::Field(f)) = &m.size {
            names.push(("size", f));
        }
        if let Some(Channel::Field(f)) = &m.series {
            names.push(("series", f));
        }
        if let Some(f) = &m.measure {
            names.push(("measure", f));
        }
        if let Some(f) = &m.label {
            names.push(("label", f));
        }
        for (member, f) in names {
            if !spec.data.iter().any(|r| r.get(f).is_some()) {
                cx.error(
                    super::spec::E_SPEC,
                    m.start,
                    m.end,
                    alloc::format!(
                        "`/marks/{}/{}`: no row has the field `{}`",
                        i,
                        member,
                        crate::diag::excerpt(f)
                    ),
                );
            } else if !fields.iter().any(|g| g == f)
                && !(m.kind == MarkType::Histogram && member == "x")
            {
                // A histogram's values reach the outline through its bins.
                fields.push(String::from(f));
            }
        }
    }

    // The outline reads like a table: category columns first, then values.
    let on_band = |f: &str| {
        spec.marks.iter().any(|m| {
            CHANNELS.iter().any(|&ch| {
                let axis = if matches!(ch, Ch::X | Ch::X2) {
                    &spec.x
                } else {
                    &spec.y
                };
                axis.scale == ScaleType::Band
                    && matches!(channel(m, ch), Some(Channel::Field(g)) if g == f)
            })
        })
    };
    let (mut first, rest): (Vec<String>, Vec<String>) =
        fields.into_iter().partition(|f| on_band(f));
    first.extend(rest);
    let fields = first;

    let axis_of = |ch: Ch| {
        if matches!(ch, Ch::X | Ch::X2) {
            &spec.x
        } else {
            &spec.y
        }
    };

    // Band categories: the authored domain, else first appearance in mark, then row, order.
    let mut cats: [Vec<Rc<str>>; 2] = [Vec::new(), Vec::new()];
    for (k, axis) in [&spec.x, &spec.y].into_iter().enumerate() {
        if axis.scale != ScaleType::Band {
            continue;
        }
        if let Some(d) = &axis.domain {
            for l in d {
                if cats[k].iter().any(|c| c.as_ref() == l.text) {
                    cx.error(
                        super::spec::E_SPEC,
                        l.start,
                        l.end,
                        alloc::format!(
                            "`/{}/domain`: \"{}\" is listed twice",
                            if k == 0 { "x" } else { "y" },
                            crate::diag::excerpt(&l.text)
                        ),
                    );
                } else {
                    cats[k].push(Rc::from(l.text.as_str()));
                }
            }
        }
    }

    let mut series: Vec<Rc<str>> = Vec::new();
    let explicit_series = spec.series_domain.is_some();
    if let Some(d) = &spec.series_domain {
        for l in d {
            if !series.iter().any(|s| s.as_ref() == l.text) {
                series.push(Rc::from(l.text.as_str()));
            }
        }
    }

    let x_domain = domain(&mut cx, &spec.x, "/x/domain");
    let y_domain = domain(&mut cx, &spec.y, "/y/domain");
    // A normalised stack draws on a 0–100 percent axis (specs/chart.md#normalised-stacks).
    let percent = percent_axes(spec);
    let x_domain = percent_domain(&mut cx, &spec.x, "x", percent[0], x_domain);
    let y_domain = percent_domain(&mut cx, &spec.y, "y", percent[1], y_domain);
    // How a diagnostic names the bound of each axis's values.
    let bound = |k: usize, name: &str| match percent[k] {
        Some(mi) => alloc::format!("the 0–100 percent axis of `/marks/{}`", mi),
        None => alloc::format!("`/{}/domain`", name),
    };
    for (axis, name, dom, on_x) in [
        (&spec.x, "x", x_domain, true),
        (&spec.y, "y", y_domain, false),
    ] {
        let baseline = spec.marks.iter().any(|m| match m.kind {
            MarkType::Bar | MarkType::Waterfall => (spec.y.scale == ScaleType::Band) == on_x,
            MarkType::Area => !on_x && m.y2.is_none(),
            _ => false,
        });
        // A histogram shares its chart with rules and spans alone.
        let counts = !on_x && spec.marks.iter().any(|m| m.kind == MarkType::Histogram);
        if (baseline || counts) && dom.is_some_and(|(lo, hi)| lo > 0.0 || hi < 0.0) {
            let message = if counts {
                "must include zero, where a histogram's bars start"
            } else {
                "must include zero for a bar, a waterfall or an area without `y2`"
            };
            cx.error(
                E_VALUE,
                axis.start,
                axis.end,
                alloc::format!("`/{}/domain`: {}", name, message),
            );
        }
    }
    if cx.diags.has_errors() {
        return None;
    }

    let mut marks = Vec::with_capacity(spec.marks.len());
    for (mi, m) in spec.marks.iter().enumerate() {
        let horizontal = match m.kind {
            MarkType::Bar | MarkType::Waterfall | MarkType::Boxplot => {
                spec.y.scale == ScaleType::Band
            }
            MarkType::Interval => m.x2.is_some(),
            _ => false,
        };
        if m.kind == MarkType::Waterfall {
            let items = super::waterfall::items(&mut cx, spec, mi, m, horizontal);
            marks.push(MarkData {
                kind: m.kind,
                tone: m.tone,
                items,
                series: Vec::new(),
                horizontal,
                text: None,
                thickness: None,
                dash: false,
                has_labels: m.label.is_some(),
                stack: false,
                normalize: false,
                totals: Vec::new(),
                boxes: Vec::new(),
                bins: None,
            });
            continue;
        }
        let row_based = row_based(m);
        let count = if row_based { spec.data.len() } else { 1 };
        let mut constants: [Option<Option<Val>>; CHANNELS.len()] = core::array::from_fn(|_| None);
        let mut size_constant: Option<Option<Val>> = None;
        let mut items = Vec::new();
        let mut skipped = 0usize;
        for ri in 0..count {
            let r = row_based.then(|| (ri, &spec.data[ri]));
            // A row without a facet value draws in no panel (specs/chart.md#facets).
            let placed = |ri: usize| {
                panels
                    .as_ref()
                    .is_none_or(|p| p.rows.get(ri).copied().flatten().is_some())
            };
            if r.is_some_and(|(ri, row)| !placed(ri) || !complete_row(m, row)) {
                skipped += 1;
                continue;
            }
            let mut item = Item {
                row: r.map(|(i, _)| i),
                x: None,
                y: None,
                x2: None,
                y2: None,
                series: None,
                size: None,
                label: None,
                segment: None,
                share: None,
                ohlc: None,
                step: None,
            };
            let mut candle: [Option<Val>; 4] = core::array::from_fn(|_| None);
            let mut missing = false;
            for (ci, ch) in CHANNELS.into_iter().enumerate() {
                let Some(c) = channel(m, ch) else { continue };
                let axis = axis_of(ch);
                let v = match (c, r) {
                    (Channel::Const(l), _) => constants[ci]
                        .get_or_insert_with(|| {
                            lit_value(
                                &mut cx,
                                axis,
                                l,
                                &alloc::format!("/marks/{}/{}/value", mi, ch.name()),
                            )
                        })
                        .clone(),
                    (Channel::Field(f), Some((ri, row))) => match row.get(f) {
                        Some((cell, s, e)) => match cell_text(cell) {
                            Some((t, num)) => read_value(
                                &mut cx,
                                axis,
                                t,
                                num,
                                (s, e),
                                &super::spec::child(&alloc::format!("/data/{}", ri), f),
                            ),
                            None => {
                                missing = true;
                                None
                            }
                        },
                        None => {
                            missing = true;
                            None
                        }
                    },
                    (Channel::Field(_), None) => None,
                };
                if missing {
                    break;
                }
                let Some(v) = v else { continue };
                match ch {
                    Ch::X => item.x = Some(v),
                    Ch::Y => item.y = Some(v),
                    Ch::X2 => item.x2 = Some(v),
                    Ch::Y2 => item.y2 = Some(v),
                    Ch::Open => candle[0] = Some(v),
                    Ch::High => candle[1] = Some(v),
                    Ch::Low => candle[2] = Some(v),
                    Ch::Close => candle[3] = Some(v),
                }
            }
            if missing {
                skipped += 1;
                continue;
            }
            if let [Some(open), Some(high), Some(low), Some(close)] = candle {
                item.ohlc = ohlc(&mut cx, m, mi, r, [open, high, low, close]);
            }
            if let (Some(f), Some((_, row))) = (&m.label, r) {
                item.label = row
                    .get(f)
                    .and_then(|(c, ..)| cell_text(c))
                    .map(|(t, _)| String::from(t));
                if item.label.is_none() {
                    skipped += 1;
                    continue;
                }
            }
            let named: Option<(&str, usize, usize, String)> = match (&m.series, r) {
                (Some(Channel::Const(l)), _) => Some((
                    l.text.as_str(),
                    l.start,
                    l.end,
                    alloc::format!("/marks/{}/series/value", mi),
                )),
                (Some(Channel::Field(f)), Some((ri, row))) => {
                    match row
                        .get(f)
                        .and_then(|(c, s, e)| cell_text(c).map(|t| (t.0, s, e)))
                    {
                        Some((name, s, e)) => Some((
                            name,
                            s,
                            e,
                            super::spec::child(&alloc::format!("/data/{}", ri), f),
                        )),
                        None => {
                            missing = true;
                            None
                        }
                    }
                }
                _ => None,
            };
            if missing {
                skipped += 1;
                continue;
            }
            if let Some((name, s, e, path)) = named {
                match series.iter().position(|n| n.as_ref() == name) {
                    Some(k) => item.series = Some(k),
                    None if explicit_series => {
                        cx.error(
                            E_VALUE,
                            s,
                            e,
                            alloc::format!(
                                "`{}`: series \"{}\" is not in `/series/domain`",
                                path,
                                crate::diag::excerpt(name)
                            ),
                        );
                    }
                    None => {
                        series.push(Rc::from(name));
                        item.series = Some(series.len() - 1);
                    }
                }
            }
            item.size = match (&m.size, r) {
                (Some(Channel::Const(l)), _) => size_constant
                    .get_or_insert_with(|| {
                        size_value(
                            &mut cx,
                            &l.text,
                            l.is_number,
                            (l.start, l.end),
                            &alloc::format!("/marks/{}/size/value", mi),
                        )
                    })
                    .clone(),
                (Some(Channel::Field(f)), Some((ri, row))) => {
                    row.get(f).and_then(|(cell, s, e)| {
                        let (t, num) = cell_text(cell)?;
                        size_value(
                            &mut cx,
                            t,
                            num,
                            (s, e),
                            &super::spec::child(&alloc::format!("/data/{}", ri), f),
                        )
                    })
                }
                _ => None,
            };
            items.push(item);
        }
        if skipped > 0 {
            cx.diags.emit_lazy(Severity::Info, I_SKIPPED, || {
                (
                    cx.positions.span(m.start, m.end),
                    alloc::format!(
                        "`/marks/{}`: {} of {} rows have no value for this mark and are not drawn",
                        mi,
                        skipped,
                        spec.data.len()
                    ),
                )
            });
        }
        let mut used: Vec<usize> = items.iter().filter_map(|it| it.series).collect();
        used.sort_unstable();
        used.dedup();
        marks.push(MarkData {
            kind: m.kind,
            tone: m.tone,
            items,
            series: used,
            horizontal,
            text: m.text.clone(),
            thickness: m.thickness,
            dash: m.dash,
            has_labels: m.label.is_some(),
            stack: m.stack,
            normalize: m.normalize,
            totals: Vec::new(),
            boxes: Vec::new(),
            bins: None,
        });
    }
    let size = size_scale(&mut cx, spec, &marks, budget);
    if cx.diags.has_errors() {
        return None;
    }

    // Categories in first-appearance order, then index every band value.
    for (k, axis) in [&spec.x, &spec.y].into_iter().enumerate() {
        if axis.scale != ScaleType::Band {
            continue;
        }
        let explicit = axis.domain.is_some();
        for m in &mut marks {
            for it in &mut m.items {
                let vals = if k == 0 {
                    [it.x.as_mut(), it.x2.as_mut()]
                } else {
                    [it.y.as_mut(), it.y2.as_mut()]
                };
                for v in vals.into_iter().flatten() {
                    let idx = match cats[k].iter().position(|c| *c == v.raw) {
                        Some(i) => i,
                        None if explicit => {
                            let row = it.row.unwrap_or(0);
                            let at = spec.data.get(row).map_or((0, 0), |r| (r.start, r.end));
                            cx.error(
                                E_VALUE,
                                at.0,
                                at.1,
                                alloc::format!(
                                    "`/data/{}`: \"{}\" is not in `/{}/domain`",
                                    row,
                                    crate::diag::excerpt(&v.raw),
                                    if k == 0 { "x" } else { "y" }
                                ),
                            );
                            continue;
                        }
                        None => {
                            if cats[k].len() == super::MAX_CATEGORIES {
                                cx.error(
                                    E_VALUE,
                                    axis.start,
                                    axis.end,
                                    alloc::format!(
                                        "`/{}`: more than {} categories",
                                        if k == 0 { "x" } else { "y" },
                                        super::MAX_CATEGORIES
                                    ),
                                );
                                return None;
                            }
                            cats[k].push(v.raw.clone());
                            cats[k].len() - 1
                        }
                    };
                    v.pos = Pos::Cat(idx);
                }
            }
        }
    }
    if series.len() > super::MAX_SERIES {
        let at = spec.marks.iter().find(|m| m.series.is_some());
        cx.error(
            E_SERIES,
            at.map_or(0, |m| m.start),
            at.map_or(0, |m| m.end),
            alloc::format!(
                "{} series, but the categorical palette has {} colours: fold the smallest into \"Other\" or split the chart",
                series.len(),
                super::MAX_SERIES
            ),
        );
    }
    if cx.diags.has_errors() {
        return None;
    }
    // Without an `x` domain, a histogram's bins cover the values rules and spans draw on
    // `x` too.
    let x_others: Vec<Rc<str>> = marks
        .iter()
        .filter(|m| matches!(m.kind, MarkType::Rule | MarkType::Span))
        .flat_map(|m| m.items.iter())
        .flat_map(|it| [&it.x, &it.x2])
        .flatten()
        .map(|v| v.raw.clone())
        .collect();
    for (mi, m) in marks.iter_mut().enumerate() {
        let dom = if m.horizontal { x_domain } else { y_domain };
        if m.stack {
            let bound = if m.horizontal {
                bound(0, "x")
            } else {
                bound(1, "y")
            };
            stack(
                &mut cx,
                spec,
                mi,
                m,
                (&series, panels.as_ref()),
                (dom, &bound),
                budget,
            );
        }
        if m.kind == MarkType::Waterfall {
            super::waterfall::run(&mut cx, spec, mi, m, dom, budget);
        }
        if m.kind == MarkType::Histogram {
            super::histogram::run(&mut cx, spec, mi, m, &x_others, y_domain, budget);
        }
        if m.kind == MarkType::Boxplot {
            super::boxplot::run(m, budget);
        }
    }
    // An authored domain is a promise about every value: a value outside it would draw
    // past the plot edge or be clipped, and a clipped bar misstates its value.
    for (axis_name, dom, on_x) in [("x", x_domain, true), ("y", y_domain, false)] {
        let Some((d0, d1)) = dom else { continue };
        let bound = bound(usize::from(!on_x), axis_name);
        // A log axis places values by their written decimal, so it compares positions.
        let log = log_ends(if on_x { &spec.x } else { &spec.y });
        for (mi, m) in marks.iter().enumerate() {
            // A stack's or waterfall's extents were checked against the value axis as they
            // were built; a waterfall bar's value is a change, not a position. A histogram
            // checked its values and its counts exactly as it binned them.
            if ((m.stack || m.kind == MarkType::Waterfall) && m.horizontal == on_x)
                || m.kind == MarkType::Histogram
            {
                continue;
            }
            for it in &m.items {
                let vals = if on_x {
                    [&it.x, &it.x2]
                } else {
                    [&it.y, &it.y2]
                };
                // A candle's low and high bound its open and close.
                let candle = it
                    .ohlc
                    .as_deref()
                    .filter(|_| !on_x)
                    .map(|c| [&c.low, &c.high]);
                for v in vals
                    .into_iter()
                    .flatten()
                    .chain(candle.into_iter().flatten())
                {
                    let n = v.pos.num();
                    let outside = match log {
                        Some((q0, q1)) => log_q64(&v.raw).is_some_and(|q| q < q0 || q > q1),
                        None => n < d0 || n > d1,
                    };
                    if outside {
                        let (s, e) = match it.row.and_then(|r| spec.data.get(r)) {
                            Some(row) => (row.start, row.end),
                            None => spec.marks.get(mi).map_or((0, 0), |m| (m.start, m.end)),
                        };
                        cx.error(
                            E_VALUE,
                            s,
                            e,
                            alloc::format!(
                                "`/marks/{}`: {} lies outside {}",
                                mi,
                                crate::diag::excerpt(&v.raw),
                                bound
                            ),
                        );
                    }
                }
            }
        }
    }
    if cx.diags.has_errors() {
        return None;
    }
    let [xc, yc] = cats;
    Some(Resolved {
        x: AxisData {
            scale: spec.x.scale,
            categories: xc,
        },
        y: AxisData {
            scale: spec.y.scale,
            categories: yc,
        },
        marks,
        series,
        fields,
        x_domain,
        y_domain,
        panels,
        size,
    })
}

/// Reports what keeps rows from their panels (specs/chart.md#facets): a facet field no row
/// has, a value listed twice in `facet.domain`, a row value outside it, and a value past
/// the panel limit.
fn check_panels(cx: &mut Ctx, spec: &Spec, p: &Panels, misses: &[PanelMiss]) {
    let Some(f) = spec.facet.as_ref() else {
        return;
    };
    // A field that is null in every row names no panel, so the chart would draw nothing.
    let present = spec.data.iter().filter_map(|r| r.get(&f.field));
    let field = crate::diag::excerpt(&f.field);
    let missing = if present.clone().next().is_none() {
        Some(alloc::format!(
            "`/facet/field`: no row has the field `{field}`"
        ))
    } else if present.clone().all(|(c, ..)| cell_text(c).is_none()) {
        Some(alloc::format!(
            "`/facet/field`: `{field}` is null in every row, so no row has a panel"
        ))
    } else {
        None
    };
    if let Some(message) = missing {
        cx.error(super::spec::E_SPEC, f.field_at.0, f.field_at.1, message);
    }
    for (i, l) in f.domain.iter().flatten().enumerate() {
        let first = f.domain.iter().flatten().position(|o| o.text == l.text);
        if first != Some(i) {
            cx.error(
                super::spec::E_SPEC,
                l.start,
                l.end,
                alloc::format!(
                    "`/facet/domain/{}`: \"{}\" is listed twice",
                    i,
                    crate::diag::excerpt(&l.text)
                ),
            );
        }
    }
    for miss in misses {
        let (PanelMiss::Outside(ri) | PanelMiss::Excess(ri)) = *miss;
        let Some((cell, s, e)) = spec.data.get(ri).and_then(|r| r.get(&f.field)) else {
            continue;
        };
        let text = cell_text(cell).map_or("", |t| t.0);
        let path = super::spec::child(&alloc::format!("/data/{}", ri), &f.field);
        let message = match miss {
            PanelMiss::Outside(_) => alloc::format!(
                "`{}`: \"{}\" is not in `/facet/domain`",
                path,
                crate::diag::excerpt(text)
            ),
            PanelMiss::Excess(_) => alloc::format!(
                "`{}`: \"{}\" would be panel {}, but a faceted chart draws at most {} panels: fold the smallest values together or split the chart",
                path,
                crate::diag::excerpt(text),
                p.values.len() + 1,
                super::spec::MAX_PANELS
            ),
        };
        cx.error(E_VALUE, s, e, message);
    }
}

/// A chart with a histogram holds that one histogram, and rules and spans beside it: its
/// `y` axis counts rows, which no other mark draws on (specs/chart.md#histograms).
fn histogram_company(cx: &mut Ctx, spec: &Spec) -> bool {
    let Some(first) = spec
        .marks
        .iter()
        .position(|m| m.kind == MarkType::Histogram)
    else {
        return true;
    };
    let mut ok = true;
    for (j, m) in spec.marks.iter().enumerate() {
        let message = match m.kind {
            MarkType::Histogram if j != first => String::from("a chart holds one histogram"),
            MarkType::Histogram | MarkType::Rule | MarkType::Span => continue,
            other => alloc::format!(
                "a histogram's y axis counts rows, so the chart holds rules and spans beside it, not a {} mark",
                other.as_str()
            ),
        };
        ok = false;
        cx.error(
            super::spec::E_SPEC,
            m.start,
            m.end,
            alloc::format!("`/marks/{}`: {}", j, message),
        );
    }
    ok
}

/// A linear axis without a domain: how a size value reads ([`size_value`]).
fn size_axis() -> Axis {
    Axis {
        scale: ScaleType::Linear,
        label: None,
        domain: None,
        zero: None,
        format: NumberFormat::default(),
        time_format: None,
        start: 0,
        end: 0,
    }
}

/// Reads a size: a linear value ([`read_value`]) above zero (specs/chart.md#bubbles).
fn size_value(
    cx: &mut Ctx,
    text: &str,
    is_number: bool,
    at: (usize, usize),
    path: &str,
) -> Option<Val> {
    let v = read_value(cx, &size_axis(), text, is_number, at, path)?;
    if v.pos.num() > 0.0 {
        return Some(v);
    }
    cx.error(
        E_VALUE,
        at.0,
        at.1,
        alloc::format!(
            "`{}`: a size needs a value greater than zero, found \"{}\"",
            path,
            crate::diag::excerpt(text)
        ),
    );
    None
}

/// The JSON path and source span of item `it`'s size in mark `mi`.
fn size_at(spec: &Spec, mi: usize, it: &Item) -> (String, usize, usize) {
    let Some(sm) = spec.marks.get(mi) else {
        return (String::new(), 0, 0);
    };
    match &sm.size {
        Some(Channel::Const(l)) => (alloc::format!("/marks/{}/size/value", mi), l.start, l.end),
        Some(Channel::Field(f)) => {
            let row = it.row.and_then(|r| spec.data.get(r).map(|row| (r, row)));
            let (s, e) = row
                .and_then(|(_, row)| row.get(f).map(|(_, s, e)| (s, e)))
                .unwrap_or((sm.start, sm.end));
            (
                super::spec::child(&alloc::format!("/data/{}", it.row.unwrap_or(0)), f),
                s,
                e,
            )
        }
        None => (alloc::format!("/marks/{}", mi), sm.start, sm.end),
    }
}

/// The size scale of a chart's sized dots (specs/chart.md#bubbles). Its top is
/// `size.max`, which every size must not exceed, or the largest drawn size; its legend
/// shows the top, a middle and the smallest drawn size. The ends are found by exact
/// decimal comparison of the values as written, the first in mark and row order among
/// equal values. The root attribute and the legend's values are charged to `budget`.
fn size_scale(
    cx: &mut Ctx,
    spec: &Spec,
    marks: &[MarkData],
    budget: &mut TextBudget,
) -> Option<SizeData> {
    use core::cmp::Ordering;
    if !spec.marks.iter().any(|m| m.size.is_some()) {
        return None;
    }
    let authored = spec.size.as_ref();
    let max_lit = authored.and_then(|s| s.max.as_ref());
    let authored_max =
        max_lit.and_then(|l| size_value(cx, &l.text, l.is_number, (l.start, l.end), "/size/max"));
    let ceiling = authored_max
        .as_ref()
        .and_then(|v| Dec::parse(&v.raw))
        .map(|w| w.value);
    let mut top: Option<(Dec, &Val)> = None;
    let mut low: Option<(Dec, &Val)> = None;
    for (mi, m) in marks.iter().enumerate() {
        let constant = matches!(
            spec.marks.get(mi).and_then(|sm| sm.size.as_ref()),
            Some(Channel::Const(_))
        );
        let mut reported = false;
        for it in &m.items {
            let Some(v) = &it.size else { continue };
            let Some(d) = Dec::parse(&v.raw).map(|w| w.value) else {
                continue;
            };
            if let (Some(c), Some(l)) = (&ceiling, max_lit) {
                // A constant is one value, reported once.
                if d.compare(c) == Ordering::Greater && !(constant && reported) {
                    reported = true;
                    let (path, s, e) = size_at(spec, mi, it);
                    cx.error(
                        E_VALUE,
                        s,
                        e,
                        alloc::format!(
                            "`{}`: {} lies above `/size/max`, {}",
                            path,
                            crate::diag::excerpt(&v.raw),
                            crate::diag::excerpt(&l.text)
                        ),
                    );
                }
            }
            if top
                .as_ref()
                .is_none_or(|(t, _)| d.compare(t) == Ordering::Greater)
            {
                top = Some((d.clone(), v));
            }
            if low
                .as_ref()
                .is_none_or(|(l, _)| d.compare(l) == Ordering::Less)
            {
                low = Some((d, v));
            }
        }
    }
    let label = authored.and_then(|s| s.label.clone());
    let (max, max_dec) = match (authored_max, ceiling) {
        (Some(v), Some(d)) => (v, d),
        _ => {
            let (d, v) = top?;
            (v.clone(), d)
        }
    };
    let mut legend = alloc::vec![max.clone()];
    let smallest = low
        .filter(|(d, _)| d.compare(&max_dec) == Ordering::Less)
        .map(|(_, v)| v);
    if let Some(lv) = smallest {
        // The middle circle: the drawn size whose radius is nearest the mean of the two
        // end radii, within a quarter of their difference of it, the first on a tie.
        let unit = |v: &Val| crate::math::sqrt(v.pos.num() / max.pos.num());
        let (hi, lo) = (1.0, unit(lv));
        let target = (hi + lo) / 2.0;
        let window = (hi - lo) / 4.0;
        let mut middle: Option<(f64, &Val)> = None;
        for v in marks
            .iter()
            .flat_map(|m| m.items.iter())
            .filter_map(|it| it.size.as_ref())
        {
            let n = v.pos.num();
            if n <= lv.pos.num() || n >= max.pos.num() {
                continue;
            }
            let off = crate::math::abs(unit(v) - target);
            if off <= window && middle.is_none_or(|(o, _)| off < o) {
                middle = Some((off, v));
            }
        }
        legend.extend(middle.map(|(_, v)| v.clone()));
        legend.push(lv.clone());
    }
    // The root writes the top once; each legend value is written in its attribute and its
    // text.
    let cost = legend
        .iter()
        .fold(max.raw.len() as u64, |c, v| c + 2 * v.raw.len() as u64);
    if budget.exceeded || cost > budget.left {
        budget.exceeded = true;
    } else {
        budget.left -= cost;
    }
    Some(SizeData { max, legend, label })
}

/// Stacks a stacked mark's items (specs/chart.md#stacking): per category of a bar, or
/// per x of an area, segments in series order, values at or above zero up from zero and
/// negative values down from it. Each extent comes from the exact sum of the written
/// values before it; every item keeps its own value. A normalised stack places each
/// extent at its exact share of the stack's total instead
/// (specs/chart.md#normalised-stacks). `bound` names the domain in diagnostics. In a
/// faceted chart each panel stacks its own rows (specs/chart.md#facets).
fn stack(
    cx: &mut Ctx,
    spec: &Spec,
    mi: usize,
    m: &mut MarkData,
    (series, panels): (&[Rc<str>], Option<&Panels>),
    (dom, bound): (Option<(f64, f64)>, &str),
    budget: &mut TextBudget,
) {
    use super::decimal::Dec;
    let errors_before = cx.errors;
    let horizontal = m.horizontal;
    let area = m.kind == MarkType::Area;
    let normalize = m.normalize;
    let with_total = spec.marks.get(mi).is_some_and(|s| s.total);
    let mark_span = spec.marks.get(mi).map_or((0, 0), |s| (s.start, s.end));
    let row_span = |row: Option<usize>| {
        row.and_then(|r| spec.data.get(r))
            .map_or(mark_span, |r| (r.start, r.end))
    };
    let key_of = |it: &Item| {
        if horizontal {
            it.y.clone()
        } else {
            it.x.clone()
        }
    };
    let value_of = |it: &Item| {
        if horizontal {
            it.x.clone()
        } else {
            it.y.clone()
        }
    };
    let name = |k: Option<usize>| {
        k.and_then(|k| series.get(k))
            .map_or_else(String::new, |s| String::from(s.as_ref()))
    };
    let keys: Vec<Option<Val>> = m.items.iter().map(key_of).collect();
    let key_num = |i: usize| keys[i].as_ref().map(|v| v.pos.num());
    // The panel each item stacks in; every item of a chart without facets shares one.
    let panel: Vec<Option<usize>> = m
        .items
        .iter()
        .map(|it| panels.and_then(|p| p.of(it.row)))
        .collect();
    let mut order: Vec<usize> = (0..m.items.len()).filter(|&i| keys[i].is_some()).collect();
    order.sort_by(|&a, &b| {
        let ka = key_num(a).unwrap_or(0.0);
        let kb = key_num(b).unwrap_or(0.0);
        let key_order = if ka == kb {
            core::cmp::Ordering::Equal
        } else {
            ka.total_cmp(&kb)
        };
        panel[a]
            .cmp(&panel[b])
            .then(key_order)
            .then(m.items[a].series.cmp(&m.items[b].series))
            .then(a.cmp(&b))
    });
    let mut groups: Vec<core::ops::Range<usize>> = Vec::new();
    let mut first = 0;
    for i in 1..=order.len() {
        if i == order.len()
            || key_num(order[i]) != key_num(order[first])
            || panel[order[i]] != panel[order[first]]
        {
            groups.push(first..i);
            first = i;
        }
    }
    // Where a stack sits, quoted: its key, and in a faceted chart its panel.
    let key_text = |i: usize| {
        let key = keys[i]
            .as_ref()
            .map_or_else(String::new, |v| crate::diag::excerpt(&v.raw));
        match panel[i].and_then(|p| panels.and_then(|ps| ps.values.get(p))) {
            Some(v) => alloc::format!("\"{}\" in panel \"{}\"", key, crate::diag::excerpt(v)),
            None => alloc::format!("\"{}\"", key),
        }
    };
    // The series a stacked area must draw at each x of a panel: every series it draws in
    // that panel.
    let mut drawn: Vec<(Option<usize>, Vec<usize>)> = Vec::new();
    if area {
        for (i, it) in m.items.iter().enumerate() {
            let Some(k) = it.series else { continue };
            match drawn.iter_mut().find(|(p, _)| *p == panel[i]) {
                Some((_, ks)) if !ks.contains(&k) => ks.push(k),
                Some(_) => {}
                None => drawn.push((panel[i], alloc::vec![k])),
            }
        }
        for (_, ks) in &mut drawn {
            ks.sort_unstable();
        }
    }

    // One value per series in each stack; an area also needs every series at every x.
    let mut gaps: Vec<(usize, usize, usize)> = Vec::new();
    for g in &groups {
        let idx = &order[g.clone()];
        for w in idx.windows(2) {
            if m.items[w[0]].series == m.items[w[1]].series {
                let it = &m.items[w[1]];
                let (s, e) = row_span(it.row);
                cx.error(
                    E_VALUE,
                    s,
                    e,
                    alloc::format!(
                        "`/data/{}`: series \"{}\" already has a value at {} in the stacked mark `/marks/{}`",
                        it.row.unwrap_or(0),
                        crate::diag::excerpt(&name(it.series)),
                        key_text(w[1]),
                        mi
                    ),
                );
            }
        }
        if area {
            let here = drawn
                .iter()
                .find(|(p, _)| *p == panel[idx[0]])
                .map_or(&[][..], |(_, ks)| ks.as_slice());
            for &k in here {
                if !idx.iter().any(|&i| m.items[i].series == Some(k)) {
                    match gaps.iter_mut().find(|g| g.0 == k) {
                        Some(gap) => gap.2 += 1,
                        None => gaps.push((k, idx[0], 1)),
                    }
                }
            }
        }
    }
    for (k, at, count) in gaps {
        let more = if count > 1 {
            alloc::format!(" and {} more", count - 1)
        } else {
            String::new()
        };
        cx.error(
            E_VALUE,
            mark_span.0,
            mark_span.1,
            alloc::format!(
                "`/marks/{}`: a stacked area needs a value for every series at every x; series \"{}\" has none at {}{} (write 0 for none)",
                mi,
                crate::diag::excerpt(&name(Some(k))),
                key_text(at),
                more
            ),
        );
    }
    if cx.errors != errors_before {
        return;
    }

    // Totals print with the most fractional digits any of the mark's values has, so a
    // column of totals shares one precision.
    let mut written = Vec::with_capacity(m.items.len());
    let mut places = 0u32;
    let mut constant_reported = false;
    for it in &m.items {
        let w = value_of(it).and_then(|v| {
            let w = Dec::parse(&v.raw);
            if w.is_none() {
                let (s, e) = row_span(it.row);
                cx.error(
                    E_VALUE,
                    s,
                    e,
                    alloc::format!(
                        "`/marks/{}`: \"{}\" is not a decimal value and cannot stack",
                        mi,
                        crate::diag::excerpt(&v.raw)
                    ),
                );
            }
            w
        });
        if let Some(w) = &w {
            places = places.max(w.places);
            // A share is defined only for a part at or above zero.
            if normalize && w.value.is_negative() {
                let (path, s, e, constant) = value_at(spec, mi, horizontal, it.row);
                if !(constant && constant_reported) {
                    constant_reported |= constant;
                    cx.error(
                        E_VALUE,
                        s,
                        e,
                        alloc::format!(
                            "`{}`: a normalised stack needs values at or above zero, found \"{}\"",
                            path,
                            value_of(it).map_or_else(String::new, |v| crate::diag::excerpt(&v.raw))
                        ),
                    );
                }
            }
        }
        written.push(w);
    }
    if normalize && cx.errors != errors_before {
        return;
    }
    for g in &groups {
        let idx = &order[g.clone()];
        let mut sums = [Dec::zero(), Dec::zero()];
        let mut parts: Vec<(usize, usize, Dec, Dec)> = Vec::with_capacity(idx.len());
        for &i in idx {
            let Some(w) = &written[i] else {
                continue;
            };
            let side = usize::from(w.value.is_negative());
            let start = sums[side].clone();
            sums[side] = sums[side].add(&w.value);
            parts.push((i, side, start, sums[side].clone()));
        }
        if normalize {
            // Every value is at or above zero, so the stack's total is its upper sum.
            let total = &sums[0];
            if total.is_zero() {
                if let Some(&(i, ..)) = parts.first() {
                    let (path, s, e, _) = value_at(spec, mi, horizontal, m.items[i].row);
                    cx.error(
                        E_VALUE,
                        s,
                        e,
                        alloc::format!(
                            "`{}`: the normalised stack at {} in `/marks/{}` sums to zero, so it has no shares; leave its rows out or give one a value above zero",
                            path,
                            key_text(i),
                            mi
                        ),
                    );
                }
                continue;
            }
            // Each segment starts where the one below it ends, so each end is counted once.
            let mut below = 0u32;
            for (i, _, start, end) in parts {
                let at = end.ratio(total, NORMALISED_UNITS);
                m.items[i].segment = Some(Segment {
                    start: f64::from(below) / UNITS_PER_PERCENT,
                    end: f64::from(at) / UNITS_PER_PERCENT,
                    inner: !start.is_zero(),
                    outer: end != *total,
                });
                below = at;
                m.items[i].share = written[i]
                    .as_ref()
                    .map(|w| Rc::from(w.value.share(total).as_str()));
            }
        } else {
            let mut reported = [false; 2];
            for (i, side, start, end) in parts {
                let segment = Segment {
                    start: start.to_f64(),
                    end: end.to_f64(),
                    inner: !start.is_zero(),
                    outer: end != sums[side],
                };
                let (s, e) = row_span(m.items[i].row);
                if !segment.end.is_finite() {
                    if !reported[side] {
                        reported[side] = true;
                        cx.error(
                            E_VALUE,
                            s,
                            e,
                            alloc::format!(
                                "`/marks/{}`: the stack at {} sums past the binary64 range",
                                mi,
                                key_text(i)
                            ),
                        );
                    }
                    continue;
                }
                if let Some((d0, d1)) = dom {
                    if (segment.end < d0 || segment.end > d1) && !reported[side] {
                        reported[side] = true;
                        cx.error(
                            E_VALUE,
                            s,
                            e,
                            alloc::format!(
                                "`/marks/{}`: the stack at {} reaches {} with series \"{}\", outside {}",
                                mi,
                                key_text(i),
                                sum_text(&end, places),
                                crate::diag::excerpt(&name(m.items[i].series)),
                                bound
                            ),
                        );
                    }
                }
                m.items[i].segment = Some(segment);
            }
        }
        let category = idx
            .first()
            .and_then(|&i| match keys[i].as_ref().map(|v| v.pos) {
                Some(Pos::Cat(c)) => Some(c),
                _ => None,
            });
        if let (true, false, Some(category)) = (with_total, area, category) {
            let [up, down] = &sums;
            let net = up.add(down);
            let negative = net.is_negative();
            let len = net.plain_len(places);
            if budget.exceeded || len > budget.left {
                budget.exceeded = true;
                return;
            }
            budget.left -= len;
            // A normalised stack ends at 100%, where its total sits.
            let end = match (normalize, negative) {
                (true, _) => 100.0,
                (false, true) => down.to_f64(),
                (false, false) => up.to_f64(),
            };
            m.totals.push(StackTotal {
                category,
                panel: idx.first().and_then(|&i| panel[i]),
                text: net.to_plain(places),
                end,
                negative,
            });
        }
    }
}

/// The JSON path and span of a stacked item's value: its cell, or the literal of a
/// constant, which every item of the mark shares (the last member is `true` then).
fn value_at(
    spec: &Spec,
    mi: usize,
    horizontal: bool,
    row: Option<usize>,
) -> (String, usize, usize, bool) {
    let Some(mark) = spec.marks.get(mi) else {
        return (alloc::format!("/marks/{}", mi), 0, 0, false);
    };
    let (name, channel) = if horizontal {
        ("x", &mark.x)
    } else {
        ("y", &mark.y)
    };
    match (channel, row.and_then(|r| spec.data.get(r).map(|d| (r, d)))) {
        (Some(Channel::Field(f)), Some((r, d))) => {
            let (s, e) = d.get(f).map_or((d.start, d.end), |(_, s, e)| (s, e));
            (
                super::spec::child(&alloc::format!("/data/{}", r), f),
                s,
                e,
                false,
            )
        }
        (Some(Channel::Const(l)), _) => (
            alloc::format!("/marks/{}/{}/value", mi, name),
            l.start,
            l.end,
            true,
        ),
        _ => (alloc::format!("/marks/{}", mi), mark.start, mark.end, false),
    }
}

/// The first normalised mark whose value axis is `x` (index 0) and `y` (index 1).
fn percent_axes(spec: &Spec) -> [Option<usize>; 2] {
    let mut out = [None, None];
    for (i, m) in spec.marks.iter().enumerate().filter(|(_, m)| m.normalize) {
        let on_x = m.kind == MarkType::Bar && spec.y.scale == ScaleType::Band;
        out[usize::from(!on_x)].get_or_insert(i);
    }
    out
}

/// The domain of an axis: on the value axis of normalised mark `mark`, 0 to 100, where
/// an authored `domain` must be exactly `[0, 100]`; else `authored`.
fn percent_domain(
    cx: &mut Ctx,
    axis: &Axis,
    name: &str,
    mark: Option<usize>,
    authored: Option<(f64, f64)>,
) -> Option<(f64, f64)> {
    use super::decimal::Dec;
    let Some(mi) = mark else {
        return authored;
    };
    // An authored domain that failed to read has its own error already.
    if let (Some(d), Some(_)) = (&axis.domain, authored) {
        for (k, (lit, end)) in d.iter().zip(["0", "100"]).enumerate() {
            let exact = Dec::parse(&lit.text)
                .zip(Dec::parse(end))
                .is_some_and(|(a, b)| a.value.compare(&b.value) == core::cmp::Ordering::Equal);
            if !exact {
                cx.error(
                    E_VALUE,
                    lit.start,
                    lit.end,
                    alloc::format!(
                        "`/{}/domain/{}`: the normalised stack `/marks/{}` draws on a 0–100 percent axis, so this end must be {}; found \"{}\"",
                        name,
                        k,
                        mi,
                        end,
                        crate::diag::excerpt(&lit.text)
                    ),
                );
            }
        }
    }
    Some((0.0, 100.0))
}

/// Checks one candle's order (specs/chart.md#candlesticks): its high at or above its open
/// and close, its low at or below them, each compared exactly as written. `None` after an
/// error naming the value out of order.
fn ohlc(
    cx: &mut Ctx,
    m: &Mark,
    mi: usize,
    r: Option<(usize, &Row)>,
    [open, high, low, close]: [Val; 4],
) -> Option<Box<Ohlc>> {
    use super::decimal::Dec;
    use core::cmp::Ordering;
    let exact = |v: &Val| Dec::parse(&v.raw).map(|w| w.value);
    let [o, h, l, c] = [&open, &high, &low, &close].map(exact);
    let order = |a: &Option<Dec>, b: &Option<Dec>, va: &Val, vb: &Val| match (a, b) {
        (Some(a), Some(b)) => a.compare(b),
        _ => va
            .pos
            .num()
            .partial_cmp(&vb.pos.num())
            .unwrap_or(Ordering::Equal),
    };
    let rising = order(&c, &o, &close, &open) != Ordering::Less;
    let (upper, lower) = if rising {
        ((Ch::Close, &c, &close), (Ch::Open, &o, &open))
    } else {
        ((Ch::Open, &o, &open), (Ch::Close, &c, &close))
    };
    let mut ok = true;
    for (ch, d, v, bound, wrong, side) in [
        (Ch::High, &h, &high, upper, Ordering::Less, "below"),
        (Ch::Low, &l, &low, lower, Ordering::Greater, "above"),
    ] {
        if order(d, bound.1, v, bound.2) != wrong {
            continue;
        }
        ok = false;
        // The JSON path and span of the value out of order.
        let (path, s, e) = match (channel(m, ch), r) {
            (Some(Channel::Field(f)), Some((ri, row))) => {
                let (s, e) = row.get(f).map_or((row.start, row.end), |(_, s, e)| (s, e));
                (super::spec::child(&alloc::format!("/data/{}", ri), f), s, e)
            }
            (Some(Channel::Const(lit)), _) => (
                alloc::format!("/marks/{}/{}/value", mi, ch.name()),
                lit.start,
                lit.end,
            ),
            _ => (alloc::format!("/marks/{}", mi), m.start, m.end),
        };
        cx.error(
            E_VALUE,
            s,
            e,
            alloc::format!(
                "`{}`: {} {} is {} {} {}; a candle's high must be at or above its open and close, and its low at or below them",
                path,
                ch.name(),
                crate::diag::excerpt(&v.raw),
                side,
                bound.0.name(),
                crate::diag::excerpt(&bound.2.raw)
            ),
        );
    }
    ok.then(|| {
        Box::new(Ohlc {
            open,
            high,
            low,
            close,
            rising,
        })
    })
}

/// A sum for a diagnostic: exact when short, else its binary64 value.
pub(super) fn sum_text(sum: &super::decimal::Dec, places: u32) -> String {
    if sum.plain_len(places) <= 40 {
        sum.to_plain(places)
    } else {
        alloc::format!("{:e}", sum.to_f64())
    }
}

/// The authored `[min, max]` of a linear or time axis.
fn domain(cx: &mut Ctx, axis: &Axis, path: &str) -> Option<(f64, f64)> {
    if axis.scale == ScaleType::Band {
        return None;
    }
    let d = axis.domain.as_ref()?;
    let lo = lit_value(cx, axis, d.first()?, &alloc::format!("{}/0", path))?;
    let hi = lit_value(cx, axis, d.get(1)?, &alloc::format!("{}/1", path))?;
    if lo.pos.num() >= hi.pos.num() {
        cx.error(
            E_VALUE,
            axis.start,
            axis.end,
            alloc::format!("`{}`: the minimum must be below the maximum", path),
        );
        return None;
    }
    // Positions on a log axis are binary64 decades; ends that round to one position leave
    // the axis no length.
    let at = |v: &Val| super::scale::log_coord(&v.raw);
    if axis.scale == ScaleType::Log && !matches!((at(&lo), at(&hi)), (Some(a), Some(b)) if a < b) {
        cx.error(
            E_VALUE,
            axis.start,
            axis.end,
            alloc::format!(
                "`{}`: the ends are too close for a log axis: their log10 rounds to one binary64 value",
                path
            ),
        );
        return None;
    }
    Some((lo.pos.num(), hi.pos.num()))
}

/// `log10` of a written value in units of 2^-64 decade (specs/chart.md#log-axes).
fn log_q64(text: &str) -> Option<i128> {
    super::decimal::Dec::parse(text)?.value.log10_q64()
}

/// The authored domain of a log axis as positions, to compare values with exactly.
fn log_ends(axis: &Axis) -> Option<(i128, i128)> {
    if axis.scale != ScaleType::Log {
        return None;
    }
    let d = axis.domain.as_ref()?;
    Some((log_q64(&d.first()?.text)?, log_q64(&d.get(1)?.text)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimal_strings_are_strict() {
        assert_eq!(decimal("-3.15"), Some(-3.15));
        assert_eq!(decimal("6538.76"), Some(6538.76));
        for bad in ["", "-", "1.", ".5", "1e3", "6,538.76", "+1", " 1", "1 "] {
            assert_eq!(decimal(bad), None, "{bad}");
        }
    }

    #[test]
    fn iso_times_are_utc() {
        assert_eq!(iso_time("1970-01-02"), Some(86_400_000));
        assert_eq!(iso_time("1970-02"), Some(31 * 86_400_000));
        assert_eq!(iso_time("1970"), Some(0));
        assert_eq!(iso_time("1970-01-01T01:00Z"), Some(3_600_000));
        assert_eq!(iso_time("1970-01-01T00:00:01Z"), Some(1_000));
        for bad in [
            "2026-02-30",
            "2026-13-01",
            "2026-11-20T10:00",
            "2026-11-20 10:00Z",
            "26-11-20",
            "2026/11/20",
        ] {
            assert_eq!(iso_time(bad), None, "{bad}");
        }
    }
}
