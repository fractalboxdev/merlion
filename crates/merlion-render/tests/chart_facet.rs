//! Small multiples through the public core API (specs/chart.md#facets).

mod svg_support;

use merlion_render::chart::facet::{bubble_top, wanted_columns, COLUMN_GAP, MIN_PLOT};
use merlion_render::chart::layout::{ChartGeometry, PanelGeom, Shape};
use merlion_render::chart::resolve::Resolved;
use merlion_render::chart::spec::{MarkType, MAX_PANELS};
use merlion_render::chart::{layout, resolve, spec};
use merlion_render::fuel::Fuel;
use merlion_render::geometry::gantt::{Rect, TextGeom};
use merlion_render::{
    check_chart, render_chart, Diagnostics, RenderError, RenderOptions, Severity,
};
use svg_support::{assert_safe, assert_well_formed};

const REVENUE: &str = include_str!("fixtures/chart/facet-revenue-regions.json");
const USERS: &str = include_str!("fixtures/chart/facet-mau-platforms.json");
const CHANNELS: &str = include_str!("fixtures/chart/facet-channel-years.json");
const FIXTURES: [(&str, &str); 3] = [
    ("facet-revenue-regions", REVENUE),
    ("facet-mau-platforms", USERS),
    ("facet-channel-years", CHANNELS),
];
const WIDTHS: [f64; 6] = [240.0, 320.0, 400.0, 560.0, 720.0, 960.0];

fn opts(width: f64) -> RenderOptions {
    RenderOptions {
        strict: true,
        target_width: width,
        ..Default::default()
    }
}

/// The resolved values and geometry of a chart that renders, through the core's stages.
fn stages(src: &str, width: f64) -> (Resolved, ChartGeometry) {
    let mut diagnostics = Diagnostics::new(true);
    let s = spec::read(src, 64, &mut diagnostics).expect("spec");
    let mut fuel = Fuel::new(1_000_000);
    let r = resolve::resolve(src, &s, &mut diagnostics, &mut fuel)
        .expect("fuel")
        .unwrap_or_else(|| panic!("{:?}", diagnostics.items));
    let g = layout::layout(&s, &r, &opts(width), &mut diagnostics).expect("layout");
    assert!(!diagnostics.has_errors(), "{:?}", diagnostics.items);
    (r, g)
}

fn svg(src: &str, width: f64) -> String {
    let out = render_chart(src, &opts(width));
    assert_eq!(out.error, None, "{:?}", out.diagnostics);
    out.svg.unwrap()
}

fn attr<'a>(markup: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {name}=\"");
    let i = markup.find(&key)? + key.len();
    Some(&markup[i..i + markup[i..].find('"')?])
}

/// Each panel group's markup, from its opening tag to the next panel or the end.
fn panel_groups(svg: &str) -> Vec<&str> {
    let starts: Vec<usize> = svg
        .match_indices("<g class=\"merlion-chart-panel\"")
        .map(|(i, _)| i)
        .collect();
    starts
        .iter()
        .enumerate()
        .map(|(k, &i)| &svg[i..starts.get(k + 1).copied().unwrap_or(svg.len())])
        .collect()
}

