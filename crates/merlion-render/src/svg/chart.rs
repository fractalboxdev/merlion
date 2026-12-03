//! Chart SVG (specs/chart.md#svg). Marks paint with `currentColor`; a class on each
//! mark sets `color` from `--merlion-series-{k}` or a neutral role, so light, dark and
//! custom themes switch by CSS alone, and every element also carries the literal colour
//! as a presentation attribute for renderers without CSS.

use super::escape::push_escaped;
use super::outline::plain_label;
use super::roles::BUILT_IN;
use super::style::{self, SourceRule};
use super::theme::{Role, Table};
use super::{attr, attr_num, label, safe_root_id, theme, DrawOutput, Layer};
use crate::chart::arc::{ArcData, ArcGeometry};
use crate::chart::layout::{ChartGeometry, End, ItemGeom, LegendItem, Shape};
use crate::chart::resolve::Resolved;
use crate::chart::spec::{ArcSpec, MarkType, ScaleType, Spec, Tone};
use crate::chart::waterfall::StepKind;
use crate::diag::Diagnostics;
use crate::geometry::gantt::{Rect, TextGeom};
use crate::math::min;
use crate::model::gantt::calendar;
use crate::numfmt::push_num;
use crate::options::{FontMode, RenderOptions};
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

/// The plain-text alternative: a summary line, then one line per data row with the
/// fields the marks read, as written in the spec.
pub fn outline_chart(spec: &Spec, r: &Resolved) -> String {
    let mut out = alloc::format!("Chart. {}.", plain_label(&spec.title));
    let _ = write!(out, " {} rows.", spec.data.len());
    if !r.series.is_empty() {
        out.push_str(" Series: ");
        for (i, s) in r.series.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            out.push_str(&plain_label(s));
        }
        out.push('.');
    }
    if !r.fields.is_empty() {
        out.push('\n');
        out.push_str(&r.fields.join(" | "));
        // Each normalised mark adds a `share` column: a row's share of its stack, or `-`
        // for a row the mark does not draw.
        let shares: Vec<Vec<Option<&str>>> = r
            .marks
            .iter()
            .filter(|m| m.normalize)
            .map(|m| {
                let mut col = alloc::vec![None; spec.data.len()];
                for it in &m.items {
                    if let (Some(row), Some(s)) = (it.row, &it.share) {
                        if let Some(cell) = col.get_mut(row) {
                            *cell = Some(s.as_ref());
                        }
                    }
                }
                col
            })
            .collect();
        for _ in &shares {
            out.push_str(" | share");
        }
        // A field a candlestick reads prints after its role, so a candle's row reads
        // `{x} | open {o} | high {h} | low {l} | close {c}`.
        let roles: Vec<Option<&str>> = r.fields.iter().map(|f| candle_role(spec, f)).collect();
        for (ri, row) in spec.data.iter().enumerate() {
            out.push('\n');
            for (i, f) in r.fields.iter().enumerate() {
                if i > 0 {
                    out.push_str(" | ");
                }
                if let Some(role) = roles[i] {
                    out.push_str(role);
                    out.push(' ');
                }
                match row.get(f).map(|c| c.0) {
                    Some(crate::chart::spec::Cell::Str(s)) => out.push_str(&plain_label(s)),
                    Some(crate::chart::spec::Cell::Num(n)) => out.push_str(n),
                    _ => out.push('-'),
                }
            }
            for col in &shares {
                out.push_str(" | ");
                out.push_str(col.get(ri).copied().flatten().unwrap_or("-"));
            }
        }
    }
    // Each stacked bar with `total` adds its totals as a table of its own, and each
    // waterfall its running sums.
    for (m, sm) in r.marks.iter().zip(&spec.marks) {
        let waterfall = m.kind == MarkType::Waterfall;
        if m.totals.is_empty() && !waterfall {
            continue;
        }
        let (axis, channel) = if m.horizontal {
            (&r.y, &sm.y)
        } else {
            (&r.x, &sm.x)
        };
        out.push('\n');
        match channel {
            Some(crate::chart::spec::Channel::Field(f)) => out.push_str(&plain_label(f)),
            _ => out.push_str("category"),
        }
        if waterfall {
            out.push_str(" | sum");
            for it in &m.items {
                let (Some(s), Some(c)) = (&it.step, if m.horizontal { &it.y } else { &it.x })
                else {
                    continue;
                };
                out.push('\n');
                out.push_str(&plain_label(&c.raw));
                out.push_str(" | ");
                out.push_str(&s.sum);
            }
            continue;
        }
        out.push_str(" | total");
        for t in &m.totals {
            out.push('\n');
            out.push_str(&plain_label(
                axis.categories.get(t.category).map_or("", AsRef::as_ref),
            ));
            out.push_str(" | ");
            out.push_str(&t.text);
        }
    }
    out
}

/// The role a candlestick mark reads `field` as, from the first candlestick that reads it.
fn candle_role(spec: &Spec, field: &str) -> Option<&'static str> {
    use crate::chart::spec::Channel;
    spec.marks
        .iter()
        .filter(|m| m.kind == MarkType::Candlestick)
        .find_map(|m| {
            [
                ("open", &m.open),
                ("high", &m.high),
                ("low", &m.low),
                ("close", &m.close),
            ]
            .into_iter()
            .find(|(_, c)| matches!(c, Some(Channel::Field(g)) if g == field))
            .map(|(role, _)| role)
        })
}

