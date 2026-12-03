//! Arc charts: one ring of slices, one per row (specs/chart.md#arcs).
//!
//! Resolving checks every slice's value, series and tone, then computes the total, each
//! share and each angle from the values as written with exact decimal arithmetic, so the
//! angles sum to exactly one turn and a share never rounds the wrong way at a half.
//! Layout sizes the ring from the width, keeps each label in its slice when it fits and
//! moves it to a column beside the ring otherwise, and draws leaders that cross neither
//! the ring nor each other.

use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

use super::decimal::Dec;
use super::json;
use super::layout::{font_sizes, legend, LegendItem, Measure};
use super::resolve::{self, E_SERIES, E_VALUE, MAX_DRAWN_TEXT_BYTES};
use super::spec::{ArcSpec, Cell, E_SPEC};
use crate::diag::{Diagnostics, Severity};
use crate::fuel::Fuel;
use crate::geometry::gantt::TextGeom;
use crate::math::{clamp, max, min, round, sin_cos_deg, sqrt};
use crate::numfmt::push_num;
use crate::options::RenderOptions;
use crate::text::{self, LabelLayout};
use crate::RenderError;

/// Hundredths of a degree in a full turn.
pub const TURN: u32 = 36_000;

/// Margin around the chart.
const PAD: f64 = 8.0;
/// Clearance a label keeps from its slice's edges, and a centre text from the hole.
const CLEAR: f64 = 2.0;
/// Vertical gap between labels in one column.
const COLUMN_GAP: f64 = 2.0;
/// A leader starts this far outside the ring and turns this far out.
const LEADER_START: f64 = 2.0;
const ELBOW: f64 = 8.0;
/// The least height between neighbouring elbows of one column, and how much further out
/// an elbow may move to keep it.
const ELBOW_GAP: f64 = 3.0;
const ELBOW_REACH: f64 = 24.0;
/// The innermost leader lane, beyond the ring, and the spacing of lanes.
const LANE: f64 = 10.0;
const LANE_STEP: f64 = 3.0;
/// Where a leader ends before its label, beyond the outermost lane.
const LEADER_END: f64 = 2.0;
const LABEL_START: f64 = 4.0;
/// Stroke width of the halo behind an inside label.
pub const HALO: f64 = 3.0;
/// Step of the search for the centre text's wrap width.
const CENTRE_STEP: f64 = 4.0;

/// One slice, in drawing order.
#[derive(Clone, Debug, PartialEq)]
pub struct Slice {
    pub row: usize,
    /// Index into [`ArcData::series`].
    pub series: usize,
    /// The value as written.
    pub value: Rc<str>,
    /// `77.8%`, from the exact ratio.
    pub share: String,
    /// Hundredths of a degree, clockwise from 12 o'clock.
    pub start: u32,
    pub end: u32,
    pub label: Option<String>,
    pub neutral: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArcData {
    /// Slices in series order, which is drawing order.
    pub slices: Vec<Slice>,
    pub series: Vec<Rc<str>>,
    /// The exact sum of the values, as printed.
    pub total: String,
}

struct Ctx<'a> {
    positions: json::Positions<'a>,
    diags: &'a mut Diagnostics,
}

impl Ctx<'_> {
    fn error(&mut self, code: &'static str, at: (usize, usize), message: String) {
        self.diags.emit_lazy(Severity::Error, code, || {
            (self.positions.span(at.0, at.1), message)
        });
    }
}

fn cell_text(c: &Cell) -> Option<&str> {
    match c {
        Cell::Null => None,
        Cell::Str(s) | Cell::Num(s) => Some(s),
    }
}

/// A linear value ([`resolve`] reads axis values by the same rule): a finite binary64
/// number lexeme or decimal string that does not underflow to zero.
pub(super) fn linear(text: &str, is_number: bool) -> Option<Dec> {
    let v = if is_number {
        text.parse::<f64>().ok().filter(|v| v.is_finite())
    } else {
        resolve::decimal(text)
    }?;
    let significant = text
        .split(['e', 'E'])
        .next()
        .unwrap_or("")
        .bytes()
        .any(|b| matches!(b, b'1'..=b'9'));
    if v == 0.0 && significant {
        return None;
    }
    Dec::parse(text).map(|w| w.value)
}

