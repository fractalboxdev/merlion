//! Normalised stacks through the public core API (specs/chart.md#normalised-stacks).

use merlion_render::chart::layout::{self, ChartGeometry, Shape};
use merlion_render::chart::resolve::{self, Resolved};
use merlion_render::chart::spec::{self, Spec};
use merlion_render::fuel::Fuel;
use merlion_render::{check_chart, render_chart, Diagnostics, RenderOptions, Severity};

const REVENUE: &str = include_str!("fixtures/chart/normalize-revenue-mix.json");
const SHARE: &str = include_str!("fixtures/chart/normalize-market-share.json");
const SURVEY: &str = include_str!("fixtures/chart/normalize-survey.json");
const FIXTURES: [(&str, &str, &str, &str); 3] = [
    ("normalize-revenue-mix", REVENUE, "quarter", "revenue"),
    ("normalize-market-share", SHARE, "half", "checkouts"),
    ("normalize-survey", SURVEY, "industry", "respondents"),
];

fn strict() -> RenderOptions {
    RenderOptions {
        strict: true,
        ..Default::default()
    }
}

fn resolved(src: &str) -> (Spec, Resolved) {
    let mut diagnostics = Diagnostics::new(true);
    let s = spec::read(src, 64, &mut diagnostics).expect("spec");
    let mut fuel = Fuel::new(1_000_000);
    let r = resolve::resolve(src, &s, &mut diagnostics, &mut fuel)
        .unwrap()
        .unwrap_or_else(|| panic!("{:?}", diagnostics.items));
    (s, r)
}