/// A one-sentence description when the spec has none.
fn summary(spec: &Spec, r: &Resolved) -> String {
    let mut kinds: Vec<&str> = Vec::new();
    for m in &spec.marks {
        let k = match (m.kind, m.stack, m.normalize) {
            (MarkType::Bar, true, true) => "100% stacked bar",
            (MarkType::Area, true, true) => "100% stacked area",
            (MarkType::Bar, true, false) => "stacked bar",
            (MarkType::Area, true, false) => "stacked area",
            (kind, ..) => kind.as_str(),
        };
        if !matches!(m.kind, MarkType::Rule | MarkType::Span) && !kinds.contains(&k) {
            kinds.push(k);
        }
    }
    let axis = |a: &crate::chart::spec::Axis, name: &str| -> String {
        match &a.label {
            Some(l) => alloc::format!("{} axis {} ({})", name, plain_label(l), a.scale.as_str()),
            None => alloc::format!("{} axis {}", name, a.scale.as_str()),
        }
    };
    let mut s = alloc::format!(
        "{} chart, {}, {}, {} rows",
        if kinds.is_empty() {
            String::from("Reference")
        } else {
            kinds.join(" and ")
        },
        axis(&spec.x, "x"),
        axis(&spec.y, "y"),
        spec.data.len()
    );
    if !r.series.is_empty() {
        let _ = write!(s, ", {} series", r.series.len());
    }
    s.push('.');
    s
}

/// The plot box, the axis types and a continuous `x` domain on the root
/// (specs/chart.md#svg): the viewer's crosshair and brush read them
/// (specs/chart-interaction.md).
fn push_scale(out: &mut String, spec: &Spec, geom: &ChartGeometry) {
    let p = &geom.plot;
    out.push_str(" data-merlion-plot=\"");
    for (i, v) in [p.x, p.y, p.w, p.h].into_iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        push_num(out, v);
    }
    let _ = write!(
        out,
        "\" data-merlion-axes=\"{} {}\"",
        spec.x.scale.as_str(),
        spec.y.scale.as_str()
    );
    if let Some((d0, d1)) = geom.x_domain {
        out.push_str(" data-merlion-x-domain=\"");
        for (i, v) in [d0, d1].into_iter().enumerate() {
            if i > 0 {
                out.push(' ');
            }
            if spec.x.scale == ScaleType::Time {
                // Whole milliseconds: time values and the ±1 day widening are whole seconds.
                let t = calendar::date_parts(v as i64);
                let _ = write!(
                    out,
                    "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
                    t.year, t.month, t.day, t.hour, t.minute, t.second
                );
            } else {
                // Shortest round-trip decimal, never an exponent, so `Number()` reads it back exactly.
                let _ = write!(out, "{v}");
            }
        }
        out.push('"');
    }
}

fn series_class(k: usize) -> String {
    alloc::format!("merlion-chart-s{}", k % crate::chart::MAX_SERIES + 1)
}

/// The colour class and literal of an item of a mark with `tone`.
fn paint(table: &Table, tone: Tone, kind: MarkType, series: Option<usize>) -> (String, String) {
    match (tone, series) {
        (Tone::Neutral, _) => (String::from("merlion-chart-neutral"), table.lit(Role::Line)),
        (Tone::Accent, _) => (
            String::from("merlion-chart-accent"),
            table.lit(Role::Accent),
        ),
        (Tone::Series, Some(k)) => (
            series_class(k),
            table.series_lit((k % crate::chart::MAX_SERIES + 1) as u8),
        ),
        (Tone::Series, None) if matches!(kind, MarkType::Rule) => (
            String::from("merlion-chart-rule-tone"),
            table.lit(Role::Muted),
        ),
        (Tone::Series, None) => (series_class(0), table.series_lit(1)),
    }
}

/// The colour class and literal of a candle: `ok` when rising, `danger` when falling.
fn direction(table: &Table, rising: bool) -> (String, String) {
    if rising {
        (String::from("merlion-chart-up"), table.lit(Role::Ok))
    } else {
        (String::from("merlion-chart-down"), table.lit(Role::Danger))
    }
}