/// A chart of `regions` × two quarters of bars, faceted by region.
fn bars(regions: &[String], facet: &str) -> String {
    let rows: Vec<String> = regions
        .iter()
        .flat_map(|r| {
            [("Q1", "12.5"), ("Q2", "13.25")]
                .map(|(q, v)| format!(r#"{{"region": "{r}", "quarter": "{q}", "sales": "{v}"}}"#))
        })
        .collect();
    format!(
        r#"{{"chart": 1, "title": "Sales", "x": {{"type": "band"}}, "y": {{"type": "linear"}}, "facet": {facet}, "data": [{}], "marks": [{{"type": "bar", "x": "quarter", "y": "sales"}}]}}"#,
        rows.join(", ")
    )
}

fn names(n: usize) -> Vec<String> {
    (0..n).map(|i| format!("Region {i:02}")).collect()
}

/// The box a text's glyphs cover, as `(x0, y0, x1, y1)`: its geometry places the
/// centre of its line boxes, and each line's glyphs fill one font size of its line box.
fn text_box(t: &TextGeom) -> (f64, f64, f64, f64) {
    let leading = t.label.lines.first().map_or(0.0, |l| l.height - l.size);
    let (w, h) = (t.label.width, t.label.height - leading);
    (t.x - w / 2.0, t.y - h / 2.0, t.x + w / 2.0, t.y + h / 2.0)
}

fn overlap(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> bool {
    a.0 < b.2 - 0.01 && b.0 < a.2 - 0.01 && a.1 < b.3 - 0.01 && b.1 < a.3 - 0.01
}

/// Every text the chart draws, named for the failure message.
fn drawn_text(g: &ChartGeometry) -> Vec<(String, TextGeom)> {
    let mut out = Vec::new();
    for l in &g.legend {
        out.push((format!("legend {}", l.series), l.text.clone()));
    }
    if let Some(sizes) = &g.sizes {
        if let Some(t) = &sizes.title {
            out.push(("size title".to_string(), t.clone()));
        }
        for k in &sizes.keys {
            out.push((format!("size key {}", k.value), k.text.clone()));
        }
    }
    for (name, t) in [("x title", &g.x_title), ("y title", &g.y_title)] {
        if let Some(t) = t {
            out.push((name.to_string(), t.clone()));
        }
    }
    for p in &g.panels {
        out.push((format!("title {}", p.value), p.title.clone()));
        if p.x_labels {
            for t in &p.x_ticks {
                out.push((format!("{} x tick {}", p.value, t.value), t.text.clone()));
            }
        }
        if p.y_labels {
            for t in &p.y_ticks {
                out.push((format!("{} y tick {}", p.value, t.value), t.text.clone()));
            }
        }
        for m in &p.marks {
            for (i, it) in m.items.iter().enumerate() {
                if let Some(l) = &it.label {
                    out.push((format!("{} mark {} label {i}", p.value, m.index), l.clone()));
                }
            }
            for (i, t) in m.notes.iter().chain(&m.totals).enumerate() {
                out.push((format!("{} mark {} note {i}", p.value, m.index), t.clone()));
            }
        }
    }
    out
}

#[test]
fn every_fixture_renders_well_formed_and_safe_at_every_width() {
    for (name, src) in FIXTURES {
        for w in WIDTHS {
            let out = svg(src, w);
            assert_well_formed(&out);
            let id = attr(&out, "id").unwrap();
            assert_safe(&out, id);
            assert_eq!(out, svg(src, w), "{name} at {w} is deterministic");
        }
    }
}

#[test]
fn panels_follow_first_appearance_or_the_authored_domain() {
    let (r, g) = stages(REVENUE, 720.0);
    let order = [
        "North America",
        "Europe",
        "Asia Pacific",
        "Japan",
        "Latin America",
        "Middle East & Africa",
    ];
    assert_eq!(r.panels.as_ref().unwrap().values.len(), 6);
    let drawn: Vec<&str> = g.panels.iter().map(|p| p.value.as_ref()).collect();
    assert_eq!(drawn, order);
    // `facet.domain` lists Android before iOS although iOS rows come first in no order
    // that matters: the domain sets the panel order.
    let (_, g) = stages(USERS, 720.0);
    let drawn: Vec<&str> = g.panels.iter().map(|p| p.value.as_ref()).collect();
    assert_eq!(drawn, ["Android", "iOS", "Web", "Desktop"]);
    // A panel's value is read as written: a number keeps its text.
    let numbers = CHANNELS.replace("\"year\": \"2025\"", "\"year\": 2025");
    let (_, g) = stages(&numbers, 720.0);
    assert_eq!(g.panels[0].value.as_ref(), "2025");
    assert_eq!(g.panels[1].value.as_ref(), "2026");
}

/// Rows and columns of a geometry's grid, from the panels' plot boxes.
fn grid(g: &ChartGeometry) -> (usize, usize) {
    let mut xs: Vec<f64> = g.panels.iter().map(|p| p.plot.x).collect();
    xs.sort_by(f64::total_cmp);
    xs.dedup();
    let mut ys: Vec<f64> = g.panels.iter().map(|p| p.plot.y).collect();
    ys.sort_by(f64::total_cmp);
    ys.dedup();
    (ys.len(), xs.len())
}

#[test]
fn every_panel_has_the_same_plot_box_on_one_grid() {
    for (name, src) in FIXTURES {
        for w in WIDTHS {
            let (_, g) = stages(src, w);
            let first = g.panels[0].plot;
            assert_eq!(
                g.plot, first,
                "{name} at {w}: the root plot is the first panel's"
            );
            let (_, columns) = grid(&g);
            for (i, p) in g.panels.iter().enumerate() {
                assert_eq!(
                    (p.plot.w, p.plot.h),
                    (first.w, first.h),
                    "{name} at {w}: panel {i}"
                );
                // Row-major: column `i % columns`, row `i / columns`.
                let left = &g.panels[i - i % columns];
                assert_eq!(p.plot.y, left.plot.y, "{name} at {w}: panel {i} row");
                let above = &g.panels[i % columns];
                assert_eq!(p.plot.x, above.plot.x, "{name} at {w}: panel {i} column");
                if i % columns > 0 {
                    let prev = &g.panels[i - 1].plot;
                    assert!(
                        p.plot.x >= prev.x + prev.w + COLUMN_GAP,
                        "{name} at {w}: panel {i} clears the panel to its left"
                    );
                }
                assert!(p.plot.x + p.plot.w <= w, "{name} at {w}: panel {i}");
                assert!(p.plot.y + p.plot.h <= g.height, "{name} at {w}: panel {i}");
            }
        }
    }
}

#[test]
fn columns_follow_the_authored_number_and_drop_below_the_narrowest_plot() {
    assert_eq!(wanted_columns(6, Some(3)), 3);
    assert_eq!(wanted_columns(4, None), 2);
    // Six regions in three columns while each plot keeps MIN_PLOT; one column at phone
    // widths.
    for (w, columns) in [
        (960.0, 3),
        (720.0, 3),
        (560.0, 3),
        (400.0, 2),
        (320.0, 1),
        (240.0, 1),
    ] {
        let (_, g) = stages(REVENUE, w);
        let (rows, c) = grid(&g);
        assert_eq!(c, columns, "revenue at {w}");
        assert_eq!(rows, 6usize.div_ceil(columns), "revenue at {w}");
        if c > 1 {
            assert!(g.plot.w >= MIN_PLOT, "revenue at {w}: {}", g.plot.w);
        }
    }
    // Four platforms default to two columns.
    for (w, columns) in [(960.0, 2), (720.0, 2), (320.0, 2), (240.0, 1)] {
        let (_, g) = stages(USERS, w);
        assert_eq!(grid(&g).1, columns, "users at {w}");
    }
    // A plot height follows its width, from 110 to 260 px.
    let (_, wide) = stages(USERS, 960.0);
    let (_, narrow) = stages(USERS, 240.0);
    assert!(wide.plot.h <= 260.0 && narrow.plot.h >= 110.0);
}

#[test]
fn every_panel_places_values_on_the_same_scales() {
    for (name, src) in FIXTURES {
        let (_, g) = stages(src, 720.0);
        let ticks = |p: &PanelGeom| {
            let along = |t: &[merlion_render::chart::layout::AxisTick], o: f64| {
                t.iter()
                    .map(|t| (t.value.clone(), ((t.pos - o) * 100.0).round() as i64))
                    .collect::<Vec<_>>()
            };
            (along(&p.x_ticks, p.plot.x), along(&p.y_ticks, p.plot.y))
        };
        let first = ticks(&g.panels[0]);
        for p in &g.panels {
            assert_eq!(ticks(p), first, "{name}: panel {}", p.value);
        }
    }
    // A bar of 412.0 in the first panel is 412.0 / 94.0 times as tall as one of 94.0 in
    // the fourth: one y scale from zero across every panel.
    let (_, g) = stages(REVENUE, 720.0);
    let height = |p: &PanelGeom, i: usize| match p.marks[0].items[i].shape {
        Shape::Bar { rect, .. } => rect.h,
        ref s => panic!("{s:?}"),
    };
    let ratio = height(&g.panels[0], 0) / height(&g.panels[3], 3);
    assert!((ratio - 412.0 / 94.0).abs() < 0.02, "{ratio}");
}

#[test]
fn tick_labels_sit_on_the_first_column_and_the_foot_of_each_column() {
    for (name, src) in FIXTURES {
        for w in WIDTHS {
            let (_, g) = stages(src, w);
            let (_, columns) = grid(&g);
            let n = g.panels.len();
            for (i, p) in g.panels.iter().enumerate() {
                assert_eq!(p.y_labels, i % columns == 0, "{name} at {w}: panel {i}");
                assert_eq!(
                    p.x_labels,
                    columns == 1 || i + columns >= n,
                    "{name} at {w}: panel {i}"
                );
            }
            let out = svg(src, w);
            for (i, group) in panel_groups(&out).into_iter().enumerate() {
                let p = &g.panels[i];
                let drawn = group.matches("class=\"merlion-chart-tick ").count();
                let expected = usize::from(p.x_labels) * p.x_ticks.len()
                    + usize::from(p.y_labels) * p.y_ticks.len();
                assert_eq!(drawn, expected, "{name} at {w}: panel {i}");
            }
        }
    }
}

/// Every drawn text stays inside the chart and clear of every other, and each panel's
/// title sits above its plot.
fn assert_clear(name: &str, g: &ChartGeometry, w: f64) {
    let texts = drawn_text(g);
    for (i, (a, ta)) in texts.iter().enumerate() {
        let ba = text_box(ta);
        assert!(
            ba.0 >= -0.01 && ba.2 <= w + 0.01,
            "{name} at {w}: {a} leaves the chart: {ba:?}"
        );
        for (b, tb) in &texts[i + 1..] {
            assert!(
                !overlap(ba, text_box(tb)),
                "{name} at {w}: {a} overlaps {b}"
            );
        }
    }
    for p in &g.panels {
        assert!(
            text_box(&p.title).3 <= p.plot.y,
            "{name} at {w}: {}",
            p.value
        );
    }
}

#[test]
fn titles_ticks_labels_and_the_legend_never_overlap() {
    for (name, src) in FIXTURES {
        for w in [240.0, 320.0, 720.0] {
            assert_clear(name, &stages(src, w).1, w);
        }
    }
}

#[test]
fn every_line_of_a_wrapped_panel_title_starts_at_the_plot() {
    let regions = [
        String::from("North America and the Caribbean excluding Mexico"),
        String::from("Europe"),
    ];
    let src = bars(&regions, r#"{"field": "region", "columns": 2}"#);
    let (_, g) = stages(&src, 320.0);
    assert!(g.panels[0].title.label.lines.len() > 1, "the title wraps");
    let markup = svg(&src, 320.0);
    for (p, group) in g.panels.iter().zip(panel_groups(&markup)) {
        let title = &group[group.find("merlion-chart-panel-title").unwrap()..];
        let title = &title[..title.find("</text>").unwrap()];
        let xs: Vec<f64> = title
            .match_indices("<tspan")
            .map(|(i, _)| attr(&title[i..], "x").unwrap().parse().unwrap())
            .collect();
        assert_eq!(xs.len(), p.title.label.lines.len(), "{}", p.value);
        for x in xs {
            assert!(
                (x - p.plot.x).abs() < 0.01,
                "{}: {x} vs {}",
                p.value,
                p.plot.x
            );
        }
    }
}

/// Each panel's column: from halfway into the gap after the previous column's plot to
/// halfway into the gap before the next column's, or the chart's edges.
fn column_of(g: &ChartGeometry, i: usize, columns: usize, w: f64) -> (f64, f64) {
    let col = i % columns;
    let lo = if col == 0 {
        0.0
    } else {
        let q = &g.panels[i - 1].plot;
        q.x + q.w + COLUMN_GAP / 2.0
    };
    let hi = match g.panels.get(i + 1) {
        Some(q) if col + 1 < columns => q.plot.x - COLUMN_GAP / 2.0,
        _ => w,
    };
    (lo, hi)
}

#[test]
fn bubbles_share_one_size_scale_and_keep_inside_their_panels() {
    let src = include_str!("fixtures/chart/bubble-software.json").replacen(
        r#""marks": ["#,
        r#""facet": {"field": "segment"}, "marks": ["#,
        1,
    );
    for w in [240.0, 320.0, 720.0, 960.0] {
        let (_, g) = stages(&src, w);
        let (_, columns) = grid(&g);
        let top = bubble_top(w, columns);
        let sizes = g.sizes.as_ref().expect("one size legend above the grid");
        // The legend's largest circle is the scale's top, the largest bubble drawn.
        assert!((sizes.keys[0].r - top).abs() < 1e-9, "{w}");
        let mut by_size: Vec<(f64, f64)> = Vec::new();
        let mut labelled = 0;
        for (i, p) in g.panels.iter().enumerate() {
            let (lo, hi) = column_of(&g, i, columns, w);
            for it in p.marks.iter().flat_map(|m| &m.items) {
                let Shape::Bubble { cx, cy, r } = it.shape else {
                    continue;
                };
                // Every circle lies inside its plot: the axes pad by the largest radius.
                let q = &p.plot;
                assert!(
                    cx - r >= q.x - 0.01
                        && cx + r <= q.x + q.w + 0.01
                        && cy - r >= q.y - 0.01
                        && cy + r <= q.y + q.h + 0.01,
                    "{w}: {} circle at {cx} {cy} r {r} leaves {q:?}",
                    p.value
                );
                let size = it
                    .data
                    .iter()
                    .find(|(k, _)| *k == "data-merlion-size")
                    .map(|(_, v)| v.parse::<f64>().unwrap())
                    .unwrap();
                by_size.push((size, r));
                if let Some(l) = &it.label {
                    labelled += 1;
                    let b = text_box(l);
                    assert!(
                        b.0 >= lo - 0.01 && b.2 <= hi + 0.01,
                        "{w}: {} label {:?} leaves its column {lo}..{hi}",
                        p.value,
                        b
                    );
                }
            }
        }
        assert_eq!(by_size.len(), 14, "{w}");
        assert!(labelled > 0, "{w}: some bubble keeps its label");
        // One scale: a larger size never draws a smaller circle, whichever its panel.
        by_size.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert!(
            by_size.windows(2).all(|p| p[0].1 <= p[1].1),
            "{w}: {by_size:?}"
        );
        assert_clear("bubbles", &g, w);
    }
}

#[test]
fn rule_notes_stay_inside_their_panels_column() {
    let rows: Vec<String> = names(6)
        .iter()
        .flat_map(|r| {
            [("20", "12.5"), ("80", "31.25")]
                .map(|(x, y)| format!(r#"{{"region": "{r}", "x": "{x}", "y": "{y}"}}"#))
        })
        .collect();
    // A note about 150 px wide on a rule at the middle of the x domain, and a note wider
    // than a plot on a rule across y, low in the plot.
    let src = format!(
        r#"{{
  "chart": 1,
  "title": "t",
  "x": {{"type": "linear", "domain": [0, 100]}},
  "y": {{"type": "linear"}},
  "facet": {{"field": "region", "columns": 3}},
  "data": [{}],
  "marks": [
    {{"type": "dot", "x": "x", "y": "y"}},
    {{"type": "rule", "x": {{"value": "50"}}, "text": "Second-half target for all"}},
    {{"type": "rule", "y": {{"value": "5"}}, "text": "Break-even volume for every region and every quarter of the year"}}
  ]
}}"#,
        rows.join(", ")
    );
    for w in [240.0, 320.0, 720.0, 960.0] {
        let (_, g) = stages(&src, w);
        let (_, columns) = grid(&g);
        if w == 720.0 {
            assert_eq!(columns, 3);
        }
        for (i, p) in g.panels.iter().enumerate() {
            // The column reaches at most halfway into the gap beside each neighbour's plot.
            let col = i % columns;
            let lo = if col == 0 {
                0.0
            } else {
                let q = &g.panels[i - 1].plot;
                q.x + q.w + COLUMN_GAP / 2.0
            };
            let hi = match g.panels.get(i + 1) {
                Some(q) if col + 1 < columns => q.plot.x - COLUMN_GAP / 2.0,
                _ => w,
            };
            let notes: Vec<&TextGeom> = p.marks.iter().flat_map(|m| &m.notes).collect();
            assert_eq!(notes.len(), 2, "{w}: {}", p.value);
            for n in notes {
                let b = text_box(n);
                assert!(
                    b.0 >= lo - 0.01 && b.2 <= hi + 0.01,
                    "{w}: {} note {:?} leaves its column {lo}..{hi}",
                    p.value,
                    b
                );
            }
        }
        assert_clear("rule notes", &g, w);
    }
}

#[test]
fn a_panel_draws_its_own_rows_and_every_constant() {
    let (r, g) = stages(USERS, 720.0);
    let panels = r.panels.as_ref().unwrap();
    let mut offsets = Vec::new();
    for (pi, p) in g.panels.iter().enumerate() {
        let line = p.marks.iter().find(|m| m.kind == MarkType::Line).unwrap();
        assert_eq!(line.items.len(), 1, "{}", p.value);
        let Shape::Path { points, .. } = &line.items[0].shape else {
            panic!("a line");
        };
        assert_eq!(points.len(), 24, "{}", p.value);
        for pt in points {
            assert_eq!(panels.of(pt.row), Some(pi), "{}", p.value);
        }
        // The redesign rule is a constant: one in every panel, at the same x.
        let rule = p.marks.iter().find(|m| m.kind == MarkType::Rule).unwrap();
        assert_eq!(rule.items.len(), 1, "{}", p.value);
        let Shape::Segment { x1, .. } = rule.items[0].shape else {
            panic!("a rule");
        };
        offsets.push(((x1 - p.plot.x) * 100.0).round() as i64);
        assert_eq!(rule.notes.len(), 1, "{}", p.value);
    }
    assert!(offsets.windows(2).all(|w| w[0] == w[1]), "{offsets:?}");
}

#[test]
fn stacks_and_their_totals_belong_to_a_panel() {
    let (r, g) = stages(CHANNELS, 720.0);
    let totals = |p: &PanelGeom| -> Vec<String> {
        p.marks[0]
            .totals
            .iter()
            .map(|t| {
                t.label
                    .lines
                    .iter()
                    .flat_map(|l| l.runs.iter().map(|r| r.text.as_str()))
                    .collect()
            })
            .collect()
    };
    assert_eq!(
        totals(&g.panels[0]),
        ["92.1", "64.9", "73.2", "32.9", "36.6"]
    );
    assert_eq!(
        totals(&g.panels[1]),
        ["111.3", "80.6", "81.8", "35.5", "38.5"]
    );
    // Each total carries its panel; a panel's segments stack from zero on their own.
    let mark = &r.marks[0];
    assert_eq!(mark.totals.len(), 10);
    assert!(mark.totals[..5].iter().all(|t| t.panel == Some(0)));
    assert!(mark.totals[5..].iter().all(|t| t.panel == Some(1)));
    for p in &g.panels {
        let starts: Vec<f64> = p.marks[0]
            .items
            .iter()
            .filter_map(|it| match it.shape {
                Shape::Bar { rect, .. } if it.series == Some(0) => Some(rect.x),
                _ => None,
            })
            .collect();
        assert_eq!(starts.len(), 5, "{}", p.value);
        for x in starts {
            assert!((x - p.plot.x).abs() < 0.01, "{}: {x}", p.value);
        }
    }
}

#[test]
fn a_stacked_area_needs_every_series_at_every_x_of_its_panel() {
    let src = r#"{
  "chart": 1,
  "title": "Generation",
  "x": {"type": "band"},
  "y": {"type": "linear"},
  "facet": {"field": "region"},
  "data": [
    {"region": "North", "m": "Jan", "s": "Wind", "v": "3"},
    {"region": "North", "m": "Jan", "s": "Solar", "v": "2"},
    {"region": "North", "m": "Feb", "s": "Wind", "v": "4"},
    {"region": "North", "m": "Feb", "s": "Solar", "v": "2"},
    {"region": "South", "m": "Jan", "s": "Wind", "v": "1"},
    {"region": "South", "m": "Jan", "s": "Solar", "v": "5"},
    {"region": "South", "m": "Feb", "s": "Wind", "v": "1"}
  ],
  "marks": [{"type": "area", "x": "m", "y": "v", "series": "s", "stack": true}]
}"#;
    let errors: Vec<_> = check_chart(src, false)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].code, "E022");
    assert_eq!(
        errors[0].message,
        "`/marks/0`: a stacked area needs a value for every series at every x; series \"Solar\" has none at \"Feb\" in panel \"South\" (write 0 for none)"
    );
}

#[test]
fn a_series_repeats_its_category_only_across_panels() {
    // The same series at the same category in two panels is two stacks; twice in one
    // panel is a duplicate.
    let src = r#"{
  "chart": 1,
  "title": "Sales",
  "x": {"type": "band"},
  "y": {"type": "linear"},
  "facet": {"field": "region"},
  "data": [
    {"region": "North", "q": "Q1", "s": "Retail", "v": "3"},
    {"region": "South", "q": "Q1", "s": "Retail", "v": "2"},
    {"region": "South", "q": "Q1", "s": "Retail", "v": "4"}
  ],
  "marks": [{"type": "bar", "x": "q", "y": "v", "series": "s", "stack": true}]
}"#;
    let errors: Vec<_> = check_chart(src, false)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(
        errors[0].message,
        "`/data/2`: series \"Retail\" already has a value at \"Q1\" in panel \"South\" in the stacked mark `/marks/0`"
    );
}

