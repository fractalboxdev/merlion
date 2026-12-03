//! Histograms: one value per row, binned on a linear `x` axis and counted
//! (specs/chart.md#histograms).
//!
//! Bin edges lie at `anchor + k × step` for every integer `k`, each an exact decimal. A
//! value belongs to the bin `[a, b)` with `a ≤ v < b`, and the last bin also holds its upper
//! edge. Membership compares the value with the edges as exact decimals
//! ([`super::decimal`]), so a value written exactly on an edge, at any length, counts in
//! the bin that starts there. A comparison reads digits only until the first that differs,
//! at most one digit past the shorter of the two, and a value takes at most
//! ⌈log2 (MAX_BINS + 1)⌉ = 8 comparisons.

use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

use super::decimal::Dec;
use super::resolve::{read_value, sum_text, Ctx, Item, MarkData, Pos, TextBudget, Val, E_VALUE};
use super::spec::{child, Channel, Lit, Spec};

/// The most bins one histogram draws.
pub const MAX_BINS: u64 = 200;
/// The most significant digits a step has, so its coefficient fits a u64.
pub const MAX_STEP_DIGITS: usize = 19;
/// The strides between labelled edges, in bins. Each divides [`STRIDE_PERIOD`].
pub const STRIDES: [u64; 9] = [1, 2, 5, 10, 20, 50, 100, 200, 500];
pub const STRIDE_PERIOD: u64 = 1_000;
/// An edge is written in the range attribute, the tooltip and the outline line of each of
/// its two bins, in `data-merlion-x2` and in a tick label; a count in its attribute, its
/// tooltip and its outline line. Each charge adds the brackets and words around the text.
const EDGE_REPEATS: u64 = 8;
const COUNT_REPEATS: u64 = 3;
const AROUND: u64 = 8;

/// A histogram's bins, once its values are counted.
#[derive(Clone, Debug, PartialEq)]
pub struct Bins {
    /// The edges `e0` to `eB` in plain decimal notation, with as many fractional digits as
    /// the step and the anchor have.
    pub edges: Vec<Rc<str>>,
    /// The correctly rounded binary64 value of each edge, strictly increasing.
    pub at: Vec<f64>,
    /// The number of values in each bin.
    pub counts: Vec<u32>,
    /// The step as printed.
    pub step: Rc<str>,
    /// `k` of the first edge, `anchor + k × step`, modulo [`STRIDE_PERIOD`]: an edge whose
    /// `k` is a multiple of a stride carries a tick label at that stride.
    pub phase: u64,
    /// The number of values binned.
    pub values: usize,
    /// The field the histogram reads.
    pub field: String,
}

impl Bins {
    /// The bin's range as printed: `[a, b)`, or `[a, b]` for the last bin.
    pub fn range(&self, k: usize) -> String {
        let last = k + 1 == self.counts.len();
        alloc::format!(
            "[{}, {}{}",
            self.edges[k],
            self.edges[k + 1],
            if last { ']' } else { ')' }
        )
    }
}

/// `ceil(log2 n) + 1` bins for `n` values (Sturges' rule), and 1 for none.
pub fn target_bins(n: usize) -> u32 {
    match n {
        0 | 1 => 1,
        n => 64 - (n as u64 - 1).leading_zeros() + 1,
    }
}

/// A linear value of `bin`, checked as a value of the `x` axis, with its written precision.
fn bin_value(cx: &mut Ctx, spec: &Spec, lit: &Lit, path: &str) -> Option<(Dec, u32)> {
    read_value(
        cx,
        &spec.x,
        &lit.text,
        lit.is_number,
        (lit.start, lit.end),
        path,
    )?;
    let w = Dec::parse(&lit.text)?;
    Some((w.value, w.places))
}

