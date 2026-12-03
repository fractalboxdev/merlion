//! Heatmaps: one cell per pair of categories on two band axes, shaded by its value
//! (specs/chart.md#heatmaps).
//!
//! Resolving reads every cell's categories and value, refuses a second value for one pair,
//! and computes the fill domain and each cell's shade from the values as written with
//! exact decimal arithmetic, so a shade never rounds the wrong way at a half and a value on
//! a domain end takes exactly the lightest or the full shade. Layout sizes the cells from
//! the two band steps, turns the x labels upright when a category does not fit its column,
//! and draws cell labels only when every one of them fits its cell.

use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

use super::arc::linear;
use super::decimal::Dec;
use super::json;
use super::layout::{font_sizes, AxisTick, Measure};
use super::resolve::{E_VALUE, I_SKIPPED, MAX_DRAWN_TEXT_BYTES};
use super::spec::{Axis, Cell, CellSpec, FillType, Lit, Row, E_SPEC};
use crate::diag::{Diagnostics, Severity};
use crate::fuel::Fuel;
use crate::geometry::gantt::{Rect, TextGeom};
use crate::math::{ceil, clamp, max, min, round};
use crate::options::RenderOptions;
use crate::text::{self, LabelLayout};
use crate::RenderError;

/// Shades count in hundredths of the role's colour, drawn as `fill-opacity`.
pub const SHADE_FULL: u32 = 100;
/// The lightest shade: the low end of a sequential scale, and the shade beside the
/// midpoint of a diverging one, so a cell never draws as the bare background.
pub const SHADE_FLOOR: u32 = 10;
/// Stroke width of the background halo behind a cell label: the label keeps the theme's
/// foreground-on-background contrast on a cell of any shade.
pub const HALO: f64 = 3.0;
/// Space between neighbouring cells.
pub const GAP: f64 = 2.0;

const PAD: f64 = 8.0;
const TICK_GAP: f64 = 6.0;
/// Gap between a row's category label and the plot.
const ROW_LABEL_GAP: f64 = 10.0;
/// The least and the greatest preferred row height.
const MIN_ROW: f64 = 28.0;
const MAX_ROW: f64 = 48.0;
/// Clearance a label keeps from its cell's edges.
const CLEAR: f64 = 2.0;
/// Height of the legend's strip.
pub const STRIP_H: f64 = 10.0;
/// The least space between two labels of the legend.
const LEGEND_GAP: f64 = 8.0;
/// Upright x labels wrap to this length.
const UPRIGHT_WRAP: f64 = 160.0;

/// The role that shades a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// Every cell of a sequential scale, and a value above a diverging scale's midpoint:
    /// the `accent` role.
    Above,
    /// A value below a diverging scale's midpoint: the `danger` role.
    Below,
    /// A value at a diverging scale's midpoint: the `line` role, at the lightest shade.
    At,
}

/// One cell, in drawing order.
#[derive(Clone, Debug, PartialEq)]
pub struct CellItem {
    pub row: usize,
    /// Indexes into [`CellData::x`] and [`CellData::y`].
    pub x: usize,
    pub y: usize,
    /// The value as written.
    pub value: Rc<str>,
    /// Hundredths of the role's colour, from [`SHADE_FLOOR`] to [`SHADE_FULL`].
    pub shade: u32,
    pub side: Side,
    pub label: Option<String>,
}

/// The fill domain's ends as printed, and a diverging scale's midpoint.
#[derive(Clone, Debug, PartialEq)]
pub struct FillDomain {
    pub lo: String,
    pub hi: String,
    /// The midpoint of a diverging scale, as written.
    pub mid: Option<String>,
    pub shading: Shading,
}

