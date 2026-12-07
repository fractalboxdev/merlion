//! Waterfall bars: a running sum drawn one bar per row (specs/chart.md#waterfalls).
//!
//! A `relative` bar starts where the previous bar ended and runs by its change. A `total`
//! bar runs from zero to the running sum. An `absolute` bar runs from zero to its value and
//! sets the running sum to it. Sums are exact decimal sums of the values as written
//! ([`super::decimal`]), and a position is the correctly rounded binary64 value of a sum,
//! so the connector between two bars meets both at one coordinate.

use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

use super::decimal::Dec;
use super::resolve::{
    cell_text, read_value, sum_text, Ctx, Item, MarkData, Pos, StackTotal, TextBudget, Val, E_VALUE,
};
use super::spec::{child, Axis, Cell, Channel, Mark, Spec};

/// The role of one row in a waterfall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measure {
    /// A change from the running sum.
    Relative,
    /// A bar from zero to the running sum.
    Total,
    /// A bar from zero to its value, which becomes the running sum.
    Absolute,
}

impl Measure {
    pub fn as_str(self) -> &'static str {
        match self {
            Measure::Relative => "relative",
            Measure::Total => "total",
            Measure::Absolute => "absolute",
        }
    }
}

/// The longest measure word, which counts twice toward the drawn text limit for each bar.
pub const MEASURE_BYTES: usize = 8;

/// One bar of a waterfall.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub measure: Measure,
    /// The running sum before a relative bar, or zero for a total or absolute bar, as the
    /// correctly rounded binary64 value of the exact sum.
    pub start: f64,
    /// The running sum after the bar.
    pub end: f64,
    /// The exact running sum after the bar, in plain decimal notation.
    pub sum: Rc<str>,
    /// The bar runs up from its start, or right on a band `y` axis: a change, or a total or
    /// absolute value, at or above zero.
    pub up: bool,
    /// A connector joins the previous bar's end to this bar's start. Every bar but the
    /// first and an absolute bar starts where the previous bar ended.
    pub joined: bool,
}

/// The kinds of bar a reader tells apart by colour and fill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepKind {
    /// A relative change at or above zero.
    Increase,
    /// A relative change below zero.
    Decrease,
    /// A total or absolute bar, drawn from zero.
    Total,
}

impl Step {
    pub fn kind(&self) -> StepKind {
        match (self.measure, self.up) {
            (Measure::Relative, true) => StepKind::Increase,
            (Measure::Relative, false) => StepKind::Decrease,
            _ => StepKind::Total,
        }
    }
}

/// The category and value channels of a waterfall: `x` and `y`, or `y` and `x` on a band
/// `y` axis.
fn fields(m: &Mark, horizontal: bool) -> Option<(&str, &str)> {
    let (Some(Channel::Field(x)), Some(Channel::Field(y))) = (&m.x, &m.y) else {
        return None;
    };
    Some(if horizontal { (y, x) } else { (x, y) })
}

/// Reads every row as one bar: its category, its value, its measure and its label. A row
/// with no category or value fails, since skipping a bar would move every bar after it,
/// except that a total bar without a value takes the running sum. A missing or `null`
/// measure is `relative`; a missing or `null` label draws no label.
pub(super) fn items(cx: &mut Ctx, spec: &Spec, mi: usize, m: &Mark, horizontal: bool) -> Vec<Item> {
    let Some((cat_field, value_field)) = fields(m, horizontal) else {
        return Vec::new();
    };
    let (cat_axis, value_axis) = if horizontal {
        (&spec.y, &spec.x)
    } else {
        (&spec.x, &spec.y)
    };
    let mut items = Vec::with_capacity(spec.data.len());
    for (ri, row) in spec.data.iter().enumerate() {
        let path = |f: &str| child(&alloc::format!("/data/{}", ri), f);
        let measure = match m
            .measure
            .as_deref()
            .and_then(|f| row.get(f).map(|c| (f, c)))
        {
            None | Some((_, (Cell::Null, ..))) => Some(Measure::Relative),
            Some((_, (Cell::Str(t), ..))) if t == "relative" => Some(Measure::Relative),
            Some((_, (Cell::Str(t), ..))) if t == "total" => Some(Measure::Total),
            Some((_, (Cell::Str(t), ..))) if t == "absolute" => Some(Measure::Absolute),
            Some((f, (cell, s, e))) => {
                let text = cell_text(cell).map_or("", |(t, _)| t);
                cx.error(
                    E_VALUE,
                    s,
                    e,
                    alloc::format!(
                        "`{}`: expected \"relative\", \"total\" or \"absolute\", found \"{}\"",
                        path(f),
                        crate::diag::excerpt(text)
                    ),
                );
                None
            }
        };
        let mut ok = measure.is_some();
        // A bar's category and value: each required, except a total bar's value.
        let mut read = |cx: &mut Ctx, axis: &Axis, field: &str, required: bool| -> Option<Val> {
            let Some((cell, s, e)) = row.get(field) else {
                if required {
                    ok = false;
                    cx.error(
                        E_VALUE,
                        row.start,
                        row.end,
                        alloc::format!(
                            "`/data/{}`: every row of the waterfall `/marks/{}` is a bar, and this row has no `{}`",
                            ri,
                            mi,
                            crate::diag::excerpt(field)
                        ),
                    );
                }
                return None;
            };
            let Some((text, number)) = cell_text(cell) else {
                if required {
                    ok = false;
                    cx.error(
                        E_VALUE,
                        s,
                        e,
                        alloc::format!(
                            "`{}`: every row of the waterfall `/marks/{}` is a bar, and this one is null; write 0 for no change",
                            path(field),
                            mi
                        ),
                    );
                }
                return None;
            };
            let v = read_value(cx, axis, text, number, (s, e), &path(field));
            ok &= v.is_some();
            v
        };
        let category = read(cx, cat_axis, cat_field, true);
        let value = read(cx, value_axis, value_field, measure != Some(Measure::Total));
        let (Some(measure), true) = (measure, ok) else {
            continue;
        };
        let label = m
            .label
            .as_ref()
            .and_then(|f| row.get(f))
            .and_then(|(c, ..)| cell_text(c))
            .map(|(t, _)| String::from(t));
        let (x, y) = if horizontal {
            (value, category)
        } else {
            (category, value)
        };
        items.push(Item {
            row: Some(ri),
            x,
            y,
            x2: None,
            y2: None,
            series: None,
            size: None,
            label,
            segment: None,
            share: None,
            ohlc: None,
            step: Some(Box::new(Step {
                measure,
                start: 0.0,
                end: 0.0,
                sum: Rc::from(""),
                up: true,
                joined: false,
            })),
        });
    }
    items
}

