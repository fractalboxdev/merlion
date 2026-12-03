//! Bubble charts, dots with a `size` channel, through the public core API
//! (specs/chart.md#bubbles).

use merlion_render::chart::layout::{
    bubble_max_radius, ChartGeometry, ItemGeom, Shape, BUBBLE_MIN_R,
};
use merlion_render::chart::resolve::Resolved;
use merlion_render::chart::{layout, resolve, spec};
use merlion_render::fuel::Fuel;
use merlion_render::geometry::gantt::{Rect, TextGeom};
use merlion_render::{
    check_chart, render_chart, Diagnostics, RenderError, RenderOptions, Severity,
};

const SOFTWARE: &str = include_str!("fixtures/chart/bubble-software.json");
const COUNTRIES: &str = include_str!("fixtures/chart/bubble-countries.json");
const SLOPE: &str = include_str!("fixtures/chart/slope-margins.json");
const BUBBLES: [(&str, &str); 2] = [
    ("bubble-software", SOFTWARE),
    ("bubble-countries", COUNTRIES),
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

/// A one-mark bubble chart of `(x, y, size)` rows, with extra top-level members.
fn chart(rows: &[(&str, &str, &str)], top: &str) -> String {
    let data: Vec<String> = rows
        .iter()
        .map(|(x, y, s)| format!(r#"{{"x":"{x}","y":"{y}","s":"{s}"}}"#))
        .collect();
    format!(
        r#"{{"chart":1,"title":"t","x":{{"type":"linear"}},"y":{{"type":"linear"}}{top},
        "data":[{}],"marks":[{{"type":"dot","x":"x","y":"y","size":"s"}}]}}"#,
        data.join(",")
    )
}

/// Every bubble of a geometry: its item, centre and radius.
fn bubbles(g: &ChartGeometry) -> Vec<(&ItemGeom, f64, f64, f64)> {
    g.marks
        .iter()
        .flat_map(|m| m.items.iter())
        .filter_map(|it| match it.shape {
            Shape::Bubble { cx, cy, r } => Some((it, cx, cy, r)),
            _ => None,
        })
        .collect()
}

fn data<'a>(it: &'a ItemGeom, key: &str) -> Option<&'a str> {
    it.data.iter().find(|(k, _)| *k == key).map(|(_, v)| &**v)
}

fn text_box(t: &TextGeom) -> Rect {
    Rect {
        x: t.x - t.label.width / 2.0,
        y: t.y - t.label.height / 2.0,
        w: t.label.width,
        h: t.label.height,
    }
}

fn disjoint(a: &Rect, b: &Rect) -> bool {
    a.x + a.w <= b.x + 0.01
        || b.x + b.w <= a.x + 0.01
        || a.y + a.h <= b.y + 0.01
        || b.y + b.h <= a.y + 0.01
}

/// The distance from a box to a point, zero inside it.
fn distance(b: &Rect, x: f64, y: f64) -> f64 {
    let dx = (b.x - x).max(x - (b.x + b.w)).max(0.0);
    let dy = (b.y - y).max(y - (b.y + b.h)).max(0.0);
    (dx * dx + dy * dy).sqrt()
}

fn attr<'a>(markup: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {name}=\"");
    let i = markup.find(&key)? + key.len();
    Some(&markup[i..i + markup[i..].find('"')?])
}

fn errors(src: &str) -> Vec<(String, String)> {
    check_chart(src, false)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| (d.code.to_string(), d.message))
        .collect()
}