/// Charges the mark and every row before resolving: one fuel unit for the mark, two per
/// row, one for its slice and one for its sum and shares, and the drawn text of each
/// slice (specs/chart.md#limits). Returns the drawn text's bytes so far.
fn charge(spec: &ArcSpec, fuel: &mut Fuel) -> Result<usize, RenderError> {
    let m = &spec.mark;
    let len = |row: &super::spec::Row, field: &str| {
        row.get(field)
            .and_then(|(c, ..)| cell_text(c))
            .map_or(0, str::len)
    };
    fuel.burn(1)
        .map_err(|_| RenderError::TooLarge { what: "fuel" })?;
    let mut bytes = 0usize;
    for row in &spec.data {
        fuel.burn(2)
            .map_err(|_| RenderError::TooLarge { what: "fuel" })?;
        let label = m.label.as_deref().map_or(0, |f| len(row, f));
        bytes = bytes
            .saturating_add(len(row, &m.theta).saturating_mul(2))
            .saturating_add(len(row, &m.series).saturating_mul(2))
            .saturating_add(label);
        if bytes > MAX_DRAWN_TEXT_BYTES {
            return Err(RenderError::TooLarge { what: "chart text" });
        }
    }
    Ok(bytes)
}

/// Resolves an arc chart's rows to slices. `Ok(None)` means errors went to `diags`.
pub fn resolve(
    src: &str,
    spec: &ArcSpec,
    diags: &mut Diagnostics,
    fuel: &mut Fuel,
) -> Result<Option<ArcData>, RenderError> {
    let bytes = charge(spec, fuel)?;
    let mut cx = Ctx {
        positions: json::Positions::new(src),
        diags,
    };
    let m = &spec.mark;
    let at_mark = (m.start, m.end);

    // Every field the arc names must exist in some row.
    let mut named = alloc::vec![("theta", m.theta.as_str()), ("series", m.series.as_str())];
    if let Some(f) = &m.label {
        named.push(("label", f));
    }
    if let Some(f) = &m.tone {
        named.push(("tone", f));
    }
    for (member, f) in named {
        if !spec.data.iter().any(|r| r.get(f).is_some()) {
            let hint = if member == "tone" {
                "; on an arc, `tone` names a field whose cells are \"series\" or \"neutral\""
            } else {
                ""
            };
            cx.error(
                E_SPEC,
                at_mark,
                alloc::format!(
                    "`/marks/0/{}`: no row has the field `{}`{}",
                    member,
                    crate::diag::excerpt(f),
                    hint
                ),
            );
        }
    }
    if cx.diags.has_errors() {
        return Ok(None);
    }

    let mut series: Vec<Rc<str>> = Vec::new();
    let explicit = spec.series_domain.is_some();
    for l in spec.series_domain.iter().flatten() {
        if !series.iter().any(|s| s.as_ref() == l.text) {
            series.push(Rc::from(l.text.as_str()));
        }
    }
    let path =
        |row: usize, field: &str| super::spec::child(&alloc::format!("/data/{}", row), field);

    struct Raw {
        row: usize,
        series: usize,
        value: Rc<str>,
        dec: Dec,
        places: u32,
        label: Option<String>,
        neutral: bool,
    }
    let mut raws: Vec<Raw> = Vec::new();
    let mut taken: Vec<bool> = alloc::vec![false; series.len()];
    for (i, row) in spec.data.iter().enumerate() {
        let at_row = (row.start, row.end);
        // The value: a linear value above zero.
        let value = match row.get(&m.theta) {
            None => {
                cx.error(
                    E_VALUE,
                    at_row,
                    alloc::format!(
                        "`/data/{}`: a slice needs a value in `{}`",
                        i,
                        crate::diag::excerpt(&m.theta)
                    ),
                );
                None
            }
            Some((c, s, e)) => {
                let read = match c {
                    Cell::Null => None,
                    Cell::Str(t) => Some((t.as_str(), false)),
                    Cell::Num(t) => Some((t.as_str(), true)),
                };
                let text = read.map_or("null", |(t, _)| t);
                match read.and_then(|(t, n)| linear(t, n)) {
                    Some(d) if !d.is_zero() && !d.is_negative() => Some((Rc::<str>::from(text), d)),
                    Some(_) => {
                        cx.error(
                            E_VALUE,
                            (s, e),
                            alloc::format!(
                                "`{}`: a slice needs a value above zero, found \"{}\"",
                                path(i, &m.theta),
                                crate::diag::excerpt(text)
                            ),
                        );
                        None
                    }
                    None if read.is_none() => {
                        cx.error(
                            E_VALUE,
                            (s, e),
                            alloc::format!(
                                "`{}`: a slice needs a value above zero, found null",
                                path(i, &m.theta)
                            ),
                        );
                        None
                    }
                    None => {
                        cx.error(
                            E_VALUE,
                            (s, e),
                            alloc::format!(
                                "`{}`: expected a finite binary64 number or decimal string without underflow such as \"12.5\", found \"{}\"",
                                path(i, &m.theta),
                                crate::diag::excerpt(text)
                            ),
                        );
                        None
                    }
                }
            }
        };
        let places = value
            .as_ref()
            .and_then(|(t, _)| Dec::parse(t))
            .map_or(0, |w| w.places);
        // The series: present, inside an authored domain, and taken once.
        let named = match row.get(&m.series) {
            Some((c, s, e)) => match cell_text(c) {
                Some(t) => Some((t, s, e)),
                None => {
                    cx.error(
                        E_VALUE,
                        (s, e),
                        alloc::format!(
                            "`{}`: a slice needs a series, found null",
                            path(i, &m.series)
                        ),
                    );
                    None
                }
            },
            None => {
                cx.error(
                    E_VALUE,
                    at_row,
                    alloc::format!(
                        "`/data/{}`: a slice needs a series in `{}`",
                        i,
                        crate::diag::excerpt(&m.series)
                    ),
                );
                None
            }
        };
        let mut index = None;
        if let Some((name, s, e)) = named {
            match series.iter().position(|n| n.as_ref() == name) {
                Some(k) if taken[k] => cx.error(
                    E_VALUE,
                    (s, e),
                    alloc::format!(
                        "`{}`: series \"{}\" already has a slice",
                        path(i, &m.series),
                        crate::diag::excerpt(name)
                    ),
                ),
                Some(k) => index = Some(k),
                None if explicit => cx.error(
                    E_VALUE,
                    (s, e),
                    alloc::format!(
                        "`{}`: series \"{}\" is not in `/series/domain`",
                        path(i, &m.series),
                        crate::diag::excerpt(name)
                    ),
                ),
                None => {
                    series.push(Rc::from(name));
                    taken.push(false);
                    index = Some(series.len() - 1);
                }
            }
            if let Some(k) = index {
                taken[k] = true;
            }
        }
        // The tone: "series" unless the cell says "neutral".
        let mut neutral = false;
        if let Some(f) = &m.tone {
            if let Some((c, s, e)) = row.get(f) {
                match c {
                    Cell::Null => {}
                    Cell::Str(t) if t == "series" => {}
                    Cell::Str(t) if t == "neutral" => neutral = true,
                    other => cx.error(
                        E_VALUE,
                        (s, e),
                        alloc::format!(
                            "`{}`: expected \"series\" or \"neutral\", found \"{}\"",
                            path(i, f),
                            crate::diag::excerpt(cell_text(other).unwrap_or(""))
                        ),
                    ),
                }
            }
        }
        let label = m.label.as_ref().and_then(|f| {
            row.get(f)
                .and_then(|(c, ..)| cell_text(c))
                .map(String::from)
        });
        if let (Some((text, dec)), Some(k)) = (value, index) {
            raws.push(Raw {
                row: i,
                series: k,
                value: text,
                dec,
                places,
                label,
                neutral,
            });
        }
    }
    if series.len() > super::MAX_SERIES {
        cx.error(
            E_SERIES,
            at_mark,
            alloc::format!(
                "{} series, but the categorical palette has {} colours: fold the smallest into \"Other\" or split the chart",
                series.len(),
                super::MAX_SERIES
            ),
        );
    }
    if cx.diags.has_errors() {
        return Ok(None);
    }

    raws.sort_by_key(|r| r.series);
    let mut total = Dec::zero();
    let mut places = 0;
    for r in &raws {
        total = total.add(&r.dec);
        places = places.max(r.places);
    }
    // The total is drawn in plain decimal notation, so its length counts once toward the
    // drawn-text limit, before its text is built (specs/chart.md#limits).
    if total.plain_len(places) > MAX_DRAWN_TEXT_BYTES.saturating_sub(bytes) as u64 {
        return Err(RenderError::TooLarge { what: "chart text" });
    }
    // The largest slice, the first in series order among equal values, takes the rest.
    let mut largest = 0;
    for (i, r) in raws.iter().enumerate() {
        if r.dec.compare(&raws[largest].dec) == core::cmp::Ordering::Greater {
            largest = i;
        }
    }
    let spans: Vec<u32> = raws
        .iter()
        .map(|r| (r.dec.ratio(&total, u64::from(TURN)) as u32).max(1))
        .collect();
    let rest: u32 = spans
        .iter()
        .enumerate()
        .filter(|&(i, _)| i != largest)
        .map(|(_, s)| *s)
        .sum();
    let mut slices = Vec::with_capacity(raws.len());
    let mut at = 0u32;
    for (i, r) in raws.into_iter().enumerate() {
        let span = if i == largest { TURN - rest } else { spans[i] };
        let tenths = r.dec.ratio(&total, 1_000);
        let share = if tenths == 0 {
            String::from("<0.1%")
        } else {
            alloc::format!("{}.{}%", tenths / 10, tenths % 10)
        };
        slices.push(Slice {
            row: r.row,
            series: r.series,
            value: r.value,
            share,
            start: at,
            end: at + span,
            label: r.label,
            neutral: r.neutral,
        });
        at += span;
    }
    Ok(Some(ArcData {
        slices,
        series,
        total: total.to_plain(places),
    }))
}

