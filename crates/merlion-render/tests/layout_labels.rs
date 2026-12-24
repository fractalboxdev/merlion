//! Edge labels and routes over the compat corpus (specs/layout.md#6-edge-routing): a chip
//! never covers the arrowhead of its own edge, and neither chips nor edges cover a cluster
//! title.

use merlion_render::diag::Diagnostics;
use merlion_render::fuel::Fuel;
use merlion_render::geometry::{chip_size, Geometry};
use merlion_render::layout::layout_flowchart;
use merlion_render::model::{Arrow, Diagram, Flowchart};
use merlion_render::parse::{parse, ParseOptions};
use merlion_render::RenderOptions;

/// Length of an end marker along the path (10 × 10 markers, svg/mod.rs).
const MARKER: f64 = 10.0;

fn corpus() -> Vec<(String, Flowchart)> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../bench/corpus/compat");
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<_> = rd
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "mmd"))
        .collect();
    files.sort();
    let o = RenderOptions::default();
    let po = ParseOptions {
        strict: false,
        limits: o.limits,
    };
    files
        .iter()
        .filter_map(|p| {
            let src = std::fs::read_to_string(p).ok()?;
            let mut d = Diagnostics::new(false);
            match parse(&src, &po, &mut d).ok()? {
                Diagram::Flowchart(c) => Some((p.file_name()?.to_string_lossy().into(), c)),
                _ => None,
            }
        })
        .collect()
}

/// The box an end marker covers: the last `MARKER` px of the path, `MARKER / 2` wide.
fn marker_box(tip: (f64, f64), from: (f64, f64)) -> (f64, f64, f64, f64) {
    let (dx, dy) = (tip.0 - from.0, tip.1 - from.1);
    let len = (dx * dx + dy * dy).sqrt().max(1e-9);
    let base = (tip.0 - dx / len * MARKER, tip.1 - dy / len * MARKER);
    let (nx, ny) = (-dy / len * MARKER / 2.0, dx / len * MARKER / 2.0);
    let xs = [tip.0, base.0 + nx, base.0 - nx];
    let ys = [tip.1, base.1 + ny, base.1 - ny];
    let f = |v: &[f64; 3], lo: bool| {
        v.iter()
            .copied()
            .fold(if lo { f64::MAX } else { f64::MIN }, |a, b| {
                if lo {
                    a.min(b)
                } else {
                    a.max(b)
                }
            })
    };
    (f(&xs, true), f(&ys, true), f(&xs, false), f(&ys, false))
}

fn covered(c: &Flowchart, g: &Geometry) -> usize {
    let mut n = 0;
    for (e, eg) in g.edges.iter().enumerate() {
        let (Some(l), Some(edge)) = (&eg.label, c.edges.get(e)) else {
            continue;
        };
        let pts = &eg.points;
        if pts.len() < 2 {
            continue;
        }
        let (w, h) = chip_size(&l.label);
        let chip = (l.x - w / 2.0, l.y - h / 2.0, l.x + w / 2.0, l.y + h / 2.0);
        let mut ends = Vec::new();
        if edge.arrow_end != Arrow::None {
            let (a, b) = (pts[pts.len() - 1], pts[pts.len() - 2]);
            ends.push(marker_box((a.x, a.y), (b.x, b.y)));
        }
        if edge.arrow_start != Arrow::None {
            ends.push(marker_box((pts[0].x, pts[0].y), (pts[1].x, pts[1].y)));
        }
        let hit =
            |m: (f64, f64, f64, f64)| chip.0 < m.2 && m.0 < chip.2 && chip.1 < m.3 && m.1 < chip.3;
        if ends.into_iter().any(hit) {
            n += 1;
        }
    }
    n
}

#[test]
fn no_chip_covers_its_own_arrowhead() {
    let mut bad = Vec::new();
    for (name, c) in corpus() {
        let o = RenderOptions::default();
        let mut fuel = Fuel::new(o.fuel);
        let mut d = Diagnostics::new(false);
        let Ok(g) = layout_flowchart(&c, &o, &mut fuel, &mut d) else {
            continue;
        };
        let k = covered(&c, &g);
        if k > 0 {
            bad.push((name, k));
        }
    }
    let total: usize = bad.iter().map(|b| b.1).sum();
    assert!(
        bad.is_empty(),
        "{} chips in {} diagrams: {:?}",
        total,
        bad.len(),
        bad
    );
}

type Box4 = (f64, f64, f64, f64);

fn title_boxes(g: &Geometry) -> Vec<Box4> {
    g.clusters
        .iter()
        .filter(|c| c.label.width > 0.0)
        .map(|c| {
            let (w, h) = (c.label.width, c.label.height);
            (
                c.label_x - w / 2.0,
                c.label_y - h / 2.0,
                c.label_x + w / 2.0,
                c.label_y + h / 2.0,
            )
        })
        .collect()
}