#[test]
fn a_row_without_a_facet_value_draws_in_no_panel() {
    let src = REVENUE.replace(
        r#"{ "region": "Japan", "quarter": "Q1", "revenue": "92.3" }"#,
        r#"{ "region": null, "quarter": "Q1", "revenue": "92.3" }"#,
    );
    let out = render_chart(&src, &opts(720.0));
    assert_eq!(out.error, None);
    let info: Vec<_> = out
        .diagnostics
        .iter()
        .filter(|d| d.code == "I041")
        .collect();
    assert_eq!(info.len(), 1, "{:?}", out.diagnostics);
    assert!(info[0].message.starts_with("`/marks/0`: 1 of 24 rows"));
    let (_, g) = stages(&src, 720.0);
    assert_eq!(g.panels[3].marks[0].items.len(), 3);
    // The outline lists it last, under `-`.
    let outline = out.outline.unwrap();
    assert!(
        outline.ends_with("\nregion: -\nquarter | revenue\nQ1 | 92.3"),
        "{outline}"
    );
}

#[test]
fn the_svg_names_the_facet_field_and_each_panel() {
    let out = svg(REVENUE, 720.0);
    let root = &out[..out.find('>').unwrap()];
    assert_eq!(attr(root, "data-merlion-facet"), Some("region"));
    assert_eq!(attr(root, "data-merlion-axes"), Some("band linear"));
    assert_eq!(attr(root, "data-merlion-plot"), None);
    let (_, g) = stages(REVENUE, 720.0);
    let groups = panel_groups(&out);
    assert_eq!(groups.len(), 6);
    for (group, p) in groups.iter().zip(&g.panels) {
        let open = &group[..group.find('>').unwrap()];
        let want = p.value.replace('&', "&amp;");
        assert_eq!(attr(open, "data-merlion-panel"), Some(want.as_str()));
        let plot: Vec<f64> = attr(open, "data-merlion-plot")
            .unwrap()
            .split(' ')
            .map(|v| v.parse().unwrap())
            .collect();
        let Rect { x, y, w, h } = p.plot;
        for (a, b) in plot.iter().zip([x, y, w, h]) {
            assert!((a - b).abs() < 0.01, "{plot:?} vs {:?}", p.plot);
        }
        assert!(group.contains("class=\"merlion-chart-panel-title merlion-chart-small\""));
        // A grid line spans its own panel's plot.
        for line in group.split("<line class=\"merlion-chart-grid\"").skip(1) {
            let n = |k: &str| attr(line, k).unwrap().parse::<f64>().unwrap();
            assert!((n("x1") - x).abs() < 0.011 && (n("x2") - x - w).abs() < 0.011);
        }
        // Each item sits inside its panel group.
        assert_eq!(group.matches("<g class=\"merlion-chart-item ").count(), 4);
    }
    // One legend and one CSS rule for panel titles; a chart without panels has neither.
    assert!(out.contains(".merlion-chart-panel-title{"));
    let plain = svg(include_str!("fixtures/chart/grouped-bars.json"), 720.0);
    assert!(!plain.contains("merlion-chart-panel"));
}