/// A slice's drawn parts, in chart coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct SliceGeom {
    /// The slice outline in SVG path syntax.
    pub d: String,
    pub label: Option<TextGeom>,
    /// The label sits inside its slice, with a halo.
    pub inside: bool,
    /// The leader from the slice to a column label, in SVG path syntax.
    pub leader: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArcGeometry {
    pub width: f64,
    pub height: f64,
    pub font_size: f64,
    pub small: f64,
    /// The ring's centre, outer radius and hole radius.
    pub cx: f64,
    pub cy: f64,
    pub r: f64,
    pub hole: f64,
    pub legend: Vec<LegendItem>,
    /// Parallel to [`ArcData::slices`].
    pub slices: Vec<SliceGeom>,
    pub centre: Option<TextGeom>,
    pub centre_inside: bool,
}

/// The point at `radius` and `deg` clockwise from 12 o'clock, around the origin.
fn polar(radius: f64, deg: f64) -> (f64, f64) {
    let (s, c) = sin_cos_deg(deg);
    (radius * s, -radius * c)
}

fn deg(units: u32) -> f64 {
    f64::from(units) / 100.0
}

/// The slice from `a0` to `a1` (clockwise, in hundredths) as a region around the centre.
struct Sector {
    a0: u32,
    a1: u32,
    u0: (f64, f64),
    u1: (f64, f64),
}

