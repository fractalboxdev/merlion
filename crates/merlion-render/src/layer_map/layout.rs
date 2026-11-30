//! Layer-map layout (specs/layer-map.md#layout).
//!
//! Zones stack in authored order, rows stack inside each zone, and every card sits in
//! its column of one grid that all zones of its area share, so cards line up row by row
//! and zone by zone. Nothing is reordered and no edge is drawn. Fitting the target width
//! only resizes the columns, moves the adjacent zones below the main map, moves row
//! titles above their cards, and, past a minimum card width, draws wider than the target.

use alloc::vec::Vec;

use crate::diag::Diagnostics;
use crate::math::{ceil, clamp, floor, max, min};
use crate::options::RenderOptions;
use crate::text::{self, LabelLayout, TextStyle, Weight, DETAIL_GAP_EM, DETAIL_SCALE};

use super::spec::{Card, Spec, Zone};

/// The narrowest and widest target widths a layer map lays out at.
pub const MIN_WIDTH: f64 = 240.0;
pub const MAX_WIDTH: f64 = 20_000.0;
/// Space around the drawing, so zone borders are not clipped.
pub const MARGIN: f64 = 2.0;
/// Inside a zone: left, right and bottom padding; title offset; title to first row.
pub const ZONE_PAD: f64 = 12.0;
pub const ZONE_TITLE_TOP: f64 = 10.0;
pub const TITLE_GAP: f64 = 10.0;
/// Between stacked zones, and between the main map and adjacent zones beside it.
pub const ZONE_GAP: f64 = 16.0;
pub const ROW_GAP: f64 = 10.0;
pub const COLUMN_GAP: f64 = 8.0;
/// Row titles in the gutter wrap at most this wide; the gutter adds a gap after them.
pub const GUTTER_MAX: f64 = 160.0;
pub const GUTTER_GAP: f64 = 12.0;
/// A row title drawn above its cards sits this far above them.
pub const ROW_TITLE_GAP: f64 = 4.0;
pub const CARD_PAD_X: f64 = 10.0;
pub const CARD_PAD_Y: f64 = 8.0;
/// Card widths: the widest drawn, the narrowest that keeps row titles in a gutter or
/// adjacent zones beside the map (raised to hold the widest word, see [`comfort`]), and
/// the narrowest drawn at all.
pub const CARD_MAX: f64 = 240.0;
pub const CARD_COMFORT: f64 = 120.0;
pub const CARD_MIN: f64 = 72.0;

/// How the map fits its width (specs/layer-map.md#fitting-the-width).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    /// Adjacent zones beside the main map; row titles in a gutter left of the cards.
    Beside,
    /// Adjacent zones below the main map; row titles in a gutter.
    Below,
    /// Adjacent zones below the main map; row titles above their cards.
    Stacked,
}

impl Fit {
    pub fn as_str(self) -> &'static str {
        match self {
            Fit::Beside => "beside",
            Fit::Below => "below",
            Fit::Stacked => "stacked",
        }
    }
}

