//! Chart acceptance through the public core API (specs/chart.md#validation).

use merlion_render::{check_chart, render_chart, RenderOptions, Severity};

const FIXTURES: [(&str, &str); 37] = [
    (
        "ranked-bars",
        include_str!("fixtures/chart/ranked-bars.json"),
    ),
    ("dumbbell", include_str!("fixtures/chart/dumbbell.json")),
    ("ranges", include_str!("fixtures/chart/ranges.json")),
    ("time-lines", include_str!("fixtures/chart/time-lines.json")),
    (
        "grouped-bars",
        include_str!("fixtures/chart/grouped-bars.json"),
    ),
    ("area-range", include_str!("fixtures/chart/area-range.json")),
    (
        "stacked-area",
        include_str!("fixtures/chart/stacked-area.json"),
    ),
    (
        "stacked-bars",
        include_str!("fixtures/chart/stacked-bars.json"),
    ),
    (
        "stacked-signs",
        include_str!("fixtures/chart/stacked-signs.json"),
    ),
    (
        "candles-time",
        include_str!("fixtures/chart/candles-time.json"),
    ),
    (
        "candles-band",
        include_str!("fixtures/chart/candles-band.json"),
    ),
    ("log-lines", include_str!("fixtures/chart/log-lines.json")),
    (
        "log-scatter",
        include_str!("fixtures/chart/log-scatter.json"),
    ),
    (
        "arc-ownership",
        include_str!("fixtures/chart/arc-ownership.json"),
    ),
    ("arc-budget", include_str!("fixtures/chart/arc-budget.json")),
    ("arc-thin", include_str!("fixtures/chart/arc-thin.json")),
    (
        "waterfall-revenue",
        include_str!("fixtures/chart/waterfall-revenue.json"),
    ),
    (
        "waterfall-budget",
        include_str!("fixtures/chart/waterfall-budget.json"),
    ),
    (
        "waterfall-ebitda",
        include_str!("fixtures/chart/waterfall-ebitda.json"),
    ),
    (
        "cell-retention",
        include_str!("fixtures/chart/cell-retention.json"),
    ),
    (
        "cell-correlation",
        include_str!("fixtures/chart/cell-correlation.json"),
    ),
    (
        "cell-returns",
        include_str!("fixtures/chart/cell-returns.json"),
    ),
    (
        "normalize-revenue-mix",
        include_str!("fixtures/chart/normalize-revenue-mix.json"),
    ),
    (
        "normalize-market-share",
        include_str!("fixtures/chart/normalize-market-share.json"),
    ),
    (
        "normalize-survey",
        include_str!("fixtures/chart/normalize-survey.json"),
    ),
    (
        "bubble-software",
        include_str!("fixtures/chart/bubble-software.json"),
    ),
    (
        "bubble-countries",
        include_str!("fixtures/chart/bubble-countries.json"),
    ),
    (
        "slope-margins",
        include_str!("fixtures/chart/slope-margins.json"),
    ),
    (
        "boxplot-multiples",
        include_str!("fixtures/chart/boxplot-multiples.json"),
    ),
    (
        "boxplot-latency",
        include_str!("fixtures/chart/boxplot-latency.json"),
    ),
    (
        "boxplot-salaries",
        include_str!("fixtures/chart/boxplot-salaries.json"),
    ),
    (
        "histogram-deal-sizes",
        include_str!("fixtures/chart/histogram-deal-sizes.json"),
    ),
    (
        "histogram-latency",
        include_str!("fixtures/chart/histogram-latency.json"),
    ),
    (
        "histogram-returns",
        include_str!("fixtures/chart/histogram-returns.json"),
    ),
    (
        "facet-revenue-regions",
        include_str!("fixtures/chart/facet-revenue-regions.json"),
    ),
    (
        "facet-mau-platforms",
        include_str!("fixtures/chart/facet-mau-platforms.json"),
    ),
    (
        "facet-channel-years",
        include_str!("fixtures/chart/facet-channel-years.json"),
    ),
];

fn strict() -> RenderOptions {
    RenderOptions {
        strict: true,
        ..Default::default()
    }
}

/// Writes every fixture's SVG to `$MERLION_CHART_OUT` for visual review.
#[test]
fn fixtures_render_strictly() {
    let out_dir = std::env::var_os("MERLION_CHART_OUT");
    for (name, src) in FIXTURES {
        let out = render_chart(src, &strict());
        assert_eq!(out.error, None, "{name}: {:?}", out.diagnostics);
        let svg = out.svg.expect("svg");
        assert!(
            svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""),
            "{name}"
        );
        assert!(svg.contains("class=\"merlion merlion-chart\""), "{name}");
        assert!(svg.contains("role=\"img\""), "{name}");
        assert!(!svg.contains("<script"), "{name}");
        assert!(
            check_chart(src, true)
                .iter()
                .all(|d| d.severity != Severity::Error),
            "{name}"
        );
        if let Some(dir) = &out_dir {
            let path = std::path::Path::new(dir).join(format!("{name}.svg"));
            std::fs::write(path, &svg).unwrap();
        }
    }
}

#[test]
fn renders_are_byte_identical() {
    for (name, src) in FIXTURES {
        let a = render_chart(src, &RenderOptions::default()).svg;
        let b = render_chart(src, &RenderOptions::default()).svg;
        assert_eq!(a, b, "{name}");
    }
}

/// Every drawn value carries the exact text it was written as.
#[test]
fn marks_carry_their_source_values() {
    let out = render_chart(FIXTURES[0].1, &strict());
    let svg = out.svg.unwrap();
    for v in ["-1.8", "-2.40", "-0.6", "0.9", "-6.25", "-3.1"] {
        assert!(svg.contains(&format!("data-merlion-x=\"{v}\"")), "{v}");
    }
    for region in ["North", "South", "Islands"] {
        assert!(
            svg.contains(&format!("data-merlion-y=\"{region}\"")),
            "{region}"
        );
    }
    let outline = out.outline.unwrap();
    assert!(outline.contains("region | change"), "{outline}");
    assert!(outline.contains("South | -6.25"), "{outline}");
}

#[test]
fn line_and_area_points_keep_raw_channels_rows_and_tooltips() {
    for (kind, secondary) in [("line", ""), ("area", ""), ("area", r#", "y2":"lo""#)] {
        let src = format!(
            r#"{{"chart":1,"title":"t","x":{{"type":"linear"}},"y":{{"type":"linear"}},"data":[{{"x":"2.00","v":"-2.40","lo":"-3.40","s":"Example"}},{{"x":"1.00","v":"-3.15","lo":"-4.15","s":"Example"}}],"marks":[{{"type":"{kind}","x":"x","y":"v","series":"s"{secondary}}}]}}"#
        );
        let out = render_chart(&src, &strict());
        assert_eq!(out.error, None, "{:?}", out.diagnostics);
        let svg = out.svg.unwrap();
        assert!(svg.contains("data-merlion-points=\"2\""));
        let points: Vec<_> = svg
            .split("<g class=\"merlion-chart-point\"")
            .skip(1)
            .map(|p| p.split("</g>").next().unwrap())
            .collect();
        assert_eq!(points.len(), 2, "{kind}{secondary}");
        // The path sorts by x while each point keeps its original row identity.
        assert!(points[0].contains("data-merlion-row=\"1\""));
        for (row, x, y, y2) in [(0, "2.00", "-2.40", "-3.40"), (1, "1.00", "-3.15", "-4.15")] {
            let point = points
                .iter()
                .find(|p| p.contains(&format!("data-merlion-row=\"{row}\"")))
                .unwrap();
            assert!(point.contains(&format!("data-merlion-x=\"{x}\"")));
            assert!(point.contains(&format!("data-merlion-y=\"{y}\"")));
            assert!(point.contains("data-merlion-series=\"Example\""));
            let title = point
                .split("<title>")
                .nth(1)
                .unwrap()
                .split("</title>")
                .next()
                .unwrap();
            assert!(
                title.contains("Example") && title.contains(x) && title.contains(y),
                "{title}"
            );
            if !secondary.is_empty() {
                assert!(point.contains(&format!("data-merlion-y2=\"{y2}\"")));
                assert!(title.contains(y2));
                assert!(out.outline.as_ref().unwrap().contains(y2));
            }
            assert!(out.outline.as_ref().unwrap().contains(y));
        }
    }
}

/// Bars start at zero: the zero line sits inside the plot when values change sign.
#[test]
fn bar_value_axis_includes_zero() {
    let svg = render_chart(FIXTURES[0].1, &strict()).svg.unwrap();
    assert!(svg.contains("class=\"merlion-chart-zero\""));
    assert!(svg.contains("data-merlion-value=\"0%\""));
}

#[test]
fn two_series_get_a_legend_and_one_series_none() {
    let grouped = render_chart(FIXTURES[4].1, &strict()).svg.unwrap();
    assert!(grouped.contains("merlion-chart-legend"));
    assert!(grouped.contains("data-merlion-series=\"Plan\""));
    let single = render_chart(FIXTURES[0].1, &strict()).svg.unwrap();
    assert!(!single.contains("merlion-chart-legend"));
}

fn codes(src: &str) -> Vec<&'static str> {
    check_chart(src, false)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code)
        .collect()
}

#[test]
fn spec_errors_name_their_json_path() {
    let bad = r#"{"chart":1,"title":"t","x":{"type":"band"},"y":{"type":"linear"},
        "data":[{"a":"x","v":"1"}],"marks":[{"type":"bar","x":"a","y":"v","colour":"red"}]}"#;
    let d = check_chart(bad, false);
    let e = d.iter().find(|d| d.code == "E021").expect("E021");
    assert!(e.message.contains("/marks/0/colour"), "{}", e.message);
    assert_eq!(e.span.line, 2);

    assert_eq!(codes("{\"chart\":1,"), ["E020"]);
    let thousands = r#"{"chart":1,"title":"t","x":{"type":"band"},"y":{"type":"linear"},
        "data":[{"a":"x","v":"6,538.76"}],"marks":[{"type":"bar","x":"a","y":"v"}]}"#;
    assert_eq!(codes(thousands), ["E022"]);
    let typo = r#"{"chart":1,"title":"t","x":{"type":"band"},"y":{"type":"linear"},
        "data":[{"a":"x","v":"1"}],"marks":[{"type":"bar","x":"a","y":"vv"}]}"#;
    let d = check_chart(typo, false);
    assert!(d
        .iter()
        .any(|d| d.code == "E021" && d.message.contains("no row has the field `vv`")));
}

#[test]
fn nine_series_are_refused() {
    let rows: Vec<String> = (0..9)
        .map(|i| format!(r#"{{"k":"c","s":"s{i}","v":{i}}}"#))
        .collect();
    let src = format!(
        r#"{{"chart":1,"title":"t","x":{{"type":"band"}},"y":{{"type":"linear"}},"data":[{}],"marks":[{{"type":"bar","x":"k","y":"v","series":"s"}}]}}"#,
        rows.join(",")
    );
    assert_eq!(codes(&src), ["E023"]);
}

#[test]
fn bars_refuse_a_non_zero_axis_and_out_of_domain_values() {
    let no_zero = r#"{"chart":1,"title":"t","x":{"type":"band"},"y":{"type":"linear","zero":false},
        "data":[{"a":"x","v":"1"}],"marks":[{"type":"bar","x":"a","y":"v"}]}"#;
    assert_eq!(codes(no_zero), ["E021"]);
    let outside = r#"{"chart":1,"title":"t","x":{"type":"band"},"y":{"type":"linear","domain":["0","5"]},
        "data":[{"a":"x","v":"7.2"}],"marks":[{"type":"bar","x":"a","y":"v"}]}"#;
    assert_eq!(codes(outside), ["E022"]);
}

#[test]
fn null_cells_skip_rows_with_an_info() {
    let src = r#"{"chart":1,"title":"t","x":{"type":"band"},"y":{"type":"linear"},
        "data":[{"a":"x","v":"1"},{"a":"y","v":null}],"marks":[{"type":"bar","x":"a","y":"v"}]}"#;
    let out = render_chart(src, &RenderOptions::default());
    assert_eq!(out.error, None);
    assert!(out.diagnostics.iter().any(|d| d.code == "I041"));
    assert_eq!(out.svg.unwrap().matches("merlion-chart-item").count(), 1);
}

#[test]
fn authored_domains_include_implicit_zero_baselines() {
    for (x, y, mark) in [
        (
            r#"{"type":"band"}"#,
            r#"{"type":"linear","domain":[5,10]}"#,
            r#"{"type":"bar","x":"a","y":"v"}"#,
        ),
        (
            r#"{"type":"linear","domain":[-10,-5]}"#,
            r#"{"type":"band"}"#,
            r#"{"type":"bar","x":"v","y":"a"}"#,
        ),
        (
            r#"{"type":"band"}"#,
            r#"{"type":"linear","domain":[5,10]}"#,
            r#"{"type":"area","x":"a","y":"v"}"#,
        ),
    ] {
        let src = format!(
            r#"{{"chart":1,"title":"t","x":{x},"y":{y},"data":[{{"a":"x","v":7}}],"marks":[{mark}]}}"#
        );
        let d = check_chart(&src, false);
        assert!(
            d.iter().any(|d| d.code == "E022"
                && d.message.contains("domain")
                && d.message.contains("include zero")),
            "{d:?}"
        );
        assert!(render_chart(&src, &strict()).svg.is_none());
    }
    for mark in [
        r#"{"type":"line","x":"a","y":"v"}"#,
        r#"{"type":"area","x":"a","y":"v","y2":"lo"}"#,
        r#"{"type":"dot","x":"a","y":"v"}"#,
    ] {
        let src = format!(
            r#"{{"chart":1,"title":"t","x":{{"type":"band"}},"y":{{"type":"linear","domain":[5,10]}},"data":[{{"a":"x","v":7,"lo":6}}],"marks":[{mark}]}}"#
        );
        assert_eq!(render_chart(&src, &strict()).error, None, "{mark}");
    }
}

