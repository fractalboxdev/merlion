//! Exact decimal sums of written values (specs/chart.md#stacking).
//!
//! A stack's running totals and its printed total are sums of the values as written.
//! Summing their binary64 approximations would print `0.30000000000000004` for
//! `0.1 + 0.2` and could push a stack that ends exactly on an authored domain bound past
//! it, so each written value is read as an integer coefficient and a power of ten, and
//! sums are exact. A position is the correctly rounded binary64 value of the exact sum.
//!
//! A log axis places a value by `log10` of its written decimal, in fixed point
//! ([`log10_q64`]), so a power of ten written as `0.001` or `1e9` sits exactly on its tick
//! (specs/chart.md#log-axes).

use alloc::string::String;
use alloc::vec::Vec;

/// `(-1)^neg × coefficient × 10^exp`; the coefficient's decimal digits are stored least
/// significant first, without zeros at either end. Zero has no digits.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dec {
    neg: bool,
    digits: Vec<u8>,
    exp: i64,
}

/// A written value and the number of fractional digits it was written with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    pub value: Dec,
    pub places: u32,
}

impl Dec {
    pub fn zero() -> Dec {
        Dec::default()
    }

    pub fn is_zero(&self) -> bool {
        self.digits.is_empty()
    }

    pub fn is_negative(&self) -> bool {
        self.neg && !self.is_zero()
    }

    /// Reads a JSON number lexeme or a decimal string (`-?[0-9]+(\.[0-9]+)?`), with an
    /// optional exponent. `None` for any other text.
    pub fn parse(text: &str) -> Option<Written> {
        let b = text.as_bytes();
        let mut i = 0;
        let neg = b.first() == Some(&b'-');
        if neg {
            i += 1;
        }
        let int_start = i;
        while b.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        let int = &b[int_start..i];
        if int.is_empty() {
            return None;
        }
        let mut frac: &[u8] = &[];
        if b.get(i) == Some(&b'.') {
            i += 1;
            let s = i;
            while b.get(i).is_some_and(u8::is_ascii_digit) {
                i += 1;
            }
            frac = &b[s..i];
            if frac.is_empty() {
                return None;
            }
        }
        let mut exp: i64 = 0;
        if matches!(b.get(i), Some(b'e' | b'E')) {
            i += 1;
            let minus = match b.get(i) {
                Some(b'-') => {
                    i += 1;
                    true
                }
                Some(b'+') => {
                    i += 1;
                    false
                }
                _ => false,
            };
            let s = i;
            while let Some(d) = b.get(i).filter(|c| c.is_ascii_digit()) {
                // Saturates far beyond any exponent a finite binary64 value can need.
                exp = (exp * 10 + i64::from(d - b'0')).min(1 << 40);
                i += 1;
            }
            if i == s {
                return None;
            }
            if minus {
                exp = -exp;
            }
        }
        if i != b.len() {
            return None;
        }
        let frac_len = i64::try_from(frac.len()).ok()?;
        // A zero may carry any exponent (`0e-99999`); its precision saturates, and a total
        // that would print it fails the drawn text limit instead.
        let places = u32::try_from((frac_len - exp).max(0)).unwrap_or(u32::MAX);
        let mut digits: Vec<u8> = int
            .iter()
            .chain(frac.iter())
            .rev()
            .map(|d| d - b'0')
            .collect();
        let mut exp = exp - frac_len;
        let low = digits.iter().take_while(|&&d| d == 0).count();
        digits.drain(..low);
        exp += i64::try_from(low).ok()?;
        while digits.last() == Some(&0) {
            digits.pop();
        }
        if digits.is_empty() {
            return Some(Written {
                value: Dec::zero(),
                places,
            });
        }
        Some(Written {
            value: Dec { neg, digits, exp },
            places,
        })
    }

    /// The exact sum `self + other`.
    pub fn add(&self, other: &Dec) -> Dec {
        if other.is_zero() {
            return self.clone();
        }
        if self.is_zero() {
            return other.clone();
        }
        let exp = self.exp.min(other.exp);
        let a = self.aligned(exp);
        let b = other.aligned(exp);
        let (neg, digits) = if self.neg == other.neg {
            (self.neg, add_digits(&a, &b))
        } else {
            match cmp_digits(&a, &b) {
                core::cmp::Ordering::Equal => return Dec::zero(),
                core::cmp::Ordering::Greater => (self.neg, sub_digits(&a, &b)),
                core::cmp::Ordering::Less => (other.neg, sub_digits(&b, &a)),
            }
        };
        normalise(neg, digits, exp)
    }

    /// The exact product `self × m`.
    pub fn mul_small(&self, m: u64) -> Dec {
        if m == 0 || self.is_zero() {
            return Dec::zero();
        }
        let mut digits = Vec::with_capacity(self.digits.len() + 20);
        let mut carry = 0u128;
        for &d in &self.digits {
            let p = u128::from(d) * u128::from(m) + carry;
            digits.push((p % 10) as u8);
            carry = p / 10;
        }
        while carry > 0 {
            digits.push((carry % 10) as u8);
            carry /= 10;
        }
        normalise(self.neg, digits, self.exp)
    }

