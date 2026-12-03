//! Arc charts through the public core API (specs/chart.md#arcs).

use merlion_render::chart::arc::{self, ArcData, ArcGeometry, TURN};
use merlion_render::chart::spec::{self, ArcSpec, Chart};
use merlion_render::fuel::Fuel;
use merlion_render::{check_chart, render_chart, Diagnostics, RenderOptions, Severity};

const OWNERSHIP: &str = include_str!("fixtures/chart/arc-ownership.json");
const BUDGET: &str = include_str!("fixtures/chart/arc-budget.json");
const THIN: &str = include_str!("fixtures/chart/arc-thin.json");
const FIXTURES: [(&str, &str); 3] = [
    ("arc-ownership", OWNERSHIP),
    ("arc-budget", BUDGET),
    ("arc-thin", THIN),
];
const WIDTHS: [f64; 6] = [240.0, 320.0, 400.0, 560.0, 720.0, 960.0];

fn opts(width: f64) -> RenderOptions {
    RenderOptions {
        strict: true,
        target_width: width,
        ..Default::default()
    }
}

fn geometry(src: &str, width: f64) -> (ArcSpec, ArcData, ArcGeometry) {
    let mut diagnostics = Diagnostics::new(true);
    let Some(Chart::Arc(spec)) = spec::read_chart(src, 64, &mut diagnostics) else {
        panic!("not an arc chart: {:?}", diagnostics.items);
    };
    let mut fuel = Fuel::new(1_000_000);
    let data = arc::resolve(src, &spec, &mut diagnostics, &mut fuel)
        .unwrap()
        .unwrap_or_else(|| panic!("{:?}", diagnostics.items));
    let geom = arc::layout(&spec, &data, &opts(width), &mut diagnostics);
    assert!(!diagnostics.has_errors(), "{:?}", diagnostics.items);
    (spec, data, geom)
}

fn attr<'a>(markup: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {name}=\"");
    let i = markup.find(&key)? + key.len();
    Some(&markup[i..i + markup[i..].find('"')?])
}

/// Every slice item's opening tag, in drawing order.
fn items(svg: &str) -> Vec<&str> {
    svg.match_indices("<g class=\"merlion-chart-item ")
        .map(|(i, _)| &svg[i..i + svg[i..].find('>').unwrap()])
        .collect()
}

/// `data-merlion-angles` in hundredths of a degree.
fn angles(tag: &str) -> (u32, u32) {
    let a = attr(tag, "data-merlion-angles").expect("angles");
    let mut it = a.split(' ').map(|v| {
        let (int, frac) = v.split_once('.').unwrap_or((v, ""));
        let frac = format!("{frac:0<2}");
        int.parse::<u32>().unwrap() * 100 + frac.parse::<u32>().unwrap()
    });
    (it.next().unwrap(), it.next().unwrap())
}

/// A decimal as an integer count of 10^-9.
fn nanos(text: &str) -> u128 {
    let (int, frac) = text.split_once('.').unwrap_or((text, ""));
    assert!(frac.len() <= 9, "{text}");
    let frac = format!("{frac:0<9}");
    int.parse::<u128>().unwrap() * 1_000_000_000 + frac.parse::<u128>().unwrap()
}

/// `n × v / total` rounded half up, exactly.
fn ratio(v: u128, total: u128, n: u128) -> u128 {
    (2 * n * v + total) / (2 * total)
}

