//! Scales, ticks and tick labels (specs/chart.md#axes).
//!
//! Linear ticks use the 1-2-5 progression of Heckbert's "Nice numbers for graph labels"
//! (Graphics Gems, 1990), implemented from its description. A tick is an integer
//! multiple of `mantissa × 10^exponent`, so its label is printed from integers and never
//! from a binary fraction: 0.1 + 0.2 never prints as 0.30000000000000004.
//!
//! A log axis places a value at `log10` of its written decimal, in decades. Its ticks are
//! powers of ten, with 2 and 5 between them when they fit, each labelled from its
//! integer significand and exponent; a tick and a value written as the same power of ten
//! share one position, the integer exponent (specs/chart.md#log-axes).

use alloc::string::String;
use alloc::vec::Vec;

use super::decimal::{self, Dec, DECADE};
use super::spec::NumberFormat;
use crate::math::{abs, ceil, clamp, floor, round};
use crate::model::gantt::{calendar, TickInterval, TimeUnit};

/// Exact powers of ten up to 10^22, the largest exactly representable in `f64`.
const POW10: [f64; 23] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16,
    1e17, 1e18, 1e19, 1e20, 1e21, 1e22,
];

/// `m × 10^e` as an `f64`, correctly rounded: a negative exponent divides by an exact
/// power instead of multiplying by an inexact one.
pub fn scaled(m: i64, e: i32) -> f64 {
    scaled_coefficient(i128::from(m), e)
}

fn scaled_coefficient(m: i128, e: i32) -> f64 {
    if e.unsigned_abs() > 22 {
        return alloc::format!("{}e{}", m, e).parse().unwrap_or(f64::NAN);
    }
    let p = POW10[e.unsigned_abs() as usize];
    if e >= 0 {
        m as f64 * p
    } else {
        m as f64 / p
    }
}

/// Scales before dividing by the mantissa, without an overflowing reciprocal for
/// subnormal steps. The final value is in tick units, at most 2^57 for f64 domains.
fn scale_float(mut v: f64, mut e: i32) -> f64 {
    while e > 22 {
        v *= POW10[22];
        e -= 22;
    }
    while e < -22 {
        v /= POW10[22];
        e += 22;
    }
    if e >= 0 {
        v * POW10[e as usize]
    } else {
        v / POW10[(-e) as usize]
    }
}

/// A tick step `mantissa × 10^exponent`, mantissa 1, 2 or 5.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub mantissa: i64,
    pub exponent: i32,
}

impl Step {
    pub fn value(self) -> f64 {
        scaled(self.mantissa, self.exponent)
    }

    /// The next step up the 1-2-5 progression.
    fn up(self) -> Step {
        match self.mantissa {
            1 => Step {
                mantissa: 2,
                ..self
            },
            2 => Step {
                mantissa: 5,
                ..self
            },
            _ => Step {
                mantissa: 1,
                exponent: self.exponent + 1,
            },
        }
    }

    /// `v / step`, computed as `v × 10^-e / m` so exact decimals stay exact.
    fn units(self, v: f64) -> f64 {
        if self.value() < f64::MIN_POSITIVE {
            return v / self.value();
        }
        scale_float(v, -self.exponent) / self.mantissa as f64
    }
}

/// The nice step for `span` divided into about `count` intervals.
pub fn nice_step(span: f64, count: f64) -> Step {
    step_for_raw((span / count.max(1.0)).max(f64::from_bits(1)))
}

/// A step for finite domain endpoints, including a span larger than f64::MAX.
pub fn domain_step(lo: f64, hi: f64, count: f64) -> Step {
    let span = hi - lo;
    if span.is_finite() {
        nice_step(span, count)
    } else {
        step_for_raw(hi / count.max(2.0) - lo / count.max(2.0))
    }
}