    /// `n × self / total` rounded half up, from the exact ratio, for `0 ≤ self ≤ total`
    /// and `total > 0` (specs/chart.md#slices). Any other pair gives 0 or `n`.
    ///
    /// The work is a fixed number of passes over the digits, whatever `n`: an estimate from
    /// the leading digits, and only when it cannot decide the rounding, one exact
    /// remainder that corrects it.
    pub fn ratio(&self, total: &Dec, n: u32) -> u32 {
        use core::cmp::Ordering;
        if self.is_negative() || self.is_zero() || total.is_negative() || total.is_zero() {
            return 0;
        }
        if self.compare(total) != Ordering::Less {
            return n;
        }
        match self.ratio_estimate(total, n) {
            Ok(q) => q,
            Err(q) => self.ratio_exact(total, n, q),
        }
    }

    /// For `0 < self < total`: `Ok(q)` when the leading [`LEAD_DIGITS`] digits of both
    /// values decide `q = floor(n × self / total + 1/2)`, else `Err` with an estimate
    /// within one of `q`. Reads no digit beyond the leading ones.
    fn ratio_estimate(&self, total: &Dec, n: u32) -> Result<u32, u32> {
        // `self < total`, so the leading digit of `self` sits at or below that of `total`,
        // and `v = n × self / total < n × 10^(1 − gap)`: below one half once
        // `20n ≤ 10^gap`. For any u32 `n` that holds from `gap` 11 up, so `scale` stays
        // below 10^11 and every product below lies under 10^31.
        let gap = total.order() - self.order();
        let Some(scale) = u32::try_from(gap)
            .ok()
            .and_then(|g| 10u128.checked_pow(g))
            .filter(|&s| 20 * u128::from(n) > s)
        else {
            return Ok(0);
        };
        let n = u128::from(n);
        // `self` lies in `[a, a + 1) × 10^k` and `total` in `[b, b + 1) × 10^(k + gap)`,
        // at their lower ends when no digit is cut.
        let (a, a_cut) = self.leading();
        let (b, b_cut) = total.leading();
        let den = b * scale;
        let q = (2 * n * a + den) / (2 * den);
        // `v ≥ q − 1/2` at the smallest `self` and largest `total`, and `v < q + 1/2` at
        // the largest `self` and smallest `total`, decide `q`.
        let above = q == 0 || 2 * n * a >= (2 * q - 1) * (b + u128::from(b_cut)) * scale;
        let below = 2 * n * (a + u128::from(a_cut)) < (2 * q + 1) * den;
        if above && below {
            Ok(q as u32)
        } else {
            Err(q.min(n) as u32)
        }
    }

    /// `floor(n × self / total + 1/2)` from the exact remainder
    /// `2n × self + total − 2q × total`, starting from an estimate `q` within one of it.
    fn ratio_exact(&self, total: &Dec, n: u32, q: u32) -> u32 {
        use core::cmp::Ordering;
        let twice = total.mul_small(2);
        let mut q = u64::from(q);
        let mut rest = self
            .mul_small(2 * u64::from(n))
            .add(total)
            .add(&total.mul_small(2 * q).negated());
        while rest.is_negative() {
            q -= 1;
            rest = rest.add(&twice);
        }
        while rest.compare(&twice) != Ordering::Less {
            q += 1;
            rest = rest.add(&twice.negated());
        }
        q as u32
    }

    /// The position just above the leading digit: `10^(order − 1) ≤ |self| < 10^order`.
    fn order(&self) -> i64 {
        self.exp + self.digits.len() as i64
    }

    /// The coefficient's leading [`LEAD_DIGITS`] digits as an integer of exactly that many
    /// digits, zero-padded, and whether any digit below them is cut. The lowest stored
    /// digit is never zero, so a digit is cut exactly when the coefficient is longer.
    fn leading(&self) -> (u128, bool) {
        let len = self.digits.len();
        let kept = len.min(LEAD_DIGITS);
        let lead = self.digits[len - kept..]
            .iter()
            .rev()
            .fold(0u128, |m, &d| m * 10 + u128::from(d));
        (
            lead * 10u128.pow((LEAD_DIGITS - kept) as u32),
            len > LEAD_DIGITS,
        )
    }

    /// `100 × self / total` with one fractional digit, rounded half up from the exact
    /// ratio, then `%`: `77.8%`. A share above zero that rounds to zero prints `<0.1%`
    /// (specs/chart.md#slices).
    pub fn share(&self, total: &Dec) -> String {
        let tenths = self.ratio(total, 1_000);
        if tenths == 0 && !self.is_zero() && !self.is_negative() {
            String::from("<0.1%")
        } else {
            alloc::format!("{}.{}%", tenths / 10, tenths % 10)
        }
    }

    fn negated(&self) -> Dec {
        Dec {
            neg: !self.neg,
            digits: self.digits.clone(),
            exp: self.exp,
        }
    }