#[test]
fn arc_fixtures_render_strictly_without_axes() {
    let out_dir = std::env::var_os("MERLION_CHART_OUT");
    for (name, src) in FIXTURES {
        for width in WIDTHS {
            let out = render_chart(src, &opts(width));
            assert_eq!(out.error, None, "{name}: {:?}", out.diagnostics);
            assert!(out.diagnostics.is_empty(), "{name}: {:?}", out.diagnostics);
            let svg = out.svg.unwrap();
            let root = &svg[..svg.find('>').unwrap()];
            assert!(root.contains("class=\"merlion merlion-chart\""), "{name}");
            assert!(attr(root, "data-merlion-total").is_some(), "{name}");
            for absent in [
                "data-merlion-plot",
                "data-merlion-axes",
                "data-merlion-x-domain",
            ] {
                assert!(attr(root, absent).is_none(), "{name}: {absent}");
            }
            assert!(!svg.contains("<script"), "{name}");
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
fn slice_angles_sum_to_one_turn_with_the_rest_on_the_largest() {
    for (name, src) in FIXTURES {
        let (spec, data, _) = geometry(src, 720.0);
        let values: Vec<u128> = data.slices.iter().map(|s| nanos(&s.value)).collect();
        let total: u128 = values.iter().sum();
        let largest =
            (0..values.len()).fold(0, |best, i| if values[i] > values[best] { i } else { best });
        let svg = render_chart(src, &opts(720.0)).svg.unwrap();
        let tags = items(&svg);
        assert_eq!(tags.len(), spec.data.len(), "{name}: one slice per row");
        let mut at = 0;
        let mut rest = 0;
        for (i, tag) in tags.iter().enumerate() {
            let (start, end) = angles(tag);
            assert_eq!(start, at, "{name}: slices meet");
            assert!(end > start, "{name}: every slice has an angle");
            if i != largest {
                let want = ratio(values[i], total, u128::from(TURN)).max(1) as u32;
                assert_eq!(end - start, want, "{name}: slice {i}");
                rest += end - start;
            }
            at = end;
        }
        assert_eq!(at, TURN, "{name}: the slices make one turn");
        let (s, e) = angles(tags[largest]);
        assert_eq!(e - s, TURN - rest, "{name}: the largest takes the rest");
    }
}

/// Values of every scale and precision still make exactly one turn.
#[test]
fn generated_values_make_exactly_one_turn() {
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = move |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    for case in 0..300 {
        let n = 1 + next(8) as usize;
        let rows: Vec<String> = (0..n)
            .map(|i| {
                let scale = [1, 7, 130, 9_999, 1_000_000][next(5) as usize];
                let v = 1 + next(scale);
                let frac = next(1000);
                format!("{{\"k\": \"S{i}\", \"v\": \"{v}.{frac:03}\"}}")
            })
            .collect();
        let src = format!(
            "{{\"chart\": 1, \"title\": \"Generated split\", \"data\": [{}], \"marks\": [{{\"type\": \"arc\", \"theta\": \"v\", \"series\": \"k\"}}]}}",
            rows.join(", ")
        );
        let out = render_chart(&src, &opts(320.0));
        assert_eq!(out.error, None, "case {case}: {:?}", out.diagnostics);
        let svg = out.svg.unwrap();
        let mut at = 0;
        for tag in items(&svg) {
            let (start, end) = angles(tag);
            assert_eq!(start, at, "case {case}");
            assert!(end > start, "case {case}");
            at = end;
        }
        assert_eq!(at, TURN, "case {case}");
    }
}

#[test]
fn shares_and_totals_come_from_exact_ratios() {
    let src = r#"{
      "chart": 1,
      "title": "Two parts of ten",
      "data": [
        { "part": "Small", "v": "1.005" },
        { "part": "Large", "v": "8.995" },
        { "part": "Speck", "v": "0.004" }
      ],
      "marks": [{ "type": "arc", "theta": "v", "series": "part" }]
    }"#;
    let out = render_chart(src, &opts(480.0));
    assert_eq!(out.error, None, "{:?}", out.diagnostics);
    let svg = out.svg.unwrap();
    let shares: Vec<&str> = items(&svg)
        .iter()
        .map(|t| attr(t, "data-merlion-share").unwrap())
        .collect();
    // 1.005 / 10.004 = 10.0459…% and 8.995 / 10.004 = 89.914…%; a share below 0.05% prints
    // as a bound, not as zero (escaped in the attribute).
    assert_eq!(shares, ["10.0%", "89.9%", "&lt;0.1%"]);
    let root = &svg[..svg.find('>').unwrap()];
    assert_eq!(attr(root, "data-merlion-total"), Some("10.004"));

    // A half rounds up from the exact ratio: 1.005 of 10 is 10.05%, whose binary64 ratio
    // lies below the half.
    let half = r#"{"chart": 1, "title": "Half", "data": [
      { "part": "Small", "v": "1.005" }, { "part": "Large", "v": "8.995" }
    ], "marks": [{ "type": "arc", "theta": "v", "series": "part" }]}"#;
    let svg = render_chart(half, &opts(480.0)).svg.unwrap();
    let shares: Vec<&str> = items(&svg)
        .iter()
        .map(|t| attr(t, "data-merlion-share").unwrap())
        .collect();
    assert_eq!(shares, ["10.1%", "90.0%"]);
}