fn step_for_raw(raw: f64) -> Step {
    if !(raw.is_finite() && raw > 0.0) {
        return Step {
            mantissa: 1,
            exponent: 0,
        };
    }
    if raw < 1e-323 {
        return Step {
            mantissa: 5,
            exponent: -324,
        };
    }
    let mut e: i32 = 0;
    while e > -323 && scaled(1, e) > raw {
        e -= 1;
    }
    while e < 308 && scaled(1, e + 1) <= raw {
        e += 1;
    }
    let f = raw / scaled(1, e);
    // Thresholds are the geometric means √2, √10 and √50 between the candidate mantissas.
    let (m, e) = if f >= 7.071_067_811_865_475 {
        (1, e + 1)
    } else if f >= 3.162_277_660_168_379_5 {
        (5, e)
    } else if f >= core::f64::consts::SQRT_2 {
        (2, e)
    } else {
        (1, e)
    };
    let step = Step {
        mantissa: m,
        exponent: e,
    };
    if step.value().is_finite() {
        step
    } else {
        Step {
            mantissa: 1,
            exponent: 308,
        }
    }
}

/// Tolerance in step units for values that are a tick but miss it by rounding.
const SNAP: f64 = 1e-9;

/// The domain widened to whole steps.
pub fn nice_domain(lo: f64, hi: f64, step: Step) -> (f64, f64) {
    let a = floor(step.units(lo) + SNAP);
    let b = ceil(step.units(hi) - SNAP);
    let d0 = scaled_coefficient(a as i128 * i128::from(step.mantissa), step.exponent);
    let d1 = scaled_coefficient(b as i128 * i128::from(step.mantissa), step.exponent);
    // A finite extent keeps its endpoint when the next whole step is infinite.
    (
        if d0.is_finite() { d0.min(lo) } else { lo },
        if d1.is_finite() { d1.max(hi) } else { hi },
    )
}

/// A tick: its value and the integer `k` with value = `k × mantissa × 10^exponent`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tick {
    pub value: f64,
    pub k: i64,
}

/// Ticks inside `[lo, hi]`, at most `max` of them.
pub fn ticks(lo: f64, hi: f64, step: Step, max: usize) -> Vec<Tick> {
    let a = ceil(step.units(lo) - SNAP) as i64;
    let b = floor(step.units(hi) + SNAP) as i64;
    let mut out = Vec::new();
    let mut k = a;
    while k <= b && out.len() < max {
        let value = scaled_coefficient(i128::from(k) * i128::from(step.mantissa), step.exponent);
        if value.is_finite() && value >= lo && value <= hi {
            out.push(Tick { value, k });
        }
        let Some(next) = k.checked_add(1) else { break };
        k = next;
    }
    out
}