    /// The exact difference `self - other`.
    pub fn sub(&self, other: &Dec) -> Dec {
        self.add(&other.negated())
    }

    /// The exact product `self × 10^k`.
    pub fn scaled(&self, k: i64) -> Dec {
        if self.is_zero() {
            return Dec::zero();
        }
        Dec {
            neg: self.neg,
            digits: self.digits.clone(),
            exp: self.exp.saturating_add(k),
        }
    }

    /// The number of fractional digits the exact value has in plain notation: 0 for an
    /// integer, 2 for `12.25`.
    pub fn places(&self) -> u32 {
        if self.is_zero() {
            0
        } else {
            u32::try_from((-self.exp).max(0)).unwrap_or(u32::MAX)
        }
    }

    /// The order of the exact values, without aligning their exponents.
    pub fn compare(&self, other: &Dec) -> core::cmp::Ordering {
        use core::cmp::Ordering;
        match (self.is_negative(), other.is_negative()) {
            (true, false) => return Ordering::Less,
            (false, true) => return Ordering::Greater,
            _ => {}
        }
        let magnitude = match (self.is_zero(), other.is_zero()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            (false, false) => {
                // The leading digit's position, then the digits from the leading one down;
                // the lowest stored digit is never zero, so a longer tail is larger.
                let lead = |d: &Dec| d.exp + d.digits.len() as i64;
                lead(self).cmp(&lead(other)).then_with(|| {
                    let mut a = self.digits.iter().rev();
                    let mut b = other.digits.iter().rev();
                    loop {
                        match (a.next(), b.next()) {
                            (Some(x), Some(y)) if x == y => continue,
                            (Some(x), Some(y)) => return x.cmp(y),
                            (Some(_), None) => return Ordering::Greater,
                            (None, Some(_)) => return Ordering::Less,
                            (None, None) => return Ordering::Equal,
                        }
                    }
                })
            }
        };
        if self.is_negative() {
            magnitude.reverse()
        } else {
            magnitude
        }
    }

    /// The coefficient's digits for a lower exponent `exp`, least significant first.
    fn aligned(&self, exp: i64) -> Vec<u8> {
        let shift = usize::try_from(self.exp - exp).unwrap_or(0);
        let mut v = alloc::vec![0u8; shift];
        v.extend_from_slice(&self.digits);
        v
    }

    /// The correctly rounded binary64 value.
    pub fn to_f64(&self) -> f64 {
        if self.is_zero() {
            return 0.0;
        }
        let mut s = String::with_capacity(self.digits.len() + 24);
        if self.neg {
            s.push('-');
        }
        for &d in self.digits.iter().rev() {
            s.push(char::from(b'0' + d));
        }
        s.push('e');
        let _ = core::fmt::Write::write_fmt(&mut s, format_args!("{}", self.exp));
        s.parse::<f64>().unwrap_or(f64::NAN)
    }

    /// The position of the leading digit of the plain notation: 0 below one.
    fn top(&self) -> i64 {
        if self.is_zero() {
            0
        } else {
            (self.exp + self.digits.len() as i64 - 1).max(0)
        }
    }

    /// The length in bytes of [`Self::to_plain`] with `places`, without building it.
    pub fn plain_len(&self, places: u32) -> u64 {
        let int = self.top() as u64 + 1;
        let frac = if places > 0 { u64::from(places) + 1 } else { 0 };
        u64::from(self.is_negative()) + int + frac
    }

    /// Plain decimal notation with exactly `places` fractional digits; `places` is at
    /// least the number of fractional digits the value has. Zero has no sign. Callers
    /// bound [`Self::plain_len`] first.
    pub fn to_plain(&self, places: u32) -> String {
        let places = i64::from(places);
        let mut out = String::new();
        if self.is_negative() {
            out.push('-');
        }
        // Digit at position p (value 10^p) for p from the top down to -places.
        let top = self.top();
        let digit = |p: i64| -> u8 {
            let k = p - self.exp;
            if k < 0 {
                return 0;
            }
            usize::try_from(k)
                .ok()
                .and_then(|k| self.digits.get(k))
                .copied()
                .unwrap_or(0)
        };
        let mut p = top;
        while p >= -places {
            if p == -1 {
                out.push('.');
            }
            out.push(char::from(b'0' + digit(p)));
            p -= 1;
        }
        out
    }

    /// The number of significant digits: the coefficient's, without zeros at either end.
    pub fn digit_count(&self) -> usize {
        self.digits.len()
    }

    /// The coefficient and exponent, `self = ±coefficient × 10^exponent`, when the
    /// coefficient has at most [`LEAD_DIGITS`] digits; `(0, 0)` for zero.
    pub fn small_parts(&self) -> Option<(u64, i64)> {
        if self.digits.len() > LEAD_DIGITS {
            return None;
        }
        let c = self
            .digits
            .iter()
            .rev()
            .fold(0u64, |c, &d| c * 10 + u64::from(d));
        Some((c, self.exp))
    }

