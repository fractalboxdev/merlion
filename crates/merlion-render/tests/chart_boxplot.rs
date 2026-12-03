//! Box plots through the public core API (specs/chart.md#box-plots).

use merlion_render::chart::boxplot::{sort_units, Summary};
use merlion_render::chart::layout::{ChartGeometry, ItemGeom, MarkGeom, PointGeom, Shape};
use merlion_render::chart::resolve::Resolved;
use merlion_render::chart::{layout, resolve, spec};
use merlion_render::fuel::Fuel;
use merlion_render::geometry::gantt::TextGeom;
use merlion_render::{check_chart, render_chart, Diagnostics, RenderOptions, Severity};

const MULTIPLES: &str = include_str!("fixtures/chart/boxplot-multiples.json");
const LATENCY: &str = include_str!("fixtures/chart/boxplot-latency.json");
const SALARIES: &str = include_str!("fixtures/chart/boxplot-salaries.json");
const FIXTURES: [(&str, &str); 3] = [
    ("boxplot-multiples", MULTIPLES),
    ("boxplot-latency", LATENCY),
    ("boxplot-salaries", SALARIES),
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

fn boxplot(g: &ChartGeometry) -> &MarkGeom {
    g.marks
        .iter()
        .find(|m| m.kind == spec::MarkType::Boxplot)
        .expect("a box plot mark")
}

/// The positions along the value axis of a box's geometry: lower whisker end, q1, median,
/// q3 and upper whisker end, then the box's centre and width across, and its outliers.
struct Drawn<'a> {
    horizontal: bool,
    at: [f64; 5],
    centre: f64,
    width: f64,
    outliers: &'a [PointGeom],
}

fn drawn(it: &ItemGeom) -> Drawn<'_> {
    match &it.shape {
        Shape::BoxPlot {
            horizontal,
            centre,
            width,
            lower,
            q1,
            median,
            q3,
            upper,
            outliers,
        } => Drawn {
            horizontal: *horizontal,
            at: [*lower, *q1, *median, *q3, *upper],
            centre: *centre,
            width: *width,
            outliers,
        },
        other => panic!("not a box: {other:?}"),
    }
}

fn attr<'a>(markup: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {name}=\"");
    let i = markup.find(&key)? + key.len();
    Some(&markup[i..i + markup[i..].find('"')?])
}

fn title(markup: &str) -> &str {
    let i = markup.find("<title>").unwrap() + "<title>".len();
    &markup[i..i + markup[i..].find("</title>").unwrap()]
}

/// Every box item's markup, from its opening tag to the end of its last outlier, in order.
fn items(svg: &str) -> Vec<&str> {
    let mark = svg
        .split("<g class=\"merlion-chart-mark merlion-chart-boxplot merlion-chart-bar\"")
        .nth(1)
        .expect("a box plot mark group");
    let mark = &mark[..mark.find("\n").unwrap()];
    let starts: Vec<usize> = mark
        .match_indices("<g class=\"merlion-chart-item ")
        .map(|(i, _)| i)
        .collect();
    starts
        .iter()
        .enumerate()
        .map(|(k, &i)| &mark[i..starts.get(k + 1).copied().unwrap_or(mark.len())])
        .collect()
}