fn push_grouped(out: &mut String, digits: &str, group: bool) {
    let n = digits.len();
    for (i, c) in digits.chars().enumerate() {
        if group && i > 0 && (n - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
}

/// The label of tick `k × step` under `format`: exact decimal digits, optional
/// thousands separators, prefix and suffix. `decimals` pads, or rounds half away from
/// zero.
pub fn tick_label(t: Tick, step: Step, format: &NumberFormat) -> String {
    decimal_label(
        i128::from(t.k) * i128::from(step.mantissa),
        step.exponent,
        format,
    )
}

/// The label of `units × 10^exponent` under `format`, with `-exponent` fractional digits
/// unless `format` sets `decimals`.
fn decimal_label(units: i128, exponent: i32, format: &NumberFormat) -> String {
    digits_label(
        units < 0,
        alloc::format!("{}", units.unsigned_abs()),
        exponent,
        format,
    )
}

/// The label of a value in plain decimal notation, such as `-12.50`, under `format`: its
/// digits as written, with as many fractional digits unless `format` sets `decimals`.
pub fn plain_label(text: &str, format: &NumberFormat) -> String {
    let (neg, body) = match text.strip_prefix('-') {
        Some(body) => (true, body),
        None => (false, text),
    };
    let (int, frac) = body.split_once('.').unwrap_or((body, ""));
    let mut digits = String::with_capacity(body.len());
    digits.push_str(int);
    digits.push_str(frac);
    let lead = digits.len() - digits.trim_start_matches('0').len();
    digits.drain(..lead.min(digits.len().saturating_sub(1)));
    let exponent = i32::try_from(frac.len()).map_or(i32::MIN, |n| -n);
    digits_label(neg, digits, exponent, format)
}

/// The label of `digits × 10^exponent`, negated with `neg`, under `format`.
fn digits_label(neg: bool, mut digits: String, exponent: i32, format: &NumberFormat) -> String {
    let natural = (-exponent).max(0) as u32;
    let decimals = format.decimals.map_or(natural, u32::from);
    // Decimal digits keep the exact integer coefficient even when the expanded
    // value has more than 128 bits or hundreds of fractional places.
    let shift = exponent + decimals as i32;
    if shift >= 0 && digits != "0" {
        for _ in 0..shift {
            digits.push('0');
        }
    } else if shift < 0 {
        let drop = (-shift) as usize;
        let round_up = if drop <= digits.len() {
            digits.as_bytes()[digits.len() - drop] >= b'5'
        } else {
            false
        };
        digits.truncate(digits.len().saturating_sub(drop));
        if round_up {
            let mut bytes = digits.into_bytes();
            let mut carry = true;
            for d in bytes.iter_mut().rev() {
                if *d < b'9' {
                    *d += 1;
                    carry = false;
                    break;
                }
                *d = b'0';
            }
            if carry {
                bytes.insert(0, b'1');
            }
            digits = String::from_utf8(bytes).unwrap_or_default();
        }
    }
    if digits.is_empty() {
        digits.push('0');
    }
    while digits.len() <= decimals as usize {
        digits.insert(0, '0');
    }
    let mut out = String::new();
    if neg && digits.bytes().any(|b| b != b'0') {
        out.push('-');
    }
    out.push_str(&format.prefix);
    let split = digits.len() - decimals as usize;
    push_grouped(&mut out, &digits[..split], format.group);
    if decimals > 0 {
        out.push('.');
        out.push_str(&digits[split..]);
    }
    out.push_str(&format.suffix);
    out
}

/// Where a value sits on a log axis, in decades: `log10` of its text as written, a JSON
/// number lexeme or a decimal string. A power of ten gives its exponent exactly. `None`
/// for zero, a negative value, or other text.
pub fn log_coord(text: &str) -> Option<f64> {
    Dec::parse(text)?.value.log10_q64().map(decades)
}

/// `10^p` for a position `p` in decades, the inverse of [`log_coord`], from basic float
/// operations only, so every target computes the same bits: a Taylor series of `e^z` at
/// an eighth of the fraction's natural logarithm, squared three times, times the integer
/// power of ten. Within 1e-14 of the exact value relative to it; an integer `p` gives its
/// power of ten exactly. A padded log axis writes its drawn domain with it
/// (specs/chart.md#bubbles).
pub fn exp10(p: f64) -> f64 {
    if !p.is_finite() {
        return if p > 0.0 { f64::INFINITY } else { 0.0 };
    }
    let n = floor(p);
    let z = (p - n) * core::f64::consts::LN_10 / 8.0;
    let (mut term, mut sum) = (1.0, 1.0);
    for k in 1..=18 {
        term *= z / f64::from(k);
        sum += term;
    }
    let (sum, power) = (sum * sum, n.clamp(-400.0, 400.0) as i32);
    let sum = sum * sum;
    scaled(1, power) * (sum * sum)
}

/// A position in units of 2^-64 decade as decades, correctly rounded: an exact power of
/// ten stays an integer.
fn decades(q: i128) -> f64 {
    q as f64 / DECADE as f64
}

/// The decade stride of a log axis: the smallest of 1, 2, 5, 10, 20, 50, … decades that
/// spans at least `per_tick` px at `px_per_decade`.
pub fn decade_stride(px_per_decade: f64, per_tick: f64) -> Step {
    let mut s = Step {
        mantissa: 1,
        exponent: 0,
    };
    // 10^4 decades exceeds every binary64 span.
    while s.value() * px_per_decade < per_tick && s.exponent < 4 {
        s = s.up();
    }
    s
}

/// The computed domain of a log axis whose values span `lo..=hi` decades: whole decades
/// at multiples of the decade stride for the axis `length`, so both ends are ticks. A
/// single power of ten widens one decade each way. Moving the ends out to a multiple of
/// the stride lengthens the domain, so the stride steps up until one stride still spans
/// `per_tick` px of the widened domain. Returns the ends and the stride.
pub fn log_domain(lo: f64, hi: f64, length: f64, per_tick: f64) -> (f64, f64, Step) {
    let (mut a, mut b) = (floor(lo), ceil(hi));
    if a == b {
        a -= 1.0;
        b += 1.0;
    }
    let mut stride = decade_stride(length / (b - a), per_tick);
    loop {
        let s = stride.value();
        let (d0, d1) = (floor(a / s) * s, ceil(b / s) * s);
        if s * length / (d1 - d0) >= per_tick || stride.exponent >= 4 {
            return (d0, d1, stride);
        }
        stride = stride.up();
    }
}

/// Ticks of a log axis over `d0..=d1` decades, at most `max`: each power of ten at a
/// multiple of `stride`, and with a stride of one decade also 2 and 5 times each power
/// when `log10(2)` of a decade, their narrowest gap, spans at least `per_tick` px. Fewer
/// than two such ticks inside an authored domain give way to linear ticks over its values
/// `values`. Each tick is its position in decades and its label.
pub fn log_ticks(
    (d0, d1): (f64, f64),
    stride: Step,
    (length, per_tick): (f64, f64),
    values: Option<(f64, f64)>,
    format: &NumberFormat,
    max: usize,
) -> Vec<(f64, String)> {
    let px_per_decade = length / (d1 - d0);
    let s = stride.value();
    let subdivide = s == 1.0 && px_per_decade * core::f64::consts::LOG10_2 >= per_tick;
    let (mut k, step) = if subdivide {
        (floor(d0), 1.0)
    } else {
        (ceil(d0 / s) * s, s)
    };
    let significands: &[i64] = if subdivide { &[1, 2, 5] } else { &[1] };
    let mut out = Vec::new();
    while k <= d1 && out.len() < max {
        for &m in significands {
            let Some(at) = decimal::log10_q64(m as u64, k as i64).map(decades) else {
                continue;
            };
            if at >= d0 && at <= d1 && out.len() < max {
                out.push((at, decimal_label(i128::from(m), k as i32, format)));
            }
        }
        k += step;
    }
    match values {
        Some((v0, v1)) if out.len() < 2 => {
            let count = clamp(round(length / per_tick), 2.0, 10.0);
            linear_log_ticks((v0, v1), px_per_decade, count, per_tick, format, max)
        }
        _ => out,
    }
}

/// Linear ticks over the values `v0..=v1` of a short log axis, each placed at `log10` of
/// its exact decimal. Equal steps in value narrow toward the top of a log axis, so the
/// step starts at the linear step for `count` ticks and moves up the 1-2-5 progression
/// until the top gap, the narrowest, spans at least `per_tick` px.
fn linear_log_ticks(
    (v0, v1): (f64, f64),
    px_per_decade: f64,
    count: f64,
    per_tick: f64,
    format: &NumberFormat,
    max: usize,
) -> Vec<(f64, String)> {
    let mut step = domain_step(v0, v1, count);
    loop {
        let out: Vec<(f64, String)> = ticks(v0, v1, step, max)
            .into_iter()
            .filter_map(|t| {
                let units = u64::try_from(i128::from(t.k) * i128::from(step.mantissa)).ok()?;
                let at = decimal::log10_q64(units, i64::from(step.exponent)).map(decades)?;
                Some((at, tick_label(t, step, format)))
            })
            .collect();
        let fits = match out.as_slice() {
            [.., a, b] => (b.0 - a.0) * px_per_decade >= per_tick,
            _ => true,
        };
        if fits || step.exponent >= 308 {
            return out;
        }
        step = step.up();
    }
}

/// A time tick and its label.
#[derive(Clone, Debug, PartialEq)]
pub struct TimeTick {
    pub ms: i64,
    pub label: String,
}

fn default_format(unit: TimeUnit, crosses_year: bool) -> &'static str {
    use TimeUnit::*;
    match unit {
        Millisecond | Second => "%H:%M:%S",
        Minute | Hour => "%H:%M",
        Day | Week if crosses_year => "%-d %b %Y",
        Day | Week => "%-d %b",
        Month if crosses_year => "%b %Y",
        Month => "%b",
        Year => "%Y",
    }
}

/// UTC ticks over `[lo, hi]` milliseconds for a plot `width` px long, at most `max`.
pub fn time_ticks(lo: i64, hi: i64, width: f64, format: Option<&str>, max: usize) -> Vec<TimeTick> {
    if hi <= lo {
        return Vec::new();
    }
    let interval: TickInterval =
        crate::layout::gantt::automatic_interval(i128::from(hi) - i128::from(lo), width);
    let crosses_year = calendar::date_parts(lo).year != calendar::date_parts(hi).year;
    let fmt = format.unwrap_or_else(|| default_format(interval.unit, crosses_year));
    let mut out = Vec::new();
    let Some(mut t) = crate::layout::gantt::first_aligned(lo, interval, 1) else {
        return out;
    };
    while t <= hi && out.len() < max {
        if let Some(label) = calendar::format_axis(t, fmt) {
            out.push(TimeTick { ms: t, label });
        }
        match calendar::add(t, i64::from(interval.count), interval.unit) {
            Some(n) if n > t => t = n,
            _ => break,
        }
    }
    out
}

/// A linear or time position: `v` in `[d0, d1]` mapped onto `[r0, r1]`.
pub fn map(v: f64, d0: f64, d1: f64, r0: f64, r1: f64) -> f64 {
    if d1 == d0 {
        return (r0 + r1) / 2.0;
    }
    let span = d1 - d0;
    let fraction = if span.is_finite() {
        (v - d0) / span
    } else {
        (v / 2.0 - d0 / 2.0) / (d1 / 2.0 - d0 / 2.0)
    };
    r0 + clamp(fraction, 0.0, 1.0) * (r1 - r0)
}

/// The data extent widened for a degenerate span: ±1, or ±10% of a nonzero value.
pub fn widen(lo: f64, hi: f64) -> (f64, f64) {
    if hi > lo {
        return (lo, hi);
    }
    let pad = if lo == 0.0 {
        1.0
    } else {
        (abs(lo) / 10.0).max(f64::from_bits(1))
    };
    ((lo - pad).max(-f64::MAX), (hi + pad).min(f64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fmt() -> NumberFormat {
        NumberFormat {
            group: true,
            ..NumberFormat::default()
        }
    }

    #[test]
    fn steps_follow_one_two_five() {
        assert_eq!(
            nice_step(10.0, 5.0),
            Step {
                mantissa: 2,
                exponent: 0
            }
        );
        assert_eq!(
            nice_step(1.0, 5.0),
            Step {
                mantissa: 2,
                exponent: -1
            }
        );
        assert_eq!(
            nice_step(700.0, 5.0),
            Step {
                mantissa: 1,
                exponent: 2
            }
        );
        assert_eq!(
            nice_step(0.3, 6.0),
            Step {
                mantissa: 5,
                exponent: -2
            }
        );
    }

    #[test]
    fn domains_and_ticks_land_on_whole_steps() {
        let s = nice_step(0.3, 3.0);
        assert_eq!(
            s,
            Step {
                mantissa: 1,
                exponent: -1
            }
        );
        assert_eq!(nice_domain(0.3, 0.6, s), (0.3, 0.6));
        let t = ticks(0.3, 0.6, s, 64);
        let labels: Vec<_> = t.iter().map(|t| tick_label(*t, s, &fmt())).collect();
        assert_eq!(labels, ["0.3", "0.4", "0.5", "0.6"]);
        assert_eq!(
            nice_domain(
                -3.15,
                2.4,
                Step {
                    mantissa: 1,
                    exponent: 0
                }
            ),
            (-4.0, 3.0)
        );
    }

    #[test]
    fn labels_group_and_carry_affixes() {
        let s = Step {
            mantissa: 5,
            exponent: 1,
        };
        let t = Tick {
            value: 6550.0,
            k: 131,
        };
        assert_eq!(tick_label(t, s, &fmt()), "6,550");
        let t = Tick {
            value: 12500.0,
            k: 250,
        };
        assert_eq!(tick_label(t, s, &fmt()), "12,500");
        let f = NumberFormat {
            decimals: Some(1),
            prefix: String::from("$"),
            suffix: String::from("%"),
            group: true,
        };
        let neg = Tick { value: -1.0, k: -1 };
        assert_eq!(
            tick_label(
                neg,
                Step {
                    mantissa: 1,
                    exponent: 0
                },
                &f
            ),
            "-$1.0%"
        );
        let f0 = NumberFormat {
            decimals: Some(0),
            ..fmt()
        };
        let half = Tick { value: 2.5, k: 5 };
        assert_eq!(
            tick_label(
                half,
                Step {
                    mantissa: 5,
                    exponent: -1
                },
                &f0
            ),
            "3"
        );
    }

    #[test]
    fn time_ticks_are_aligned_utc_boundaries() {
        let lo = super::super::resolve::iso_time("2026-11-03").unwrap();
        let hi = super::super::resolve::iso_time("2026-11-28").unwrap();
        let t = time_ticks(lo, hi, 600.0, None, 64);
        assert!(!t.is_empty());
        assert!(t.iter().all(|t| t.ms >= lo && t.ms <= hi));
        assert!(t.iter().all(|t| t.ms % calendar::DAY_MS == 0));
    }

    #[test]
    fn finite_extremes_keep_domains_ticks_and_positions_finite() {
        for (lo, hi) in [
            (1e100, 2e100),
            (-2e100, -1e100),
            (1e-100, 2e-100),
            (-2e-300, -1e-300),
            (-f64::MAX, f64::MAX),
            (1e20, 1e20 + 16_384.0),
            (0.0, f64::from_bits(2)),
        ] {
            let step = domain_step(lo, hi, 5.0);
            let (d0, d1) = nice_domain(lo, hi, step);
            assert!(d0.is_finite() && d1.is_finite(), "{lo}..{hi}");
            assert!(d0 <= lo && d1 >= hi && d0 < d1, "{lo}..{hi}");
            let ticks = ticks(d0, d1, domain_step(d0, d1, 5.0), 64);
            assert!(!ticks.is_empty(), "{lo}..{hi}");
            for value in [lo, hi].into_iter().chain(ticks.iter().map(|t| t.value)) {
                assert!((20.0..=320.0).contains(&map(value, d0, d1, 20.0, 320.0)));
            }
        }
        for v in [f64::MAX, -f64::MAX, f64::from_bits(1)] {
            let (lo, hi) = widen(v, v);
            assert!(lo.is_finite() && hi.is_finite() && lo < hi);
            assert!(lo <= v && hi >= v);
        }
    }

    #[test]
    fn decimal_tick_labels_cover_the_binary64_exponent_range() {
        let format = NumberFormat::default();
        for (mantissa, exponent, k, expected) in [
            (1, 100, 0, String::from("0")),
            (1, 100, 2, alloc::format!("2{}", "0".repeat(100))),
            (5, -324, 1, alloc::format!("0.{}5", "0".repeat(323))),
            (1, -100, -2, alloc::format!("-0.{}2", "0".repeat(99))),
        ] {
            let step = Step { mantissa, exponent };
            assert_eq!(tick_label(Tick { value: 0.0, k }, step, &format), expected);
        }
        assert_eq!(
            tick_label(
                Tick { value: 0.0, k: -1 },
                Step {
                    mantissa: 5,
                    exponent: -100
                },
                &NumberFormat {
                    decimals: Some(6),
                    ..format
                }
            ),
            "0.000000"
        );
    }

    #[test]
    fn log_coordinates_come_from_the_written_decimal() {
        extern crate std;
        for (text, decades) in [("1", 0.0), ("1e9", 9.0), ("0.001", -3.0), ("1000.0", 3.0)] {
            assert_eq!(log_coord(text), Some(decades), "{text}");
        }
        assert_eq!(log_coord("2"), Some(core::f64::consts::LOG10_2));
        assert_eq!(log_coord("2"), log_coord("2.000"));
        // Against the platform logarithm, which is itself within about 1 ulp.
        for (text, value) in [("5", 5.0f64), ("0.0020", 0.002), ("6538.76", 6538.76)] {
            let got = log_coord(text).unwrap();
            let want = value.log10();
            assert!((got - want).abs() <= 1e-15, "{text}: {got} vs {want}");
        }
        for text in ["0", "-1", "n/a"] {
            assert_eq!(log_coord(text), None, "{text}");
        }
    }

    #[test]
    fn exp10_inverts_log_coordinates() {
        for k in -30..=30 {
            assert_eq!(exp10(f64::from(k)), scaled(1, k), "10^{k}");
        }
        for (p, expected) in [
            (0.5, 3.162_277_660_168_379),
            (-0.25, 0.562_341_325_190_349),
            (2.75, 562.341_325_190_349),
            (core::f64::consts::LOG10_2, 2.0),
            (5.999_999, 999_997.697_417_558),
        ] {
            let got = exp10(p);
            assert!(abs(got - expected) <= 1e-14 * expected, "10^{p}: {got}");
        }
        assert_eq!(exp10(f64::INFINITY), f64::INFINITY);
        assert_eq!(exp10(f64::NEG_INFINITY), 0.0);
        assert!(exp10(400.0).is_infinite());
        assert_eq!(exp10(-400.0), 0.0);
    }

    #[test]
    fn decade_strides_follow_one_two_five() {
        for (px, stride) in [
            (100.0, (1, 0)),
            (56.0, (1, 0)),
            (30.0, (2, 0)),
            (12.0, (5, 0)),
            (5.0, (2, 1)),
            (0.001, (1, 4)),
        ] {
            let s = decade_stride(px, 56.0);
            assert_eq!((s.mantissa, s.exponent), stride, "{px}");
        }
    }

    #[test]
    fn computed_log_domains_take_whole_decades_at_the_stride() {
        // 3 to 400 over 300 px: three decades at 100 px each.
        let (d0, d1, s) = log_domain(
            log_coord("3").unwrap(),
            log_coord("400").unwrap(),
            300.0,
            56.0,
        );
        assert_eq!((d0, d1, s.value()), (0.0, 3.0, 1.0));
        // One power of ten widens a decade each way; any other single value fills its decade.
        let (d0, d1, _) = log_domain(2.0, 2.0, 300.0, 56.0);
        assert_eq!((d0, d1), (1.0, 3.0));
        let thirty = log_coord("30").unwrap();
        let (d0, d1, _) = log_domain(thirty, thirty, 300.0, 56.0);
        assert_eq!((d0, d1), (1.0, 2.0));
        // Thirteen decades over 180 px need a stride of five; the ends move out to it.
        let (d0, d1, s) = log_domain(-2.7, 9.4, 180.0, 56.0);
        assert_eq!((d0, d1, s.value()), (-5.0, 10.0, 5.0));
        // 1 to 1,000 over 84 px: a stride of 2 fits three decades, but widened to four it
        // leaves 42 px a stride, so the stride steps up to 5.
        let (d0, d1, s) = log_domain(0.0, 3.0, 84.0, 56.0);
        assert_eq!((d0, d1, s.value()), (0.0, 5.0, 5.0));
        // Every widened domain keeps a stride's share of the axis at `per_tick` or more.
        for length in (40..=2000).step_by(7) {
            for (lo, hi) in [
                (0.0, 3.0),
                (-2.7, 9.4),
                (0.3, 0.4),
                (-300.5, 300.2),
                (1.0, 23.0),
            ] {
                let (d0, d1, s) = log_domain(lo, hi, f64::from(length), 56.0);
                assert!(
                    d0 <= floor(lo) && d1 >= ceil(hi),
                    "{lo}..{hi} over {length}"
                );
                assert!(
                    s.value() * f64::from(length) / (d1 - d0) >= 56.0 || s.exponent == 4,
                    "{lo}..{hi} over {length}: {d0}..{d1} by {}",
                    s.value()
                );
            }
        }
    }

    #[test]
    fn log_ticks_are_powers_and_fitting_subdivisions() {
        let f = fmt();
        let labels = |t: Vec<(f64, String)>| t.into_iter().map(|t| t.1).collect::<Vec<_>>();
        let one = Step {
            mantissa: 1,
            exponent: 0,
        };
        // Two decades over 600 px leave 90 px between 1 and 2: subdivisions fit a y axis.
        let t = log_ticks((-3.0, -1.0), one, (600.0, 56.0), None, &f, 64);
        assert_eq!(
            labels(t),
            ["0.001", "0.002", "0.005", "0.01", "0.02", "0.05", "0.1"]
        );
        // Over 300 px they leave 45 px, short of the 90 px an x tick needs.
        let t = log_ticks((-3.0, -1.0), one, (300.0, 90.0), None, &f, 64);
        assert_eq!(labels(t), ["0.001", "0.01", "0.1"]);
        let two = Step {
            mantissa: 2,
            exponent: 0,
        };
        let t = log_ticks((-4.0, 10.0), two, (300.0, 56.0), None, &f, 64);
        assert_eq!(t.first().map(|t| t.0), Some(-4.0));
        assert_eq!(t.last().map(|t| t.1.as_str()), Some("10,000,000,000"));
        assert_eq!(t.len(), 8);
        // A short authored domain with no 1, 2 or 5 inside takes linear ticks, with a step
        // whose top gap, 40 to 45, spans 174 px; a step of 2 would leave 69 px from 42 to 44.
        let (a, b) = (log_coord("30").unwrap(), log_coord("45").unwrap());
        let t = log_ticks((a, b), one, (600.0, 90.0), Some((30.0, 45.0)), &f, 64);
        assert_eq!(labels(t.clone()), ["30", "35", "40", "45"]);
        assert_eq!(t[0].0, a);
        assert!(t.windows(2).all(|w| w[0].0 < w[1].0));
    }

    /// Neighbouring ticks of a log axis are never closer than `per_tick`: powers of ten,
    /// subdivisions and the linear ticks of a short authored domain alike.
    #[test]
    fn log_ticks_keep_per_tick_apart() {
        let f = fmt();
        for (lo, hi) in [
            ("30", "45"),
            ("5", "50"),
            ("100", "900"),
            ("2", "9"),
            ("1000", "1300"),
            ("0.001", "1000000000"),
            ("1", "100"),
            ("0.37", "0.41"),
        ] {
            let (d0, d1) = (log_coord(lo).unwrap(), log_coord(hi).unwrap());
            let values = (lo.parse().unwrap(), hi.parse().unwrap());
            for length in (60..=1200).step_by(13) {
                for per_tick in [56.0, 90.0] {
                    let length = f64::from(length);
                    let stride = decade_stride(length / (d1 - d0), per_tick);
                    let t = log_ticks((d0, d1), stride, (length, per_tick), Some(values), &f, 64);
                    for w in t.windows(2) {
                        let gap = (w[1].0 - w[0].0) / (d1 - d0) * length;
                        assert!(
                            gap >= per_tick - 1e-9,
                            "{lo}..{hi} over {length}: {} to {} is {gap} px",
                            w[0].1,
                            w[1].1
                        );
                    }
                }
            }
        }
    }
}