#[test]
fn a_long_total_prints_in_plain_decimal() {
    // 1e300 + 1e-300 is 602 characters in plain notation, far past any short form.
    let src = r#"{"chart": 1, "title": "Far apart", "data": [
      { "part": "Huge", "v": 1e300 }, { "part": "Tiny", "v": 1e-300 }
    ], "marks": [{ "type": "arc", "theta": "v", "series": "part" }]}"#;
    let out = render_chart(src, &opts(480.0));
    assert_eq!(out.error, None, "{:?}", out.diagnostics);
    let svg = out.svg.unwrap();
    let root = &svg[..svg.find('>').unwrap()];
    let total = format!("1{}.{}1", "0".repeat(300), "0".repeat(299));
    assert_eq!(attr(root, "data-merlion-total"), Some(total.as_str()));
}

#[test]
fn reading_an_arc_chart_as_one_with_axes_fails_with_e021() {
    let mut diagnostics = Diagnostics::new(true);
    assert!(spec::read(OWNERSHIP, 64, &mut diagnostics).is_none());
    assert!(
        diagnostics
            .items
            .iter()
            .any(|d| d.code == "E021" && d.severity == Severity::Error),
        "{:?}",
        diagnostics.items
    );
}

#[test]
fn slices_carry_their_source_values_and_the_outline_reads_as_a_table() {
    let out = render_chart(OWNERSHIP, &opts(720.0));
    let svg = out.svg.unwrap();
    let tags = items(&svg);
    let first = tags[0];
    assert_eq!(attr(first, "data-merlion-row"), Some("0"));
    assert_eq!(attr(first, "data-merlion-series"), Some("Founders"));
    assert_eq!(attr(first, "data-merlion-theta"), Some("77.8"));
    assert_eq!(attr(first, "data-merlion-share"), Some("77.8%"));
    assert_eq!(attr(first, "data-merlion-angles"), Some("0 280.08"));
    assert!(svg.contains("<title>Founders | 77.8 | 77.8%</title>"));
    assert_eq!(
        out.outline.unwrap(),
        "Chart. Founders keep three quarters after the seed round. 4 rows. Series: Founders, Lead investor, Employee pool, Angels. Total 100.0.\n\
         holder | pct | share\n\
         Founders | 77.8 | 77.8%\n\
         Lead investor | 10.8 | 10.8%\n\
         Employee pool | 8.6 | 8.6%\n\
         Angels | 2.8 | 2.8%"
    );
    let desc = &svg[svg.find("<desc").unwrap()..svg.find("</desc>").unwrap()];
    assert!(
        desc.ends_with("Donut chart of pct by holder, 4 slices, total 100.0."),
        "{desc}"
    );

    // A label field of its own takes a column before the share.
    let outline = render_chart(BUDGET, &opts(720.0)).outline.unwrap();
    let lines: Vec<&str> = outline.lines().collect();
    assert_eq!(lines[1], "category | musd | text | share");
    assert_eq!(lines[2], "Salaries | 4.2 | $4.2M | 63.6%");
    assert!(lines[0].ends_with("Total 6.60."), "{}", lines[0]);
}

#[test]
fn slices_follow_series_order_and_neutral_slices_keep_their_colour_slot() {
    let src = r#"{
      "chart": 1,
      "title": "Shares of a market",
      "data": [
        { "firm": "Beta", "pct": 30 },
        { "firm": "Other", "pct": 25, "tone": "neutral" },
        { "firm": "Alpha", "pct": 45, "tone": "series" }
      ],
      "series": { "domain": ["Alpha", "Other", "Beta"] },
      "marks": [{ "type": "arc", "theta": "pct", "series": "firm", "tone": "tone" }]
    }"#;
    let out = render_chart(src, &opts(480.0));
    assert_eq!(out.error, None, "{:?}", out.diagnostics);
    let svg = out.svg.unwrap();
    let tags = items(&svg);
    let order: Vec<&str> = tags
        .iter()
        .map(|t| attr(t, "data-merlion-series").unwrap())
        .collect();
    assert_eq!(order, ["Alpha", "Other", "Beta"]);
    assert!(tags[0].contains("merlion-chart-s1"));
    assert!(tags[1].contains("merlion-chart-neutral"));
    assert!(tags[2].contains("merlion-chart-s3"), "{}", tags[2]);
    assert_eq!(
        angles(tags[0]).0,
        0,
        "the first series starts at 12 o'clock"
    );
    // The legend's swatch of a neutral slice is grey too.
    let key = svg
        .find("merlion-chart-key merlion-chart-neutral")
        .expect("grey key");
    assert!(svg[key..]
        .starts_with("merlion-chart-key merlion-chart-neutral\" data-merlion-series=\"Other\""));
}