fn chart(x: &str, y: &str, data: &str, mark: &str) -> String {
    format!(r#"{{"chart":1,"title":"t","x":{x},"y":{y},"data":[{data}],"marks":[{mark}]}}"#)
}

const BAND: &str = r#"{"type":"band"}"#;
const LINEAR: &str = r#"{"type":"linear"}"#;

/// One category `a` holding `values`, each written as given (a JSON string or number).
fn one_box(values: &[&str]) -> String {
    let data: Vec<String> = values
        .iter()
        .map(|v| format!(r#"{{"c":"a","v":{v}}}"#))
        .collect();
    chart(
        BAND,
        LINEAR,
        &data.join(","),
        r#"{"type":"boxplot","x":"c","y":"v"}"#,
    )
}

/// The seven statistics of the one box of `src`, as printed.
fn printed(src: &str) -> Vec<String> {
    let (r, _) = stages(src, 480.0);
    let b = &r.marks[0].boxes[0];
    b.statistics()
        .iter()
        .map(|(_, v)| v.raw.to_string())
        .collect()
}

/// Type 7 statistics of decimal values with at most `p` fractional digits, computed
/// independently in scaled integers: each value times `10^p`, each statistic times
/// `8 × 10^p`, so quarters and 1.5 interquartile ranges stay whole. Returns min, q1,
/// median, q3, max and the whisker ends as exact decimals with at least `p` fractional
/// digits, then the outliers in value order, as written.
fn reference<'a>(values: &[&'a str]) -> (Vec<String>, Vec<&'a str>) {
    let p = values
        .iter()
        .map(|v| v.split_once('.').map_or(0, |(_, f)| f.len()))
        .max()
        .unwrap() as u32;
    let scaled = |v: &str| -> i128 {
        let (int, frac) = v.split_once('.').unwrap_or((v, ""));
        let digits = format!("{int}{frac:0<width$}", width = p as usize);
        digits.parse().unwrap()
    };
    let mut written: Vec<(i128, &str)> = values.iter().map(|v| (scaled(v), *v)).collect();
    written.sort_by_key(|w| w.0);
    let xs: Vec<i128> = written.iter().map(|w| w.0).collect();
    let n = xs.len();
    let q8 = |k: usize| {
        let h4 = (n - 1) * k;
        let (j, f) = (h4 / 4, (h4 % 4) as i128);
        if f == 0 {
            8 * xs[j]
        } else {
            2 * (xs[j] * (4 - f) + xs[j + 1] * f)
        }
    };
    let (q1, med, q3) = (q8(1), q8(2), q8(3));
    let reach = (q3 - q1) / 2 * 3;
    let inside: Vec<i128> = xs
        .iter()
        .map(|x| 8 * x)
        .filter(|x| *x >= q1 - reach && *x <= q3 + reach)
        .collect();
    let outliers: Vec<&str> = written
        .iter()
        .filter(|(x, _)| 8 * x < q1 - reach || 8 * x > q3 + reach)
        .map(|w| w.1)
        .collect();
    let lower = inside[0].min(q1);
    let upper = inside[inside.len() - 1].max(q3);
    // v / (8 × 10^p) is v × 125 / 10^(p + 3); trailing zeros go down to p places.
    let text = |v: i128| {
        let neg = v < 0;
        let mut digits = format!("{:0>width$}", (v.abs() * 125), width = p as usize + 4);
        let mut places = p as usize + 3;
        while places > p as usize && digits.ends_with('0') {
            digits.pop();
            places -= 1;
        }
        let (int, frac) = digits.split_at(digits.len() - places);
        let mut s = String::from(if neg { "-" } else { "" });
        s.push_str(int);
        if places > 0 {
            s.push('.');
            s.push_str(frac);
        }
        s
    };
    (
        vec![
            text(8 * xs[0]),
            text(q1),
            text(med),
            text(q3),
            text(8 * xs[n - 1]),
            text(lower),
            text(upper),
        ],
        outliers,
    )
}

/// A box's category and series.
type Key = (String, Option<String>);

/// The value texts of each box of a fixture, keyed by category and series.
fn groups(src: &str) -> Vec<(Key, Vec<String>)> {
    let v: serde_like::Json = serde_like::parse(src);
    let mark = &v.get("marks").items()[0];
    let horizontal = v.get("y").get("type").text() == "band";
    let (cat, val) = if horizontal { ("y", "x") } else { ("x", "y") };
    let (cat, val) = (mark.get(cat).text(), mark.get(val).text());
    let series = mark.opt("series").map(|s| s.text());
    let mut out: Vec<(Key, Vec<String>)> = Vec::new();
    for row in v.get("data").items() {
        let key = (
            row.get(&cat).text(),
            series.as_ref().map(|s| row.get(s).text()),
        );
        match out.iter_mut().find(|(k, _)| *k == key) {
            Some((_, vals)) => vals.push(row.get(&val).text()),
            None => out.push((key, vec![row.get(&val).text()])),
        }
    }
    out
}

/// A minimal reader for the fixtures' JSON: objects, arrays, strings and numbers.
mod serde_like {
    pub enum Json {
        Obj(Vec<(String, Json)>),
        Arr(Vec<Json>),
        Text(String),
    }

    impl Json {
        pub fn opt(&self, k: &str) -> Option<&Json> {
            match self {
                Json::Obj(m) => m.iter().find(|(n, _)| n == k).map(|(_, v)| v),
                _ => None,
            }
        }
        pub fn get(&self, k: &str) -> &Json {
            self.opt(k).unwrap_or_else(|| panic!("no member {k}"))
        }
        pub fn items(&self) -> &[Json] {
            match self {
                Json::Arr(a) => a,
                _ => panic!("not an array"),
            }
        }
        pub fn text(&self) -> String {
            match self {
                Json::Text(t) => t.clone(),
                _ => panic!("not a scalar"),
            }
        }
    }

    pub fn parse(src: &str) -> Json {
        let b = src.as_bytes();
        let mut i = 0;
        value(b, &mut i)
    }

    fn ws(b: &[u8], i: &mut usize) {
        while b[*i].is_ascii_whitespace() {
            *i += 1;
        }
    }

    fn value(b: &[u8], i: &mut usize) -> Json {
        ws(b, i);
        match b[*i] {
            b'{' => {
                *i += 1;
                let mut m = Vec::new();
                loop {
                    ws(b, i);
                    if b[*i] == b'}' {
                        *i += 1;
                        return Json::Obj(m);
                    }
                    let Json::Text(k) = value(b, i) else {
                        panic!("key")
                    };
                    ws(b, i);
                    *i += 1;
                    m.push((k, value(b, i)));
                    ws(b, i);
                    if b[*i] == b',' {
                        *i += 1;
                    }
                }
            }
            b'[' => {
                *i += 1;
                let mut a = Vec::new();
                loop {
                    ws(b, i);
                    if b[*i] == b']' {
                        *i += 1;
                        return Json::Arr(a);
                    }
                    a.push(value(b, i));
                    ws(b, i);
                    if b[*i] == b',' {
                        *i += 1;
                    }
                }
            }
            b'"' => {
                *i += 1;
                let s = *i;
                while b[*i] != b'"' {
                    *i += 1;
                }
                *i += 1;
                Json::Text(String::from_utf8(b[s..*i - 1].to_vec()).unwrap())
            }
            _ => {
                let s = *i;
                while !matches!(b[*i], b',' | b'}' | b']') && !b[*i].is_ascii_whitespace() {
                    *i += 1;
                }
                Json::Text(String::from_utf8(b[s..*i].to_vec()).unwrap())
            }
        }
    }
}

#[test]
fn boxplot_fixtures_render_strictly() {
    for (name, src) in FIXTURES {
        for width in WIDTHS {
            let out = render_chart(src, &opts(width));
            assert_eq!(out.error, None, "{name}: {:?}", out.diagnostics);
            assert!(out.diagnostics.is_empty(), "{name}: {:?}", out.diagnostics);
        }
        assert!(
            check_chart(src, true)
                .iter()
                .all(|d| d.severity != Severity::Error),
            "{name}"
        );
    }
}

/// Every box's statistics equal an independent exact computation of type 7 quartiles and
/// Tukey whiskers, in attributes, tooltips and the outline, and its outliers are exactly
/// the values beyond the whiskers' fences, each with its value as written.
#[test]
fn statistics_are_exact_type_7_quartiles_and_tukey_whiskers() {
    for (name, src) in FIXTURES {
        let (r, _) = stages(src, 720.0);
        let m = &r.marks[0];
        let groups = groups(src);
        assert_eq!(m.boxes.len(), groups.len(), "{name}");
        let out = render_chart(src, &opts(720.0));
        let svg = out.svg.unwrap();
        let outline = out.outline.unwrap();
        let boxes = items(&svg);
        assert_eq!(boxes.len(), groups.len(), "{name}");
        // Boxes draw in category order, then series order; the fixtures list rows that way.
        let order = |b: &Summary| {
            let cats = if m.horizontal { &r.y } else { &r.x };
            (
                cats.categories[b.category].to_string(),
                b.series.map(|s| r.series[s].to_string()),
            )
        };
        for ((b, ((cat, series), values)), markup) in m.boxes.iter().zip(&groups).zip(&boxes) {
            assert_eq!(order(b), (cat.clone(), series.clone()), "{name}");
            let refs: Vec<&str> = values.iter().map(String::as_str).collect();
            let (want, outliers) = reference(&refs);
            let got: Vec<String> = b
                .statistics()
                .iter()
                .map(|(_, v)| v.raw.to_string())
                .collect();
            assert_eq!(got, want, "{name} {cat} {series:?}");
            assert_eq!(b.n, values.len());
            // Outliers: the values beyond the fences, in value order, as written.
            let written: Vec<&str> = b
                .outliers
                .iter()
                .map(|&i| {
                    let it = &m.items[i];
                    let v = if m.horizontal { &it.x } else { &it.y };
                    &*v.as_ref().unwrap().raw
                })
                .collect();
            assert_eq!(written, outliers, "{name} {cat}");
            // The attributes carry each statistic as printed; the value axis carries the
            // median and the band axis the category.
            let (key, value) = if m.horizontal {
                ("data-merlion-y", "data-merlion-x")
            } else {
                ("data-merlion-x", "data-merlion-y")
            };
            assert_eq!(attr(markup, key), Some(cat.as_str()));
            assert_eq!(attr(markup, value), Some(want[2].as_str()));
            for (a, w) in [
                ("data-merlion-min", &want[0]),
                ("data-merlion-q1", &want[1]),
                ("data-merlion-q3", &want[3]),
                ("data-merlion-max", &want[4]),
                ("data-merlion-lower", &want[5]),
                ("data-merlion-upper", &want[6]),
            ] {
                assert_eq!(attr(markup, a), Some(w.as_str()), "{name} {cat} {a}");
            }
            assert_eq!(
                attr(markup, "data-merlion-n"),
                Some(values.len().to_string().as_str())
            );
            assert_eq!(attr(markup, "data-merlion-series"), series.as_deref());
            let head = series.as_ref().map_or(String::new(), |s| format!("{s}: "));
            assert_eq!(
                title(markup),
                format!(
                    "{head}{cat} | n {} | min {} | q1 {} | median {} | q3 {} | max {} | whiskers {} to {}",
                    values.len(),
                    want[0],
                    want[1],
                    want[2],
                    want[3],
                    want[4],
                    want[5],
                    want[6]
                )
                .replace('&', "&amp;")
            );
            // Each outlier is a group with its row and its value as written.
            let rings: Vec<&str> = markup
                .split("<g class=\"merlion-chart-outlier\"")
                .skip(1)
                .collect();
            assert_eq!(rings.len(), written.len(), "{name} {cat}");
            for (ring, w) in rings.iter().zip(&written) {
                assert_eq!(attr(ring, value), Some(*w));
                assert!(attr(ring, "data-merlion-row").is_some());
            }
            let line = format!(
                "{cat}{} | {} | {}",
                series.as_ref().map_or(String::new(), |s| format!(" | {s}")),
                values.len(),
                want.join(" | ")
            );
            assert!(outline.lines().any(|l| l == line), "{name}: {line}");
        }
    }
}

/// The outline lists the rows, then one table per box plot with a header naming each
/// column.
#[test]
fn the_outline_adds_a_table_of_boxes() {
    let outline = render_chart(MULTIPLES, &opts(720.0)).outline.unwrap();
    let lines: Vec<&str> = outline.lines().collect();
    assert!(lines[0].starts_with("Chart. Software trades at twice"));
    assert!(lines[0].ends_with(" 158 rows."));
    assert_eq!(lines[1], "sector | ev_ebitda");
    assert_eq!(lines.len(), 2 + 158 + 1 + 6);
    assert_eq!(
        lines[160],
        "sector | n | min | q1 | median | q3 | max | lower whisker | upper whisker"
    );
    assert_eq!(
        lines[161],
        "Software | 31 | 9.6 | 17.7 | 22.6 | 28.35 | 71.2 | 9.6 | 34.2"
    );
    let latency = render_chart(LATENCY, &opts(720.0)).outline.unwrap();
    assert!(latency.contains(
        "\nregion | percentile | n | min | q1 | median | q3 | max | lower whisker | upper whisker\nUS East | p50 | 30 | 32 | 35.25 | 38 | 40.75 | 48 | 32 | 48\nUS East | p95 | 30 | 105 | 142 | 152.5 | 170.5 | 520 | 105 | 211\n"
    ));
}

/// Box tables follow the stacked bars' totals tables, whatever the marks' order.
#[test]
fn box_tables_follow_the_totals_tables() {
    let src = chart(
        BAND,
        LINEAR,
        r#"{"c":"a","s":"p","v":1},{"c":"a","s":"q","v":2},{"c":"b","s":"p","v":3},{"c":"b","s":"q","v":4},{"c":"a","w":"5"},{"c":"a","w":"7"},{"c":"b","w":"6"}"#,
        r#"{"type":"boxplot","x":"c","y":"w"},{"type":"bar","x":"c","y":"v","series":"s","stack":true,"total":true}"#,
    );
    let out = render_chart(&src, &opts(480.0));
    assert_eq!(out.error, None, "{:?}", out.diagnostics);
    let outline = out.outline.unwrap();
    assert!(
        outline.ends_with(
            "\nc | total\na | 3\nb | 7\nc | n | min | q1 | median | q3 | max | lower whisker | upper whisker\na | 2 | 5 | 5.5 | 6 | 6.5 | 7 | 5 | 7\nb | 1 | 6 | 6 | 6 | 6 | 6 | 6 | 6"
        ),
        "{outline}"
    );
}

/// Quartiles interpolate between order statistics in quarter steps (type 7), and the median
/// of an even count is the exact mean of the two middle values.
#[test]
fn quartiles_follow_type_7() {
    let cases: [(&[&str], [&str; 7]); 6] = [
        (&["7"], ["7", "7", "7", "7", "7", "7", "7"]),
        (&["1", "2"], ["1", "1.25", "1.5", "1.75", "2", "1", "2"]),
        (&["3", "1", "2"], ["1", "1.5", "2", "2.5", "3", "1", "3"]),
        (
            &["4", "2", "1", "3"],
            ["1", "1.75", "2.5", "3.25", "4", "1", "4"],
        ),
        (
            &["1", "2", "3", "4", "5"],
            ["1", "2", "3", "4", "5", "1", "5"],
        ),
        // Excel's QUARTILE.INC and NumPy's default give 25.5, 40 and 42.5 here.
        (
            &[
                "6", "47", "49", "15", "42", "41", "7", "39", "43", "40", "36",
            ],
            ["6", "25.5", "40", "42.5", "49", "6", "49"],
        ),
    ];
    for (values, want) in cases {
        let data: Vec<String> = values.iter().map(|v| format!("\"{v}\"")).collect();
        let refs: Vec<&str> = data.iter().map(String::as_str).collect();
        assert_eq!(printed(&one_box(&refs)), want, "{values:?}");
    }
    // The decimal mean of two middle values, where binary64 would print 0.2.
    assert_eq!(
        printed(&one_box(&["\"0.1000000000000000000001\"", "\"0.3\""]))[2],
        "0.20000000000000000000005"
    );
    assert_eq!(printed(&one_box(&["\"0.1\"", "\"0.2\""]))[2], "0.15");
}

/// A whisker reaches the furthest value within 1.5 interquartile ranges of the box,
/// compared exactly; a value on the fence is inside, one beyond it by 10^-19 is not.
#[test]
fn whiskers_reach_the_furthest_value_inside_the_fences() {
    // q1 = 10 and q3 = 20, so the fences are -5 and 35.
    let base = ["10", "10", "15", "20", "20"];
    let with = |extra: &[&str]| {
        let all: Vec<String> = base
            .iter()
            .chain(extra)
            .map(|v| format!("\"{v}\""))
            .collect();
        let refs: Vec<&str> = all.iter().map(String::as_str).collect();
        one_box(&refs)
    };
    // Seven values: q1 at h = 1.5 and q3 at h = 4.5.
    let src = with(&["-5", "35"]);
    let (r, _) = stages(&src, 480.0);
    let b = &r.marks[0].boxes[0];
    assert_eq!((&*b.q1.raw, &*b.q3.raw), ("10", "20"));
    assert_eq!((&*b.lower.raw, &*b.upper.raw), ("-5", "35"));
    assert!(b.outliers.is_empty());
    let src = with(&["-5.0000000000000000001", "35.0000000000000000001"]);
    let (r, _) = stages(&src, 480.0);
    let b = &r.marks[0].boxes[0];
    assert_eq!(
        (&*b.lower.raw, &*b.upper.raw),
        ("10.0000000000000000000", "20.0000000000000000000")
    );
    assert_eq!(b.outliers.len(), 2);
    assert_eq!(
        r.marks[0].items[b.outliers[0]]
            .y
            .as_ref()
            .unwrap()
            .raw
            .as_ref(),
        "-5.0000000000000000001"
    );
}

/// With no value between a fence and the box edge, the whisker ends at the edge instead
/// of running into the box: 0, 10, 10, 10 has q1 = 7.5 and the fence at 3.75.
#[test]
fn a_whisker_never_runs_into_the_box() {
    let p = printed(&one_box(&["0", "10", "10", "10"]));
    assert_eq!(p, ["0", "7.5", "10", "10", "10", "7.5", "10"]);
    let (r, g) = stages(&one_box(&["0", "10", "10", "10"]), 480.0);
    assert_eq!(r.marks[0].boxes[0].outliers.len(), 1);
    let d = drawn(&boxplot(&g).items[0]);
    assert_eq!(d.at[0], d.at[1], "the lower whisker has no length");
    assert_eq!(d.outliers.len(), 1);
}

/// Statistics print in plain decimal notation with the mark's precision, the most
/// fractional digits any of its values has, or more where the exact value needs them.
/// Equal values written differently compare equal; an outlier keeps its own text.
#[test]
fn statistics_print_with_the_marks_precision() {
    let p = printed(&one_box(&["\"1.50\"", "\"2\"", "\"3\"", "\"4\""]));
    assert_eq!(p, ["1.50", "1.875", "2.50", "3.25", "4.00", "1.50", "4.00"]);
    let p = printed(&one_box(&["1e2", "2E2", "3e+2"]));
    assert_eq!(p, ["100", "150", "200", "250", "300", "100", "300"]);
    // A second category's precision applies to every box of the mark.
    let src = chart(
        BAND,
        LINEAR,
        r#"{"c":"a","v":1},{"c":"a","v":3},{"c":"b","v":"2.125"}"#,
        r#"{"type":"boxplot","x":"c","y":"v"}"#,
    );
    let (r, _) = stages(&src, 480.0);
    let a: Vec<&str> = r.marks[0].boxes[0]
        .statistics()
        .iter()
        .map(|(_, v)| &*v.raw)
        .collect();
    assert_eq!(
        a,
        ["1.000", "1.500", "2.000", "2.500", "3.000", "1.000", "3.000"]
    );
    // "48.25" and "48.250" are one value; the outlier keeps "900.0".
    let src = one_box(&[
        "\"48.25\"",
        "\"48.250\"",
        "\"48.25\"",
        "\"48.2500\"",
        "\"900.0\"",
    ]);
    let (r, _) = stages(&src, 480.0);
    let b = &r.marks[0].boxes[0];
    assert_eq!((&*b.q1.raw, &*b.q3.raw), ("48.2500", "48.2500"));
    assert_eq!(b.outliers.len(), 1);
    let svg = render_chart(&src, &opts(480.0)).svg.unwrap();
    assert!(svg.contains("<g class=\"merlion-chart-outlier\" data-merlion-row=\"4\" data-merlion-x=\"a\" data-merlion-y=\"900.0\"><title>a, 900.0</title>"));
}

/// Values that differ only far beyond binary64 precision sort and interpolate exactly, and
/// long values stay linear in their length: each value takes part in a bounded number of
/// comparisons, each reading at most the shorter value's digits.
#[test]
fn long_values_order_and_interpolate_exactly() {
    let long = |tail: &str| format!("\"1.{}{tail}\"", "0".repeat(300));
    let values = [long("3"), long("1"), long("4"), long("1"), long("5")];
    let refs: Vec<&str> = values.iter().map(String::as_str).collect();
    let p = printed(&one_box(&refs));
    let want = |tail: &str| format!("1.{}{tail}", "0".repeat(300));
    assert_eq!(p[0], want("1"));
    assert_eq!(p[1], want("1"));
    assert_eq!(p[2], want("3"));
    assert_eq!(p[3], want("4"));
    assert_eq!(p[4], want("5"));
    // 2,000 values of 400 digits each in one box: about 0.8 MB of digits.
    let many: Vec<String> = (0..2_000)
        .map(|i| format!("\"{}.{:0>399}\"", 7, (i * 7_919) % 2_000))
        .collect();
    let refs: Vec<&str> = many.iter().map(String::as_str).collect();
    let src = one_box(&refs);
    let out = render_chart(
        &src,
        &RenderOptions {
            limits: merlion_render::Limits {
                input_bytes: 4 << 20,
                ..Default::default()
            },
            ..opts(480.0)
        },
    );
    assert_eq!(out.error, None, "{:?}", out.diagnostics);
    // q1 lies at h = 1999 / 4 = 499.75 between the 500th and 501st values, 499 and 500.
    let svg = out.svg.unwrap();
    let q1 = attr(&svg, "data-merlion-q1").unwrap();
    assert_eq!(q1, format!("7.{:0>399}75", 499));
}

/// One unit per mark, and per value one unit plus `⌈log2 R⌉` for its share of the sort,
/// where `R` is the number of rows the mark draws.
#[test]
fn fuel_charges_each_value_for_its_share_of_the_sort() {
    assert_eq!(sort_units(0), 0);
    assert_eq!(sort_units(1), 0);
    assert_eq!(sort_units(2), 1);
    assert_eq!(sort_units(3), 2);
    assert_eq!(sort_units(8), 3);
    assert_eq!(sort_units(9), 4);
    assert_eq!(sort_units(10_000), 14);
    let out = render_chart(MULTIPLES, &opts(720.0));
    assert_eq!(out.fuel_used, 1 + 158 * (1 + 8));
    let out = render_chart(LATENCY, &opts(720.0));
    assert_eq!(out.fuel_used, 1 + 300 * (1 + 9));
    // A skipped row costs nothing: 8 values, one null.
    let src = one_box(&["1", "2", "3", "4", "5", "6", "7", "null", "9"]);
    let out = render_chart(
        &src,
        &RenderOptions {
            strict: false,
            ..opts(480.0)
        },
    );
    assert_eq!(out.fuel_used, 1 + 8 * (1 + 3));
    let starved = render_chart(
        MULTIPLES,
        &RenderOptions {
            fuel: 158 * 9,
            ..opts(720.0)
        },
    );
    assert!(matches!(
        starved.error,
        Some(merlion_render::RenderError::TooLarge { what: "fuel" })
    ));
}

/// A statistic's printed length counts toward the drawn text limit before it is built.
#[test]
fn statistics_count_toward_the_text_limit() {
    let src = one_box(&["1", "2", "0e-9999999"]);
    let out = render_chart(&src, &opts(480.0));
    assert!(matches!(
        out.error,
        Some(merlion_render::RenderError::TooLarge { what: "chart text" })
    ));
    assert!(out.svg.is_none());
    assert!(check_chart(&src, true).iter().any(|d| d.code == "E004"));
}

/// A row whose value is missing or `null` is not drawn and counts toward `I041`.
#[test]
fn rows_without_a_value_are_skipped() {
    let src = one_box(&["1", "null", "3"]);
    let out = render_chart(
        &src,
        &RenderOptions {
            strict: false,
            ..opts(480.0)
        },
    );
    assert_eq!(out.error, None);
    let info: Vec<_> = out
        .diagnostics
        .iter()
        .filter(|d| d.code == "I041")
        .collect();
    assert_eq!(info.len(), 1);
    assert_eq!(
        info[0].message,
        "`/marks/0`: 1 of 3 rows have no value for this mark and are not drawn"
    );
    let svg = out.svg.unwrap();
    assert_eq!(attr(&svg, "data-merlion-n"), Some("2"));
}

/// The box runs from q1 to q3, the median line crosses it, the whiskers run from each
/// edge to their ends with caps half the box's width, and outliers sit at their values,
/// all on the value axis's scale and inside the plot.
#[test]
fn geometry_follows_the_value_scale() {
    for (name, src) in FIXTURES {
        for width in WIDTHS {
            let (r, g) = stages(src, width);
            let m = boxplot(&g);
            let rm = &r.marks[0];
            let log = r.x.scale == spec::ScaleType::Log || r.y.scale == spec::ScaleType::Log;
            // The scale from the first and last tick: in value, or in decades on a log axis.
            let ticks = if rm.horizontal {
                &g.x_ticks
            } else {
                &g.y_ticks
            };
            let read = |s: &str| {
                let v: f64 = s.replace([',', '$', 'k', 'x'], "").parse().unwrap();
                if log {
                    v.log10()
                } else {
                    v
                }
            };
            let (a, b) = (&ticks[0], &ticks[ticks.len() - 1]);
            let at = |v: f64| {
                let v = if log { v.log10() } else { v };
                a.pos + (v - read(&a.value)) / (read(&b.value) - read(&a.value)) * (b.pos - a.pos)
            };
            let p = g.plot;
            for (it, bx) in m.items.iter().zip(&rm.boxes) {
                let d = drawn(it);
                assert_eq!(d.horizontal, rm.horizontal);
                let stats = [&bx.lower, &bx.q1, &bx.median, &bx.q3, &bx.upper];
                for (got, v) in d.at.iter().zip(stats) {
                    let want = at(v.raw.parse().unwrap());
                    assert!((got - want).abs() < 0.02, "{name} {width}: {got} vs {want}");
                }
                // The box lies inside the plot, and on its category's band.
                let (lo, hi, across) = if d.horizontal {
                    (p.x, p.x + p.w, (p.y, p.y + p.h))
                } else {
                    (p.y, p.y + p.h, (p.x, p.x + p.w))
                };
                for v in d.at {
                    assert!(v >= lo - 0.01 && v <= hi + 0.01, "{name} {width}");
                }
                assert!(
                    d.centre - d.width / 2.0 >= across.0 && d.centre + d.width / 2.0 <= across.1
                );
                for o in d.outliers {
                    let (v, c) = if d.horizontal {
                        (o.cx, o.cy)
                    } else {
                        (o.cy, o.cx)
                    };
                    assert_eq!(c, d.centre);
                    assert!(v >= lo - 0.01 && v <= hi + 0.01);
                    assert!(v < d.at[0].min(d.at[4]) || v > d.at[0].max(d.at[4]));
                }
            }
        }
    }
}

/// Boxes of one category sit side by side in series order, separated by a 2 px gap and
/// centred together on the category; a box without series is centred on it.
#[test]
fn series_boxes_sit_side_by_side() {
    let (r, g) = stages(LATENCY, 720.0);
    let m = boxplot(&g);
    let centre = |cat: usize| g.y_ticks[cat].pos;
    for pair in m.items.chunks(2) {
        let (a, b) = (drawn(&pair[0]), drawn(&pair[1]));
        assert_eq!(pair[0].series, Some(0));
        assert_eq!(pair[1].series, Some(1));
        assert!(a.centre < b.centre, "p50 above p95");
        let gap = (b.centre - b.width / 2.0) - (a.centre + a.width / 2.0);
        assert!((gap - 2.0).abs() < 1e-9, "{gap}");
        assert_eq!(a.width, b.width);
        let cat = r.marks[0].boxes[m
            .items
            .iter()
            .position(|i| std::ptr::eq(i, &pair[0]))
            .unwrap()]
        .category;
        assert!(((a.centre + b.centre) / 2.0 - centre(cat)).abs() < 1e-9);
    }
    let (_, g) = stages(SALARIES, 720.0);
    for (it, tick) in boxplot(&g).items.iter().zip(&g.x_ticks) {
        assert!((drawn(it).centre - tick.pos).abs() < 1e-9);
        assert!(drawn(it).width <= 48.0);
    }
}

/// The SVG draws each box as whiskers with caps, a box filled at 20% and a median line
/// twice the edges' width, and each outlier as a ring in the background colour.
#[test]
fn boxes_draw_whiskers_a_box_a_median_line_and_rings() {
    let svg = render_chart(SALARIES, &opts(720.0)).svg.unwrap();
    let boxes = items(&svg);
    assert_eq!(boxes.len(), 6);
    for b in &boxes {
        let whisker = b
            .split("<path class=\"merlion-chart-stroke merlion-chart-whisker\"")
            .nth(1)
            .unwrap();
        assert_eq!(attr(whisker, "stroke-width"), Some("1.25"));
        assert_eq!(attr(whisker, "d").unwrap().matches('M').count(), 4);
        let rect = b.split("<rect class=\"merlion-chart-box\"").nth(1).unwrap();
        assert_eq!(attr(rect, "fill-opacity"), Some("0.2"));
        assert_eq!(attr(rect, "stroke-width"), Some("1.25"));
        let median = b
            .split("<line class=\"merlion-chart-stroke merlion-chart-median\"")
            .nth(1)
            .unwrap();
        assert_eq!(attr(median, "stroke-width"), Some("2.5"));
        // The median line spans the box's width.
        let w: f64 = attr(rect, "width").unwrap().parse().unwrap();
        let x1: f64 = attr(median, "x1").unwrap().parse().unwrap();
        let x2: f64 = attr(median, "x2").unwrap().parse().unwrap();
        assert!((x2 - x1 - w).abs() < 0.02);
        for ring in b.split("<g class=\"merlion-chart-outlier\"").skip(1) {
            let circle = ring.split("<circle").nth(1).unwrap();
            assert_eq!(attr(circle, "r"), Some("3"));
            assert_eq!(attr(circle, "fill"), Some("#ffffff"));
        }
    }
    assert!(
        svg.contains(".merlion-chart-box{fill:currentColor;fill-opacity:0.2;stroke:currentColor;}")
    );
    assert!(svg.contains(".merlion-chart-outlier>circle{fill:var(--merlion-bg"));
    // A chart without a box carries neither rule.
    let bars = render_chart(
        &chart(
            BAND,
            LINEAR,
            r#"{"c":"a","v":1}"#,
            r#"{"type":"bar","x":"c","y":"v"}"#,
        ),
        &opts(480.0),
    )
    .svg
    .unwrap();
    assert!(!bars.contains("merlion-chart-box") && !bars.contains("merlion-chart-outlier"));
    assert!(svg.contains("<desc id=\""));
    let generated = render_chart(&one_box(&["1", "2"]), &opts(480.0))
        .svg
        .unwrap();
    assert!(generated.contains(">box plot chart, x axis band, y axis linear, 2 rows.</desc>"));
}

/// The mark group carries `merlion-chart-bar`, so each box is a crosshair entry keyed by
/// its category and read out by its median; outliers sit inside their box's item, so no
/// outlier is an entry of its own (specs/chart-interaction.md#model).
#[test]
fn boxes_are_crosshair_entries() {
    for (name, src) in FIXTURES {
        let svg = render_chart(src, &opts(720.0)).svg.unwrap();
        let start = svg
            .find("merlion-chart-boxplot merlion-chart-bar\"")
            .unwrap();
        let group = &svg[start..];
        let group = &group[group.find('>').unwrap() + 1..group.find("</g>\n").unwrap()];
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
            }
        }
        assert!(
            children
                .iter()
                .all(|c| c.starts_with("merlion-chart-item merlion-chart-s")),
            "{name}: {children:?}"
        );
        assert_eq!(children.len(), items(&svg).len(), "{name}");
    }
}

