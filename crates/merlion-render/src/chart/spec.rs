//! The typed `merlion-chart/1` spec, read from JSON (specs/chart.md#spec).
//!
//! Reading checks shape only: member names, member types and the combinations each mark
//! accepts. An unknown member is an error, so a misspelt key never silently draws a
//! different chart. Cell values are checked against their axis in [`super::resolve`].

use alloc::string::String;
use alloc::vec::Vec;

use super::json::{self, Kind, Value};
use crate::diag::{Diagnostics, Severity};

/// Codes (specs/chart.md#diagnostics).
pub const E_JSON: &str = "E020";
pub const E_SPEC: &str = "E021";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScaleType {
    Band,
    Linear,
    /// Positive numbers placed by `log10` (specs/chart.md#log-axes).
    Log,
    Time,
}

impl ScaleType {
    pub fn as_str(self) -> &'static str {
        match self {
            ScaleType::Band => "band",
            ScaleType::Linear => "linear",
            ScaleType::Log => "log",
            ScaleType::Time => "time",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NumberFormat {
    pub decimals: Option<u8>,
    pub prefix: String,
    pub suffix: String,
    pub group: bool,
}

/// A literal as written in the spec: a string or a number lexeme, with its byte span.
#[derive(Clone, Debug, PartialEq)]
pub struct Lit {
    pub text: String,
    pub is_number: bool,
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Axis {
    pub scale: ScaleType,
    pub label: Option<String>,
    pub domain: Option<Vec<Lit>>,
    pub zero: Option<bool>,
    pub format: NumberFormat,
    pub time_format: Option<String>,
    pub start: usize,
    pub end: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Channel {
    Field(String),
    Const(Lit),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkType {
    Bar,
    Line,
    Area,
    Dot,
    Interval,
    Rule,
    Span,
    Candlestick,
    /// A bridge: each bar starts where the previous one ended (specs/chart.md#waterfalls).
    Waterfall,
    /// Each category's values as quartiles, whiskers and outliers (specs/chart.md#box-plots).
    Boxplot,
    /// Rows binned on a linear `x` axis and counted (specs/chart.md#histograms).
    Histogram,
}

impl MarkType {
    pub fn as_str(self) -> &'static str {
        match self {
            MarkType::Bar => "bar",
            MarkType::Line => "line",
            MarkType::Area => "area",
            MarkType::Dot => "dot",
            MarkType::Interval => "interval",
            MarkType::Rule => "rule",
            MarkType::Span => "span",
            MarkType::Candlestick => "candlestick",
            MarkType::Waterfall => "waterfall",
            MarkType::Boxplot => "boxplot",
            MarkType::Histogram => "histogram",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Series,
    Neutral,
    Accent,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub kind: MarkType,
    pub x: Option<Channel>,
    pub y: Option<Channel>,
    pub x2: Option<Channel>,
    pub y2: Option<Channel>,
    /// A candlestick's four values, on the `y` axis.
    pub open: Option<Channel>,
    pub high: Option<Channel>,
    pub low: Option<Channel>,
    pub close: Option<Channel>,
    pub series: Option<Channel>,
    /// A dot's size: each circle's area is proportional to its value
    /// (specs/chart.md#bubbles).
    pub size: Option<Channel>,
    /// A waterfall's field naming each row's role: `relative`, `total` or `absolute`.
    pub measure: Option<String>,
    pub label: Option<String>,
    pub text: Option<String>,
    pub tone: Tone,
    pub thickness: Option<f64>,
    pub dash: bool,
    /// `stack: true`: segments of one category or x stack from zero in series order.
    /// `stack: "normalize"` sets it too.
    pub stack: bool,
    /// `stack: "normalize"`: each stack runs from 0 to 100% of its own total
    /// (specs/chart.md#normalised-stacks).
    pub normalize: bool,
    /// `total: true` on a stacked bar: each stack's sum is written beyond its end; on a
    /// waterfall, each total and absolute bar's sum is.
    pub total: bool,
    /// A histogram's bins: `bin.step` and `bin.anchor` as written.
    pub bin: Option<Bin>,
    pub start: usize,
    pub end: usize,
}

/// A histogram's `bin` object (specs/chart.md#histograms): the width of every bin and a
/// value that falls on an edge, each as written; `None` takes the default.
#[derive(Clone, Debug, PartialEq)]
pub struct Bin {
    pub step: Option<Lit>,
    pub anchor: Option<Lit>,
}

/// One cell of a data row.
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Null,
    Str(String),
    /// A JSON number, as written.
    Num(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub cells: Vec<(String, Cell, usize, usize)>,
    pub start: usize,
    pub end: usize,
}

impl Row {
    pub fn get(&self, field: &str) -> Option<(&Cell, usize, usize)> {
        self.cells
            .iter()
            .find(|(k, ..)| k == field)
            .map(|(_, c, s, e)| (c, *s, *e))
    }
}

/// Small multiples: one panel per value of a field, every panel on the same scales
/// (specs/chart.md#facets).
#[derive(Clone, Debug, PartialEq)]
pub struct Facet {
    /// The field whose value names each row's panel.
    pub field: String,
    /// The most columns of panels, as authored.
    pub columns: Option<u8>,
    /// Panel values in drawing order, as written.
    pub domain: Option<Vec<Lit>>,
    /// The span of the `field` member's value.
    pub field_at: (usize, usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    pub title: String,
    pub description: Option<String>,
    pub x: Axis,
    pub y: Axis,
    pub data: Vec<Row>,
    pub marks: Vec<Mark>,
    pub series_domain: Option<Vec<Lit>>,
    pub legend: Option<bool>,
    pub height: Option<f64>,
    /// One panel per value of a field.
    pub facet: Option<Facet>,
    /// The size scale of sized dots: the top-level `size` object.
    pub size: Option<SizeScale>,
}

/// The size scale shared by every sized dot of a chart (specs/chart.md#bubbles).
#[derive(Clone, Debug, PartialEq)]
pub struct SizeScale {
    /// The legend's title.
    pub label: Option<String>,
    /// The value that takes the largest radius, as written; `None` means the largest
    /// drawn value.
    pub max: Option<Lit>,
    pub start: usize,
    pub end: usize,
}

/// The one mark of an arc chart (specs/chart.md#arcs). Every channel is a field name.
#[derive(Clone, Debug, PartialEq)]
pub struct ArcMark {
    pub theta: String,
    pub series: String,
    pub label: Option<String>,
    /// A field whose cells are `"series"` or `"neutral"`.
    pub tone: Option<String>,
    /// The hole's radius as a share of the outer radius; 0 draws a pie.
    pub inner: f64,
    pub centre: Option<String>,
    pub start: usize,
    pub end: usize,
}

/// A chart without axes: one ring of slices (specs/chart.md#arcs).
#[derive(Clone, Debug, PartialEq)]
pub struct ArcSpec {
    pub title: String,
    pub description: Option<String>,
    pub data: Vec<Row>,
    pub mark: ArcMark,
    pub series_domain: Option<Vec<Lit>>,
    pub legend: Option<bool>,
}

/// How a cell chart maps a value to a shade (specs/chart.md#heatmaps).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillType {
    /// From a light shade at the low end to the full `accent` role at the high end.
    Sequential,
    /// Away from a midpoint: the `danger` role below it, the `accent` role above it.
    Diverging,
}

impl FillType {
    pub fn as_str(self) -> &'static str {
        match self {
            FillType::Sequential => "sequential",
            FillType::Diverging => "diverging",
        }
    }
}

/// The fill scale of a cell chart: the top-level `fill` object.
#[derive(Clone, Debug, PartialEq)]
pub struct FillScale {
    pub kind: FillType,
    /// `[min, max]` as written.
    pub domain: Option<Vec<Lit>>,
    /// The midpoint of a diverging scale as written; `None` means 0.
    pub mid: Option<Lit>,
    /// The legend's title.
    pub label: Option<String>,
}

/// The one mark of a cell chart (specs/chart.md#heatmaps). Every channel is a field name.
#[derive(Clone, Debug, PartialEq)]
pub struct CellMark {
    pub x: String,
    pub y: String,
    /// The field whose value sets the cell's shade.
    pub fill: String,
    pub label: Option<String>,
    pub start: usize,
    pub end: usize,
}

/// A grid of cells on two band axes (specs/chart.md#heatmaps).
#[derive(Clone, Debug, PartialEq)]
pub struct CellSpec {
    pub title: String,
    pub description: Option<String>,
    pub x: Axis,
    pub y: Axis,
    pub fill: FillScale,
    pub data: Vec<Row>,
    pub mark: CellMark,
    pub legend: Option<bool>,
}

/// The kinds of chart a spec can hold.
#[derive(Clone, Debug, PartialEq)]
pub enum Chart {
    /// Marks on an `x` and a `y` axis.
    Axes(Spec),
    /// One `arc` mark and no axes.
    Arc(ArcSpec),
    /// One `cell` mark on two band axes.
    Cell(CellSpec),
}

/// The default hole of an arc: a donut.
pub const ARC_INNER: f64 = 0.6;

/// Limits of one spec (specs/chart.md#limits).
pub const MAX_ROWS: usize = json::MAX_ITEMS;
pub const MAX_MARKS: usize = 16;
pub const MAX_FIELDS: usize = json::MAX_MEMBERS;
pub const MAX_TITLE: usize = 200;
pub const MAX_DESCRIPTION: usize = 2_000;
pub const MAX_LABEL: usize = 80;
pub const MAX_AFFIX: usize = 8;
/// Panels of a faceted chart (specs/chart.md#facets).
pub const MAX_PANELS: usize = 24;
/// The most columns of panels an author can ask for.
pub const MAX_COLUMNS: u8 = 8;

/// Every member a mark object can have; each mark type accepts a subset.
const MARK_MEMBERS: [&str; 20] = [
    "type",
    "x",
    "y",
    "x2",
    "y2",
    "series",
    "size",
    "label",
    "text",
    "tone",
    "thickness",
    "dash",
    "stack",
    "total",
    "open",
    "high",
    "low",
    "close",
    "measure",
    "bin",
];

struct Reader<'a> {
    positions: json::Positions<'a>,
    diags: &'a mut Diagnostics,
}

impl Reader<'_> {
    fn error(&mut self, start: usize, end: usize, path: &str, message: &str) {
        self.diags.emit_lazy(Severity::Error, E_SPEC, || {
            (
                self.positions.span(start, end),
                alloc::format!("`{}`: {}", path, message),
            )
        });
    }

    fn members<'v>(&mut self, v: &'v Value, path: &str) -> Option<&'v [(String, Value)]> {
        match &v.kind {
            Kind::Obj(m) => Some(m),
            _ => {
                self.error(
                    v.start,
                    v.end,
                    path,
                    &alloc::format!("expected an object, found {}", v.type_name()),
                );
                None
            }
        }
    }

    /// Reports every member of `members` whose name is not in `known`.
    fn known(&mut self, members: &[(String, Value)], known: &[&str], path: &str) {
        for (k, v) in members {
            if !known.contains(&k.as_str()) {
                self.diags.emit_lazy(Severity::Error, E_SPEC, || {
                    (
                        self.positions.span(v.start, v.end),
                        alloc::format!(
                            "`{}`: unknown member; expected one of {}",
                            child(path, k),
                            known.join(", ")
                        ),
                    )
                });
            }
        }
    }

    fn string(&mut self, v: &Value, path: &str, max: usize) -> Option<String> {
        match &v.kind {
            Kind::Str(s) if s.trim().is_empty() => {
                self.error(v.start, v.end, path, "must not be empty");
                None
            }
            Kind::Str(s) if s.chars().count() > max => {
                self.error(
                    v.start,
                    v.end,
                    path,
                    &alloc::format!("longer than {} characters", max),
                );
                None
            }
            Kind::Str(s) => Some(String::from(s.trim())),
            _ => {
                self.error(
                    v.start,
                    v.end,
                    path,
                    &alloc::format!("expected a string, found {}", v.type_name()),
                );
                None
            }
        }
    }

    fn boolean(&mut self, v: &Value, path: &str) -> Option<bool> {
        match v.kind {
            Kind::Bool(b) => Some(b),
            _ => {
                self.error(
                    v.start,
                    v.end,
                    path,
                    &alloc::format!("expected a boolean, found {}", v.type_name()),
                );
                None
            }
        }
    }

    fn number(&mut self, v: &Value, path: &str, lo: f64, hi: f64) -> Option<f64> {
        let parsed = match &v.kind {
            Kind::Num(n) => n.parse::<f64>().ok(),
            _ => None,
        };
        match parsed {
            Some(n) if n.is_finite() && (lo..=hi).contains(&n) => Some(n),
            Some(_) => {
                let mut range = String::new();
                crate::numfmt::push_num(&mut range, lo);
                range.push_str(" to ");
                crate::numfmt::push_num(&mut range, hi);
                self.error(
                    v.start,
                    v.end,
                    path,
                    &alloc::format!("must be a number from {}", range),
                );
                None
            }
            None => {
                self.error(
                    v.start,
                    v.end,
                    path,
                    &alloc::format!("expected a number, found {}", v.type_name()),
                );
                None
            }
        }
    }

    fn lit(&mut self, v: &Value, path: &str) -> Option<Lit> {
        match &v.kind {
            Kind::Str(s) => Some(Lit {
                text: s.clone(),
                is_number: false,
                start: v.start,
                end: v.end,
            }),
            Kind::Num(n) => Some(Lit {
                text: n.clone(),
                is_number: true,
                start: v.start,
                end: v.end,
            }),
            _ => {
                self.error(
                    v.start,
                    v.end,
                    path,
                    &alloc::format!("expected a string or a number, found {}", v.type_name()),
                );
                None
            }
        }
    }

    fn lits(&mut self, v: &Value, path: &str, min: usize, max: usize) -> Option<Vec<Lit>> {
        let Kind::Arr(items) = &v.kind else {
            self.error(
                v.start,
                v.end,
                path,
                &alloc::format!("expected an array, found {}", v.type_name()),
            );
            return None;
        };
        if items.len() < min || items.len() > max {
            let msg = if min == max {
                alloc::format!("expected {} items, found {}", min, items.len())
            } else {
                alloc::format!("expected {} to {} items, found {}", min, max, items.len())
            };
            self.error(v.start, v.end, path, &msg);
            return None;
        }
        let mut out = Vec::with_capacity(items.len());
        let mut ok = true;
        for (i, it) in items.iter().enumerate() {
            match self.lit(it, &index(path, i)) {
                Some(l) => out.push(l),
                None => ok = false,
            }
        }
        ok.then_some(out)
    }

    fn format(&mut self, v: &Value, path: &str) -> Option<NumberFormat> {
        let m = self.members(v, path)?;
        self.known(m, &["decimals", "prefix", "suffix", "group"], path);
        let mut f = NumberFormat {
            group: true,
            ..NumberFormat::default()
        };
        for (k, v) in m {
            let p = child(path, k);
            match k.as_str() {
                "decimals" => match &v.kind {
                    Kind::Num(n) if n.len() == 1 && matches!(n.as_bytes()[0], b'0'..=b'6') => {
                        f.decimals = Some(n.as_bytes()[0] - b'0')
                    }
                    _ => self.error(v.start, v.end, &p, "must be a whole number from 0 to 6"),
                },
                "prefix" => f.prefix = self.affix(v, &p)?,
                "suffix" => f.suffix = self.affix(v, &p)?,
                "group" => f.group = self.boolean(v, &p)?,
                _ => {}
            }
        }
        Some(f)
    }

    fn affix(&mut self, v: &Value, path: &str) -> Option<String> {
        match &v.kind {
            Kind::Str(s) if s.chars().count() <= MAX_AFFIX => Some(s.clone()),
            Kind::Str(_) => {
                self.error(
                    v.start,
                    v.end,
                    path,
                    &alloc::format!("longer than {} characters", MAX_AFFIX),
                );
                None
            }
            _ => {
                self.error(
                    v.start,
                    v.end,
                    path,
                    &alloc::format!("expected a string, found {}", v.type_name()),
                );
                None
            }
        }
    }

    fn axis(&mut self, v: &Value, path: &str) -> Option<Axis> {
        let m = self.members(v, path)?;
        self.known(m, &["type", "label", "domain", "zero", "format"], path);
        let scale = match m.iter().find(|(k, _)| k == "type") {
            Some((_, t)) => match t.as_str() {
                Some("band") => ScaleType::Band,
                Some("linear") => ScaleType::Linear,
                Some("log") => ScaleType::Log,
                Some("time") => ScaleType::Time,
                _ => {
                    self.error(
                        t.start,
                        t.end,
                        &child(path, "type"),
                        "expected \"band\", \"linear\", \"log\" or \"time\"",
                    );
                    return None;
                }
            },
            None => {
                self.error(v.start, v.end, path, "missing member `type`");
                return None;
            }
        };
        let mut axis = Axis {
            scale,
            label: None,
            domain: None,
            zero: None,
            format: NumberFormat {
                group: true,
                ..NumberFormat::default()
            },
            time_format: None,
            start: v.start,
            end: v.end,
        };
        for (k, v) in m {
            let p = child(path, k);
            match k.as_str() {
                "label" => axis.label = self.string(v, &p, MAX_LABEL),
                "domain" => {
                    axis.domain = match scale {
                        ScaleType::Band => self.lits(v, &p, 1, super::MAX_CATEGORIES),
                        _ => self.lits(v, &p, 2, 2),
                    }
                }
                "zero" if scale == ScaleType::Linear => axis.zero = self.boolean(v, &p),
                "zero" if scale == ScaleType::Log => {
                    self.error(v.start, v.end, &p, "a log axis has no zero")
                }
                "zero" => self.error(v.start, v.end, &p, "applies only to a linear axis"),
                "format" => match scale {
                    ScaleType::Linear | ScaleType::Log => {
                        if let Some(f) = self.format(v, &p) {
                            axis.format = f;
                        }
                    }
                    ScaleType::Time => {
                        let f = self.string(v, &p, 32);
                        if let Some(f) = &f {
                            if crate::model::gantt::calendar::format_axis(0, f).is_none() {
                                self.error(v.start, v.end, &p, "unsupported time format");
                            }
                        }
                        axis.time_format = f;
                    }
                    ScaleType::Band => {
                        self.error(v.start, v.end, &p, "does not apply to a band axis")
                    }
                },
                _ => {}
            }
        }
        Some(axis)
    }

    fn channel(&mut self, v: &Value, path: &str) -> Option<Channel> {
        match &v.kind {
            Kind::Str(s) if !s.is_empty() && s.chars().count() <= 64 => {
                Some(Channel::Field(s.clone()))
            }
            Kind::Obj(m) => {
                self.known(m, &["value"], path);
                match m.iter().find(|(k, _)| k == "value") {
                    Some((_, c)) => self.lit(c, &child(path, "value")).map(Channel::Const),
                    None => {
                        self.error(v.start, v.end, path, "missing member `value`");
                        None
                    }
                }
            }
            _ => {
                self.error(
                    v.start,
                    v.end,
                    path,
                    "expected a field name or {\"value\": …}",
                );
                None
            }
        }
    }

    fn field(&mut self, v: &Value, path: &str) -> Option<String> {
        match &v.kind {
            Kind::Str(s) if !s.is_empty() && s.chars().count() <= 64 => Some(s.clone()),
            _ => {
                self.error(v.start, v.end, path, "expected a field name");
                None
            }
        }
    }

    fn mark(&mut self, v: &Value, path: &str) -> Option<Mark> {
        let m = self.members(v, path)?;
        self.known(m, &MARK_MEMBERS, path);
        let kind = match m.iter().find(|(k, _)| k == "type") {
            Some((_, t)) => match t.as_str() {
                Some("bar") => MarkType::Bar,
                Some("line") => MarkType::Line,
                Some("area") => MarkType::Area,
                Some("dot") => MarkType::Dot,
                Some("interval") => MarkType::Interval,
                Some("rule") => MarkType::Rule,
                Some("span") => MarkType::Span,
                Some("candlestick") => MarkType::Candlestick,
                Some("waterfall") => MarkType::Waterfall,
                Some("boxplot") => MarkType::Boxplot,
                Some("histogram") => MarkType::Histogram,
                _ => {
                    self.error(
                        t.start,
                        t.end,
                        &child(path, "type"),
                        "expected \"bar\", \"line\", \"area\", \"dot\", \"interval\", \"rule\", \"span\", \"candlestick\", \"waterfall\", \"boxplot\", \"histogram\", \"arc\" or \"cell\"",
                    );
                    return None;
                }
            },
            None => {
                self.error(v.start, v.end, path, "missing member `type`");
                return None;
            }
        };
        let mut mark = Mark {
            kind,
            x: None,
            y: None,
            x2: None,
            y2: None,
            open: None,
            high: None,
            low: None,
            close: None,
            series: None,
            size: None,
            measure: None,
            label: None,
            text: None,
            tone: Tone::Series,
            thickness: None,
            dash: false,
            stack: false,
            normalize: false,
            total: false,
            bin: None,
            start: v.start,
            end: v.end,
        };
        for (k, v) in m {
            let p = child(path, k);
            match k.as_str() {
                "x" => mark.x = self.channel(v, &p),
                "y" => mark.y = self.channel(v, &p),
                "x2" => mark.x2 = self.channel(v, &p),
                "y2" => mark.y2 = self.channel(v, &p),
                "open" => mark.open = self.channel(v, &p),
                "high" => mark.high = self.channel(v, &p),
                "low" => mark.low = self.channel(v, &p),
                "close" => mark.close = self.channel(v, &p),
                "series" => mark.series = self.channel(v, &p),
                "size" => mark.size = self.channel(v, &p),
                "measure" => mark.measure = self.field(v, &p),
                "label" => mark.label = self.field(v, &p),
                "text" => mark.text = self.string(v, &p, MAX_LABEL),
                "tone" => match v.as_str() {
                    Some("series") => mark.tone = Tone::Series,
                    Some("neutral") => mark.tone = Tone::Neutral,
                    Some("accent") => mark.tone = Tone::Accent,
                    _ => self.error(
                        v.start,
                        v.end,
                        &p,
                        "expected \"series\", \"neutral\" or \"accent\"",
                    ),
                },
                "thickness" => mark.thickness = self.number(v, &p, 1.0, 40.0),
                "dash" => mark.dash = self.boolean(v, &p).unwrap_or(false),
                "stack" => match &v.kind {
                    Kind::Bool(b) => mark.stack = *b,
                    Kind::Str(s) if s == "normalize" => {
                        mark.stack = true;
                        mark.normalize = true;
                    }
                    _ => self.error(v.start, v.end, &p, "expected true, false or \"normalize\""),
                },
                "total" => mark.total = self.boolean(v, &p).unwrap_or(false),
                "bin" => mark.bin = self.bin(v, &p),
                _ => {}
            }
        }
        self.check_mark(&mark, m, path);
        Some(mark)
    }

    /// The members each mark type requires and accepts (specs/chart.md#marks).
    fn check_mark(&mut self, mark: &Mark, m: &[(String, Value)], path: &str) {
        use MarkType::*;
        let has = |k: &str| m.iter().any(|(n, _)| n == k);
        let require = |r: &mut Self, k: &str| {
            if !has(k) {
                r.error(
                    mark.start,
                    mark.end,
                    path,
                    &alloc::format!("a {} mark needs `{}`", mark.kind.as_str(), k),
                );
            }
        };
        let allowed: &[&str] = match mark.kind {
            Bar => &[
                "type", "x", "y", "series", "label", "tone", "stack", "total",
            ],
            Line => &["type", "x", "y", "series", "label", "tone", "dash"],
            Area => &["type", "x", "y", "y2", "series", "tone", "stack"],
            Dot => &["type", "x", "y", "series", "size", "label", "tone"],
            Interval => &[
                "type",
                "x",
                "y",
                "x2",
                "y2",
                "series",
                "label",
                "tone",
                "thickness",
            ],
            Rule => &["type", "x", "y", "text", "tone", "dash", "thickness"],
            Span => &["type", "x", "y", "x2", "y2", "text"],
            // A candle's colour comes from its direction, so it takes no `series` or `tone`.
            Candlestick => &["type", "x", "open", "high", "low", "close", "label"],
            // A bar's direction sets its colour, and every row is one bar of one running sum.
            Waterfall => &["type", "x", "y", "measure", "label", "total"],
            // A box summarises many rows, so no one row's label belongs beside it.
            Boxplot => &["type", "x", "y", "series", "tone"],
            // A bin's height is its count of rows, so a histogram reads `x` alone.
            Histogram => &["type", "x", "bin", "tone"],
        };
        for (k, v) in m {
            if !allowed.contains(&k.as_str()) && MARK_MEMBERS.contains(&k.as_str()) {
                self.error(
                    v.start,
                    v.end,
                    &child(path, k),
                    &alloc::format!("does not apply to a {} mark", mark.kind.as_str()),
                );
            }
        }
        self.check_stack(mark, m, path);
        match mark.kind {
            Bar | Line | Area | Dot => {
                require(self, "x");
                require(self, "y");
            }
            Interval => {
                require(self, "x");
                require(self, "y");
                if has("x2") == has("y2") {
                    self.error(
                        mark.start,
                        mark.end,
                        path,
                        "an interval mark needs exactly one of `x2` and `y2`",
                    );
                }
            }
            Rule => {
                if has("x") == has("y") {
                    self.error(
                        mark.start,
                        mark.end,
                        path,
                        "a rule mark needs exactly one of `x` and `y`",
                    );
                }
            }
            Candlestick => {
                for k in ["x", "open", "high", "low", "close"] {
                    require(self, k);
                }
            }
            Waterfall | Boxplot => {
                require(self, "x");
                require(self, "y");
                // Each row is one bar, or one value of a box, so a constant category or
                // value has no meaning.
                let why = if mark.kind == Waterfall {
                    "a waterfall draws one bar per row, so it takes a field name, not a constant"
                } else {
                    "a box plot summarises one value per row, so it takes a field name, not a constant"
                };
                for (k, v) in m.iter().filter(|(k, _)| k == "x" || k == "y") {
                    if matches!(v.kind, Kind::Obj(_)) {
                        self.error(v.start, v.end, &child(path, k), why);
                    }
                }
            }
            Histogram => {
                require(self, "x");
                // Each row is one value to bin, so a constant has no distribution.
                if let Some((k, v)) = m.iter().find(|(k, _)| k == "x") {
                    if matches!(v.kind, Kind::Obj(_)) {
                        self.error(
                            v.start,
                            v.end,
                            &child(path, k),
                            "a histogram bins one value per row, so it takes a field name, not a constant",
                        );
                    }
                }
            }
            Span => {
                let xs = has("x") && has("x2");
                let ys = has("y") && has("y2");
                let any_x = has("x") || has("x2");
                let any_y = has("y") || has("y2");
                if xs == ys || (xs && any_y) || (ys && any_x) {
                    self.error(
                        mark.start,
                        mark.end,
                        path,
                        "a span mark needs `x` and `x2`, or `y` and `y2`",
                    );
                }
            }
        }
    }

    /// Which marks can stack (specs/chart.md#stacking). Members on marks that do not
    /// take them at all are reported by [`Self::check_mark`].
    fn check_stack(&mut self, mark: &Mark, m: &[(String, Value)], path: &str) {
        let member = |k: &str| m.iter().find(|(n, _)| n == k).map(|(_, v)| v);
        if !matches!(mark.kind, MarkType::Bar | MarkType::Area) {
            return;
        }
        if mark.stack {
            let at = member("stack").map_or((mark.start, mark.end), |v| (v.start, v.end));
            let p = child(path, "stack");
            if mark.series.is_none() {
                self.error(
                    at.0,
                    at.1,
                    &p,
                    "stacking needs `series`: series set the order segments stack in",
                );
            }
            if mark.kind == MarkType::Area && mark.y2.is_some() {
                self.error(
                    at.0,
                    at.1,
                    &p,
                    "an area with `y2` spans two values, so it cannot stack",
                );
            }
            if mark.kind == MarkType::Bar && mark.label.is_some() {
                if let Some(v) = member("label") {
                    self.error(
                        v.start,
                        v.end,
                        &child(path, "label"),
                        "a stacked bar does not take `label`; `total` writes each stack's sum",
                    );
                }
            }
        } else if mark.kind == MarkType::Bar && mark.total {
            if let Some(v) = member("total") {
                self.error(v.start, v.end, &child(path, "total"), "needs `stack: true`");
            }
        }
    }

    /// A histogram's `bin` object: `step` and `anchor`, each a string or a number; their
    /// values are checked against the `x` axis in [`super::histogram`].
    fn bin(&mut self, v: &Value, path: &str) -> Option<Bin> {
        let m = self.members(v, path)?;
        self.known(m, &["step", "anchor"], path);
        let mut bin = Bin {
            step: None,
            anchor: None,
        };
        for (k, v) in m {
            let p = child(path, k);
            match k.as_str() {
                "step" => bin.step = self.lit(v, &p),
                "anchor" => bin.anchor = self.lit(v, &p),
                _ => {}
            }
        }
        Some(bin)
    }

    /// The arc mark (specs/chart.md#arcs).
    fn arc_mark(&mut self, v: &Value, path: &str) -> Option<ArcMark> {
        let m = self.members(v, path)?;
        self.known(
            m,
            &[
                "type", "theta", "series", "label", "tone", "inner", "centre",
            ],
            path,
        );
        let mut mark = ArcMark {
            theta: String::new(),
            series: String::new(),
            label: None,
            tone: None,
            inner: ARC_INNER,
            centre: None,
            start: v.start,
            end: v.end,
        };
        let mut centre_at = None;
        for (k, v) in m {
            let p = child(path, k);
            match k.as_str() {
                "theta" => mark.theta = self.field(v, &p).unwrap_or_default(),
                "series" => mark.series = self.field(v, &p).unwrap_or_default(),
                "label" => mark.label = self.field(v, &p),
                "tone" => mark.tone = self.field(v, &p),
                "inner" => {
                    if let Some(n) = self.number(v, &p, 0.0, 0.9) {
                        mark.inner = n;
                    }
                }
                "centre" => {
                    mark.centre = self.string(v, &p, MAX_LABEL);
                    centre_at = Some((v.start, v.end));
                }
                _ => {}
            }
        }
        for k in ["theta", "series"] {
            if !m.iter().any(|(n, _)| n == k) {
                self.error(
                    mark.start,
                    mark.end,
                    path,
                    &alloc::format!("an arc mark needs `{}`", k),
                );
            }
        }
        if let Some((s, e)) = centre_at {
            if mark.inner == 0.0 {
                self.error(
                    s,
                    e,
                    &child(path, "centre"),
                    "needs a hole: a pie (`inner: 0`) has none",
                );
            }
        }
        Some(mark)
    }

    /// The marks of an arc chart: exactly one, the arc.
    fn arc_marks(&mut self, v: &Value) -> Option<ArcMark> {
        let Kind::Arr(items) = &v.kind else {
            return None;
        };
        if items.len() > MAX_MARKS {
            self.error(
                v.start,
                v.end,
                "/marks",
                &alloc::format!("expected 1 to {} marks, found {}", MAX_MARKS, items.len()),
            );
            return None;
        }
        let mut arc = None;
        let mut seen = false;
        for (i, it) in items.iter().enumerate() {
            let path = index("/marks", i);
            let kind = match &it.kind {
                Kind::Obj(m) => m
                    .iter()
                    .find(|(k, _)| k == "type")
                    .and_then(|(_, t)| t.as_str()),
                _ => None,
            };
            match kind {
                Some("arc") if !seen => {
                    seen = true;
                    arc = self.arc_mark(it, &path);
                }
                Some("arc") => self.error(it.start, it.end, &path, "a chart holds one arc"),
                Some(other) => {
                    let msg = alloc::format!(
                        "an arc draws without axes, so it cannot share a chart with a {} mark",
                        crate::diag::excerpt(other)
                    );
                    self.error(it.start, it.end, &path, &msg);
                }
                None => {
                    self.error(
                        it.start,
                        it.end,
                        &path,
                        "an arc draws without axes, so it cannot share a chart with another mark",
                    );
                }
            }
        }
        arc
    }

    /// An arc chart's members (specs/chart.md#the-chart): no axes and no `height`.
    fn arc_chart(&mut self, root: &Value, m: &[(String, Value)]) -> Option<ArcSpec> {
        let get = |k: &str| m.iter().find(|(n, _)| n == k).map(|(_, v)| v);
        for k in ["x", "y", "height"] {
            if let Some(v) = get(k) {
                self.error(
                    v.start,
                    v.end,
                    &child("", k),
                    "does not apply to an arc chart, which has no axes",
                );
            }
        }
        self.no_fill(m);
        self.no_facet(
            m,
            "does not apply to an arc chart: small multiples repeat a chart's axes, and a ring has none",
        );
        self.no_size(m);
        let (title, description) = self.head(root, m);
        let data = self.rows(root, get("data"));
        let mark = get("marks").and_then(|v| self.arc_marks(v));
        let series_domain = get("series").and_then(|v| self.series_domain(v));
        let legend = get("legend").and_then(|v| self.boolean(v, "/legend"));
        if self.diags.has_errors() {
            return None;
        }
        Some(ArcSpec {
            title: title?,
            description,
            data,
            mark: mark?,
            series_domain,
            legend,
        })
    }

    /// The `facet` object (specs/chart.md#facets): a field, and optionally the most columns
    /// and the panel values in order.
    fn facet(&mut self, v: &Value) -> Option<Facet> {
        let m = self.members(v, "/facet")?;
        self.known(m, &["field", "columns", "domain"], "/facet");
        let mut facet = Facet {
            field: String::new(),
            columns: None,
            domain: None,
            field_at: (v.start, v.end),
        };
        let mut ok = true;
        for (k, v) in m {
            let p = child("/facet", k);
            match k.as_str() {
                "field" => match self.field(v, &p) {
                    Some(f) => {
                        facet.field = f;
                        facet.field_at = (v.start, v.end);
                    }
                    None => ok = false,
                },
                "columns" => match &v.kind {
                    Kind::Num(n)
                        if n.len() == 1
                            && (b'1'..=b'0' + MAX_COLUMNS).contains(&n.as_bytes()[0]) =>
                    {
                        facet.columns = Some(n.as_bytes()[0] - b'0')
                    }
                    _ => {
                        ok = false;
                        self.error(
                            v.start,
                            v.end,
                            &p,
                            &alloc::format!("must be a whole number from 1 to {}", MAX_COLUMNS),
                        )
                    }
                },
                "domain" => {
                    facet.domain = self.lits(v, &p, 1, MAX_PANELS);
                    ok &= facet.domain.is_some();
                }
                _ => {}
            }
        }
        if !m.iter().any(|(k, _)| k == "field") {
            ok = false;
            self.error(v.start, v.end, "/facet", "missing member `field`");
        }
        ok.then_some(facet)
    }

    /// `facet` on a chart that has no axes to repeat: an arc or a heatmap.
    fn no_facet(&mut self, m: &[(String, Value)], why: &str) {
        if let Some((_, v)) = m.iter().find(|(n, _)| n == "facet") {
            self.error(v.start, v.end, "/facet", why);
        }
    }

    /// `fill` outside a cell chart, which has the only fill scale.
    fn no_fill(&mut self, m: &[(String, Value)]) {
        if let Some((_, v)) = m.iter().find(|(n, _)| n == "fill") {
            self.error(
                v.start,
                v.end,
                "/fill",
                "applies only to a chart with a cell mark",
            );
        }
    }

    /// `size` outside a chart with axes, which alone draws dots.
    fn no_size(&mut self, m: &[(String, Value)]) {
        if let Some((_, v)) = m.iter().find(|(n, _)| n == "size") {
            self.error(
                v.start,
                v.end,
                "/size",
                "applies only to a chart with a dot mark that sets `size`",
            );
        }
    }

    /// The top-level `size` object (specs/chart.md#bubbles): the legend's `label` and the
    /// scale's `max`.
    fn size_scale(&mut self, v: &Value) -> Option<SizeScale> {
        let m = self.members(v, "/size")?;
        self.known(m, &["label", "max"], "/size");
        let mut size = SizeScale {
            label: None,
            max: None,
            start: v.start,
            end: v.end,
        };
        for (k, v) in m {
            let p = child("/size", k);
            match k.as_str() {
                "label" => size.label = self.string(v, &p, MAX_LABEL),
                "max" => size.max = self.lit(v, &p),
                _ => {}
            }
        }
        Some(size)
    }

    /// The cell mark (specs/chart.md#heatmaps): `x`, `y` and `fill` name fields, and so
    /// does `label`.
    fn cell_mark(&mut self, v: &Value, path: &str) -> Option<CellMark> {
        let m = self.members(v, path)?;
        self.known(m, &["type", "x", "y", "fill", "label"], path);
        let mut mark = CellMark {
            x: String::new(),
            y: String::new(),
            fill: String::new(),
            label: None,
            start: v.start,
            end: v.end,
        };
        for (k, v) in m {
            let p = child(path, k);
            match k.as_str() {
                "x" => mark.x = self.field(v, &p).unwrap_or_default(),
                "y" => mark.y = self.field(v, &p).unwrap_or_default(),
                "fill" => mark.fill = self.field(v, &p).unwrap_or_default(),
                "label" => mark.label = self.field(v, &p),
                _ => {}
            }
        }
        for k in ["x", "y", "fill"] {
            if !m.iter().any(|(n, _)| n == k) {
                self.error(
                    mark.start,
                    mark.end,
                    path,
                    &alloc::format!("a cell mark needs `{}`", k),
                );
            }
        }
        Some(mark)
    }

    /// The marks of a cell chart: exactly one, the cell mark.
    fn cell_marks(&mut self, v: &Value) -> Option<CellMark> {
        let Kind::Arr(items) = &v.kind else {
            return None;
        };
        if items.len() > MAX_MARKS {
            self.error(
                v.start,
                v.end,
                "/marks",
                &alloc::format!("expected 1 to {} marks, found {}", MAX_MARKS, items.len()),
            );
            return None;
        }
        let mut cell = None;
        let mut seen = false;
        for (i, it) in items.iter().enumerate() {
            let path = index("/marks", i);
            let kind = match &it.kind {
                Kind::Obj(m) => m
                    .iter()
                    .find(|(k, _)| k == "type")
                    .and_then(|(_, t)| t.as_str()),
                _ => None,
            };
            match kind {
                Some("cell") if !seen => {
                    seen = true;
                    cell = self.cell_mark(it, &path);
                }
                Some("cell") => self.error(it.start, it.end, &path, "a chart holds one cell mark"),
                Some(other) => {
                    let msg = alloc::format!(
                        "a cell chart holds one cell mark, so it cannot also hold a {} mark",
                        crate::diag::excerpt(other)
                    );
                    self.error(it.start, it.end, &path, &msg);
                }
                None => self.error(
                    it.start,
                    it.end,
                    &path,
                    "a cell chart holds one cell mark and no other mark",
                ),
            }
        }
        cell
    }

    /// The top-level `fill` object of a cell chart.
    fn fill_scale(&mut self, v: &Value) -> Option<FillScale> {
        let m = self.members(v, "/fill")?;
        self.known(m, &["type", "domain", "mid", "label"], "/fill");
        let mut fill = FillScale {
            kind: FillType::Sequential,
            domain: None,
            mid: None,
            label: None,
        };
        // An unknown type has its own error; the midpoint is then read without judging it.
        let mut typed = true;
        for (k, v) in m {
            if k == "type" {
                match v.as_str() {
                    Some("sequential") => fill.kind = FillType::Sequential,
                    Some("diverging") => fill.kind = FillType::Diverging,
                    _ => {
                        typed = false;
                        self.error(
                            v.start,
                            v.end,
                            "/fill/type",
                            "expected \"sequential\" or \"diverging\"",
                        )
                    }
                }
            }
        }
        for (k, v) in m {
            let p = child("/fill", k);
            match k.as_str() {
                "domain" => fill.domain = self.lits(v, &p, 2, 2),
                "mid" if fill.kind == FillType::Diverging || !typed => fill.mid = self.lit(v, &p),
                "mid" => self.error(
                    v.start,
                    v.end,
                    &p,
                    "applies only to a diverging scale (`\"type\": \"diverging\"`)",
                ),
                "label" => fill.label = self.string(v, &p, MAX_LABEL),
                _ => {}
            }
        }
        Some(fill)
    }

    /// A cell chart's members (specs/chart.md#heatmaps): two band axes, a fill scale and
    /// no series or `height`.
    fn cell_chart(&mut self, root: &Value, m: &[(String, Value)]) -> Option<CellSpec> {
        let get = |k: &str| m.iter().find(|(n, _)| n == k).map(|(_, v)| v);
        if let Some(v) = get("series") {
            self.error(
                v.start,
                v.end,
                "/series",
                "does not apply to a cell chart: the fill scale colours its cells",
            );
        }
        if let Some(v) = get("height") {
            self.error(
                v.start,
                v.end,
                "/height",
                "does not apply to a cell chart: its rows set its height",
            );
        }
        self.no_facet(
            m,
            "does not apply to a cell chart: a heatmap lays out its own matrix of categories, so it is not repeated in panels",
        );
        self.no_size(m);
        let (title, description) = self.head(root, m);
        let axis = |r: &mut Self, k: &str| match get(k) {
            Some(v) => r.axis(v, &child("", k)),
            None => {
                r.missing(root, k);
                None
            }
        };
        let x = axis(self, "x");
        let y = axis(self, "y");
        let data = self.rows(root, get("data"));
        let mark = get("marks").and_then(|v| self.cell_marks(v));
        if let (Some(x), Some(y), Some(mark)) = (&x, &y, &mark) {
            if x.scale != ScaleType::Band || y.scale != ScaleType::Band {
                self.error(
                    mark.start,
                    mark.end,
                    "/marks/0",
                    "a cell mark needs a band x axis and a band y axis",
                );
            }
        }
        let fill = match get("fill") {
            Some(v) => self.fill_scale(v),
            None => Some(FillScale {
                kind: FillType::Sequential,
                domain: None,
                mid: None,
                label: None,
            }),
        };
        let legend = get("legend").and_then(|v| self.boolean(v, "/legend"));
        if self.diags.has_errors() {
            return None;
        }
        Some(CellSpec {
            title: title?,
            description,
            x: x?,
            y: y?,
            fill: fill?,
            data,
            mark: mark?,
            legend,
        })
    }

    /// `chart`, `title` and `description`, which every chart shares.
    fn head(&mut self, root: &Value, m: &[(String, Value)]) -> (Option<String>, Option<String>) {
        let get = |k: &str| m.iter().find(|(n, _)| n == k).map(|(_, v)| v);
        match get("chart") {
            Some(v) if matches!(&v.kind, Kind::Num(n) if n == "1") => {}
            Some(v) => self.error(v.start, v.end, "/chart", "expected the format version 1"),
            None => self.error(
                root.start,
                root.end,
                "",
                "missing member `chart` (the format version, 1)",
            ),
        }
        let title = match get("title") {
            Some(v) => self.string(v, "/title", MAX_TITLE),
            None => {
                self.missing(root, "title");
                None
            }
        };
        let description =
            get("description").and_then(|v| self.string(v, "/description", MAX_DESCRIPTION));
        (title, description)
    }

    fn missing(&mut self, root: &Value, k: &str) {
        self.error(
            root.start,
            root.start + 1,
            "",
            &alloc::format!("missing member `{}`", k),
        )
    }

    /// `data`: 1 to [`MAX_ROWS`] rows.
    fn rows(&mut self, root: &Value, v: Option<&Value>) -> Vec<Row> {
        let mut data = Vec::new();
        match v {
            Some(v) => match &v.kind {
                Kind::Arr(items) if items.is_empty() => {
                    self.error(v.start, v.end, "/data", "needs at least one row")
                }
                Kind::Arr(items) if items.len() > MAX_ROWS => self.error(
                    v.start,
                    v.end,
                    "/data",
                    &alloc::format!("more than {} rows", MAX_ROWS),
                ),
                Kind::Arr(items) => {
                    for (i, it) in items.iter().enumerate() {
                        if let Some(row) = self.row(it, &index("/data", i)) {
                            data.push(row);
                        }
                    }
                }
                _ => self.error(
                    v.start,
                    v.end,
                    "/data",
                    &alloc::format!("expected an array of rows, found {}", v.type_name()),
                ),
            },
            None => self.missing(root, "data"),
        }
        data
    }

    /// `series`: `{ "domain": [...] }` with 1 to [`super::MAX_SERIES`] names.
    fn series_domain(&mut self, v: &Value) -> Option<Vec<Lit>> {
        let sm = self.members(v, "/series")?;
        self.known(sm, &["domain"], "/series");
        sm.iter()
            .find(|(k, _)| k == "domain")
            .and_then(|(_, d)| self.lits(d, "/series/domain", 1, super::MAX_SERIES))
    }

    fn row(&mut self, v: &Value, path: &str) -> Option<Row> {
        let m = self.members(v, path)?;
        if m.len() > MAX_FIELDS {
            self.error(
                v.start,
                v.end,
                path,
                &alloc::format!("more than {} fields", MAX_FIELDS),
            );
            return None;
        }
        let mut cells = Vec::with_capacity(m.len());
        for (k, c) in m {
            let cell = match &c.kind {
                Kind::Null => Cell::Null,
                Kind::Str(s) => Cell::Str(s.clone()),
                Kind::Num(n) => Cell::Num(n.clone()),
                _ => {
                    self.error(
                        c.start,
                        c.end,
                        &child(path, k),
                        &alloc::format!(
                            "expected a string, a number or null, found {}",
                            c.type_name()
                        ),
                    );
                    continue;
                }
            };
            cells.push((k.clone(), cell, c.start, c.end));
        }
        Some(Row {
            cells,
            start: v.start,
            end: v.end,
        })
    }
}

pub(super) fn child(path: &str, key: &str) -> String {
    let mut p = String::from(path);
    p.push('/');
    // RFC 6901 escapes.
    for c in key.chars() {
        match c {
            '~' => p.push_str("~0"),
            '/' => p.push_str("~1"),
            c => p.push(c),
        }
    }
    p
}

fn index(path: &str, i: usize) -> String {
    alloc::format!("{}/{}", path, i)
}

/// Whether `marks` holds a mark of type `kind`: an `arc` makes the spec an arc chart, and
/// a `cell` a cell chart.
fn holds(marks: Option<&Value>, kind: &str) -> bool {
    let Some(Kind::Arr(items)) = marks.map(|v| &v.kind) else {
        return false;
    };
    items.iter().any(|it| match &it.kind {
        Kind::Obj(m) => m
            .iter()
            .any(|(k, t)| k == "type" && t.as_str() == Some(kind)),
        _ => false,
    })
}

/// Whether an axis object sets `format.suffix`.
fn authored_suffix(axis: Option<&Value>) -> bool {
    fn member<'v>(v: &'v Value, k: &str) -> Option<&'v Value> {
        match &v.kind {
            Kind::Obj(m) => m.iter().find(|(n, _)| n == k).map(|(_, v)| v),
            _ => None,
        }
    }
    axis.and_then(|a| member(a, "format"))
        .and_then(|f| member(f, "suffix"))
        .is_some()
}