#[test]
fn the_summary_counts_the_panels() {
    let src = REVENUE.replace(
        r#""description": "Quarterly revenue in 2026 for six regions, one small bar chart per region on a shared revenue axis from zero.","#,
        "",
    );
    let out = svg(&src, 720.0);
    let desc = &out[out.find("<desc").unwrap()..out.find("</desc>").unwrap()];
    assert!(desc.ends_with(", in 6 panels by region."), "{desc}");
}

#[test]
fn the_outline_has_one_section_per_panel() {
    let outline = render_chart(CHANNELS, &opts(720.0)).outline.unwrap();
    let mut lines = outline.lines();
    assert_eq!(
        lines.next(),
        Some("Chart. Partner sales overtook direct sales in three of five product lines in 2026. 30 rows. Series: Direct, Partner, Online. Panels by year: 2025, 2026.")
    );
    assert_eq!(lines.next(), Some("year: 2025"));
    assert_eq!(lines.next(), Some("product | revenue | channel"));
    assert_eq!(lines.next(), Some("Payments | 48.2 | Direct"));
    let sections: Vec<&str> = outline
        .lines()
        .filter(|l| l.starts_with("year: "))
        .collect();
    assert_eq!(sections, ["year: 2025", "year: 2026"]);
    // Each section ends with its own stacks' totals.
    let second = &outline[outline.find("year: 2026").unwrap()..];
    assert!(second.contains("\nproduct | total\nPayments | 111.3\nLending | 80.6\n"));
    let first = &outline[..outline.find("year: 2026").unwrap()];
    assert!(first.contains("\nproduct | total\nPayments | 92.1\n"));
    assert!(!first.contains("111.3"));
}