fn geometry(src: &str, width: f64) -> ChartGeometry {
    let (s, r) = resolved(src);
    let opts = RenderOptions {
        target_width: width,
        ..strict()
    };
    let mut diagnostics = Diagnostics::new(true);
    layout::layout(&s, &r, &opts, &mut diagnostics).unwrap()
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

/// A decimal as an integer count of 10^-6, exactly.
fn micros(text: &str) -> u128 {
    let (int, frac) = text.split_once('.').unwrap_or((text, ""));
    assert!(frac.len() <= 6, "{text}");
    int.parse::<u128>().unwrap() * 1_000_000 + format!("{frac:0<6}").parse::<u128>().unwrap()
}

/// `n × v / total` rounded half up, exactly.
fn ratio(v: u128, total: u128, n: u128) -> u128 {
    (2 * n * v + total) / (2 * total)
}

/// The share text of `v` in `total`: one decimal, half up, `<0.1%` above zero.
fn share(v: u128, total: u128) -> String {
    let tenths = ratio(v, total, 1_000);
    if tenths == 0 && v > 0 {
        String::from("<0.1%")
    } else {
        format!("{}.{}%", tenths / 10, tenths % 10)
    }
}

/// Each stack's items, `(key, value as written, row)`, in series order.
fn stacks(s: &Spec, r: &Resolved, key: &str, value: &str) -> Vec<Vec<(String, String, usize)>> {
    use merlion_render::chart::spec::Cell;
    let text = |row: usize, f: &str| match s.data[row].get(f).map(|c| c.0) {
        Some(Cell::Str(t)) | Some(Cell::Num(t)) => t.clone(),
        _ => panic!("{row} {f}"),
    };
    let mut keys: Vec<String> = Vec::new();
    let mut out: Vec<Vec<(String, String, usize, usize)>> = Vec::new();
    for it in &r.marks[0].items {
        let row = it.row.unwrap();
        let k = text(row, key);
        let at = keys.iter().position(|x| *x == k).unwrap_or_else(|| {
            keys.push(k.clone());
            out.push(Vec::new());
            keys.len() - 1
        });
        out[at].push((k, text(row, value), row, it.series.unwrap()));
    }
    out.into_iter()
        .map(|mut st| {
            st.sort_by_key(|e| e.3);
            st.into_iter().map(|(k, v, row, _)| (k, v, row)).collect()
        })
        .collect()
}

/// Each segment runs from the exact cumulative share below it to that share plus its own,
/// in billionths of its stack rounded half up, so every stack starts at exactly 0 and
/// ends at exactly 100, and neighbours meet exactly.
#[test]
fn segments_run_between_exact_cumulative_shares() {
    for (name, src, key, value) in FIXTURES {
        let (s, r) = resolved(src);
        let m = &r.marks[0];
        assert!(m.stack && m.normalize, "{name}");
        for stack in stacks(&s, &r, key, value) {
            let total: u128 = stack.iter().map(|e| micros(&e.1)).sum();
            let mut below = 0u128;
            let mut end = 0.0f64;
            for (k, v, row) in &stack {
                let it = m.items.iter().find(|it| it.row == Some(*row)).unwrap();
                let seg = it.segment.expect("segment");
                let at = |cum: u128| ratio(cum, total, 1_000_000_000) as f64 / 1e7;
                assert_eq!(seg.start, at(below), "{name} {k} {v}");
                assert_eq!(seg.start, end, "{name} {k}: neighbours meet");
                below += micros(v);
                assert_eq!(seg.end, at(below), "{name} {k} {v}");
                end = seg.end;
                assert_eq!(it.share.as_deref(), Some(share(micros(v), total).as_str()));
            }
            assert_eq!(end, 100.0, "{name} {}", stack[0].0);
        }
    }
}

/// Every segment keeps its value as written in its attributes, tooltip and outline line,
/// and carries its share beside it.
#[test]
fn segments_carry_their_value_and_share() {
    for (name, src, key, value) in FIXTURES {
        let out = render_chart(src, &strict());
        assert_eq!(out.error, None, "{name}: {:?}", out.diagnostics);
        let svg = out.svg.unwrap();
        let outline = out.outline.unwrap();
        let (s, r) = resolved(src);
        let horizontal = r.marks[0].horizontal;
        let shares: Vec<(usize, String, String, String)> = stacks(&s, &r, key, value)
            .into_iter()
            .flat_map(|stack| {
                let total: u128 = stack.iter().map(|e| micros(&e.1)).sum();
                stack
                    .into_iter()
                    .map(move |(k, v, row)| (row, k, v.clone(), share(micros(&v), total)))
            })
            .collect();
        // Bars are items; an area's values are its points.
        let tag = if name.contains("market") {
            "<g class=\"merlion-chart-point\""
        } else {
            "<g class=\"merlion-chart-item "
        };
        let entries: Vec<&str> = svg
            .split(tag)
            .skip(1)
            .map(|g| g.split("</g>").next().unwrap())
            .collect();
        assert_eq!(entries.len(), shares.len(), "{name}");
        for entry in entries {
            let row: usize = attr(entry, "data-merlion-row").unwrap().parse().unwrap();
            let (_, k, v, sh) = shares.iter().find(|e| e.0 == row).unwrap();
            let channel = if horizontal {
                "data-merlion-x"
            } else {
                "data-merlion-y"
            };
            assert_eq!(attr(entry, channel), Some(v.as_str()), "{name} {row}");
            assert_eq!(
                attr(entry, "data-merlion-share"),
                Some(sh.as_str()),
                "{name}"
            );
            // `{series}: {x}, {y}`, each as written, with the share right after the value.
            let series = attr(entry, "data-merlion-series").unwrap();
            let expected = if horizontal {
                format!("{series}: {v} ({sh}), {k}")
            } else {
                format!("{series}: {k}, {v} ({sh})")
            };
            assert_eq!(title(entry), expected, "{name}");
        }
        let lines: Vec<&str> = outline.lines().collect();
        assert!(lines[1].ends_with(" | share"), "{name}: {}", lines[1]);
        for (row, _, _, sh) in &shares {
            assert!(
                lines[row + 2].ends_with(&format!(" | {sh}")),
                "{name}: {}",
                lines[row + 2]
            );
        }
        assert!(svg.contains(">100% stacked "), "{name}: the description");
    }
}

/// The value axis spans 0 to 100 with ticks that read as percent, and a stack fills it.
#[test]
fn stacks_fill_a_percent_axis() {
    for width in [240.0, 640.0, 960.0] {
        let g = geometry(REVENUE, width);
        let p = g.plot;
        let labels: Vec<&str> = g.y_ticks.iter().map(|t| t.value.as_str()).collect();
        assert_eq!(labels.first(), Some(&"0%"), "{labels:?}");
        assert_eq!(labels.last(), Some(&"100%"), "{labels:?}");
        assert!(labels.iter().all(|l| l.ends_with('%')), "{labels:?}");
        assert!((g.y_ticks.last().unwrap().pos - p.y).abs() < 1e-9);
        assert!((g.y_ticks[0].pos - (p.y + p.h)).abs() < 1e-9);
        // Each stack runs from the baseline to the top of the plot: its lowest segment
        // starts at 0% and its highest ends at 100%, less nothing at either end.
        let mut tops = std::collections::BTreeMap::new();
        for it in &g.marks[0].items {
            let Shape::Bar { rect, .. } = it.shape else {
                panic!("bar")
            };
            let e = tops
                .entry((rect.x * 100.0) as i64)
                .or_insert((f64::INFINITY, f64::NEG_INFINITY));
            e.0 = e.0.min(rect.y);
            e.1 = e.1.max(rect.y + rect.h);
        }
        assert_eq!(tops.len(), 8);
        for (top, bottom) in tops.values() {
            assert!((top - p.y).abs() < 1e-9, "{top} vs {}", p.y);
            assert!((bottom - (p.y + p.h)).abs() < 1e-9);
        }
    }
    // A horizontal stack fills the plot's width; the root writes the drawn x domain.
    let g = geometry(SURVEY, 640.0);
    assert_eq!(g.x_domain, Some((0.0, 100.0)));
    let svg = render_chart(SURVEY, &strict()).svg.unwrap();
    assert!(svg.contains(" data-merlion-x-domain=\"0 100\""));
    assert!(svg.contains("data-merlion-value=\"100%\""));
    let p = g.plot;
    for it in &g.marks[0].items {
        let Shape::Bar { rect, .. } = it.shape else {
            panic!("bar")
        };
        assert!(rect.x >= p.x - 1e-9 && rect.x + rect.w <= p.x + p.w + 1e-9);
    }
}

/// Shares and positions come from exact ratios: a half rounds up although its binary64
/// ratio lies below it, and thirds end exactly at 100.
#[test]
fn shares_and_positions_round_from_the_exact_ratio() {
    let chart = |values: &[&str]| {
        let rows: Vec<String> = values
            .iter()
            .enumerate()
            .map(|(i, v)| format!(r#"{{"k":"a","s":"s{i}","v":"{v}"}}"#))
            .collect();
        format!(
            r#"{{"chart":1,"title":"t","x":{{"type":"band"}},"y":{{"type":"linear"}},"data":[{}],"marks":[{{"type":"bar","x":"k","y":"v","series":"s","stack":"normalize"}}]}}"#,
            rows.join(",")
        )
    };
    // 1.005 of 10 is 10.05% exactly; binary64 computes 10.049999…
    let binary: f64 = "1.005".parse().unwrap();
    assert!(binary / 10.0 * 100.0 < 10.05);
    let (_, r) = resolved(&chart(&["1.005", "8.995"]));
    let shares: Vec<_> = r.marks[0]
        .items
        .iter()
        .map(|it| it.share.as_deref())
        .collect();
    assert_eq!(shares, [Some("10.1%"), Some("90.0%")]);
    assert_eq!(r.marks[0].items[0].segment.unwrap().end, 10.05);

    let (_, r) = resolved(&chart(&["1", "1", "1"]));
    let ends: Vec<f64> = r.marks[0]
        .items
        .iter()
        .map(|it| it.segment.unwrap().end)
        .collect();
    assert_eq!(ends, [33.3333333, 66.6666667, 100.0]);
    let shares: Vec<_> = r.marks[0]
        .items
        .iter()
        .map(|it| it.share.as_deref())
        .collect();
    assert_eq!(shares, [Some("33.3%"); 3]);

    // A zero part draws nothing and reads 0.0%; a part above zero too small to show one
    // tenth reads <0.1%.
    let (_, r) = resolved(&chart(&["0", "1", "9999"]));
    let items = &r.marks[0].items;
    assert_eq!(items[0].share.as_deref(), Some("0.0%"));
    let seg = items[0].segment.unwrap();
    assert_eq!((seg.start, seg.end), (0.0, 0.0));
    assert_eq!(items[1].share.as_deref(), Some("<0.1%"));
    assert_eq!(items[1].segment.unwrap().end, 0.01);
    assert_eq!(items[2].share.as_deref(), Some("100.0%"));

    // Long decimals sum exactly.
    let (_, r) = resolved(&chart(&["0.000000000000000000000000000001", "0.1", "0.2"]));
    let items = &r.marks[0].items;
    assert_eq!(items[0].share.as_deref(), Some("<0.1%"));
    assert_eq!(items[2].segment.unwrap().end, 100.0);
    assert_eq!(items[1].share.as_deref(), Some("33.3%"));
}

/// `total` writes the absolute sum of a stack's values beyond its 100% end.
#[test]
fn totals_write_the_absolute_sum_beyond_the_stack() {
    let out = render_chart(SURVEY, &strict());
    let svg = out.svg.unwrap();
    let outline = out.outline.unwrap();
    assert!(
        outline.ends_with(
            "industry | total\nBanking | 312\nInsurance | 204\nRetail | 268\nHealthcare | 187\nManufacturing | 241\nPublic sector | 156"
        ),
        "{outline}"
    );
    let g = geometry(SURVEY, 640.0);
    let right = g.plot.x + g.plot.w;
    assert_eq!(g.marks[0].totals.len(), 6);
    for t in &g.marks[0].totals {
        assert!(t.x - t.label.width / 2.0 > right, "{} {}", t.x, right);
    }
    assert!(svg.contains(">312</tspan>"));

    let out = render_chart(REVENUE, &strict());
    let outline = out.outline.unwrap();
    assert!(
        outline.contains("quarter | total\nQ1 2025 | 1200.5\n"),
        "{outline}"
    );
    assert!(outline.ends_with("Q4 2026 | 1443.4"), "{outline}");
    let g = geometry(REVENUE, 640.0);
    for t in &g.marks[0].totals {
        assert!(t.y + t.label.height / 2.0 < g.plot.y, "{}", t.y);
    }
}

/// The axis reads in percent unless its `format` sets `suffix`.
#[test]
fn the_value_axis_reads_in_percent_unless_a_suffix_is_set() {
    let with = |format: &str| {
        let src = REVENUE.replacen(
            r#""y": {"type": "linear", "label": "Share of revenue; total, $m, above each bar"}"#,
            &format!(r#""y": {{"type": "linear"{format}}}"#),
            1,
        );
        assert_ne!(src, REVENUE);
        geometry(&src, 640.0)
            .y_ticks
            .iter()
            .map(|t| t.value.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(with("").last().unwrap(), "100%");
    assert_eq!(
        with(r#", "format": {"decimals": 1}"#).last().unwrap(),
        "100.0%"
    );
    assert_eq!(with(r#", "format": {"suffix": ""}"#).last().unwrap(), "100");
    assert_eq!(
        with(r#", "format": {"suffix": " pct"}"#).last().unwrap(),
        "100 pct"
    );
    // A plain stacked bar keeps its unadorned axis.
    let plain = REVENUE.replacen(r#""stack": "normalize""#, r#""stack": true"#, 1);
    let g = geometry(&plain, 640.0);
    assert!(g.y_ticks.iter().all(|t| !t.value.ends_with('%')));
}

/// An authored domain on the axis is `[0, 100]`, compared exactly, or absent.
#[test]
fn an_authored_domain_is_exactly_0_to_100() {
    let with = |domain: &str| {
        REVENUE.replacen(
            r#""y": {"type": "linear", "label""#,
            &format!(r#""y": {{"type": "linear", "domain": {domain}, "label""#),
            1,
        )
    };
    for ok in [r#"[0, 100]"#, r#"["0.0", "100.00"]"#, r#"[0, 1e2]"#] {
        let out = render_chart(&with(ok), &strict());
        assert_eq!(out.error, None, "{ok}: {:?}", out.diagnostics);
    }
    for (bad, path) in [
        (r#"[0, 80]"#, "`/y/domain/1`: the normalised stack `/marks/0` draws on a 0–100 percent axis, so this end must be 100; found \"80\""),
        (r#"["-10", 100]"#, "`/y/domain/0`: the normalised stack `/marks/0` draws on a 0–100 percent axis, so this end must be 0; found \"-10\""),
        (r#"[0, "100.0000000000000001"]"#, "`/y/domain/1`:"),
    ] {
        let d = check_chart(&with(bad), false);
        let errors: Vec<_> = d.iter().filter(|d| d.severity == Severity::Error).collect();
        assert_eq!(errors.len(), 1, "{bad}: {errors:?}");
        assert_eq!(errors[0].code, "E022");
        assert!(errors[0].message.starts_with(path), "{}", errors[0].message);
    }
}

/// Other marks on the value axis read in percent and must fit 0 to 100.
#[test]
fn other_marks_on_the_axis_read_percent() {
    let g = geometry(SHARE, 640.0);
    let p = g.plot;
    let Shape::Segment { y1, y2, .. } = g.marks[1].items[0].shape else {
        panic!("rule")
    };
    assert_eq!(y1, y2);
    assert!((y1 - (p.y + p.h / 2.0)).abs() < 1e-9, "{y1}");
    // A plain stack beside a normalised one sums on the same 0–100 axis.
    let src = r#"{"chart":1,"title":"t","x":{"type":"band"},"y":{"type":"linear"},
        "data":[{"k":"a","s":"p","v":60},{"k":"a","s":"q","v":50},{"k":"b","s":"p","w":1}],
        "marks":[{"type":"bar","x":"k","y":"w","series":"s","stack":"normalize"},
                 {"type":"bar","x":"k","y":"v","series":"s","stack":true}]}"#;
    let d = check_chart(src, false);
    let errors: Vec<_> = d.iter().filter(|d| d.severity == Severity::Error).collect();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(
        errors[0]
            .message
            .starts_with("`/marks/1`: the stack at \"a\" reaches 110 with series \"q\", outside the 0–100 percent axis of `/marks/0`"),
        "{}",
        errors[0].message
    );
}

#[test]
fn normalised_stack_errors_name_their_json_path() {
    for (src, code, path) in [
        (
            include_str!("fixtures/chart/invalid/normalize-negative.json"),
            "E022",
            "`/data/3/revenue`: a normalised stack needs values at or above zero, found \"-2.4\"",
        ),
        (
            include_str!("fixtures/chart/invalid/normalize-zero-total.json"),
            "E022",
            "`/data/2/revenue`: the normalised stack at \"Q2\" in `/marks/0` sums to zero",
        ),
        (
            include_str!("fixtures/chart/invalid/normalize-domain.json"),
            "E022",
            "`/y/domain/1`: the normalised stack `/marks/0` draws on a 0–100 percent axis",
        ),
        (
            include_str!("fixtures/chart/invalid/normalize-keyword.json"),
            "E021",
            "`/marks/0/stack`: expected true, false or \"normalize\"",
        ),
        (
            include_str!("fixtures/chart/invalid/normalize-outside.json"),
            "E022",
            "`/marks/1`: 1000 lies outside the 0–100 percent axis of `/marks/0`",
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

/// The rules of `stack: true` hold for `stack: "normalize"`.
#[test]
fn normalised_stacks_follow_the_stacking_rules() {
    let chart = |marks: &str, data: &str, y: &str| {
        format!(
            r#"{{"chart":1,"title":"t","x":{{"type":"band"}},"y":{y},"data":{data},"marks":[{marks}]}}"#
        )
    };
    let data = r#"[{"k":"a","s":"p","v":1,"w":2},{"k":"a","s":"q","v":3,"w":4}]"#;
    let linear = r#"{"type":"linear"}"#;
    for (marks, y, code, message) in [
        (
            r#"{"type":"bar","x":"k","y":"v","stack":"normalize"}"#,
            linear,
            "E021",
            "`/marks/0/stack`: stacking needs `series`",
        ),
        (
            r#"{"type":"line","x":"k","y":"v","series":"s","stack":"normalize"}"#,
            linear,
            "E021",
            "`/marks/0/stack`: does not apply to a line mark",
        ),
        (
            r#"{"type":"area","x":"k","y":"v","y2":"w","series":"s","stack":"normalize"}"#,
            linear,
            "E021",
            "`/marks/0/stack`: an area with `y2`",
        ),
        (
            r#"{"type":"bar","x":"k","y":"v","series":"s","label":"s","stack":"normalize"}"#,
            linear,
            "E021",
            "`/marks/0/label`: a stacked bar does not take `label`",
        ),
        (
            r#"{"type":"area","x":"k","y":"v","series":"s","stack":"normalize","total":true}"#,
            linear,
            "E021",
            "`/marks/0/total`: does not apply",
        ),
        (
            r#"{"type":"bar","x":"k","y":"v","series":"s","stack":"Normalize"}"#,
            linear,
            "E021",
            "`/marks/0/stack`: expected true, false or \"normalize\"",
        ),
        (
            r#"{"type":"bar","x":"k","y":"v","series":"s","stack":"normalize"}"#,
            r#"{"type":"log"}"#,
            "E021",
            "`/marks/0`: a bar draws from zero",
        ),
        (
            r#"{"type":"bar","x":"k","y":{"value":-1},"series":"s","stack":"normalize"}"#,
            linear,
            "E022",
            "`/marks/0/y/value`: a normalised stack needs values at or above zero, found \"-1\"",
        ),
    ] {
        let src = chart(marks, data, y);
        let d = check_chart(&src, false);
        let errors: Vec<_> = d.iter().filter(|d| d.severity == Severity::Error).collect();
        // A negative constant is reported once, not once per row.
        assert_eq!(errors.len(), 1, "{marks}: {errors:?}");
        assert_eq!(errors[0].code, code, "{marks}");
        assert!(
            errors[0].message.starts_with(message),
            "{}",
            errors[0].message
        );
    }
    // A stacked area still needs every series at every x.
    let src = chart(
        r#"{"type":"area","x":"k","y":"v","series":"s","stack":"normalize"}"#,
        r#"[{"k":"a","s":"p","v":1},{"k":"a","s":"q","v":3},{"k":"b","s":"p","v":2}]"#,
        linear,
    )
    .replace(r#""x":{"type":"band"}"#, r#""x":{"type":"linear"}"#)
    .replace(r#""k":"a""#, r#""k":1"#)
    .replace(r#""k":"b""#, r#""k":2"#);
    let d = check_chart(&src, false);
    assert!(
        d.iter()
            .any(|d| d.code == "E022" && d.message.contains("series \"q\" has none at \"2\"")),
        "{d:?}"
    );
}

/// A segment's title reads its share right after its value, on whichever axis the value
/// lies, so the title holds the crosshair's `{value} ({share})` text as one run.
#[test]
fn the_share_follows_the_value_in_either_orientation() {
    let first_title = |src: &str| {
        let svg = render_chart(src, &strict()).svg.unwrap();
        let entry = svg.split("<g class=\"merlion-chart-item ").nth(1).unwrap();
        String::from(title(entry))
    };
    assert_eq!(first_title(REVENUE), "Cloud: Q1 2025, 412.6 (34.4%)");
    assert_eq!(first_title(SURVEY), "Raise a lot: 98 (31.4%), Banking");
    // The same bars on the other orientation move the value, and the share with it.
    let vertical = SURVEY
        .replacen(r#""x": {"type": "linear""#, r#""y": {"type": "linear""#, 1)
        .replacen(r#""y": {"type": "band"}"#, r#""x": {"type": "band"}"#, 1)
        .replacen(
            r#""y": "industry", "x": "respondents""#,
            r#""x": "industry", "y": "respondents""#,
            1,
        );
    assert_eq!(first_title(&vertical), "Raise a lot: Banking, 98 (31.4%)");
}

/// A normalised item costs what a stacked item costs: one unit to draw and one for its
/// sums and shares. Its share counts twice toward the drawn text, at 6 bytes each.
#[test]
fn normalised_stacks_stay_within_fuel_and_text_limits() {
    let plain = REVENUE.replacen(r#""stack": "normalize""#, r#""stack": true"#, 1);
    let a = render_chart(REVENUE, &strict());
    let b = render_chart(&plain, &strict());
    assert_eq!(a.fuel_used, b.fuel_used);
    assert_eq!(a.fuel_used, 1 + 2 * 32);
    let out = render_chart(
        REVENUE,
        &RenderOptions {
            fuel: 64,
            ..strict()
        },
    );
    assert!(matches!(
        out.error,
        Some(merlion_render::RenderError::TooLarge { what: "fuel" })
    ));

    // Rows whose drawn text fills the limit exactly with a plain stack fail once the
    // shares are counted. Per row, the one-byte category and value and the constant
    // series each count twice.
    let limit = resolve::MAX_DRAWN_TEXT_BYTES;
    let rows = 1_024usize;
    let series_len = (limit / rows - 4) / 2;
    let series = "s".repeat(series_len);
    assert_eq!(rows * (4 + 2 * series_len), limit);
    let data: Vec<String> = (0..rows)
        .map(|i| format!(r#"{{"k":"{}","v":1}}"#, i % 10))
        .collect();
    let src = |stack: &str| {
        format!(
            r#"{{"chart":1,"title":"t","x":{{"type":"band"}},"y":{{"type":"linear"}},"data":[{}],"marks":[{{"type":"bar","x":"k","y":"v","series":{{"value":"{series}"}},"stack":{stack}}}]}}"#,
            data.join(",")
        )
    };
    let fits = |stack: &str| {
        let s = src(stack);
        let mut diagnostics = Diagnostics::new(false);
        let parsed = spec::read(&s, 64, &mut diagnostics).expect("spec");
        let mut fuel = Fuel::new(1_000_000);
        resolve::resolve(&s, &parsed, &mut diagnostics, &mut fuel)
    };
    assert!(fits("true").is_ok());
    assert!(matches!(
        fits("\"normalize\""),
        Err(merlion_render::RenderError::TooLarge { what: "chart text" })
    ));
}

/// A normalised stack costs a constant factor of the same plain stack, however many digits
/// its sums span. Alternating `1e307` and `1e-323` gives every sum 631 digits. Each
/// segment end is one ratio, decided from the leading digits; a binary search per ratio,
/// about 70 products of the whole sum per segment, takes 17× the plain stack here.
#[test]
fn normalised_stacks_cost_what_plain_stacks_cost() {
    // The most rows `data` holds: 10 000.
    const XS: usize = 1_250;
    let data: Vec<String> = (0..XS)
        .flat_map(|x| {
            (0..8).map(move |s| {
                let v = if s % 2 == 0 { "1e307" } else { "1e-323" };
                format!(r#"{{"k":{x},"s":"s{s}","v":{v}}}"#)
            })
        })
        .collect();
    let src = |stack: &str| {
        format!(
            r#"{{"chart":1,"title":"t","x":{{"type":"linear"}},"y":{{"type":"linear"}},"data":[{}],"marks":[{{"type":"area","x":"k","y":"v","series":"s","stack":{stack}}}]}}"#,
            data.join(",")
        )
    };
    let time = |src: &str| {
        let mut diagnostics = Diagnostics::new(false);
        let parsed = spec::read(src, 64, &mut diagnostics)
            .unwrap_or_else(|| panic!("{:?}", diagnostics.items));
        let mut fuel = Fuel::new(1_000_000);
        let t = std::time::Instant::now();
        let r = resolve::resolve(src, &parsed, &mut diagnostics, &mut fuel).unwrap();
        let elapsed = t.elapsed();
        assert!(r.is_some(), "{:?}", diagnostics.items);
        elapsed
    };
    let (plain, normalised) = (src("true"), src("\"normalize\""));
    // Each shape twice, keeping the faster run, so a cold cache or a descheduled first
    // run cannot decide the comparison.
    let p = time(&plain).min(time(&plain));
    let n = time(&normalised).min(time(&normalised));
    // 3× leaves room for the shares, which a plain stack does not compute.
    assert!(
        n <= p * 3 + core::time::Duration::from_millis(50),
        "{} normalised items took {n:?}, the same plain stack took {p:?}",
        XS * 8
    );
}

/// Native renders repeat byte for byte at every width.
#[test]
fn renders_are_byte_identical() {
    for (name, src, ..) in FIXTURES {
        for width in [320.0, 640.0, 960.0] {
            let opts = RenderOptions {
                target_width: width,
                ..strict()
            };
            assert_eq!(
                render_chart(src, &opts).svg,
                render_chart(src, &opts).svg,
                "{name} {width}"
            );
        }
    }
}