impl Sector {
    fn new(a0: u32, a1: u32) -> Sector {
        Sector {
            a0,
            a1,
            u0: polar(1.0, deg(a0)),
            u1: polar(1.0, deg(a1)),
        }
    }

    fn span(&self) -> u32 {
        self.a1 - self.a0
    }

    /// Whether the point `p` lies in the sector.
    fn holds(&self, p: (f64, f64)) -> bool {
        // Screen coordinates: clockwise from 12 o'clock is a positive cross product here.
        let cross = |a: (f64, f64), b: (f64, f64)| a.0 * b.1 - a.1 * b.0;
        if self.span() >= TURN {
            true
        } else if self.span() <= TURN / 2 {
            cross(self.u0, p) >= 0.0 && cross(p, self.u1) >= 0.0
        } else {
            !(cross(self.u1, p) > 0.0 && cross(p, self.u0) > 0.0)
        }
    }
}

/// Where the centre of a `w × h` box sits at angle `a` and `radius`, if the box grown by
/// [`CLEAR`] lies inside the ring between `hole` and `r` and inside `sector`.
fn fits(
    w: f64,
    h: f64,
    a: f64,
    radius: f64,
    sector: &Sector,
    r: f64,
    hole: f64,
) -> Option<(f64, f64)> {
    let (x, y) = polar(radius, a);
    let (x0, x1) = (x - w / 2.0 - CLEAR, x + w / 2.0 + CLEAR);
    let (y0, y1) = (y - h / 2.0 - CLEAR, y + h / 2.0 + CLEAR);
    let corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    if corners.iter().any(|&(px, py)| px * px + py * py > r * r) {
        return None;
    }
    // The box's nearest point to the centre must clear the hole, and a pie's box must
    // not hold the centre, where every slice meets.
    let nx = clamp(0.0, x0, x1);
    let ny = clamp(0.0, y0, y1);
    if nx * nx + ny * ny < hole * hole || (hole == 0.0 && nx == 0.0 && ny == 0.0) {
        return None;
    }
    if !corners.iter().all(|&p| sector.holds(p)) {
        return None;
    }
    // A sector wider than a half turn is not convex: every corner must also lie within a
    // quarter turn of `a`, so the box cannot reach round to the gap.
    if sector.span() > TURN / 2 && sector.span() < TURN {
        let u = polar(1.0, a);
        if corners.iter().any(|&(px, py)| px * u.0 + py * u.1 <= 0.0) {
            return None;
        }
    }
    Some((x, y))
}

