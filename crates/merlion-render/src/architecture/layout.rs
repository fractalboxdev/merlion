//! Architecture-map layout (specs/architecture-map.md#layout).
//!
//! Two levels of placement. Top-level zones and items sit in the cells of one grid
//! whose column widths and row heights come from content; inside a zone, members flow
//! in authored order into the zone's columns. Sizes are computed bottom-up from text and
//! icons, then rects are handed out top-down, each zone sharing out its extra width and
//! height among its member columns and rows. Text is laid out once, at its natural
//! width, and never rewraps.
//!
//! Every gap between cells, between members and inside a zone's border is a named
//! [`Gutter`]. Flows route along gutter midlines (see `route.rs`), and a gutter that
//! carries more than its base width holds widens through [`Widths`].

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use super::icons::Icon;
use super::spec::{At, Form, Header, Item, ItemShape, Member, Place, Spec, ZoneStyle};
use crate::diag::Diagnostics;
use crate::math::{clamp, max, min};
use crate::options::RenderOptions;
use crate::text::{self, LabelLayout, TextStyle, Weight, DETAIL_GAP_EM, DETAIL_SCALE};

/// The narrowest and widest target widths a map lays out at.
pub const MIN_WIDTH: f64 = 240.0;
pub const MAX_WIDTH: f64 = 20_000.0;
/// Space around the drawing, so borders are not clipped.
pub const MARGIN: f64 = 2.0;
/// Item text is drawn at this fraction of `font_size`; detail lines at
/// [`DETAIL_SCALE`] of that.
pub const ITEM_SCALE: f64 = 6.0 / 7.0;
/// Inside an item, around its text and icon.
pub const ITEM_PAD: f64 = 6.0;
/// Between the members of a zone, across and down.
pub const MEMBER_GAP: f64 = 6.0;
/// Inside a zone's border, on every side.
pub const ZONE_PAD: f64 = 8.0;
/// Between top-level cells, across and down; before a column with a separator.
pub const GRID_GAP: f64 = 16.0;
pub const SEPARATOR_GAP: f64 = 24.0;
/// Around the grid, inside the margin.
pub const OUTER_GAP: f64 = 8.0;
/// Between the column header strip and the grid.
pub const HEADER_GAP: f64 = 8.0;
/// Above and below the text of a header bar or a column header.
pub const BAR_PAD: f64 = 4.0;
/// A plain zone title's inset from the zone's top edge.
pub const PLAIN_TOP: f64 = 4.0;
/// A zone title's inset from the zone's left and right edges.
pub const TITLE_PAD: f64 = 8.0;
/// A zone title wraps at its zone's width, at least [`ZONE_TITLE_MIN`], less
/// [`TITLE_PAD`] on each side; a zone without members wraps its title at
/// [`ZONE_TITLE_MAX`]. Column titles wrap at [`COLUMN_TITLE_MAX`] less [`BAR_PAD`] on
/// each side.
pub const ZONE_TITLE_MIN: f64 = 96.0;
pub const ZONE_TITLE_MAX: f64 = 240.0;
pub const COLUMN_TITLE_MAX: f64 = 200.0;
/// The widest item of each form, padding included; its text wraps inside.
pub const CHIP_MAX: f64 = 160.0;
pub const ICON_FORM_MAX: f64 = 112.0;
pub const ROW_MAX: f64 = 148.0;
pub const CARD_MAX: f64 = 112.0;
pub const LIST_MAX: f64 = 148.0;
/// Icon sizes by form, and the gap between an icon and its text.
pub const CHIP_ICON: f64 = 14.0;
pub const LARGE_ICON: f64 = 32.0;
pub const ROW_ICON: f64 = 16.0;
pub const MARKER: f64 = 12.0;
pub const ICON_GAP: f64 = 4.0;
pub const ROW_ICON_GAP: f64 = 6.0;
/// Between two list entries.
pub const ENTRY_GAP: f64 = 2.0;
/// The height a `store` outline adds above the text, for its top cap.
pub const STORE_CAP: f64 = 10.0;
/// A zone's badge: radius, and its icon's size.
pub const BADGE_R: f64 = 11.0;
pub const BADGE_ICON: f64 = 14.0;
/// An empty column's width.
pub const EMPTY_COLUMN: f64 = 24.0;
/// How far columns may widen past their natural width to fill the target width.
pub const GROW_CAP: f64 = 0.25;
/// The step legend: its gap below the map, between entries, the badge radius, and the
/// width its notes wrap at.
pub const LEGEND_GAP: f64 = 8.0;
pub const LEGEND_ENTRY_GAP: f64 = 16.0;
pub const STEP_R: f64 = 9.0;
pub const LEGEND_TEXT_MAX: f64 = 320.0;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn r(&self) -> f64 {
        self.x + self.w
    }
    pub fn b(&self) -> f64 {
        self.y + self.h
    }
    pub fn cx(&self) -> f64 {
        self.x + self.w / 2.0
    }
    pub fn cy(&self) -> f64 {
        self.y + self.h / 2.0
    }
    /// Whether (`x`, `y`) lies strictly inside.
    pub fn holds(&self, x: f64, y: f64) -> bool {
        x > self.x && x < self.r() && y > self.y && y < self.b()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

/// A gap that flows may run along. A vertical gutter separates left from right and
/// carries vertical runs; a horizontal one carries horizontal runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum GutterKey {
    /// Between the grid (or the column headers) and the margin.
    Outer(Side),
    /// Between the column header strip and the grid.
    HeaderGap,
    /// After top-level column `k`, and after top-level row `k`.
    GridCol(usize),
    GridRow(usize),
    /// Inside zone `z`'s border, on one side.
    Pad(usize, Side),
    /// After member column `k` of zone `z`, and after member row `k`.
    ColGap(usize, usize),
    RowGap(usize, usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gutter {
    pub key: GutterKey,
    pub rect: Rect,
    pub vertical: bool,
}

impl Gutter {
    /// The midline flows route along.
    pub fn mid(&self) -> f64 {
        if self.vertical {
            self.rect.cx()
        } else {
            self.rect.cy()
        }
    }

    /// The width across the gutter.
    pub fn across(&self) -> f64 {
        if self.vertical {
            self.rect.w
        } else {
            self.rect.h
        }
    }
}

/// Gutter widths past their base, from the flows routed through them.
pub type Widths = BTreeMap<GutterKey, f64>;

/// Lines of text, each with its left edge and baseline.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Text {
    pub label: LabelLayout,
    /// Per line: it continues a word broken at the wrap width.
    pub joins: Vec<bool>,
    pub xs: Vec<f64>,
    pub ys: Vec<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IconAt {
    pub icon: Icon,
    pub x: f64,
    pub y: f64,
    pub size: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ItemGeom {
    pub rect: Rect,
    pub icon: Option<IconAt>,
    /// One marker per list entry.
    pub markers: Vec<IconAt>,
    pub text: Text,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ZoneGeom {
    pub rect: Rect,
    /// The header bar, or the plain title's line.
    pub header: Option<Rect>,
    pub title: Option<Text>,
    /// The badge's centre and its icon.
    pub badge: Option<(f64, f64, IconAt)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ColumnGeom {
    pub x: f64,
    pub w: f64,
    pub header: Option<(Rect, Text)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LegendEntry {
    pub flow: usize,
    pub cx: f64,
    pub cy: f64,
    pub text: Text,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Geometry {
    pub width: f64,
    pub height: f64,
    pub font_size: f64,
    pub item_size: f64,
    pub detail_size: f64,
    /// The grid's rows, below the column headers.
    pub grid: Rect,
    /// The region flows route in: the grid, the column headers and the outer gutters.
    pub frame: Rect,
    pub columns: Vec<ColumnGeom>,
    /// The header strip, when some column has a title.
    pub header: Option<Rect>,
    pub zones: Vec<ZoneGeom>,
    pub items: Vec<ItemGeom>,
    pub gutters: Vec<Gutter>,
    /// Dashed rules before columns: x, top, bottom.
    pub separators: Vec<(f64, f64, f64)>,
    pub legend: Vec<LegendEntry>,
}

impl Geometry {
    /// The rect of a top-level column, over every row.
    pub fn column_rect(&self, c: usize) -> Rect {
        let col = &self.columns[c];
        Rect {
            x: col.x,
            y: self.grid.y,
            w: col.w,
            h: self.grid.h,
        }
    }

    pub fn gutter(&self, key: GutterKey) -> Option<&Gutter> {
        self.gutters.iter().find(|g| g.key == key)
    }
}

/// The width of a gutter before any flow widens it.
pub fn base_width(spec: &Spec, key: GutterKey) -> f64 {
    match key {
        GutterKey::Outer(_) => OUTER_GAP,
        GutterKey::HeaderGap => HEADER_GAP,
        GutterKey::GridCol(k) => {
            if spec.columns.get(k + 1).is_some_and(|c| c.separator) {
                SEPARATOR_GAP
            } else {
                GRID_GAP
            }
        }
        GutterKey::GridRow(_) => GRID_GAP,
        GutterKey::Pad(z, side) => {
            let zone = &spec.zones[z];
            if zone.style != ZoneStyle::None {
                ZONE_PAD
            } else if side == Side::Top && zone.titled() {
                ICON_GAP
            } else {
                0.0
            }
        }
        GutterKey::ColGap(..) | GutterKey::RowGap(..) => MEMBER_GAP,
    }
}

fn width_of(spec: &Spec, widths: &Widths, key: GutterKey) -> f64 {
    max(
        base_width(spec, key),
        widths.get(&key).copied().unwrap_or(0.0),
    )
}

pub(crate) struct Measure<'a> {
    pub(crate) tolerance: f64,
    pub(crate) diags: &'a mut Diagnostics,
}

impl Measure<'_> {
    /// `s` at `size` and `weight`, wrapped where its drawn width would pass `wrap`; the
    /// label's widths are drawn px, the measured widths times the tolerance.
    pub(crate) fn text(
        &mut self,
        s: &str,
        size: f64,
        weight: Weight,
        wrap: f64,
    ) -> (LabelLayout, Vec<bool>) {
        let style = TextStyle {
            font_size: size,
            weight,
            italic: false,
        };
        let mut l = text::layout_plain(s, &style, wrap / self.tolerance, self.diags);
        l.width *= self.tolerance;
        for line in &mut l.lines {
            line.width *= self.tolerance;
            for run in &mut line.runs {
                run.width *= self.tolerance;
            }
        }
        let j = crate::layer_map::layout::joins(s, &l);
        (l, j)
    }
}

/// An item's text and icons at their natural size, relative to the item's box.
#[derive(Clone, Debug)]
struct Content {
    label: LabelLayout,
    joins: Vec<bool>,
    /// Per line: its indent from the text block's left edge.
    indent: Vec<f64>,
    /// The first line of each list entry.
    entries: Vec<usize>,
    text_w: f64,
    text_h: f64,
    w: f64,
    h: f64,
}

/// Lines stacked top to bottom; `gap` is added below the last line of a part when
/// another part follows.
struct Stack {
    label: LabelLayout,
    joins: Vec<bool>,
    indent: Vec<f64>,
    entries: Vec<usize>,
}

impl Stack {
    fn new() -> Self {
        Stack {
            label: LabelLayout::default(),
            joins: Vec::new(),
            indent: Vec::new(),
            entries: Vec::new(),
        }
    }

    fn push(&mut self, part: (LabelLayout, Vec<bool>), detail: bool, indent: f64, gap: f64) {
        let (l, j) = part;
        if let Some(last) = self.label.lines.last_mut() {
            last.height += gap;
        }
        if self.label.lines.is_empty() {
            self.label.line_height = l.line_height;
            self.label.ascent = l.ascent;
        }
        for mut line in l.lines {
            line.detail = detail;
            self.label.lines.push(line);
            self.indent.push(indent);
        }
        self.joins.extend(j);
    }

    fn finish(mut self) -> (LabelLayout, Vec<bool>, Vec<f64>, Vec<usize>) {
        let label = &mut self.label;
        label.height = label.lines.iter().fold(0.0, |a: f64, l| a + l.height);
        label.width = label
            .lines
            .iter()
            .zip(&self.indent)
            .fold(0.0, |a: f64, (l, i)| max(a, l.width + i));
        (self.label, self.joins, self.indent, self.entries)
    }
}

fn content(m: &mut Measure, item: &Item, size: f64) -> Content {
    let detail_size = size * DETAIL_SCALE;
    let (max_w, icon_w, label_weight) = match item.form {
        Form::Chip => (
            CHIP_MAX,
            item.icon.map_or(0.0, |_| CHIP_ICON + ICON_GAP),
            Weight::SemiBold,
        ),
        Form::Icon => (ICON_FORM_MAX, 0.0, Weight::Regular),
        Form::Row => (ROW_MAX, ROW_ICON + ROW_ICON_GAP, Weight::Regular),
        Form::Card => (CARD_MAX, 0.0, Weight::SemiBold),
        Form::List => (LIST_MAX, 0.0, Weight::SemiBold),
    };
    let wrap = max_w - 2.0 * ITEM_PAD - icon_w;
    let mut s = Stack::new();
    s.push(
        m.text(&item.label, size, label_weight, wrap),
        false,
        0.0,
        0.0,
    );
    if let Some(d) = &item.detail {
        s.push(
            m.text(d, detail_size, Weight::Regular, wrap),
            true,
            0.0,
            size * DETAIL_GAP_EM,
        );
    }
    let indent = MARKER + ROW_ICON_GAP;
    for entry in &item.list {
        let gap = if s.entries.is_empty() {
            ICON_GAP
        } else {
            ENTRY_GAP
        };
        s.entries.push(s.label.lines.len());
        s.push(
            m.text(entry, size, Weight::Regular, wrap - indent),
            false,
            indent,
            gap,
        );
    }
    let (label, joins, indents, entries) = s.finish();
    let (text_w, text_h) = (label.width, label.height);
    let (w, h) = match item.form {
        Form::Chip => {
            let icon_h = if item.icon.is_some() { CHIP_ICON } else { 0.0 };
            let cap = if item.shape == Some(ItemShape::Store) {
                STORE_CAP
            } else {
                0.0
            };
            (
                2.0 * ITEM_PAD + icon_w + text_w,
                2.0 * ITEM_PAD + max(text_h, icon_h) + cap,
            )
        }
        Form::Icon | Form::Card => {
            let icon_h = if item.icon.is_some() {
                LARGE_ICON + ICON_GAP
            } else {
                0.0
            };
            (
                2.0 * ITEM_PAD + max(text_w, LARGE_ICON),
                2.0 * ITEM_PAD + icon_h + text_h,
            )
        }
        Form::Row => (
            2.0 * ITEM_PAD + icon_w + text_w,
            2.0 * ITEM_PAD + max(text_h, ROW_ICON),
        ),
        Form::List => (2.0 * ITEM_PAD + text_w, 2.0 * ITEM_PAD + text_h),
    };
    Content {
        label,
        joins,
        indent: indents,
        entries,
        text_w,
        text_h,
        w,
        h,
    }
}

/// Places `c` in `rect`: the text block and icon, centred as the form puts them.
fn place_item(item: &Item, c: &Content, rect: Rect) -> ItemGeom {
    let mut icon = None;
    let cap = if item.shape == Some(ItemShape::Store) {
        STORE_CAP
    } else {
        0.0
    };
    // The text block's top-left corner.
    let (tx, ty) = match item.form {
        Form::Chip => {
            let icon_w = item.icon.map_or(0.0, |_| CHIP_ICON + ICON_GAP);
            let left = rect.cx() - (icon_w + c.text_w) / 2.0;
            let cy = rect.y + cap + (rect.h - cap) / 2.0;
            if let Some(i) = item.icon {
                icon = Some(IconAt {
                    icon: i,
                    x: left,
                    y: cy - CHIP_ICON / 2.0,
                    size: CHIP_ICON,
                });
            }
            (left + icon_w, cy - c.text_h / 2.0)
        }
        Form::Icon | Form::Card => {
            let icon_h = if item.icon.is_some() {
                LARGE_ICON + ICON_GAP
            } else {
                0.0
            };
            let top = rect.cy() - (icon_h + c.text_h) / 2.0;
            if let Some(i) = item.icon {
                icon = Some(IconAt {
                    icon: i,
                    x: rect.cx() - LARGE_ICON / 2.0,
                    y: top,
                    size: LARGE_ICON,
                });
            }
            (rect.cx() - c.text_w / 2.0, top + icon_h)
        }
        Form::Row => {
            let left = rect.x + ITEM_PAD;
            if let Some(i) = item.icon {
                icon = Some(IconAt {
                    icon: i,
                    x: left,
                    y: rect.cy() - ROW_ICON / 2.0,
                    size: ROW_ICON,
                });
            }
            (left + ROW_ICON + ROW_ICON_GAP, rect.cy() - c.text_h / 2.0)
        }
        Form::List => (rect.x + ITEM_PAD, rect.cy() - c.text_h / 2.0),
    };
    // Centred forms centre each line in the block; the others start at its left edge.
    let centred = matches!(item.form, Form::Chip | Form::Icon | Form::Card);
    let mut xs = Vec::with_capacity(c.label.lines.len());
    let mut ys = Vec::with_capacity(c.label.lines.len());
    let mut top = ty;
    let mut line_tops = Vec::with_capacity(c.label.lines.len());
    for (line, indent) in c.label.lines.iter().zip(&c.indent) {
        let x = if centred {
            tx + (c.text_w - line.width) / 2.0
        } else {
            tx + indent
        };
        xs.push(x);
        ys.push(top + line.ascent);
        line_tops.push(top);
        top += line.height;
    }
    let marker = if item.check {
        Icon::Check
    } else {
        Icon::Bullet
    };
    let markers = c
        .entries
        .iter()
        .map(|&k| {
            let mid = line_tops[k] + c.label.line_height / 2.0;
            IconAt {
                icon: marker,
                x: tx,
                y: mid - MARKER / 2.0,
                size: MARKER,
            }
        })
        .collect();
    ItemGeom {
        rect,
        icon,
        markers,
        text: Text {
            label: c.label.clone(),
            joins: c.joins.clone(),
            xs,
            ys,
        },
    }
}

/// A zone at its natural size, before rects are handed out.
#[derive(Clone, Debug, Default)]
struct ZoneNat {
    title: Option<(LabelLayout, Vec<bool>)>,
    header_h: f64,
    pads: [f64; 4],
    members: Vec<Member>,
    /// Per member: row, column and span.
    slots: Vec<(usize, usize, usize)>,
    colw: Vec<f64>,
    rowh: Vec<f64>,
    colgap: Vec<f64>,
    rowgap: Vec<f64>,
    inner_w: f64,
    inner_h: f64,
    w: f64,
    h: f64,
}

/// Grows `sizes[from..from + span]` so they and the gaps between them hold `need`, each
/// by the same share.
fn hold(sizes: &mut [f64], gaps: &[f64], from: usize, span: usize, need: f64) {
    let end = (from + span).min(sizes.len());
    if from >= end {
        return;
    }
    let have: f64 = sizes[from..end].iter().sum::<f64>() + gaps[from..end - 1].iter().sum::<f64>();
    if need > have {
        let share = (need - have) / (end - from) as f64;
        for s in &mut sizes[from..end] {
            *s += share;
        }
    }
}

fn sum_with_gaps(sizes: &[f64], gaps: &[f64]) -> f64 {
    sizes.iter().sum::<f64>() + gaps.iter().take(sizes.len().saturating_sub(1)).sum::<f64>()
}

struct Ctx<'s, 'm, 'd> {
    spec: &'s Spec,
    widths: &'s Widths,
    m: &'m mut Measure<'d>,
    font: f64,
    contents: Vec<Content>,
    nats: Vec<ZoneNat>,
    zones: Vec<ZoneGeom>,
    items: Vec<Option<ItemGeom>>,
    gutters: Vec<Gutter>,
}

impl Ctx<'_, '_, '_> {
    fn natural(&self, m: Member) -> (f64, f64) {
        match m {
            Member::Item(i) => (self.contents[i].w, self.contents[i].h),
            Member::Zone(z) => (self.nats[z].w, self.nats[z].h),
        }
    }

    fn width(&self, key: GutterKey) -> f64 {
        width_of(self.spec, self.widths, key)
    }

    /// The natural height of `m` in a row whose titled zones share a header `shared`
    /// tall: a titled zone grows by what its own header lacks.
    fn natural_in_row(&self, m: Member, shared: f64) -> f64 {
        match m {
            Member::Zone(z) if self.spec.zones[z].titled() => {
                let n = &self.nats[z];
                n.h - n.header_h + max(n.header_h, shared)
            }
            _ => self.natural(m).1,
        }
    }

    /// The natural header height of `m` when it is a titled zone, else 0.
    fn natural_header(&self, m: Member) -> f64 {
        match m {
            Member::Zone(z) if self.spec.zones[z].titled() => self.nats[z].header_h,
            _ => 0.0,
        }
    }

    /// The title of zone `z` laid out for a zone `width` wide, and its header height.
    fn title_at(&mut self, z: usize, width: f64) -> Option<((LabelLayout, Vec<bool>), f64)> {
        let zone = &self.spec.zones[z];
        let t = zone.title.as_ref().filter(|_| zone.titled())?;
        let l = self.m.text(
            t,
            self.font,
            Weight::SemiBold,
            max(width, ZONE_TITLE_MIN) - 2.0 * TITLE_PAD,
        );
        let h = match zone.header {
            Header::Bar => l.0.height + 2.0 * BAR_PAD,
            _ => l.0.height + PLAIN_TOP,
        };
        Some((l, h))
    }

    /// Per row of `slots`, the header height its titled zones share: the tallest of
    /// their headers at their slots' widths.
    fn shared_headers(
        &mut self,
        members: &[Member],
        slots: &[(usize, Rect)],
        rows: usize,
    ) -> Vec<f64> {
        let mut out = alloc::vec![0.0; rows];
        for (&m, &(r, slot)) in members.iter().zip(slots) {
            if let Member::Zone(z) = m {
                if let Some((_, h)) = self.title_at(z, slot.w) {
                    out[r] = max(out[r], h);
                }
            }
        }
        out
    }

    /// Places every member of a row group: items at their natural height at the top
    /// of their slot, zones filling theirs with the row's shared header.
    fn place_members(&mut self, members: &[Member], slots: &[(usize, Rect)], rows: usize) {
        let shared = self.shared_headers(members, slots, rows);
        for (&m, &(r, slot)) in members.iter().zip(slots) {
            self.place_member(m, slot, shared[r]);
        }
    }

    fn zone_nat(&mut self, z: usize) -> ZoneNat {
        let zone = &self.spec.zones[z];
        let mut nat = ZoneNat {
            pads: [
                self.width(GutterKey::Pad(z, Side::Left)),
                self.width(GutterKey::Pad(z, Side::Right)),
                self.width(GutterKey::Pad(z, Side::Top)),
                self.width(GutterKey::Pad(z, Side::Bottom)),
            ],
            ..ZoneNat::default()
        };
        nat.members = self.spec.members(z);
        let cols = zone.cols.max(1);
        let (mut row, mut col) = (0usize, 0usize);
        for &mem in &nat.members {
            let span = match self.spec.place(mem) {
                Place::In { span, .. } => span.clamp(1, cols),
                Place::Top(_) => 1,
            };
            if col + span > cols {
                row += 1;
                col = 0;
            }
            nat.slots.push((row, col, span));
            col += span;
        }
        let rows = nat.slots.last().map_or(0, |s| s.0 + 1);
        nat.colw = alloc::vec![0.0; cols];
        nat.rowh = alloc::vec![0.0; rows];
        nat.colgap = (0..cols.saturating_sub(1))
            .map(|k| self.width(GutterKey::ColGap(z, k)))
            .collect();
        nat.rowgap = (0..rows.saturating_sub(1))
            .map(|k| self.width(GutterKey::RowGap(z, k)))
            .collect();
        let mut row_header = alloc::vec![0.0f64; rows];
        for (&mem, &(r, _, _)) in nat.members.iter().zip(&nat.slots) {
            row_header[r] = max(row_header[r], self.natural_header(mem));
        }
        for (&mem, &(r, c, span)) in nat.members.iter().zip(&nat.slots) {
            let (w, _) = self.natural(mem);
            if span == 1 {
                nat.colw[c] = max(nat.colw[c], w);
            }
            nat.rowh[r] = max(nat.rowh[r], self.natural_in_row(mem, row_header[r]));
        }
        let mut spanning: Vec<(usize, usize)> = nat
            .slots
            .iter()
            .enumerate()
            .filter(|(_, s)| s.2 > 1)
            .map(|(k, s)| (s.2, k))
            .collect();
        spanning.sort();
        for (_, k) in spanning {
            let (_, c, span) = nat.slots[k];
            let (w, _) = self.natural(nat.members[k]);
            hold(&mut nat.colw, &nat.colgap, c, span, w);
        }
        nat.inner_w = sum_with_gaps(&nat.colw, &nat.colgap);
        nat.inner_h = sum_with_gaps(&nat.rowh, &nat.rowgap);
        let [pl, pr, pt, pb] = nat.pads;
        // The title wraps at the content's width, within the title limits, so a narrow
        // column's header takes two lines rather than widening the column.
        if zone.titled() {
            if let Some(t) = &zone.title {
                let room = if nat.members.is_empty() {
                    ZONE_TITLE_MAX
                } else {
                    max(pl + nat.inner_w + pr, ZONE_TITLE_MIN)
                };
                let l = self
                    .m
                    .text(t, self.font, Weight::SemiBold, room - 2.0 * TITLE_PAD);
                nat.header_h = match zone.header {
                    Header::Bar => l.0.height + 2.0 * BAR_PAD,
                    _ => l.0.height + PLAIN_TOP,
                };
                nat.title = Some(l);
            }
        }
        let title_w = nat
            .title
            .as_ref()
            .map_or(0.0, |(l, _)| l.width + 2.0 * TITLE_PAD);
        let badge_w = if zone.icon.is_some() {
            2.0 * BADGE_R + 2.0 * TITLE_PAD
        } else {
            0.0
        };
        if nat.members.is_empty() {
            nat.w = max(title_w, max(badge_w, pl + pr));
            nat.h = if zone.header == Header::Bar {
                nat.header_h
            } else {
                nat.header_h + pt + pb
            };
        } else {
            nat.w = max(pl + nat.inner_w + pr, max(title_w, badge_w));
            nat.h = nat.header_h + pt + nat.inner_h + pb;
        }
        nat
    }

    /// An item takes its slot's width and its natural height at the slot's top; a
    /// zone fills its slot, its header `shared` tall when its row's headers are taller.
    fn place_member(&mut self, m: Member, slot: Rect, shared: f64) {
        match m {
            Member::Item(i) => {
                let rect = Rect {
                    h: min(slot.h, self.contents[i].h),
                    ..slot
                };
                let g = place_item(&self.spec.items[i], &self.contents[i], rect);
                self.items[i] = Some(g);
            }
            Member::Zone(z) => self.place_zone(z, slot, shared),
        }
    }

    fn place_zone(&mut self, z: usize, mut rect: Rect, shared: f64) {
        let zone = &self.spec.zones[z];
        let mut nat = self.nats[z].clone();
        let [pl, pr, pt, pb] = nat.pads;
        // The title rewraps at the zone's drawn width, which is never below its natural
        // width, so it takes as many lines as it did there or fewer; the header is as
        // tall as the tallest of its row, with the title centred in it.
        if let Some((l, h)) = self.title_at(z, rect.w) {
            nat.header_h = max(h, shared);
            nat.title = Some(l);
        }
        // A zone without members that draws a header bar is the bar alone.
        if nat.members.is_empty() && zone.header == Header::Bar {
            rect.h = nat.header_h;
        }
        let mut title = None;
        let mut header = None;
        if let Some((l, j)) = &nat.title {
            let (tx, ty, hr) = match zone.header {
                Header::Bar => (
                    rect.cx() - l.width / 2.0,
                    rect.y + (nat.header_h - l.height) / 2.0,
                    Rect {
                        h: nat.header_h,
                        ..rect
                    },
                ),
                _ => (
                    rect.x + TITLE_PAD,
                    rect.y + PLAIN_TOP + (nat.header_h - PLAIN_TOP - l.height) / 2.0,
                    Rect {
                        x: rect.x + TITLE_PAD,
                        y: rect.y,
                        w: l.width,
                        h: nat.header_h,
                    },
                ),
            };
            let centred = zone.header == Header::Bar;
            title = Some(lines_at(l, j, tx, ty, centred));
            header = Some(hr);
        }
        let badge = zone.icon.map(|icon| {
            (
                rect.cx(),
                rect.y,
                IconAt {
                    icon,
                    x: rect.cx() - BADGE_ICON / 2.0,
                    y: rect.y - BADGE_ICON / 2.0,
                    size: BADGE_ICON,
                },
            )
        });
        let content = Rect {
            x: rect.x + pl,
            y: rect.y + nat.header_h + pt,
            w: rect.w - pl - pr,
            h: rect.h - nat.header_h - pt - pb,
        };
        let below_header = rect.y + nat.header_h;
        for (side, r) in [
            (
                Side::Left,
                Rect {
                    x: rect.x,
                    y: below_header,
                    w: pl,
                    h: rect.b() - below_header,
                },
            ),
            (
                Side::Right,
                Rect {
                    x: rect.r() - pr,
                    y: below_header,
                    w: pr,
                    h: rect.b() - below_header,
                },
            ),
            (
                Side::Top,
                Rect {
                    x: rect.x,
                    y: below_header,
                    w: rect.w,
                    h: pt,
                },
            ),
            (
                Side::Bottom,
                Rect {
                    x: rect.x,
                    y: rect.b() - pb,
                    w: rect.w,
                    h: pb,
                },
            ),
        ] {
            if r.w > 0.0 && r.h > 0.0 && !nat.members.is_empty() {
                self.gutters.push(Gutter {
                    key: GutterKey::Pad(z, side),
                    rect: r,
                    vertical: matches!(side, Side::Left | Side::Right),
                });
            }
        }
        self.zones[z] = ZoneGeom {
            rect,
            header,
            title,
            badge,
        };
        if nat.members.is_empty() {
            return;
        }
        let mut colw = nat.colw.clone();
        let extra_w = content.w - nat.inner_w;
        if extra_w > 0.0 && !colw.is_empty() {
            let share = extra_w / colw.len() as f64;
            for w in &mut colw {
                *w += share;
            }
        }
        let mut rowh = nat.rowh.clone();
        let extra_h = content.h - nat.inner_h;
        if extra_h > 0.0 {
            // Rows holding a zone with members take the extra height, so those zones
            // fill down; items keep their natural height, so a row of items, or of
            // empty header bars, keeps its height and the rest stays below the last row.
            let stretch: Vec<bool> = (0..rowh.len())
                .map(|r| {
                    nat.members.iter().zip(&nat.slots).any(|(&mem, s)| {
                        s.0 == r
                            && matches!(mem, Member::Zone(k) if !self.nats[k].members.is_empty())
                    })
                })
                .collect();
            let n = stretch.iter().filter(|s| **s).count();
            if n > 0 {
                let share = extra_h / n as f64;
                for (h, s) in rowh.iter_mut().zip(&stretch) {
                    if *s {
                        *h += share;
                    }
                }
            }
        }
        let mut colx = Vec::with_capacity(colw.len());
        let mut x = content.x;
        for (k, w) in colw.iter().enumerate() {
            colx.push(x);
            x += w;
            if let Some(g) = nat.colgap.get(k) {
                self.gutters.push(Gutter {
                    key: GutterKey::ColGap(z, k),
                    rect: Rect {
                        x,
                        y: content.y,
                        w: *g,
                        h: content.h,
                    },
                    vertical: true,
                });
                x += g;
            }
        }
        let mut rowy = Vec::with_capacity(rowh.len());
        let mut y = content.y;
        for (k, h) in rowh.iter().enumerate() {
            rowy.push(y);
            y += h;
            if let Some(g) = nat.rowgap.get(k) {
                self.gutters.push(Gutter {
                    key: GutterKey::RowGap(z, k),
                    rect: Rect {
                        x: content.x,
                        y,
                        w: content.w,
                        h: *g,
                    },
                    vertical: false,
                });
                y += g;
            }
        }
        let slots: Vec<(usize, Rect)> = nat
            .slots
            .iter()
            .map(|&(r, c, span)| {
                let end = (c + span).min(colw.len());
                let w = sum_with_gaps(&colw[c..end], &nat.colgap[c..]);
                (
                    r,
                    Rect {
                        x: colx[c],
                        y: rowy[r],
                        w,
                        h: rowh[r],
                    },
                )
            })
            .collect();
        self.place_members(&nat.members, &slots, rowh.len());
    }
}

/// `l` with its lines' left edges and baselines, its block's top-left at (`x`, `y`);
/// `centred` centres each line in the block.
pub(crate) fn lines_at(l: &LabelLayout, joins: &[bool], x: f64, y: f64, centred: bool) -> Text {
    let mut xs = Vec::with_capacity(l.lines.len());
    let mut ys = Vec::with_capacity(l.lines.len());
    let mut top = y;
    for line in &l.lines {
        xs.push(if centred {
            x + (l.width - line.width) / 2.0
        } else {
            x
        });
        ys.push(top + line.ascent);
        top += line.height;
    }
    Text {
        label: l.clone(),
        joins: joins.to_vec(),
        xs,
        ys,
    }
}

/// The zones in order of depth, deepest first, so each zone's members are sized before it.
fn deepest_first(spec: &Spec) -> Vec<usize> {
    let mut order: Vec<(usize, usize)> = (0..spec.zones.len())
        .map(|z| (spec.ancestors(Member::Zone(z)).len(), z))
        .collect();
    order.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    order.into_iter().map(|(_, z)| z).collect()
}

/// Lays the map out at `opts.target_width` (clamped to [`MIN_WIDTH`]–[`MAX_WIDTH`]), with
/// gutters at least as wide as `widths` says.
pub fn layout(
    spec: &Spec,
    opts: &RenderOptions,
    widths: &Widths,
    diags: &mut Diagnostics,
) -> Geometry {
    let font = if opts.font_size.is_finite() && opts.font_size > 0.0 {
        opts.font_size
    } else {
        14.0
    };
    let item_size = font * ITEM_SCALE;
    let target = clamp(opts.target_width, MIN_WIDTH, MAX_WIDTH);
    let mut m = Measure {
        tolerance: text::width_tolerance(opts.font),
        diags,
    };
    let contents: Vec<Content> = spec
        .items
        .iter()
        .map(|it| content(&mut m, it, item_size))
        .collect();
    let mut cx = Ctx {
        spec,
        widths,
        m: &mut m,
        font,
        contents,
        nats: alloc::vec![ZoneNat::default(); spec.zones.len()],
        zones: alloc::vec![
            ZoneGeom {
                rect: Rect::default(),
                header: None,
                title: None,
                badge: None,
            };
            spec.zones.len()
        ],
        items: alloc::vec![None; spec.items.len()],
        gutters: Vec::new(),
    };
    for z in deepest_first(spec) {
        cx.nats[z] = cx.zone_nat(z);
    }

    // The top-level grid.
    let ncols = spec.columns.len().max(1);
    let cells: Vec<(Member, At)> = spec.top();
    let nrows = cells
        .iter()
        .map(|(_, a)| a.row + a.rows)
        .max()
        .unwrap_or(1)
        .max(1);
    let colgap: Vec<f64> = (0..ncols - 1)
        .map(|k| cx.width(GutterKey::GridCol(k)))
        .collect();
    let rowgap: Vec<f64> = (0..nrows - 1)
        .map(|k| cx.width(GutterKey::GridRow(k)))
        .collect();
    let mut colw = alloc::vec![0.0; ncols];
    let mut rowh = alloc::vec![0.0; nrows];
    let titles: Vec<Option<(LabelLayout, Vec<bool>)>> = spec
        .columns
        .iter()
        .map(|c| {
            c.title.as_ref().map(|t| {
                cx.m.text(t, font, Weight::SemiBold, COLUMN_TITLE_MAX - 2.0 * BAR_PAD)
            })
        })
        .collect();
    for (w, t) in colw.iter_mut().zip(&titles) {
        if let Some((l, _)) = t {
            *w = max(*w, l.width + 2.0 * BAR_PAD);
        }
    }
    // Titled zones that start in one grid row share one header height.
    let mut row_header = alloc::vec![0.0f64; nrows];
    for &(mem, at) in &cells {
        row_header[at.row] = max(row_header[at.row], cx.natural_header(mem));
    }
    let cell_h = |cx: &Ctx, mem: Member, at: At| cx.natural_in_row(mem, row_header[at.row]);
    for &(mem, at) in &cells {
        let (w, _) = cx.natural(mem);
        if at.span == 1 {
            colw[at.column] = max(colw[at.column], w);
        }
        if at.rows == 1 {
            rowh[at.row] = max(rowh[at.row], cell_h(&cx, mem, at));
        }
    }
    let mut wide: Vec<(usize, usize)> = cells
        .iter()
        .enumerate()
        .filter(|(_, c)| c.1.span > 1)
        .map(|(k, c)| (c.1.span, k))
        .collect();
    wide.sort();
    for (_, k) in wide {
        let (mem, at) = cells[k];
        hold(&mut colw, &colgap, at.column, at.span, cx.natural(mem).0);
    }
    let mut tall: Vec<(usize, usize)> = cells
        .iter()
        .enumerate()
        .filter(|(_, c)| c.1.rows > 1)
        .map(|(k, c)| (c.1.rows, k))
        .collect();
    tall.sort();
    for (_, k) in tall {
        let (mem, at) = cells[k];
        hold(&mut rowh, &rowgap, at.row, at.rows, cell_h(&cx, mem, at));
    }
    for w in &mut colw {
        if *w <= 0.0 {
            *w = EMPTY_COLUMN;
        }
    }
    let outer = |side| cx.width(GutterKey::Outer(side));
    let (ol, or, ot, ob) = (
        outer(Side::Left),
        outer(Side::Right),
        outer(Side::Top),
        outer(Side::Bottom),
    );
    // Columns widen, in proportion to their natural widths, toward the target width.
    let natural = 2.0 * MARGIN + ol + or + sum_with_gaps(&colw, &colgap);
    if natural < target {
        let total: f64 = colw.iter().sum();
        let extra = target - natural;
        for w in &mut colw {
            *w += min(extra * *w / total, GROW_CAP * *w);
        }
    }

    let header_h = titles
        .iter()
        .flatten()
        .map(|(l, _)| l.height + 2.0 * BAR_PAD)
        .fold(None, |a: Option<f64>, h| Some(a.map_or(h, |a| max(a, h))));
    let frame_x = MARGIN;
    let grid_x = frame_x + ol;
    let header_y = MARGIN + ot;
    let header_gap = header_h.map_or(0.0, |_| cx.width(GutterKey::HeaderGap));
    let grid_y = header_y + header_h.unwrap_or(0.0) + header_gap;
    let mut colx = Vec::with_capacity(ncols);
    let mut x = grid_x;
    for (k, w) in colw.iter().enumerate() {
        colx.push(x);
        x += w;
        if let Some(g) = colgap.get(k) {
            x += g;
        }
    }
    let grid_w = x - grid_x;
    let mut rowy = Vec::with_capacity(nrows);
    let mut y = grid_y;
    for (k, h) in rowh.iter().enumerate() {
        rowy.push(y);
        y += h;
        if let Some(g) = rowgap.get(k) {
            y += g;
        }
    }
    let grid = Rect {
        x: grid_x,
        y: grid_y,
        w: grid_w,
        h: y - grid_y,
    };
    let frame = Rect {
        x: frame_x,
        y: MARGIN,
        w: ol + grid.w + or,
        h: grid.b() + ob - MARGIN,
    };
    let strip_top = if header_h.is_some() { header_y } else { grid.y };
    for (k, g) in colgap.iter().enumerate() {
        cx.gutters.push(Gutter {
            key: GutterKey::GridCol(k),
            rect: Rect {
                x: colx[k] + colw[k],
                y: strip_top,
                w: *g,
                h: grid.b() - strip_top,
            },
            vertical: true,
        });
    }
    for (k, g) in rowgap.iter().enumerate() {
        cx.gutters.push(Gutter {
            key: GutterKey::GridRow(k),
            rect: Rect {
                x: grid.x,
                y: rowy[k] + rowh[k],
                w: grid.w,
                h: *g,
            },
            vertical: false,
        });
    }
    if let Some(h) = header_h {
        cx.gutters.push(Gutter {
            key: GutterKey::HeaderGap,
            rect: Rect {
                x: grid.x,
                y: header_y + h,
                w: grid.w,
                h: header_gap,
            },
            vertical: false,
        });
    }
    for (side, r, vertical) in [
        (
            Side::Left,
            Rect {
                x: frame.x,
                y: frame.y,
                w: ol,
                h: frame.h,
            },
            true,
        ),
        (
            Side::Right,
            Rect {
                x: grid.r(),
                y: frame.y,
                w: or,
                h: frame.h,
            },
            true,
        ),
        (
            Side::Top,
            Rect {
                x: frame.x,
                y: frame.y,
                w: frame.w,
                h: ot,
            },
            false,
        ),
        (
            Side::Bottom,
            Rect {
                x: frame.x,
                y: grid.b(),
                w: frame.w,
                h: ob,
            },
            false,
        ),
    ] {
        cx.gutters.push(Gutter {
            key: GutterKey::Outer(side),
            rect: r,
            vertical,
        });
    }

    let columns: Vec<ColumnGeom> = (0..spec.columns.len())
        .map(|c| ColumnGeom {
            x: colx[c],
            w: colw[c],
            header: titles[c].as_ref().map(|(l, j)| {
                let h = header_h.unwrap_or(0.0);
                let r = Rect {
                    x: colx[c],
                    y: header_y,
                    w: colw[c],
                    h,
                };
                let t = lines_at(l, j, r.cx() - l.width / 2.0, r.cy() - l.height / 2.0, true);
                (r, t)
            }),
        })
        .collect();
    let separators = spec
        .columns
        .iter()
        .enumerate()
        .filter(|(k, c)| c.separator && *k > 0)
        .map(|(k, _)| {
            let g = colx[k - 1] + colw[k - 1] + colgap[k - 1] / 2.0;
            (g, strip_top, grid.b())
        })
        .collect();

    let slots: Vec<(usize, Rect)> = cells
        .iter()
        .map(|&(_, at)| {
            let end_c = at.column + at.span;
            let end_r = at.row + at.rows;
            (
                at.row,
                Rect {
                    x: colx[at.column],
                    y: rowy[at.row],
                    w: sum_with_gaps(&colw[at.column..end_c], &colgap[at.column..]),
                    h: sum_with_gaps(&rowh[at.row..end_r], &rowgap[at.row..]),
                },
            )
        })
        .collect();
    let members: Vec<Member> = cells.iter().map(|&(m, _)| m).collect();
    cx.place_members(&members, &slots, nrows);

    // The step legend, below everything the flows route in.
    let mut legend = Vec::new();
    let legend_top = frame.b() + LEGEND_GAP;
    let (mut lx, mut ly, mut line_h) = (frame.x, legend_top, 0.0f64);
    for f in spec.legend() {
        let Some(note) = &spec.flows[f].note else {
            continue;
        };
        let (l, j) = cx.m.text(note, item_size, Weight::Regular, LEGEND_TEXT_MAX);
        let w = 2.0 * STEP_R + ROW_ICON_GAP + l.width;
        let h = max(2.0 * STEP_R, l.height);
        // An entry that would pass the grid's outer room starts a new line; one wider
        // than that room sits alone on its line.
        if lx > frame.x && lx + w > frame.r() {
            lx = frame.x;
            ly += line_h + ICON_GAP;
            line_h = 0.0;
        }
        let text = lines_at(
            &l,
            &j,
            lx + 2.0 * STEP_R + ROW_ICON_GAP,
            ly + (h - l.height) / 2.0,
            false,
        );
        legend.push(LegendEntry {
            flow: f,
            cx: lx + STEP_R,
            cy: ly + h / 2.0,
            text,
        });
        lx += w + LEGEND_ENTRY_GAP;
        line_h = max(line_h, h);
    }
    let bottom = if legend.is_empty() {
        frame.b()
    } else {
        ly + line_h
    };
    let right = legend.iter().fold(frame.r(), |a, e| {
        max(
            a,
            e.text.xs.first().copied().unwrap_or(0.0) + e.text.label.width,
        )
    });
    let items = cx
        .items
        .into_iter()
        .map(|g| {
            g.unwrap_or(ItemGeom {
                rect: Rect::default(),
                icon: None,
                markers: Vec::new(),
                text: Text::default(),
            })
        })
        .collect();
    Geometry {
        width: right + MARGIN,
        height: bottom + MARGIN,
        font_size: font,
        item_size,
        detail_size: item_size * DETAIL_SCALE,
        grid,
        frame,
        columns,
        header: header_h.map(|h| Rect {
            x: grid.x,
            y: header_y,
            w: grid.w,
            h,
        }),
        zones: cx.zones,
        items,
        gutters: cx.gutters,
        separators,
        legend,
    }
}