fn rules(t: &Table, small: f64, layers: bool, candles: bool, waterfall: bool) -> Vec<SourceRule> {
    let mut px = String::new();
    push_num(&mut px, small);
    let rule = |selector: &str, body: String| SourceRule {
        selector: String::from(selector),
        body,
    };
    let mut out = alloc::vec![
        rule(
            ".merlion-chart-small",
            alloc::format!("font-size:{}px;", px)
        ),
        rule(
            ".merlion-chart-grid",
            alloc::format!(
                "stroke:{};stroke-width:1;opacity:0.35;fill:none;",
                t.var(Role::Line, false)
            ),
        ),
        rule(
            ".merlion-chart-zero",
            alloc::format!(
                "stroke:{};stroke-width:1;fill:none;",
                t.var(Role::Muted, false)
            ),
        ),
        rule(
            ".merlion-chart-tick",
            alloc::format!("fill:{};", t.var(Role::Muted, false))
        ),
        rule(
            ".merlion-chart-note",
            alloc::format!(
                "fill:{};paint-order:stroke;stroke:{};stroke-width:{}px;stroke-linejoin:round;",
                t.var(Role::Muted, false),
                t.var(Role::Bg, false),
                crate::chart::arc::HALO
            ),
        ),
        rule(
            ".merlion-chart-title",
            alloc::format!("fill:{};", t.var(Role::Muted, false))
        ),
        rule(
            ".merlion-chart-label",
            alloc::format!("fill:{};", t.var(Role::Fg, false))
        ),
        rule(
            ".merlion-chart-key-text",
            alloc::format!("fill:{};", t.var(Role::Fg, false))
        ),
        rule(
            ".merlion-chart-shade",
            alloc::format!(
                "fill:{};opacity:0.12;stroke:none;",
                t.var(Role::Muted, false)
            ),
        ),
        rule(
            ".merlion-chart-neutral",
            alloc::format!("color:{};", t.var(Role::Line, false))
        ),
        rule(
            ".merlion-chart-accent",
            alloc::format!("color:{};", t.var(Role::Accent, false))
        ),
        rule(
            ".merlion-chart-rule-tone",
            alloc::format!("color:{};", t.var(Role::Muted, false))
        ),
        rule(
            ".merlion-chart-fill",
            String::from("fill:currentColor;stroke:none;")
        ),
        rule(
            ".merlion-chart-stroke",
            String::from("stroke:currentColor;fill:none;")
        ),
        rule(
            ".merlion-chart-area",
            String::from("fill:currentColor;fill-opacity:0.18;stroke:none;")
        ),
        rule(
            ".merlion-chart-dot",
            alloc::format!(
                "fill:currentColor;stroke:{};stroke-width:1.5;",
                t.var(Role::Bg, false)
            ),
        ),
    ];
    // The layer rule appears only in a chart with a stacked area.
    if layers {
        out.push(rule(
            ".merlion-chart-layer",
            alloc::format!(
                "fill:currentColor;fill-opacity:0.85;stroke:{};stroke-width:1;stroke-linejoin:round;",
                t.var(Role::Bg, false)
            ),
        ));
    }
    // Direction rules appear only in a chart with a candlestick or a waterfall.
    if candles || waterfall {
        out.push(rule(
            ".merlion-chart-up",
            alloc::format!("color:{};", t.var(Role::Ok, false)),
        ));
        out.push(rule(
            ".merlion-chart-down",
            alloc::format!("color:{};", t.var(Role::Danger, false)),
        ));
        out.push(rule(
            ".merlion-chart-hollow",
            alloc::format!("fill:{};stroke:currentColor;", t.var(Role::Bg, false)),
        ));
        out.push(rule(
            ".merlion-chart-solid",
            String::from("fill:currentColor;stroke:currentColor;"),
        ));
    }
    // The connector rule appears only in a chart with a waterfall.
    if waterfall {
        out.push(rule(
            ".merlion-chart-connector",
            alloc::format!(
                "stroke:{};stroke-width:1;fill:none;",
                t.var(Role::Muted, false)
            ),
        ));
    }
    for k in 1..=crate::chart::MAX_SERIES as u8 {
        out.push(rule(
            &alloc::format!(".merlion-chart-s{}", k),
            alloc::format!("color:{};", t.series_var(k)),
        ));
    }
    out
}

fn text(out: &mut String, g: &TextGeom, class: &str, fill: &str) {
    label::push_label(out, &g.label, g.x, g.y, class, fill, fill);
}

/// The background-coloured stroke drawn under a text's fill, which keeps a note or an
/// inside label readable over any mark (specs/chart.md#svg).
fn halo(out: &mut String, bg: &str) {
    attr(out, "stroke", bg);
    let _ = write!(
        out,
        " stroke-width=\"{}\" stroke-linejoin=\"round\" paint-order=\"stroke\"",
        crate::chart::arc::HALO
    );
}

fn line(out: &mut String, class: &str, x1: f64, y1: f64, x2: f64, y2: f64, stroke: &str) {
    out.push_str("<line");
    attr(out, "class", class);
    attr_num(out, "x1", x1);
    attr_num(out, "y1", y1);
    attr_num(out, "x2", x2);
    attr_num(out, "y2", y2);
    attr(out, "stroke", stroke);
}

fn pt(d: &mut String, cmd: char, x: f64, y: f64) {
    d.push(cmd);
    push_num(d, x);
    d.push(' ');
    push_num(d, y);
}

