//! Heatmaps through the public core API (specs/chart.md#heatmaps).

mod css_support;
mod svg_support;

use css_support::{rgba8, same, Engine};
use merlion_render::chart::cell::{
    self, CellData, CellGeometry, Shading, Side, GAP, SHADE_FLOOR, SHADE_FULL,
};
use merlion_render::chart::spec::{self, CellSpec, Chart};
use merlion_render::fuel::Fuel;
use merlion_render::geometry::gantt::{Rect, TextGeom};
use merlion_render::stylesheet::{compile, StylesheetLimits};
use merlion_render::{
    check_chart, render_chart, Diagnostics, Limits, RenderError, RenderOptions, Severity,
};
use svg_support::{assert_safe, assert_well_formed};

const RETENTION: &str = include_str!("fixtures/chart/cell-retention.json");
const CORRELATION: &str = include_str!("fixtures/chart/cell-correlation.json");
const RETURNS: &str = include_str!("fixtures/chart/cell-returns.json");
const FIXTURES: [(&str, &str); 3] = [
    ("cell-retention", RETENTION),
    ("cell-correlation", CORRELATION),
    ("cell-returns", RETURNS),
];
const WIDTHS: [f64; 6] = [240.0, 320.0, 400.0, 560.0, 720.0, 960.0];
const THEMES: &str = include_str!("../../../packages/merlion-themes/merlion-themes.css");

fn opts(width: f64) -> RenderOptions {
    RenderOptions {
        strict: true,
        target_width: width,
        ..Default::default()
    }
}

fn geometry(src: &str, width: f64) -> (CellSpec, CellData, CellGeometry) {
    let mut diagnostics = Diagnostics::new(true);
    let Some(Chart::Cell(spec)) = spec::read_chart(src, 64, &mut diagnostics) else {
        panic!("not a cell chart: {:?}", diagnostics.items);
    };
    let mut fuel = Fuel::new(1_000_000);
    let data = cell::resolve(src, &spec, &mut diagnostics, &mut fuel)
        .unwrap()
        .unwrap_or_else(|| panic!("{:?}", diagnostics.items));
    let geom = cell::layout(&spec, &data, &opts(width), &mut diagnostics);
    assert!(!diagnostics.has_errors(), "{:?}", diagnostics.items);
    (spec, data, geom)
}

fn attr<'a>(markup: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {name}=\"");
    let i = markup.find(&key)? + key.len();
    Some(&markup[i..i + markup[i..].find('"')?])
}

fn svg(src: &str, width: f64) -> String {
    let out = render_chart(src, &opts(width));
    assert_eq!(out.error, None, "{:?}", out.diagnostics);
    out.svg.unwrap()
}

/// Every cell item's markup, from its opening tag to its close, in drawing order.
fn items(svg: &str) -> Vec<&str> {
    svg.match_indices("<g class=\"merlion-chart-item ")
        .map(|(i, _)| &svg[i..i + svg[i..].find("</g>").unwrap()])
        .collect()
}

/// A cell's shade: its tile's `fill-opacity` in hundredths.
fn shade(item: &str) -> u32 {
    let tile = &item[item.find("<rect").unwrap()..];
    let v = attr(tile, "fill-opacity").unwrap();
    let (int, frac) = v.split_once('.').unwrap_or((v, ""));
    int.parse::<u32>().unwrap() * 100 + format!("{frac:0<2}").parse::<u32>().unwrap()
}

/// A decimal as an integer count of 10^-9.
fn nanos(text: &str) -> i128 {
    let (neg, t) = match text.strip_prefix('-') {
        Some(t) => (true, t),
        None => (false, text),
    };
    let (int, frac) = t.split_once('.').unwrap_or((t, ""));
    assert!(frac.len() <= 9, "{text}");
    let v = int.parse::<i128>().unwrap() * 1_000_000_000
        + format!("{frac:0<9}").parse::<i128>().unwrap();
    if neg {
        -v
    } else {
        v
    }
}

/// `floor + (full − floor) × dist / span`, rounded half up, exactly.
fn exact_shade(dist: i128, span: i128) -> u32 {
    let n = i128::from(SHADE_FULL - SHADE_FLOOR);
    SHADE_FLOOR + ((2 * n * dist + span) / (2 * span)) as u32
}