/// A bubble's area is proportional to its size: `r = max(3, R × sqrt(v / M))`, with `R`
/// from the chart width and `M` the top of the size scale.
#[test]
fn circle_area_is_proportional_to_size() {
    for (name, src) in BUBBLES {
        for w in WIDTHS {
            let (r, g) = stages(src, w);
            let top = r.size.as_ref().expect("a size scale").max.pos.num();
            let big = bubble_max_radius(w);
            assert_eq!(big, (w / 30.0).round().clamp(12.0, 24.0));
            let all = bubbles(&g);
            assert!(!all.is_empty(), "{name}");
            for (it, _, _, rad) in all {
                let v: f64 = data(it, "data-merlion-size").unwrap().parse().unwrap();
                let want = (big * (v / top).sqrt()).max(BUBBLE_MIN_R);
                assert!((rad - want).abs() < 1e-9, "{name} at {w}: {v}");
                if want > BUBBLE_MIN_R {
                    // Area over value is the same for every bubble above the minimum.
                    let k = rad * rad / v;
                    assert!((k - big * big / top).abs() < 1e-9 * k, "{name}: {v}");
                }
            }
        }
    }
    // The largest drawn value takes the largest radius; a value 100 times smaller is drawn
    // with a tenth of that radius, and one 10,000 times smaller with the minimum radius.
    let (_, g) = stages(
        &chart(
            &[("1", "1", "10000"), ("2", "2", "100"), ("3", "3", "1")],
            "",
        ),
        560.0,
    );
    let radii: Vec<f64> = bubbles(&g).iter().map(|b| b.3).collect();
    assert_eq!(radii, [19.0, 1.9_f64.max(BUBBLE_MIN_R), BUBBLE_MIN_R]);
}

/// Larger bubbles draw first, so a small bubble stays visible over a large one; equal
/// sizes keep row order.
#[test]
fn larger_bubbles_draw_first() {
    for (name, src) in BUBBLES {
        let (_, g) = stages(src, 560.0);
        let order: Vec<(f64, usize)> = bubbles(&g)
            .iter()
            .map(|(it, ..)| {
                (
                    data(it, "data-merlion-size").unwrap().parse().unwrap(),
                    it.row.unwrap(),
                )
            })
            .collect();
        for pair in order.windows(2) {
            assert!(
                pair[0].0 > pair[1].0 || (pair[0].0 == pair[1].0 && pair[0].1 < pair[1].1),
                "{name}: {pair:?}"
            );
        }
    }
    let (_, g) = stages(
        &chart(
            &[
                ("1", "1", "5"),
                ("2", "2", "9"),
                ("3", "3", "5.0"),
                ("4", "4", "9"),
            ],
            "",
        ),
        560.0,
    );
    let rows: Vec<usize> = bubbles(&g).iter().map(|b| b.0.row.unwrap()).collect();
    assert_eq!(rows, [1, 3, 0, 2]);
}

/// Each axis pads by the largest radius, so every circle lies inside the plot, and the
/// root's `x` domain still maps each value to its circle's centre.
#[test]
fn every_circle_lies_inside_the_plot() {
    for (name, src) in BUBBLES {
        for w in WIDTHS {
            let svg = render_chart(src, &opts(w)).svg.unwrap();
            let (_, g) = stages(src, w);
            let p = g.plot;
            let (d0, d1) = g.x_domain.expect("an x domain");
            let log = name == "bubble-countries";
            for (it, cx, cy, r) in bubbles(&g) {
                assert!(
                    cx - r >= p.x - 1e-6 && cx + r <= p.x + p.w + 1e-6,
                    "{name} at {w}"
                );
                assert!(
                    cy - r >= p.y - 1e-6 && cy + r <= p.y + p.h + 1e-6,
                    "{name} at {w}"
                );
                let v: f64 = data(it, "data-merlion-x").unwrap().parse().unwrap();
                let at = if log {
                    p.x + (v.log10() - d0.log10()) / (d1.log10() - d0.log10()) * p.w
                } else {
                    p.x + (v - d0) / (d1 - d0) * p.w
                };
                assert!((cx - at).abs() < 1e-6, "{name} at {w}: {v}");
            }
            // The root writes the padded domain.
            let root = &svg[..svg.find('>').unwrap()];
            let domain: Vec<f64> = attr(root, "data-merlion-x-domain")
                .unwrap()
                .split(' ')
                .map(|v| v.parse().unwrap())
                .collect();
            assert!((domain[0] - d0).abs() <= 1e-9 * d0.abs().max(1.0), "{name}");
            assert!((domain[1] - d1).abs() <= 1e-9 * d1.abs().max(1.0), "{name}");
        }
    }
    // The authored log domain [400, 150000] widens by the padding in decades.
    let (_, g) = stages(COUNTRIES, 560.0);
    let (d0, d1) = g.x_domain.unwrap();
    assert!(d0 < 400.0 && d1 > 150_000.0, "{d0} {d1}");
    // Ticks are those of the unpadded domain.
    let ticks: Vec<&str> = g.x_ticks.iter().map(|t| t.value.as_str()).collect();
    assert_eq!(ticks, ["$1,000", "$10,000", "$100,000"]);
}