/// A bar path with its data end rounded, when `round`, and its baseline end square.
fn bar_path(r: Rect, end: End, round: bool) -> String {
    if !round {
        let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.w, r.y + r.h);
        let mut d = String::new();
        pt(&mut d, 'M', x0, y0);
        pt(&mut d, 'L', x1, y0);
        pt(&mut d, 'L', x1, y1);
        pt(&mut d, 'L', x0, y1);
        d.push('Z');
        return d;
    }
    let rad = min(3.0, min(r.w, r.h) / 2.0).max(0.0);
    let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.w, r.y + r.h);
    let mut d = String::new();
    match end {
        End::Top => {
            pt(&mut d, 'M', x0, y1);
            pt(&mut d, 'L', x0, y0 + rad);
            pt(&mut d, 'Q', x0, y0);
            pt(&mut d, ' ', x0 + rad, y0);
            pt(&mut d, 'L', x1 - rad, y0);
            pt(&mut d, 'Q', x1, y0);
            pt(&mut d, ' ', x1, y0 + rad);
            pt(&mut d, 'L', x1, y1);
        }
        End::Bottom => {
            pt(&mut d, 'M', x0, y0);
            pt(&mut d, 'L', x1, y0);
            pt(&mut d, 'L', x1, y1 - rad);
            pt(&mut d, 'Q', x1, y1);
            pt(&mut d, ' ', x1 - rad, y1);
            pt(&mut d, 'L', x0 + rad, y1);
            pt(&mut d, 'Q', x0, y1);
            pt(&mut d, ' ', x0, y1 - rad);
        }
        End::Right => {
            pt(&mut d, 'M', x0, y0);
            pt(&mut d, 'L', x1 - rad, y0);
            pt(&mut d, 'Q', x1, y0);
            pt(&mut d, ' ', x1, y0 + rad);
            pt(&mut d, 'L', x1, y1 - rad);
            pt(&mut d, 'Q', x1, y1);
            pt(&mut d, ' ', x1 - rad, y1);
            pt(&mut d, 'L', x0, y1);
        }
        End::Left => {
            pt(&mut d, 'M', x1, y0);
            pt(&mut d, 'L', x1, y1);
            pt(&mut d, 'L', x0 + rad, y1);
            pt(&mut d, 'Q', x0, y1);
            pt(&mut d, ' ', x0, y1 - rad);
            pt(&mut d, 'L', x0, y0 + rad);
            pt(&mut d, 'Q', x0, y0);
            pt(&mut d, ' ', x0 + rad, y0);
        }
    }
    d.push('Z');
    d
}

fn item(
    out: &mut String,
    it: &ItemGeom,
    kind: MarkType,
    class: &str,
    colour: &str,
    dash: bool,
    bg: &str,
) {
    out.push_str("<g");
    attr(
        out,
        "class",
        &alloc::format!("merlion-chart-item {}", class),
    );
    if let Some(row) = it.row {
        let _ = write!(out, " data-merlion-row=\"{}\"", row);
    }
    for (k, v) in &it.data {
        attr(out, k, v);
    }
    attr(out, "color", colour);
    out.push_str("><title>");
    for part in &it.tip {
        push_escaped(out, part);
    }
    out.push_str("</title>");
    match &it.shape {
        Shape::Bar { rect, end, round } => {
            out.push_str("<path class=\"merlion-chart-fill\"");
            attr(out, "d", &bar_path(*rect, *end, *round));
            attr(out, "fill", colour);
            out.push_str("/>");
        }
        Shape::Path {
            d,
            fill,
            stacked,
            points,
        } => {
            out.push_str("<path");
            if *fill && *stacked {
                attr(out, "class", "merlion-chart-layer");
                attr(out, "d", d);
                attr(out, "fill", colour);
                out.push_str(" fill-opacity=\"0.85\"");
                attr(out, "stroke", bg);
                out.push_str(" stroke-width=\"1\" stroke-linejoin=\"round\"");
            } else if *fill {
                attr(out, "class", "merlion-chart-area");
                attr(out, "d", d);
                attr(out, "fill", colour);
                out.push_str(" fill-opacity=\"0.18\"");
            } else {
                attr(out, "class", "merlion-chart-stroke");
                attr(out, "d", d);
                out.push_str(" fill=\"none\"");
                attr(out, "stroke", colour);
                out.push_str(
                    " stroke-width=\"2\" stroke-linejoin=\"round\" stroke-linecap=\"round\"",
                );
                if dash {
                    out.push_str(" stroke-dasharray=\"5 3\"");
                }
            }
            out.push_str("/>");
            for point in points {
                out.push_str("<g class=\"merlion-chart-point\"");
                if let Some(row) = point.row {
                    let _ = write!(out, " data-merlion-row=\"{}\"", row);
                }
                for (name, value) in &point.data {
                    attr(out, name, value);
                }
                out.push_str("><title>");
                for part in &point.tip {
                    push_escaped(out, part);
                }
                out.push_str("</title><circle class=\"merlion-chart-point-hit\"");
                attr_num(out, "cx", point.cx);
                attr_num(out, "cy", point.cy);
                out.push_str(" r=\"6\" fill=\"transparent\" pointer-events=\"all\"/></g>");
            }
        }
        Shape::Dot { cx, cy, r } => {
            out.push_str("<circle class=\"merlion-chart-dot\"");
            attr_num(out, "cx", *cx);
            attr_num(out, "cy", *cy);
            attr_num(out, "r", *r);
            attr(out, "fill", colour);
            attr(out, "stroke", bg);
            out.push_str(" stroke-width=\"1.5\"/>");
        }
        Shape::Segment {
            x1,
            y1,
            x2,
            y2,
            width,
        } => {
            line(out, "merlion-chart-stroke", *x1, *y1, *x2, *y2, colour);
            attr_num(out, "stroke-width", *width);
            if kind == MarkType::Interval {
                out.push_str(" stroke-linecap=\"round\"");
            }
            if dash {
                out.push_str(" stroke-dasharray=\"4 3\"");
            }
            out.push_str("/>");
        }
        Shape::Shade { rect } => {
            out.push_str("<rect class=\"merlion-chart-shade\"");
            attr_num(out, "x", rect.x);
            attr_num(out, "y", rect.y);
            attr_num(out, "width", rect.w);
            attr_num(out, "height", rect.h);
            attr(out, "fill", colour);
            out.push_str(" opacity=\"0.12\"/>");
        }
        Shape::Candle {
            x,
            high,
            low,
            body,
            rising,
        } => {
            line(out, "merlion-chart-stroke", *x, *high, *x, *low, colour);
            out.push_str(" stroke-width=\"1.25\"/>");
            out.push_str("<rect");
            attr(
                out,
                "class",
                if *rising {
                    "merlion-chart-hollow"
                } else {
                    "merlion-chart-solid"
                },
            );
            attr_num(out, "x", body.x);
            attr_num(out, "y", body.y);
            attr_num(out, "width", body.w);
            attr_num(out, "height", body.h);
            attr(out, "fill", if *rising { bg } else { colour });
            attr(out, "stroke", colour);
            out.push_str(" stroke-width=\"1.25\"/>");
        }
        Shape::Step { rect, kind } => {
            let hollow = *kind == StepKind::Increase;
            out.push_str("<rect");
            attr(
                out,
                "class",
                if hollow {
                    "merlion-chart-hollow"
                } else {
                    "merlion-chart-solid"
                },
            );
            attr_num(out, "x", rect.x);
            attr_num(out, "y", rect.y);
            attr_num(out, "width", rect.w);
            attr_num(out, "height", rect.h);
            attr(out, "fill", if hollow { bg } else { colour });
            attr(out, "stroke", colour);
            out.push_str(" stroke-width=\"1.25\"/>");
        }
    }
    out.push_str("</g>");
}