    /// `floor(self / (c × 10^s))`, an exact integer, for `c ≥ 1`; zero for `c = 0`.
    ///
    /// One pass of long division by `c` over the digits of `self` and the zeros between its
    /// exponent and `s`, whatever the quotient's size (specs/chart.md#bins).
    pub fn div_floor(&self, c: u64, s: i64) -> Dec {
        if self.is_zero() || c == 0 {
            return Dec::zero();
        }
        // |self| / (c × 10^s) = coefficient × 10^(exp − s) / c. With a negative shift the
        // digits below 10^0 drop first: floor(floor(x / 10^d) / c) = floor(x / (c × 10^d)).
        let shift = self.exp - s;
        let len = self.digits.len();
        let mut dividend: Vec<u8>;
        let mut cut = false;
        if shift >= 0 {
            let zeros = usize::try_from(shift).unwrap_or(usize::MAX);
            dividend = Vec::with_capacity(len.saturating_add(zeros));
            dividend.extend(self.digits.iter().rev());
            dividend.resize(len.saturating_add(zeros), 0);
        } else {
            let drop = usize::try_from(-shift).unwrap_or(usize::MAX);
            // The lowest stored digit is never zero, so dropping any digit leaves a remainder.
            cut = true;
            dividend = self.digits.iter().skip(drop).rev().copied().collect();
        }
        let c = u128::from(c);
        let mut rem = 0u128;
        let mut quotient: Vec<u8> = Vec::with_capacity(dividend.len());
        for d in dividend {
            rem = rem * 10 + u128::from(d);
            quotient.push((rem / c) as u8);
            rem %= c;
        }
        quotient.reverse();
        let q = normalise(false, quotient, 0);
        if !self.neg {
            return q;
        }
        // floor(−x) = −ceil(x).
        let exact = rem == 0 && !cut;
        let up = if exact {
            q
        } else {
            q.add(&Dec {
                neg: false,
                digits: alloc::vec![1],
                exp: 0,
            })
        };
        up.negated_nonzero()
    }

    /// `ceil(self / (c × 10^s))`, an exact integer, for `c ≥ 1`.
    pub fn div_ceil(&self, c: u64, s: i64) -> Dec {
        self.negated_nonzero().div_floor(c, s).negated_nonzero()
    }

    /// `-self`, with zero kept unsigned so that equal values compare and print alike.
    fn negated_nonzero(&self) -> Dec {
        if self.is_zero() {
            Dec::zero()
        } else {
            self.negated()
        }
    }

    /// The value as a `u64`, when it is an integer from 0 to `u64::MAX`.
    pub fn to_u64(&self) -> Option<u64> {
        if self.is_zero() {
            return Some(0);
        }
        if self.neg || self.exp < 0 {
            return None;
        }
        let mut v = 0u64;
        for &d in self.digits.iter().rev() {
            v = v.checked_mul(10)?.checked_add(u64::from(d))?;
        }
        for _ in 0..self.exp {
            v = v.checked_mul(10)?;
        }
        Some(v)
    }

    /// `self mod m`, from 0 to `m − 1`, for an integer `self` and `m ≥ 1`.
    pub fn rem_small(&self, m: u64) -> u64 {
        if m <= 1 || self.is_zero() {
            return 0;
        }
        let m = u128::from(m);
        let mut r = self
            .digits
            .iter()
            .rev()
            .fold(0u128, |r, &d| (r * 10 + u128::from(d)) % m);
        // An integer's exponent is at least zero; each step is one more factor of ten.
        for _ in 0..self.exp.max(0) {
            r = r * 10 % m;
        }
        let r = if self.neg && r != 0 { m - r } else { r };
        r as u64
    }

    /// `log10` of a positive value in units of 2^-64 decade ([`log10_q64`]), from its
    /// first 19 significant digits; `None` for zero or a negative value.
    pub fn log10_q64(&self) -> Option<i128> {
        if self.neg || self.is_zero() {
            return None;
        }
        let n = self.digits.len();
        let lead = n.min(19);
        let significand = self.digits[n - lead..]
            .iter()
            .rev()
            .fold(0u64, |s, &d| s * 10 + u64::from(d));
        log10_q64(significand, self.exp.saturating_add((n - lead) as i64))
    }
}

/// The leading digits a ratio estimate reads: a coefficient below 10^19 fits a u64.
const LEAD_DIGITS: usize = 19;

/// One decade of a log axis position, which counts in units of 2^-64 decade.
pub const DECADE: i128 = 1 << 64;
/// 10^18, the smallest significand of 19 digits.
const LEAD: u64 = 1_000_000_000_000_000_000;
const LEAD_LOG: u128 = crate::math::log10_q64(LEAD);