/// Angle step of the search for a label's place in its slice, in hundredths.
const SEARCH_STEP: u32 = 50;

/// Where a label of `w × h` sits inside its slice (specs/chart.md#geometry): at the middle
/// angle, else at the nearest angle in [`SEARCH_STEP`]s, after the middle first, where its
/// box grown by [`CLEAR`] fits. `None` when no angle fits.
fn inside_at(w: f64, h: f64, sector: &Sector, r: f64, hole: f64, inner: f64) -> Option<(f64, f64)> {
    let radius = r * max(0.62, (1.0 + inner) / 2.0);
    // Twice the middle angle, in hundredths, so a slice of odd span keeps its exact middle.
    let mid2 = sector.a0 + sector.a1;
    let steps = sector.span() / SEARCH_STEP / 2;
    for k in 0..=steps {
        for sign in [1i64, -1] {
            if k == 0 && sign < 0 {
                continue;
            }
            let a2 = i64::from(mid2) + sign * 2 * i64::from(k * SEARCH_STEP);
            if a2 <= 2 * i64::from(sector.a0) || a2 >= 2 * i64::from(sector.a1) {
                continue;
            }
            if let Some(p) = fits(w, h, a2 as f64 / 200.0, radius, sector, r, hole) {
                return Some(p);
            }
        }
    }
    None
}

fn pt(d: &mut String, cmd: char, x: f64, y: f64) {
    d.push(cmd);
    push_num(d, x);
    d.push(' ');
    push_num(d, y);
}

fn arc_to(d: &mut String, radius: f64, large: bool, clockwise: bool, x: f64, y: f64) {
    d.push('A');
    push_num(d, radius);
    d.push(' ');
    push_num(d, radius);
    d.push_str(if large { " 0 1 " } else { " 0 0 " });
    d.push_str(if clockwise { "1 " } else { "0 " });
    push_num(d, x);
    d.push(' ');
    push_num(d, y);
}