/// What opens a chart SVG.
struct Head<'a> {
    id: &'a str,
    width: f64,
    height: f64,
    /// Root attributes after `data-merlion-chart`, each with its leading space.
    root: &'a str,
    title: &'a str,
    desc: &'a str,
    font_size: f64,
}

/// Writes a chart's root, `<title>`, `<desc>`, stylesheet and background, and opens its
/// diagram group, which the caller closes. `rules` builds the source rules of one theme
/// layer. Returns the light layer's table.
fn open(
    out: &mut String,
    head: &Head,
    opts: &RenderOptions,
    rules: &dyn Fn(&Table) -> Vec<SourceRule>,
) -> Table {
    let id = head.id;
    let builtins: Vec<_> = BUILT_IN.iter().collect();
    let light = Layer::new(opts.palette.as_ref().map(|p| &p.light), builtins.clone());
    let dark = opts
        .palette
        .as_ref()
        .and_then(|p| p.dark.as_ref())
        .map(|p| Layer::new(Some(p), builtins));
    let light_rules = rules(&light.table);
    let dark_rules = dark.as_ref().map(|d| rules(&d.table));

    out.push_str("<svg xmlns=\"http://www.w3.org/2000/svg\"");
    attr(out, "id", id);
    out.push_str(" viewBox=\"0 0 ");
    push_num(out, head.width);
    out.push(' ');
    push_num(out, head.height);
    out.push_str("\" width=\"100%\" style=\"max-width:");
    push_num(out, head.width);
    out.push_str("px\" role=\"img\"");
    attr(
        out,
        "aria-labelledby",
        &alloc::format!("{id}-title {id}-desc"),
    );
    out.push_str(" class=\"merlion merlion-chart\" data-merlion-chart=\"1\"");
    out.push_str(head.root);
    attr(out, "data-merlion-version", crate::VERSION);
    out.push_str(">\n");
    let _ = write!(out, "<title id=\"{id}-title\">");
    push_escaped(out, head.title);
    out.push_str("</title>\n");
    let _ = write!(out, "<desc id=\"{id}-desc\">");
    push_escaped(out, head.desc);
    out.push_str("</desc>\n");
    let font_css = if opts.font == FontMode::Embed {
        out.push_str(&crate::text::ofl_xml_comment());
        Some(crate::text::embedded_font_css(theme::EMBED_FONT_FAMILY))
    } else {
        None
    };
    let light_style = style::Layer {
        table: &light.table,
        roles: &[],
        source: &light_rules,
        sequence: false,
    };
    let dark_style = match (&dark, &dark_rules) {
        (Some(d), Some(source)) => Some(style::Layer {
            table: &d.table,
            roles: &[],
            source,
            sequence: false,
        }),
        _ => None,
    };
    out.push_str("<style>");
    out.push_str(&style::build(
        id,
        opts.font,
        head.font_size,
        None,
        font_css.as_deref(),
        &light_style,
        dark_style.as_ref(),
    ));
    out.push_str("</style>\n");
    if opts.background {
        out.push_str("<rect class=\"merlion-bg\" x=\"0\" y=\"0\"");
        attr_num(out, "width", head.width);
        attr_num(out, "height", head.height);
        attr(out, "fill", &light.lit(Role::Bg));
        out.push_str("/>");
    }
    out.push_str("<g class=\"merlion-diagram\"");
    attr(out, "font-family", theme::font_stack(opts.font));
    attr_num(out, "font-size", head.font_size);
    out.push_str(">\n");
    light.table
}

/// The legend: a swatch and a name per entry, each painted by `paint_key`.
fn push_legend(
    out: &mut String,
    legend: &[LegendItem],
    names: &[alloc::rc::Rc<str>],
    fg: &str,
    paint_key: &dyn Fn(usize) -> (String, String),
) {
    if legend.is_empty() {
        return;
    }
    out.push_str("<g class=\"merlion-chart-legend\">");
    for k in legend {
        let name = names.get(k.series).map_or("", AsRef::as_ref);
        let (class, colour) = paint_key(k.series);
        out.push_str("<g");
        attr(out, "class", &alloc::format!("merlion-chart-key {}", class));
        attr(out, "data-merlion-series", name);
        attr(out, "color", &colour);
        out.push_str("><rect class=\"merlion-chart-fill\"");
        attr_num(out, "x", k.swatch.x);
        attr_num(out, "y", k.swatch.y);
        attr_num(out, "width", k.swatch.w);
        attr_num(out, "height", k.swatch.h);
        out.push_str(" rx=\"2\"");
        attr(out, "fill", &colour);
        out.push_str("/>");
        text(
            out,
            &k.text,
            "merlion-chart-key-text merlion-chart-small",
            fg,
        );
        out.push_str("</g>");
    }
    out.push_str("</g>\n");
}

