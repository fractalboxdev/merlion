//! Waterfall charts through the public core API (specs/chart.md#waterfalls).

use merlion_render::chart::layout::{ChartGeometry, ItemGeom, MarkGeom, Shape};
use merlion_render::chart::resolve::Resolved;
use merlion_render::chart::waterfall::{Measure, StepKind};
use merlion_render::chart::{layout, resolve, spec};
use merlion_render::fuel::Fuel;
use merlion_render::geometry::gantt::Rect;
use merlion_render::{check_chart, render_chart, Diagnostics, RenderOptions, Severity};

const REVENUE: &str = include_str!("fixtures/chart/waterfall-revenue.json");
const BUDGET: &str = include_str!("fixtures/chart/waterfall-budget.json");
const EBITDA: &str = include_str!("fixtures/chart/waterfall-ebitda.json");
const FIXTURES: [(&str, &str); 3] = [
    ("waterfall-revenue", REVENUE),
    ("waterfall-budget", BUDGET),
    ("waterfall-ebitda", EBITDA),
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

/// The one waterfall mark of a geometry.
fn waterfall(g: &ChartGeometry) -> &MarkGeom {
    g.marks
        .iter()
        .find(|m| m.kind == spec::MarkType::Waterfall)
        .expect("a waterfall mark")
}

fn bar(it: &ItemGeom) -> (Rect, StepKind) {
    match it.shape {
        Shape::Step { rect, kind } => (rect, kind),
        ref other => panic!("not a waterfall bar: {other:?}"),
    }
}

fn attr<'a>(markup: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {name}=\"");
    let i = markup.find(&key)? + key.len();
    Some(&markup[i..i + markup[i..].find('"')?])
}

/// Every waterfall item's markup, from its opening tag to its closing `</g>`, in order.
fn items(svg: &str) -> Vec<&str> {
    let mark = svg
        .split("<g class=\"merlion-chart-mark merlion-chart-waterfall merlion-chart-bar\"")
        .nth(1)
        .expect("a waterfall mark group");
    let mark = &mark[..mark.find("</g>\n").unwrap()];
    mark.match_indices("<g class=\"merlion-chart-item ")
        .map(|(i, _)| &mark[i..i + mark[i..].find("</g>").unwrap()])
        .collect()
}

fn title(markup: &str) -> &str {
    let i = markup.find("<title>").unwrap() + "<title>".len();
    &markup[i..i + markup[i..].find("</title>").unwrap()]
}

/// The pixel position of a value on the linear `y` axis, from two of its ticks.
fn y_at(g: &ChartGeometry, v: f64) -> f64 {
    let t: Vec<(f64, f64)> = g
        .y_ticks
        .iter()
        .map(|t| (t.value.replace(',', "").parse::<f64>().unwrap(), t.pos))
        .collect();
    let (a, b) = (t[0], t[t.len() - 1]);
    a.1 + (v - a.0) / (b.0 - a.0) * (b.1 - a.1)
}

fn x_at(g: &ChartGeometry, v: f64) -> f64 {
    let t: Vec<(f64, f64)> = g
        .x_ticks
        .iter()
        .map(|t| (t.value.replace(',', "").parse::<f64>().unwrap(), t.pos))
        .collect();
    let (a, b) = (t[0], t[t.len() - 1]);
    a.1 + (v - a.0) / (b.0 - a.0) * (b.1 - a.1)
}

fn chart(x: &str, y: &str, data: &str, mark: &str) -> String {
    format!(r#"{{"chart":1,"title":"t","x":{x},"y":{y},"data":[{data}],"marks":[{mark}]}}"#)
}

const BAND: &str = r#"{"type":"band"}"#;
const LINEAR: &str = r#"{"type":"linear"}"#;

#[test]
fn waterfall_fixtures_render_strictly() {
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
        if let Some(dir) = &out_dir {
            std::fs::write(std::path::Path::new(dir).join(format!("{name}.svg")), &svg).unwrap();
        }
    }
}