fn spec_with(fill: &str, rows: &[(&str, &str, &str)]) -> String {
    let data: Vec<String> = rows
        .iter()
        .map(|(x, y, v)| format!(r#"{{"x": "{x}", "y": "{y}", "v": {v}}}"#))
        .collect();
    format!(
        r#"{{"chart": 1, "title": "t", "x": {{"type": "band"}}, "y": {{"type": "band"}}, "fill": {fill}, "data": [{}], "marks": [{{"type": "cell", "x": "x", "y": "y", "fill": "v"}}]}}"#,
        data.join(", ")
    )
}

#[test]
fn cell_fixtures_render_strictly_on_two_band_axes() {
    let out_dir = std::env::var_os("MERLION_CHART_OUT");
    for (name, src) in FIXTURES {
        for width in WIDTHS {
            let out = render_chart(src, &opts(width));
            assert_eq!(out.error, None, "{name}: {:?}", out.diagnostics);
            assert!(
                out.diagnostics.iter().all(|d| d.severity == Severity::Info),
                "{name}: {:?}",
                out.diagnostics
            );
            let svg = out.svg.unwrap();
            let root = &svg[..svg.find('>').unwrap()];
            assert!(root.contains("class=\"merlion merlion-chart\""), "{name}");
            assert_eq!(attr(root, "data-merlion-axes"), Some("band band"), "{name}");
            assert!(attr(root, "data-merlion-plot").is_some(), "{name}");
            assert!(attr(root, "data-merlion-fill-domain").is_some(), "{name}");
            assert!(attr(root, "data-merlion-x-domain").is_none(), "{name}");
            let style_end = svg.find("</style>").unwrap();
            assert!(!svg[style_end..].contains("color-mix"), "{name}");
            assert_well_formed(&svg);
            assert_safe(&svg, attr(root, "id").unwrap());
            assert_eq!(
                render_chart(src, &opts(width)).svg.as_deref(),
                Some(svg.as_str()),
                "{name} at {width} renders the same bytes twice"
            );
            if let Some(dir) = &out_dir {
                let path = std::path::Path::new(dir).join(format!("{name}-{width}.svg"));
                std::fs::write(path, &svg).unwrap();
            }
        }
        assert!(
            check_chart(src, true)
                .iter()
                .all(|d| d.severity != Severity::Error),
            "{name}"
        );
    }
}

#[test]
fn cells_follow_their_categories_and_carry_their_source_values() {
    let svg = svg(RETENTION, 720.0);
    let items = items(&svg);
    // Eight cohorts observed for eight months down to one.
    assert_eq!(items.len(), 36);
    let first = items[0];
    assert_eq!(attr(first, "data-merlion-row"), Some("0"));
    assert_eq!(attr(first, "data-merlion-x"), Some("Month 1"));
    assert_eq!(attr(first, "data-merlion-y"), Some("Mar 2026"));
    assert_eq!(attr(first, "data-merlion-fill"), Some("66.0"));
    assert!(first.contains("<title>Mar 2026 | Month 1 | 66.0</title>"));
    let last = items[35];
    assert_eq!(attr(last, "data-merlion-y"), Some("Oct 2026"));
    assert_eq!(attr(last, "data-merlion-x"), Some("Month 1"));

    // Rows from the top in order of first appearance; columns from the authored domain.
    let (_, data, g) = geometry(RETENTION, 720.0);
    assert_eq!(data.y[0].as_ref(), "Mar 2026");
    assert_eq!(data.y[7].as_ref(), "Oct 2026");
    let months: Vec<String> = (1..=8).map(|k| format!("Month {k}")).collect();
    assert_eq!(
        data.x.iter().map(|c| c.as_ref()).collect::<Vec<_>>(),
        months.iter().map(String::as_str).collect::<Vec<_>>()
    );
    let mut last = (0, 0);
    for (c, cg) in data.cells.iter().zip(&g.cells) {
        assert!((c.y, c.x) >= last, "cells run row by row");
        last = (c.y, c.x);
        let step_x = g.plot.w / data.x.len() as f64;
        let step_y = g.plot.h / data.y.len() as f64;
        let centre = (cg.rect.x + cg.rect.w / 2.0, cg.rect.y + cg.rect.h / 2.0);
        assert!((centre.0 - (g.plot.x + (c.x as f64 + 0.5) * step_x)).abs() < 1e-9);
        assert!((centre.1 - (g.plot.y + (c.y as f64 + 0.5) * step_y)).abs() < 1e-9);
        assert!((g.x_ticks[c.x].pos - centre.0).abs() < 1e-9);
        assert!((g.y_ticks[c.y].pos - centre.1).abs() < 1e-9);
    }
}

#[test]
fn sequential_shades_come_from_exact_ratios() {
    // In binary64, 90 × 0.06 / 0.4 is 13.499999999999998 and would round down.
    let src = spec_with(
        r#"{"domain": ["0", "0.4"]}"#,
        &[
            ("a", "r", "\"0\""),
            ("b", "r", "\"0.06\""),
            ("c", "r", "\"0.18\""),
            ("d", "r", "\"0.2\""),
            ("e", "r", "\"0.4\""),
        ],
    );
    let out = svg(&src, 720.0);
    let shades: Vec<u32> = items(&out).into_iter().map(shade).collect();
    assert_eq!(shades, [10, 24, 51, 55, 100]);
    assert!(items(&out)
        .iter()
        .all(|i| i.starts_with("<g class=\"merlion-chart-item merlion-chart-accent\"")));

    // A computed domain runs from the least value to the greatest, as written.
    let out = svg(RETENTION, 720.0);
    let root = &out[..out.find('>').unwrap()];
    assert_eq!(attr(root, "data-merlion-fill-type"), Some("sequential"));
    assert_eq!(attr(root, "data-merlion-fill-domain"), Some("31.5 71.2"));
    assert!(attr(root, "data-merlion-fill-mid").is_none());
    let (lo, hi) = (nanos("31.5"), nanos("71.2"));
    for item in items(&out) {
        let v = nanos(attr(item, "data-merlion-fill").unwrap());
        assert_eq!(shade(item), exact_shade(v - lo, hi - lo), "{item}");
    }
}

#[test]
fn diverging_shades_split_at_the_midpoint() {
    // A computed domain reaches as far below the midpoint as above it.
    let src = spec_with(
        r#"{"type": "diverging"}"#,
        &[
            ("a", "r", "-3"),
            ("b", "r", "1"),
            ("c", "r", "6"),
            ("d", "r", "0"),
        ],
    );
    let out = svg(&src, 720.0);
    let root = &out[..out.find('>').unwrap()];
    assert_eq!(attr(root, "data-merlion-fill-type"), Some("diverging"));
    assert_eq!(attr(root, "data-merlion-fill-domain"), Some("-6 6"));
    assert_eq!(attr(root, "data-merlion-fill-mid"), Some("0"));
    let got: Vec<(&str, u32)> = items(&out)
        .into_iter()
        .map(|i| (attr(i, "class").unwrap(), shade(i)))
        .collect();
    assert_eq!(
        got,
        [
            ("merlion-chart-item merlion-chart-danger", 55),
            ("merlion-chart-item merlion-chart-accent", 25),
            ("merlion-chart-item merlion-chart-accent", 100),
            ("merlion-chart-item merlion-chart-neutral", 10),
        ]
    );

    // An authored domain and midpoint: each side spans its own distance.
    let src = spec_with(
        r#"{"type": "diverging", "domain": [0, 100], "mid": 80}"#,
        &[
            ("a", "r", "0"),
            ("b", "r", "40"),
            ("c", "r", "80"),
            ("d", "r", "90"),
            ("e", "r", "100"),
        ],
    );
    let (_, data, _) = geometry(&src, 720.0);
    let got: Vec<(Side, u32)> = data.cells.iter().map(|c| (c.side, c.shade)).collect();
    assert_eq!(
        got,
        [
            (Side::Below, 100),
            (Side::Below, 55),
            (Side::At, 10),
            (Side::Above, 55),
            (Side::Above, 100),
        ]
    );
    let d = data.domain.unwrap();
    assert_eq!((d.lo.as_str(), d.hi.as_str()), ("0", "100"));
    assert_eq!(d.mid.as_deref(), Some("80"));
    assert_eq!(d.shading, Shading::Split(800));

    // A computed domain prints its ends to the finest precision among the values.
    let src = spec_with(
        r#"{"type": "diverging", "mid": "0.5"}"#,
        &[("a", "r", "\"-0.25\""), ("b", "r", "\"1.5\"")],
    );
    let (_, data, _) = geometry(&src, 720.0);
    let d = data.domain.unwrap();
    assert_eq!((d.lo.as_str(), d.hi.as_str()), ("-0.50", "1.50"));
    assert_eq!(d.shading, Shading::Split(500));
    assert_eq!(data.cells[0].shade, exact_shade(75, 100));

    // Every return against a symmetric domain around zero.
    let out = svg(RETURNS, 720.0);
    let root = &out[..out.find('>').unwrap()];
    assert_eq!(attr(root, "data-merlion-fill-domain"), Some("-12.8 12.8"));
    let reach = nanos("12.8");
    for item in items(&out) {
        let v = nanos(attr(item, "data-merlion-fill").unwrap());
        let class = attr(item, "class").unwrap();
        let want = match v.signum() {
            1 => (
                "merlion-chart-item merlion-chart-accent",
                exact_shade(v, reach),
            ),
            -1 => (
                "merlion-chart-item merlion-chart-danger",
                exact_shade(-v, reach),
            ),
            _ => ("merlion-chart-item merlion-chart-neutral", SHADE_FLOOR),
        };
        assert_eq!((class, shade(item)), want, "{item}");
    }
}

#[test]
fn null_values_leave_their_cell_empty_with_an_info() {
    let out = render_chart(RETURNS, &opts(720.0));
    let infos: Vec<_> = out
        .diagnostics
        .iter()
        .map(|d| (d.code, d.message.as_str()))
        .collect();
    assert_eq!(
        infos,
        [(
            "I041",
            "`/marks/0`: 1 of 96 rows have no value for this mark and are not drawn"
        )]
    );
    let drawn = out.svg.unwrap();
    let items = items(&drawn);
    assert_eq!(items.len(), 95);
    assert!(!items
        .iter()
        .any(|i| attr(i, "data-merlion-y") == Some("2026")
            && attr(i, "data-merlion-x") == Some("Dec")));
    // The column and the row still hold their place.
    let (_, data, _) = geometry(RETURNS, 720.0);
    assert_eq!(data.x.len(), 12);
    assert_eq!(data.y.len(), 8);
}

/// The scale legend's markup.
fn scale(svg: &str) -> &str {
    let legend = &svg[svg
        .find("<g class=\"merlion-chart-legend merlion-chart-scale\">")
        .unwrap()..];
    &legend[..legend.find("</g>\n").unwrap()]
}

/// The strip's gradient stops: offset, opacity and class.
fn stops(legend: &str) -> Vec<(&str, &str, &str)> {
    legend
        .match_indices("<stop")
        .map(|(i, _)| {
            let s = &legend[i..];
            (
                attr(s, "offset").unwrap(),
                attr(s, "stop-opacity").unwrap(),
                attr(s, "class").unwrap(),
            )
        })
        .collect()
}

#[test]
fn the_scale_legend_prints_the_domain_as_written() {
    let out = svg(CORRELATION, 720.0);
    let id = attr(&out, "id").unwrap();
    let legend = scale(&out);
    assert!(legend.contains(&format!("<linearGradient id=\"{id}-fill\"")));
    assert!(legend.contains(&format!("fill=\"url(#{id}-fill)\"")));
    assert_eq!(
        stops(legend),
        [
            ("0", "1", "merlion-chart-stop merlion-chart-danger"),
            ("0.5", "0.1", "merlion-chart-stop merlion-chart-danger"),
            ("0.5", "0.1", "merlion-chart-stop merlion-chart-accent"),
            ("1", "1", "merlion-chart-stop merlion-chart-accent"),
        ]
    );
    let values: Vec<&str> = legend
        .match_indices(" data-merlion-value=\"")
        .map(|(i, _)| attr(&legend[i..], "data-merlion-value").unwrap())
        .collect();
    assert_eq!(values, ["-1", "1", "0"]);
    assert!(legend.contains(">Correlation of monthly returns<"));

    let (_, data, g) = geometry(RETENTION, 720.0);
    let d = data.domain.as_ref().unwrap();
    assert_eq!(
        (d.lo.as_str(), d.hi.as_str(), d.mid.as_deref()),
        ("31.5", "71.2", None)
    );
    let l = g.legend.as_ref().unwrap();
    assert!(l.lo.x < l.hi.x);
    assert!(l.mid.is_none());
    assert_eq!(l.shading, Shading::Rising);
    assert!(l.strip.x + l.strip.w <= g.width - 8.0);
    assert!(l.strip.y + l.strip.h < g.plot.y);

    let hidden = RETENTION.replacen("\"chart\": 1,", "\"chart\": 1, \"legend\": false,", 1);
    let (_, _, h) = geometry(&hidden, 720.0);
    assert!(h.legend.is_none());
    assert!(h.plot.y < g.plot.y);
    assert!(!svg_of(&hidden).contains("merlion-chart-scale"));
}

#[test]
fn a_domain_with_equal_ends_shades_the_strip_flat() {
    // Every value at the midpoint: each cell and the whole strip take the line role at the
    // lightest shade, and the midpoint, equal to both ends, is not printed again.
    let at_mid = spec_with(
        r#"{"type": "diverging"}"#,
        &[("a", "r", "0"), ("b", "r", "0"), ("a", "s", "0")],
    );
    let (_, data, g) = geometry(&at_mid, 720.0);
    let d = data.domain.as_ref().unwrap();
    assert_eq!((d.lo.as_str(), d.hi.as_str()), ("0", "0"));
    assert_eq!(d.shading, Shading::Flat(Side::At, SHADE_FLOOR));
    assert!(data
        .cells
        .iter()
        .all(|c| (c.side, c.shade) == (Side::At, SHADE_FLOOR)));
    assert!(g.legend.as_ref().unwrap().mid.is_none());
    let out = svg(&at_mid, 720.0);
    assert_eq!(
        stops(scale(&out)),
        [
            ("0", "0.1", "merlion-chart-stop merlion-chart-neutral"),
            ("1", "0.1", "merlion-chart-stop merlion-chart-neutral"),
        ]
    );
    assert!(items(&out)
        .iter()
        .all(|i| attr(i, "class") == Some("merlion-chart-item merlion-chart-neutral")));

    // Equal values on a sequential scale: every cell and the whole strip at the full shade.
    let equal = spec_with(
        r#"{"type": "sequential"}"#,
        &[("a", "r", "\"4.5\""), ("b", "r", "\"4.50\"")],
    );
    let (_, data, _) = geometry(&equal, 720.0);
    let d = data.domain.as_ref().unwrap();
    assert_eq!((d.lo.as_str(), d.hi.as_str()), ("4.5", "4.5"));
    assert_eq!(d.shading, Shading::Flat(Side::Above, SHADE_FULL));
    assert!(data
        .cells
        .iter()
        .all(|c| (c.side, c.shade) == (Side::Above, SHADE_FULL)));
    let out = svg(&equal, 720.0);
    assert_eq!(
        stops(scale(&out)),
        [
            ("0", "1", "merlion-chart-stop merlion-chart-accent"),
            ("1", "1", "merlion-chart-stop merlion-chart-accent"),
        ]
    );
    assert!(items(&out).iter().all(|i| shade(i) == SHADE_FULL));
}

#[test]
fn scale_ends_too_wide_for_one_line_stack() {
    let src = spec_with(
        r#"{"type": "diverging", "label": "Net flow"}"#,
        &[
            ("a", "r", "\"-123456789.123456789\""),
            ("b", "r", "\"123456789.123456789\""),
        ],
    );
    let (_, data, g) = geometry(&src, 240.0);
    let d = data.domain.as_ref().unwrap();
    assert_eq!(
        (d.lo.as_str(), d.hi.as_str()),
        ("-123456789.123456789", "123456789.123456789")
    );
    let l = g.legend.as_ref().unwrap();
    assert!(l.lo.label.width + l.hi.label.width + 8.0 > g.width - 16.0);
    let (lo, hi) = (text_rect(&l.lo, false), text_rect(&l.hi, false));
    // The low end stays under the strip's left end, the high end takes the next line at
    // its right end, and no midpoint is printed.
    assert!((lo.x - 8.0).abs() < 1e-9);
    assert!((hi.x + hi.w - (l.strip.x + l.strip.w)).abs() < 1e-9);
    assert!(hi.y >= lo.y + lo.h);
    assert!(hi.x >= 8.0 && hi.x + hi.w <= g.width - 8.0 + 1e-9);
    assert!(lo.x + lo.w <= g.width - 8.0 + 1e-9);
    assert!(l.mid.is_none());
    assert!(hi.y + hi.h < g.plot.y);
    assert!(g.y_title.is_none() || g.y_title.as_ref().unwrap().y > hi.y + hi.h);

    // Wide enough, the ends share one line again.
    let (_, _, g) = geometry(&src, 720.0);
    let l = g.legend.as_ref().unwrap();
    assert_eq!(l.lo.y, l.hi.y);
    assert!(!overlap(&text_rect(&l.lo, false), &text_rect(&l.hi, false)));
}

fn svg_of(src: &str) -> String {
    svg(src, 720.0)
}

fn inside(t: &TextGeom, r: &Rect, clear: f64) -> bool {
    t.x - t.label.width / 2.0 >= r.x + clear - 1e-9
        && t.x + t.label.width / 2.0 <= r.x + r.w - clear + 1e-9
        && t.y - t.label.height / 2.0 >= r.y + clear - 1e-9
        && t.y + t.label.height / 2.0 <= r.y + r.h - clear + 1e-9
}

#[test]
fn labels_draw_only_when_every_label_fits_its_cell() {
    let (_, _, g) = geometry(RETENTION, 720.0);
    assert!(g.cells.iter().all(|c| c.label.is_some()));
    for c in &g.cells {
        assert!(inside(c.label.as_ref().unwrap(), &c.rect, 2.0));
    }
    let (_, _, narrow) = geometry(RETENTION, 240.0);
    assert!(narrow.cells.iter().all(|c| c.label.is_none()));
    assert!(!svg(RETENTION, 240.0).contains("class=\"merlion-chart-label"));
}

/// WCAG relative luminance of a computed colour.
fn luminance(color: &str) -> f64 {
    let rgba = rgba8(color).unwrap_or_else(|| panic!("{color}"));
    let channel = |v: u8| {
        let s = f64::from(v) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    channel(rgba[0]) * 0.2126 + channel(rgba[1]) * 0.7152 + channel(rgba[2]) * 0.0722
}

fn contrast(a: &str, b: &str) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// A paint as drawn: `currentColor` resolves to the nearest `color`.
fn paint(engine: &Engine, e: usize, prop: &str) -> String {
    let v = engine.computed(e, prop).unwrap();
    if v != "currentColor" {
        return v;
    }
    let mut at = Some(e);
    while let Some(i) = at {
        let c = engine.computed(i, "color").unwrap();
        if !c.is_empty() {
            return c;
        }
        at = engine.els[i].parent;
    }
    panic!("no colour for {prop}");
}

#[test]
fn labels_keep_the_foreground_on_background_contrast_in_every_theme() {
    let (sheet, _) = compile(THEMES, &StylesheetLimits::default());
    let sheet = sheet.unwrap();
    let plain = svg(RETURNS, 720.0);
    for theme in ["light", "dark", "harbour", "lantern"] {
        let baked = render_chart(
            RETURNS,
            &RenderOptions {
                palette: Some(sheet.palette(Some(theme), None).unwrap()),
                ..opts(720.0)
            },
        )
        .svg
        .unwrap();
        let without_style = {
            let a = baked.find("<style>").unwrap();
            let b = baked.find("</style>").unwrap() + 8;
            format!("{}{}", &baked[..a], &baked[b..])
        };
        let reference = Engine::new(
            &plain,
            &[("data-theme", theme)],
            &[&sheet.to_css()],
            true,
            false,
        );
        let actual = Engine::new(&baked, &[], &[], true, false);
        let fallback = Engine::new(&without_style, &[], &[], false, false);
        let root = reference.with_class("merlion-chart")[0];
        let token = |name: &str| reference.custom(root, name).unwrap();
        let (fg, bg) = (token("--merlion-fg"), token("--merlion-bg"));

        let labels = actual.with_class("merlion-chart-label");
        assert_eq!(labels.len(), 95, "{theme}");
        for (k, &e) in labels.iter().enumerate() {
            let r = reference.with_class("merlion-chart-label")[k];
            let f = fallback.with_class("merlion-chart-label")[k];
            let fill = paint(&actual, e, "fill");
            let stroke = paint(&actual, e, "stroke");
            for (engine, i) in [(&reference, r), (&fallback, f)] {
                assert!(same(&fill, &paint(engine, i, "fill"), 1), "{theme}");
                assert!(same(&stroke, &paint(engine, i, "stroke"), 1), "{theme}");
            }
            assert!(same(&fill, &fg, 1), "{theme}: label {fill}");
            assert!(same(&stroke, &bg, 1), "{theme}: halo {stroke}");
            assert!(contrast(&fill, &stroke) >= 4.5, "{theme}");
        }

        let tiles = actual.with_class("merlion-chart-tile");
        for (k, &e) in tiles.iter().enumerate() {
            let parent = actual.els[e].parent.unwrap();
            let fill = paint(&actual, e, "fill");
            let r = reference.with_class("merlion-chart-tile")[k];
            let f = fallback.with_class("merlion-chart-tile")[k];
            assert!(same(&fill, &paint(&fallback, f, "fill"), 1), "{theme}");
            // The neutral `line` role mixes the two foundations; the others are tokens.
            for (class, role) in [
                ("merlion-chart-accent", "--merlion-accent"),
                ("merlion-chart-danger", "--merlion-danger"),
            ] {
                if actual.els[parent].has_class(class) {
                    assert!(same(&fill, &token(role), 1), "{theme}: {role} {fill}");
                    assert!(same(&fill, &paint(&reference, r, "fill"), 1), "{theme}");
                }
            }
        }
        for (k, &e) in actual.with_class("merlion-chart-stop").iter().enumerate() {
            let colour = paint(&actual, e, "stop-color");
            let f = fallback.with_class("merlion-chart-stop")[k];
            assert!(
                same(&colour, &paint(&fallback, f, "stop-color"), 1),
                "{theme}"
            );
        }
    }
}

#[test]
fn long_column_names_turn_upright() {
    let (_, _, g) = geometry(CORRELATION, 720.0);
    assert!(!g.upright);
    let (_, _, g) = geometry(CORRELATION, 560.0);
    assert!(g.upright, "\"Treasuries\" is wider than its column");
    let top = g.plot.y + g.plot.h + 6.0;
    for t in &g.x_ticks {
        // Turned about its centre, the label reads upward with its end at the axis.
        assert!((t.text.y - t.text.label.width / 2.0 - top).abs() < 1e-9);
        assert!(t.text.y + t.text.label.width / 2.0 <= g.height - 8.0 + 1e-9);
    }
    let out = svg(CORRELATION, 560.0);
    let axes = &out[out.find("<g class=\"merlion-chart-axes\">").unwrap()..];
    assert_eq!(axes.matches("transform=\"rotate(-90 ").count(), 8);
}

/// A cell chart with one cell per column in each row.
fn grid(xs: &[String], ys: &[&str]) -> String {
    let rows: Vec<String> = ys
        .iter()
        .flat_map(|y| {
            xs.iter()
                .enumerate()
                .map(move |(i, x)| format!(r#"{{"x": "{x}", "y": "{y}", "v": {}}}"#, i % 7))
        })
        .collect();
    format!(
        r#"{{"chart": 1, "title": "t", "x": {{"type": "band"}}, "y": {{"type": "band"}}, "fill": {{"type": "sequential"}}, "data": [{}], "marks": [{{"type": "cell", "x": "x", "y": "y", "fill": "v"}}]}}"#,
        rows.join(", ")
    )
}

/// Upright x labels side by side: each clears the next by at least 4 px.
fn upright_apart(g: &CellGeometry) -> bool {
    g.x_ticks.windows(2).all(|p| {
        let (a, b) = (text_rect(&p[0].text, true), text_rect(&p[1].text, true));
        b.x - (a.x + a.w) >= 4.0 - 1e-9
    })
}

#[test]
fn upright_labels_narrower_than_their_columns_keep_every_kth() {
    let days: Vec<String> = (1..=31).map(|d| d.to_string()).collect();
    let months: Vec<String> = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
    .map(String::from)
    .to_vec();
    // 31 days at 320 px keep days 1, 4, 7 … 31; 12 months at 240 px keep every other month.
    for (xs, width, every) in [(&days, 320.0, 3), (&months, 240.0, 2)] {
        let src = grid(xs, &["North", "South"]);
        let (_, _, g) = geometry(&src, width);
        let at = format!("{} columns at {width}", xs.len());
        assert!(g.upright, "{at}");
        let step = g.plot.w / xs.len() as f64;
        let tallest = g
            .x_ticks
            .iter()
            .fold(0.0f64, |a, t| a.max(t.text.label.height));
        // k: the fewest columns that hold the tallest label and 4 px.
        let k = ((tallest + 4.0) / step).ceil() as usize;
        assert_eq!(k, every, "{at}");
        assert!((k - 1) as f64 * step < tallest + 4.0, "{at}");
        assert!(k as f64 * step >= tallest + 4.0, "{at}");
        let kept: Vec<&str> = g.x_ticks.iter().map(|t| t.value.as_str()).collect();
        let want: Vec<&str> = xs.iter().step_by(k).map(String::as_str).collect();
        assert_eq!(kept, want, "{at}");
        assert!(upright_apart(&g), "{at}");
        // Each kept label stands under its own column.
        for t in &g.x_ticks {
            let i = xs.iter().position(|x| *x == t.value).unwrap();
            assert!((t.pos - (g.plot.x + (i as f64 + 0.5) * step)).abs() < 1e-9);
        }
        let out = svg(&src, width);
        let axes = &out[out.find("<g class=\"merlion-chart-axes\">").unwrap()..];
        assert_eq!(
            axes.matches("transform=\"rotate(-90 ").count(),
            want.len(),
            "{at}"
        );
    }
    // Wide enough for every upright label, every column keeps its label.
    let (_, _, g) = geometry(&grid(&months, &["North", "South"]), 400.0);
    assert!(g.upright);
    assert_eq!(g.x_ticks.len(), 12);
    assert!(upright_apart(&g));
}

/// A deterministic generator: SplitMix64.
fn rng(seed: u64) -> impl FnMut(u64) -> u64 {
    let mut s = seed;
    move |n| {
        s = s.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = s;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (z ^ (z >> 31)) % n
    }
}

fn overlap(a: &Rect, b: &Rect) -> bool {
    a.x < b.x + b.w - 1e-9
        && b.x < a.x + a.w - 1e-9
        && a.y < b.y + b.h - 1e-9
        && b.y < a.y + a.h - 1e-9
}

fn text_rect(t: &TextGeom, upright: bool) -> Rect {
    let (w, h) = if upright {
        (t.label.height, t.label.width)
    } else {
        (t.label.width, t.label.height)
    };
    Rect {
        x: t.x - w / 2.0,
        y: t.y - h / 2.0,
        w,
        h,
    }
}

#[test]
fn generated_grids_keep_cells_labels_and_ticks_apart() {
    let words = [
        "North",
        "Enterprise",
        "Q3",
        "retention",
        "APAC",
        "2026",
        "of",
        "Wholesale",
    ];
    let mut next = rng(7);
    for case in 0..40 {
        let nx = 1 + next(14) as usize;
        let ny = 1 + next(10) as usize;
        let mut name = |prefix: &str, i: usize| {
            let n = 1 + next(3);
            let w: Vec<&str> = (0..n)
                .map(|_| words[next(words.len() as u64) as usize])
                .collect();
            format!("{prefix}{i} {}", w.join(" "))
        };
        let xs: Vec<String> = (0..nx).map(|i| name("c", i)).collect();
        let ys: Vec<String> = (0..ny).map(|i| name("r", i)).collect();
        let long = next(3) == 0;
        let mut rows = Vec::new();
        for y in &ys {
            for x in &xs {
                if next(6) == 0 {
                    continue;
                }
                let v = next(20_001) as i64 - 10_000;
                let v = if long {
                    // Long computed ends: up to nine whole digits and nine decimals.
                    format!(
                        "{}{}.{:09}",
                        if v < 0 { "-" } else { "" },
                        next(1_000_000_000),
                        next(1_000_000_000)
                    )
                } else {
                    format!(
                        "{}{}.{:02}",
                        if v < 0 { "-" } else { "" },
                        (v / 100).abs(),
                        (v % 100).abs()
                    )
                };
                rows.push(format!(r#"{{"x": "{x}", "y": "{y}", "v": "{v}"}}"#));
            }
        }
        let kind = if next(2) == 0 {
            "sequential"
        } else {
            "diverging"
        };
        let src = format!(
            r#"{{"chart": 1, "title": "Generated grid", "x": {{"type": "band", "label": "Columns"}}, "y": {{"type": "band", "label": "Rows"}}, "fill": {{"type": "{kind}", "label": "Value"}}, "data": [{}], "marks": [{{"type": "cell", "x": "x", "y": "y", "fill": "v", "label": "v"}}]}}"#,
            rows.join(", ")
        );
        for width in [240.0, 320.0, 560.0, 720.0, 960.0] {
            let (_, data, g) = geometry(&src, width);
            let at = format!("case {case} at {width}");
            assert!(
                g.plot.x >= 8.0 && g.plot.x + g.plot.w <= g.width - 8.0,
                "{at}"
            );
            let step_x = g.plot.w / data.x.len() as f64;
            for (i, c) in g.cells.iter().enumerate() {
                // The plot box holds the columns' equal steps, its outer half gaps included.
                let col = (c.rect.x - GAP / 2.0 - g.plot.x) / step_x;
                assert!((col - col.round()).abs() < 1e-9, "{at}");
                assert!(
                    c.rect.x >= g.plot.x + GAP / 2.0 - 1e-9
                        && c.rect.x + c.rect.w <= g.plot.x + g.plot.w - GAP / 2.0 + 1e-9,
                    "{at}"
                );
                assert!(
                    c.rect.y >= g.plot.y && c.rect.y + c.rect.h <= g.plot.y + g.plot.h + 1e-9,
                    "{at}"
                );
                if let Some(l) = &c.label {
                    assert!(inside(l, &c.rect, 2.0), "{at}");
                }
                if let Some(n) = g.cells.get(i + 1) {
                    assert!(!overlap(&c.rect, &n.rect), "{at}");
                }
            }
            assert!(
                g.cells.iter().all(|c| c.label.is_some())
                    || g.cells.iter().all(|c| c.label.is_none()),
                "{at}"
            );
            for t in &g.y_ticks {
                let r = text_rect(&t.text, false);
                assert!(
                    r.x >= 8.0 - 1e-9 && r.x + r.w <= g.plot.x - 10.0 + 1e-9,
                    "{at}"
                );
            }
            let step = step_x;
            for (i, t) in g.x_ticks.iter().enumerate() {
                let r = text_rect(&t.text, g.upright);
                assert!(r.y >= g.plot.y + g.plot.h, "{at}");
                assert!(r.y + r.h <= g.height - 8.0 + 1e-9, "{at}");
                assert!(
                    r.x >= 8.0 - 1e-9 && r.x + r.w <= g.width - 8.0 + 1e-9,
                    "{at}"
                );
                if !g.upright {
                    assert!(r.w <= step - 4.0 + 1e-9, "{at}: {} in {step}", t.value);
                    if let Some(n) = g.x_ticks.get(i + 1) {
                        assert!(!overlap(&r, &text_rect(&n.text, false)), "{at}");
                    }
                }
            }
            if g.upright {
                assert!(upright_apart(&g), "{at}");
            } else {
                assert_eq!(g.x_ticks.len(), data.x.len(), "{at}");
            }
            if let Some(l) = &g.legend {
                assert!(l.strip.x + l.strip.w <= g.width - 8.0 + 1e-9, "{at}");
                let ends = [Some(&l.lo), Some(&l.hi), l.mid.as_ref()];
                let rects: Vec<Rect> = ends
                    .into_iter()
                    .flatten()
                    .map(|t| text_rect(t, false))
                    .collect();
                for (j, r) in rects.iter().enumerate() {
                    assert!(
                        r.x >= 8.0 - 1e-9 && r.x + r.w <= g.width - 8.0 + 1e-9,
                        "{at}"
                    );
                    assert!(r.y + r.h < g.plot.y, "{at}");
                    for o in &rects[j + 1..] {
                        assert!(!overlap(r, o), "{at}");
                    }
                }
            }
        }
    }
}

#[test]
fn fuel_charges_each_cell_and_the_mark() {
    // One unit for the mark, two per cell: the cell and its shade.
    let out = render_chart(RETENTION, &opts(720.0));
    assert_eq!(out.fuel_used, 1 + 2 * 36);
    let starved = render_chart(
        RETENTION,
        &RenderOptions {
            fuel: 8,
            ..opts(720.0)
        },
    );
    assert!(matches!(
        starved.error,
        Some(RenderError::TooLarge { what: "fuel" })
    ));
}

#[test]
fn drawn_text_is_bounded_before_resolving() {
    // Each row draws its categories and value twice, in its attributes and its tooltip.
    let long = |p: &str, i: usize| format!("{p}{i}{}", "a".repeat(2_100));
    let mut rows = Vec::new();
    for y in 0..32 {
        for x in 0..32 {
            rows.push(format!(
                r#"{{"x": "{}", "y": "{}", "v": 1}}"#,
                long("x", x),
                long("y", y)
            ));
        }
    }
    let src = format!(
        r#"{{"chart": 1, "title": "t", "x": {{"type": "band"}}, "y": {{"type": "band"}}, "data": [{}], "marks": [{{"type": "cell", "x": "x", "y": "y", "fill": "v"}}]}}"#,
        rows.join(", ")
    );
    let out = render_chart(
        &src,
        &RenderOptions {
            limits: Limits {
                input_bytes: 8 << 20,
                ..Limits::default()
            },
            ..opts(720.0)
        },
    );
    assert!(matches!(
        out.error,
        Some(RenderError::TooLarge { what: "chart text" })
    ));
    assert!(out.svg.is_none());
}

#[test]
fn reading_a_cell_chart_as_one_with_axes_fails_with_e021() {
    let mut diagnostics = Diagnostics::new(false);
    assert!(spec::read(RETENTION, 64, &mut diagnostics).is_none());
    assert_eq!(diagnostics.items[0].code, "E021");
}

#[test]
fn the_outline_reads_as_a_table() {
    let out = render_chart(RETURNS, &opts(720.0));
    let outline = out.outline.unwrap();
    let mut lines = outline.lines();
    assert_eq!(
        lines.next(),
        Some(
            "Chart. November gained in seven of the last eight years; the deepest month was March 2020. 96 rows. Fill: return, diverging at 0, -12.8 to 12.8."
        )
    );
    assert_eq!(lines.next(), Some("year | month | return"));
    assert_eq!(lines.next(), Some("2019 | Jan | 8.0"));
    assert_eq!(lines.last(), Some("2026 | Dec | -"));
    let drawn = out.svg.unwrap();
    assert!(drawn.contains(">Heatmap of return by year and month, 95 cells in 8 rows and 12 columns, diverging scale from -12.8 through 0 to 12.8.</desc>"));
}

#[test]
fn cell_errors_name_their_json_path() {
    for (src, code, path) in [
        (
            include_str!("fixtures/chart/invalid/cell-with-bar.json"),
            "E021",
            "`/marks/1`: a cell chart holds one cell mark, so it cannot also hold a bar mark",
        ),
        (
            include_str!("fixtures/chart/invalid/cell-second.json"),
            "E021",
            "`/marks/1`: a chart holds one cell mark",
        ),
        (
            include_str!("fixtures/chart/invalid/cell-linear-axis.json"),
            "E021",
            "`/marks/0`: a cell mark needs a band x axis and a band y axis",
        ),
        (
            include_str!("fixtures/chart/invalid/cell-series.json"),
            "E021",
            "`/series`: does not apply to a cell chart",
        ),
        (
            include_str!("fixtures/chart/invalid/cell-height.json"),
            "E021",
            "`/height`: does not apply to a cell chart",
        ),
        (
            include_str!("fixtures/chart/invalid/cell-missing-fill.json"),
            "E021",
            "`/marks/0`: a cell mark needs `fill`",
        ),
        (
            include_str!("fixtures/chart/invalid/cell-fill-constant.json"),
            "E021",
            "`/marks/0/fill`: expected a field name",
        ),
        (
            include_str!("fixtures/chart/invalid/cell-fill-field.json"),
            "E021",
            "`/marks/0/fill`: no row has the field `rate`",
        ),
        (
            include_str!("fixtures/chart/invalid/cell-fill-type.json"),
            "E021",
            "`/fill/type`: expected \"sequential\" or \"diverging\"",
        ),
        (
            include_str!("fixtures/chart/invalid/cell-mid-sequential.json"),
            "E021",
            "`/fill/mid`: applies only to a diverging scale",
        ),
        (
            include_str!("fixtures/chart/invalid/cell-type-case.json"),
            "E021",
            "`/fill/type`: expected \"sequential\" or \"diverging\"",
        ),
        (
            include_str!("fixtures/chart/invalid/cell-category-twice.json"),
            "E021",
            "`/x/domain`: \"Q2\" is listed twice",
        ),
        (
            include_str!("fixtures/chart/invalid/fill-without-cell.json"),
            "E021",
            "`/fill`: applies only to a chart with a cell mark",
        ),
        (
            include_str!("fixtures/chart/invalid/cell-duplicate.json"),
            "E022",
            "`/data/3`: x \"Q1\" and y \"Americas\" already have a cell, from `/data/0`",
        ),
        (
            include_str!("fixtures/chart/invalid/cell-value.json"),
            "E022",
            "`/data/4/resolved`: expected a finite binary64 number",
        ),
        (
            include_str!("fixtures/chart/invalid/cell-outside-domain.json"),
            "E022",
            "`/data/4/resolved`: 104.0 lies outside `/fill/domain`",
        ),
        (
            include_str!("fixtures/chart/invalid/cell-domain-order.json"),
            "E022",
            "`/fill/domain`: the minimum must be below the maximum",
        ),
        (
            include_str!("fixtures/chart/invalid/cell-domain-value.json"),
            "E022",
            "`/fill/domain/0`: expected a finite binary64 number",
        ),
        (
            include_str!("fixtures/chart/invalid/cell-mid-outside.json"),
            "E022",
            "`/fill/mid`: the midpoint 100 must lie strictly between the ends of `/fill/domain`",
        ),
        (
            include_str!("fixtures/chart/invalid/cell-mid-value.json"),
            "E022",
            "`/fill/mid`: expected a finite binary64 number",
        ),
        (
            include_str!("fixtures/chart/invalid/cell-category-domain.json"),
            "E022",
            "`/data/9`: \"Africa\" is not in `/y/domain`",
        ),
    ] {
        let diagnostics = check_chart(src, false);
        let errors: Vec<_> = diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .collect();
        assert_eq!(errors.len(), 1, "{path}: {errors:?}");
        assert_eq!(errors[0].code, code, "{path}");
        assert!(errors[0].message.starts_with(path), "{}", errors[0].message);
        assert!(errors[0].span.line > 1, "{path}");
        assert!(render_chart(src, &opts(720.0)).svg.is_none(), "{path}");
    }
}