/// Parses the absolute `M`, `L` and `A` commands of a path into the points it passes.
fn points(d: &str) -> Vec<(char, Vec<f64>)> {
    let mut out = Vec::new();
    let mut cmd = ' ';
    let mut num = String::new();
    let mut args = Vec::new();
    let flush = |num: &mut String, args: &mut Vec<f64>| {
        if !num.is_empty() {
            args.push(num.parse::<f64>().unwrap());
            num.clear();
        }
    };
    for c in d.chars() {
        match c {
            'M' | 'L' | 'A' | 'Z' => {
                flush(&mut num, &mut args);
                if cmd != ' ' {
                    out.push((cmd, std::mem::take(&mut args)));
                }
                cmd = c;
            }
            ' ' => flush(&mut num, &mut args),
            c => num.push(c),
        }
    }
    flush(&mut num, &mut args);
    if cmd != ' ' {
        out.push((cmd, args));
    }
    out
}

fn on_circle(p: (f64, f64), g: &ArcGeometry, radius: f64, units: u32) {
    let a = f64::from(units) / 100.0;
    let want = (
        g.cx + radius * a.to_radians().sin(),
        g.cy - radius * a.to_radians().cos(),
    );
    assert!(
        (p.0 - want.0).abs() < 0.011 && (p.1 - want.1).abs() < 0.011,
        "{p:?} is not {want:?} at {a}°"
    );
}

#[test]
fn slice_paths_follow_their_angles() {
    for (name, src) in FIXTURES {
        for width in WIDTHS {
            let (spec, data, g) = geometry(src, width);
            assert!((g.hole - spec.mark.inner * g.r).abs() < 1e-9, "{name}");
            for (s, sg) in data.slices.iter().zip(&g.slices) {
                let cmds = points(&sg.d);
                if g.hole > 0.0 {
                    // M outer start, A outer end, L inner end, A inner start, Z.
                    let (_, m) = &cmds[0];
                    on_circle((m[0], m[1]), &g, g.r, s.start);
                    let (c, a) = &cmds[1];
                    assert_eq!(*c, 'A', "{name}");
                    assert_eq!(a[4], 1.0, "{name}: the outer arc runs clockwise");
                    assert_eq!(
                        a[3],
                        f64::from(u8::from(s.end - s.start > TURN / 2)),
                        "{name}"
                    );
                    on_circle((a[5], a[6]), &g, g.r, s.end);
                    let (_, l) = &cmds[2];
                    on_circle((l[0], l[1]), &g, g.hole, s.end);
                    let (_, a) = &cmds[3];
                    assert_eq!(a[4], 0.0, "{name}: the inner arc runs back");
                    on_circle((a[5], a[6]), &g, g.hole, s.start);
                } else {
                    // M centre, L outer start, A outer end, Z.
                    let (_, m) = &cmds[0];
                    assert!((m[0] - g.cx).abs() < 0.011 && (m[1] - g.cy).abs() < 0.011);
                    let (_, l) = &cmds[1];
                    on_circle((l[0], l[1]), &g, g.r, s.start);
                    let (_, a) = &cmds[2];
                    on_circle((a[5], a[6]), &g, g.r, s.end);
                }
            }
        }
    }
}