/// A slice outline: an annular sector, or a pie sector without a hole. A slice of the
/// whole turn draws as two half circles each way, since one SVG arc cannot close a circle.
fn slice_path(cx: f64, cy: f64, r: f64, hole: f64, a0: u32, a1: u32) -> String {
    let mut d = String::new();
    let at = |radius: f64, units: u32| {
        let (x, y) = polar(radius, deg(units));
        (cx + x, cy + y)
    };
    if a1 - a0 >= TURN {
        for (radius, clockwise) in [(r, true), (hole, false)] {
            if radius <= 0.0 {
                continue;
            }
            pt(&mut d, 'M', cx, cy - radius);
            arc_to(&mut d, radius, true, clockwise, cx, cy + radius);
            arc_to(&mut d, radius, true, clockwise, cx, cy - radius);
            d.push('Z');
        }
        return d;
    }
    let large = a1 - a0 > TURN / 2;
    let (o0, o1) = (at(r, a0), at(r, a1));
    if hole > 0.0 {
        let (i0, i1) = (at(hole, a0), at(hole, a1));
        pt(&mut d, 'M', o0.0, o0.1);
        arc_to(&mut d, r, large, true, o1.0, o1.1);
        pt(&mut d, 'L', i1.0, i1.1);
        arc_to(&mut d, hole, large, false, i0.0, i0.1);
    } else {
        pt(&mut d, 'M', cx, cy);
        pt(&mut d, 'L', o0.0, o0.1);
        arc_to(&mut d, r, large, true, o1.0, o1.1);
    }
    d.push('Z');
    d
}

/// A label in a side column, in coordinates around the ring's centre.
struct Placed {
    slice: usize,
    /// +1 right of the ring, -1 left.
    side: f64,
    /// Top-to-bottom position in its column, and the column's size.
    index: usize,
    count: usize,
    /// The leader's elbow, and the label's centre height.
    elbow: (f64, f64),
    y: f64,
}

/// The widest label and the label count of each column, right then left.
fn columns(
    outside: &[bool],
    slices: &[Slice],
    labels: &[Option<LabelLayout>],
) -> [(f64, usize); 2] {
    let mut out = [(0.0f64, 0usize); 2];
    for (i, s) in slices.iter().enumerate() {
        if !outside[i] {
            continue;
        }
        let Some(l) = &labels[i] else { continue };
        let k = usize::from(s.start + (s.end - s.start) / 2 >= TURN / 2);
        out[k].0 = max(out[k].0, l.width);
        out[k].1 += 1;
    }
    out
}

/// The leader elbows of one column, top to bottom, for labels at `angles` (degrees). An
/// elbow sits [`ELBOW`] beyond the ring, and moves further out along its radius until it
/// sits [`ELBOW_GAP`] from its neighbour in height: an elbow below 3 or 9 o'clock moves
/// away from the one above it, and one above moves away from the one below. An elbow
/// moves at most [`ELBOW_REACH`] further, and never past the column's first lane, so its
/// horizontal segment still runs outward.
fn elbows(r: f64, angles: &[f64]) -> Vec<(f64, f64)> {
    let trig: Vec<(f64, f64)> = angles.iter().map(|&a| sin_cos_deg(a)).collect();
    let mut radius = alloc::vec![r + ELBOW; angles.len()];
    let y = |radius: f64, (_, c): (f64, f64)| -radius * c;
    let most = |(s, _): (f64, f64)| {
        let far = r + ELBOW + ELBOW_REACH;
        if s == 0.0 {
            far
        } else {
            max(r + ELBOW, min(far, (r + LANE - 1.0) / s.abs()))
        }
    };
    // Below the middle, moving out moves down: push each elbow below its upper neighbour.
    for j in 1..angles.len() {
        let (_, c) = trig[j];
        let need = y(radius[j - 1], trig[j - 1]) + ELBOW_GAP;
        if c < 0.0 && y(radius[j], trig[j]) < need {
            radius[j] = max(radius[j], min(need / -c, most(trig[j])));
        }
    }
    // Above the middle, moving out moves up: push each elbow above its lower neighbour.
    for j in (0..angles.len().saturating_sub(1)).rev() {
        let (_, c) = trig[j];
        let need = y(radius[j + 1], trig[j + 1]) - ELBOW_GAP;
        if c > 0.0 && y(radius[j], trig[j]) > need {
            radius[j] = max(radius[j], min(-need / c, most(trig[j])));
        }
    }
    angles
        .iter()
        .zip(&radius)
        .map(|(&a, &rad)| polar(rad, a))
        .collect()
}