/// Reads a chart with axes. Errors go to `diags`; `None` means the spec cannot be drawn
/// as a chart with axes. An arc or cell chart, which [`read_chart`] returns, fails with
/// `E021`.
pub fn read(src: &str, max_depth: usize, diags: &mut Diagnostics) -> Option<Spec> {
    match read_chart(src, max_depth, diags)? {
        Chart::Axes(spec) => Some(spec),
        Chart::Arc(_) => {
            diags.emit(
                Severity::Error,
                E_SPEC,
                json::span(src, 0, 0),
                String::from("an arc chart has no axes: read it with `read_chart`"),
            );
            None
        }
        Chart::Cell(_) => {
            diags.emit(
                Severity::Error,
                E_SPEC,
                json::span(src, 0, 0),
                String::from("a cell chart has its own marks and scale: read it with `read_chart`"),
            );
            None
        }
    }
}

/// Reads a spec of either kind. Errors go to `diags`; `None` means the spec cannot be
/// drawn.
pub fn read_chart(src: &str, max_depth: usize, diags: &mut Diagnostics) -> Option<Chart> {
    let root = match json::parse(src, max_depth) {
        Ok(v) => v,
        Err(e) => {
            diags.emit(
                Severity::Error,
                E_JSON,
                json::span(src, e.at, e.at + 1),
                alloc::format!("invalid JSON: {}", e.message),
            );
            return None;
        }
    };
    let mut r = Reader {
        positions: json::Positions::new(src),
        diags,
    };
    let m = r.members(&root, "")?;
    r.known(
        m,
        &[
            "chart",
            "title",
            "description",
            "x",
            "y",
            "data",
            "marks",
            "series",
            "legend",
            "height",
            "fill",
            "facet",
            "size",
        ],
        "",
    );
    let get = |k: &str| m.iter().find(|(n, _)| n == k).map(|(_, v)| v);
    if holds(get("marks"), "arc") {
        return r.arc_chart(&root, m).map(Chart::Arc);
    }
    if holds(get("marks"), "cell") {
        return r.cell_chart(&root, m).map(Chart::Cell);
    }
    r.no_fill(m);
    let (title, description) = r.head(&root, m);
    let mut x = match get("x") {
        Some(v) => r.axis(v, "/x"),
        None => {
            r.missing(&root, "x");
            None
        }
    };
    let mut y = match get("y") {
        Some(v) => r.axis(v, "/y"),
        None => {
            r.missing(&root, "y");
            None
        }
    };
    let data = r.rows(&root, get("data"));
    let facet = get("facet").and_then(|v| r.facet(v));
    let mut marks = Vec::new();
    match get("marks") {
        Some(v) => match &v.kind {
            Kind::Arr(items) if items.is_empty() || items.len() > MAX_MARKS => r.error(
                v.start,
                v.end,
                "/marks",
                &alloc::format!("expected 1 to {} marks, found {}", MAX_MARKS, items.len()),
            ),
            Kind::Arr(items) => {
                for (i, it) in items.iter().enumerate() {
                    if let Some(mk) = r.mark(it, &index("/marks", i)) {
                        // A waterfall's running sum runs through every row in order, a
                        // histogram bins every row, and a box summarises every row of its
                        // category; split across panels each would need one per panel
                        // (specs/chart.md#facets).
                        if mk.kind == MarkType::Waterfall && get("facet").is_some() {
                            r.error(
                                mk.start,
                                mk.end,
                                &index("/marks", i),
                                "a waterfall's running sum runs through every row in order, so a faceted chart cannot hold one: draw one waterfall per panel value",
                            );
                        }
                        if mk.kind == MarkType::Histogram && get("facet").is_some() {
                            r.error(
                                mk.start,
                                mk.end,
                                &index("/marks", i),
                                "a histogram's bins and their width come from every row, so a faceted chart cannot hold one: draw one histogram per panel value",
                            );
                        }
                        if mk.kind == MarkType::Boxplot && get("facet").is_some() {
                            r.error(
                                mk.start,
                                mk.end,
                                &index("/marks", i),
                                "a box summarises every row of its category, so a faceted chart cannot hold a box plot: draw one box plot per panel value, or put the panel field on the band axis or in `series`",
                            );
                        }
                        marks.push(mk);
                    }
                }
            }
            _ => r.error(
                v.start,
                v.end,
                "/marks",
                &alloc::format!("expected an array of marks, found {}", v.type_name()),
            ),
        },
        None => r.missing(&root, "marks"),
    }
    // A normalised stack's value axis reads in percent: its tick labels end in `%` unless
    // the axis `format` sets `suffix` (specs/chart.md#normalised-stacks).
    if let (Some(xa), Some(ya)) = (&mut x, &mut y) {
        for mk in marks.iter().filter(|mk| mk.normalize) {
            let on_x = mk.kind == MarkType::Bar && ya.scale == ScaleType::Band;
            let (axis, raw) = if on_x {
                (&mut *xa, get("x"))
            } else {
                (&mut *ya, get("y"))
            };
            if !authored_suffix(raw) {
                axis.format.suffix = String::from("%");
            }
        }
    }
    let series_domain = get("series").and_then(|v| r.series_domain(v));
    let legend = get("legend").and_then(|v| r.boolean(v, "/legend"));
    let height = match (get("height"), get("facet")) {
        // Each panel's height follows the panel's width (specs/chart.md#facets).
        (Some(v), Some(_)) => {
            r.error(
                v.start,
                v.end,
                "/height",
                "does not apply to a faceted chart: each panel's height follows its width",
            );
            None
        }
        (v, _) => v.and_then(|v| r.number(v, "/height", 120.0, 2_000.0)),
    };
    let size = get("size").and_then(|v| r.size_scale(v));
    // A mark that writes `size` has its own error when the channel does not read, so the
    // scale is judged only against marks that write none.
    let size_written = match get("marks").map(|v| &v.kind) {
        Some(Kind::Arr(items)) => items.iter().any(|it| match &it.kind {
            Kind::Obj(m) => m.iter().any(|(n, _)| n == "size"),
            _ => false,
        }),
        _ => false,
    };
    if let Some(s) = &size {
        if !size_written && !marks.iter().any(|mk| mk.size.is_some()) {
            r.error(
                s.start,
                s.end,
                "/size",
                "applies only to a chart with a dot mark that sets `size`",
            );
        }
    }
    if r.diags.has_errors() {
        return None;
    }
    Some(Chart::Axes(Spec {
        title: title?,
        description,
        x: x?,
        y: y?,
        data,
        marks,
        series_domain,
        legend,
        height,
        facet,
        size,
    }))
}