pub fn draw_chart(
    spec: &Spec,
    r: &Resolved,
    geom: &ChartGeometry,
    opts: &RenderOptions,
    id: &str,
    _diags: &mut Diagnostics,
) -> DrawOutput {
    let id = safe_root_id(id);
    let outline = outline_chart(spec, r);
    let layers = geom.marks.iter().any(|m| {
        m.items
            .iter()
            .any(|it| matches!(it.shape, Shape::Path { stacked: true, .. }))
    });
    let candles = geom
        .marks
        .iter()
        .any(|m| m.kind == MarkType::Candlestick && !m.items.is_empty());
    let waterfall = geom
        .marks
        .iter()
        .any(|m| m.kind == MarkType::Waterfall && !m.items.is_empty());
    let mut scale = String::new();
    push_scale(&mut scale, spec, geom);
    let desc = match &spec.description {
        Some(d) => d.clone(),
        None => summary(spec, r),
    };
    let mut out = String::new();
    let light = open(
        &mut out,
        &Head {
            id: &id,
            width: geom.width,
            height: geom.height,
            root: &scale,
            title: &spec.title,
            desc: &desc,
            font_size: geom.font_size,
        },
        opts,
        &|t| rules(t, geom.small, layers, candles, waterfall),
    );
    let t = &light;

    let muted = t.lit(Role::Muted);
    let bg = t.lit(Role::Bg);
    let fg = t.lit(Role::Fg);
    let small = |c: &str| alloc::format!("{} merlion-chart-small", c);

    push_legend(&mut out, &geom.legend, &r.series, &fg, &|k| {
        paint(t, Tone::Series, MarkType::Bar, Some(k))
    });
    if let Some(g) = &geom.y_title {
        text(
            &mut out,
            g,
            &small("merlion-chart-title merlion-chart-y-title"),
            &muted,
        );
    }

    let mark_open = |out: &mut String, m: &crate::chart::layout::MarkGeom| {
        out.push_str("<g");
        // A waterfall's bars are bars to the viewer's crosshair (specs/chart-interaction.md).
        let also = if m.kind == MarkType::Waterfall {
            " merlion-chart-bar"
        } else {
            ""
        };
        attr(
            out,
            "class",
            &alloc::format!(
                "merlion-chart-mark merlion-chart-{}{}",
                m.kind.as_str(),
                also
            ),
        );
        let _ = write!(out, " data-merlion-mark=\"{}\">", m.index);
    };

    for m in geom.marks.iter().filter(|m| m.kind == MarkType::Span) {
        mark_open(&mut out, m);
        for it in &m.items {
            item(
                &mut out,
                it,
                m.kind,
                "merlion-chart-span-item",
                &muted,
                false,
                &bg,
            );
        }
        out.push_str("</g>\n");
    }

    out.push_str("<g class=\"merlion-chart-axes\">");
    let plot = geom.plot;
    let line_lit = t.lit(Role::Line);
    if geom.y_grid {
        for tk in &geom.y_ticks {
            line(
                &mut out,
                "merlion-chart-grid",
                plot.x,
                tk.pos,
                plot.x + plot.w,
                tk.pos,
                &line_lit,
            );
            out.push_str(" stroke-width=\"1\" opacity=\"0.35\"");
            attr(&mut out, "data-merlion-value", &tk.value);
            out.push_str("/>");
        }
    }
    if geom.x_grid {
        for tk in &geom.x_ticks {
            line(
                &mut out,
                "merlion-chart-grid",
                tk.pos,
                plot.y,
                tk.pos,
                plot.y + plot.h,
                &line_lit,
            );
            out.push_str(" stroke-width=\"1\" opacity=\"0.35\"");
            attr(&mut out, "data-merlion-value", &tk.value);
            out.push_str("/>");
        }
    }
    if let Some((x1, y1, x2, y2)) = geom.zero {
        line(&mut out, "merlion-chart-zero", x1, y1, x2, y2, &muted);
        out.push_str(" stroke-width=\"1\" data-merlion-value=\"0\"/>");
    }
    for tk in geom.x_ticks.iter().chain(geom.y_ticks.iter()) {
        text(&mut out, &tk.text, &small("merlion-chart-tick"), &muted);
    }
    out.push_str("</g>\n");

    for m in geom.marks.iter().filter(|m| m.kind != MarkType::Span) {
        mark_open(&mut out, m);
        if !m.connectors.is_empty() {
            let mut d = String::new();
            for &(x1, y1, x2, y2) in &m.connectors {
                pt(&mut d, 'M', x1, y1);
                pt(&mut d, 'L', x2, y2);
            }
            out.push_str("<path class=\"merlion-chart-connector\"");
            attr(&mut out, "d", &d);
            out.push_str(" fill=\"none\"");
            attr(&mut out, "stroke", &muted);
            out.push_str(" stroke-width=\"1\"/>");
        }
        for it in &m.items {
            let (class, colour) = match it.shape {
                Shape::Candle { rising, .. } => direction(t, rising),
                Shape::Step {
                    kind: StepKind::Increase,
                    ..
                } => direction(t, true),
                Shape::Step {
                    kind: StepKind::Decrease,
                    ..
                } => direction(t, false),
                Shape::Step { .. } => (String::from("merlion-chart-neutral"), t.lit(Role::Line)),
                _ => paint(t, m.tone, m.kind, it.series),
            };
            item(&mut out, it, m.kind, &class, &colour, m.dash, &bg);
        }
        out.push_str("</g>\n");
    }

    out.push_str("<g class=\"merlion-chart-labels\">");
    for m in &geom.marks {
        for n in &m.notes {
            let mut attrs = String::new();
            halo(&mut attrs, &bg);
            let class = small("merlion-chart-note");
            label::push_label_with(&mut out, &n.label, n.x, n.y, &class, &muted, &muted, &attrs);
        }
        for it in &m.items {
            let Some(l) = &it.label else { continue };
            // A label names its item's series, so hiding the series hides the label too
            // (specs/chart-interaction.md#legend).
            let series = it.series.and_then(|k| r.series.get(k));
            let mut attrs = String::new();
            if let Some(s) = series {
                attrs.push_str(" data-merlion-series=\"");
                push_escaped(&mut attrs, s);
                attrs.push('"');
            }
            label::push_label_with(
                &mut out,
                &l.label,
                l.x,
                l.y,
                &small("merlion-chart-label"),
                &fg,
                &fg,
                &attrs,
            );
        }
        for t in &m.totals {
            text(
                &mut out,
                t,
                &small("merlion-chart-label merlion-chart-total"),
                &fg,
            );
        }
    }
    out.push_str("</g>\n");
    if let Some(g) = &geom.x_title {
        text(
            &mut out,
            g,
            &small("merlion-chart-title merlion-chart-x-title"),
            &muted,
        );
    }
    out.push_str("</g>\n</svg>\n");
    DrawOutput { svg: out, outline }
}