/// `log10(significand × 10^exponent)` in units of 2^-64 decade: the decade,
/// `floor(log10)`, exactly, plus `log10` of the first 19 significant digits measured
/// from 10^18 ([`crate::math::log10_q64`]) and kept below one decade. A power of ten gives
/// `decade × 2^64` exactly. The result never decreases as the value grows: each decade
/// starts above every position of the decade below it, and within a decade truncating
/// digits and the logarithm both keep their order. `None` for zero.
pub fn log10_q64(significand: u64, exponent: i64) -> Option<i128> {
    if significand == 0 {
        return None;
    }
    let mut lead = significand;
    let mut decade = i128::from(exponent) + 18;
    while lead >= 10 * LEAD {
        lead /= 10;
        decade += 1;
    }
    while lead < LEAD {
        lead *= 10;
        decade -= 1;
    }
    let within = (crate::math::log10_q64(lead) - LEAD_LOG).min(DECADE as u128 - 1);
    Some(decade * DECADE + within as i128)
}

fn normalise(neg: bool, mut digits: Vec<u8>, mut exp: i64) -> Dec {
    let low = digits.iter().take_while(|&&d| d == 0).count();
    digits.drain(..low);
    exp += low as i64;
    while digits.last() == Some(&0) {
        digits.pop();
    }
    if digits.is_empty() {
        return Dec::zero();
    }
    Dec { neg, digits, exp }
}

fn add_digits(a: &[u8], b: &[u8]) -> Vec<u8> {
    let n = a.len().max(b.len());
    let mut out = Vec::with_capacity(n + 1);
    let mut carry = 0u8;
    for i in 0..n {
        let s = a.get(i).copied().unwrap_or(0) + b.get(i).copied().unwrap_or(0) + carry;
        out.push(s % 10);
        carry = s / 10;
    }
    if carry > 0 {
        out.push(carry);
    }
    out
}

/// `a - b` for `a >= b`.
fn sub_digits(a: &[u8], b: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(a.len());
    let mut borrow = 0i8;
    for (i, &d) in a.iter().enumerate() {
        let mut v = d as i8 - b.get(i).copied().unwrap_or(0) as i8 - borrow;
        borrow = 0;
        if v < 0 {
            v += 10;
            borrow = 1;
        }
        out.push(v as u8);
    }
    out
}

