//! Histograms through the public core API (specs/chart.md#histograms).

use merlion_render::chart::histogram::{Bins, MAX_BINS};
use merlion_render::chart::layout::{ChartGeometry, MarkGeom, Shape};
use merlion_render::chart::resolve::Resolved;
use merlion_render::chart::{layout, resolve, spec};
use merlion_render::fuel::Fuel;
use merlion_render::geometry::gantt::Rect;
use merlion_render::{check_chart, render_chart, Diagnostics, RenderOptions, Severity};

const DEALS: &str = include_str!("fixtures/chart/histogram-deal-sizes.json");
const LATENCY: &str = include_str!("fixtures/chart/histogram-latency.json");
const RETURNS: &str = include_str!("fixtures/chart/histogram-returns.json");
const FIXTURES: [(&str, &str); 3] = [
    ("histogram-deal-sizes", DEALS),
    ("histogram-latency", LATENCY),
    ("histogram-returns", RETURNS),
];
const WIDTHS: [f64; 5] = [240.0, 320.0, 560.0, 720.0, 960.0];

fn opts(width: f64) -> RenderOptions {
    RenderOptions {
        strict: true,
        target_width: width,
        ..Default::default()
    }
}

/// The resolved values and geometry of a chart that renders, through the core's stages.
fn stages(src: &str, width: f64) -> (Resolved, ChartGeometry) {
    let mut diagnostics = Diagnostics::new(false);
    let s = spec::read(src, 64, &mut diagnostics).expect("spec");
    let mut fuel = Fuel::new(1_000_000);
    let r = resolve::resolve(src, &s, &mut diagnostics, &mut fuel)
        .expect("fuel")
        .unwrap_or_else(|| panic!("{:?}", diagnostics.items));
    let g = layout::layout(&s, &r, &opts(width), &mut diagnostics).expect("layout");
    assert!(!diagnostics.has_errors(), "{:?}", diagnostics.items);
    (r, g)
}

/// The bins of the chart's histogram.
fn bins(r: &Resolved) -> &Bins {
    r.marks
        .iter()
        .find_map(|m| m.bins.as_deref())
        .expect("a binned histogram")
}

/// Each bin's range and count.
fn counted(src: &str) -> Vec<(String, u32)> {
    let (r, _) = stages(src, 560.0);
    let b = bins(&r);
    (0..b.counts.len())
        .map(|k| (b.range(k), b.counts[k]))
        .collect()
}

fn pairs(want: &[(&str, u32)]) -> Vec<(String, u32)> {
    want.iter().map(|&(r, n)| (String::from(r), n)).collect()
}

/// The one histogram mark of a geometry.
fn histogram(g: &ChartGeometry) -> &MarkGeom {
    g.marks
        .iter()
        .find(|m| m.kind == spec::MarkType::Histogram)
        .expect("a histogram mark")
}

fn bar(shape: &Shape) -> Rect {
    match shape {
        Shape::Bar { rect, round, .. } => {
            assert!(!round, "a histogram bar is square");
            *rect
        }
        other => panic!("not a bar: {other:?}"),
    }
}

fn attr<'a>(markup: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {name}=\"");
    let i = markup.find(&key)? + key.len();
    Some(&markup[i..i + markup[i..].find('"')?])
}

const GROUP: &str = "<g class=\"merlion-chart-mark merlion-chart-histogram merlion-chart-bar\"";

/// Every histogram item's markup, from its opening tag to its closing `</g>`, in order.
fn items(svg: &str) -> Vec<&str> {
    let mark = svg.split(GROUP).nth(1).expect("a histogram mark group");
    let mark = &mark[..mark.find("</g>\n").unwrap()];
    mark.match_indices("<g class=\"merlion-chart-item ")
        .map(|(i, _)| &mark[i..i + mark[i..].find("</g>").unwrap()])
        .collect()
}

fn title(markup: &str) -> &str {
    let i = markup.find("<title>").unwrap() + "<title>".len();
    &markup[i..i + markup[i..].find("</title>").unwrap()]
}