/// The colour class and literal of a slice: its series colour, or the `line` role when
/// neutral (specs/chart.md#slices).
fn slice_paint(table: &Table, series: usize, neutral: bool) -> (String, String) {
    if neutral {
        (String::from("merlion-chart-neutral"), table.lit(Role::Line))
    } else {
        paint(table, Tone::Series, MarkType::Bar, Some(series))
    }
}

/// The source rules of an arc chart: text, slices, leaders, inside labels and the centre.
fn arc_rules(t: &Table, small: f64) -> Vec<SourceRule> {
    let mut px = String::new();
    push_num(&mut px, small);
    let rule = |selector: &str, body: String| SourceRule {
        selector: String::from(selector),
        body,
    };
    let mut out = alloc::vec![
        rule(
            ".merlion-chart-small",
            alloc::format!("font-size:{}px;", px)
        ),
        rule(
            ".merlion-chart-label",
            alloc::format!("fill:{};", t.var(Role::Fg, false))
        ),
        rule(
            ".merlion-chart-key-text",
            alloc::format!("fill:{};", t.var(Role::Fg, false))
        ),
        rule(
            ".merlion-chart-centre",
            alloc::format!("fill:{};", t.var(Role::Fg, false))
        ),
        rule(
            ".merlion-chart-neutral",
            alloc::format!("color:{};", t.var(Role::Line, false))
        ),
        rule(
            ".merlion-chart-fill",
            String::from("fill:currentColor;stroke:none;")
        ),
        rule(
            ".merlion-chart-slice",
            alloc::format!(
                "fill:currentColor;stroke:{};stroke-width:1;stroke-linejoin:round;",
                t.var(Role::Bg, false)
            ),
        ),
        rule(
            ".merlion-chart-leader",
            alloc::format!(
                "stroke:{};stroke-width:1;fill:none;",
                t.var(Role::Muted, false)
            ),
        ),
        rule(
            ".merlion-chart-inside",
            alloc::format!(
                "paint-order:stroke;stroke:{};stroke-width:{}px;stroke-linejoin:round;",
                t.var(Role::Bg, false),
                crate::chart::arc::HALO
            ),
        ),
    ];
    for k in 1..=crate::chart::MAX_SERIES as u8 {
        out.push(rule(
            &alloc::format!(".merlion-chart-s{}", k),
            alloc::format!("color:{};", t.series_var(k)),
        ));
    }
    out
}

/// Hundredths of a degree as degrees, with at most two fractional digits.
fn push_angle(out: &mut String, units: u32) {
    push_num(out, f64::from(units) / 100.0);
}

/// An arc chart's generated `<desc>` (specs/chart.md#svg).
fn arc_summary(spec: &ArcSpec, data: &ArcData) -> String {
    alloc::format!(
        "{} chart of {} by {}, {} slices, total {}.",
        if spec.mark.inner > 0.0 {
            "Donut"
        } else {
            "Pie"
        },
        plain_label(&spec.mark.theta),
        plain_label(&spec.mark.series),
        data.slices.len(),
        data.total
    )
}