/// How the legend's strip shades along the domain, as the cells do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shading {
    /// A sequential scale: the `accent` role from the lightest shade at the low end to the
    /// full shade at the high end.
    Rising,
    /// A diverging scale: the lightest shade at the midpoint, its place in thousandths from
    /// the low end, out to the full `danger` role at the low end and the full `accent` role
    /// at the high end.
    Split(u32),
    /// A domain whose ends are equal: one role and shade across, the one every cell takes.
    Flat(Side, u32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct CellData {
    /// Band categories in drawing order: columns from the left, rows from the top.
    pub x: Vec<Rc<str>>,
    pub y: Vec<Rc<str>>,
    /// Cells row by row from the top, each row from the left.
    pub cells: Vec<CellItem>,
    pub kind: FillType,
    /// `None` when no cell is drawn and the spec authors no domain.
    pub domain: Option<FillDomain>,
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

/// The text a cell is written as and whether it is a JSON number, or `None` for null.
fn text_of(c: &Cell) -> Option<(&str, bool)> {
    match c {
        Cell::Null => None,
        Cell::Str(s) => Some((s, false)),
        Cell::Num(n) => Some((n, true)),
    }
}

/// Whether `row` holds every field the cell mark reads.
fn complete(spec: &CellSpec, row: &Row) -> bool {
    let m = &spec.mark;
    let present = |f: &str| row.get(f).is_some_and(|(c, ..)| text_of(c).is_some());
    present(&m.x) && present(&m.y) && present(&m.fill) && m.label.as_deref().is_none_or(present)
}

/// Charges the mark and every drawn row before resolving: one fuel unit for the mark, two
/// per cell, one for the cell and one for its shade, and the drawn text of each cell
/// (specs/chart.md#limits). Returns the drawn text's bytes so far.
fn charge(spec: &CellSpec, fuel: &mut Fuel) -> Result<usize, RenderError> {
    let m = &spec.mark;
    let len = |row: &Row, field: &str| {
        row.get(field)
            .and_then(|(c, ..)| text_of(c))
            .map_or(0, |(t, _)| t.len())
    };
    fuel.burn(1)
        .map_err(|_| RenderError::TooLarge { what: "fuel" })?;
    let mut bytes = 0usize;
    for row in spec.data.iter().filter(|r| complete(spec, r)) {
        fuel.burn(2)
            .map_err(|_| RenderError::TooLarge { what: "fuel" })?;
        let label = m.label.as_deref().map_or(0, |f| len(row, f));
        bytes = [&m.x, &m.y, &m.fill]
            .into_iter()
            .fold(bytes, |b, f| {
                b.saturating_add(len(row, f).saturating_mul(2))
            })
            .saturating_add(label);
        if bytes > MAX_DRAWN_TEXT_BYTES {
            return Err(RenderError::TooLarge { what: "chart text" });
        }
    }
    Ok(bytes)
}

fn value_error(path: &str, text: &str) -> String {
    alloc::format!(
        "`{}`: expected a finite binary64 number or decimal string without underflow such as \"-3.15\", found \"{}\"",
        path,
        crate::diag::excerpt(text)
    )
}

/// A linear value written as a literal of the spec, or an error at `path`.
fn lit_value(cx: &mut Ctx, lit: &Lit, path: &str) -> Option<Dec> {
    let v = linear(&lit.text, lit.is_number);
    if v.is_none() {
        cx.error(E_VALUE, (lit.start, lit.end), value_error(path, &lit.text));
    }
    v
}

/// The categories an axis lists in `domain`, each once.
fn authored(cx: &mut Ctx, axis: &Axis, name: &str) -> Vec<Rc<str>> {
    let mut cats: Vec<Rc<str>> = Vec::new();
    for l in axis.domain.iter().flatten() {
        if cats.iter().any(|c| c.as_ref() == l.text) {
            cx.error(
                E_SPEC,
                (l.start, l.end),
                alloc::format!(
                    "`/{}/domain`: \"{}\" is listed twice",
                    name,
                    crate::diag::excerpt(&l.text)
                ),
            );
        } else {
            cats.push(Rc::from(l.text.as_str()));
        }
    }
    cats
}

/// Precision of a written value: its fractional digits.
fn places(text: &str) -> u32 {
    Dec::parse(text).map_or(0, |w| w.places)
}

/// `floor + (full − floor) × dist / span`, rounded half up from the exact ratio; the full
/// shade when the span is empty.
fn shade(dist: &Dec, span: &Dec) -> u32 {
    if span.is_zero() {
        return SHADE_FULL;
    }
    SHADE_FLOOR + dist.ratio(span, u64::from(SHADE_FULL - SHADE_FLOOR)) as u32
}

/// Resolves a cell chart's rows to cells. `Ok(None)` means errors went to `diags`.
pub fn resolve(
    src: &str,
    spec: &CellSpec,
    diags: &mut Diagnostics,
    fuel: &mut Fuel,
) -> Result<Option<CellData>, RenderError> {
    let bytes = charge(spec, fuel)?;
    let mut cx = Ctx {
        positions: json::Positions::new(src),
        diags,
    };
    let m = &spec.mark;
    let at_mark = (m.start, m.end);

    // Every field the mark names must exist in some row.
    let mut named = alloc::vec![
        ("x", m.x.as_str()),
        ("y", m.y.as_str()),
        ("fill", m.fill.as_str())
    ];
    if let Some(f) = &m.label {
        named.push(("label", f));
    }
    for (member, f) in named {
        if !spec.data.iter().any(|r| r.get(f).is_some()) {
            cx.error(
                E_SPEC,
                at_mark,
                alloc::format!(
                    "`/marks/0/{}`: no row has the field `{}`",
                    member,
                    crate::diag::excerpt(f)
                ),
            );
        }
    }
    let mut cats = [
        authored(&mut cx, &spec.x, "x"),
        authored(&mut cx, &spec.y, "y"),
    ];
    let explicit = [spec.x.domain.is_some(), spec.y.domain.is_some()];

    // The authored domain, then the midpoint, which must lie strictly inside it.
    let kind = spec.fill.kind;
    let mut ends: Option<(Dec, Dec)> = None;
    if let Some(d) = &spec.fill.domain {
        let lo = d
            .first()
            .and_then(|l| lit_value(&mut cx, l, "/fill/domain/0"));
        let hi = d
            .get(1)
            .and_then(|l| lit_value(&mut cx, l, "/fill/domain/1"));
        if let (Some(lo), Some(hi)) = (lo, hi) {
            if lo.compare(&hi) == core::cmp::Ordering::Less {
                ends = Some((lo, hi));
            } else {
                let at = (d[0].start, d[d.len() - 1].end);
                cx.error(
                    E_VALUE,
                    at,
                    String::from("`/fill/domain`: the minimum must be below the maximum"),
                );
            }
        }
    }
    // A midpoint that is not a number has its own error, and is not also judged against the domain.
    let (mid, mid_text) = match &spec.fill.mid {
        Some(l) => (lit_value(&mut cx, l, "/fill/mid"), l.text.clone()),
        None => (Some(Dec::zero()), String::from("0")),
    };
    if let (FillType::Diverging, Some((lo, hi)), Some(mid)) = (kind, &ends, &mid) {
        let inside = lo.compare(mid) == core::cmp::Ordering::Less
            && mid.compare(hi) == core::cmp::Ordering::Less;
        if !inside {
            // An implicit midpoint of 0 has no span of its own: point at the domain.
            let domain = spec.fill.domain.as_deref().unwrap_or_default();
            let at = match (&spec.fill.mid, domain.first(), domain.last()) {
                (Some(l), ..) => (l.start, l.end),
                (None, Some(a), Some(b)) => (a.start, b.end),
                _ => at_mark,
            };
            cx.error(
                E_VALUE,
                at,
                alloc::format!(
                    "`/fill/mid`: the midpoint {} must lie strictly between the ends of `/fill/domain`",
                    crate::diag::excerpt(&mid_text)
                ),
            );
        }
    }
    let Some(mid) = mid.filter(|_| !cx.diags.has_errors()) else {
        return Ok(None);
    };

    let path =
        |row: usize, field: &str| super::spec::child(&alloc::format!("/data/{}", row), field);
    struct Raw {
        row: usize,
        x: usize,
        y: usize,
        value: Rc<str>,
        dec: Dec,
        label: Option<String>,
    }
    let mut raws: Vec<Raw> = Vec::new();
    let mut taken: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    let mut skipped = 0usize;
    for (i, row) in spec.data.iter().enumerate() {
        if !complete(spec, row) {
            skipped += 1;
            continue;
        }
        let read = |f: &str| {
            row.get(f)
                .and_then(|(c, s, e)| text_of(c).map(|t| (t, s, e)))
        };
        let (Some(((xt, _), ..)), Some(((yt, _), ..)), Some(((vt, num), vs, ve))) =
            (read(&m.x), read(&m.y), read(&m.fill))
        else {
            continue;
        };
        let value = linear(vt, num);
        if value.is_none() {
            cx.error(E_VALUE, (vs, ve), value_error(&path(i, &m.fill), vt));
        }
        // Each category: in an authored domain, or appended in order of first appearance.
        let mut index = [None, None];
        for (k, text) in [xt, yt].into_iter().enumerate() {
            let name = if k == 0 { "x" } else { "y" };
            index[k] = match cats[k].iter().position(|c| c.as_ref() == text) {
                Some(at) => Some(at),
                None if explicit[k] => {
                    cx.error(
                        E_VALUE,
                        (row.start, row.end),
                        alloc::format!(
                            "`/data/{}`: \"{}\" is not in `/{}/domain`",
                            i,
                            crate::diag::excerpt(text),
                            name
                        ),
                    );
                    None
                }
                None if cats[k].len() == super::MAX_CATEGORIES => {
                    let axis = if k == 0 { &spec.x } else { &spec.y };
                    cx.error(
                        E_VALUE,
                        (axis.start, axis.end),
                        alloc::format!(
                            "`/{}`: more than {} categories",
                            name,
                            super::MAX_CATEGORIES
                        ),
                    );
                    return Ok(None);
                }
                None => {
                    cats[k].push(Rc::from(text));
                    Some(cats[k].len() - 1)
                }
            };
        }
        let [Some(xi), Some(yi)] = index else {
            continue;
        };
        if let Some(first) = taken.get(&(xi, yi)) {
            cx.error(
                E_VALUE,
                (row.start, row.end),
                alloc::format!(
                    "`/data/{}`: x \"{}\" and y \"{}\" already have a cell, from `/data/{}`",
                    i,
                    crate::diag::excerpt(xt),
                    crate::diag::excerpt(yt),
                    first
                ),
            );
            continue;
        }
        taken.insert((xi, yi), i);
        let Some(dec) = value else { continue };
        if let Some((lo, hi)) = &ends {
            if dec.compare(lo) == core::cmp::Ordering::Less
                || dec.compare(hi) == core::cmp::Ordering::Greater
            {
                cx.error(
                    E_VALUE,
                    (vs, ve),
                    alloc::format!(
                        "`{}`: {} lies outside `/fill/domain`",
                        path(i, &m.fill),
                        crate::diag::excerpt(vt)
                    ),
                );
                continue;
            }
        }
        let label = m.label.as_ref().and_then(|f| {
            row.get(f)
                .and_then(|(c, ..)| text_of(c))
                .map(|(t, _)| String::from(t))
        });
        raws.push(Raw {
            row: i,
            x: xi,
            y: yi,
            value: Rc::from(vt),
            dec,
            label,
        });
    }
    if skipped > 0 {
        cx.diags.emit_lazy(Severity::Info, I_SKIPPED, || {
            (
                cx.positions.span(m.start, m.end),
                alloc::format!(
                    "`/marks/0`: {} of {} rows have no value for this mark and are not drawn",
                    skipped,
                    spec.data.len()
                ),
            )
        });
    }
    if cx.diags.has_errors() {
        return Ok(None);
    }

    // The domain: authored, or the values' extent, which a diverging scale widens to the
    // same distance on both sides of its midpoint.
    let budget = MAX_DRAWN_TEXT_BYTES.saturating_sub(bytes) as u64;
    let too_long = |n: u64| {
        if n > budget {
            Err(RenderError::TooLarge { what: "chart text" })
        } else {
            Ok(())
        }
    };
    let extent = |pick: core::cmp::Ordering| {
        raws.iter().fold(None::<&Raw>, |best, r| match best {
            Some(b) if r.dec.compare(&b.dec) != pick => Some(b),
            _ => Some(r),
        })
    };
    let domain: Option<(Dec, Dec, String, String)> = match (&spec.fill.domain, kind) {
        (Some(d), _) => ends.map(|(lo, hi)| (lo, hi, d[0].text.clone(), d[1].text.clone())),
        (None, FillType::Sequential) => match (
            extent(core::cmp::Ordering::Less),
            extent(core::cmp::Ordering::Greater),
        ) {
            (Some(lo), Some(hi)) => Some((
                lo.dec.clone(),
                hi.dec.clone(),
                String::from(lo.value.as_ref()),
                String::from(hi.value.as_ref()),
            )),
            _ => None,
        },
        (None, FillType::Diverging) if raws.is_empty() => None,
        (None, FillType::Diverging) => {
            let mut reach = Dec::zero();
            let mut digits = places(&mid_text);
            for r in &raws {
                let d = r.dec.sub(&mid);
                let d = if d.is_negative() { mid.sub(&r.dec) } else { d };
                if d.compare(&reach) == core::cmp::Ordering::Greater {
                    reach = d;
                }
                digits = digits.max(places(&r.value));
            }
            let lo = mid.sub(&reach);
            let hi = mid.add(&reach);
            too_long(lo.plain_len(digits).saturating_add(hi.plain_len(digits)))?;
            let (lo_text, hi_text) = (lo.to_plain(digits), hi.to_plain(digits));
            Some((lo, hi, lo_text, hi_text))
        }
    };
    if let Some((_, _, lo, hi)) = &domain {
        let mid_len = if kind == FillType::Diverging {
            mid_text.len()
        } else {
            0
        };
        too_long((lo.len() + hi.len() + mid_len) as u64)?;
    }

    let mut cells: Vec<CellItem> = raws
        .into_iter()
        .map(|r| {
            let (shade, side) = match (&domain, kind) {
                (Some((lo, hi, ..)), FillType::Sequential) => {
                    (shade(&r.dec.sub(lo), &hi.sub(lo)), Side::Above)
                }
                (Some((lo, hi, ..)), FillType::Diverging) => match r.dec.compare(&mid) {
                    core::cmp::Ordering::Greater => {
                        (shade(&r.dec.sub(&mid), &hi.sub(&mid)), Side::Above)
                    }
                    core::cmp::Ordering::Less => {
                        (shade(&mid.sub(&r.dec), &mid.sub(lo)), Side::Below)
                    }
                    core::cmp::Ordering::Equal => (SHADE_FLOOR, Side::At),
                },
                (None, _) => (SHADE_FULL, Side::Above),
            };
            CellItem {
                row: r.row,
                x: r.x,
                y: r.y,
                value: r.value,
                shade,
                side,
                label: r.label,
            }
        })
        .collect();
    cells.sort_by_key(|c| (c.y, c.x));
    let domain = domain.map(|(lo, hi, lo_text, hi_text)| {
        let span = hi.sub(&lo);
        FillDomain {
            lo: lo_text,
            hi: hi_text,
            mid: (kind == FillType::Diverging).then(|| mid_text.clone()),
            shading: match kind {
                FillType::Sequential if span.is_zero() => Shading::Flat(Side::Above, SHADE_FULL),
                FillType::Sequential => Shading::Rising,
                FillType::Diverging if span.is_zero() => Shading::Flat(Side::At, SHADE_FLOOR),
                FillType::Diverging => Shading::Split(mid.sub(&lo).ratio(&span, 1_000) as u32),
            },
        }
    });
    let [x, y] = cats;
    Ok(Some(CellData {
        x,
        y,
        cells,
        kind,
        domain,
    }))
}

/// The legend of the fill scale: its title, the strip and the domain's ends below it.
#[derive(Clone, Debug, PartialEq)]
pub struct ScaleLegend {
    pub title: Option<TextGeom>,
    pub strip: Rect,
    pub lo: TextGeom,
    pub hi: TextGeom,
    /// A diverging scale's midpoint, drawn when it clears both ends.
    pub mid: Option<TextGeom>,
    pub shading: Shading,
}

/// A cell's drawn parts.
#[derive(Clone, Debug, PartialEq)]
pub struct CellGeom {
    pub rect: Rect,
    pub label: Option<TextGeom>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CellGeometry {
    pub width: f64,
    pub height: f64,
    pub font_size: f64,
    pub small: f64,
    /// The grid of cells: the columns' and rows' equal steps. Each cell sits [`GAP`] / 2
    /// inside its step, so the box includes those half gaps at its outer edges.
    pub plot: Rect,
    /// Category labels: below each labelled column, and left of each row.
    pub x_ticks: Vec<AxisTick>,
    pub y_ticks: Vec<AxisTick>,
    /// The x labels turn 90° counter-clockwise and read upward.
    pub upright: bool,
    pub x_title: Option<TextGeom>,
    pub y_title: Option<TextGeom>,
    pub legend: Option<ScaleLegend>,
    /// Parallel to [`CellData::cells`].
    pub cells: Vec<CellGeom>,
}

/// The scale legend from `top` down; returns it and the top of what follows.
fn scale_legend(
    ms: &mut Measure,
    title: Option<&str>,
    d: &FillDomain,
    width: f64,
    mut top: f64,
) -> (ScaleLegend, f64) {
    let inner = width - 2.0 * PAD;
    let title = title.map(|l| {
        let label = ms.text(l, inner);
        let g = TextGeom {
            x: PAD + label.width / 2.0,
            y: top + label.height / 2.0,
            label,
        };
        top += g.label.height + 4.0;
        g
    });
    let lo = ms.text(&d.lo, 1e9);
    let hi = ms.text(&d.hi, 1e9);
    let mid = d.mid.as_deref().map(|m| ms.text(m, 1e9));
    // The ends share one line when they fit the chart's inner width with a gap between
    // them; otherwise the high end takes a second line, and no midpoint is printed.
    let pair = lo.width + hi.width + LEGEND_GAP;
    let stacked = pair > inner;
    let need = if stacked {
        max(lo.width, hi.width)
    } else {
        pair + mid.as_ref().map_or(0.0, |m| m.width + LEGEND_GAP)
    };
    let w = min(max(clamp(round(0.3 * width), 120.0, 240.0), need), inner);
    let strip = Rect {
        x: PAD,
        y: top,
        w,
        h: STRIP_H,
    };
    top += STRIP_H + 3.0;
    let hi_top = if stacked { top + lo.height + 2.0 } else { top };
    let lo = TextGeom {
        x: PAD + lo.width / 2.0,
        y: top + lo.height / 2.0,
        label: lo,
    };
    let hi = TextGeom {
        x: PAD + w - hi.width / 2.0,
        y: hi_top + hi.height / 2.0,
        label: hi,
    };
    let mid = match (mid, d.shading) {
        (Some(label), Shading::Split(at)) if !stacked => {
            let x = PAD + w * f64::from(at) / 1_000.0;
            let half = label.width / 2.0;
            let clear = x - half >= PAD + lo.label.width + LEGEND_GAP
                && x + half <= PAD + w - hi.label.width - LEGEND_GAP;
            clear.then(|| TextGeom {
                x,
                y: top + label.height / 2.0,
                label,
            })
        }
        _ => None,
    };
    top = max(lo.y + lo.label.height / 2.0, hi.y + hi.label.height / 2.0) + 10.0;
    (
        ScaleLegend {
            title,
            strip,
            lo,
            hi,
            mid,
            shading: d.shading,
        },
        top,
    )
}

/// Lays out a cell chart (specs/chart.md#heatmaps).
pub fn layout(
    spec: &CellSpec,
    data: &CellData,
    opts: &RenderOptions,
    diags: &mut Diagnostics,
) -> CellGeometry {
    let (base, small) = font_sizes(opts);
    let width = max(opts.target_width, 240.0);
    let mut ms = Measure {
        size: small,
        tolerance: text::width_tolerance(opts.font),
        diags,
    };
    let line_h = ms.text("0", 1e9).height;
    let mut top = PAD;
    let mut legend = None;
    if let (Some(d), true) = (&data.domain, spec.legend != Some(false)) {
        let (g, next) = scale_legend(&mut ms, spec.fill.label.as_deref(), d, width, top);
        legend = Some(g);
        top = next;
    }
    let y_title = spec.y.label.as_deref().map(|l| {
        let label = ms.text(l, width - 2.0 * PAD);
        let g = TextGeom {
            x: PAD + label.width / 2.0,
            y: top + label.height / 2.0,
            label,
        };
        top += g.label.height + 6.0;
        g
    });
    let x_title_label = spec
        .x
        .label
        .as_deref()
        .map(|l| ms.text(l, width - 2.0 * PAD));
    let x_title_h = x_title_label.as_ref().map_or(0.0, |l| l.height + 4.0);

    // Rows: category labels down the left, wrapped as on a horizontal bar chart.
    let row_wrap = min(180.0, width * 0.32);
    let rows: Vec<LabelLayout> = data.y.iter().map(|c| ms.text(c, row_wrap)).collect();
    let row_w = rows.iter().fold(0.0f64, |a, l| max(a, l.width));
    let row_h = rows.iter().fold(0.0f64, |a, l| max(a, l.height));
    let plot_x = if rows.is_empty() {
        PAD
    } else {
        PAD + row_w + ROW_LABEL_GAP
    };
    let plot_w = max(width - plot_x - 12.0 - PAD, 40.0);
    let nx = data.x.len().max(1);
    let step_x = plot_w / nx as f64;

    // Columns: labels below, wrapped between words to the step; upright when a word of
    // any label is wider than the step.
    let room = step_x - 4.0;
    let upright = data
        .x
        .iter()
        .any(|c| c.split_whitespace().any(|w| ms.text(w, 1e9).width > room));
    let wrap = if upright { UPRIGHT_WRAP } else { room };
    let cols: Vec<LabelLayout> = data.x.iter().map(|c| ms.text(c, wrap)).collect();
    // Upright labels stand side by side, each as wide as its lines are tall. When the
    // tallest needs more than its column, with 4 px to spare, every k-th column from the
    // first keeps its label, k being the fewest columns that hold it.
    let every = if upright {
        let across = cols.iter().fold(0.0f64, |a, l| max(a, l.height)) + 4.0;
        max(ceil(across / step_x), 1.0) as usize
    } else {
        1
    };
    let col_extent = cols.iter().step_by(every).fold(line_h, |a, l| {
        max(a, if upright { l.width } else { l.height })
    });

    // Cell labels are values: one line each, never wrapped.
    let labels: Vec<Option<LabelLayout>> = data
        .cells
        .iter()
        .map(|c| c.label.as_deref().map(|l| ms.text(l, 1e9)))
        .collect();
    let label_h = labels
        .iter()
        .flatten()
        .fold(0.0f64, |a, l| max(a, l.height));
    let min_row = max(MIN_ROW, max(row_h, label_h) + 8.0);
    let step_y = max(min(step_x, MAX_ROW), min_row);
    let ny = data.y.len().max(1);
    let plot = Rect {
        x: plot_x,
        y: top,
        w: plot_w,
        h: step_y * ny as f64,
    };
    let bottom = TICK_GAP + col_extent + x_title_h + PAD;
    let height = plot.y + plot.h + bottom;

    let cell_w = max(step_x - GAP, 1.0);
    let cell_h = max(step_y - GAP, 1.0);
    let fits =
        |l: &LabelLayout| l.width + 2.0 * CLEAR <= cell_w && l.height + 2.0 * CLEAR <= cell_h;
    let labelled = labels.iter().any(Option::is_some) && labels.iter().flatten().all(fits);
    let cells = data
        .cells
        .iter()
        .zip(labels)
        .map(|(c, l)| {
            let rect = Rect {
                x: plot.x + c.x as f64 * step_x + GAP / 2.0,
                y: plot.y + c.y as f64 * step_y + GAP / 2.0,
                w: cell_w,
                h: cell_h,
            };
            let label = l.filter(|_| labelled).map(|label| TextGeom {
                x: rect.x + rect.w / 2.0,
                y: rect.y + rect.h / 2.0,
                label,
            });
            CellGeom { rect, label }
        })
        .collect();

    let y_ticks = rows
        .into_iter()
        .zip(&data.y)
        .enumerate()
        .map(|(i, (label, cat))| {
            let pos = plot.y + (i as f64 + 0.5) * step_y;
            AxisTick {
                pos,
                value: String::from(cat.as_ref()),
                text: TextGeom {
                    x: plot.x - ROW_LABEL_GAP - label.width / 2.0,
                    y: pos,
                    label,
                },
            }
        })
        .collect();
    let label_top = plot.y + plot.h + TICK_GAP;
    let x_ticks = cols
        .into_iter()
        .zip(&data.x)
        .enumerate()
        .step_by(every)
        .map(|(i, (label, cat))| {
            let pos = plot.x + (i as f64 + 0.5) * step_x;
            // An upright label turns about its centre, so its top end meets `label_top`.
            let reach = if upright { label.width } else { label.height };
            AxisTick {
                pos,
                value: String::from(cat.as_ref()),
                text: TextGeom {
                    x: pos,
                    y: label_top + reach / 2.0,
                    label,
                },
            }
        })
        .collect();
    let x_title = x_title_label.map(|label| TextGeom {
        x: plot.x + plot.w - label.width / 2.0,
        y: height - PAD - label.height / 2.0,
        label,
    });
    CellGeometry {
        width,
        height,
        font_size: base,
        small,
        plot,
        x_ticks,
        y_ticks,
        upright,
        x_title,
        y_title,
        legend,
        cells,
    }
}