/// Runs a waterfall's sums once its categories are indexed: the order of its bars, each
/// bar's extent, running sum and direction, a total's written value, the binary64 range
/// and an authored domain `dom` on the value axis. With `total`, each total and absolute
/// bar writes its sum in place of its label. Each sum is charged to `budget` before its
/// text is built.
pub(super) fn run(
    cx: &mut Ctx,
    spec: &Spec,
    mi: usize,
    m: &mut MarkData,
    dom: Option<(f64, f64)>,
    budget: &mut TextBudget,
) {
    let errors_before = cx.errors;
    let horizontal = m.horizontal;
    let Some(sm) = spec.marks.get(mi) else {
        return;
    };
    let Some((cat_field, value_field)) = fields(sm, horizontal) else {
        return;
    };
    let with_total = sm.total;
    let mark_span = (sm.start, sm.end);
    let (cat_axis, value_axis) = if horizontal { ("y", "x") } else { ("x", "y") };
    let cell_span = |row: Option<usize>, field: &str| {
        row.and_then(|r| spec.data.get(r)).map_or(mark_span, |r| {
            r.get(field).map_or((r.start, r.end), |(_, s, e)| (s, e))
        })
    };
    let cat_of = |it: &Item| {
        if horizontal {
            it.y.clone()
        } else {
            it.x.clone()
        }
    };

    // Bars draw in row order along the band axis, one per category. Each repeated or
    // out-of-order category fails against the previous row; the running sums follow row
    // order alone, so the value checks below still run and report their own errors.
    let mut seen: Vec<usize> = Vec::with_capacity(m.items.len());
    let mut last: Option<Val> = None;
    for it in &m.items {
        let Some(v) = cat_of(it) else { continue };
        let Pos::Cat(c) = v.pos else { continue };
        let row = it.row.unwrap_or(0);
        let message = if seen.contains(&c) {
            Some(alloc::format!(
                "`{}`: \"{}\" already has a bar in the waterfall `/marks/{}`, which draws one bar per category",
                child(&alloc::format!("/data/{}", row), cat_field),
                crate::diag::excerpt(&v.raw),
                mi
            ))
        } else {
            last.as_ref()
                .filter(|p| matches!(p.pos, Pos::Cat(pc) if pc > c))
                .map(|p| {
                    alloc::format!(
                        "`{}`: \"{}\" comes before \"{}\" on the `{}` axis, but the waterfall `/marks/{}` draws its rows in order",
                        child(&alloc::format!("/data/{}", row), cat_field),
                        crate::diag::excerpt(&v.raw),
                        crate::diag::excerpt(&p.raw),
                        cat_axis,
                        mi
                    )
                })
        };
        if let Some(message) = message {
            let (s, e) = cell_span(it.row, cat_field);
            cx.error(E_VALUE, s, e, message);
        }
        if !seen.contains(&c) {
            seen.push(c);
        }
        last = Some(v);
    }

    // Sums print with the most fractional digits any of the mark's values has, so every
    // sum of one waterfall shares one precision. A value that does not parse leaves no sum
    // to check.
    let parse_before = cx.errors;
    let mut places = 0u32;
    let mut values: Vec<Option<Dec>> = Vec::with_capacity(m.items.len());
    for it in &m.items {
        let v = if horizontal { &it.x } else { &it.y };
        let w = v.as_ref().and_then(|v| {
            let w = Dec::parse(&v.raw);
            if w.is_none() {
                let (s, e) = cell_span(it.row, value_field);
                cx.error(
                    E_VALUE,
                    s,
                    e,
                    alloc::format!(
                        "`/marks/{}`: \"{}\" is not a decimal value and cannot be summed",
                        mi,
                        crate::diag::excerpt(&v.raw)
                    ),
                );
            }
            w
        });
        if let Some(w) = &w {
            places = places.max(w.places);
        }
        values.push(w.map(|w| w.value));
    }
    if cx.errors != parse_before {
        return;
    }

    let mut sum = Dec::zero();
    let mut reported = false;
    for (i, value) in values.iter().enumerate() {
        let it = &m.items[i];
        let Some(step) = it.step.as_deref() else {
            continue;
        };
        let measure = step.measure;
        let category = cat_of(it);
        let cat_text = category
            .as_ref()
            .map_or_else(String::new, |v| crate::diag::excerpt(&v.raw));
        let start = match (measure, value) {
            (Measure::Relative, Some(v)) => {
                let start = sum.clone();
                sum = sum.add(v);
                start
            }
            (Measure::Absolute, Some(v)) => {
                sum = v.clone();
                Dec::zero()
            }
            (Measure::Total, written) => {
                if written.as_ref().is_some_and(|v| v.compare(&sum).is_ne()) {
                    let (s, e) = cell_span(it.row, value_field);
                    let raw = if horizontal { &it.x } else { &it.y };
                    cx.error(
                        E_VALUE,
                        s,
                        e,
                        alloc::format!(
                            "`{}`: a total bar's value must equal the running sum {}, found \"{}\"; leave it out to draw the sum",
                            child(&alloc::format!("/data/{}", it.row.unwrap_or(0)), value_field),
                            sum_text(&sum, places),
                            raw.as_ref().map_or_else(String::new, |r| crate::diag::excerpt(&r.raw))
                        ),
                    );
                }
                Dec::zero()
            }
            (_, None) => continue,
        };
        let up = match measure {
            Measure::Relative => value.as_ref().is_none_or(|v| !v.is_negative()),
            _ => !sum.is_negative(),
        };
        let (s0, s1) = (start.to_f64(), sum.to_f64());
        let (rs, re) = it
            .row
            .and_then(|r| spec.data.get(r))
            .map_or(mark_span, |r| (r.start, r.end));
        if !s1.is_finite() {
            if !reported {
                reported = true;
                cx.error(
                    E_VALUE,
                    rs,
                    re,
                    alloc::format!(
                        "`/marks/{}`: the running sum at \"{}\" passes the binary64 range",
                        mi,
                        cat_text
                    ),
                );
            }
            continue;
        }
        if let Some((d0, d1)) = dom {
            if (s1 < d0 || s1 > d1) && !reported {
                reported = true;
                cx.error(
                    E_VALUE,
                    rs,
                    re,
                    alloc::format!(
                        "`/marks/{}`: the waterfall reaches {} at \"{}\", outside `/{}/domain`",
                        mi,
                        sum_text(&sum, places),
                        cat_text,
                        value_axis
                    ),
                );
            }
        }
        if cx.errors != errors_before {
            continue;
        }
        // A sum is written in its attribute, its tooltip and, on a total bar without a
        // value, its `data-merlion-*` value; `total` writes it once more.
        let written = with_total && measure != Measure::Relative;
        let len = sum.plain_len(places);
        let cost = len
            .saturating_mul(3)
            .saturating_add(if written { len } else { 0 });
        if budget.exceeded || cost > budget.left {
            budget.exceeded = true;
            return;
        }
        budget.left -= cost;
        let text: Rc<str> = Rc::from(sum.to_plain(places));
        let it = &mut m.items[i];
        if measure == Measure::Total {
            let slot = if horizontal { &mut it.x } else { &mut it.y };
            if slot.is_none() {
                *slot = Some(Val {
                    pos: Pos::Num(s1),
                    raw: text.clone(),
                });
            }
        }
        if written {
            it.label = None;
            if let Some(Val {
                pos: Pos::Cat(c), ..
            }) = category
            {
                m.totals.push(StackTotal {
                    category: c,
                    panel: None,
                    text: String::from(text.as_ref()),
                    end: s1,
                    negative: sum.is_negative(),
                });
            }
        }
        it.step = Some(Box::new(Step {
            measure,
            start: s0,
            end: s1,
            sum: text,
            up,
            joined: i > 0 && measure != Measure::Absolute,
        }));
    }
}