/// An arc chart's outline: a summary line, a header, then one line per row.
pub fn outline_arc(spec: &ArcSpec, data: &ArcData) -> String {
    let m = &spec.mark;
    let mut out = alloc::format!("Chart. {}.", plain_label(&spec.title));
    let _ = write!(out, " {} rows.", spec.data.len());
    out.push_str(" Series: ");
    for (i, s) in data.slices.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push_str(&plain_label(
            data.series.get(s.series).map_or("", AsRef::as_ref),
        ));
    }
    let _ = write!(out, ". Total {}.", data.total);
    let label = m
        .label
        .as_deref()
        .filter(|f| *f != m.theta && *f != m.series);
    out.push('\n');
    out.push_str(&plain_label(&m.series));
    out.push_str(" | ");
    out.push_str(&plain_label(&m.theta));
    if let Some(f) = label {
        out.push_str(" | ");
        out.push_str(&plain_label(f));
    }
    out.push_str(" | share");
    let mut rows: Vec<&crate::chart::arc::Slice> = data.slices.iter().collect();
    rows.sort_by_key(|s| s.row);
    for s in rows {
        out.push('\n');
        out.push_str(&plain_label(
            data.series.get(s.series).map_or("", AsRef::as_ref),
        ));
        out.push_str(" | ");
        out.push_str(&s.value);
        if label.is_some() {
            out.push_str(" | ");
            match &s.label {
                Some(l) => out.push_str(&plain_label(l)),
                None => out.push('-'),
            }
        }
        out.push_str(" | ");
        out.push_str(&s.share);
    }
    out
}

/// Draws an arc chart (specs/chart.md#arcs).
pub fn draw_arc(
    spec: &ArcSpec,
    data: &ArcData,
    geom: &ArcGeometry,
    opts: &RenderOptions,
    id: &str,
) -> DrawOutput {
    let id = safe_root_id(id);
    let outline = outline_arc(spec, data);
    let mut root = String::new();
    attr(&mut root, "data-merlion-total", &data.total);
    let desc = match &spec.description {
        Some(d) => d.clone(),
        None => arc_summary(spec, data),
    };
    let mut out = String::new();
    let t = open(
        &mut out,
        &Head {
            id: &id,
            width: geom.width,
            height: geom.height,
            root: &root,
            title: &spec.title,
            desc: &desc,
            font_size: geom.font_size,
        },
        opts,
        &|t| arc_rules(t, geom.small),
    );
    let muted = t.lit(Role::Muted);
    let bg = t.lit(Role::Bg);
    let fg = t.lit(Role::Fg);
    let name = |k: usize| data.series.get(k).map_or("", AsRef::as_ref);
    let neutral = |k: usize| data.slices.iter().any(|s| s.series == k && s.neutral);

    push_legend(&mut out, &geom.legend, &data.series, &fg, &|k| {
        slice_paint(&t, k, neutral(k))
    });

    out.push_str("<g class=\"merlion-chart-mark merlion-chart-arc\" data-merlion-mark=\"0\">");
    for (s, g) in data.slices.iter().zip(&geom.slices) {
        let (class, colour) = slice_paint(&t, s.series, s.neutral);
        out.push_str("<g");
        attr(
            &mut out,
            "class",
            &alloc::format!("merlion-chart-item {}", class),
        );
        let _ = write!(out, " data-merlion-row=\"{}\"", s.row);
        attr(&mut out, "data-merlion-series", name(s.series));
        attr(&mut out, "data-merlion-theta", &s.value);
        attr(&mut out, "data-merlion-share", &s.share);
        out.push_str(" data-merlion-angles=\"");
        push_angle(&mut out, s.start);
        out.push(' ');
        push_angle(&mut out, s.end);
        out.push('"');
        attr(&mut out, "color", &colour);
        out.push_str("><title>");
        push_escaped(&mut out, name(s.series));
        out.push_str(" | ");
        push_escaped(&mut out, &s.value);
        out.push_str(" | ");
        push_escaped(&mut out, &s.share);
        out.push_str("</title><path class=\"merlion-chart-slice\"");
        attr(&mut out, "d", &g.d);
        attr(&mut out, "fill", &colour);
        attr(&mut out, "stroke", &bg);
        out.push_str(" stroke-width=\"1\" stroke-linejoin=\"round\"/></g>");
    }
    out.push_str("</g>\n");

    out.push_str("<g class=\"merlion-chart-labels\">");
    for (s, g) in data.slices.iter().zip(&geom.slices) {
        let Some(d) = &g.leader else { continue };
        out.push_str("<path class=\"merlion-chart-leader\"");
        attr(&mut out, "data-merlion-series", name(s.series));
        attr(&mut out, "d", d);
        out.push_str(" fill=\"none\"");
        attr(&mut out, "stroke", &muted);
        out.push_str(" stroke-width=\"1\"/>");
    }
    for (s, g) in data.slices.iter().zip(&geom.slices) {
        let Some(l) = &g.label else { continue };
        let mut attrs = String::new();
        attr(&mut attrs, "data-merlion-series", name(s.series));
        let class = if g.inside {
            halo(&mut attrs, &bg);
            "merlion-chart-label merlion-chart-inside merlion-chart-small"
        } else {
            "merlion-chart-label merlion-chart-small"
        };
        label::push_label_with(&mut out, &l.label, l.x, l.y, class, &fg, &fg, &attrs);
    }
    if let Some(c) = &geom.centre {
        text(&mut out, c, "merlion-chart-centre", &fg);
    }
    out.push_str("</g>\n");
    out.push_str("</g>\n</svg>\n");
    DrawOutput { svg: out, outline }
}
