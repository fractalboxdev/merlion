//! Box plots: the values of each category summarised as quartiles, whiskers and outliers
//! (specs/chart.md#box-plots).
//!
//! A box summarises the values of the rows that share a category and, with `series`, a
//! series. Quartiles interpolate linearly between order statistics, the method R calls
//! type 7 and the default of R, NumPy, pandas and Excel's `QUARTILE.INC`, so a reader can
//! reproduce every number. Every statistic is exact: values are ordered and combined as
//! the decimals they are written as ([`super::decimal`]), and the interpolation weights are
//! quarters, so a quartile has at most two more fractional digits than its values.

use alloc::rc::Rc;
use alloc::vec::Vec;

use super::decimal::Dec;
use super::resolve::{Ctx, Item, MarkData, Pos, TextBudget, Val, E_VALUE};
use super::spec::Spec;

/// One box: the summary of the values of one category, or of one series in a category.
/// Each statistic's text is plain decimal notation with the mark's precision, or more
/// fractional digits where its exact value needs them.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    /// Index into the category axis.
    pub category: usize,
    /// Index into the chart's series.
    pub series: Option<usize>,
    /// The number of values.
    pub n: usize,
    pub min: Val,
    pub q1: Val,
    pub median: Val,
    pub q3: Val,
    pub max: Val,
    /// The lower whisker's end: the least value at or above `q1 − 1.5 × (q3 − q1)`, or
    /// `q1` when that value lies above `q1`.
    pub lower: Val,
    /// The upper whisker's end: the greatest value at or below `q3 + 1.5 × (q3 − q1)`, or
    /// `q3` when that value lies below `q3`.
    pub upper: Val,
    /// Indices into the mark's items of the values beyond the whiskers, in value order.
    pub outliers: Vec<usize>,
}