#[test]
fn one_slice_draws_a_whole_ring() {
    let src = r#"{"chart": 1, "title": "All of it", "data": [{ "k": "Everything", "v": 3 }],
      "marks": [{ "type": "arc", "theta": "v", "series": "k", "label": "v" }]}"#;
    let (_, data, g) = geometry(src, 320.0);
    assert_eq!((data.slices[0].start, data.slices[0].end), (0, TURN));
    assert_eq!(data.slices[0].share, "100.0%");
    // Two half circles each way: the outer ring clockwise and the hole back.
    assert_eq!(g.slices[0].d.matches('A').count(), 4, "{}", g.slices[0].d);
    assert_eq!(g.slices[0].d.matches('M').count(), 2);
    assert!(g.slices[0].inside, "a whole ring holds its label");
}

type Box2 = (f64, f64, f64, f64);
type Point = (f64, f64);
type Segment = (Point, Point);

fn text_box(t: &merlion_render::geometry::gantt::TextGeom) -> Box2 {
    let (w, h) = (t.label.width / 2.0, t.label.height / 2.0);
    (t.x - w, t.y - h, t.x + w, t.y + h)
}

fn overlap(a: Box2, b: Box2) -> bool {
    a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3
}

/// The distance from `c` to the segment `a`–`b`.
fn to_segment(c: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = dx * dx + dy * dy;
    let t = if len == 0.0 {
        0.0
    } else {
        (((c.0 - a.0) * dx + (c.1 - a.1) * dy) / len).clamp(0.0, 1.0)
    };
    let (px, py) = (a.0 + t * dx, a.1 + t * dy);
    ((c.0 - px).powi(2) + (c.1 - py).powi(2)).sqrt()
}

fn cross(o: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
}

/// Whether two segments share a point.
fn segments_meet(a: (f64, f64), b: (f64, f64), c: (f64, f64), d: (f64, f64)) -> bool {
    let (d1, d2) = (cross(c, d, a), cross(c, d, b));
    let (d3, d4) = (cross(a, b, c), cross(a, b, d));
    if ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
    {
        return true;
    }
    [(c, d, a), (c, d, b), (a, b, c), (a, b, d)]
        .iter()
        .any(|&(p, q, r)| to_segment(r, p, q) < 1e-9)
}