/// The size legend shows the top of the scale, a middle value and the smallest drawn
/// value, each as written.
#[test]
fn the_size_legend_shows_written_reference_values() {
    let keys = |src: &str| -> Vec<String> {
        let (_, g) = stages(src, 560.0);
        g.sizes
            .map(|s| s.keys.iter().map(|k| k.value.to_string()).collect())
            .unwrap_or_default()
    };
    assert_eq!(keys(SOFTWARE), ["48.6", "9.7", "1.9"]);
    assert_eq!(keys(COUNTRIES), ["1417.2", "333.3", "5.5"]);
    // The middle is the value whose radius is nearest halfway between the ends' radii.
    let rows = [
        ("1", "1", "1"),
        ("2", "2", "25"),
        ("3", "3", "100"),
        ("4", "4", "64"),
    ];
    assert_eq!(keys(&chart(&rows, "")), ["100", "25", "1"]);
    // An authored maximum is the top entry; values are written as typed.
    assert_eq!(
        keys(&chart(&rows, r#","size":{"max":"400.0"}"#)),
        ["400.0", "100", "1"]
    );
    // No value near the midpoint: the two ends only.
    assert_eq!(
        keys(&chart(&[("1", "1", "1"), ("2", "2", "100")], "")),
        ["100", "1"]
    );
    // Equal sizes: one entry.
    assert_eq!(
        keys(&chart(&[("1", "1", "5"), ("2", "2", "5.00")], "")),
        ["5"]
    );
    // `legend: false` hides it.
    assert!(keys(&chart(&rows, r#","legend":false"#)).is_empty());
}

/// The size legend sits under the series legend and above the plot, and none of its
/// circles and values overlap each other or the series legend.
#[test]
fn the_size_legend_never_overlaps() {
    for (name, src) in BUBBLES {
        for w in WIDTHS {
            let (_, g) = stages(src, w);
            let sizes = g.sizes.as_ref().expect("a size legend");
            let mut boxes: Vec<Rect> = g
                .legend
                .iter()
                .flat_map(|l| [l.swatch, text_box(&l.text)])
                .collect();
            let series_bottom = boxes.iter().fold(0.0f64, |a, b| a.max(b.y + b.h));
            boxes.extend(sizes.title.as_ref().map(text_box));
            for k in &sizes.keys {
                boxes.push(Rect {
                    x: k.cx - k.r,
                    y: k.cy - k.r,
                    w: 2.0 * k.r,
                    h: 2.0 * k.r,
                });
                boxes.push(text_box(&k.text));
            }
            for (i, a) in boxes.iter().enumerate() {
                assert!(a.x >= 0.0 && a.x + a.w <= w + 0.01, "{name} at {w}: {a:?}");
                assert!(a.y + a.h <= g.plot.y, "{name} at {w}: {a:?}");
                for b in &boxes[i + 1..] {
                    assert!(disjoint(a, b), "{name} at {w}: {a:?} {b:?}");
                }
            }
            let size_top = boxes[g.legend.len() * 2..]
                .iter()
                .fold(f64::INFINITY, |a, b| a.min(b.y));
            assert!(size_top >= series_bottom, "{name} at {w}");
        }
    }
}

/// A bubble's label clears every circle by 2 px and every other bubble label, inside the
/// plot or the right gutter; a label with no such place is left out, and its tooltip
/// still names it.
#[test]
fn bubble_labels_clear_every_circle() {
    for (name, src) in BUBBLES {
        for w in WIDTHS {
            let (_, g) = stages(src, w);
            let all = bubbles(&g);
            let labels: Vec<Rect> = all
                .iter()
                .filter_map(|b| b.0.label.as_ref().map(text_box))
                .collect();
            assert!(!labels.is_empty(), "{name} at {w}");
            if w >= 560.0 {
                assert!(
                    labels.len() * 2 >= all.len(),
                    "{name} at {w}: {}",
                    labels.len()
                );
            }
            for (i, l) in labels.iter().enumerate() {
                assert!(
                    l.x >= g.plot.x - 0.01 && l.x + l.w <= w - 8.0 + 0.01,
                    "{name} at {w}"
                );
                assert!(
                    l.y >= g.plot.y - 0.01 && l.y + l.h <= g.plot.y + g.plot.h + 0.01,
                    "{name} at {w}"
                );
                for (_, cx, cy, r) in &all {
                    assert!(distance(l, *cx, *cy) >= r + 2.0 - 1e-6, "{name} at {w}");
                }
                for m in &labels[i + 1..] {
                    assert!(disjoint(l, m), "{name} at {w}");
                }
            }
            for (it, ..) in &all {
                let tip: String = it.tip.iter().map(|s| &**s).collect();
                assert!(tip.contains(" | ") && tip.contains(", size "), "{tip}");
            }
        }
    }
    let svg = render_chart(SOFTWARE, &opts(560.0)).svg.unwrap();
    assert!(svg.contains("<title>Corvane | Infrastructure: 8.1, 31.2, size 48.6</title>"));
    assert!(svg.contains("class=\"merlion-chart-label merlion-chart-halo merlion-chart-small\""));
}

/// On a band `x` axis, a labelled dot in the first category of a line labels to the left,
/// and the band starts far enough in to hold that label; when that would take more than
/// half the plot, the labels stay right of their dots.
#[test]
fn slope_labels_go_left_of_the_first_category() {
    for w in [320.0, 560.0, 720.0, 960.0] {
        let (_, g) = stages(SLOPE, w);
        let dots = g
            .marks
            .iter()
            .find(|m| m.kind == spec::MarkType::Dot)
            .unwrap();
        let mut boxes = Vec::new();
        for it in &dots.items {
            let Shape::Dot { cx, .. } = it.shape else {
                panic!("a dot")
            };
            let b = text_box(it.label.as_ref().unwrap());
            let first = (cx - g.x_ticks[0].pos).abs() < 0.01;
            if first {
                assert!(
                    b.x + b.w <= cx - 4.5 && b.x >= g.plot.x - 0.01,
                    "at {w}: {b:?}"
                );
            } else {
                assert!(b.x >= cx + 4.5, "at {w}");
            }
            boxes.push(b);
        }
        for (i, a) in boxes.iter().enumerate() {
            for b in &boxes[i + 1..] {
                assert!(disjoint(a, b), "at {w}: {a:?} {b:?}");
            }
            // Left labels clear the `y` tick labels.
            for t in &g.y_ticks {
                assert!(disjoint(a, &text_box(&t.text)), "at {w}");
            }
        }
    }
    // At 240 px the labels would take more than half the plot, so they go right.
    let (_, g) = stages(SLOPE, 240.0);
    let dots = g
        .marks
        .iter()
        .find(|m| m.kind == spec::MarkType::Dot)
        .unwrap();
    for it in &dots.items {
        let Shape::Dot { cx, .. } = it.shape else {
            panic!("a dot")
        };
        assert!(text_box(it.label.as_ref().unwrap()).x >= cx);
    }
    // Without a line the rule does not apply.
    let src = SLOPE.replace(r#""type": "line""#, r#""type": "dot""#);
    let (_, g) = stages(&src, 560.0);
    let labelled = g
        .marks
        .iter()
        .flat_map(|m| m.items.iter())
        .filter(|it| it.label.is_some());
    for it in labelled {
        let Shape::Dot { cx, .. } = it.shape else {
            panic!("a dot")
        };
        assert!(text_box(it.label.as_ref().unwrap()).x >= cx);
    }
}

/// The root carries the top of the size scale; the description and the outline name what
/// circle area shows; each item writes its size as typed.
#[test]
fn svg_and_outline_name_the_size() {
    let out = render_chart(SOFTWARE, &opts(560.0));
    let svg = out.svg.unwrap();
    let root = &svg[..svg.find('>').unwrap()];
    assert_eq!(attr(root, "data-merlion-size-max"), Some("48.6"));
    assert!(svg.contains(
        "bubble chart, x axis Revenue growth, FY2026 (linear), y axis Operating margin (linear), 14 rows, 4 series, circle area by Revenue, $bn.</desc>"
    ));
    assert!(svg.contains(" data-merlion-x=\"8.1\" data-merlion-y=\"31.2\" data-merlion-size=\"48.6\" data-merlion-series=\"Infrastructure\""));
    assert!(svg.contains("<circle class=\"merlion-chart-bubble\" "));
    assert!(svg.contains(" fill-opacity=\"0.6\""));
    assert!(svg.contains(".merlion-chart-bubble{"));
    assert!(svg.contains(
        "<g class=\"merlion-chart-legend merlion-chart-sizes\"><text class=\"merlion-chart-title merlion-chart-small\""
    ));
    assert!(svg.contains("<g class=\"merlion-chart-size\" data-merlion-value=\"9.7\"><circle class=\"merlion-chart-size-key\""));
    let outline = out.outline.unwrap();
    let mut lines = outline.lines();
    assert!(lines
        .next()
        .unwrap()
        .ends_with(" Size: revenue, circle area up to 48.6."));
    assert_eq!(
        lines.next(),
        Some("growth | margin | revenue | segment | company")
    );
    assert_eq!(
        lines.next(),
        Some("8.1 | 31.2 | 48.6 | Infrastructure | Corvane")
    );
    // An authored maximum is the root's value; without a size label the description names
    // the field.
    let svg = render_chart(
        &chart(&[("1", "1", "2.50")], r#","size":{"max":1e1}"#),
        &opts(560.0),
    )
    .svg
    .unwrap();
    assert!(svg.contains(" data-merlion-size-max=\"1e1\""));
    assert!(svg.contains(", circle area by s.</desc>"));
    // A chart without sized dots has none of it.
    let plain = render_chart(
        include_str!("fixtures/chart/log-scatter.json"),
        &opts(560.0),
    )
    .svg
    .unwrap();
    for absent in [
        "data-merlion-size",
        "merlion-chart-bubble",
        "merlion-chart-halo",
        "merlion-chart-sizes",
    ] {
        assert!(!plain.contains(absent), "{absent}");
    }
}

/// Each invalid bubble fixture fails with its code and JSON path, and draws nothing.
#[test]
fn bubble_errors_name_their_json_path() {
    for (src, code, message) in [
        (
            include_str!("fixtures/chart/invalid/bubble-zero.json"),
            "E022",
            "`/data/1/revenue`: a size needs a value greater than zero, found \"0\"",
        ),
        (
            include_str!("fixtures/chart/invalid/bubble-negative.json"),
            "E022",
            "`/data/2/revenue`: a size needs a value greater than zero, found \"-1.9\"",
        ),
        (
            include_str!("fixtures/chart/invalid/bubble-not-number.json"),
            "E022",
            "`/data/1/revenue`: expected a finite binary64 number or decimal string without underflow such as \"-3.15\", found \"n/a\"",
        ),
        (
            include_str!("fixtures/chart/invalid/bubble-constant-zero.json"),
            "E022",
            "`/marks/0/size/value`: a size needs a value greater than zero, found \"0\"",
        ),
        (
            include_str!("fixtures/chart/invalid/bubble-above-max.json"),
            "E022",
            "`/data/0/revenue`: 48.6 lies above `/size/max`, 40",
        ),
        (
            include_str!("fixtures/chart/invalid/bubble-max-zero.json"),
            "E022",
            "`/size/max`: a size needs a value greater than zero, found \"0\"",
        ),
        (
            include_str!("fixtures/chart/invalid/bubble-missing-field.json"),
            "E021",
            "`/marks/0/size`: no row has the field `sales`",
        ),
        (
            include_str!("fixtures/chart/invalid/bubble-band.json"),
            "E021",
            "`/marks/0`: a sized dot needs a linear, log or time axis for both x and y",
        ),
        (
            include_str!("fixtures/chart/invalid/bubble-bar.json"),
            "E021",
            "`/marks/0/size`: does not apply to a bar mark",
        ),
        (
            include_str!("fixtures/chart/invalid/size-without-bubble.json"),
            "E021",
            "`/size`: applies only to a chart with a dot mark that sets `size`",
        ),
        (
            include_str!("fixtures/chart/invalid/size-arc.json"),
            "E021",
            "`/size`: applies only to a chart with a dot mark that sets `size`",
        ),
    ] {
        let errors = errors(src);
        assert_eq!(errors.len(), 1, "{message}: {errors:?}");
        assert_eq!(errors[0], (code.to_string(), message.to_string()));
        let out = render_chart(src, &opts(560.0));
        assert!(out.svg.is_none(), "{message}");
    }
}

/// Every bad size is reported in one check, not only the first.
#[test]
fn every_size_error_is_reported() {
    let src = chart(
        &[
            ("1", "1", "0"),
            ("2", "2", "-1"),
            ("3", "3", "7"),
            ("4", "4", "8"),
            ("5", "5", "2"),
        ],
        r#","size":{"max":"5"}"#,
    );
    let messages: Vec<String> = errors(&src).into_iter().map(|e| e.1).collect();
    assert_eq!(
        messages,
        [
            "`/data/0/s`: a size needs a value greater than zero, found \"0\"",
            "`/data/1/s`: a size needs a value greater than zero, found \"-1\"",
            "`/data/2/s`: 7 lies above `/size/max`, 5",
            "`/data/3/s`: 8 lies above `/size/max`, 5",
        ]
    );
}

/// A row without a size is skipped with I041, as a row without a position is.
#[test]
fn a_row_without_a_size_is_skipped() {
    let src = r#"{"chart":1,"title":"t","x":{"type":"linear"},"y":{"type":"linear"},
        "data":[{"x":"1","y":"1","s":"4"},{"x":"2","y":"2"},{"x":"3","y":"3","s":null}],
        "marks":[{"type":"dot","x":"x","y":"y","size":"s"}]}"#;
    let skipped = check_chart(src, false)
        .into_iter()
        .filter(|d| d.code == "I041")
        .count();
    assert!(skipped >= 1);
    let (_, g) = stages(src, 560.0);
    assert_eq!(bubbles(&g).len(), 1);
}

/// The size ceiling compares decimal text exactly, past binary64 precision.
#[test]
fn the_size_maximum_compares_exactly() {
    let max = r#","size":{"max":"1.00000000000000000001"}"#;
    let over = chart(&[("1", "1", "1.00000000000000000002")], max);
    assert_eq!(
        errors(&over),
        [(
            "E022".to_string(),
            "`/data/0/s`: 1.00000000000000000002 lies above `/size/max`, 1.00000000000000000001"
                .to_string()
        )]
    );
    let equal = chart(&[("1", "1", "1.000000000000000000010")], max);
    assert!(errors(&equal).is_empty());
    // The top of the scale is the largest value by exact comparison, and the first of
    // equal values as written.
    let (r, _) = stages(
        &chart(
            &[
                ("1", "1", "3.0"),
                ("2", "2", "3.00000000000000000001"),
                ("3", "3", "3"),
            ],
            "",
        ),
        560.0,
    );
    assert_eq!(&*r.size.unwrap().max.raw, "3.00000000000000000001");
}

/// A sized dot costs a second unit of fuel per row, and its size counts toward the
/// drawn-text limit for its attribute, tooltip, legend and root.
#[test]
fn sizes_count_toward_fuel_and_text() {
    let used = |src: &str| {
        let mut diagnostics = Diagnostics::new(false);
        let s = spec::read(src, 64, &mut diagnostics).expect("spec");
        let mut fuel = Fuel::new(10_000_000);
        resolve::resolve(src, &s, &mut diagnostics, &mut fuel)
            .expect("fuel")
            .expect("resolved");
        fuel.used()
    };
    let rows: Vec<(String, String, String)> = (1..=200)
        .map(|i| (i.to_string(), i.to_string(), i.to_string()))
        .collect();
    let rows: Vec<(&str, &str, &str)> = rows
        .iter()
        .map(|(a, b, c)| (a.as_str(), b.as_str(), c.as_str()))
        .collect();
    let sized = chart(&rows, "");
    let plain = sized.replace(r#","size":"s""#, "");
    assert!(
        used(&sized) >= used(&plain) + 200,
        "{} {}",
        used(&sized),
        used(&plain)
    );
    // A 3 MB size is written in its attribute, tooltip, legend entry and root: past the
    // 8 MiB limit, though the row alone is not.
    let long = format!("1.{}", "0".repeat(3 << 20));
    let src = chart(&[("1", "1", &long)], "");
    let mut big = opts(560.0);
    big.limits.input_bytes = 16 << 20;
    let out = render_chart(&src, &big);
    assert!(
        matches!(
            out.error,
            Some(RenderError::TooLarge { what: "chart text" })
        ),
        "{:?}",
        out.error
    );
    let plain = src.replace(r#","size":"s""#, "");
    assert!(render_chart(&plain, &big).svg.is_some());
}

/// A first-category label that cannot go left goes right, and the right gutter holds it:
/// every label stays inside the chart at every width.
#[test]
fn first_category_labels_stay_inside_the_chart() {
    let one = r#"{"chart":1,"title":"t","x":{"type":"band"},"y":{"type":"linear"},
        "data":[{"c":"A","v":"1","n":"A long label beside the one category here"}],
        "marks":[{"type":"line","x":"c","y":"v"},{"type":"dot","x":"c","y":"v","label":"n"}]}"#;
    let two = r#"{"chart":1,"title":"t","x":{"type":"band"},"y":{"type":"linear"},
        "data":[{"c":"2023","s":"a","v":"61.2","n":"Infrastructure software 61.2%"},
                {"c":"2026","s":"a","v":"64.1","n":"64.1%"}],
        "marks":[{"type":"line","x":"c","y":"v","series":"s"},
                 {"type":"dot","x":"c","y":"v","series":"s","label":"n"}]}"#;
    for (name, src) in [("one", one), ("two", two), ("slope-margins", SLOPE)] {
        for w in WIDTHS {
            let (_, g) = stages(src, w);
            let mut labels = 0;
            for it in g.marks.iter().flat_map(|m| m.items.iter()) {
                let Some(t) = &it.label else { continue };
                let b = text_box(t);
                assert!(
                    b.x >= -0.01 && b.x + b.w <= g.width + 0.01,
                    "{name} at {w}: {b:?}"
                );
                labels += 1;
            }
            assert!(labels > 0, "{name} at {w}");
        }
    }
    // At 240 px the long first-category label of `two` goes right of its dot.
    let (_, g) = stages(two, 240.0);
    let dots = g
        .marks
        .iter()
        .find(|m| m.kind == spec::MarkType::Dot)
        .unwrap();
    let first = &dots.items[0];
    let Shape::Dot { cx, .. } = first.shape else {
        panic!("a dot")
    };
    assert!(text_box(first.label.as_ref().unwrap()).x > cx);
}

/// A `size` channel that does not read is the one error: the top-level scale is not
/// also reported as lacking a sized dot.
#[test]
fn a_size_that_does_not_read_is_reported_once() {
    for (channel, path, message) in [
        (
            r#"{"value":true}"#,
            "/marks/0/size/value",
            "expected a string or a number, found a boolean",
        ),
        (
            r#"[1]"#,
            "/marks/0/size",
            "expected a field name or {\"value\": …}",
        ),
    ] {
        let src = format!(
            r#"{{"chart":1,"title":"t","x":{{"type":"linear"}},"y":{{"type":"linear"}},
            "size":{{"label":"S"}},"data":[{{"a":"1","b":"2"}}],
            "marks":[{{"type":"dot","x":"a","y":"b","size":{channel}}}]}}"#
        );
        assert_eq!(
            errors(&src),
            [("E021".to_string(), format!("`{path}`: {message}"))],
            "{channel}"
        );
    }
}