impl Summary {
    /// The seven statistics in the order the outline prints them, each with its name.
    pub fn statistics(&self) -> [(&'static str, &Val); 7] {
        [
            ("min", &self.min),
            ("q1", &self.q1),
            ("median", &self.median),
            ("q3", &self.q3),
            ("max", &self.max),
            ("lower", &self.lower),
            ("upper", &self.upper),
        ]
    }
}

/// The radius of an outlier's ring, in px.
pub const OUTLIER_R: f64 = 3.0;

/// Fuel units per value for its share of sorting `drawn` values: `⌈log2 drawn⌉`, the
/// number of halvings a merge sort makes (specs/chart.md#limits).
pub fn sort_units(drawn: usize) -> u64 {
    if drawn < 2 {
        0
    } else {
        u64::from(usize::BITS - (drawn - 1).leading_zeros())
    }
}

/// The quartile `k / 4` (`k` = 1, 2 or 3) of `xs`, sorted ascending: with
/// `h = (n − 1) × k / 4`, `x[⌊h⌋] + (h − ⌊h⌋) × (x[⌊h⌋ + 1] − x[⌊h⌋])`, exactly. The weight is
/// a whole number of quarters, so the result is `(x[j] × (4 − f) + x[j + 1] × f) / 4`.
fn quartile(xs: &[&Dec], k: usize) -> Dec {
    let h4 = (xs.len() - 1) * k;
    let (j, f) = (h4 / 4, (h4 % 4) as u64);
    if f == 0 {
        return xs[j].clone();
    }
    // Dividing by 4 is multiplying by 25 and moving the point two places.
    xs[j]
        .mul_small(4 - f)
        .add(&xs[j + 1].mul_small(f))
        .mul_small(25)
        .scaled(-2)
}

/// The fractional digits a statistic prints with, and the length of its text: the mark's
/// precision `places`, or more where the exact value needs them.
fn printed(v: &Dec, places: u32) -> (u32, u64) {
    let places = places.max(v.places());
    (places, v.plain_len(places))
}

/// The value channel of a box plot item: `y`, or `x` on a band `y` axis.
fn value_of(it: &Item, horizontal: bool) -> Option<&Val> {
    if horizontal {
        it.x.as_ref()
    } else {
        it.y.as_ref()
    }
}

/// Groups a box plot's values by category and series once its categories are indexed,
/// and summarises each group as one box, in category order and then series order. Each
/// box's statistics are charged to `budget` before their text is built.
pub(super) fn run(cx: &mut Ctx, spec: &Spec, mi: usize, m: &mut MarkData, budget: &mut TextBudget) {
    let horizontal = m.horizontal;
    let mark_span = spec.marks.get(mi).map_or((0, 0), |s| (s.start, s.end));
    // Every value as an exact decimal; the most fractional digits any of them is written
    // with sets the precision every statistic of the mark prints with.
    let mut places = 0u32;
    let mut values: Vec<Option<Dec>> = Vec::with_capacity(m.items.len());
    let errors_before = cx.errors;
    for it in &m.items {
        let w = value_of(it, horizontal).and_then(|v| {
            let w = Dec::parse(&v.raw);
            if w.is_none() {
                let (s, e) = it
                    .row
                    .and_then(|r| spec.data.get(r))
                    .map_or(mark_span, |r| (r.start, r.end));
                cx.error(
                    E_VALUE,
                    s,
                    e,
                    alloc::format!(
                        "`/marks/{}`: \"{}\" is not a decimal value and cannot be summarised",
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
    if cx.errors != errors_before {
        return;
    }

    // Items keyed by category, then series (none first), then row order.
    let mut keyed: Vec<(usize, usize, usize)> = m
        .items
        .iter()
        .enumerate()
        .filter_map(|(i, it)| {
            let cat = if horizontal { &it.y } else { &it.x };
            match cat.as_ref()?.pos {
                Pos::Cat(c) => {
                    values[i]
                        .is_some()
                        .then_some((c, it.series.map_or(0, |s| s + 1), i))
                }
                Pos::Num(_) => None,
            }
        })
        .collect();
    keyed.sort_unstable();

    let mut boxes = Vec::new();
    let mut start = 0;
    while start < keyed.len() {
        let (cat, slot, _) = keyed[start];
        let end = start
            + keyed[start..]
                .iter()
                .take_while(|k| k.0 == cat && k.1 == slot)
                .count();
        // A stable sort keeps row order among equal values.
        let mut sorted: Vec<(&Dec, usize)> = keyed[start..end]
            .iter()
            .filter_map(|k| Some((values[k.2].as_ref()?, k.2)))
            .collect();
        start = end;
        sorted.sort_by(|a, b| a.0.compare(b.0));
        let xs: Vec<&Dec> = sorted.iter().map(|p| p.0).collect();
        let order: Vec<usize> = sorted.iter().map(|p| p.1).collect();
        let n = xs.len();
        if n == 0 {
            continue;
        }
        let q1 = quartile(&xs, 1);
        let median = quartile(&xs, 2);
        let q3 = quartile(&xs, 3);
        // The fences lie 1.5 interquartile ranges beyond the box: 1.5 is 15 × 10^-1.
        let reach = q3.sub(&q1).mul_small(15).scaled(-1);
        let (low_fence, high_fence) = (q1.sub(&reach), q3.add(&reach));
        let first = xs
            .iter()
            .position(|x| x.compare(&low_fence).is_ge())
            .unwrap_or(0);
        let last = xs
            .iter()
            .rposition(|x| x.compare(&high_fence).is_le())
            .unwrap_or(n - 1);
        // A whisker never runs into the box: with no value between its fence and the box
        // edge, it ends at the edge.
        let lower = if xs[first].compare(&q1).is_gt() {
            q1.clone()
        } else {
            xs[first].clone()
        };
        let upper = if xs[last].compare(&q3).is_lt() {
            q3.clone()
        } else {
            xs[last].clone()
        };
        let stats = [
            xs[0].clone(),
            q1,
            median,
            q3,
            xs[n - 1].clone(),
            lower,
            upper,
        ];
        // Each statistic is written in an attribute and the tooltip, and so is the count.
        let printed = stats.each_ref().map(|s| printed(s, places));
        let count = alloc::format!("{}", n);
        let cost = printed.iter().fold(2 * count.len() as u64, |c, p| {
            c.saturating_add(p.1.saturating_mul(2))
        });
        if budget.exceeded || cost > budget.left {
            budget.exceeded = true;
            return;
        }
        budget.left -= cost;
        let [min, q1, median, q3, max, lower, upper] = core::array::from_fn(|k| Val {
            pos: Pos::Num(stats[k].to_f64()),
            raw: Rc::from(stats[k].to_plain(printed[k].0)),
        });
        let outliers = order[..first]
            .iter()
            .chain(&order[last + 1..])
            .copied()
            .collect();
        boxes.push(Summary {
            category: cat,
            series: slot.checked_sub(1),
            n,
            min,
            q1,
            median,
            q3,
            max,
            lower,
            upper,
            outliers,
        });
    }
    m.boxes = boxes;
}