/// Tick labels, category labels, axis titles and legend entries lie inside the chart and
/// clear of each other at every width, 240 and 320 px among them.
#[test]
fn labels_stay_apart_at_every_width() {
    let bounds = |t: &TextGeom| {
        (
            t.x - t.label.width / 2.0,
            t.y - t.label.height / 2.0,
            t.x + t.label.width / 2.0,
            t.y + t.label.height / 2.0,
        )
    };
    for (name, src) in FIXTURES {
        for width in WIDTHS {
            let (_, g) = stages(src, width);
            let mut texts: Vec<(f64, f64, f64, f64)> = g
                .x_ticks
                .iter()
                .chain(&g.y_ticks)
                .map(|t| bounds(&t.text))
                .chain(g.x_title.iter().map(bounds))
                .chain(g.y_title.iter().map(bounds))
                .collect();
            for k in &g.legend {
                let t = bounds(&k.text);
                texts.push((
                    k.swatch.x,
                    t.1.min(k.swatch.y),
                    t.2,
                    t.3.max(k.swatch.y + k.swatch.h),
                ));
            }
            for (i, a) in texts.iter().enumerate() {
                assert!(
                    a.0 >= -0.01 && a.1 >= -0.01 && a.2 <= g.width + 0.01 && a.3 <= g.height + 0.01,
                    "{name} {width}: {a:?} outside {}x{}",
                    g.width,
                    g.height
                );
                for b in &texts[i + 1..] {
                    let apart = a.2 <= b.0 || b.2 <= a.0 || a.3 <= b.1 || b.3 <= a.1;
                    assert!(apart, "{name} {width}: {a:?} on {b:?}");
                }
            }
        }
    }
}