#[test]
fn extreme_numeric_values_render_inside_the_svg() {
    for values in [
        "1e100,2e100",
        "-2e100,-1e100",
        "1e-100,2e-100",
        "-2e-300,-1e-300",
        "-1.7976931348623157e308,1.7976931348623157e308",
        "5e-324,1e-323",
        "100000000000000000000,100000000000000016384",
    ] {
        let rows: Vec<_> = values
            .split(',')
            .enumerate()
            .map(|(i, value)| format!(r#"{{"x":{i},"v":{value}}}"#))
            .collect();
        let src = format!(
            r#"{{"chart":1,"title":"t","x":{{"type":"linear"}},"y":{{"type":"linear"}},"data":[{}],"marks":[{{"type":"dot","x":"x","y":"v"}}]}}"#,
            rows.join(",")
        );
        let out = render_chart(&src, &strict());
        assert_eq!(out.error, None, "{values}: {:?}", out.diagnostics);
        let svg = out.svg.unwrap();
        let viewbox = svg
            .split("viewBox=\"")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap();
        let dimensions: Vec<f64> = viewbox
            .split_whitespace()
            .map(|v| v.parse().unwrap())
            .collect();
        let circles: Vec<_> = svg.split("<circle ").skip(1).collect();
        assert_eq!(circles.len(), 2, "{values}");
        for circle in circles {
            for (attr, bound) in [("cx", dimensions[2]), ("cy", dimensions[3])] {
                let coordinate: f64 = circle
                    .split(&format!("{attr}=\""))
                    .nth(1)
                    .unwrap()
                    .split('"')
                    .next()
                    .unwrap()
                    .parse()
                    .unwrap();
                assert!(
                    (0.0..=bound).contains(&coordinate),
                    "{values}: {attr}={coordinate}"
                );
            }
        }
    }
    for value in ["1e309", "-1e309", "1e-999", "-1e-999"] {
        let src = format!(
            r#"{{"chart":1,"title":"t","x":{{"type":"linear"}},"y":{{"type":"linear"}},"data":[{{"x":0,"v":{value}}}],"marks":[{{"type":"dot","x":"x","y":"v"}}]}}"#
        );
        assert_eq!(codes(&src), ["E022"], "{value}");
        assert!(render_chart(&src, &strict()).svg.is_none());
    }
}

#[test]
fn skipped_rows_do_not_register_or_validate_series() {
    let mut rows: Vec<_> = (0..8)
        .map(|i| format!(r#"{{"a":"x","v":null,"s":"skip{i}"}}"#))
        .collect();
    rows.push(String::from(r#"{"a":"x","v":7,"s":"drawn"}"#));
    for domain in ["", r#", "series":{"domain":["drawn"]}"#] {
        let src = format!(
            r#"{{"chart":1,"title":"t","x":{{"type":"band"}},"y":{{"type":"linear"}},"data":[{}],"marks":[{{"type":"bar","x":"a","y":"v","series":"s"}}]{domain}}}"#,
            rows.join(",")
        );
        let out = render_chart(&src, &strict());
        assert_eq!(out.error, None, "{:?}", out.diagnostics);
        let skipped: Vec<_> = out
            .diagnostics
            .iter()
            .filter(|d| d.code == "I041")
            .collect();
        assert_eq!(skipped.len(), 1);
        assert!(skipped[0].message.contains("8 of 9 rows"));
        let svg = out.svg.unwrap();
        assert_eq!(svg.matches("class=\"merlion-chart-item ").count(), 1);
        assert!(svg.contains("data-merlion-series=\"drawn\""));
        assert!(!svg.contains("merlion-chart-legend"));
        assert!(!svg.contains("data-merlion-series=\"skip"));
    }
}

#[test]
fn bound_labels_skip_missing_and_null_cells() {
    for absent in [r#", "label":null"#, ""] {
        let src = format!(
            r#"{{"chart":1,"title":"t","x":{{"type":"band"}},"y":{{"type":"linear"}},"data":[{{"a":"x","v":1,"label":"one","s":"drawn"}},{{"a":"y","v":2,"s":"skipped"{absent}}}],"marks":[{{"type":"dot","x":"a","y":"v","label":"label","series":"s"}}]}}"#
        );
        let out = render_chart(&src, &strict());
        assert_eq!(out.error, None, "{:?}", out.diagnostics);
        let skipped: Vec<_> = out
            .diagnostics
            .iter()
            .filter(|d| d.code == "I041")
            .collect();
        assert_eq!(skipped.len(), 1);
        assert!(skipped[0].message.contains("1 of 2 rows"));
        let svg = out.svg.unwrap();
        assert_eq!(svg.matches("class=\"merlion-chart-item ").count(), 1);
        assert!(svg.contains("data-merlion-row=\"0\""));
        assert!(!svg.contains("data-merlion-row=\"1\""));
        assert!(!svg.contains("merlion-chart-legend"));
    }
}

#[test]
fn field_diagnostics_escape_json_pointer_segments() {
    for (field, escaped) in [("a/b", "a~1b"), ("a~b", "a~0b"), ("a~/b", "a~0~1b")] {
        for (value, series, mark) in [
            (
                r#""bad""#,
                "",
                format!(r#"{{"type":"dot","x":"x","y":"{field}"}}"#),
            ),
            (
                r#""bad""#,
                r#", "series":{"domain":["good"]}"#,
                format!(r#"{{"type":"dot","x":"x","y":"v","series":"{field}"}}"#),
            ),
        ] {
            let src = format!(
                r#"{{"chart":1,"title":"t","x":{{"type":"linear"}},"y":{{"type":"linear"}},"data":[{{"x":0,"v":1,"{field}":{value}}}],"marks":[{mark}]{series}}}"#
            );
            let diagnostics = check_chart(&src, false);
            let error = diagnostics.iter().find(|d| d.code == "E022").unwrap();
            assert!(
                error.message.starts_with(&format!("`/data/0/{escaped}`:")),
                "{}",
                error.message
            );
            assert_eq!(
                &src[error.span.byte_start as usize..error.span.byte_end as usize],
                value
            );
        }
    }
}

#[test]
fn fuel_charges_each_drawn_item_and_mark_once() {
    for (data, marks, required) in [
        (
            r#"[{"a":"x","v":1},{"a":"y","v":2}]"#,
            r#"[{"type":"bar","x":"a","y":"v"}]"#,
            3,
        ),
        (
            r#"[{"a":"x","v":null},{"a":"y","v":null}]"#,
            r#"[{"type":"bar","x":"a","y":"v"}]"#,
            1,
        ),
        (
            r#"[{"a":"x","v":1},{"a":"y","v":2}]"#,
            r#"[{"type":"rule","y":{"value":1}}]"#,
            2,
        ),
        (
            r#"[{"a":"x","v":1},{"a":"y","v":2}]"#,
            r#"[{"type":"bar","x":"a","y":"v"},{"type":"rule","y":{"value":1}}]"#,
            5,
        ),
        (
            r#"[{"a":"x","v":1,"z":null},{"a":"y","v":2,"z":null}]"#,
            r#"[{"type":"bar","x":"a","y":"v"},{"type":"dot","x":"a","y":"z"}]"#,
            4,
        ),
        (
            r#"[{"a":"x","v":1,"label":"one"},{"a":"y","v":2,"label":null}]"#,
            r#"[{"type":"dot","x":"a","y":"v","label":"label"}]"#,
            2,
        ),
        (
            r#"[{"a":"x","v":1},{"a":"y","v":2}]"#,
            r#"[{"type":"line","x":"a","y":"v"}]"#,
            3,
        ),
        // A stacked item costs a second unit for its running sum and total.
        (
            r#"[{"a":"x","v":1,"s":"p"},{"a":"x","v":2,"s":"q"},{"a":"y","v":null,"s":"p"}]"#,
            r#"[{"type":"bar","x":"a","y":"v","series":"s","stack":true,"total":true}]"#,
            5,
        ),
        // A candle is one item, whatever its four values.
        (
            r#"[{"a":"x","v":1},{"a":"y","v":2},{"a":"z","v":null}]"#,
            r#"[{"type":"candlestick","x":"a","open":"v","high":"v","low":"v","close":"v"}]"#,
            3,
        ),
    ] {
        let src = format!(
            r#"{{"chart":1,"title":"t","x":{{"type":"band"}},"y":{{"type":"linear"}},"data":{data},"marks":{marks}}}"#
        );
        let out = render_chart(
            &src,
            &RenderOptions {
                fuel: required,
                ..strict()
            },
        );
        assert_eq!(out.error, None, "{marks}: {:?}", out.diagnostics);
        assert_eq!(out.fuel_used, required, "{marks}");
        let out = render_chart(
            &src,
            &RenderOptions {
                fuel: required - 1,
                ..strict()
            },
        );
        assert!(
            matches!(
                out.error,
                Some(merlion_render::RenderError::TooLarge { what: "fuel" })
            ),
            "{marks}: {:?}",
            out.error
        );
        assert_eq!(out.fuel_used, required - 1);
        assert!(out.svg.is_none());
    }
}

#[test]
fn constant_source_text_is_shared_after_fuel_preflight() {
    use merlion_render::{
        chart::{layout, resolve, spec},
        diag::Diagnostics,
        fuel::Fuel,
    };
    use std::rc::Rc;

    let constant = "a".repeat(4_096);
    let rows = vec![r#"{"v":1}"#; 256].join(",");
    let src = format!(
        r#"{{"chart":1,"title":"t","x":{{"type":"band"}},"y":{{"type":"linear"}},"data":[{rows}],"marks":[{{"type":"dot","x":{{"value":"{constant}"}},"y":"v"}}]}}"#
    );
    let out = render_chart(
        &src,
        &RenderOptions {
            fuel: 0,
            ..strict()
        },
    );
    assert!(matches!(
        out.error,
        Some(merlion_render::RenderError::TooLarge { what: "fuel" })
    ));
    assert_eq!(out.fuel_used, 0);
    let mut diagnostics = Diagnostics::new(true);
    let spec = spec::read(&src, 64, &mut diagnostics).unwrap();
    let mut fuel = Fuel::new(257);
    let resolved = resolve::resolve(&src, &spec, &mut diagnostics, &mut fuel)
        .unwrap()
        .unwrap();
    assert_eq!(fuel.used(), 257);
    let first = &resolved.marks[0].items[0].x.as_ref().unwrap().raw;
    assert_eq!(first.as_ref(), constant);
    assert!(Rc::ptr_eq(first, &resolved.x.categories[0]));
    for item in &resolved.marks[0].items {
        assert!(Rc::ptr_eq(first, &item.x.as_ref().unwrap().raw));
    }
    let geometry = layout::layout(&spec, &resolved, &strict(), &mut diagnostics).unwrap();
    for item in &geometry.marks[0].items {
        let value = &item
            .data
            .iter()
            .find(|(k, _)| *k == "data-merlion-x")
            .unwrap()
            .1;
        assert!(Rc::ptr_eq(first, value));
        assert!(Rc::ptr_eq(first, &item.tip[0]));
    }
}

#[test]
fn repeated_source_text_is_bounded_before_layout_and_serialization() {
    let constant = "a".repeat(4_096);
    let rows = vec![r#"{"v":1}"#; 1_024].join(",");
    let src = format!(
        r#"{{"chart":1,"title":"t","x":{{"type":"band"}},"y":{{"type":"linear"}},"data":[{rows}],"marks":[{{"type":"dot","x":{{"value":"{constant}"}},"y":"v"}}]}}"#
    );
    let out = render_chart(&src, &strict());
    assert!(matches!(
        out.error,
        Some(merlion_render::RenderError::TooLarge { what: "chart text" })
    ));
    assert!(out.svg.is_none());
    assert!(out.outline.is_none());
    assert!(out.diagnostics.iter().any(|d| d.code == "E004"));
    assert!(check_chart(&src, true).iter().any(|d| d.code == "E004"));
}

#[test]
fn adversarial_diagnostics_keep_the_cap_count_and_source_positions() {
    let unknown: Vec<_> = (0..50).map(|i| format!(r#""é{i}":{i}"#)).collect();
    let src = format!(
        r#"{{{},"chart":1,"title":"é😀","x":{{"type":"linear"}},"y":{{"type":"linear"}},"data":[{{"x":0,"v":1}}],"marks":[{{"type":"dot","x":"x","y":"v"}}]}}"#,
        unknown.join(",")
    );
    let mut opts = strict();
    opts.fuel = 0;
    opts.limits.diagnostics = 2;
    let out = render_chart(&src, &opts);
    assert!(out.svg.is_none());
    assert_eq!(out.diagnostics.len(), 2);
    assert_eq!(out.diagnostics[0].code, "E021");
    assert!(out.diagnostics[0].message.starts_with("`/é0`:"));
    assert_eq!(out.diagnostics[1].code, "I034");
    assert!(out.diagnostics[1]
        .message
        .starts_with("49 further diagnostics"));
    for diagnostic in &out.diagnostics {
        let start = diagnostic.span.byte_start as usize;
        assert_eq!(
            diagnostic.span.column as usize,
            src[..start].chars().count() + 1
        );
    }

    let rows = vec![r#"{"x":0,"v":"bad"}"#; 1_000].join(",");
    let src = format!(
        r#"{{"chart":1,"title":"é😀","x":{{"type":"linear"}},"y":{{"type":"linear"}},"data":[{rows}],"marks":[{{"type":"dot","x":"x","y":"v"}}]}}"#
    );
    opts.fuel = 1_001;
    opts.limits.diagnostics = 8;
    let out = render_chart(&src, &opts);
    assert!(out.svg.is_none());
    assert_eq!(out.diagnostics.len(), 8);
    assert_eq!(out.diagnostics[6].code, "E022");
    assert!(out.diagnostics[6].message.starts_with("`/data/6/v`:"));
    assert_eq!(out.diagnostics[7].code, "I034");
    assert!(out.diagnostics[7]
        .message
        .starts_with("993 further diagnostics"));
    for diagnostic in &out.diagnostics {
        let start = diagnostic.span.byte_start as usize;
        assert_eq!(
            diagnostic.span.column as usize,
            src[..start].chars().count() + 1
        );
        assert_eq!(&src[start..diagnostic.span.byte_end as usize], r#""bad""#);
    }
}

/// The rows of a fixture, read with the core's own spec reader.
fn rows(src: &str) -> Vec<merlion_render::chart::spec::Row> {
    let mut diagnostics = merlion_render::Diagnostics::new(true);
    merlion_render::chart::spec::read(src, 64, &mut diagnostics)
        .expect("spec")
        .data
}

fn cell(row: &merlion_render::chart::spec::Row, field: &str) -> String {
    use merlion_render::chart::spec::Cell;
    match row.get(field).map(|c| c.0) {
        Some(Cell::Str(s)) | Some(Cell::Num(s)) => s.clone(),
        _ => String::from("-"),
    }
}

/// `name="value"` inside one element's markup.
fn attr<'a>(markup: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {name}=\"");
    let rest = &markup[markup.find(&key)? + key.len()..];
    rest.split('"').next()
}

fn title(markup: &str) -> &str {
    markup
        .split("<title>")
        .nth(1)
        .and_then(|t| t.split("</title>").next())
        .unwrap_or("")
}

fn fixture(name: &str) -> &'static str {
    FIXTURES.iter().find(|(n, _)| *n == name).unwrap().1
}

/// A stacked segment's attributes, tooltip and outline line carry its own value as
/// written, never the running total it ends at.
#[test]
fn stacked_segments_carry_their_own_values() {
    let src = fixture("stacked-bars");
    let out = render_chart(src, &strict());
    assert_eq!(out.error, None, "{:?}", out.diagnostics);
    let svg = out.svg.unwrap();
    let rows = rows(src);
    let items: Vec<_> = svg
        .split("<g class=\"merlion-chart-item ")
        .skip(1)
        .map(|g| g.split("</g>").next().unwrap())
        .collect();
    assert_eq!(items.len(), rows.len());
    for item in items {
        let row: usize = attr(item, "data-merlion-row").unwrap().parse().unwrap();
        let (team, hours, activity) = (
            cell(&rows[row], "team"),
            cell(&rows[row], "hours"),
            cell(&rows[row], "activity"),
        );
        assert_eq!(attr(item, "data-merlion-x"), Some(hours.as_str()));
        assert_eq!(attr(item, "data-merlion-y"), Some(team.as_str()));
        assert_eq!(attr(item, "data-merlion-series"), Some(activity.as_str()));
        assert_eq!(title(item), format!("{activity}: {hours}, {team}"));
    }
    let outline = out.outline.unwrap();
    assert!(outline.contains("team | hours | activity"), "{outline}");
    for row in &rows {
        let line = format!(
            "{} | {} | {}",
            cell(row, "team"),
            cell(row, "hours"),
            cell(row, "activity")
        );
        assert!(outline.lines().any(|l| l == line), "{line}");
    }
    // Totals are exact sums at the mark's widest written precision.
    assert!(
        outline.ends_with(
            "team | total\nPlatform | 95.25\nPayments | 95.50\nMobile | 78.00\nData | 62.25"
        ),
        "{outline}"
    );
    for total in ["95.25", "95.50", "78.00", "62.25"] {
        assert!(svg.contains(&format!(">{total}</tspan>")), "{total}");
    }
    // A running total never appears as an item value: Platform's Design + Build ends at
    // 60.5, Test at 76.75.
    for running in ["60.5", "76.75"] {
        assert!(!svg.contains(&format!("=\"{running}\"")), "{running}");
        assert!(!svg.contains(&format!(": {running},")), "{running}");
    }
    assert!(svg.contains("<desc id=\"") && svg.contains(">stacked bar chart, "));
}

#[test]
fn stacked_area_points_carry_their_own_values() {
    let src = fixture("stacked-area");
    let out = render_chart(src, &strict());
    assert_eq!(out.error, None, "{:?}", out.diagnostics);
    let svg = out.svg.unwrap();
    let rows = rows(src);
    assert_eq!(svg.matches("class=\"merlion-chart-layer\"").count(), 6);
    assert_eq!(svg.matches("data-merlion-points=\"37\"").count(), 7);
    assert!(svg.contains("stroke-dasharray=\"5 3\""));
    assert!(svg.contains(".merlion-chart-layer"));
    let points: Vec<_> = svg
        .split("<g class=\"merlion-chart-point\"")
        .skip(1)
        .map(|p| p.split("</g>").next().unwrap())
        .collect();
    assert_eq!(points.len(), 6 * 37 + 37);
    for point in points {
        let row: usize = attr(point, "data-merlion-row").unwrap().parse().unwrap();
        let value = match rows[row].get("cost") {
            Some(_) => cell(&rows[row], "cost"),
            None => cell(&rows[row], "budget"),
        };
        assert_eq!(attr(point, "data-merlion-y"), Some(value.as_str()));
        assert!(title(point).ends_with(&format!(", {value}")), "{point}");
    }
    let outline = out.outline.unwrap();
    assert!(
        outline.contains("\n2026-01 | 46.5 | Rent | - | -\n"),
        "{outline}"
    );
}

/// Segments of one stack touch at exact sums, 2 px apart, and only the outermost segment
/// on each side of zero has a rounded end.
#[test]
fn stack_geometry_follows_series_order_and_signs() {
    use merlion_render::chart::{layout, resolve, spec};
    for (name, horizontal) in [("stacked-bars", true), ("stacked-signs", false)] {
        let src = fixture(name);
        let mut diagnostics = merlion_render::Diagnostics::new(true);
        let spec = spec::read(src, 64, &mut diagnostics).unwrap();
        let mut fuel = merlion_render::fuel::Fuel::new(u64::MAX);
        let resolved = resolve::resolve(src, &spec, &mut diagnostics, &mut fuel)
            .unwrap()
            .unwrap();
        let geometry = layout::layout(&spec, &resolved, &strict(), &mut diagnostics).unwrap();
        let mark = &geometry.marks[0];
        // The zero line runs across the value axis: (x1, y1, x2, y2).
        let (zx, zy, _, _) = geometry.zero.unwrap();
        let zero = if horizontal { zx } else { zy };
        let categories = if horizontal {
            &resolved.y.categories
        } else {
            &resolved.x.categories
        };
        for (c, category) in categories.iter().enumerate() {
            for positive in [true, false] {
                // This category's segments on one side of zero, in series order.
                let mut segments: Vec<_> = resolved.marks[0]
                    .items
                    .iter()
                    .zip(&mark.items)
                    .filter(|(it, _)| {
                        let key = if horizontal { &it.y } else { &it.x };
                        let value = if horizontal { &it.x } else { &it.y };
                        key.as_ref().unwrap().raw == *category
                            && (value.as_ref().unwrap().pos.num() >= 0.0) == positive
                    })
                    .collect();
                segments.sort_by_key(|(it, _)| it.series);
                // (near end, far end, rounded) in px, outward from zero.
                let ends: Vec<(f64, f64, bool)> = segments
                    .iter()
                    .map(|(_, g)| {
                        let layout::Shape::Bar { rect, round, .. } = g.shape else {
                            panic!("bar")
                        };
                        let (near, far) = match (horizontal, positive) {
                            (true, true) => (rect.x, rect.x + rect.w),
                            (true, false) => (rect.x + rect.w, rect.x),
                            (false, true) => (rect.y + rect.h, rect.y),
                            (false, false) => (rect.y, rect.y + rect.h),
                        };
                        (near, far, round)
                    })
                    .collect();
                let Some(first) = ends.first() else { continue };
                assert!(
                    (first.0 - zero).abs() < 1e-9,
                    "{name} {category}: {first:?}"
                );
                for w in ends.windows(2) {
                    assert!(
                        ((w[1].0 - w[0].1).abs() - 2.0).abs() < 1e-9,
                        "{name} {category}: {w:?}"
                    );
                    assert!(!w[0].2, "{name} {category}: inner segment rounded");
                }
                assert!(
                    ends.last().unwrap().2,
                    "{name} {category}: outer end square"
                );
                let total = &resolved.marks[0].totals[c];
                assert_eq!(total.category, c);
                if total.negative != positive {
                    let label = &mark.totals[c];
                    let far = ends.last().unwrap().1;
                    let (w, h) = (label.label.width / 2.0, label.label.height / 2.0);
                    let clearance = match (horizontal, positive) {
                        (true, true) => label.x - w - far,
                        (true, false) => far - (label.x + w),
                        (false, true) => far - (label.y + h),
                        (false, false) => label.y - h - far,
                    };
                    assert!(
                        clearance > 0.0,
                        "{name} {category}: total overlaps its stack"
                    );
                }
            }
        }
    }
    let signs = render_chart(fixture("stacked-signs"), &strict());
    let outline = signs.outline.unwrap();
    assert!(
        outline.ends_with("quarter | total\nQ1 | 1.35\nQ2 | 0.90\nQ3 | -2.30\nQ4 | 2.70"),
        "{outline}"
    );
}

/// Stacks follow `series.domain`, sum exactly against an authored bound, and widen a
/// computed domain to their extent.
#[test]
fn stacks_sum_exactly_in_series_order() {
    let src = r#"{"chart":1,"title":"t","x":{"type":"band"},"y":{"type":"linear","domain":["0","0.3"]},
        "data":[{"a":"x","s":"B","v":"0.2"},{"a":"x","s":"A","v":"0.1"}],"series":{"domain":["A","B"]},
        "marks":[{"type":"bar","x":"a","y":"v","series":"s","stack":true,"total":true}]}"#;
    let out = render_chart(src, &strict());
    assert_eq!(out.error, None, "{:?}", out.diagnostics);
    assert!(out.outline.unwrap().ends_with("a | total\nx | 0.3"));
    let mut diagnostics = merlion_render::Diagnostics::new(true);
    let spec = merlion_render::chart::spec::read(src, 64, &mut diagnostics).unwrap();
    let mut fuel = merlion_render::fuel::Fuel::new(u64::MAX);
    let resolved = merlion_render::chart::resolve::resolve(src, &spec, &mut diagnostics, &mut fuel)
        .unwrap()
        .unwrap();
    let items = &resolved.marks[0].items;
    let segment = |row: usize| {
        items
            .iter()
            .find(|i| i.row == Some(row))
            .unwrap()
            .segment
            .unwrap()
    };
    assert_eq!((segment(1).start, segment(1).end), (0.0, 0.1));
    assert_eq!((segment(0).start, segment(0).end), (0.1, 0.3));
    assert_ne!(0.1 + 0.2, 0.3);

    let src = r#"{"chart":1,"title":"t","x":{"type":"band"},"y":{"type":"linear"},
        "data":[{"a":"x","s":"p","v":6},{"a":"x","s":"q","v":5},{"a":"y","s":"p","v":0},{"a":"y","s":"q","v":-3}],
        "marks":[{"type":"bar","x":"a","y":"v","series":"s","stack":true,"total":true}]}"#;
    let out = render_chart(src, &strict());
    assert_eq!(out.error, None, "{:?}", out.diagnostics);
    assert!(out.outline.unwrap().ends_with("a | total\nx | 11\ny | -3"));
    // A computed domain spans the stacks, so neither end is clamped to the plot edge.
    let mut diagnostics = merlion_render::Diagnostics::new(true);
    let spec = merlion_render::chart::spec::read(src, 64, &mut diagnostics).unwrap();
    let mut fuel = merlion_render::fuel::Fuel::new(u64::MAX);
    let resolved = merlion_render::chart::resolve::resolve(src, &spec, &mut diagnostics, &mut fuel)
        .unwrap()
        .unwrap();
    let geometry =
        merlion_render::chart::layout::layout(&spec, &resolved, &strict(), &mut diagnostics)
            .unwrap();
    let tick = |v: &str| geometry.y_ticks.iter().find(|t| t.value == v).unwrap().pos;
    let per_unit = (tick("0") - tick("10")) / 10.0;
    let at = |v: f64| tick("0") - v * per_unit;
    let rects: Vec<_> = geometry.marks[0]
        .items
        .iter()
        .map(|g| match g.shape {
            merlion_render::chart::layout::Shape::Bar { rect, .. } => rect,
            _ => panic!("bar"),
        })
        .collect();
    let plot = geometry.plot;
    assert!((rects[1].y - at(11.0)).abs() < 1e-9 && rects[1].y > plot.y);
    let bottom = rects[3].y + rects[3].h;
    assert!((bottom - at(-3.0)).abs() < 1e-9 && bottom < plot.y + plot.h);
}

#[test]
fn stack_keys_treat_signed_zeros_as_equal() {
    for (a, b) in [("0", "-0"), ("-0", "0")] {
        let src = format!(
            r#"{{"chart":1,"title":"t","x":{{"type":"linear"}},"y":{{"type":"linear"}},
            "series":{{"domain":["A","B"]}},
            "data":[{{"x":{b},"s":"B","v":2}},{{"x":{a},"s":"A","v":1}},
                    {{"x":1,"s":"A","v":1}},{{"x":1,"s":"B","v":2}}],
            "marks":[{{"type":"area","x":"x","y":"v","series":"s","stack":true}}]}}"#
        );
        let out = render_chart(&src, &strict());
        assert_eq!(out.error, None, "{:?}", out.diagnostics);
        let mut diagnostics = merlion_render::Diagnostics::new(true);
        let spec = merlion_render::chart::spec::read(&src, 64, &mut diagnostics).unwrap();
        let mut fuel = merlion_render::fuel::Fuel::new(u64::MAX);
        let resolved =
            merlion_render::chart::resolve::resolve(&src, &spec, &mut diagnostics, &mut fuel)
                .unwrap()
                .unwrap();
        for (row, expected) in [
            (0, (1.0, 3.0)),
            (1, (0.0, 1.0)),
            (2, (0.0, 1.0)),
            (3, (1.0, 3.0)),
        ] {
            let segment = resolved.marks[0]
                .items
                .iter()
                .find(|item| item.row == Some(row))
                .unwrap()
                .segment
                .unwrap();
            assert_eq!(
                (segment.start, segment.end),
                expected,
                "row {row}, A={a}, B={b}"
            );
        }
    }
}

#[test]
fn stack_keys_reject_duplicate_series_across_signed_zeros() {
    let src = r#"{"chart":1,"title":"t","x":{"type":"linear"},"y":{"type":"linear"},
        "series":{"domain":["A","B"]},
        "data":[{"x":-0,"s":"A","v":1},{"x":-0,"s":"B","v":2},
                {"x":0,"s":"A","v":1},{"x":0,"s":"B","v":2}],
        "marks":[{"type":"area","x":"x","y":"v","series":"s","stack":true}]}"#;
    let errors: Vec<_> = check_chart(src, false)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert_eq!(errors.len(), 2, "{errors:?}");
    for series in ["A", "B"] {
        assert!(errors.iter().any(|d| d.code == "E022"
            && d.message
                .contains(&format!("series \"{series}\" already has a value"))));
    }
    assert!(render_chart(src, &strict()).svg.is_none());
}

#[test]
fn stack_diagnostics_include_errors_from_later_marks() {
    let src = r#"{"chart":1,"title":"t","x":{"type":"band"},"y":{"type":"linear"},
        "data":[{"a":"x","s1":"A","s2":"A","v":1e308},{"a":"x","s1":"A","s2":"B","v":1e308}],
        "marks":[{"type":"bar","x":"a","y":"v","series":"s1","stack":true},
                 {"type":"bar","x":"a","y":"v","series":"s2","stack":true}]}"#;
    let errors: Vec<_> = check_chart(src, false)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert!(errors.iter().all(|d| d.code == "E022"));
    assert!(errors
        .iter()
        .any(|d| d.message.contains("already has a value") && d.message.contains("`/marks/0`")));
    assert!(errors.iter().any(|d| d.message.starts_with("`/marks/1`")
        && d.message.contains("sums past the binary64 range")));
}

#[test]
fn stack_diagnostics_include_non_stacked_domain_errors() {
    let src = r#"{"chart":1,"title":"t","x":{"type":"band"},"y":{"type":"linear","domain":[0,5]},
        "data":[{"a":"x","s":"A","v":1},{"a":"x","s":"A","v":2}],
        "marks":[{"type":"bar","x":"a","y":"v","series":"s","stack":true},
                 {"type":"rule","y":{"value":7}}]}"#;
    let errors: Vec<_> = check_chart(src, false)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert!(errors.iter().all(|d| d.code == "E022"));
    assert!(errors
        .iter()
        .any(|d| d.message.contains("already has a value")));
    assert!(errors
        .iter()
        .any(|d| d.message == "`/marks/1`: 7 lies outside `/y/domain`"));
}

#[test]
fn area_total_without_stack_has_one_error() {
    let src = r#"{"chart":1,"title":"t","x":{"type":"linear"},"y":{"type":"linear"},
        "data":[{"a":1,"v":2}],"marks":[{"type":"area","x":"a","y":"v","total":true}]}"#;
    let errors: Vec<_> = check_chart(src, false)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].code, "E021");
    assert!(errors[0]
        .message
        .starts_with("`/marks/0/total`: does not apply"));
}

/// Each invalid fixture fails with its code and JSON path, and draws nothing.
#[test]
fn stacking_errors_name_their_json_path() {
    for (src, code, path) in [
        (
            include_str!("fixtures/chart/invalid/stack-without-series.json"),
            "E021",
            "`/marks/0/stack`: stacking needs `series`",
        ),
        (
            include_str!("fixtures/chart/invalid/stack-area-y2.json"),
            "E021",
            "`/marks/0/stack`: an area with `y2`",
        ),
        (
            include_str!("fixtures/chart/invalid/stack-line.json"),
            "E021",
            "`/marks/0/stack`: does not apply to a line mark",
        ),
        (
            include_str!("fixtures/chart/invalid/total-without-stack.json"),
            "E021",
            "`/marks/0/total`: needs `stack: true`",
        ),
        (
            include_str!("fixtures/chart/invalid/total-area.json"),
            "E021",
            "`/marks/0/total`: does not apply",
        ),
        (
            include_str!("fixtures/chart/invalid/stack-bar-label.json"),
            "E021",
            "`/marks/0/label`: a stacked bar does not take `label`",
        ),
        (
            include_str!("fixtures/chart/invalid/stack-area-missing-point.json"),
            "E022",
            "`/marks/0`: a stacked area needs a value for every series at every x; series \"Wind\" has none at \"2026-03\"",
        ),
        (
            include_str!("fixtures/chart/invalid/stack-duplicate.json"),
            "E022",
            "`/data/2`: series \"Solar\" already has a value at \"North\"",
        ),
        (
            include_str!("fixtures/chart/invalid/stack-outside-domain.json"),
            "E022",
            "`/marks/0`: the stack at \"North\" reaches 10.75 with series \"Wind\", outside `/y/domain`",
        ),
        (
            include_str!("fixtures/chart/invalid/stack-overflow.json"),
            "E022",
            "`/marks/0`: the stack at \"North\" sums past the binary64 range",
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
        assert!(render_chart(src, &strict()).svg.is_none(), "{path}");
    }
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Every fixture renders to the bytes recorded in `fixtures/chart-digests.txt`: FNV-1a 64
/// of the SVG with `data-merlion-version` blanked, and of the outline, under default
/// options. `packages/merlion-wasm/test/glue.test.mjs` checks the WASM build against the
/// same file, so native and WASM output are byte-identical. Run with `MERLION_BLESS=1`
/// to rewrite it after an intended change, and read the diff before committing it.
#[test]
fn chart_fixtures_render_the_recorded_bytes() {
    const DIGESTS: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/chart-digests.txt"
    );
    let mut fresh = String::new();
    for (name, src) in FIXTURES {
        let out = render_chart(src, &RenderOptions::default());
        let svg = out.svg.expect("svg");
        let key = "data-merlion-version=\"";
        let i = svg.find(key).unwrap() + key.len();
        let end = i + svg[i..].find('"').unwrap();
        let blanked = format!("{}{}", &svg[..i], &svg[end..]);
        fresh.push_str(&format!(
            "{name}.json {:016x} {:016x}\n",
            fnv1a64(blanked.as_bytes()),
            fnv1a64(out.outline.unwrap().as_bytes())
        ));
    }
    if std::env::var_os("MERLION_BLESS").is_some() {
        std::fs::write(DIGESTS, &fresh).expect("write digests");
        return;
    }
    let recorded = std::fs::read_to_string(DIGESTS).expect("read digests");
    assert_eq!(
        recorded, fresh,
        "chart output changed; rerun with MERLION_BLESS=1 when the change is intended"
    );
}

/// A total's printed length is checked against the drawn text limit before it is built.
#[test]
fn stack_totals_count_toward_the_text_limit() {
    let src = r#"{"chart":1,"title":"t","x":{"type":"band"},"y":{"type":"linear"},
        "data":[{"a":"x","s":"p","v":1},{"a":"x","s":"q","v":0e-99999999}],
        "marks":[{"type":"bar","x":"a","y":"v","series":"s","stack":true,"total":true}]}"#;
    let out = render_chart(src, &strict());
    assert!(matches!(
        out.error,
        Some(merlion_render::RenderError::TooLarge { what: "chart text" })
    ));
    assert!(out.svg.is_none());
    assert!(check_chart(src, true).iter().any(|d| d.code == "E004"));
    // Without `total` nothing is printed, so the same values stack and draw.
    let quiet = src.replace(r#","total":true"#, "");
    assert_eq!(render_chart(&quiet, &strict()).error, None);
}

/// The root's attributes as numbers: `data-merlion-plot` and, on a linear `x`,
/// `data-merlion-x-domain`.
fn numbers(svg: &str, name: &str) -> Vec<f64> {
    let root = &svg[..svg.find('>').unwrap()];
    attr(root, name)
        .unwrap_or_else(|| panic!("{name} on the root"))
        .split(' ')
        .map(|v| v.parse::<f64>().unwrap())
        .collect()
}

/// The chart root names its plot box, its axis types and a continuous `x` domain, and
/// every item sits where that box and domain put it (specs/chart.md#svg).
#[test]
fn the_root_carries_the_plot_box_axes_and_x_domain() {
    // An arc chart has no axes; `chart_arc.rs` checks its root. A faceted chart's panels
    // carry the plot boxes; `chart_facet.rs` checks them.
    for (name, src) in FIXTURES
        .into_iter()
        .filter(|(n, _)| !n.starts_with("arc-") && !n.starts_with("facet-"))
    {
        let svg = render_chart(src, &strict()).svg.unwrap();
        let root = &svg[..svg.find('>').unwrap()];
        let plot = numbers(&svg, "data-merlion-plot");
        let view: Vec<f64> = attr(root, "viewBox")
            .unwrap()
            .split(' ')
            .map(|v| v.parse().unwrap())
            .collect();
        assert_eq!(plot.len(), 4, "{name}");
        assert!(plot[2] > 0.0 && plot[3] > 0.0, "{name}: {plot:?}");
        assert!(
            plot[0] >= 0.0 && plot[0] + plot[2] <= view[2] + 0.01,
            "{name}: {plot:?}"
        );
        assert!(
            plot[1] >= 0.0 && plot[1] + plot[3] <= view[3] + 0.01,
            "{name}: {plot:?}"
        );
        let axes = attr(root, "data-merlion-axes").unwrap();
        let x_band = axes.starts_with("band ");
        assert!(
            [
                "band linear",
                "linear band",
                "time linear",
                "linear linear",
                "time band",
                "band time",
                "linear time",
                "time log",
                "log log",
                "log linear",
                "log band",
                "band band"
            ]
            .contains(&axes),
            "{name}: {axes}"
        );
        assert_eq!(
            attr(root, "data-merlion-x-domain").is_some(),
            !x_band,
            "{name}"
        );
        // A grid line from a `y` tick spans the plot's width exactly.
        for line in svg.split("<line class=\"merlion-chart-grid\"").skip(1) {
            let n = |k: &str| attr(line, k).unwrap().parse::<f64>().unwrap();
            if n("y1") == n("y2") {
                assert!(
                    (n("x1") - plot[0]).abs() < 0.011
                        && (n("x2") - plot[0] - plot[2]).abs() < 0.011,
                    "{name}"
                );
            } else {
                assert!(
                    (n("y1") - plot[1]).abs() < 0.011
                        && (n("y2") - plot[1] - plot[3]).abs() < 0.011,
                    "{name}"
                );
            }
        }
    }
    // Dots on a linear `x`: the domain maps each value to its circle's centre.
    let svg = render_chart(fixture("dumbbell"), &strict()).svg.unwrap();
    let [x, _, w, _] = numbers(&svg, "data-merlion-plot")[..] else {
        unreachable!()
    };
    let [d0, d1] = numbers(&svg, "data-merlion-x-domain")[..] else {
        unreachable!()
    };
    assert_eq!((d0, d1), (40.0, 85.0));
    let mut dots = 0;
    for item in svg
        .split("<g class=\"merlion-chart-item merlion-chart-s")
        .skip(1)
    {
        let Some(cx) = item.split("<circle").nth(1).and_then(|c| attr(c, "cx")) else {
            continue;
        };
        let v: f64 = attr(item, "data-merlion-x").unwrap().parse().unwrap();
        let at = x + (v - d0) / (d1 - d0) * w;
        assert!(
            (cx.parse::<f64>().unwrap() - at).abs() < 0.011,
            "{v}: {cx} vs {at}"
        );
        dots += 1;
    }
    assert!(dots > 0);
    // Dots on a log `x`: the domain maps log10 of each value to its circle's centre.
    let svg = render_chart(fixture("log-scatter"), &strict()).svg.unwrap();
    let [x, _, w, _] = numbers(&svg, "data-merlion-plot")[..] else {
        unreachable!()
    };
    let [d0, d1] = numbers(&svg, "data-merlion-x-domain")[..] else {
        unreachable!()
    };
    assert_eq!((d0, d1), (10.0, 10_000_000.0));
    let mut dots = 0;
    for item in svg
        .split("<g class=\"merlion-chart-item merlion-chart-s")
        .skip(1)
    {
        let Some(cx) = item.split("<circle").nth(1).and_then(|c| attr(c, "cx")) else {
            continue;
        };
        let v: f64 = attr(item, "data-merlion-x").unwrap().parse().unwrap();
        let at = x + (v.log10() - d0.log10()) / (d1.log10() - d0.log10()) * w;
        assert!(
            (cx.parse::<f64>().unwrap() - at).abs() < 0.011,
            "{v}: {cx} vs {at}"
        );
        dots += 1;
    }
    assert_eq!(dots, 7);
    let time = render_chart(fixture("time-lines"), &strict()).svg.unwrap();
    assert!(time.contains(" data-merlion-axes=\"time linear\" data-merlion-x-domain=\"2026-11-09T00:00:00Z 2026-11-23T00:00:00Z\""));
    let bars = render_chart(fixture("grouped-bars"), &strict())
        .svg
        .unwrap();
    assert!(!bars[..bars.find('>').unwrap()].contains("data-merlion-x-domain"));
}

/// A linear domain prints as the shortest decimal that reads back exactly; a single
/// instant widens to ±1 day and prints as whole seconds.
#[test]
fn x_domains_print_exactly() {
    let linear = r#"{"chart":1,"title":"t","x":{"type":"linear","domain":[0.1,0.3]},"y":{"type":"linear"},
        "data":[{"a":0.2,"v":1}],"marks":[{"type":"dot","x":"a","y":"v"}]}"#;
    let svg = render_chart(linear, &strict()).svg.unwrap();
    assert_eq!(attr(&svg, "data-merlion-x-domain"), Some("0.1 0.3"));
    // A log domain prints in data units: authored ends as read, computed ends as powers of ten.
    for (x, values, domain) in [
        (
            r#"{"type":"log","domain":[1e-3,1e9]}"#,
            "0.2",
            "0.001 1000000000",
        ),
        (
            r#"{"type":"log","domain":["0.0020",5e2]}"#,
            "0.2",
            "0.002 500",
        ),
        (r#"{"type":"log"}"#, r#""3","v":1},{"a":"400""#, "1 1000"),
        (r#"{"type":"log"}"#, r#""0.002""#, "0.001 0.01"),
    ] {
        let src = format!(
            r#"{{"chart":1,"title":"t","x":{x},"y":{{"type":"linear"}},"data":[{{"a":{values},"v":1}}],"marks":[{{"type":"dot","x":"a","y":"v"}}]}}"#
        );
        let out = render_chart(&src, &strict());
        assert_eq!(out.error, None, "{src}: {:?}", out.diagnostics);
        assert_eq!(
            attr(&out.svg.unwrap(), "data-merlion-x-domain"),
            Some(domain),
            "{x}"
        );
    }
    let instant = r#"{"chart":1,"title":"t","x":{"type":"time"},"y":{"type":"linear"},
        "data":[{"t":"2026-03-01T12:30:15Z","v":1}],"marks":[{"type":"dot","x":"t","y":"v"}]}"#;
    let svg = render_chart(instant, &strict()).svg.unwrap();
    assert_eq!(
        attr(&svg, "data-merlion-x-domain"),
        Some("2026-02-28T12:30:15Z 2026-03-02T12:30:15Z")
    );
}

/// An item label names its item's series, so hiding a series in the viewer hides its
/// labels (specs/chart-interaction.md#legend); a label without a series names none.
#[test]
fn item_labels_name_their_series() {
    let svg = render_chart(fixture("grouped-bars"), &strict())
        .svg
        .unwrap();
    let labels: Vec<&str> = svg
        .split("<text class=\"merlion-chart-label ")
        .skip(1)
        .collect();
    assert!(!labels.is_empty());
    for l in &labels {
        let head = &l[..l.find('>').unwrap()];
        assert!(
            ["Plan", "Actual"].contains(&attr(head, "data-merlion-series").unwrap()),
            "{head}"
        );
    }
    let plain = render_chart(fixture("ranked-bars"), &strict()).svg.unwrap();
    let labels = plain.split("<text class=\"merlion-chart-label ").skip(1);
    assert!(labels
        .map(|l| &l[..l.find('>').unwrap()])
        .all(|h| !h.contains("data-merlion-series")));
}

/// A candlestick's resolved values and geometry.
fn candles(
    src: &str,
) -> (
    merlion_render::chart::resolve::Resolved,
    merlion_render::chart::layout::ChartGeometry,
) {
    use merlion_render::chart::{layout, resolve, spec};
    let mut diagnostics = merlion_render::Diagnostics::new(true);
    let spec = spec::read(src, 64, &mut diagnostics).expect("spec");
    let mut fuel = merlion_render::fuel::Fuel::new(u64::MAX);
    let resolved = resolve::resolve(src, &spec, &mut diagnostics, &mut fuel)
        .unwrap()
        .expect("resolved");
    let geometry = layout::layout(&spec, &resolved, &strict(), &mut diagnostics).unwrap();
    (resolved, geometry)
}

/// The pixel position of a value on the linear `y` axis, from two of its ticks.
fn y_at(geometry: &merlion_render::chart::layout::ChartGeometry, v: f64) -> f64 {
    let ticks = &geometry.y_ticks;
    let (a, b) = (&ticks[0], &ticks[ticks.len() - 1]);
    let (va, vb): (f64, f64) = (a.value.parse().unwrap(), b.value.parse().unwrap());
    a.pos + (v - va) * (b.pos - a.pos) / (vb - va)
}

/// The wick runs from low to high and the body from open to close on the `y` scale; the
/// body takes 60% of the spacing between candles, from 1 to 12 px.
#[test]
fn candle_geometry_follows_the_y_scale_and_the_spacing() {
    use merlion_render::chart::layout::Shape;
    for name in ["candles-time", "candles-band"] {
        let (resolved, geometry) = candles(fixture(name));
        let mark = geometry
            .marks
            .iter()
            .find(|m| m.kind == merlion_render::chart::spec::MarkType::Candlestick)
            .unwrap();
        let items = &resolved.marks[mark.index].items;
        assert_eq!(items.len(), mark.items.len(), "{name}");
        for (it, g) in items.iter().zip(&mark.items) {
            let c = it.ohlc.as_deref().unwrap();
            let v = |v: &merlion_render::chart::resolve::Val| v.raw.parse::<f64>().unwrap();
            let Shape::Candle {
                x,
                high,
                low,
                body,
                rising,
            } = g.shape
            else {
                panic!("{name}: candle")
            };
            let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
            assert!(near(high, y_at(&geometry, v(&c.high))), "{name}");
            assert!(near(low, y_at(&geometry, v(&c.low))), "{name}");
            assert!(near(body.x + body.w / 2.0, x), "{name}");
            assert_eq!(rising, v(&c.close) >= v(&c.open), "{name}");
            let (top, bottom) = (
                y_at(&geometry, v(&c.open).max(v(&c.close))),
                y_at(&geometry, v(&c.open).min(v(&c.close))),
            );
            if bottom - top < 1.0 {
                // A doji draws a 1 px body line centred on its value.
                assert!(near(body.h, 1.0) && near(body.y + 0.5, (top + bottom) / 2.0));
            } else {
                assert!(near(body.y, top) && near(body.y + body.h, bottom), "{name}");
            }
            assert!(high <= body.y && low >= body.y + body.h, "{name}");
        }
    }
    // The body width: 60% of the category step or of the closest two instants, 1 to 12 px.
    let body_width = |src: &str| {
        let (_, geometry) = candles(src);
        let widths: Vec<f64> = geometry.marks[0]
            .items
            .iter()
            .map(|g| match g.shape {
                Shape::Candle { body, .. } => body.w,
                _ => panic!("candle"),
            })
            .collect();
        assert!(widths.windows(2).all(|w| w[0] == w[1]));
        (widths[0], geometry.plot.w)
    };
    let spec = |x: &str, rows: Vec<String>| {
        format!(
            r#"{{"chart":1,"title":"t","x":{x},"y":{{"type":"linear"}},"data":[{}],
            "marks":[{{"type":"candlestick","x":"d","open":"o","high":"h","low":"l","close":"c"}}]}}"#,
            rows.join(",")
        )
    };
    let row = |d: String| format!(r#"{{"d":"{d}","o":"2","h":"3","l":"1","c":"2.5"}}"#);
    let band = spec(
        r#"{"type":"band"}"#,
        (0..40).map(|i| row(format!("c{i}"))).collect(),
    );
    let (w, plot_w) = body_width(&band);
    assert!((w - 0.6 * plot_w / 40.0).abs() < 1e-9 && w < 12.0, "{w}");
    // 100 days a day apart, with one two-day gap: the closest instants set the spacing, and
    // the axis extends half a day beyond the first and last, so 101 days span the plot.
    let days: Vec<String> = (1..=100)
        .map(|i| {
            let n: u32 = if i > 50 { i + 1 } else { i };
            let (m, d) = if n <= 31 {
                (1, n)
            } else if n <= 59 {
                (2, n - 31)
            } else if n <= 90 {
                (3, n - 59)
            } else {
                (4, n - 90)
            };
            row(format!("2026-{m:02}-{d:02}"))
        })
        .collect();
    let (w, plot_w) = body_width(&spec(r#"{"type":"time"}"#, days));
    assert!((w - 0.6 * plot_w / 101.0).abs() < 1e-9 && w < 12.0, "{w}");
    let (w, _) = body_width(&spec(r#"{"type":"time"}"#, vec![row("2026-03-02".into())]));
    assert_eq!(w, 12.0);
    let wide = spec(
        r#"{"type":"band"}"#,
        (0..3).map(|i| row(format!("c{i}"))).collect(),
    );
    assert_eq!(body_width(&wide).0, 12.0);
}

/// One item, tooltip and outline line per row, each value as written; the direction is
/// in the class, the body's fill and the values, never in colour alone.
#[test]
fn candles_carry_their_values_and_direction() {
    let src = fixture("candles-band");
    let out = render_chart(src, &strict());
    assert_eq!(out.error, None, "{:?}", out.diagnostics);
    // Week 5 has no close: the row is not drawn, and one I041 counts it.
    let skipped: Vec<_> = out
        .diagnostics
        .iter()
        .filter(|d| d.code == "I041")
        .collect();
    assert_eq!(skipped.len(), 1);
    assert!(skipped[0].message.contains("1 of 6 rows"), "{skipped:?}");
    let svg = out.svg.unwrap();
    let rows = rows(src);
    let items: Vec<_> = svg
        .split("<g class=\"merlion-chart-item ")
        .skip(1)
        .map(|g| g.split("</g>").next().unwrap())
        .collect();
    assert_eq!(items.len(), 5);
    for item in &items {
        let row: usize = attr(item, "data-merlion-row").unwrap().parse().unwrap();
        let [week, o, h, l, c] = ["week", "o", "h", "l", "c"].map(|f| cell(&rows[row], f));
        assert_eq!(attr(item, "data-merlion-x"), Some(week.as_str()));
        assert_eq!(attr(item, "data-merlion-open"), Some(o.as_str()));
        assert_eq!(attr(item, "data-merlion-high"), Some(h.as_str()));
        assert_eq!(attr(item, "data-merlion-low"), Some(l.as_str()));
        assert_eq!(attr(item, "data-merlion-close"), Some(c.as_str()));
        assert!(attr(item, "data-merlion-series").is_none());
        assert_eq!(
            title(item),
            format!("{week} | open {o} | high {h} | low {l} | close {c}")
        );
        let rising = c.parse::<f64>().unwrap() >= o.parse::<f64>().unwrap();
        let (class, colour, body) = if rising {
            ("merlion-chart-up", "#1a7f37", "merlion-chart-hollow")
        } else {
            ("merlion-chart-down", "#cf222e", "merlion-chart-solid")
        };
        assert!(item.starts_with(class), "{item}");
        assert_eq!(attr(item, "color"), Some(colour));
        let rect = &item[item.find("<rect").unwrap()..];
        assert_eq!(attr(rect, "class"), Some(body));
        assert_eq!(attr(rect, "stroke"), Some(colour));
        assert_eq!(
            attr(rect, "fill"),
            Some(if rising { "#ffffff" } else { colour })
        );
    }
    // The doji closes at "48.250" on an open of "48.25": equal as written, so rising.
    let doji = items
        .iter()
        .find(|i| attr(i, "data-merlion-close") == Some("48.250"))
        .unwrap();
    assert!(doji.starts_with("merlion-chart-up"));
    for rule in [
        ".merlion-chart-up{color:var(--merlion-ok, #1a7f37);}",
        ".merlion-chart-down{color:var(--merlion-danger, #cf222e);}",
        ".merlion-chart-hollow{fill:var(--merlion-bg, #ffffff);stroke:currentColor;}",
    ] {
        assert!(svg.contains(rule), "{rule}");
    }
    assert!(!render_chart(fixture("ranges"), &strict())
        .svg
        .unwrap()
        .contains("merlion-chart-up"));
    let outline = out.outline.unwrap();
    for line in [
        "week | o | h | l | c | change",
        "Week 1 | open 48.0 | high 52.5 | low 46.25 | close 51.75 | +3.75",
        "Week 3 | open 48.25 | high 50.0 | low 45.0 | close 48.250 | 0.00",
        "Week 5 | open 54.5 | high 56.0 | low 50.75 | close - | -",
    ] {
        assert!(outline.lines().any(|l| l == line), "{line}\n{outline}");
    }
    // A label sits above its wick.
    let (_, geometry) = candles(src);
    for g in &geometry.marks[0].items {
        let (merlion_render::chart::layout::Shape::Candle { high, .. }, Some(label)) =
            (&g.shape, &g.label)
        else {
            panic!("labelled candle")
        };
        assert!(label.y + label.label.height / 2.0 < *high);
    }
    let time = render_chart(fixture("candles-time"), &strict());
    assert!(time
        .svg
        .unwrap()
        .contains(">candlestick chart, x axis time, y axis Index level (linear), 15 rows."));
    assert!(time
        .outline
        .unwrap()
        .contains("\n2026-03-10 | open 94.17 | high 94.85 | low 92.80 | close 94.17\n"));
}

/// High and low widen a computed `y` domain and must lie inside an authored one.
#[test]
fn candle_extremes_set_the_y_domain() {
    let (resolved, geometry) = candles(fixture("candles-time"));
    let candles = &resolved.marks[1].items;
    let extreme = |f: fn(&merlion_render::chart::resolve::Ohlc) -> &str| {
        candles
            .iter()
            .map(|it| f(it.ohlc.as_deref().unwrap()).parse::<f64>().unwrap())
            .collect::<Vec<_>>()
    };
    let lowest = extreme(|c| &c.low.raw).into_iter().fold(f64::MAX, f64::min);
    let highest = extreme(|c| &c.high.raw)
        .into_iter()
        .fold(f64::MIN, f64::max);
    let ticks: Vec<f64> = geometry
        .y_ticks
        .iter()
        .map(|t| t.value.parse().unwrap())
        .collect();
    // Open and close span 90.68 to 100.00; the wicks reach 89.78 and 100.38.
    assert_eq!((lowest, highest), (89.78, 100.38));
    assert_eq!((ticks[0], ticks[ticks.len() - 1]), (88.0, 102.0));
    // An authored domain may end exactly on a high or a low.
    let src = r#"{"chart":1,"title":"t","x":{"type":"band"},"y":{"type":"linear","domain":["1","4"]},
        "data":[{"d":"a","o":"2","h":"4","l":"1","c":"3"}],
        "marks":[{"type":"candlestick","x":"d","open":"o","high":"h","low":"l","close":"c"}]}"#;
    assert_eq!(render_chart(src, &strict()).error, None);
    for (bound, value) in [(r#"["1.5","4"]"#, "1"), (r#"["1","3.5"]"#, "4")] {
        let src = src.replace(r#"["1","4"]"#, bound);
        let errors: Vec<_> = check_chart(&src, false)
            .into_iter()
            .filter(|d| d.severity == Severity::Error)
            .collect();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(
            errors[0].message,
            format!("`/marks/0`: {value} lies outside `/y/domain`")
        );
    }
}

/// The order check compares values exactly as written, so two values that round to the
/// same binary64 number still order.
#[test]
fn candle_order_is_exact() {
    let src = r#"{"chart":1,"title":"t","x":{"type":"band"},"y":{"type":"linear"},
        "data":[{"d":"a","o":"1","h":"1","l":"0","c":"1.00000000000000001"}],
        "marks":[{"type":"candlestick","x":"d","open":"o","high":"h","low":"l","close":"c"}]}"#;
    assert_eq!(1.0_f64, "1.00000000000000001".parse::<f64>().unwrap());
    let errors: Vec<_> = check_chart(src, false)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0]
        .message
        .starts_with("`/data/0/h`: high 1 is below close 1.00000000000000001;"));
    // Constants name their member.
    let constant = src.replace(r#""high":"h""#, r#""high":{"value":"0.5"}"#);
    let errors: Vec<_> = check_chart(&constant, false)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(errors.iter().any(|d| d
        .message
        .starts_with("`/marks/0/high/value`: high 0.5 is below close")));
}

/// A candlestick's five values count twice toward the drawn text limit.
#[test]
fn candle_values_count_toward_the_text_limit() {
    let open = format!("1.{}", "0".repeat(4_094));
    let rows = vec![r#"{"d":"a","h":"2","l":"0","c":"1"}"#; 1_024].join(",");
    let src = format!(
        r#"{{"chart":1,"title":"t","x":{{"type":"band"}},"y":{{"type":"linear"}},"data":[{rows}],
        "marks":[{{"type":"candlestick","x":"d","open":{{"value":"{open}"}},"high":"h","low":"l","close":"c"}}]}}"#
    );
    let out = render_chart(&src, &strict());
    assert!(matches!(
        out.error,
        Some(merlion_render::RenderError::TooLarge { what: "chart text" })
    ));
    let fewer = src.replacen(r#"{"d":"a","h":"2","l":"0","c":"1"},"#, "", 100);
    assert_eq!(render_chart(&fewer, &strict()).error, None);
}

/// Each invalid candlestick fixture fails with its code and JSON path, and draws nothing.
#[test]
fn candlestick_errors_name_their_json_path() {
    for (src, code, path) in [
        (
            include_str!("fixtures/chart/invalid/candles-high-below.json"),
            "E022",
            "`/data/1/high`: high 51.50 is below close 51.75; a candle's high must be at or above its open and close",
        ),
        (
            include_str!("fixtures/chart/invalid/candles-low-above.json"),
            "E022",
            "`/data/1/low`: low 51.25 is above open 51.00;",
        ),
        (
            include_str!("fixtures/chart/invalid/candles-outside-domain.json"),
            "E022",
            "`/marks/0`: 53.00 lies outside `/y/domain`",
        ),
        (
            include_str!("fixtures/chart/invalid/candles-linear-x.json"),
            "E021",
            "`/marks/0`: a candlestick mark needs a band or time x axis and a linear y axis",
        ),
        (
            include_str!("fixtures/chart/invalid/candles-series.json"),
            "E021",
            "`/marks/0/series`: does not apply to a candlestick mark",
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
        assert!(render_chart(src, &strict()).svg.is_none(), "{path}");
    }
    for (mark, message) in [
        (
            r#"{"type":"candlestick","x":"d","open":"o","high":"h","low":"l","close":"c","tone":"accent"}"#,
            "`/marks/0/tone`: does not apply to a candlestick mark",
        ),
        (
            r#"{"type":"candlestick","x":"d","open":"o","high":"h","close":"c"}"#,
            "`/marks/0`: a candlestick mark needs `low`",
        ),
        (
            r#"{"type":"bar","x":"d","y":"o","open":"o"}"#,
            "`/marks/0/open`: does not apply to a bar mark",
        ),
    ] {
        let src = format!(
            r#"{{"chart":1,"title":"t","x":{{"type":"band"}},"y":{{"type":"linear"}},
            "data":[{{"d":"a","o":"2","h":"3","l":"1","c":"2.5"}}],"marks":[{mark}]}}"#
        );
        let errors: Vec<_> = check_chart(&src, false)
            .into_iter()
            .filter(|d| d.severity == Severity::Error)
            .collect();
        assert_eq!(errors.len(), 1, "{mark}: {errors:?}");
        assert_eq!(errors[0].code, "E021");
        assert_eq!(errors[0].message, message);
    }
}

/// The first and last candles' bodies and every candle label lie inside the plot or the
/// gutters above it, on time axes with computed and authored domains and on a crowded band
/// axis; a label wraps to the candle spacing.
#[test]
fn edge_candles_and_their_labels_stay_inside_the_plot() {
    use merlion_render::chart::layout::Shape;
    let row = |d: &str, label: &str| {
        format!(r#"{{"d":"{d}","o":"50","h":"60","l":"45","c":"55","note":"{label}"}}"#)
    };
    let days = [
        row("2026-03-02", "First session of the month"),
        row("2026-03-03", "b"),
        row("2026-03-04", "c"),
        row("2026-03-05", "Last session of the week"),
    ]
    .join(",");
    let many: Vec<String> = (0..40)
        .map(|i| row(&format!("c{i}"), "up 1.5 pct"))
        .collect();
    let charts = [
        (r#"{"type":"time"}"#, r#"{"type":"linear"}"#, days.clone()),
        (
            r#"{"type":"time","domain":["2026-03-02","2026-03-05"]}"#,
            r#"{"type":"linear","label":"Level","domain":["45","60"]}"#,
            days,
        ),
        (
            r#"{"type":"band"}"#,
            r#"{"type":"linear","label":"Level"}"#,
            many.join(","),
        ),
    ];
    for (x, y, data) in charts {
        let src = format!(
            r#"{{"chart":1,"title":"t","x":{x},"y":{y},"data":[{data}],
            "marks":[{{"type":"candlestick","x":"d","open":"o","high":"h","low":"l","close":"c","label":"note"}}]}}"#
        );
        let (_, geometry) = candles(&src);
        let plot = geometry.plot;
        let items = &geometry.marks[0].items;
        let n = items.len() as f64;
        // The spacing: one category step, or one day of the four the padded axis spans
        // (three between the first and last candles, and half a day beyond each).
        let spacing = plot.w / n;
        // A title above the plot ends where the gutter for labels begins.
        let ceiling = geometry
            .y_title
            .as_ref()
            .map_or(0.0, |t| t.y + t.label.height / 2.0);
        for g in items {
            let Shape::Candle { body, .. } = g.shape else {
                panic!("candle")
            };
            assert!(
                body.x >= plot.x && body.x + body.w <= plot.x + plot.w,
                "{x}: {body:?}"
            );
            let label = g.label.as_ref().unwrap();
            let (w, h) = (label.label.width / 2.0, label.label.height / 2.0);
            assert!(
                label.x - w >= plot.x - 1e-9 && label.x + w <= plot.x + plot.w + 1e-9,
                "{x}: label {} to {} outside {} to {}",
                label.x - w,
                label.x + w,
                plot.x,
                plot.x + plot.w
            );
            assert!(
                label.y - h >= ceiling - 1e-9,
                "{x}: label crosses the title"
            );
            assert!(label.y + h <= body.y, "{x}: label over its candle");
            assert!(
                label.label.width <= f64::max(spacing - 4.0, 24.0) + 1e-9,
                "{x}"
            );
        }
        // The first candle sits half a spacing inside the plot.
        let Shape::Candle { x: first, .. } = items[0].shape else {
            panic!("candle")
        };
        assert!((first - plot.x - spacing / 2.0).abs() < 1e-9, "{x}");
    }
}

/// The root's `x` domain is the padded domain the candles draw with, in whole seconds:
/// each wick sits where the plot box and that domain put its instant.
#[test]
fn candle_padding_is_the_drawn_x_domain() {
    use merlion_render::chart::resolve::iso_time;
    let seconds = r#"{"chart":1,"title":"t","x":{"type":"time"},"y":{"type":"linear"},
        "data":[{"d":"2026-03-02T09:30:00Z","o":"2","h":"3","l":"1","c":"2.5"},
                {"d":"2026-03-02T09:30:01Z","o":"2","h":"3","l":"1","c":"1.5"},
                {"d":"2026-03-02T09:30:04Z","o":"2","h":"3","l":"1","c":"2.5"}],
        "marks":[{"type":"candlestick","x":"d","open":"o","high":"h","low":"l","close":"c"}]}"#;
    for (src, domain) in [
        (
            fixture("candles-time"),
            ["2026-03-01T12:00:00Z", "2026-03-20T12:00:00Z"],
        ),
        // Half of a one-second gap rounds up to a whole second.
        (seconds, ["2026-03-02T09:29:59Z", "2026-03-02T09:30:05Z"]),
    ] {
        let svg = render_chart(src, &strict()).svg.unwrap();
        let root = &svg[..svg.find('>').unwrap()];
        let drawn = attr(root, "data-merlion-x-domain").unwrap();
        assert_eq!(drawn, domain.join(" "));
        let [d0, d1] = domain.map(|t| iso_time(t).unwrap() as f64);
        let [x, _, w, _] = numbers(&svg, "data-merlion-plot")[..] else {
            unreachable!()
        };
        let mut candles = 0;
        for item in svg.split("<g class=\"merlion-chart-item ").skip(1) {
            if attr(item, "data-merlion-open").is_none() {
                continue;
            }
            candles += 1;
            let at = iso_time(attr(item, "data-merlion-x").unwrap()).unwrap() as f64;
            let wick: f64 = attr(&item[item.find("<line").unwrap()..], "x1")
                .unwrap()
                .parse()
                .unwrap();
            let expected = x + (at - d0) / (d1 - d0) * w;
            assert!((wick - expected).abs() < 0.011, "{wick} vs {expected}");
        }
        assert!(candles >= 3);
    }
}

/// The geometry of a chart that renders, through the core's own stages.
fn geometry(src: &str, width: f64) -> merlion_render::chart::layout::ChartGeometry {
    use merlion_render::chart::{layout, resolve, spec};
    let opts = RenderOptions {
        target_width: width,
        ..strict()
    };
    let mut diagnostics = merlion_render::Diagnostics::new(true);
    let s = spec::read(src, 64, &mut diagnostics).expect("spec");
    let mut fuel = merlion_render::fuel::Fuel::new(opts.fuel);
    let r = resolve::resolve(src, &s, &mut diagnostics, &mut fuel)
        .expect("fuel")
        .expect("resolved");
    layout::layout(&s, &r, &opts, &mut diagnostics).expect("layout")
}

/// `k` for a tick label that reads 10^k: `1,000`, `1` or `0.001`.
fn power_exponent(label: &str) -> Option<i32> {
    let digits: String = label.chars().filter(|c| *c != ',').collect();
    if let Some(fraction) = digits.strip_prefix("0.") {
        let zeros = fraction.strip_suffix('1')?;
        return zeros
            .bytes()
            .all(|b| b == b'0')
            .then_some(-(fraction.len() as i32));
    }
    let zeros = digits.strip_prefix('1')?;
    zeros
        .bytes()
        .all(|b| b == b'0')
        .then_some(zeros.len() as i32)
}

fn log_chart(x: &str, y: &str, height: u32, values: &str) -> String {
    let rows: Vec<String> = values
        .split(',')
        .enumerate()
        .map(|(i, v)| format!(r#"{{"i":"{}","v":{v}}}"#, i + 1))
        .collect();
    format!(
        r#"{{"chart":1,"title":"t","height":{height},"x":{x},"y":{y},"data":[{}],"marks":[{{"type":"dot","x":"i","y":"v"}}]}}"#,
        rows.join(",")
    )
}

/// Every power-of-ten tick of a log axis sits exactly `(k - e0) / (e1 - e0)` of the way
/// along the plot, for domains spanning 1e-3 to 1e9.
#[test]
fn log_powers_of_ten_sit_at_exact_fractions_of_the_plot() {
    let x = r#"{"type":"linear"}"#;
    for (y, height, values, e0, e1) in [
        (r#"{"type":"log"}"#, 2000, r#""0.001",1e9,"0.02""#, -3, 9),
        (r#"{"type":"log"}"#, 400, r#""0.001",1e9,"0.02""#, -5, 10),
        (
            r#"{"type":"log","domain":["0.001","1000000000"]}"#,
            2000,
            r#""0.0020",5e8"#,
            -3,
            9,
        ),
        (r#"{"type":"log","domain":[1e-3,1e9]}"#, 400, "1,2", -3, 9),
        (
            r#"{"type":"log","domain":["0.01","100"]}"#,
            900,
            r#""0.02",50"#,
            -2,
            2,
        ),
    ] {
        let g = geometry(&log_chart(x, y, height, values), 640.0);
        let (r0, r1) = (g.plot.y + g.plot.h, g.plot.y);
        let mut powers = 0;
        for t in &g.y_ticks {
            let Some(k) = power_exponent(&t.value) else {
                continue;
            };
            let want = r0 + ((k - e0) as f64 / (e1 - e0) as f64) * (r1 - r0);
            assert_eq!(t.pos, want, "{y}: {}", t.value);
            powers += 1;
        }
        assert!(powers >= 2, "{y}");
    }
    // Twelve decades over about 1,900 px: every power, no subdivisions.
    let g = geometry(
        &log_chart(x, r#"{"type":"log"}"#, 2000, r#""0.001",1e9"#),
        640.0,
    );
    let labels: Vec<&str> = g.y_ticks.iter().map(|t| t.value.as_str()).collect();
    assert_eq!(
        labels,
        [
            "0.001",
            "0.01",
            "0.1",
            "1",
            "10",
            "100",
            "1,000",
            "10,000",
            "100,000",
            "1,000,000",
            "10,000,000",
            "100,000,000",
            "1,000,000,000"
        ]
    );
    // The same along x.
    let src = log_chart(
        r#"{"type":"log","domain":["0.001","1000000000"]}"#,
        r#"{"type":"linear"}"#,
        300,
        r#""0.001",1e9"#,
    )
    .replace(r#""x":"i","y":"v""#, r#""x":"v","y":"i""#);
    let g = geometry(&src, 1600.0);
    let (r0, r1) = (g.plot.x, g.plot.x + g.plot.w);
    let mut powers = 0;
    for t in &g.x_ticks {
        let k = power_exponent(&t.value).expect("a power of ten");
        assert_eq!(
            t.pos,
            r0 + ((k + 3) as f64 / 12.0) * (r1 - r0),
            "{}",
            t.value
        );
        powers += 1;
    }
    assert!(powers >= 2);
}

/// 2 and 5 between powers appear only when `log10(2)` of a decade spans 56 px of
/// height or 90 px of width.
#[test]
fn log_subdivisions_appear_only_when_they_fit() {
    let (mut with, mut without) = (0, 0);
    for height in (120..=2000).step_by(40) {
        let g = geometry(
            &log_chart(
                r#"{"type":"linear"}"#,
                r#"{"type":"log","domain":["1","100"]}"#,
                height,
                "3,40",
            ),
            640.0,
        );
        let labels: Vec<&str> = g.y_ticks.iter().map(|t| t.value.as_str()).collect();
        if g.plot.h / 2.0 * std::f64::consts::LOG10_2 >= 56.0 {
            with += 1;
            assert_eq!(labels, ["1", "2", "5", "10", "20", "50", "100"], "{height}");
            let gaps = g.y_ticks.windows(2).map(|w| w[0].pos - w[1].pos);
            assert!(gaps.fold(f64::INFINITY, f64::min) >= 56.0, "{height}");
        } else {
            without += 1;
            assert!(!labels.contains(&"2") && !labels.contains(&"5"), "{height}");
        }
    }
    assert!(with > 0 && without > 0);
    let (mut with, mut without) = (0, 0);
    for width in (240..=2000).step_by(40) {
        let src = log_chart(
            r#"{"type":"log","domain":["1","100"]}"#,
            r#"{"type":"linear"}"#,
            300,
            "3,40",
        )
        .replace(r#""x":"i","y":"v""#, r#""x":"v","y":"i""#);
        let g = geometry(&src, f64::from(width));
        let labels: Vec<&str> = g.x_ticks.iter().map(|t| t.value.as_str()).collect();
        if g.plot.w / 2.0 * std::f64::consts::LOG10_2 >= 90.0 {
            with += 1;
            assert_eq!(labels, ["1", "2", "5", "10", "20", "50", "100"], "{width}");
        } else {
            without += 1;
            assert!(!labels.contains(&"2") && !labels.contains(&"5"), "{width}");
        }
    }
    assert!(with > 0 && without > 0);
}

/// Log tick labels print from the integer significand and exponent through `format`, so
/// values below one print exactly.
#[test]
fn log_tick_labels_follow_the_axis_format() {
    let labels = |format: &str| -> Vec<String> {
        let y = format!(r#"{{"type":"log","domain":["0.001","10000"]{format}}}"#);
        let g = geometry(
            &log_chart(r#"{"type":"linear"}"#, &y, 2000, "0.002,9000"),
            640.0,
        );
        g.y_ticks.iter().map(|t| t.value.clone()).collect()
    };
    let plain = labels("");
    assert_eq!(
        &plain[..7],
        ["0.001", "0.002", "0.005", "0.01", "0.02", "0.05", "0.1"]
    );
    assert_eq!(plain.last().unwrap(), "10,000");
    let styled = labels(r#","format":{"decimals":4,"prefix":"€","suffix":"/s","group":false}"#);
    assert_eq!(&styled[..3], ["€0.0010/s", "€0.0020/s", "€0.0050/s"]);
    assert_eq!(styled.last().unwrap(), "€10000.0000/s");
    let rounded = labels(r#","format":{"decimals":2}"#);
    assert_eq!(&rounded[..4], ["0.00", "0.00", "0.01", "0.01"]);
    // Grid lines carry the printed labels.
    let svg = render_chart(
        &log_chart(
            r#"{"type":"linear"}"#,
            r#"{"type":"log","domain":["0.001","10000"]}"#,
            2000,
            "0.002,9000",
        ),
        &strict(),
    )
    .svg
    .unwrap();
    for v in ["0.001", "0.002", "0.005", "10,000"] {
        assert!(svg.contains(&format!("data-merlion-value=\"{v}\"")), "{v}");
    }
    assert!(!svg.contains("class=\"merlion-chart-zero\""));
}

/// A computed log domain spans whole decades at a multiple of the decade stride, so
/// both ends are ticks; a single value fills its decade, or a power the decades around it.
#[test]
fn computed_log_domains_widen_to_whole_decades() {
    let y = r#"{"type":"log"}"#;
    let x = r#"{"type":"linear"}"#;
    for (height, values, first, last) in [
        (400, "3,400", "1", "1,000"),
        (400, r#""30""#, "10", "100"),
        (400, "100", "10", "1,000"),
        (400, r#""0.0020""#, "0.001", "0.01"),
        (200, r#""0.002",3e9"#, "0.0000000001", "10,000,000,000"),
    ] {
        let g = geometry(&log_chart(x, y, height, values), 640.0);
        let (lo, hi) = (g.y_ticks.first().unwrap(), g.y_ticks.last().unwrap());
        assert_eq!(
            (lo.value.as_str(), hi.value.as_str()),
            (first, last),
            "{values}"
        );
        assert_eq!(lo.pos, g.plot.y + g.plot.h, "{values}");
        assert_eq!(hi.pos, g.plot.y, "{values}");
    }
    // Thirteen decades on a short plot thin to every second decade or more.
    let g = geometry(&log_chart(x, y, 200, r#""0.002",3e9"#), 640.0);
    let exponents: Vec<i32> = g
        .y_ticks
        .iter()
        .map(|t| power_exponent(&t.value).unwrap())
        .collect();
    assert!(
        exponents.len() >= 2 && exponents.len() < 13,
        "{exponents:?}"
    );
    let stride = exponents[1] - exponents[0];
    assert!(stride > 1 && exponents.windows(2).all(|w| w[1] - w[0] == stride));
    // Widened to the stride, a stride still spans 56 px.
    assert!(
        g.y_ticks.windows(2).all(|w| w[0].pos - w[1].pos >= 56.0),
        "{:?}",
        g.y_ticks.iter().map(|t| t.pos).collect::<Vec<_>>()
    );
}

/// Values on a log axis keep the text they were written as, and a value written as a
/// power of ten sits exactly on that tick's grid line.
#[test]
fn log_values_keep_their_written_text() {
    let out = render_chart(fixture("log-scatter"), &strict());
    assert_eq!(out.error, None, "{:?}", out.diagnostics);
    let svg = out.svg.unwrap();
    for v in ["0.0020", "0.090", "1100"] {
        assert!(svg.contains(&format!("data-merlion-y=\"{v}\"")), "{v}");
        assert!(out.outline.as_ref().unwrap().contains(v), "{v}");
    }
    assert!(svg.contains(
        ">interval and dot chart, x axis Input size, rows (log), y axis Run time (log), 7 rows.</desc>"
    ));
    let grid_x = |value: &str| {
        let key = format!("data-merlion-value=\"{value}\"");
        let line = svg
            .split("<line ")
            .find(|l| l.split("/>").next().unwrap().contains(&key))
            .unwrap();
        attr(&format!(" {line}"), "x1").unwrap().to_owned()
    };
    for (row, value) in [(0, "10"), (3, "10,000"), (6, "10,000,000")] {
        let dot = svg
            .split("<g class=\"merlion-chart-item ")
            .map(|g| g.split("</g>").next().unwrap())
            .filter(|g| g.contains("<circle class=\"merlion-chart-dot\""))
            .find(|g| attr(g, "data-merlion-row") == Some(&row.to_string()))
            .unwrap();
        assert_eq!(
            attr(dot, "cx").map(str::to_owned),
            Some(grid_x(value)),
            "{value}"
        );
    }
}

/// Each invalid log fixture fails with its code and JSON path, and draws nothing.
#[test]
fn log_axis_errors_name_their_json_path() {
    for (src, code, path) in [
        (
            include_str!("fixtures/chart/invalid/log-zero-value.json"),
            "E022",
            "`/data/1/mwh`: a log axis needs a value greater than zero, found \"0\"",
        ),
        (
            include_str!("fixtures/chart/invalid/log-negative-value.json"),
            "E022",
            "`/data/3/mwh`: a log axis needs a value greater than zero, found \"-2.5\"",
        ),
        (
            include_str!("fixtures/chart/invalid/log-domain-non-positive.json"),
            "E022",
            "`/y/domain/0`: a log axis needs a value greater than zero",
        ),
        (
            include_str!("fixtures/chart/invalid/log-zero-member.json"),
            "E021",
            "`/y/zero`: a log axis has no zero",
        ),
        (
            include_str!("fixtures/chart/invalid/log-bar.json"),
            "E021",
            "`/marks/0`: a bar draws from zero",
        ),
        (
            include_str!("fixtures/chart/invalid/log-stacked-area.json"),
            "E021",
            "`/marks/0`: a stacked area stacks from zero",
        ),
        (
            include_str!("fixtures/chart/invalid/log-area-to-zero.json"),
            "E021",
            "`/marks/0`: an area without `y2` fills to zero",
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
        assert!(render_chart(src, &strict()).svg.is_none(), "{path}");
    }
    // A horizontal bar on a log x axis fails the same way; a range between two values
    // and a log-log chart draw.
    let horizontal = r#"{"chart":1,"title":"t","x":{"type":"log"},"y":{"type":"band"},
        "data":[{"a":"x","v":"10"}],"marks":[{"type":"bar","x":"v","y":"a"}]}"#;
    assert_eq!(codes(horizontal), ["E021"]);
    // A candlestick takes a band or time x axis and a linear y axis, so a log axis on
    // either side fails.
    for (x, y) in [("log", "linear"), ("time", "log")] {
        let candles = format!(
            r#"{{"chart":1,"title":"t","x":{{"type":"{x}"}},"y":{{"type":"{y}"}},
            "data":[{{"d":"2026","o":"2","h":"3","l":"1","c":"2.5"}}],
            "marks":[{{"type":"candlestick","x":"d","open":"o","high":"h","low":"l","close":"c"}}]}}"#
        );
        assert_eq!(codes(&candles), ["E021"], "{x} {y}");
    }
    let both = r#"{"chart":1,"title":"t","x":{"type":"log"},"y":{"type":"log"},
        "data":[{"a":"10","v":"0.5","w":"2"}],"marks":[{"type":"area","x":"a","y":"v","y2":"w"},
        {"type":"interval","x":"a","y":"v","y2":"w"},{"type":"rule","x":{"value":"100"}},
        {"type":"span","y":{"value":"1"},"y2":{"value":"1.5"}}]}"#;
    assert_eq!(render_chart(both, &strict()).error, None);
}

/// A log axis checks values against an authored domain by position, as it draws them, and
/// rejects ends that share one binary64 position.
#[test]
fn log_domains_compare_positions_and_keep_a_length() {
    let chart = |domain: &str, value: &str| {
        format!(
            r#"{{"chart":1,"title":"t","x":{{"type":"log","domain":{domain}}},"y":{{"type":"linear"}},
        "data":[{{"a":{value},"v":1}}],"marks":[{{"type":"dot","x":"a","y":"v"}}]}}"#
        )
    };
    let fails = |src: &str, start: &str| {
        let errors: Vec<_> = check_chart(src, false)
            .into_iter()
            .filter(|d| d.severity == Severity::Error)
            .collect();
        assert_eq!(errors.len(), 1, "{src}: {errors:?}");
        assert_eq!(errors[0].code, "E022");
        assert!(
            errors[0].message.starts_with(start),
            "{}",
            errors[0].message
        );
        assert!(render_chart(src, &strict()).svg.is_none());
    };
    // Two binary64 values 1e-10 apart at 100,000 share one position in decades.
    fails(
        &chart("[100000,100000.0000000001]", "100000"),
        "`/x/domain`: the ends are too close for a log axis",
    );
    // Read as binary64 this is 10, but as written it lies past the end of [1, 10].
    fails(
        &chart("[1,10]", r#""10.0000000000000001""#),
        "`/marks/0`: 10.0000000000000001 lies outside `/x/domain`",
    );
    // Ends 1e-12 apart at 1 keep distinct positions and draw.
    let near = chart(r#"["1","1.000000000001"]"#, r#""1.0000000000005""#);
    assert_eq!(render_chart(&near, &strict()).error, None);
}

/// The `x` tick labels of each plot, the `x` title, the chart's width and height, and
/// whether the tick labels read upward, at `width` px; `None` for a chart without an `x`
/// axis, a donut or pie.
type XAxisText = (
    Vec<Vec<merlion_render::geometry::gantt::TextGeom>>,
    Option<merlion_render::geometry::gantt::TextGeom>,
    (f64, f64),
    bool,
);

fn x_axis_text(src: &str, width: f64) -> Option<XAxisText> {
    use merlion_render::chart::spec::Chart;
    use merlion_render::chart::{cell, layout, resolve, spec};
    let opts = RenderOptions {
        target_width: width,
        ..strict()
    };
    let mut diagnostics = merlion_render::Diagnostics::new(true);
    let mut fuel = merlion_render::fuel::Fuel::new(opts.fuel);
    let texts = |ticks: &[layout::AxisTick]| ticks.iter().map(|t| t.text.clone()).collect();
    match spec::read_chart(src, 64, &mut diagnostics).expect("spec") {
        Chart::Arc(_) => None,
        Chart::Cell(s) => {
            let data = cell::resolve(src, &s, &mut diagnostics, &mut fuel)
                .expect("fuel")
                .expect("resolved");
            let g = cell::layout(&s, &data, &opts, &mut diagnostics);
            Some((
                vec![texts(&g.x_ticks)],
                g.x_title,
                (g.width, g.height),
                g.upright,
            ))
        }
        Chart::Axes(s) => {
            let r = resolve::resolve(src, &s, &mut diagnostics, &mut fuel)
                .expect("fuel")
                .expect("resolved");
            let g = layout::layout(&s, &r, &opts, &mut diagnostics).expect("layout");
            let mut plots: Vec<Vec<_>> = vec![texts(&g.x_ticks)];
            plots.extend(
                g.panels
                    .iter()
                    .filter(|p| p.x_labels)
                    .map(|p| texts(&p.x_ticks)),
            );
            Some((plots, g.x_title, (g.width, g.height), false))
        }
    }
}

/// Checks that no two `x` tick or category labels of a chart overlap, across panels as
/// well as within one, that every one lies inside the SVG, and that the `x` title does
/// (specs/chart.md#layout). Each box is the label's glyphs: its line boxes less the
/// leading, turned for upright labels.
fn assert_x_text_clear(name: &str, w: f64, (plots, title, (width, height), upright): XAxisText) {
    use merlion_render::geometry::gantt::TextGeom;
    let glyphs = |t: &TextGeom, upright: bool| {
        let leading = t.label.lines.first().map_or(0.0, |l| l.height - l.size);
        let (across, down) = if upright {
            (t.label.height - leading, t.label.width)
        } else {
            (t.label.width, t.label.height - leading)
        };
        (
            t.x - across / 2.0,
            t.y - down / 2.0,
            t.x + across / 2.0,
            t.y + down / 2.0,
        )
    };
    let text = |t: &TextGeom| {
        t.label
            .lines
            .first()
            .and_then(|l| l.runs.first())
            .map_or(String::new(), |r| r.text.clone())
    };
    let labels: Vec<(String, (f64, f64, f64, f64))> = plots
        .iter()
        .flatten()
        .map(|t| (text(t), glyphs(t, upright)))
        .collect();
    for (k, (a, ba)) in labels.iter().enumerate() {
        assert!(
            ba.0 >= -0.01 && ba.2 <= width + 0.01,
            "{name} at {w}: the x label {a:?} spans {}..{} of a {width} px chart",
            ba.0,
            ba.2
        );
        for (b, bb) in &labels[k + 1..] {
            let apart = ba.2 <= bb.0 + 0.01
                || bb.2 <= ba.0 + 0.01
                || ba.3 <= bb.1 + 0.01
                || bb.3 <= ba.1 + 0.01;
            assert!(apart, "{name} at {w}: x labels {a:?} and {b:?} overlap");
        }
    }
    if let Some(t) = title {
        let b = glyphs(&t, false);
        assert!(
            b.0 >= -0.01 && b.2 <= width + 0.01 && b.1 >= -0.01 && b.3 <= height + 0.01,
            "{name} at {w}: the x title spans {}..{} of a {width} px chart",
            b.0,
            b.2
        );
    }
}

/// At 240 and 320 px, every fixture with an `x` axis keeps its `x` labels apart and inside
/// the SVG, and its `x` title inside it; a donut or pie has no `x` axis.
#[test]
fn narrow_charts_keep_x_tick_labels_apart_and_the_x_title_inside() {
    let arcs = FIXTURES
        .iter()
        .filter(|(_, src)| x_axis_text(src, 720.0).is_none())
        .count();
    assert!(arcs > 0);
    let mut checked = 0;
    for (name, src) in FIXTURES {
        for w in [240.0, 320.0] {
            if let Some(text) = x_axis_text(src, w) {
                checked += 1;
                assert_x_text_clear(name, w, text);
            }
        }
    }
    assert_eq!(checked, 2 * (FIXTURES.len() - arcs));
}

/// Category labels stay inside the SVG at the ends of a band axis, and inside their
/// column in a faceted chart: each wraps to its step less 4 px, at least 24 px, breaking a
/// longer word, and is moved inside its edges (specs/chart.md#layout).
#[test]
fn category_labels_stay_inside_the_chart_and_their_column() {
    // Long words at both ends of a narrow axis, and at the end of each panel.
    let mut sectors: Vec<String> = (1..10).map(|i| format!("S{i}")).collect();
    sectors.insert(0, String::from("Telecommunications"));
    sectors.push(String::from("Pharmaceuticals"));
    let rows: Vec<String> = sectors
        .iter()
        .map(|c| format!(r#"{{"sector": "{c}", "n": "3"}}"#))
        .collect();
    let ends = format!(
        r#"{{"chart": 1, "title": "t", "x": {{"type": "band"}}, "y": {{"type": "linear"}},
        "data": [{}], "marks": [{{"type": "bar", "x": "sector", "y": "n"}}]}}"#,
        rows.join(", ")
    );
    let rows: Vec<String> = ["North", "South", "East", "West", "Central", "Islands"]
        .iter()
        .flat_map(|r| {
            ["Q1", "Q2", "BusinessProcessOutsourcing"]
                .map(|q| format!(r#"{{"region": "{r}", "line": "{q}", "v": "4"}}"#))
        })
        .collect();
    let panels = format!(
        r#"{{"chart": 1, "title": "t", "x": {{"type": "band"}}, "y": {{"type": "linear"}},
        "facet": {{"field": "region", "columns": 3}},
        "data": [{}], "marks": [{{"type": "bar", "x": "line", "y": "v"}}]}}"#,
        rows.join(", ")
    );
    for w in [240.0, 320.0, 480.0, 720.0] {
        assert_x_text_clear("ends", w, x_axis_text(&ends, w).unwrap());
        assert_x_text_clear("panels", w, x_axis_text(&panels, w).unwrap());
    }
}

/// A narrow log `x` axis whose decades are subdivided drops its 2× and 5× ticks before any
/// power of ten, then strides over the powers (specs/chart.md#layout).
#[test]
fn a_narrow_log_x_axis_keeps_its_powers_of_ten() {
    let spec = |domain: &str| {
        format!(
            r#"{{"chart": 1, "title": "t",
            "x": {{"type": "log", "domain": {domain}, "format": {{"prefix": "$", "suffix": " req/sec"}}}},
            "y": {{"type": "linear"}},
            "data": [{{"a": "1500000", "b": "1"}}, {{"a": "9000000", "b": "2"}}],
            "marks": [{{"type": "dot", "x": "a", "y": "b"}}]}}"#
        )
    };
    let values = |src: &str, w: f64| -> Vec<String> {
        geometry(src, w)
            .x_ticks
            .iter()
            .map(|t| t.value.clone())
            .collect()
    };
    // Wide, every subdivision fits; narrower, only the two powers of ten stay, where a
    // stride over the whole list would keep 1,000,000 and 5,000,000.
    let one = spec("[1000000, 10000000]");
    assert_eq!(
        values(&one, 960.0),
        [
            "$1,000,000 req/sec",
            "$2,000,000 req/sec",
            "$5,000,000 req/sec",
            "$10,000,000 req/sec"
        ]
    );
    assert_eq!(
        values(&one, 480.0),
        ["$1,000,000 req/sec", "$10,000,000 req/sec"]
    );
}