/// A relative bar starts at the previous bar's end and ends at the running sum after it; a
/// total or absolute bar starts at zero. A connector runs at the running sum from one bar's
/// far side to the next bar's near side.
#[test]
fn each_bar_starts_where_the_previous_bar_ended() {
    for (name, src) in FIXTURES {
        for width in WIDTHS {
            let (r, g) = stages(src, width);
            let steps: Vec<_> = r
                .marks
                .iter()
                .flat_map(|m| m.items.iter())
                .map(|it| it.step.as_deref().unwrap())
                .collect();
            let m = waterfall(&g);
            assert_eq!(m.items.len(), steps.len(), "{name}");
            let horizontal = g.y_ticks.iter().all(|t| t.value.parse::<f64>().is_err());
            let at = |v: f64| if horizontal { x_at(&g, v) } else { y_at(&g, v) };
            let ends = |rect: Rect| {
                if horizontal {
                    (rect.x, rect.x + rect.w)
                } else {
                    (rect.y, rect.y + rect.h)
                }
            };
            let mut joined = 0;
            for (i, (it, s)) in m.items.iter().zip(&steps).enumerate() {
                let (rect, kind) = bar(it);
                let (lo, hi) = ends(rect);
                let (p0, p1) = (at(s.start), at(s.end));
                let close = |a: f64, b: f64| (a - b).abs() < 0.011;
                if (p0 - p1).abs() >= 1.0 {
                    assert!(
                        close(lo, p0.min(p1)) && close(hi, p0.max(p1)),
                        "{name} {width} bar {i}: {lo}..{hi} vs {p0}..{p1}"
                    );
                } else {
                    assert!(close(hi - lo, 1.0), "{name} {width} bar {i}: 1 px");
                }
                match s.measure {
                    Measure::Relative => assert_ne!(kind, StepKind::Total),
                    _ => {
                        assert_eq!(kind, StepKind::Total);
                        assert_eq!(s.start, 0.0, "{name} bar {i}");
                    }
                }
                if i > 0 && s.measure == Measure::Relative {
                    assert_eq!(s.start, steps[i - 1].end, "{name} bar {i}: exact start");
                }
                if s.joined {
                    let (r0, _) = bar(&m.items[i - 1]);
                    let c = m.connectors[joined];
                    if horizontal {
                        assert!(
                            close(c.0, at(steps[i - 1].end)) && c.0 == c.2,
                            "{name} {c:?}"
                        );
                        assert!(
                            close(c.1, r0.y + r0.h) && close(c.3, rect.y),
                            "{name} {c:?}"
                        );
                    } else {
                        assert!(
                            close(c.1, at(steps[i - 1].end)) && c.1 == c.3,
                            "{name} {c:?}"
                        );
                        assert!(
                            close(c.0, r0.x + r0.w) && close(c.2, rect.x),
                            "{name} {c:?}"
                        );
                    }
                    joined += 1;
                }
            }
            assert_eq!(joined, m.connectors.len(), "{name}");
            // Every bar but the first and the absolute ones is joined to the previous bar.
            let expected = steps
                .iter()
                .enumerate()
                .filter(|(i, s)| *i > 0 && s.measure != Measure::Absolute)
                .count();
            assert_eq!(m.connectors.len(), expected, "{name}");
        }
    }
}

/// Bars are 72% of the category step, at most 48 px on a vertical chart and 22 px on a
/// horizontal one, centred on their category.
#[test]
fn bars_take_their_share_of_the_category_step() {
    for (name, src) in FIXTURES {
        for width in WIDTHS {
            let (_, g) = stages(src, width);
            let m = waterfall(&g);
            let horizontal = g.y_ticks.iter().all(|t| t.value.parse::<f64>().is_err());
            let ticks = if horizontal { &g.y_ticks } else { &g.x_ticks };
            let step = (ticks[1].pos - ticks[0].pos).abs();
            for (it, tick) in m.items.iter().zip(ticks) {
                let (rect, _) = bar(it);
                let (thick, centre) = if horizontal {
                    (rect.h, rect.y + rect.h / 2.0)
                } else {
                    (rect.w, rect.x + rect.w / 2.0)
                };
                let cap = if horizontal { 22.0 } else { 48.0 };
                assert!(
                    (thick - (step * 0.72).min(cap)).abs() < 1e-9,
                    "{name} {width}: {thick} for a step of {step}"
                );
                assert!((centre - tick.pos).abs() < 1e-9, "{name} {width}");
            }
        }
    }
}