/// Each invalid box plot fixture fails with its code and JSON path, and draws nothing.
#[test]
fn boxplot_errors_name_their_json_path() {
    for (src, code, message) in [
        (
            include_str!("fixtures/chart/invalid/boxplot-axes.json"),
            "E021",
            "`/marks/0`: a box plot needs one band axis and one linear or log axis",
        ),
        (
            include_str!("fixtures/chart/invalid/boxplot-constant.json"),
            "E021",
            "`/marks/0/y`: a box plot summarises one value per row, so it takes a field name, not a constant",
        ),
        (
            include_str!("fixtures/chart/invalid/boxplot-label.json"),
            "E021",
            "`/marks/0/label`: does not apply to a boxplot mark",
        ),
        (
            include_str!("fixtures/chart/invalid/boxplot-stack.json"),
            "E021",
            "`/marks/0/stack`: does not apply to a boxplot mark",
        ),
        (
            include_str!("fixtures/chart/invalid/boxplot-missing-y.json"),
            "E021",
            "`/marks/0`: a boxplot mark needs `y`",
        ),
        (
            include_str!("fixtures/chart/invalid/boxplot-tone.json"),
            "E021",
            "`/marks/0`: `series` colours a mark by series; drop it or drop `tone`",
        ),
        (
            include_str!("fixtures/chart/invalid/boxplot-value.json"),
            "E022",
            "`/data/4/ev_ebitda`: expected a finite binary64 number or decimal string without underflow such as \"-3.15\", found \"n/m\"",
        ),
        (
            include_str!("fixtures/chart/invalid/boxplot-log-zero.json"),
            "E022",
            "`/data/5/ev_ebitda`: a log axis needs a value greater than zero, found \"0\"",
        ),
        (
            include_str!("fixtures/chart/invalid/boxplot-outside-domain.json"),
            "E022",
            "`/marks/0`: 31.0 lies outside `/y/domain`",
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
}

/// `check` reports every error of a spec, not only the first.
#[test]
fn check_reports_every_error() {
    let src = chart(
        BAND,
        LINEAR,
        r#"{"c":"a","v":1}"#,
        r#"{"type":"boxplot","x":{"value":"a"},"y":{"value":1},"label":"c"}"#,
    );
    let messages: Vec<String> = check_chart(&src, false)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.message)
        .collect();
    assert_eq!(messages.len(), 3, "{messages:?}");
    let src = one_box(&["\"n/m\"", "1", "\"-\"", "2"]);
    let errors: Vec<_> = check_chart(&src, false)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert_eq!(errors.len(), 2, "{errors:?}");
}