/// A label centred on (`cx`, `cy`), with the join mark of each line.
#[derive(Clone, Debug, PartialEq)]
pub struct TextBox {
    pub cx: f64,
    pub cy: f64,
    pub label: LabelLayout,
    /// Per line: it continues a word broken at the wrap width.
    pub joins: Vec<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CardGeom {
    pub column: usize,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub text: TextBox,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RowGeom {
    pub title: Option<TextBox>,
    /// The row's cards in column order; empty columns have none.
    pub cards: Vec<CardGeom>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ZoneGeom {
    pub adjacent: bool,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub title: TextBox,
    pub rows: Vec<RowGeom>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LayerMapGeometry {
    pub width: f64,
    pub height: f64,
    pub font_size: f64,
    /// Row titles are drawn at this size.
    pub small: f64,
    /// The size of detail lines, when some card has them.
    pub detail_size: Option<f64>,
    pub fit: Fit,
    pub card_width: f64,
    /// Every zone in authored order: the main zones, then the adjacent ones.
    pub zones: Vec<ZoneGeom>,
}

struct Measure<'a> {
    tolerance: f64,
    diags: &'a mut Diagnostics,
}

impl Measure<'_> {
    /// `s` laid out at `size` and `weight`, wrapped at `wrap` px, with its join marks.
    fn text(&mut self, s: &str, size: f64, weight: Weight, wrap: f64) -> (LabelLayout, Vec<bool>) {
        let style = TextStyle {
            font_size: size,
            weight,
            italic: false,
        };
        let mut l = text::layout_plain(s, &style, wrap / self.tolerance, self.diags);
        l.width *= self.tolerance;
        let j = joins(s, &l);
        (l, j)
    }

    /// A card's label and detail as one title + detail label (specs/svg-output.md#text).
    fn card(&mut self, card: &Card, size: f64, wrap: f64) -> (LabelLayout, Vec<bool>) {
        let (title, mut j) = self.text(&card.label, size, Weight::SemiBold, wrap);
        let Some(detail) = &card.detail else {
            return (title, j);
        };
        let (detail, dj) = self.text(detail, size * DETAIL_SCALE, Weight::Regular, wrap);
        j.extend(dj);
        let mut lines = title.lines;
        if let Some(last) = lines.last_mut() {
            last.height += size * DETAIL_GAP_EM;
        }
        lines.extend(detail.lines.into_iter().map(|mut l| {
            l.detail = true;
            l
        }));
        let height = lines.iter().fold(0.0, |a: f64, l| a + l.height);
        let label = LabelLayout {
            width: max(title.width, detail.width),
            height,
            lines,
            line_height: title.line_height,
            ascent: title.ascent,
        };
        (label, j)
    }
}

/// Per line of `label`, laid out from `text`: whether it continues a word the wrap broke
/// rather than starting after a space. Wrapping drops exactly one space between two lines
/// or none inside a broken word, so the lines are consecutive pieces of `text`.
fn joins(text: &str, label: &LabelLayout) -> Vec<bool> {
    let mut out = Vec::with_capacity(label.lines.len());
    let mut rest = Some(text);
    for (i, line) in label.lines.iter().enumerate() {
        let mut join = false;
        if let Some(r) = rest.filter(|_| i > 0) {
            match r.strip_prefix(' ') {
                Some(after) => rest = Some(after),
                None => join = true,
            }
        }
        out.push(join);
        for run in &line.runs {
            rest = rest.and_then(|r| r.strip_prefix(run.text.as_str()));
        }
    }
    out
}

/// The zones of the main map or of the adjacent zones, sharing one column grid.
struct Area<'s> {
    zones: &'s [Zone],
    adjacent: bool,
    columns: usize,
    /// Width of the row-title gutter's text, 0 when no row has a title.
    gutter: f64,
}

impl Area<'_> {
    /// Everything across a zone of this area except the card columns themselves.
    fn fixed(&self, gutter: bool) -> f64 {
        let g = if gutter && self.gutter > 0.0 {
            self.gutter + GUTTER_GAP
        } else {
            0.0
        };
        2.0 * ZONE_PAD + g + (self.columns.saturating_sub(1)) as f64 * COLUMN_GAP
    }

    /// The card width that fills `room` px.
    fn fill(&self, room: f64, gutter: bool) -> f64 {
        (room - self.fixed(gutter)) / self.columns.max(1) as f64
    }

    fn zone_width(&self, gutter: bool, card: f64) -> f64 {
        self.fixed(gutter) + self.columns as f64 * card
    }
}

fn area<'s>(zones: &'s [Zone], adjacent: bool, small: f64, m: &mut Measure) -> Area<'s> {
    let mut columns = 1;
    let mut widest: f64 = 0.0;
    for row in zones.iter().flat_map(|z| z.rows.iter()) {
        columns = columns.max(row.cells.len());
        if let Some(t) = &row.title {
            widest = max(
                widest,
                m.text(t, small, Weight::Regular, f64::INFINITY).0.width,
            );
        }
    }
    Area {
        zones,
        adjacent,
        columns,
        gutter: min(widest, GUTTER_MAX),
    }
}