/// Sums are exact: 0.1 and 0.2 end on an authored bound of 0.3, the total prints `0.3`, and
/// a sum beyond binary64 precision prints every digit.
#[test]
fn running_sums_are_exact_decimals() {
    let src = chart(
        BAND,
        r#"{"type":"linear","domain":[0,"0.3"]}"#,
        r#"{"s":"a","v":"0.1"},{"s":"b","v":"0.2"},{"s":"c","k":"total"}"#,
        r#"{"type":"waterfall","x":"s","y":"v","measure":"k","total":true}"#,
    );
    let out = render_chart(&src, &opts(480.0));
    assert_eq!(out.error, None, "{:?}", out.diagnostics);
    let svg = out.svg.unwrap();
    let sums: Vec<_> = items(&svg)
        .iter()
        .map(|i| attr(i, "data-merlion-sum").unwrap())
        .collect();
    assert_eq!(sums, ["0.1", "0.3", "0.3"]);
    assert!(
        svg.contains(">0.3</tspan>"),
        "the total prints the exact sum"
    );
    let (r, g) = stages(&src, 480.0);
    let steps: Vec<_> = r.marks[0]
        .items
        .iter()
        .map(|it| it.step.as_deref().unwrap().clone())
        .collect();
    assert_eq!(
        steps[1].end, 0.3,
        "the correctly rounded sum, not 0.1 + 0.2"
    );
    assert_ne!(0.1 + 0.2, 0.3);
    // The bar and the total end on the domain's top, the plot's top edge.
    let (b1, _) = bar(&waterfall(&g).items[1]);
    let (b2, _) = bar(&waterfall(&g).items[2]);
    assert_eq!(b1.y, g.plot.y);
    assert_eq!(b2.y, g.plot.y);

    let long = chart(
        BAND,
        LINEAR,
        r#"{"s":"a","v":"1"},{"s":"b","v":"1.00000000000000001"},{"s":"c","k":"total"}"#,
        r#"{"type":"waterfall","x":"s","y":"v","measure":"k","total":true}"#,
    );
    let svg = render_chart(&long, &opts(480.0)).svg.unwrap();
    let total = items(&svg)[2];
    assert_eq!(attr(total, "data-merlion-y"), Some("2.00000000000000001"));
    assert_eq!(attr(total, "data-merlion-sum"), Some("2.00000000000000001"));
    assert!(svg.contains(">2.00000000000000001</tspan>"));
    // Every sum takes the precision of the mark's most precise value.
    let svg = render_chart(
        &chart(
            BAND,
            LINEAR,
            r#"{"s":"a","v":"412"},{"s":"b","v":"-17.60"},{"s":"c","v":3}"#,
            r#"{"type":"waterfall","x":"s","y":"v"}"#,
        ),
        &opts(480.0),
    )
    .svg
    .unwrap();
    let sums: Vec<_> = items(&svg)
        .iter()
        .map(|i| attr(i, "data-merlion-sum").unwrap())
        .collect();
    assert_eq!(sums, ["412.00", "394.40", "397.40"]);
}