#[test]
fn every_invalid_fixture_names_its_json_path() {
    for (src, code, path) in [
        (
            include_str!("fixtures/chart/invalid/facet-arc.json"),
            "E021",
            "`/facet`: does not apply to an arc chart",
        ),
        (
            include_str!("fixtures/chart/invalid/facet-cell.json"),
            "E021",
            "`/facet`: does not apply to a cell chart",
        ),
        (
            include_str!("fixtures/chart/invalid/facet-waterfall.json"),
            "E021",
            "`/marks/0`: a waterfall's running sum runs through every row",
        ),
        (
            include_str!("fixtures/chart/invalid/facet-boxplot.json"),
            "E021",
            "`/marks/0`: a box summarises every row of its category",
        ),
        (
            include_str!("fixtures/chart/invalid/facet-histogram.json"),
            "E021",
            "`/marks/0`: a histogram's bins and their width come from every row",
        ),
        (
            include_str!("fixtures/chart/invalid/facet-height.json"),
            "E021",
            "`/height`: does not apply to a faceted chart",
        ),
        (
            include_str!("fixtures/chart/invalid/facet-columns.json"),
            "E021",
            "`/facet/columns`: must be a whole number from 1 to 8",
        ),
        (
            include_str!("fixtures/chart/invalid/facet-without-field.json"),
            "E021",
            "`/facet`: missing member `field`",
        ),
        (
            include_str!("fixtures/chart/invalid/facet-unknown-member.json"),
            "E021",
            "`/facet/rows`: unknown member",
        ),
        (
            include_str!("fixtures/chart/invalid/facet-field-missing.json"),
            "E021",
            "`/facet/field`: no row has the field `area`",
        ),
        (
            include_str!("fixtures/chart/invalid/facet-field-null.json"),
            "E021",
            "`/facet/field`: `region` is null in every row, so no row has a panel",
        ),
        (
            include_str!("fixtures/chart/invalid/facet-domain-twice.json"),
            "E021",
            "`/facet/domain/2`: \"North\" is listed twice",
        ),
        (
            include_str!("fixtures/chart/invalid/facet-outside-domain.json"),
            "E022",
            "`/data/4/region`: \"East\" is not in `/facet/domain`",
        ),
        (
            include_str!("fixtures/chart/invalid/facet-too-many.json"),
            "E022",
            "`/data/24/region`: \"Slovenia\" would be panel 25, but a faceted chart draws at most 24 panels",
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

#[test]
fn check_reports_every_facet_error_at_once() {
    // Spec errors: an out-of-range column count, a height and a waterfall together.
    let src = r#"{
  "chart": 1,
  "title": "t",
  "x": {"type": "band"},
  "y": {"type": "linear"},
  "height": 300,
  "facet": {"field": "region", "columns": 0},
  "data": [{"region": "North", "step": "Q3", "change": "4"}],
  "marks": [{"type": "waterfall", "x": "step", "y": "change"}]
}"#;
    let codes: Vec<String> = check_chart(src, false)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.message[..d.message.find(':').unwrap()].to_string())
        .collect();
    for path in ["`/facet/columns`", "`/height`", "`/marks/0`"] {
        assert!(codes.iter().any(|c| c == path), "{path}: {codes:?}");
    }
    // Value errors: a value listed twice and two values outside the domain, each once.
    let src = r#"{
  "chart": 1,
  "title": "t",
  "x": {"type": "band"},
  "y": {"type": "linear"},
  "facet": {"field": "region", "domain": ["North", "North"]},
  "data": [
    {"region": "North", "q": "Q1", "v": "1"},
    {"region": "South", "q": "Q1", "v": "2"},
    {"region": "South", "q": "Q2", "v": "3"},
    {"region": "East", "q": "Q1", "v": "4"}
  ],
  "marks": [{"type": "bar", "x": "q", "y": "v"}]
}"#;
    let messages: Vec<String> = check_chart(src, false)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.message)
        .collect();
    assert_eq!(
        messages,
        [
            "`/facet/domain/1`: \"North\" is listed twice",
            "`/data/1/region`: \"South\" is not in `/facet/domain`",
            "`/data/3/region`: \"East\" is not in `/facet/domain`",
        ]
    );

    // A facet error reports beside a mark error that stops resolving early.
    let src = r#"{
  "chart": 1,
  "title": "t",
  "x": {"type": "band"},
  "y": {"type": "linear", "zero": false},
  "facet": {"field": "region", "domain": ["North"]},
  "data": [
    {"region": "North", "q": "Q1", "v": "1"},
    {"region": "South", "q": "Q1", "v": "2"}
  ],
  "marks": [{"type": "bar", "x": "q", "y": "v"}]
}"#;
    let messages: Vec<String> = check_chart(src, false)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.message)
        .collect();
    assert!(
        messages
            .iter()
            .any(|m| m.starts_with("`/marks/0`: a bar mark draws from zero")),
        "{messages:?}"
    );
    assert!(
        messages.contains(&String::from(
            "`/data/1/region`: \"South\" is not in `/facet/domain`"
        )),
        "{messages:?}"
    );
    // The same with x and y both band.
    let src = src.replace(
        r#""y": {"type": "linear", "zero": false}"#,
        r#""y": {"type": "band"}"#,
    );
    let messages: Vec<String> = check_chart(&src, false)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.message)
        .collect();
    assert!(
        messages.iter().any(|m| m.starts_with("`/y`")),
        "{messages:?}"
    );
    assert!(
        messages.iter().any(|m| m.starts_with("`/data/1/region`")),
        "{messages:?}"
    );
}