/// The narrowest card that keeps row titles in a gutter or adjacent zones beside the
/// map: [`CARD_COMFORT`], or wider to hold every word of every label and detail
/// unbroken. A word too wide for a [`CARD_MAX`] card breaks at any width, so it does
/// not count.
fn comfort(spec: &Spec, font: f64, m: &mut Measure) -> f64 {
    let room = CARD_MAX - 2.0 * CARD_PAD_X;
    let mut widest: f64 = 0.0;
    let mut fit = |text: &str, size: f64, weight: Weight, m: &mut Measure| {
        for word in text.split(' ') {
            let w = m.text(word, size, weight, f64::INFINITY).0.width;
            if w <= room {
                widest = max(widest, w);
            }
        }
    };
    for card in spec
        .all_zones()
        .flat_map(|(z, _)| z.rows.iter())
        .flat_map(|r| r.cells.iter().flatten())
    {
        fit(&card.label, font, Weight::SemiBold, m);
        if let Some(d) = &card.detail {
            fit(d, font * DETAIL_SCALE, Weight::Regular, m);
        }
    }
    max(CARD_COMFORT, ceil(widest + 2.0 * CARD_PAD_X))
}

struct Sizes {
    font: f64,
    small: f64,
    card: f64,
    gutter: bool,
}

fn zone(m: &mut Measure, z: &Zone, a: &Area, (x, y): (f64, f64), s: &Sizes) -> ZoneGeom {
    let w = a.zone_width(s.gutter, s.card);
    let inner = w - 2.0 * ZONE_PAD;
    let (tl, tj) = m.text(&z.title, s.font, Weight::SemiBold, inner);
    let title_top = y + ZONE_TITLE_TOP;
    let title = TextBox {
        cx: x + ZONE_PAD + tl.width / 2.0,
        cy: title_top + tl.height / 2.0,
        label: tl,
        joins: tj,
    };
    let mut top = title_top + title.label.height + TITLE_GAP;
    let gutter = if s.gutter && a.gutter > 0.0 {
        a.gutter + GUTTER_GAP
    } else {
        0.0
    };
    let grid_x = x + ZONE_PAD + gutter;
    let mut rows = Vec::with_capacity(z.rows.len());
    for row in &z.rows {
        let texts: Vec<(usize, LabelLayout, Vec<bool>)> = row
            .cells
            .iter()
            .enumerate()
            .filter_map(|(c, cell)| {
                let card = cell.as_ref()?;
                let (l, j) = m.card(card, s.font, s.card - 2.0 * CARD_PAD_X);
                Some((c, l, j))
            })
            .collect();
        let h = texts.iter().fold(0.0, |a: f64, t| max(a, t.1.height)) + 2.0 * CARD_PAD_Y;
        let (title, cards_top, block) = match &row.title {
            Some(t) if gutter > 0.0 => {
                let (l, j) = m.text(t, s.small, Weight::Regular, a.gutter);
                let block = max(h, l.height);
                let tb = TextBox {
                    cx: x + ZONE_PAD + l.width / 2.0,
                    cy: top + block / 2.0,
                    label: l,
                    joins: j,
                };
                (Some(tb), top + (block - h) / 2.0, block)
            }
            Some(t) => {
                let (l, j) = m.text(t, s.small, Weight::Regular, inner);
                let lh = l.height;
                let tb = TextBox {
                    cx: x + ZONE_PAD + l.width / 2.0,
                    cy: top + lh / 2.0,
                    label: l,
                    joins: j,
                };
                (Some(tb), top + lh + ROW_TITLE_GAP, lh + ROW_TITLE_GAP + h)
            }
            None => (None, top, h),
        };
        let cards = texts
            .into_iter()
            .map(|(c, l, j)| {
                let cx = grid_x + c as f64 * (s.card + COLUMN_GAP);
                CardGeom {
                    column: c,
                    x: cx,
                    y: cards_top,
                    w: s.card,
                    h,
                    text: TextBox {
                        cx: cx + s.card / 2.0,
                        cy: cards_top + h / 2.0,
                        label: l,
                        joins: j,
                    },
                }
            })
            .collect();
        rows.push(RowGeom { title, cards });
        top += block + ROW_GAP;
    }
    let bottom = top - ROW_GAP + ZONE_PAD;
    ZoneGeom {
        adjacent: a.adjacent,
        x,
        y,
        w,
        h: bottom - y,
        title,
        rows,
    }
}