/// A total bar's written value must equal the running sum exactly, compared as decimals;
/// without a value it draws the sum.
#[test]
fn a_total_checks_or_takes_the_running_sum() {
    let data = |total: &str| {
        format!(
            r#"{{"s":"a","v":"412.0","k":"absolute"}},{{"s":"b","v":"38.5"}},{{"s":"c","k":"total"{total}}}"#
        )
    };
    let mark = r#"{"type":"waterfall","x":"s","y":"v","measure":"k"}"#;
    // A written total counts toward the precision of every sum, as any written value does.
    for (written, ok, shown, sum) in [
        ("", true, "450.5", "450.5"),
        (r#","v":null"#, true, "450.5", "450.5"),
        (r#","v":"450.5""#, true, "450.5", "450.5"),
        (r#","v":"450.50""#, true, "450.50", "450.50"),
        (r#","v":450.5"#, true, "450.5", "450.5"),
        (r#","v":"450.4""#, false, "", ""),
        (r#","v":"450.50000000000000001""#, false, "", ""),
    ] {
        let src = chart(BAND, LINEAR, &data(written), mark);
        let out = render_chart(&src, &opts(480.0));
        if !ok {
            let errors: Vec<_> = check_chart(&src, false)
                .into_iter()
                .filter(|d| d.severity == Severity::Error)
                .collect();
            assert_eq!(errors.len(), 1, "{written}");
            assert_eq!(errors[0].code, "E022");
            assert!(
                errors[0].message.starts_with(
                    "`/data/2/v`: a total bar's value must equal the running sum 450.5"
                ),
                "{}",
                errors[0].message
            );
            assert!(out.svg.is_none());
            continue;
        }
        assert_eq!(out.error, None, "{written}: {:?}", out.diagnostics);
        let svg = out.svg.unwrap();
        let total = items(&svg)[2];
        assert_eq!(attr(total, "data-merlion-y"), Some(shown), "{written}");
        assert_eq!(attr(total, "data-merlion-sum"), Some(sum));
        assert_eq!(title(total), format!("c | total {shown}"));
        // The outline prints the row as written and the sum in its own table.
        let outline = out.outline.unwrap();
        let row = outline.lines().find(|l| l.starts_with("c | ")).unwrap();
        let cell = if written.is_empty() || written.contains("null") {
            "-"
        } else {
            shown
        };
        assert_eq!(row, format!("c | {cell} | total"), "{written}");
        let open = if sum.len() > 5 { "412.00" } else { "412.0" };
        assert!(
            outline.ends_with(&format!("s | sum\na | {open}\nb | {sum}\nc | {sum}")),
            "{outline}"
        );
    }
}

/// Direction is in the class, the colour role and the fill: an increase is hollow in `ok`,
/// a decrease solid in `danger`, a total or absolute solid in the neutral `line` role. A
/// change of zero is an increase.
#[test]
fn direction_shows_in_fill_as_well_as_colour() {
    let src = chart(
        BAND,
        LINEAR,
        r#"{"s":"a","v":"10","k":"absolute"},{"s":"b","v":"4"},{"s":"c","v":"-3"},{"s":"d","v":"0"},{"s":"e","k":"total"}"#,
        r#"{"type":"waterfall","x":"s","y":"v","measure":"k"}"#,
    );
    let svg = render_chart(&src, &opts(480.0)).svg.unwrap();
    let got: Vec<(&str, &str, &str, &str)> = items(&svg)
        .iter()
        .map(|i| {
            let class = attr(i, "class").unwrap();
            let rect = &i[i.find("<rect").unwrap()..];
            (
                class.strip_prefix("merlion-chart-item ").unwrap(),
                attr(i, "color").unwrap(),
                attr(rect, "class").unwrap(),
                attr(rect, "fill").unwrap(),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            (
                "merlion-chart-neutral",
                "#919497",
                "merlion-chart-solid",
                "#919497"
            ),
            (
                "merlion-chart-up",
                "#1a7f37",
                "merlion-chart-hollow",
                "#ffffff"
            ),
            (
                "merlion-chart-down",
                "#cf222e",
                "merlion-chart-solid",
                "#cf222e"
            ),
            (
                "merlion-chart-up",
                "#1a7f37",
                "merlion-chart-hollow",
                "#ffffff"
            ),
            (
                "merlion-chart-neutral",
                "#919497",
                "merlion-chart-solid",
                "#919497"
            ),
        ]
    );
    for rule in [
        ".merlion-chart-up{",
        ".merlion-chart-down{",
        ".merlion-chart-hollow{",
        ".merlion-chart-solid{",
        ".merlion-chart-connector{",
    ] {
        assert!(svg.contains(rule), "{rule}");
    }
    // A zero change still draws a 1 px bar at the running sum.
    let (_, g) = stages(&src, 480.0);
    let (rect, kind) = bar(&waterfall(&g).items[3]);
    assert_eq!(kind, StepKind::Increase);
    assert!((rect.h - 1.0).abs() < 1e-9);
    assert!((rect.y + 0.5 - y_at(&g, 11.0)).abs() < 0.011);
    // The rules belong to charts that draw a candle or a waterfall.
    let bars = render_chart(
        &chart(
            BAND,
            LINEAR,
            r#"{"s":"a","v":1}"#,
            r#"{"type":"bar","x":"s","y":"v"}"#,
        ),
        &opts(480.0),
    )
    .svg
    .unwrap();
    for rule in [".merlion-chart-hollow{", ".merlion-chart-connector{"] {
        assert!(!bars.contains(rule), "{rule}");
    }
}

/// Each bar carries its category and change as written, its measure and its running sum;
/// its tooltip names them, and the outline adds the running sums as a table.
#[test]
fn bars_carry_their_values_as_written() {
    let svg = render_chart(REVENUE, &opts(720.0)).svg.unwrap();
    let got: Vec<_> = items(&svg)
        .iter()
        .map(|i| {
            (
                attr(i, "data-merlion-row").unwrap(),
                attr(i, "data-merlion-x").unwrap(),
                attr(i, "data-merlion-y").unwrap(),
                attr(i, "data-merlion-measure").unwrap(),
                attr(i, "data-merlion-sum").unwrap(),
                title(i),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            (
                "0",
                "Q3 2026",
                "412.0",
                "absolute",
                "412.0",
                "Q3 2026 | absolute 412.0"
            ),
            (
                "1",
                "New customers",
                "38.5",
                "relative",
                "450.5",
                "New customers | change 38.5 | sum 450.5"
            ),
            (
                "2",
                "Expansion",
                "21.3",
                "relative",
                "471.8",
                "Expansion | change 21.3 | sum 471.8"
            ),
            (
                "3",
                "Churn",
                "-17.6",
                "relative",
                "454.2",
                "Churn | change -17.6 | sum 454.2"
            ),
            (
                "4",
                "Price",
                "4.8",
                "relative",
                "459.0",
                "Price | change 4.8 | sum 459.0"
            ),
            (
                "5",
                "FX",
                "-2.4",
                "relative",
                "456.6",
                "FX | change -2.4 | sum 456.6"
            ),
            (
                "6",
                "Q4 2026",
                "456.6",
                "total",
                "456.6",
                "Q4 2026 | total 456.6"
            ),
        ]
    );
    // No item carries a series or `y2`, which the viewer's readout would print.
    assert!(!svg.contains("data-merlion-y2") && !svg.contains("data-merlion-series"));
    // The connectors sit in the mark group, outside every item.
    for it in items(&svg) {
        assert!(!it.contains("merlion-chart-connector"));
    }
    let outline = render_chart(REVENUE, &opts(720.0)).outline.unwrap();
    assert_eq!(
        outline,
        "Chart. Revenue rose 10.8% to $456.6m as new customers and expansion outran churn. 7 rows.\n\
         step | revenue | kind | note\n\
         Q3 2026 | 412.0 | absolute | -\n\
         New customers | 38.5 | - | +38.5\n\
         Expansion | 21.3 | - | +21.3\n\
         Churn | -17.6 | - | -17.6\n\
         Price | 4.8 | - | +4.8\n\
         FX | -2.4 | - | -2.4\n\
         Q4 2026 | 456.6 | total | -\n\
         step | sum\n\
         Q3 2026 | 412.0\n\
         New customers | 450.5\n\
         Expansion | 471.8\n\
         Churn | 454.2\n\
         Price | 459.0\n\
         FX | 456.6\n\
         Q4 2026 | 456.6"
    );
    // On a band `y` axis the change is in `data-merlion-x`.
    let svg = render_chart(BUDGET, &opts(720.0)).svg.unwrap();
    let last = *items(&svg).last().unwrap();
    assert_eq!(attr(last, "data-merlion-y"), Some("Actual"));
    assert_eq!(attr(last, "data-merlion-x"), Some("44.9"));
    assert_eq!(title(last), "Actual | total 44.9");
    assert!(svg.contains(" data-merlion-axes=\"linear band\""));
}

/// `total` writes the sum of each total and absolute bar, in place of its label; the other
/// bars keep their labels. Without `total`, every label cell draws.
#[test]
fn total_writes_the_sums_of_bars_drawn_from_zero() {
    let data = r#"{"s":"a","v":"10.0","k":"absolute","l":"open"},{"s":"b","v":"2.5","l":"+2.5"},{"s":"c","k":"total","l":"close"}"#;
    let with = render_chart(
        &chart(
            BAND,
            LINEAR,
            data,
            r#"{"type":"waterfall","x":"s","y":"v","measure":"k","label":"l","total":true}"#,
        ),
        &opts(480.0),
    )
    .svg
    .unwrap();
    let totals: Vec<_> = with
        .split("merlion-chart-label merlion-chart-total")
        .skip(1)
        .map(|t| {
            let t = &t[..t.find("</tspan>").unwrap()];
            &t[t.rfind('>').unwrap() + 1..]
        })
        .collect();
    assert_eq!(totals, ["10.0", "12.5"]);
    assert!(with.contains(">+2.5</tspan>"));
    assert!(!with.contains(">open</tspan>") && !with.contains(">close</tspan>"));
    let without = render_chart(
        &chart(
            BAND,
            LINEAR,
            data,
            r#"{"type":"waterfall","x":"s","y":"v","measure":"k","label":"l"}"#,
        ),
        &opts(480.0),
    )
    .svg
    .unwrap();
    assert!(!without.contains("merlion-chart-total"));
    for l in ["open", "+2.5", "close"] {
        assert!(without.contains(&format!(">{l}</tspan>")), "{l}");
    }
}

/// A label sits beyond its bar's far end, the end at its running sum: above or right of a
/// bar that runs up or right, below or left of one that runs down or left. Labels and sums
/// lie inside the chart and clear of the axis labels and of every bar.
#[test]
fn labels_sit_beyond_each_bars_far_end() {
    for (name, src) in FIXTURES {
        for width in WIDTHS {
            let (r, g) = stages(src, width);
            let m = waterfall(&g);
            let horizontal = g.y_ticks.iter().all(|t| t.value.parse::<f64>().is_err());
            let boxes = |t: &merlion_render::geometry::gantt::TextGeom| {
                (
                    t.x - t.label.width / 2.0,
                    t.y - t.label.height / 2.0,
                    t.x + t.label.width / 2.0,
                    t.y + t.label.height / 2.0,
                )
            };
            let mut texts = Vec::new();
            for (it, ri) in m.items.iter().zip(&r.marks[0].items) {
                let s = ri.step.as_deref().unwrap();
                let (rect, _) = bar(it);
                let Some(l) = &it.label else { continue };
                let b = boxes(l);
                match (horizontal, s.up) {
                    (false, true) => assert!(b.3 <= rect.y - 4.99, "{name} {width}"),
                    (false, false) => assert!(b.1 >= rect.y + rect.h + 4.99, "{name} {width}"),
                    (true, true) => assert!(b.0 >= rect.x + rect.w + 4.99, "{name} {width}"),
                    (true, false) => assert!(b.2 <= rect.x - 4.99, "{name} {width}"),
                }
                texts.push(b);
            }
            texts.extend(m.totals.iter().map(boxes));
            assert!(!texts.is_empty(), "{name}");
            let ticks: Vec<_> = g
                .x_ticks
                .iter()
                .chain(&g.y_ticks)
                .map(|t| boxes(&t.text))
                .collect();
            for b in &texts {
                assert!(
                    b.0 >= -0.01 && b.1 >= -0.01 && b.2 <= g.width + 0.01 && b.3 <= g.height + 0.01,
                    "{name} {width}: {b:?} outside {}x{}",
                    g.width,
                    g.height
                );
                for t in &ticks {
                    let apart = b.2 <= t.0 || t.2 <= b.0 || b.3 <= t.1 || t.3 <= b.1;
                    assert!(apart, "{name} {width}: {b:?} on a tick label {t:?}");
                }
                for it in &m.items {
                    let (rect, _) = bar(it);
                    let apart = b.2 <= rect.x
                        || rect.x + rect.w <= b.0
                        || b.3 <= rect.y
                        || rect.y + rect.h <= b.1;
                    assert!(apart, "{name} {width}: {b:?} on a bar {rect:?}");
                }
            }
        }
    }
}

/// The value axis spans zero and every running sum; an authored domain must hold every sum.
#[test]
fn the_value_axis_spans_zero_and_every_running_sum() {
    let (_, g) = stages(EBITDA, 720.0);
    let ticks: Vec<f64> = g.y_ticks.iter().map(|t| t.value.parse().unwrap()).collect();
    assert_eq!(ticks.first(), Some(&-5.0), "the lowest sum is -4.8");
    assert_eq!(ticks.last(), Some(&20.0), "the highest sum is 18.4");
    assert!(g.zero.is_some());
    // Changes alone would not reach the sums: 412 plus 38.5 tops out at 450.5.
    let (_, g) = stages(REVENUE, 720.0);
    let top: f64 = g.y_ticks.last().unwrap().value.parse().unwrap();
    assert_eq!(top, 500.0);
    assert_eq!(g.y_ticks.first().unwrap().value, "0");
    // A computed domain on a waterfall of decreases from zero spans down to the lowest sum.
    let (_, g) = stages(
        &chart(
            BAND,
            LINEAR,
            r#"{"s":"a","v":"-3"},{"s":"b","v":"-4"},{"s":"c","k":"total"}"#,
            r#"{"type":"waterfall","x":"s","y":"v","measure":"k"}"#,
        ),
        480.0,
    );
    let ticks: Vec<f64> = g.y_ticks.iter().map(|t| t.value.parse().unwrap()).collect();
    assert!(
        ticks[0] <= -7.0 && *ticks.last().unwrap() >= 0.0,
        "{ticks:?}"
    );
}

/// The mark group carries `merlion-chart-bar`, so each bar is a crosshair entry keyed by its
/// category and read out by its change (specs/chart-interaction.md#model).
#[test]
fn bars_are_crosshair_entries() {
    for (name, src) in FIXTURES {
        let svg = render_chart(src, &opts(720.0)).svg.unwrap();
        let mark = svg
            .find("merlion-chart-waterfall merlion-chart-bar\"")
            .unwrap();
        let group = &svg[mark..];
        let group = &group[..group.find("</g>\n").unwrap()];
        // Every direct child is an item or the connector path.
        let mut depth = 0;
        let mut children = Vec::new();
        for (i, _) in group.match_indices('<') {
            let tag = &group[i..];
            if tag.starts_with("</g") {
                depth -= 1;
            } else if tag.starts_with("<g") {
                if depth == 0 {
                    children.push(attr(&tag[..tag.find('>').unwrap()], "class").unwrap());
                }
                depth += 1;
            } else if depth == 0 && tag.starts_with("<path") {
                children.push(attr(&tag[..tag.find('>').unwrap()], "class").unwrap());
            }
        }
        assert_eq!(children[0], "merlion-chart-connector", "{name}");
        assert!(
            children[1..]
                .iter()
                .all(|c| c.starts_with("merlion-chart-item merlion-chart-")),
            "{name}: {children:?}"
        );
        assert_eq!(children.len() - 1, items(&svg).len());
    }
}

/// One unit per mark and two per bar: the bar and its running sum.
#[test]
fn fuel_charges_each_bar_twice_and_the_mark_once() {
    let out = render_chart(REVENUE, &opts(720.0));
    assert_eq!(out.fuel_used, 1 + 2 * 7);
    let starved = render_chart(
        REVENUE,
        &RenderOptions {
            fuel: 14,
            ..opts(720.0)
        },
    );
    assert!(matches!(
        starved.error,
        Some(merlion_render::RenderError::TooLarge { what: "fuel" })
    ));
}

/// A sum's printed length counts toward the drawn text limit before it is built.
#[test]
fn sums_count_toward_the_text_limit() {
    let src = chart(
        BAND,
        LINEAR,
        r#"{"s":"a","v":1},{"s":"b","v":0e-99999999}"#,
        r#"{"type":"waterfall","x":"s","y":"v"}"#,
    );
    let out = render_chart(&src, &opts(480.0));
    assert!(matches!(
        out.error,
        Some(merlion_render::RenderError::TooLarge { what: "chart text" })
    ));
    assert!(check_chart(&src, true).iter().any(|d| d.code == "E004"));
}

/// A missing or `null` label draws no label and skips no row; a missing or `null` measure
/// is `relative`.
#[test]
fn every_row_draws_one_bar() {
    let src = chart(
        BAND,
        LINEAR,
        r#"{"s":"a","v":"5","l":"five"},{"s":"b","v":"2","l":null,"k":null},{"s":"c","v":"1"}"#,
        r#"{"type":"waterfall","x":"s","y":"v","measure":"k","label":"l"}"#,
    );
    let out = render_chart(&src, &opts(480.0));
    assert_eq!(out.error, None, "{:?}", out.diagnostics);
    assert!(out.diagnostics.is_empty(), "no I041: {:?}", out.diagnostics);
    let svg = out.svg.unwrap();
    let measures: Vec<_> = items(&svg)
        .iter()
        .map(|i| attr(i, "data-merlion-measure").unwrap())
        .collect();
    assert_eq!(measures, ["relative"; 3]);
    assert_eq!(
        svg.matches("class=\"merlion-chart-label merlion-chart-small\"")
            .count(),
        1
    );
}

/// Each invalid waterfall fixture fails with its code and JSON path, and draws nothing.
#[test]
fn waterfall_errors_name_their_json_path() {
    for (src, code, message) in [
        (
            include_str!("fixtures/chart/invalid/waterfall-total-mismatch.json"),
            "E022",
            "`/data/4/change`: a total bar's value must equal the running sum 454.2, found \"456.0\"; leave it out to draw the sum",
        ),
        (
            include_str!("fixtures/chart/invalid/waterfall-measure.json"),
            "E022",
            "`/data/3/kind`: expected \"relative\", \"total\" or \"absolute\", found \"subtotal\"",
        ),
        (
            include_str!("fixtures/chart/invalid/waterfall-null-value.json"),
            "E022",
            "`/data/2/change`: every row of the waterfall `/marks/0` is a bar, and this one is null; write 0 for no change",
        ),
        (
            include_str!("fixtures/chart/invalid/waterfall-missing-category.json"),
            "E022",
            "`/data/1`: every row of the waterfall `/marks/0` is a bar, and this row has no `step`",
        ),
        (
            include_str!("fixtures/chart/invalid/waterfall-duplicate.json"),
            "E022",
            "`/data/3/step`: \"New customers\" already has a bar in the waterfall `/marks/0`, which draws one bar per category",
        ),
        (
            include_str!("fixtures/chart/invalid/waterfall-order.json"),
            "E022",
            "`/data/2/step`: \"Expansion\" comes before \"New customers\" on the `x` axis, but the waterfall `/marks/0` draws its rows in order",
        ),
        (
            include_str!("fixtures/chart/invalid/waterfall-outside-domain.json"),
            "E022",
            "`/marks/0`: the waterfall reaches 450.5 at \"New customers\", outside `/y/domain`",
        ),
        (
            include_str!("fixtures/chart/invalid/waterfall-domain-zero.json"),
            "E022",
            "`/y/domain`: must include zero for a bar, a waterfall or an area without `y2`",
        ),
        (
            include_str!("fixtures/chart/invalid/waterfall-overflow.json"),
            "E022",
            "`/marks/0`: the running sum at \"B\" passes the binary64 range",
        ),
        (
            include_str!("fixtures/chart/invalid/waterfall-series.json"),
            "E021",
            "`/marks/0/series`: does not apply to a waterfall mark",
        ),
        (
            include_str!("fixtures/chart/invalid/waterfall-log.json"),
            "E021",
            "`/marks/0`: a waterfall draws totals from zero, which a log axis does not have",
        ),
        (
            include_str!("fixtures/chart/invalid/waterfall-axes.json"),
            "E021",
            "`/marks/0`: a waterfall mark needs one band axis and one linear axis",
        ),
        (
            include_str!("fixtures/chart/invalid/waterfall-zero-false.json"),
            "E021",
            "`/marks/0`: a waterfall draws totals from zero, so its value axis cannot set `zero: false`",
        ),
        (
            include_str!("fixtures/chart/invalid/waterfall-constant.json"),
            "E021",
            "`/marks/0/y`: a waterfall draws one bar per row, so it takes a field name, not a constant",
        ),
    ] {
        let errors: Vec<_> = check_chart(src, false)
            .into_iter()
            .filter(|d| d.severity == Severity::Error)
            .collect();
        assert_eq!(errors.len(), 1, "{message}: {errors:?}");
        assert_eq!(errors[0].code, code, "{message}");
        assert_eq!(errors[0].message, message);
        assert!(errors[0].span.line > 1, "{message}");
        assert!(render_chart(src, &opts(480.0)).svg.is_none(), "{message}");
    }
    for (mark, message) in [
        (
            r#"{"type":"waterfall","x":"s","y":"v","tone":"accent"}"#,
            "`/marks/0/tone`: does not apply to a waterfall mark",
        ),
        (
            r#"{"type":"waterfall","x":"s","y":"v","stack":true}"#,
            "`/marks/0/stack`: does not apply to a waterfall mark",
        ),
        (
            r#"{"type":"waterfall","x":"s"}"#,
            "`/marks/0`: a waterfall mark needs `y`",
        ),
        (
            r#"{"type":"bar","x":"s","y":"v","measure":"k"}"#,
            "`/marks/0/measure`: does not apply to a bar mark",
        ),
        (
            r#"{"type":"waterfall","x":"s","y":"v","measure":"kind"}"#,
            "`/marks/0/measure`: no row has the field `kind`",
        ),
    ] {
        let src = chart(BAND, LINEAR, r#"{"s":"a","v":"2","k":"total"}"#, mark);
        let errors: Vec<_> = check_chart(&src, false)
            .into_iter()
            .filter(|d| d.severity == Severity::Error)
            .collect();
        assert_eq!(errors.len(), 1, "{mark}: {errors:?}");
        assert_eq!(errors[0].code, "E021");
        assert_eq!(errors[0].message, message);
    }
}

/// A check reports every problem at once: each repeated or out-of-order category, and the
/// value errors after them, since the running sums follow row order alone.
#[test]
fn category_errors_do_not_hide_later_errors() {
    let src = chart(
        r#"{"type":"band","domain":["a","b","c","d"]}"#,
        LINEAR,
        r#"{"s":"a","v":"1"},{"s":"c","v":"2"},{"s":"b","v":"3"},{"s":"b","v":"4"},{"s":"d","v":"9","k":"total"}"#,
        r#"{"type":"waterfall","x":"s","y":"v","measure":"k"}"#,
    );
    let errors: Vec<_> = check_chart(&src, false)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| (d.code, d.message))
        .collect();
    assert_eq!(
        errors,
        [
            ("E022", String::from("`/data/2/s`: \"b\" comes before \"c\" on the `x` axis, but the waterfall `/marks/0` draws its rows in order")),
            ("E022", String::from("`/data/3/s`: \"b\" already has a bar in the waterfall `/marks/0`, which draws one bar per category")),
            ("E022", String::from("`/data/4/v`: a total bar's value must equal the running sum 10, found \"9\"; leave it out to draw the sum")),
        ]
    );
    assert!(render_chart(&src, &opts(480.0)).svg.is_none());
}