fn cmp_digits(a: &[u8], b: &[u8]) -> core::cmp::Ordering {
    let len = |v: &[u8]| v.len() - v.iter().rev().take_while(|&&d| d == 0).count();
    let (la, lb) = (len(a), len(b));
    if la != lb {
        return la.cmp(&lb);
    }
    for i in (0..la).rev() {
        match a[i].cmp(&b[i]) {
            core::cmp::Ordering::Equal => continue,
            o => return o,
        }
    }
    core::cmp::Ordering::Equal
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sum(values: &[&str]) -> (Dec, u32) {
        let mut total = Dec::zero();
        let mut places = 0;
        for v in values {
            let w = Dec::parse(v).unwrap();
            places = places.max(w.places);
            total = total.add(&w.value);
        }
        (total, places)
    }

    #[test]
    fn sums_are_exact_and_keep_the_written_precision() {
        let (t, p) = sum(&["0.1", "0.2"]);
        assert_eq!(t.to_plain(p), "0.3");
        assert_eq!(t.to_f64(), 0.3);
        let (t, p) = sum(&["12.50", "3.2", "-0.70"]);
        assert_eq!(t.to_plain(p), "15.00");
        let (t, p) = sum(&["-2.40", "1.1"]);
        assert_eq!(t.to_plain(p), "-1.30");
        let (t, p) = sum(&["33.3", "33.3", "33.4"]);
        assert_eq!((t.to_plain(p).as_str(), t.to_f64()), ("100.0", 100.0));
        let (t, p) = sum(&["1.5", "-1.5"]);
        assert_eq!(t.to_plain(p), "0.0");
        let (t, p) = sum(&["-0.0"]);
        assert_eq!(t.to_plain(p), "0.0");
    }

    #[test]
    fn exponents_and_leading_zeros_read_as_written() {
        let (t, p) = sum(&["1.5e2", "15e-1", "007"]);
        assert_eq!(t.to_plain(p), "158.5");
        let (t, p) = sum(&["1e300", "1"]);
        assert_eq!(t.to_f64(), 1e300);
        assert_eq!(t.to_plain(p).len(), 301);
        let (t, p) = sum(&["5e-324"]);
        assert_eq!(t.to_f64(), f64::from_bits(1));
        assert_eq!(p, 324);
        for (values, plain) in [
            (&["-12.5", "0.25"][..], "-12.25"),
            (&["0.5"][..], "0.5"),
            (&["0"][..], "0"),
            (&["1e300"][..], ""),
        ] {
            let (t, p) = sum(values);
            assert_eq!(t.plain_len(p), t.to_plain(p).len() as u64, "{values:?}");
            if !plain.is_empty() {
                assert_eq!(t.to_plain(p), plain);
            }
        }
        let zero = Dec::parse("0e-99999999999999").unwrap();
        assert!(zero.value.is_zero());
        assert_eq!(zero.places, u32::MAX);
        for bad in ["", "-", "1.", ".5", "1e", "+1", "1,5", " 1"] {
            assert_eq!(Dec::parse(bad), None, "{bad}");
        }
    }

    fn log(text: &str) -> Option<i128> {
        Dec::parse(text)?.value.log10_q64()
    }

    #[test]
    fn powers_of_ten_have_exact_log_positions() {
        for (text, decade) in [
            ("1", 0),
            ("1000", 3),
            ("1e9", 9),
            ("100.000", 2),
            ("0.001", -3),
            ("0.0010", -3),
            ("10e-4", -3),
            ("1e-300", -300),
            ("1e308", 308),
        ] {
            assert_eq!(log(text), Some(decade * DECADE), "{text}");
        }
        for text in ["0", "-0", "0.000", "-1", "-0.001"] {
            assert_eq!(log(text), None, "{text}");
        }
        // The same number written three ways sits at one position.
        assert_eq!(log("2"), log("2.0"));
        assert_eq!(log("2"), log("20e-1"));
        assert_eq!(log("20"), log("2").map(|q| q + DECADE));
        assert_eq!(log("2"), log10_q64(2, 0));
        assert_eq!(log("0.005"), log10_q64(5, -3));
    }

    #[test]
    fn log_positions_never_decrease_across_decades() {
        let below = log("9.999999999999999999").unwrap();
        assert!(below < DECADE && below > DECADE - 64, "{below}");
        // Digits past the 19th are truncated, so they can only meet the next decade.
        assert!(log("9.99999999999999999999999").unwrap() < DECADE);
        assert_eq!(
            log10_q64(u64::MAX, 0),
            log10_q64(1_844_674_407_370_955_161, 1)
        );
        // Exact order: by decade, then by 19-digit significand.
        let key = |sig: u64, exp: i64| {
            let digits = sig.ilog10() as i64;
            (
                exp + digits,
                u128::from(sig) * 10u128.pow((18 - digits) as u32),
            )
        };
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut values: alloc::vec::Vec<(u64, i64)> = (0..5_000)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                let sig = (state >> (state % 40)).clamp(1, 9_999_999_999_999_999_999);
                (sig, (state % 41) as i64 - 20)
            })
            .collect();
        values.sort_by_key(|&(s, e)| key(s, e));
        for w in values.windows(2) {
            let (a, b) = (log10_q64(w[0].0, w[0].1), log10_q64(w[1].0, w[1].1));
            assert!(a <= b, "{:?} {:?}", w[0], w[1]);
        }
    }

    #[test]
    fn comparison_orders_exact_values() {
        use core::cmp::Ordering::{Equal, Greater, Less};
        let cmp = |a: &str, b: &str| {
            Dec::parse(a)
                .unwrap()
                .value
                .compare(&Dec::parse(b).unwrap().value)
        };
        for (a, b, order) in [
            ("1", "1.00", Equal),
            ("0", "-0.0", Equal),
            ("1.5e2", "150", Equal),
            ("1", "1.00000000000000001", Less),
            ("10", "9.99", Greater),
            ("0.1", "0.09", Greater),
            ("-2.40", "-2.4000001", Greater),
            ("-1", "0", Less),
            ("0", "0.001", Less),
            ("1e300", "1e-300", Greater),
            ("-1e300", "-1e-300", Less),
        ] {
            assert_eq!(cmp(a, b), order, "{a} vs {b}");
            assert_eq!(cmp(b, a), order.reverse(), "{b} vs {a}");
        }
    }

    #[test]
    fn subtraction_borrows_across_digits() {
        let (t, p) = sum(&["1000", "-0.001"]);
        assert_eq!(t.to_plain(p), "999.999");
        let (t, p) = sum(&["-1000", "0.001"]);
        assert_eq!(t.to_plain(p), "-999.999");
    }

    #[test]
    fn products_by_a_small_integer_are_exact() {
        let v = |t: &str| Dec::parse(t).unwrap().value;
        assert_eq!(
            v("1.005").mul_small(1000).compare(&v("1005")),
            core::cmp::Ordering::Equal
        );
        assert_eq!(
            v("-0.25").mul_small(4).compare(&v("-1")),
            core::cmp::Ordering::Equal
        );
        assert!(v("12.5").mul_small(0).is_zero());
        let big = v("99999999999999999999.9").mul_small(u64::MAX);
        assert_eq!(
            big.to_plain(1),
            "1844674407370955161498155325592629044838.5"
        );
    }

    #[test]
    fn ratios_round_half_up_from_the_exact_value() {
        let r = |a: &str, t: &str, n: u32| {
            Dec::parse(a)
                .unwrap()
                .value
                .ratio(&Dec::parse(t).unwrap().value, n)
        };
        // 1.005 / 10 is 0.1005 exactly; its binary64 ratio lies below the half.
        assert_eq!(r("1.005", "10", 1000), 101);
        assert_eq!(r("1", "16", 1000), 63);
        assert_eq!(r("1", "3", 36000), 12000);
        assert_eq!(r("2", "3", 36000), 24000);
        assert_eq!(r("1", "8", 1000), 125);
        assert_eq!(r("0.0004", "1", 1000), 0);
        assert_eq!(r("0.0005", "1", 1000), 1);
        assert_eq!(r("777.8", "1000", 36000), 28001);
        assert_eq!(r("1e-30", "1e30", 36000), 0);
        assert_eq!(r("1e30", "1e30", 36000), 36000);
        // Outside 0 < self < total, the ratio clamps.
        assert_eq!(r("0", "5", 1000), 0);
        assert_eq!(r("-1", "5", 1000), 0);
        assert_eq!(r("5", "0", 1000), 0);
        assert_eq!(r("6", "5", 1000), 1000);
    }

    #[test]
    fn shares_print_one_decimal_from_the_exact_ratio() {
        let share = |a: &str, t: &str| {
            Dec::parse(a)
                .unwrap()
                .value
                .share(&Dec::parse(t).unwrap().value)
        };
        assert_eq!(share("1.005", "10"), "10.1%");
        assert_eq!(share("777.8", "1000"), "77.8%");
        assert_eq!(share("1", "3"), "33.3%");
        assert_eq!(share("2", "3"), "66.7%");
        assert_eq!(share("5", "5"), "100.0%");
        assert_eq!(share("0.0004", "1"), "<0.1%");
        assert_eq!(share("0.0005", "1"), "0.1%");
        assert_eq!(share("0", "1"), "0.0%");
        assert_eq!(share("0.00", "1"), "0.0%");
    }

    /// `floor(n × a / total + 1/2)` by binary search over exact products: one product per
    /// bit of `n`, independent of the estimate.
    fn searched(a: &Dec, total: &Dec, n: u32) -> u32 {
        use core::cmp::Ordering;
        if a.is_negative() || a.is_zero() || total.is_negative() || total.is_zero() {
            return 0;
        }
        if a.compare(total) != Ordering::Less {
            return n;
        }
        let scaled = a.mul_small(u64::from(n));
        let (mut lo, mut hi) = (0u64, u64::from(n));
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if total.mul_small(mid).compare(&scaled) == Ordering::Greater {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        let rest = scaled.add(&total.mul_small(lo).negated());
        (if rest.mul_small(2).compare(total) == Ordering::Less {
            lo
        } else {
            lo + 1
        }) as u32
    }

    fn dec(t: &str) -> Dec {
        Dec::parse(t).unwrap().value
    }

    /// A decimal of `len` pseudo-random digits, the first and last nonzero, times 10^exp.
    fn random(seed: &mut u64, len: usize, exp: i64) -> Dec {
        let mut digit = |nonzero: bool| {
            *seed ^= *seed << 13;
            *seed ^= *seed >> 7;
            *seed ^= *seed << 17;
            let d = (*seed % 10) as u8;
            if nonzero && d == 0 {
                1
            } else {
                d
            }
        };
        let digits: Vec<u8> = (0..len).map(|i| digit(i == 0 || i + 1 == len)).collect();
        Dec {
            neg: false,
            digits,
            exp,
        }
    }

    const UNITS: [u32; 6] = [1, 7, 1_000, 36_000, 1_000_000_000, u32::MAX];

    #[test]
    fn ratios_match_an_exact_search() {
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        for round in 0..4_000 {
            let len_a = 1 + round % 45;
            let len_b = 1 + (round * 7) % 45;
            let a = random(&mut seed, len_a, (round as i64 % 13) - 6);
            let b = random(&mut seed, len_b, (round as i64 % 11) - 5);
            let (a, total) = if a.compare(&b).is_le() {
                (a.clone(), b.add(&a))
            } else {
                (b.clone(), a.add(&b))
            };
            for n in UNITS {
                assert_eq!(
                    a.ratio(&total, n),
                    searched(&a, &total, n),
                    "{a:?} {total:?} {n}"
                );
            }
        }
    }

    /// Ratios exactly at a half, and a digit beyond 19 above or below it, need the exact
    /// remainder; they still round half up from the exact value.
    #[test]
    fn ratios_at_a_half_round_from_the_exact_remainder() {
        // Unit and a long factor that cuts every value past 19 digits.
        let long = dec("1234567890123456789012345678901.7");
        let tiny = dec("1e-60");
        for n in UNITS {
            for j in [0u64, 1, 2, u64::from(n / 3), u64::from(n) - 1] {
                if j >= u64::from(n) {
                    continue;
                }
                // `n × a / total` is `j + 1/2` exactly.
                let total = long.mul_small(2 * u64::from(n));
                let a = long.mul_small(2 * j + 1);
                for a in [a.add(&tiny.negated()), a.clone(), a.add(&tiny)] {
                    let q = a.ratio(&total, n);
                    assert_eq!(q, searched(&a, &total, n), "{n} {j}");
                }
                assert_eq!(a.ratio(&total, n), (j + 1) as u32);
                assert!(a.ratio_estimate(&total, n).is_err(), "{n} {j}");
            }
        }
    }

    /// Floor and ceiling quotients by `c × 10^s` against an exact search, and the integer
    /// helpers a histogram's lattice needs.
    #[test]
    fn quotients_round_toward_the_floor_and_the_ceiling_exactly() {
        let q = |v: &str, c: u64, s: i64| {
            let d = dec(v);
            (d.div_floor(c, s).to_plain(0), d.div_ceil(c, s).to_plain(0))
        };
        assert_eq!(q("100", 25, 0), (String::from("4"), String::from("4")));
        assert_eq!(q("99.99", 25, 0), (String::from("3"), String::from("4")));
        assert_eq!(q("-0.01", 25, 0), (String::from("-1"), String::from("0")));
        assert_eq!(q("-50", 25, 0), (String::from("-2"), String::from("-2")));
        assert_eq!(q("0", 7, 0), (String::from("0"), String::from("0")));
        assert_eq!(q("0.75", 25, -2), (String::from("3"), String::from("3")));
        assert_eq!(
            q("0.7500000000000000000001", 25, -2),
            (String::from("3"), String::from("4"))
        );
        assert_eq!(q("1e300", 1, -300).0.len(), 601);
        assert_eq!(q("1e-300", 1, 300), (String::from("0"), String::from("1")));
        assert_eq!(
            q("-1e-300", 1, 300),
            (String::from("-1"), String::from("0"))
        );
        assert_eq!(
            q("12345", u64::MAX, 0),
            (String::from("0"), String::from("1"))
        );
        // On random values: q × step ≤ v < (q + 1) × step for the floor, and
        // (q − 1) × step < v ≤ q × step for the ceiling.
        let times = |q: &Dec, step: &Dec| {
            let n = q.negated_nonzero();
            match q.is_negative() {
                true => step.mul_small(n.to_u64().unwrap()).negated_nonzero(),
                false => step.mul_small(q.to_u64().unwrap()),
            }
        };
        let mut seed = 0x517c_c1b7_2722_0a95u64;
        for round in 0..2_000 {
            let v = random(&mut seed, 1 + round % 10, (round as i64 % 13) - 8);
            let v = if round % 3 == 0 { v.negated() } else { v };
            let c = 1 + (seed % 1_000_000);
            let s = (round as i64 % 9) - 4;
            let step = Dec::parse(&alloc::format!("{c}e{s}")).unwrap().value;
            let lo = times(&v.div_floor(c, s), &step);
            assert!(lo.compare(&v).is_le(), "{v:?} {c} {s}");
            assert!(v.compare(&lo.add(&step)).is_lt(), "{v:?} {c} {s}");
            let hi = times(&v.div_ceil(c, s), &step);
            assert!(hi.compare(&v).is_ge(), "{v:?} {c} {s}");
            assert!(hi.sub(&step).compare(&v).is_lt(), "{v:?} {c} {s}");
        }
        assert_eq!(dec("120").to_u64(), Some(120));
        assert_eq!(dec("18446744073709551615").to_u64(), Some(u64::MAX));
        assert_eq!(dec("18446744073709551616").to_u64(), None);
        assert_eq!(dec("1.5").to_u64(), None);
        assert_eq!(dec("-3").to_u64(), None);
        assert_eq!(dec("1e40").rem_small(1000), 0);
        assert_eq!(dec("12345").rem_small(1000), 345);
        assert_eq!(dec("-7").rem_small(1000), 993);
        assert_eq!(
            dec("0.25").scaled(2).compare(&dec("25")),
            core::cmp::Ordering::Equal
        );
        assert_eq!(dec("2.50").small_parts(), Some((25, -1)));
        assert_eq!(dec("12345678901234567891").small_parts(), None);
        assert_eq!(
            dec("1234567890123456789").small_parts(),
            Some((1234567890123456789, 0))
        );
    }

    /// Values of at most 19 significant digits are read whole, so their leading digits
    /// always decide the ratio; so do stacks whose sums span 630 digits, unless the ratio
    /// lies within `2n × 10^-18` of a half.
    #[test]
    fn leading_digits_decide_ratios_without_reading_the_rest() {
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        for round in 0..4_000 {
            let a = random(&mut seed, 1 + round % 19, (round as i64 % 9) - 4);
            let b = random(&mut seed, 1 + (round * 5) % 19, (round as i64 % 7) - 3);
            let total = a.add(&b);
            if total.digits.len() > LEAD_DIGITS {
                continue;
            }
            for n in UNITS {
                if a.compare(&total).is_lt() {
                    assert_eq!(a.ratio_estimate(&total, n), Ok(searched(&a, &total, n)));
                }
            }
        }
        let parts = ["1e307", "1e-323"].repeat(4);
        let mut sums = Vec::new();
        let mut sum = Dec::zero();
        for p in &parts {
            sum = sum.add(&dec(p));
            sums.push(sum.clone());
        }
        assert_eq!(sum.digits.len(), 631);
        for (p, end) in parts.iter().zip(&sums[..7]) {
            for d in [dec(p), end.clone()] {
                assert_eq!(
                    d.ratio_estimate(&sum, 1_000_000_000),
                    Ok(searched(&d, &sum, 1_000_000_000))
                );
                assert_eq!(d.ratio_estimate(&sum, 1_000), Ok(searched(&d, &sum, 1_000)));
            }
        }
    }
}