/// How far a column reaches beyond the ring: its lanes, the gap before its labels and the
/// widest label.
fn reach(widest: f64, count: usize) -> f64 {
    if count == 0 {
        return 0.0;
    }
    LANE + LANE_STEP * (count - 1) as f64 + LABEL_START + widest
}

/// Lays out an arc chart (specs/chart.md#geometry).
pub fn layout(
    spec: &ArcSpec,
    data: &ArcData,
    opts: &RenderOptions,
    diags: &mut Diagnostics,
) -> ArcGeometry {
    let (base, small) = font_sizes(opts);
    let width = max(opts.target_width, 240.0);
    let tolerance = text::width_tolerance(opts.font);
    let mut ms = Measure {
        size: small,
        tolerance,
        diags,
    };
    let entries: Vec<(usize, &str)> = if spec.legend == Some(false) {
        Vec::new()
    } else {
        data.slices
            .iter()
            .map(|s| {
                (
                    s.series,
                    data.series.get(s.series).map_or("", AsRef::as_ref),
                )
            })
            .collect()
    };
    let (legend_items, top) = legend(&mut ms, &entries, width);

    let wrap = clamp(0.22 * width, 48.0, 140.0);
    let labels: Vec<Option<LabelLayout>> = data
        .slices
        .iter()
        .map(|s| s.label.as_deref().map(|l| ms.text(l, wrap)))
        .collect();
    let n = data.slices.len();
    let inner = spec.mark.inner;
    let preferred = clamp(round(0.45 * width), 120.0, 320.0);

    // Columns take width from the ring, which can push another label out of its slice:
    // repeat until no further label leaves.
    let sectors: Vec<Sector> = data
        .slices
        .iter()
        .map(|s| Sector::new(s.start, s.end))
        .collect();
    let mut outside = alloc::vec![false; n];
    let mut r;
    let (mut right, mut left);
    loop {
        let cols = columns(&outside, &data.slices, &labels);
        right = reach(cols[0].0, cols[0].1);
        left = reach(cols[1].0, cols[1].1);
        r = max(min(preferred, width - 2.0 * PAD - left - right) / 2.0, 16.0);
        let hole = inner * r;
        let mut moved = false;
        for (i, sector) in sectors.iter().enumerate() {
            let Some(l) = &labels[i] else { continue };
            if !outside[i] && inside_at(l.width, l.height, sector, r, hole, inner).is_none() {
                outside[i] = true;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    let hole = inner * r;

    // Column labels, in coordinates around the ring's centre.
    let mut placed: Vec<Placed> = Vec::new();
    for (k, side) in [(0usize, 1.0f64), (1, -1.0)] {
        let mid = |i: usize| data.slices[i].start + (data.slices[i].end - data.slices[i].start) / 2;
        let mut members: Vec<usize> = (0..n)
            .filter(|&i| outside[i] && labels[i].is_some() && usize::from(mid(i) >= TURN / 2) == k)
            .collect();
        // Top to bottom: clockwise on the right, counter-clockwise on the left.
        if side > 0.0 {
            members.sort_by_key(|&i| mid(i));
        } else {
            members.sort_by_key(|&i| core::cmp::Reverse(mid(i)));
        }
        let angles: Vec<f64> = members
            .iter()
            .map(|&i| {
                deg(data.slices[i].start) + deg(data.slices[i].end - data.slices[i].start) / 2.0
            })
            .collect();
        let elbows = elbows(r, &angles);
        let count = members.len();
        let mut floor = f64::NEG_INFINITY;
        for (index, &i) in members.iter().enumerate() {
            let h = labels[i].as_ref().map_or(0.0, |l| l.height);
            let elbow = elbows[index];
            let y = max(elbow.1, floor + h / 2.0);
            floor = y + h / 2.0 + COLUMN_GAP;
            placed.push(Placed {
                slice: i,
                side,
                index,
                count,
                elbow,
                y,
            });
        }
    }

    // The centre text: in the hole when it and each of its words fit, else below everything.
    let mut big = Measure {
        size: base,
        tolerance,
        diags: ms.diags,
    };
    let mut centre_inside = false;
    let mut centre: Option<(LabelLayout, f64)> = None;
    if let Some(c) = &spec.mark.centre {
        // The widest word bounds the wrap width from below: no word breaks in the hole.
        let word = c
            .split_whitespace()
            .map(|w| big.text(w, f64::INFINITY).width)
            .fold(0.0, max);
        let mut wrap_in = 2.0 * (hole - CLEAR);
        while wrap_in >= word && wrap_in > 0.0 {
            let l = big.text(c, wrap_in);
            let hw = l.width / 2.0 + CLEAR;
            let hh = l.height / 2.0 + CLEAR;
            if sqrt(hw * hw + hh * hh) <= hole {
                centre = Some((l, 0.0));
                centre_inside = true;
                break;
            }
            wrap_in -= CENTRE_STEP;
        }
        if !centre_inside {
            centre = Some((big.text(c, width - 2.0 * PAD), 0.0));
        }
    }

    // The content's extent around the ring's centre.
    let mut top_c = -r;
    let mut bottom_c = r;
    for p in &placed {
        let h = labels[p.slice].as_ref().map_or(0.0, |l| l.height);
        top_c = min(top_c, min(p.y - h / 2.0, p.elbow.1));
        bottom_c = max(bottom_c, max(p.y + h / 2.0, p.elbow.1));
    }
    if let Some((l, y)) = centre.as_mut() {
        if !centre_inside {
            *y = bottom_c + PAD + l.height / 2.0;
            bottom_c = *y + l.height / 2.0;
        }
    }
    // The ring and its columns are centred across the chart as one group.
    let cx = (width - left - 2.0 * r - right) / 2.0 + left + r;
    let cy = top - top_c;
    let height = cy + bottom_c + PAD;

    let mut slices: Vec<SliceGeom> = data
        .slices
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let label = labels[i].as_ref().filter(|_| !outside[i]).and_then(|l| {
                inside_at(l.width, l.height, &sectors[i], r, hole, inner).map(|(x, y)| TextGeom {
                    x: cx + x,
                    y: cy + y,
                    label: l.clone(),
                })
            });
            SliceGeom {
                d: slice_path(cx, cy, r, hole, s.start, s.end),
                inside: label.is_some(),
                label,
                leader: None,
            }
        })
        .collect();
    for p in &placed {
        let Some(l) = &labels[p.slice] else { continue };
        let s = &data.slices[p.slice];
        let angle = deg(s.start) + deg(s.end - s.start) / 2.0;
        let lanes = LANE_STEP * (p.count - 1) as f64;
        let lane = p.side * (r + LANE + LANE_STEP * (p.count - 1 - p.index) as f64);
        let end = p.side * (r + LANE + lanes + LEADER_END);
        let start = p.side * (r + LANE + lanes + LABEL_START);
        let a = polar(r + LEADER_START, angle);
        let mut d = String::new();
        pt(&mut d, 'M', cx + a.0, cy + a.1);
        pt(&mut d, 'L', cx + p.elbow.0, cy + p.elbow.1);
        if p.y > p.elbow.1 {
            pt(&mut d, 'L', cx + lane, cy + p.elbow.1);
            pt(&mut d, 'L', cx + lane, cy + p.y);
        }
        pt(&mut d, 'L', cx + end, cy + p.y);
        let g = &mut slices[p.slice];
        g.label = Some(TextGeom {
            x: cx + start + p.side * l.width / 2.0,
            y: cy + p.y,
            label: l.clone(),
        });
        g.inside = false;
        g.leader = Some(d);
    }
    ArcGeometry {
        width,
        height,
        font_size: base,
        small,
        cx,
        cy,
        r,
        hole,
        legend: legend_items,
        slices,
        // Below the ring, the text wraps to the chart's width, so it centres on the chart.
        centre: centre.map(|(label, y)| TextGeom {
            x: if centre_inside { cx } else { width / 2.0 },
            y: cy + y,
            label,
        }),
        centre_inside,
    }
}