/// Bins a histogram's values once every mark is resolved. `others` are the values rules
/// and spans draw on the `x` axis, which the bins cover when the axis has no `domain`; the
/// two domains are the authored ones. Replaces the mark's items, one per row, with one per
/// bin. Each edge is charged to `budget` before its text is built.
pub(super) fn run(
    cx: &mut Ctx,
    spec: &Spec,
    mi: usize,
    m: &mut MarkData,
    others: &[Rc<str>],
    y_domain: Option<(f64, f64)>,
    budget: &mut TextBudget,
) {
    let errors_before = cx.errors;
    let Some(sm) = spec.marks.get(mi) else {
        return;
    };
    let Some(Channel::Field(field)) = &sm.x else {
        return;
    };
    let mark_span = (sm.start, sm.end);
    let cell = |row: Option<usize>| {
        let r = row.and_then(|r| spec.data.get(r).map(|d| (r, d)));
        match r {
            Some((r, d)) => (
                child(&alloc::format!("/data/{}", r), field),
                d.get(field).map_or((d.start, d.end), |(_, s, e)| (s, e)),
            ),
            None => (alloc::format!("/marks/{}", mi), mark_span),
        }
    };

    // Each row's value as an exact decimal and the precision it is written with.
    let mut values: Vec<(Option<usize>, Dec, u32)> = Vec::with_capacity(m.items.len());
    for it in &m.items {
        let Some(v) = &it.x else { continue };
        match Dec::parse(&v.raw) {
            Some(w) => values.push((it.row, w.value, w.places)),
            None => {
                let (path, (s, e)) = cell(it.row);
                cx.error(
                    E_VALUE,
                    s,
                    e,
                    alloc::format!(
                        "`{}`: \"{}\" is not a decimal value and cannot be binned",
                        path,
                        crate::diag::excerpt(&v.raw)
                    ),
                );
            }
        }
    }

    // `bin.step`: above zero, with at most 19 significant digits; `bin.anchor`: any value.
    let bin = sm.bin.as_ref();
    let step_path = alloc::format!("/marks/{}/bin/step", mi);
    let step = bin.and_then(|b| b.step.as_ref()).map(|lit| {
        let v = bin_value(cx, spec, lit, &step_path)?;
        let message = if v.0.is_negative() || v.0.is_zero() {
            alloc::format!(
                "`{}`: a bin's width must be greater than zero, found \"{}\"",
                step_path,
                crate::diag::excerpt(&lit.text)
            )
        } else if v.0.digit_count() > MAX_STEP_DIGITS {
            alloc::format!(
                "`{}`: a step has at most {} significant digits, found {}",
                step_path,
                MAX_STEP_DIGITS,
                v.0.digit_count()
            )
        } else {
            return Some(v);
        };
        cx.error(E_VALUE, lit.start, lit.end, message);
        None
    });
    let anchor = bin
        .and_then(|b| b.anchor.as_ref())
        .map(|lit| bin_value(cx, spec, lit, &alloc::format!("/marks/{}/bin/anchor", mi)));

    // An authored domain bounds every value, compared exactly as written.
    let authored = spec.x.domain.as_ref().and_then(|d| {
        let lo = Dec::parse(&d.first()?.text)?.value;
        let hi = Dec::parse(&d.get(1)?.text)?.value;
        Some((lo, hi))
    });
    if let Some((lo, hi)) = &authored {
        for (row, v, _) in &values {
            if v.compare(lo).is_lt() || v.compare(hi).is_gt() {
                let (path, (s, e)) = cell(*row);
                let raw = row
                    .and_then(|r| spec.data.get(r))
                    .and_then(|d| d.get(field))
                    .and_then(|(c, ..)| super::resolve::cell_text(c))
                    .map_or_else(String::new, |(t, _)| crate::diag::excerpt(t));
                cx.error(
                    E_VALUE,
                    s,
                    e,
                    alloc::format!("`{}`: {} lies outside `/x/domain`", path, raw),
                );
            }
        }
    }
    if cx.errors != errors_before {
        return;
    }
    let (Some(step), Some(anchor)) = (
        step.unwrap_or(Some((Dec::zero(), 0))),
        anchor.unwrap_or(Some((Dec::zero(), 0))),
    ) else {
        return;
    };
    let authored_step = !step.0.is_zero();

    // The bins cover the authored domain, else every value drawn on the axis.
    let extent = match authored {
        Some(ends) => Some(ends),
        None => {
            let mut drawn: Vec<Dec> = values.iter().map(|(_, v, _)| v.clone()).collect();
            if !drawn.is_empty() || !others.is_empty() {
                drawn.extend(others.iter().filter_map(|t| Dec::parse(t)).map(|w| w.value));
                if spec.x.zero == Some(true) {
                    drawn.push(Dec::zero());
                }
            }
            let lo = drawn.iter().min_by(|a, b| a.compare(b)).cloned();
            let hi = drawn.iter().max_by(|a, b| a.compare(b)).cloned();
            lo.zip(hi)
        }
    };
    let Some((lo, hi)) = extent else {
        // Nothing to bin: the mark draws no bar.
        m.items.clear();
        return;
    };

    // The default step: one unit of the last written digit when every value is equal,
    // else the nice step for Sturges' count of bins over the extent.
    let (step, step_places) = if authored_step {
        step
    } else if lo.compare(&hi).is_eq() {
        let places = values.iter().map(|v| v.2).max().unwrap_or(0);
        (one().scaled(-i64::from(places)), places)
    } else {
        let target = f64::from(target_bins(values.len()));
        let s = super::scale::domain_step(lo.to_f64(), hi.to_f64(), target);
        let text = alloc::format!("{}e{}", s.mantissa, s.exponent);
        let value = Dec::parse(&text).map_or_else(one, |w| w.value);
        (value, u32::try_from(-s.exponent).unwrap_or(0))
    };
    let Some((c, s)) = step.small_parts() else {
        return;
    };
    let (anchor, anchor_places) = anchor;
    let places = step_places.max(anchor_places);

    // The first edge at or below the extent's low end, the last at or above its high end.
    let q0 = lo.sub(&anchor).div_floor(c, s);
    let mut q1 = hi.sub(&anchor).div_ceil(c, s);
    if q1.compare(&q0).is_le() {
        q1 = q0.add(&one());
    }
    let span = q1.sub(&q0);
    let bins = match span.to_u64() {
        Some(b) if b <= MAX_BINS => b as usize,
        _ => {
            let (path, (s0, e0)) = match bin.and_then(|b| b.step.as_ref()) {
                Some(lit) => (step_path.clone(), (lit.start, lit.end)),
                None => (alloc::format!("/marks/{}", mi), mark_span),
            };
            cx.error(
                E_VALUE,
                s0,
                e0,
                alloc::format!(
                    "`{}`: {} bins of {} cover {} to {}, more than {}; widen the step",
                    path,
                    sum_text(&span, 0),
                    step.to_plain(step_places),
                    sum_text(&lo, lo.places()),
                    sum_text(&hi, hi.places()),
                    MAX_BINS
                ),
            );
            return;
        }
    };

    // Each edge one step past the last; each charged before its text is built.
    let mut edges: Vec<Dec> = Vec::with_capacity(bins + 1);
    let mut texts: Vec<Rc<str>> = Vec::with_capacity(bins + 1);
    let mut at: Vec<f64> = Vec::with_capacity(bins + 1);
    let mut edge = anchor.add(&q0.mul_small(c).scaled(s));
    for k in 0..=bins {
        if k > 0 {
            edge = edge.add(&step);
        }
        let cost = edge
            .plain_len(places)
            .saturating_add(AROUND)
            .saturating_mul(EDGE_REPEATS);
        if budget.exceeded || cost > budget.left {
            budget.exceeded = true;
            return;
        }
        budget.left -= cost;
        let f = edge.to_f64();
        if !f.is_finite() {
            cx.error(
                E_VALUE,
                mark_span.0,
                mark_span.1,
                alloc::format!(
                    "`/marks/{}`: the bin edge {} lies past the binary64 range",
                    mi,
                    sum_text(&edge, places)
                ),
            );
            return;
        }
        if at.last().is_some_and(|&prev| f <= prev) {
            let (path, (s0, e0)) = match bin.and_then(|b| b.step.as_ref()) {
                Some(lit) => (step_path.clone(), (lit.start, lit.end)),
                None => (alloc::format!("/marks/{}", mi), mark_span),
            };
            cx.error(
                E_VALUE,
                s0,
                e0,
                alloc::format!(
                    "`{}`: the edges {} and {} round to one binary64 value, so the bin between them has no width; widen the step",
                    path,
                    sum_text(&edges[k - 1], places),
                    sum_text(&edge, places)
                ),
            );
            return;
        }
        at.push(f);
        texts.push(Rc::from(edge.to_plain(places)));
        edges.push(edge.clone());
    }

    // The greatest edge at or below each value, by binary search over exact edges; the
    // last bin also holds its upper edge.
    let mut counts = alloc::vec![0u32; bins];
    for (_, v, _) in &values {
        let below = edges.partition_point(|e| e.compare(v).is_le());
        let k = below.saturating_sub(1).min(bins - 1);
        counts[k] += 1;
    }
    for &n in &counts {
        let cost = (decimal_len(n) + AROUND).saturating_mul(COUNT_REPEATS);
        if budget.exceeded || cost > budget.left {
            budget.exceeded = true;
            return;
        }
        budget.left -= cost;
    }

    let data = Bins {
        edges: texts,
        at,
        counts,
        step: Rc::from(step.to_plain(step_places)),
        phase: q0.rem_small(STRIDE_PERIOD),
        values: values.len(),
        field: field.clone(),
    };
    // A count above an authored `y` domain would draw past the plot's top.
    if let Some((_, top)) = y_domain {
        for (k, &n) in data.counts.iter().enumerate() {
            if f64::from(n) > top {
                cx.error(
                    E_VALUE,
                    mark_span.0,
                    mark_span.1,
                    alloc::format!(
                        "`/marks/{}`: the bin {} counts {} rows, above `/y/domain`",
                        mi,
                        data.range(k),
                        n
                    ),
                );
            }
        }
    }
    m.items = (0..bins)
        .map(|k| Item {
            row: None,
            x: Some(Val {
                pos: Pos::Num(data.at[k]),
                raw: Rc::from(data.range(k)),
            }),
            x2: Some(Val {
                pos: Pos::Num(data.at[k + 1]),
                raw: data.edges[k + 1].clone(),
            }),
            y: Some(Val {
                pos: Pos::Num(f64::from(data.counts[k])),
                raw: Rc::from(alloc::format!("{}", data.counts[k])),
            }),
            y2: None,
            series: None,
            label: None,
            segment: None,
            share: None,
            ohlc: None,
            step: None,
        })
        .collect();
    m.bins = Some(Box::new(data));
}

fn one() -> Dec {
    Dec::parse("1").map(|w| w.value).unwrap_or_default()
}

fn decimal_len(n: u32) -> u64 {
    u64::from(n.checked_ilog10().unwrap_or(0) + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sturges_counts_bins_from_the_number_of_values() {
        for (n, bins) in [
            (0, 1),
            (1, 1),
            (2, 2),
            (3, 3),
            (8, 4),
            (9, 5),
            (200, 9),
            (10_000, 15),
        ] {
            assert_eq!(target_bins(n), bins, "{n}");
        }
    }

    #[test]
    fn count_text_lengths_are_decimal_digits() {
        for (n, len) in [(0, 1), (9, 1), (10, 2), (10_000, 5)] {
            assert_eq!(decimal_len(n), len, "{n}");
        }
    }
}