/// Whether segment a–b passes through the interior of `r` (Liang–Barsky clip).
fn crosses(a: (f64, f64), b: (f64, f64), r: Box4) -> bool {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, q) in [
        (-dx, a.0 - r.0),
        (dx, r.2 - a.0),
        (-dy, a.1 - r.1),
        (dy, r.3 - a.1),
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
    t1 - t0 > 1e-6
}

#[test]
fn labelled_branches_leave_cluster_borders_and_other_connectors_visible() {
    let source = include_str!("fixtures/flowcharts/assurance-pipeline.mmd");
    let o = RenderOptions::default();
    let mut d = Diagnostics::new(false);
    let Diagram::Flowchart(c) = parse(
        source,
        &ParseOptions {
            strict: true,
            limits: o.limits,
        },
        &mut d,
    )
    .unwrap() else {
        panic!("flowchart")
    };
    let g = layout_flowchart(&c, &o, &mut Fuel::new(o.fuel), &mut d).unwrap();
    assert_eq!(g.edges.iter().filter(|e| e.label.is_some()).count(), 7);
    let mut hits = Vec::new();
    for (i, e) in g.edges.iter().enumerate() {
        let l = e.label.as_ref().unwrap();
        let (w, h) = chip_size(&l.label);
        let chip = (
            l.x - w / 2.0 - 4.0,
            l.y - h / 2.0 - 4.0,
            l.x + w / 2.0 + 4.0,
            l.y + h / 2.0 + 4.0,
        );
        for cl in &g.clusters {
            let corners = [
                (cl.x, cl.y),
                (cl.x + cl.w, cl.y),
                (cl.x + cl.w, cl.y + cl.h),
                (cl.x, cl.y + cl.h),
                (cl.x, cl.y),
            ];
            if corners.windows(2).any(|s| crosses(s[0], s[1], chip)) {
                hits.push(format!("label {i} covers a cluster border"));
            }
        }
        for (j, other) in g.edges.iter().enumerate() {
            if i != j
                && other
                    .points
                    .windows(2)
                    .any(|s| crosses((s[0].x, s[0].y), (s[1].x, s[1].y), chip))
            {
                hits.push(format!("label {i} covers connector {j}"));
            }
        }
    }
    assert!(hits.is_empty(), "{}", hits.join("\n"));
}

#[test]
fn chips_and_edges_keep_off_cluster_titles() {
    let mut chips = Vec::new();
    let mut edges = Vec::new();
    for (name, c) in corpus() {
        let o = RenderOptions::default();
        let mut fuel = Fuel::new(o.fuel);
        let mut d = Diagnostics::new(false);
        let Ok(g) = layout_flowchart(&c, &o, &mut fuel, &mut d) else {
            continue;
        };
        let titles = title_boxes(&g);
        for eg in &g.edges {
            if let Some(l) = &eg.label {
                let (w, h) = chip_size(&l.label);
                let chip = (l.x - w / 2.0, l.y - h / 2.0, l.x + w / 2.0, l.y + h / 2.0);
                if titles
                    .iter()
                    .any(|t| chip.0 < t.2 && t.0 < chip.2 && chip.1 < t.3 && t.1 < chip.3)
                {
                    chips.push(name.clone());
                }
            }
            let hit = eg.points.windows(2).any(|s| {
                titles
                    .iter()
                    .any(|&t| crosses((s[0].x, s[0].y), (s[1].x, s[1].y), t))
            });
            if hit {
                edges.push(name.clone());
            }
        }
    }
    assert!(
        chips.is_empty() && edges.is_empty(),
        "chips {:?}\nedges {:?}",
        chips,
        edges
    );
}

fn layout(src: &str) -> (Flowchart, Geometry) {
    let o = RenderOptions::default();
    let po = ParseOptions {
        strict: false,
        limits: o.limits,
    };
    let mut d = Diagnostics::new(false);
    let Ok(Diagram::Flowchart(c)) = parse(src, &po, &mut d) else {
        panic!("not a flowchart");
    };
    let mut fuel = Fuel::new(o.fuel);
    let g = layout_flowchart(&c, &o, &mut fuel, &mut d).expect("layout");
    (c, g)
}

/// Interior bends of an edge, the corners its rounded path turns at.
fn bends(pts: &[merlion_render::geometry::Point]) -> Vec<(f64, f64)> {
    pts.windows(3)
        .filter(|w| {
            let (ax, ay) = (w[1].x - w[0].x, w[1].y - w[0].y);
            let (bx, by) = (w[2].x - w[1].x, w[2].y - w[1].y);
            (ax * by - ay * bx).abs() > 1e-6
        })
        .map(|w| (w[1].x, w[1].y))
        .collect()
}

fn chips_on_own_bend(g: &Geometry) -> usize {
    g.edges
        .iter()
        .filter(|eg| {
            eg.label.as_ref().is_some_and(|l| {
                let (w, h) = chip_size(&l.label);
                bends(&eg.points)
                    .iter()
                    .any(|&(x, y)| (x - l.x).abs() < w / 2.0 && (y - l.y).abs() < h / 2.0)
            })
        })
        .count()
}