/// Whether the segment `a`–`b` enters the box.
fn segment_enters(a: (f64, f64), b: (f64, f64), bx: Box2) -> bool {
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    for (p, q) in [
        (-dx, a.0 - bx.0),
        (dx, bx.2 - a.0),
        (-dy, a.1 - bx.1),
        (dy, bx.3 - a.1),
    ] {
        if p == 0.0 {
            if q <= 0.0 {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    t1 - t0 > 1e-9
}

fn segments(d: &str) -> Vec<Segment> {
    let pts: Vec<(f64, f64)> = points(d).into_iter().map(|(_, a)| (a[0], a[1])).collect();
    pts.windows(2).map(|w| (w[0], w[1])).collect()
}

/// Labels clear each other, the ring, the legend and the chart's edges; leaders clear the
/// ring, the labels and each other (specs/chart.md#geometry).
fn check_layout(name: &str, data: &ArcData, g: &ArcGeometry) {
    let c = (g.cx, g.cy);
    let mut boxes: Vec<(String, Box2)> = Vec::new();
    for (s, sg) in data.slices.iter().zip(&g.slices) {
        let Some(l) = &sg.label else {
            assert!(s.label.is_none(), "{name}: every label is drawn");
            continue;
        };
        let b = text_box(l);
        let corners = [(b.0, b.1), (b.2, b.1), (b.2, b.3), (b.0, b.3)];
        if sg.inside {
            for p in corners {
                let dist = ((p.0 - c.0).powi(2) + (p.1 - c.1).powi(2)).sqrt();
                assert!(
                    dist <= g.r + 0.01,
                    "{name}: an inside label stays in the ring"
                );
                let a = (p.0 - c.0).atan2(c.1 - p.1).to_degrees().rem_euclid(360.0);
                let (a0, a1) = (f64::from(s.start) / 100.0, f64::from(s.end) / 100.0);
                assert!(
                    s.end - s.start == TURN || (a >= a0 - 0.01 && a <= a1 + 0.01),
                    "{name}: an inside label stays in its slice ({a} not in {a0}..{a1})"
                );
            }
            let near = (b.0.max(c.0.min(b.2)), b.1.max(c.1.min(b.3)));
            let dist = ((near.0 - c.0).powi(2) + (near.1 - c.1).powi(2)).sqrt();
            assert!(
                dist >= g.hole - 0.01,
                "{name}: an inside label clears the hole"
            );
        } else {
            let near = (b.0.max(c.0.min(b.2)), b.1.max(c.1.min(b.3)));
            let dist = ((near.0 - c.0).powi(2) + (near.1 - c.1).powi(2)).sqrt();
            assert!(dist > g.r, "{name}: a column label clears the ring");
        }
        boxes.push((format!("label {}", s.series), b));
    }
    for k in &g.legend {
        boxes.push((
            format!("key {}", k.series),
            (
                k.swatch.x,
                k.swatch.y.min(text_box(&k.text).1),
                text_box(&k.text).2,
                text_box(&k.text).3.max(k.swatch.y + k.swatch.h),
            ),
        ));
    }
    if let Some(t) = &g.centre {
        let b = text_box(t);
        if g.centre_inside {
            for p in [(b.0, b.1), (b.2, b.1), (b.2, b.3), (b.0, b.3)] {
                let dist = ((p.0 - c.0).powi(2) + (p.1 - c.1).powi(2)).sqrt();
                assert!(dist <= g.hole, "{name}: the centre text stays in the hole");
            }
        } else {
            assert!(
                b.1 > g.cy + g.r,
                "{name}: the centre text falls below the ring"
            );
        }
        boxes.push((String::from("centre"), b));
    }
    for (i, (a, ba)) in boxes.iter().enumerate() {
        assert!(
            ba.0 >= -0.01 && ba.2 <= g.width + 0.01 && ba.1 >= -0.01 && ba.3 <= g.height + 0.01,
            "{name}: {a} {ba:?} stays inside {} × {}",
            g.width,
            g.height
        );
        for (b, bb) in &boxes[i + 1..] {
            assert!(!overlap(*ba, *bb), "{name}: {a} {ba:?} overlaps {b} {bb:?}");
        }
    }
    let leaders: Vec<Vec<Segment>> = g
        .slices
        .iter()
        .filter_map(|s| s.leader.as_deref().map(segments))
        .collect();
    for (i, segs) in leaders.iter().enumerate() {
        for &(a, b) in segs {
            assert!(
                to_segment(c, a, b) > g.r,
                "{name}: a leader clears the ring"
            );
            for (label, bx) in &boxes {
                assert!(
                    !segment_enters(a, b, *bx),
                    "{name}: a leader crosses {label}"
                );
            }
            for other in &leaders[i + 1..] {
                for &(p, q) in other {
                    assert!(
                        !segments_meet(a, b, p, q),
                        "{name}: leaders cross at {a:?}–{b:?} and {p:?}–{q:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn labels_clear_each_other_the_ring_and_the_edges() {
    for (name, src) in FIXTURES {
        for width in WIDTHS {
            let (_, data, g) = geometry(src, width);
            check_layout(&format!("{name} at {width}"), &data, &g);
        }
    }
}

/// Clusters of thin slices, long labels and every hole size, at every width.
#[test]
fn generated_rings_keep_their_labels_apart() {
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = move |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    let words = [
        "North",
        "a",
        "units",
        "Unassigned",
        "12.5%",
        "2026",
        "pool",
        "of the total",
    ];
    for case in 0..60 {
        let n = 1 + next(8) as usize;
        let dominant = next(2) == 0;
        let rows: Vec<String> = (0..n)
            .map(|i| {
                let v = if dominant && i == 0 {
                    50_000 + next(50_000)
                } else {
                    1 + next(if dominant { 900 } else { 5_000 })
                };
                let label: Vec<&str> = (0..1 + next(4))
                    .map(|_| words[next(words.len() as u64) as usize])
                    .collect();
                format!(
                    "{{\"k\": \"S{i}\", \"v\": {v}, \"l\": \"{}\"}}",
                    label.join(" ")
                )
            })
            .collect();
        let inner = ["0", "0.3", "0.6", "0.9"][next(4) as usize];
        let centre = if inner != "0" && next(2) == 0 {
            ", \"centre\": \"Total units this quarter\""
        } else {
            ""
        };
        let src = format!(
            "{{\"chart\": 1, \"title\": \"Generated split\", \"data\": [{}], \"marks\": [{{\"type\": \"arc\", \"theta\": \"v\", \"series\": \"k\", \"label\": \"l\", \"inner\": {inner}{centre}}}]}}",
            rows.join(", ")
        );
        for width in [240.0, 320.0, 720.0] {
            let (_, data, g) = geometry(&src, width);
            check_layout(&format!("case {case} at {width}"), &data, &g);
        }
    }
}

#[test]
fn the_centre_text_sits_in_the_hole_or_below_the_ring() {
    let (_, _, g) = geometry(OWNERSHIP, 720.0);
    assert!(g.centre_inside, "a wide hole holds the centre text");
    let crowded = OWNERSHIP.replace(
        "77.8% founders",
        "Founders keep 77.8% of the company after the seed round closes",
    );
    let (_, _, g) = geometry(&crowded, 320.0);
    let t = g.centre.as_ref().unwrap();
    assert!(!g.centre_inside);
    assert!(t.y - t.label.height / 2.0 > g.cy + g.r, "below the ring");
    assert!(
        (t.x - g.width / 2.0).abs() < 1e-9,
        "centred across the chart"
    );
}

#[test]
fn fuel_charges_each_slice_and_the_mark() {
    // One unit for the mark, two per slice: the slice, and its sum and shares.
    let out = render_chart(OWNERSHIP, &opts(720.0));
    assert_eq!(out.fuel_used, 9);
    let starved = render_chart(
        OWNERSHIP,
        &RenderOptions {
            fuel: 8,
            ..opts(720.0)
        },
    );
    assert!(matches!(
        starved.error,
        Some(merlion_render::RenderError::TooLarge { what: "fuel" })
    ));
}

#[test]
fn arc_errors_name_their_json_path() {
    for (src, code, path) in [
        (
            include_str!("fixtures/chart/invalid/arc-with-bar.json"),
            "E021",
            "`/marks/1`: an arc draws without axes, so it cannot share a chart with a bar mark",
        ),
        (
            include_str!("fixtures/chart/invalid/arc-axes.json"),
            "E021",
            "`/x`: does not apply to an arc chart, which has no axes",
        ),
        (
            include_str!("fixtures/chart/invalid/arc-second.json"),
            "E021",
            "`/marks/1`: a chart holds one arc",
        ),
        (
            include_str!("fixtures/chart/invalid/arc-centre-pie.json"),
            "E021",
            "`/marks/0/centre`: needs a hole",
        ),
        (
            include_str!("fixtures/chart/invalid/arc-value-channel.json"),
            "E021",
            "`/marks/0/theta`: expected a field name",
        ),
        (
            include_str!("fixtures/chart/invalid/arc-tone-constant.json"),
            "E021",
            "`/marks/0/tone`: no row has the field `neutral`; on an arc, `tone` names a field",
        ),
        (
            include_str!("fixtures/chart/invalid/arc-zero.json"),
            "E022",
            "`/data/1/pct`: a slice needs a value above zero, found \"0\"",
        ),
        (
            include_str!("fixtures/chart/invalid/arc-negative.json"),
            "E022",
            "`/data/1/pct`: a slice needs a value above zero, found \"-2.5\"",
        ),
        (
            include_str!("fixtures/chart/invalid/arc-missing-value.json"),
            "E022",
            "`/data/2`: a slice needs a value in `pct`",
        ),
        (
            include_str!("fixtures/chart/invalid/arc-null-value.json"),
            "E022",
            "`/data/2/pct`: a slice needs a value above zero, found null",
        ),
        (
            include_str!("fixtures/chart/invalid/arc-null-series.json"),
            "E022",
            "`/data/2/holder`: a slice needs a series, found null",
        ),
        (
            include_str!("fixtures/chart/invalid/arc-duplicate-series.json"),
            "E022",
            "`/data/3/holder`: series \"Founders\" already has a slice",
        ),
        (
            include_str!("fixtures/chart/invalid/arc-tone-value.json"),
            "E022",
            "`/data/1/kind`: expected \"series\" or \"neutral\", found \"accent\"",
        ),
        (
            include_str!("fixtures/chart/invalid/arc-series-domain.json"),
            "E022",
            "`/data/3/holder`: series \"Angels\" is not in `/series/domain`",
        ),
        (
            include_str!("fixtures/chart/invalid/arc-nine-series.json"),
            "E023",
            "9 series, but the categorical palette has 8 colours",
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