/// Lays the map out at `opts.target_width`, clamped to [`MIN_WIDTH`]–[`MAX_WIDTH`].
pub fn layout(spec: &Spec, opts: &RenderOptions, diags: &mut Diagnostics) -> LayerMapGeometry {
    let font = if opts.font_size.is_finite() && opts.font_size > 0.0 {
        opts.font_size
    } else {
        14.0
    };
    let small = font * 6.0 / 7.0;
    let width = clamp(opts.target_width, MIN_WIDTH, MAX_WIDTH);
    let mut m = Measure {
        tolerance: text::width_tolerance(opts.font),
        diags,
    };
    let main = area(&spec.zones, false, small, &mut m);
    let side = (!spec.adjacent.is_empty()).then(|| area(&spec.adjacent, true, small, &mut m));
    let areas: Vec<&Area> = core::iter::once(&main).chain(side.as_ref()).collect();
    let room = width - 2.0 * MARGIN;
    let fill_all = |gutter: bool| {
        areas
            .iter()
            .fold(f64::INFINITY, |a, ar| min(a, ar.fill(room, gutter)))
    };
    let comfort = comfort(spec, font, &mut m);
    let beside = side.as_ref().map(|s| {
        let fixed = main.fixed(true) + s.fixed(true) + ZONE_GAP;
        floor((room - fixed) / (main.columns + s.columns) as f64)
    });
    let (fit, card) = match beside {
        Some(c) if c >= comfort => (Fit::Beside, c),
        _ => {
            let c = floor(fill_all(true));
            if c >= comfort {
                (Fit::Below, c)
            } else {
                (Fit::Stacked, max(floor(fill_all(false)), CARD_MIN))
            }
        }
    };
    let sizes = Sizes {
        font,
        small,
        card: min(card, CARD_MAX),
        gutter: fit != Fit::Stacked,
    };
    let mut zones = Vec::with_capacity(spec.zones.len() + spec.adjacent.len());
    let mut y = MARGIN;
    for z in main.zones {
        let g = zone(&mut m, z, &main, (MARGIN, y), &sizes);
        y = g.y + g.h + ZONE_GAP;
        zones.push(g);
    }
    if let Some(s) = &side {
        let (x, mut y) = match fit {
            Fit::Beside => (
                MARGIN + main.zone_width(true, sizes.card) + ZONE_GAP,
                MARGIN,
            ),
            Fit::Below | Fit::Stacked => (MARGIN, y),
        };
        for z in s.zones {
            let g = zone(&mut m, z, s, (x, y), &sizes);
            y = g.y + g.h + ZONE_GAP;
            zones.push(g);
        }
    }
    let right = zones.iter().fold(0.0, |a: f64, z| max(a, z.x + z.w));
    let bottom = zones.iter().fold(0.0, |a: f64, z| max(a, z.y + z.h));
    let detail = spec
        .all_zones()
        .flat_map(|(z, _)| z.rows.iter())
        .flat_map(|r| r.cells.iter().flatten())
        .any(|c| c.detail.is_some());
    LayerMapGeometry {
        width: right + MARGIN,
        height: bottom + MARGIN,
        font_size: font,
        small,
        detail_size: detail.then_some(font * DETAIL_SCALE),
        fit,
        card_width: sizes.card,
        zones,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label(text: &str, wrap: f64) -> (LabelLayout, Vec<bool>) {
        let mut d = Diagnostics::new(false);
        let mut m = Measure {
            tolerance: 1.0,
            diags: &mut d,
        };
        m.text(text, 14.0, Weight::Regular, wrap)
    }

    #[test]
    fn joins_mark_only_lines_inside_a_broken_word() {
        let (l, j) = label("Supercalifragilistic and more", 60.0);
        assert!(l.lines.len() >= 3, "{:?}", l.lines);
        let texts: Vec<alloc::string::String> = l
            .lines
            .iter()
            .map(|line| line.runs.iter().map(|r| r.text.as_str()).collect())
            .collect();
        // Rebuilding the lines with the marks gives the text back.
        let mut rebuilt = alloc::string::String::new();
        for (i, t) in texts.iter().enumerate() {
            if i > 0 && !j[i] {
                rebuilt.push(' ');
            }
            rebuilt.push_str(t);
        }
        assert_eq!(rebuilt, "Supercalifragilistic and more");
        assert!(!j[0] && j[1], "{j:?}");
        let (_, plain) = label("one two three four", 40.0);
        assert!(plain.iter().all(|x| !x));
    }
}