/// A chip over its own edge's bend hides which way the edge turns.
#[test]
fn no_chip_covers_a_bend_of_its_own_edge() {
    let bad: Vec<(String, usize)> = corpus()
        .into_iter()
        .filter_map(|(name, c)| {
            let o = RenderOptions::default();
            let mut fuel = Fuel::new(o.fuel);
            let mut d = Diagnostics::new(false);
            let g = layout_flowchart(&c, &o, &mut fuel, &mut d).ok()?;
            let k = chips_on_own_bend(&g);
            (k > 0).then_some((name, k))
        })
        .collect();
    assert!(bad.is_empty(), "chips on their own bend: {bad:?}");
}

const FAN: &str = "flowchart TD
  v3{Needs x86-64-v3?} -->|no| ros[Runs, 1.33-1.36x CPU]
  v3 -->|Docker Desktop 4.58.1| ddok[Runs, measured]
  v3 -->|OrbStack 2.2.4| f2[Fails, measured]
  v3 -->|Apple container| unk[Not measured]
";

/// Vertical runs `(x, y0, y1)` of an edge, top to bottom.
fn verticals(pts: &[merlion_render::geometry::Point]) -> Vec<(f64, f64, f64)> {
    pts.windows(2)
        .filter(|s| (s[0].x - s[1].x).abs() < 1e-6 && (s[0].y - s[1].y).abs() > 4.0)
        .map(|s| (s[0].x, s[0].y.min(s[1].y), s[0].y.max(s[1].y)))
        .collect()
}

/// First horizontal jog height of an edge.
fn jog_y(pts: &[merlion_render::geometry::Point]) -> f64 {
    pts.windows(2)
        .find(|s| (s[0].y - s[1].y).abs() < 1e-6 && (s[0].x - s[1].x).abs() > 1e-6)
        .map_or(f64::NAN, |s| s[0].y)
}

/// A fan's legs never run alongside each other, and the two sides of the fan turn
/// at matching heights (specs/layout.md#6-edge-routing).
#[test]
fn fan_out_legs_stay_apart_and_sides_turn_together() {
    let (_, g) = layout(FAN);
    let vs: Vec<_> = g.edges.iter().map(|e| verticals(&e.points)).collect();
    for i in 0..vs.len() {
        for j in i + 1..vs.len() {
            for a in &vs[i] {
                for b in &vs[j] {
                    let dx = (a.0 - b.0).abs();
                    let overlap = a.2.min(b.2) - a.1.max(b.1);
                    assert!(
                        !(dx > 1e-6 && dx < 3.0 && overlap > 4.0),
                        "edges {i} and {j} run {dx:.2} px apart for {overlap:.0} px"
                    );
                }
            }
        }
    }
    // Left to right by port, whatever the source order.
    let mut by_port: Vec<_> = g.edges.iter().collect();
    by_port.sort_by(|a, b| a.points[0].x.total_cmp(&b.points[0].x));
    let y: Vec<f64> = by_port.iter().map(|e| jog_y(&e.points)).collect();
    assert!(
        (y[0] - y[3]).abs() < 1e-6,
        "outer edges turn at {} and {}",
        y[0],
        y[3]
    );
    assert!(
        (y[1] - y[2]).abs() < 1e-6,
        "inner edges turn at {} and {}",
        y[1],
        y[2]
    );
    assert_eq!(chips_on_own_bend(&g), 0);
}

/// Two boxes `(left, top, right, bottom)` share some area.
fn overlap(a: (f64, f64, f64, f64), b: (f64, f64, f64, f64)) -> bool {
    a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3
}

#[test]
fn self_loop_labels_clear_each_other_and_the_node() {
    for direction in ["TD", "BT", "LR", "RL"] {
        for loops in [
            "B -->|retry| B\n B -->|poll again| B",
            "B -->|a| B\n B -->|b<br/>c| B\n B -->|poll once more| B",
            "B -->|retry| B\n B --> B",
        ] {
            let src = format!("flowchart {direction}\n A --> B\n {loops}\n B --> C\n");
            let o = RenderOptions::default();
            let po = ParseOptions {
                strict: false,
                limits: o.limits,
            };
            let mut d = Diagnostics::new(false);
            let Ok(Diagram::Flowchart(c)) = parse(&src, &po, &mut d) else {
                panic!("flowchart");
            };
            let g = layout_flowchart(&c, &o, &mut Fuel::new(o.fuel), &mut d).unwrap();
            let mut boxes: Vec<_> = g
                .nodes
                .iter()
                .map(|n| {
                    let (w, h) = (n.w / 2.0, n.h / 2.0);
                    (n.x - w, n.y - h, n.x + w, n.y + h)
                })
                .collect();
            for l in g.edges.iter().filter_map(|e| e.label.as_ref()) {
                let (w, h) = chip_size(&l.label);
                let chip = (l.x - w / 2.0, l.y - h / 2.0, l.x + w / 2.0, l.y + h / 2.0);
                assert!(
                    boxes.iter().all(|&b| !overlap(b, chip)),
                    "{direction} {loops}: {chip:?} in {boxes:?}"
                );
                boxes.push(chip);
            }
        }
    }
}