/// A chart of one histogram over `values` of field `v`, with `bin` and `x` as JSON.
fn chart(x: &str, values: &[&str], bin: Option<&str>) -> String {
    let data: Vec<String> = values.iter().map(|v| format!(r#"{{"v":{v}}}"#)).collect();
    let bin = bin.map_or_else(String::new, |b| format!(r#","bin":{b}"#));
    format!(
        r#"{{"chart":1,"title":"t","x":{x},"y":{{"type":"linear"}},"data":[{}],"marks":[{{"type":"histogram","x":"v"{bin}}}]}}"#,
        data.join(",")
    )
}

const LINEAR: &str = r#"{"type":"linear"}"#;

/// Quotes each value as a JSON string.
fn quoted(values: &[&str]) -> Vec<String> {
    values.iter().map(|v| format!("\"{v}\"")).collect()
}

fn strings(values: &[String]) -> Vec<&str> {
    values.iter().map(String::as_str).collect()
}

#[test]
fn histogram_fixtures_render_strictly() {
    let out_dir = std::env::var_os("MERLION_CHART_OUT");
    for (name, src) in FIXTURES {
        let out = render_chart(src, &opts(720.0));
        assert_eq!(out.error, None, "{name}: {:?}", out.diagnostics);
        assert!(out.diagnostics.is_empty(), "{name}: {:?}", out.diagnostics);
        assert!(
            check_chart(src, true)
                .iter()
                .all(|d| d.severity != Severity::Error),
            "{name}"
        );
        let svg = out.svg.unwrap();
        assert!(svg.contains("<desc"), "{name}");
        assert!(!svg.contains("merlion-chart-legend"), "{name}: no legend");
        assert!(
            svg.contains(" data-merlion-axes=\"linear linear\""),
            "{name}"
        );
        if let Some(dir) = &out_dir {
            std::fs::write(std::path::Path::new(dir).join(format!("{name}.svg")), &svg).unwrap();
        }
    }
}

/// A value exactly on an edge counts in the bin that starts there, however many digits it
/// is written with; a value a unit of its last digit below the edge counts in the bin before.
/// Binary64 arithmetic would place 0.1 + 0.2 = 0.30000000000000004 and 0.3 alike.
#[test]
fn a_value_on_an_edge_counts_in_the_bin_that_starts_there() {
    let long_one = format!("1.{}", "0".repeat(400));
    let below_one = format!("0.{}", "9".repeat(400));
    let above_two = format!("2.{}1", "0".repeat(399));
    let values = quoted(&[&long_one, &below_one, &above_two, "3"]);
    assert_eq!(
        counted(&chart(LINEAR, &strings(&values), Some(r#"{"step":1}"#))),
        pairs(&[("[0, 1)", 1), ("[1, 2)", 1), ("[2, 3]", 2)])
    );

    let below = format!("0.2{}", "9".repeat(60));
    let above = format!("0.3{}1", "0".repeat(60));
    let values = quoted(&[
        "0.1",
        "0.2",
        &below,
        "0.3",
        "0.30000000000000004",
        &above,
        "0.4",
    ]);
    assert_eq!(
        counted(&chart(LINEAR, &strings(&values), Some(r#"{"step":"0.1"}"#))),
        pairs(&[("[0.1, 0.2)", 1), ("[0.2, 0.3)", 2), ("[0.3, 0.4]", 4)])
    );
    // A JSON number lexeme and a decimal string of one value fall in one bin.
    assert_eq!(
        counted(&chart(
            LINEAR,
            &["25", "\"25.000\"", "2.5e1", "24.999", "26"],
            Some(r#"{"step":25}"#)
        )),
        pairs(&[("[0, 25)", 1), ("[25, 50]", 4)])
    );
}

/// Bins are `[a, b)`, and the last is `[a, b]`: it holds the value on its upper edge.
#[test]
fn the_last_bin_holds_its_upper_edge() {
    assert_eq!(
        counted(&chart(LINEAR, &["0", "10"], Some(r#"{"step":5}"#))),
        pairs(&[("[0, 5)", 1), ("[5, 10]", 1)])
    );
    let domain = r#"{"type":"linear","domain":[0,100]}"#;
    assert_eq!(
        counted(&chart(
            domain,
            &["100", "75", "0", "24.99"],
            Some(r#"{"step":25}"#)
        )),
        pairs(&[
            ("[0, 25)", 2),
            ("[25, 50)", 0),
            ("[50, 75)", 0),
            ("[75, 100]", 2)
        ])
    );
    // The bins cover an authored domain whose ends fall between edges.
    assert_eq!(
        counted(&chart(
            r#"{"type":"linear","domain":["-3","62.5"]}"#,
            &["0", "12"],
            Some(r#"{"step":25}"#)
        )),
        pairs(&[
            ("[-25, 0)", 0),
            ("[0, 25)", 2),
            ("[25, 50)", 0),
            ("[50, 75]", 0)
        ])
    );
}

/// The first edge is the greatest at or below the lowest value, also below zero.
#[test]
fn negative_values_take_the_edge_below_them() {
    assert_eq!(
        counted(&chart(
            LINEAR,
            &["\"-0.01\"", "-50", "-25", "0"],
            Some(r#"{"step":25}"#)
        )),
        pairs(&[("[-50, -25)", 1), ("[-25, 0]", 3)])
    );
    assert_eq!(
        counted(&chart(
            LINEAR,
            &["\"-0.75\"", "\"-0.25\""],
            Some(r#"{"step":"0.5"}"#)
        )),
        pairs(&[("[-1.0, -0.5)", 1), ("[-0.5, 0.0]", 1)])
    );
}

/// Edges lie at `anchor + k × step` for every integer `k`, and print with as many decimals
/// as the step and the anchor have.
#[test]
fn the_anchor_shifts_every_edge() {
    let values = ["3", "14.99", "15", "27"];
    let want = pairs(&[
        ("[-5, 5)", 1),
        ("[5, 15)", 1),
        ("[15, 25)", 1),
        ("[25, 35]", 1),
    ]);
    for anchor in ["5", "1005", "-95", "\"25\""] {
        let bin = format!(r#"{{"step":10,"anchor":{anchor}}}"#);
        assert_eq!(
            counted(&chart(LINEAR, &values, Some(&bin))),
            want,
            "{anchor}"
        );
    }
    assert_eq!(
        counted(&chart(
            LINEAR,
            &["1", "2"],
            Some(r#"{"step":1,"anchor":"0.25"}"#)
        )),
        pairs(&[("[0.25, 1.25)", 1), ("[1.25, 2.25]", 1)])
    );
    // Edges print with the digits the step's and anchor's values have, not the zeros
    // written after them: a zero anchor written as `0e-99999` adds none.
    for bin in [
        r#"{"step":10,"anchor":0e-99999}"#,
        r#"{"step":"10.000000","anchor":"-0.000"}"#,
    ] {
        assert_eq!(
            counted(&chart(LINEAR, &["3", "14"], Some(bin))),
            pairs(&[("[0, 10)", 1), ("[10, 20]", 1)]),
            "{bin}"
        );
        assert_eq!(
            render_chart(&chart(LINEAR, &["3", "14"], Some(bin)), &opts(240.0)).error,
            None
        );
    }
    // The edges of a lattice with a long anchor stay exact.
    let anchor = format!("\"0.{}1\"", "0".repeat(40));
    let bin = format!(r#"{{"step":"0.5","anchor":{anchor}}}"#);
    let got = counted(&chart(LINEAR, &["0", "0.5"], Some(&bin)));
    let (below, at, above) = (
        format!("-0.4{}", "9".repeat(40)),
        format!("0.{}1", "0".repeat(40)),
        format!("0.5{}1", "0".repeat(39)),
    );
    assert_eq!(
        got,
        vec![
            (format!("[{below}, {at})"), 1),
            (format!("[{at}, {above}]"), 1),
        ]
    );
}

/// Without `step`, the width is the nice step (1, 2 or 5 × 10^k) for ⌈log2 n⌉ + 1 bins
/// over the values; equal values take one unit of their last written digit.
#[test]
fn the_default_step_is_a_nice_step_for_sturges_count() {
    let (r, _) = stages(DEALS, 560.0);
    let b = bins(&r);
    assert_eq!((&*b.step, b.counts.len(), b.values), ("20", 9, 200));
    assert_eq!(&*b.edges[0], "0");
    assert_eq!(&*b.edges[9], "180");
    assert_eq!(
        counted(&chart(LINEAR, &["1", "\"2.5\"", "7"], None)),
        pairs(&[("[0, 2)", 1), ("[2, 4)", 1), ("[4, 6)", 0), ("[6, 8]", 1)])
    );
    assert_eq!(
        counted(&chart(LINEAR, &["\"2.50\"", "\"2.50\""], None)),
        pairs(&[("[2.50, 2.51]", 2)])
    );
    assert_eq!(
        counted(&chart(LINEAR, &["7"], None)),
        pairs(&[("[7, 8]", 1)])
    );
    assert_eq!(
        counted(&chart(LINEAR, &["\"0.0004\"", "\"0.0021\""], None)),
        pairs(&[
            ("[0.000, 0.001)", 1),
            ("[0.001, 0.002)", 0),
            ("[0.002, 0.003]", 1)
        ])
    );
}

/// Without `step`, edges stay distinct binary64 values and inside the finite range: the
/// step is at least four units in the last place of the extent, and a step whose end edge
/// passes the range gives way to the next finer nice step.
#[test]
fn the_default_step_keeps_every_edge_apart_and_inside_binary64() {
    // Two values that round to one binary64 value, 1e17.
    assert_eq!(
        counted(&chart(
            LINEAR,
            &["\"100000000000000001\"", "\"100000000000000003\""],
            None
        )),
        pairs(&[("[100000000000000000, 100000000000000100]", 2)])
    );
    // Equal values whose last written digit is finer than the binary64 spacing.
    assert_eq!(
        counted(&chart(LINEAR, &["100000000000000000"; 3], None)),
        pairs(&[("[100000000000000000, 100000000000000100]", 3)])
    );
    // Sturges' step, 2e307, puts the last edge at 1.8e308; 1e306 keeps it at 1.79e308.
    let (r, _) = stages(&chart(LINEAR, &["1.5e308", "1.79e308"], None), 560.0);
    let b = bins(&r);
    assert_eq!(&*b.step, format!("1{}", "0".repeat(306)));
    assert_eq!(b.counts.len(), 29);
    assert_eq!(&*b.edges[0], format!("15{}", "0".repeat(307)));
    assert_eq!(&*b.edges[29], format!("179{}", "0".repeat(306)));
    assert!(b.at.iter().all(|v| v.is_finite()));
    // A step only an author sets fails with a path to the mark instead.
    let src = include_str!("fixtures/chart/invalid/histogram-default-range.json");
    let errors: Vec<_> = check_chart(src, false)
        .into_iter()
        .map(|d| d.message)
        .collect();
    assert_eq!(
        errors,
        ["`/marks/0`: no bin width keeps the edges around -1.7e308 to 1.79e308 inside the binary64 range in at most 200 bins; set `bin.step` and `bin.anchor`"]
    );
}

/// Without `step`, no bin is narrower than one unit of the last written digit of the most
/// precise value, so whole numbers take whole bins.
#[test]
fn whole_numbers_take_whole_bins() {
    assert_eq!(
        counted(&chart(LINEAR, &["1", "2", "3"], None)),
        pairs(&[("[1, 2)", 1), ("[2, 3]", 2)])
    );
    let values: Vec<String> = (0..40).map(|i| (i % 4).to_string()).collect();
    assert_eq!(
        counted(&chart(LINEAR, &strings(&values), None)),
        pairs(&[("[0, 1)", 10), ("[1, 2)", 10), ("[2, 3]", 20)])
    );
    // One value written to tenths keeps tenths available.
    assert_eq!(
        counted(&chart(LINEAR, &["1", "\"1.5\"", "2"], None)),
        pairs(&[("[1.0, 1.5)", 1), ("[1.5, 2.0]", 2)])
    );
}

/// The bins cover the values rules and spans draw on `x` as well.
#[test]
fn rules_and_spans_widen_the_bins() {
    let src = r#"{"chart":1,"title":"t","x":{"type":"linear"},"y":{"type":"linear"},
        "data":[{"v":10},{"v":40},{"v":95}],
        "marks":[{"type":"histogram","x":"v","bin":{"step":50}},{"type":"rule","x":{"value":"250"},"text":"Target"},
                 {"type":"span","x":{"value":-20},"x2":{"value":0}}]}"#;
    assert_eq!(
        counted(src),
        pairs(&[
            ("[-50, 0)", 0),
            ("[0, 50)", 2),
            ("[50, 100)", 1),
            ("[100, 150)", 0),
            ("[150, 200)", 0),
            ("[200, 250]", 0)
        ])
    );
}

/// A missing or `null` value is not counted, and the outline says how many values were read.
#[test]
fn the_outline_lists_each_bin_and_the_values_read() {
    let src = r#"{"chart":1,"title":"t","x":{"type":"linear"},"y":{"type":"linear"},"data":[{"v":"1"},{"v":null},{"w":"3"},{"v":"2.5"},{"v":"7"}],"marks":[{"type":"histogram","x":"v"}]}"#;
    let out = render_chart(src, &opts(480.0));
    assert_eq!(
        out.outline.unwrap(),
        "Chart. t. 5 rows. Histogram of v: 3 values in 4 bins of 2.\n\
         v | count\n\
         [0, 2) | 1\n\
         [2, 4) | 1\n\
         [4, 6) | 0\n\
         [6, 8] | 1"
    );
    let infos: Vec<_> = out
        .diagnostics
        .iter()
        .map(|d| (d.code, &*d.message))
        .collect();
    assert_eq!(
        infos,
        [(
            "I041",
            "`/marks/0`: 2 of 5 rows have no value for this mark and are not drawn"
        )]
    );
    // A rule's field keeps its row table; the histogram's field is in its bins alone.
    let outline = render_chart(LATENCY, &opts(720.0)).outline.unwrap();
    let lines: Vec<&str> = outline.lines().collect();
    assert_eq!(
        lines[..3],
        [
            "Chart. Checkout API: the median request takes 48 ms, but 1 in 100 takes longer than 303 ms. 400 rows. Histogram of ms: 400 values in 22 bins of 25.",
            "ms | count",
            "[0, 25) | 16",
        ]
    );
    assert_eq!(lines.last(), Some(&"[525, 550] | 2"));
    assert_eq!(lines.len(), 2 + 22);
}

/// Each bin is one item: its range, upper edge and count as printed, and a tooltip of both.
#[test]
fn bins_carry_their_range_and_count() {
    for (name, src) in FIXTURES {
        let (r, _) = stages(src, 720.0);
        let b = bins(&r);
        let svg = render_chart(src, &opts(720.0)).svg.unwrap();
        let its = items(&svg);
        assert_eq!(its.len(), b.counts.len(), "{name}");
        for (k, it) in its.iter().enumerate() {
            let range = b.range(k);
            let count = b.counts[k].to_string();
            assert_eq!(attr(it, "data-merlion-x"), Some(range.as_str()), "{name}");
            assert_eq!(
                attr(it, "data-merlion-x2"),
                Some(&*b.edges[k + 1]),
                "{name}"
            );
            assert_eq!(attr(it, "data-merlion-y"), Some(count.as_str()), "{name}");
            assert_eq!(title(it), format!("{range} | count {count}"), "{name}");
            assert_eq!(attr(it, "data-merlion-row"), None, "{name}");
            assert_eq!(attr(it, "data-merlion-series"), None, "{name}");
        }
        let total: u32 = b.counts.iter().sum();
        assert_eq!(total as usize, b.values, "{name}");
    }
    let svg = render_chart(RETURNS, &opts(720.0)).svg.unwrap();
    let first = items(&svg)[0];
    assert_eq!(attr(first, "data-merlion-x"), Some("[-4.0, -3.5)"));
    assert_eq!(title(first), "[-4.0, -3.5) | count 2");
    let last = *items(&svg).last().unwrap();
    assert_eq!(attr(last, "data-merlion-x"), Some("[4.0, 4.5]"));
}

/// The mark group carries `merlion-chart-bar`, so each bin is a crosshair entry keyed by its
/// range (specs/chart-interaction.md).
#[test]
fn bins_are_crosshair_entries() {
    for (name, src) in FIXTURES {
        let svg = render_chart(src, &opts(720.0)).svg.unwrap();
        let group = &svg[svg.find(GROUP).unwrap()..];
        let group = &group[..group.find("</g>\n").unwrap()];
        let mut depth = 0;
        let mut children = Vec::new();
        for (i, _) in group.match_indices('<') {
            let tag = &group[i..];
            if tag.starts_with("</g") {
                depth -= 1;
            } else if tag.starts_with("<g") {
                if depth == 1 {
                    children.push(attr(&tag[..tag.find('>').unwrap()], "class").unwrap());
                }
                depth += 1;
            }
        }
        assert!(
            children
                .iter()
                .all(|c| c.starts_with("merlion-chart-item merlion-chart-")),
            "{name}: {children:?}"
        );
        assert_eq!(children.len(), items(&svg).len(), "{name}");
    }
}

/// Each bar fills its bin less 0.5 px at each side, so neighbouring bars keep 1 px apart,
/// and rises from zero to its count; an empty bin is an item of zero height.
#[test]
fn bars_fill_their_bins_less_one_pixel() {
    for (name, src) in FIXTURES {
        for width in WIDTHS {
            let (r, g) = stages(src, width);
            let b = bins(&r);
            let (d0, d1) = (b.at[0], b.at[b.at.len() - 1]);
            let at = |v: f64| g.plot.x + (v - d0) / (d1 - d0) * g.plot.w;
            let zero = g.plot.y + g.plot.h;
            let rects: Vec<Rect> = histogram(&g)
                .items
                .iter()
                .map(|it| bar(&it.shape))
                .collect();
            assert_eq!(rects.len(), b.counts.len(), "{name} {width}");
            let unit = rects
                .iter()
                .zip(&b.counts)
                .find(|(_, &n)| n > 0)
                .map(|(r, &n)| r.h / f64::from(n))
                .unwrap();
            for (k, rect) in rects.iter().enumerate() {
                let (a, e) = (at(b.at[k]), at(b.at[k + 1]));
                let inset = (e - a).min(2.0) / 4.0;
                let inset = if e - a >= 2.0 { 0.5 } else { inset };
                assert!((rect.x - (a + inset)).abs() < 1e-6, "{name} {width} {k}");
                assert!(
                    (rect.x + rect.w - (e - inset)).abs() < 1e-6,
                    "{name} {width} {k}"
                );
                assert!((rect.y + rect.h - zero).abs() < 1e-6, "{name} {width} {k}");
                assert!(
                    (rect.h - unit * f64::from(b.counts[k])).abs() < 1e-6,
                    "{name} {width} {k}"
                );
                if let Some(next) = rects.get(k + 1) {
                    if e - a >= 2.0 && at(b.at[k + 2]) - e >= 2.0 {
                        assert!(
                            (next.x - (rect.x + rect.w) - 1.0).abs() < 1e-6,
                            "{name} {width} {k}"
                        );
                    }
                }
            }
        }
    }
    // Bins narrower than 2 px keep half their width.
    let values: Vec<String> = (0..=200).map(|i| i.to_string()).collect();
    let src = chart(LINEAR, &strings(&values), Some(r#"{"step":1}"#));
    let (_, g) = stages(&src, 240.0);
    let rects: Vec<Rect> = histogram(&g)
        .items
        .iter()
        .map(|it| bar(&it.shape))
        .collect();
    assert_eq!(rects.len(), 200);
    let pitch = rects[1].x - rects[0].x;
    assert!(pitch < 2.0, "{pitch}");
    for r in &rects {
        assert!((r.w - pitch / 2.0).abs() < 1e-6, "{r:?}");
    }
}

/// Labelled ticks sit on bin edges, at every `m`-th edge of the lattice for the smallest
/// `m` of 1, 2, 5, 10, … whose labels keep 8 px apart, inside the chart.
#[test]
fn tick_labels_sit_on_edges_and_never_overlap() {
    let money: Vec<String> = (0..120)
        .map(|i| format!("\"{}\"", 1_000_000 + i * 37_123))
        .collect();
    let fine: Vec<String> = (0..200).map(|i| format!("\"0.{:03}\"", i * 5)).collect();
    let wide = chart(
        r#"{"type":"linear","format":{"prefix":"$","group":true}}"#,
        &strings(&money),
        Some(r#"{"step":25000}"#),
    );
    let thin = chart(LINEAR, &strings(&fine), Some(r#"{"step":"0.005"}"#));
    let mut cases: Vec<(&str, &str)> = FIXTURES.to_vec();
    cases.push(("grouped money", &wide));
    cases.push(("fine steps", &thin));
    for (name, src) in cases {
        for width in WIDTHS {
            let (r, g) = stages(src, width);
            let b = bins(&r);
            let (d0, d1) = (b.at[0], b.at[b.at.len() - 1]);
            let at = |v: f64| g.plot.x + (v - d0) / (d1 - d0) * g.plot.w;
            assert!(!g.x_ticks.is_empty(), "{name} {width}");
            let mut ks = Vec::new();
            for t in &g.x_ticks {
                let k =
                    b.at.iter()
                        .position(|&v| (at(v) - t.pos).abs() < 1e-9)
                        .unwrap_or_else(|| panic!("{name} {width}: {} is not on an edge", t.value));
                ks.push(k);
                let half = t.text.label.width / 2.0;
                assert!(t.text.x - half >= -1e-9, "{name} {width}: {}", t.value);
                assert!(
                    t.text.x + half <= g.width + 1e-9,
                    "{name} {width}: {}",
                    t.value
                );
            }
            for w in g.x_ticks.windows(2) {
                let right = w[0].text.x + w[0].text.label.width / 2.0;
                let left = w[1].text.x - w[1].text.label.width / 2.0;
                assert!(
                    left - right >= 8.0 - 1e-9,
                    "{name} {width}: {} and {}",
                    w[0].value,
                    w[1].value
                );
            }
            // Labelled edges are equally spaced along the lattice.
            if let [a, b, ..] = ks[..] {
                let m = b - a;
                assert!(
                    ks.windows(2).all(|w| w[1] - w[0] == m),
                    "{name} {width}: {ks:?}"
                );
                assert!(
                    [1, 2, 5, 10, 20, 50, 100, 200].contains(&m),
                    "{name} {width}: {m}"
                );
            }
        }
    }
    // Every edge takes a label when they fit, printed through the axis format.
    let (_, g) = stages(DEALS, 960.0);
    let labels: Vec<&str> = g.x_ticks.iter().map(|t| t.value.as_str()).collect();
    assert_eq!(
        labels,
        ["$0k", "$20k", "$40k", "$60k", "$80k", "$100k", "$120k", "$140k", "$160k", "$180k"]
    );
    for width in WIDTHS {
        let (_, g) = stages(&wide, width);
        for t in &g.x_ticks {
            assert!(
                t.value.starts_with("$") && t.value.contains(','),
                "{}",
                t.value
            );
        }
    }
}

/// An edge label wider than 200 px wraps, as a linear axis's tick labels do, and the row
/// below the plot grows to hold it, so no label leaves the chart or meets the axis title.
#[test]
fn long_edge_labels_wrap_inside_the_chart() {
    let src = chart(
        r#"{"type":"linear","label":"Reading"}"#,
        &["\"10000000000\"", "\"10000000003\""],
        Some(r#"{"step":1,"anchor":1e-30}"#),
    );
    for width in WIDTHS {
        let (r, g) = stages(&src, width);
        assert_eq!(
            &*bins(&r).edges[0],
            format!("9999999999.{}1", "0".repeat(29))
        );
        assert!(!g.x_ticks.is_empty(), "{width}");
        let title = g.x_title.as_ref().unwrap();
        for t in &g.x_ticks {
            let l = &t.text.label;
            assert!(l.width <= 200.0 + 1e-9, "{width}: {}", l.width);
            assert!(t.text.x - l.width / 2.0 >= -1e-9, "{width}");
            assert!(t.text.x + l.width / 2.0 <= g.width + 1e-9, "{width}");
            assert!(
                t.text.y + l.height / 2.0 <= title.y - title.label.height / 2.0 + 1e-9,
                "{width}: the label meets the axis title"
            );
        }
        for w in g.x_ticks.windows(2) {
            let right = w[0].text.x + w[0].text.label.width / 2.0;
            assert!(
                w[1].text.x - w[1].text.label.width / 2.0 - right >= 8.0 - 1e-9,
                "{width}"
            );
        }
    }
    let (_, g) = stages(&src, 240.0);
    assert!(g.x_ticks[0].text.label.lines.len() > 1, "wrapped");
}

/// A count axis ticks at whole numbers, from zero.
#[test]
fn count_ticks_are_whole_numbers() {
    let src = chart(
        LINEAR,
        &["1", "2", "2", "3", "3", "3"],
        Some(r#"{"step":1}"#),
    );
    let mut cases: Vec<(&str, &str)> = FIXTURES.to_vec();
    cases.push(("small counts", &src));
    for (name, src) in cases {
        for width in WIDTHS {
            let (_, g) = stages(src, width);
            assert_eq!(
                g.y_ticks.first().map(|t| t.value.as_str()),
                Some("0"),
                "{name}"
            );
            for t in &g.y_ticks {
                assert!(
                    t.value.replace(',', "").parse::<u64>().is_ok(),
                    "{name} {width}: {}",
                    t.value
                );
            }
        }
    }
}

/// One unit per mark, one per value read and one per bin.
#[test]
fn fuel_charges_each_value_each_bin_and_the_mark() {
    let src = chart(LINEAR, &["1", "\"2.5\"", "7", "null"], None);
    let out = render_chart(&src, &opts(480.0));
    assert_eq!(out.fuel_used, 1 + 3 + 4);
    // Deal sizes: the histogram, its 200 values and 9 bins, and one rule.
    assert_eq!(render_chart(DEALS, &opts(720.0)).fuel_used, 1 + 200 + 9 + 2);
    for fuel in [4, 7] {
        let starved = render_chart(
            &src,
            &RenderOptions {
                fuel,
                ..opts(480.0)
            },
        );
        assert!(matches!(
            starved.error,
            Some(merlion_render::RenderError::TooLarge { what: "fuel" })
        ));
    }
}

/// An edge's printed length counts toward the drawn text limit before its text is built.
#[test]
fn edges_count_toward_the_text_limit() {
    let anchor = format!("\"1.{}1\"", "0".repeat(20_000));
    let values: Vec<String> = (0..200).map(|i| i.to_string()).collect();
    let bin = format!(r#"{{"step":1,"anchor":{anchor}}}"#);
    let src = chart(LINEAR, &strings(&values), Some(&bin));
    let out = render_chart(&src, &opts(480.0));
    assert!(matches!(
        out.error,
        Some(merlion_render::RenderError::TooLarge { what: "chart text" })
    ));
    assert!(check_chart(&src, true).iter().any(|d| d.code == "E004"));
}

/// A histogram draws at most 200 bins.
#[test]
fn a_histogram_draws_at_most_200_bins() {
    let mut values: Vec<String> = vec![String::from("0"), String::from("200")];
    assert_eq!(
        counted(&chart(LINEAR, &strings(&values), Some(r#"{"step":1}"#))).len(),
        MAX_BINS as usize
    );
    values[1] = String::from("\"200.5\"");
    let errors = check_chart(
        &chart(LINEAR, &strings(&values), Some(r#"{"step":1}"#)),
        false,
    );
    assert_eq!(
        errors
            .iter()
            .map(|d| (d.code, d.message.as_str()))
            .collect::<Vec<_>>(),
        [(
            "E022",
            "`/marks/0/bin/step`: 201 bins of 1 cover 0 to 200.5, more than 200; widen the step"
        )]
    );
}

/// Each invalid histogram fixture fails with its code and JSON path, and draws nothing.
#[test]
fn histogram_errors_name_their_json_path() {
    for (src, code, message) in [
        (
            include_str!("fixtures/chart/invalid/histogram-log.json"),
            "E021",
            "`/marks/0`: a histogram's bins are equal steps of value, which a log axis does not draw at equal widths",
        ),
        (
            include_str!("fixtures/chart/invalid/histogram-band.json"),
            "E021",
            "`/marks/0`: a histogram needs a linear x axis, which it bins, and a linear y axis, which counts rows",
        ),
        (
            include_str!("fixtures/chart/invalid/histogram-y.json"),
            "E021",
            "`/marks/0/y`: does not apply to a histogram mark",
        ),
        (
            include_str!("fixtures/chart/invalid/histogram-series.json"),
            "E021",
            "`/marks/0/series`: does not apply to a histogram mark",
        ),
        (
            include_str!("fixtures/chart/invalid/histogram-constant.json"),
            "E021",
            "`/marks/0/x`: a histogram bins one value per row, so it takes a field name, not a constant",
        ),
        (
            include_str!("fixtures/chart/invalid/histogram-missing-x.json"),
            "E021",
            "`/marks/0`: a histogram mark needs `x`",
        ),
        (
            include_str!("fixtures/chart/invalid/histogram-with-line.json"),
            "E021",
            "`/marks/1`: a histogram's y axis counts rows, so the chart holds rules and spans beside it, not a line mark",
        ),
        (
            include_str!("fixtures/chart/invalid/histogram-second.json"),
            "E021",
            "`/marks/1`: a chart holds one histogram",
        ),
        (
            include_str!("fixtures/chart/invalid/histogram-zero-false.json"),
            "E021",
            "`/marks/0`: a histogram's bars stand on zero, so its y axis cannot set `zero: false`",
        ),
        (
            include_str!("fixtures/chart/invalid/histogram-bin-member.json"),
            "E021",
            "`/marks/0/bin/width`: unknown member; expected one of step, anchor",
        ),
        (
            include_str!("fixtures/chart/invalid/bin-without-histogram.json"),
            "E021",
            "`/marks/0/bin`: does not apply to a bar mark",
        ),
        (
            include_str!("fixtures/chart/invalid/histogram-step-zero.json"),
            "E022",
            "`/marks/0/bin/step`: a bin's width must be greater than zero, found \"0\"",
        ),
        (
            include_str!("fixtures/chart/invalid/histogram-step-digits.json"),
            "E022",
            "`/marks/0/bin/step`: a step has at most 19 significant digits, found 20",
        ),
        (
            include_str!("fixtures/chart/invalid/histogram-step-text.json"),
            "E022",
            "`/marks/0/bin/step`: expected a finite binary64 number or decimal string without underflow such as \"-3.15\", found \"ten\"",
        ),
        (
            include_str!("fixtures/chart/invalid/histogram-anchor-text.json"),
            "E022",
            "`/marks/0/bin/anchor`: expected a finite binary64 number or decimal string without underflow such as \"-3.15\", found \"start\"",
        ),
        (
            include_str!("fixtures/chart/invalid/histogram-many-bins.json"),
            "E022",
            "`/marks/0/bin/step`: 759 bins of 0.1 cover 12.5 to 88.4, more than 200; widen the step",
        ),
        (
            include_str!("fixtures/chart/invalid/histogram-outside-domain.json"),
            "E022",
            "`/data/0/acv_k`: 12.5 lies outside `/x/domain`",
        ),
        (
            include_str!("fixtures/chart/invalid/histogram-count-above-domain.json"),
            "E022",
            "`/marks/0`: the bin [0, 50) counts 6 rows, above `/y/domain`",
        ),
        (
            include_str!("fixtures/chart/invalid/histogram-domain-zero.json"),
            "E022",
            "`/y/domain`: must include zero, where a histogram's bars start",
        ),
        (
            include_str!("fixtures/chart/invalid/histogram-value.json"),
            "E022",
            "`/data/3/acv_k`: expected a finite binary64 number or decimal string without underflow such as \"-3.15\", found \"n/a\"",
        ),
        (
            include_str!("fixtures/chart/invalid/histogram-edge-range.json"),
            "E022",
            "`/marks/0`: the last bin edge, at or above 1.79e308, lies past the binary64 range; choose a step and an anchor whose edges stay inside it",
        ),
        (
            include_str!("fixtures/chart/invalid/histogram-default-range.json"),
            "E022",
            "`/marks/0`: no bin width keeps the edges around -1.7e308 to 1.79e308 inside the binary64 range in at most 200 bins; set `bin.step` and `bin.anchor`",
        ),
        (
            include_str!("fixtures/chart/invalid/histogram-edges-collapse.json"),
            "E022",
            "`/marks/0/bin/step`: the edges 100000000000000001.0 and 100000000000000001.5 round to one binary64 value, so the bin between them has no width; widen the step",
        ),
    ] {
        let diags = check_chart(src, false);
        let first = diags
            .iter()
            .find(|d| d.severity == Severity::Error)
            .unwrap_or_else(|| panic!("no error for {message}"));
        assert_eq!((first.code, first.message.as_str()), (code, message));
        let out = render_chart(src, &opts(480.0));
        assert!(out.svg.is_none(), "{message}");
    }
}

/// A check reports every problem at once: each bin member, and every value outside the
/// authored domain.
#[test]
fn a_check_reports_every_problem() {
    let src = chart(
        r#"{"type":"linear","domain":[0,50]}"#,
        &["10", "60", "\"-1\"", "20"],
        Some(r#"{"step":0,"anchor":"start"}"#),
    );
    let errors: Vec<_> = check_chart(&src, false)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| (d.code, d.message))
        .collect();
    assert_eq!(
        errors,
        [
            ("E022", String::from("`/marks/0/bin/step`: a bin's width must be greater than zero, found \"0\"")),
            ("E022", String::from("`/marks/0/bin/anchor`: expected a finite binary64 number or decimal string without underflow such as \"-3.15\", found \"start\"")),
            ("E022", String::from("`/data/1/v`: 60 lies outside `/x/domain`")),
            ("E022", String::from("`/data/2/v`: -1 lies outside `/x/domain`")),
        ]
    );
    // Every mark that cannot share the chart is named.
    let src = r#"{"chart":1,"title":"t","x":{"type":"linear"},"y":{"type":"linear"},"data":[{"v":1}],
        "marks":[{"type":"dot","x":"v","y":"v"},{"type":"histogram","x":"v"},{"type":"histogram","x":"v"},{"type":"rule","x":{"value":1}}]}"#;
    let errors: Vec<_> = check_chart(src, false)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.message)
        .collect();
    assert_eq!(
        errors,
        [
            "`/marks/0`: a histogram's y axis counts rows, so the chart holds rules and spans beside it, not a dot mark",
            "`/marks/2`: a chart holds one histogram",
        ]
    );
}

/// A histogram with no value to count, and no rule or span on `x`, draws no bar.
#[test]
fn a_histogram_without_values_draws_no_bar() {
    let src = chart(LINEAR, &["null", "null"], None);
    let out = render_chart(&src, &opts(480.0));
    assert_eq!(out.error, None, "{:?}", out.diagnostics);
    let svg = out.svg.unwrap();
    assert!(!svg.contains("merlion-chart-item"));
    assert_eq!(out.outline.unwrap(), "Chart. t. 2 rows.");
    // A rule on `x` takes a bin of its own, empty, on a count axis from 0 to 1.
    let src = src.replace(
        r#""marks":["#,
        r#""marks":[{"type":"rule","x":{"value":"10"}},"#,
    );
    assert_eq!(counted(&src), pairs(&[("[10, 11]", 0)]));
    let (_, g) = stages(&src, 480.0);
    let ticks: Vec<&str> = g.y_ticks.iter().map(|t| t.value.as_str()).collect();
    assert_eq!(ticks, ["0", "1"]);
}

/// Rendering twice gives the same bytes.
#[test]
fn rendering_is_deterministic() {
    for (name, src) in FIXTURES {
        for width in [240.0, 720.0] {
            let a = render_chart(src, &opts(width));
            let b = render_chart(src, &opts(width));
            assert_eq!(a.svg, b.svg, "{name}");
            assert_eq!(a.outline, b.outline, "{name}");
        }
    }
}