#[test]
fn a_chart_draws_at_most_the_panel_cap() {
    assert_eq!(MAX_PANELS, 24);
    let out = render_chart(&bars(&names(24), r#"{"field": "region"}"#), &opts(960.0));
    assert_eq!(out.error, None, "{:?}", out.diagnostics);
    assert_eq!(panel_groups(&out.svg.unwrap()).len(), 24);
    let errors: Vec<_> = check_chart(&bars(&names(30), r#"{"field": "region"}"#), false)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    // Reported once, at the first row of the 25th value.
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0]
        .message
        .starts_with("`/data/48/region`: \"Region 24\" would be panel 25"));
    // A domain of 25 values fails as the spec is read.
    let domain: Vec<String> = names(25).iter().map(|n| format!("\"{n}\"")).collect();
    let src = bars(
        &names(2),
        &format!(
            r#"{{"field": "region", "domain": [{}]}}"#,
            domain.join(", ")
        ),
    );
    let errors: Vec<_> = check_chart(&src, false)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors[0].message.starts_with("`/facet/domain`"),
        "{}",
        errors[0].message
    );
}

#[test]
fn fuel_counts_every_panel_and_every_copy_of_a_constant() {
    // Two panels of two bars: the mark, four row items, two panels, and two band
    // categories in each panel.
    let two = bars(&names(2), r#"{"field": "region"}"#);
    let out = render_chart(&two, &opts(720.0));
    assert_eq!(out.fuel_used, 1 + 4 + 2 + 2 * 2);
    // A constant rule costs its mark and one item per panel.
    let ruled = two.replace(
        r#"[{"type": "bar", "x": "quarter", "y": "sales"}]"#,
        r#"[{"type": "bar", "x": "quarter", "y": "sales"}, {"type": "rule", "y": {"value": "10"}}]"#,
    );
    let out = render_chart(&ruled, &opts(720.0));
    assert_eq!(out.fuel_used, 1 + 4 + 1 + 2 + 2 + 2 * 2);
    let starved = render_chart(
        &ruled,
        &RenderOptions {
            fuel: 10,
            ..opts(720.0)
        },
    );
    assert!(matches!(
        starved.error,
        Some(RenderError::TooLarge { what: "fuel" })
    ));
}

/// A bar chart of `rows`, each `(region, quarter)`, faceted by region when `facet`.
fn rows_chart(rows: &[(String, String)], facet: bool) -> String {
    let rows: Vec<String> = rows
        .iter()
        .map(|(r, q)| format!(r#"{{"region": "{r}", "quarter": "{q}", "sales": "1"}}"#))
        .collect();
    format!(
        r#"{{"chart": 1, "title": "t", "x": {{"type": "band"}}, "y": {{"type": "linear"}},{} "data": [{}], "marks": [{{"type": "bar", "x": "quarter", "y": "sales"}}]}}"#,
        if facet {
            r#" "facet": {"field": "region"},"#
        } else {
            ""
        },
        rows.join(", ")
    )
}

fn resolves(src: &str) -> Result<(), RenderError> {
    let mut diagnostics = Diagnostics::new(false);
    let s = spec::read(src, 64, &mut diagnostics).expect("spec");
    let mut fuel = Fuel::new(1_000_000);
    resolve::resolve(src, &s, &mut diagnostics, &mut fuel).map(|_| ())
}

#[test]
fn drawn_text_counts_each_panel_title_and_each_copy_of_a_category() {
    // One row's category is 360 KB long. Drawn once, on one axis, it fits the limit; held
    // by each of 24 panels, it does not.
    let mut rows: Vec<(String, String)> = names(24)
        .into_iter()
        .map(|r| (r, "Q1".to_string()))
        .collect();
    rows[0].1 = "q".repeat(360_000);
    assert_eq!(resolves(&rows_chart(&rows, false)), Ok(()));
    assert_eq!(
        resolves(&rows_chart(&rows, true)),
        Err(RenderError::TooLarge { what: "chart text" })
    );
    // Panel values count twice each, in the title and in the group's attribute:
    // 24 × 2 × 170 KB fits the 8 MiB limit, and 24 × 2 × 180 KB does not.
    let panels = |len: usize| -> Vec<(String, String)> {
        (0..24)
            .map(|i| (format!("{}{i:02}", "r".repeat(len)), "Q1".to_string()))
            .collect()
    };
    assert_eq!(resolves(&rows_chart(&panels(170_000), true)), Ok(()));
    assert_eq!(
        resolves(&rows_chart(&panels(180_000), true)),
        Err(RenderError::TooLarge { what: "chart text" })
    );
}

#[test]
fn a_chart_without_facet_has_no_panels() {
    let (r, g) = stages(include_str!("fixtures/chart/grouped-bars.json"), 720.0);
    assert!(r.panels.is_none());
    assert!(g.panels.is_empty());
    assert!(!g.marks.is_empty());
}
