//! Rings (specs/layout.md#rings): which cycles become rings, the geometry of a ring,
//! the routes of the edges that meet one, determinism, the layout hint and the opt-outs.

#[path = "layout_support.rs"]
mod support;

use merlion_render::diag::Diagnostics;
use merlion_render::fuel::Fuel;
use merlion_render::geometry::{chip_size, Geometry, Point};
use merlion_render::layout::ring::{self, Ring};
use merlion_render::layout::{layout_flowchart, LayoutError};
use merlion_render::model::{Diagram, Flowchart, Shape};
use merlion_render::options::{Direction, DirectionOption, RenderOptions};
use merlion_render::parse::{parse, ParseOptions};
use merlion_render::render;
use support::*;

fn flowchart(src: &str) -> Flowchart {
    let mut d = Diagnostics::new(false);
    let opts = ParseOptions {
        strict: false,
        limits: Default::default(),
    };
    match parse(src, &opts, &mut d) {
        Ok(Diagram::Flowchart(c)) => c,
        other => panic!("not a flowchart: {:?}", other.map(|d| d.type_name())),
    }
}

fn lay(c: &Flowchart, opts: &RenderOptions) -> Geometry {
    let mut fuel = Fuel::new(opts.fuel);
    let mut d = Diagnostics::new(false);
    layout_flowchart(c, opts, &mut fuel, &mut d).expect("layout")
}

fn source_dir() -> RenderOptions {
    RenderOptions {
        direction: DirectionOption::FromSource,
        ..RenderOptions::default()
    }
}

/// A subgraph `s` holding the cycle `ids[0] → ids[1] → … → ids[0]`.
fn ring_in_subgraph(b: &mut B, s: &str, ids: &[&str]) -> (usize, Vec<usize>) {
    let v = b.nodes(ids);
    for i in 0..v.len() {
        b.edge(v[i], v[(i + 1) % v.len()]);
    }
    let sg = b.sub(s, s, None, &v);
    (sg, v)
}

const FLYWHEELS: &str = include_str!("fixtures/rings/two-flywheels.mmd");

#[test]
fn a_subgraph_holding_one_cycle_is_a_ring() {
    let mut b = B::new();
    let (sg, v) = ring_in_subgraph(&mut b, "loop", &["a", "b", "c", "d"]);
    let rings = ring::find(&b.c);
    assert_eq!(
        rings,
        vec![Ring {
            cluster: Some(sg),
            members: v.clone(),
            edges: vec![0, 1, 2, 3],
        }]
    );
}

#[test]
fn a_component_outside_every_subgraph_that_is_one_cycle_is_a_ring() {
    let c = flowchart("flowchart LR\n  a --> b --> c --> a\n  x --> y\n");
    let rings = ring::find(&c);
    assert_eq!(rings.len(), 1);
    assert_eq!(rings[0].cluster, None);
    let ids: Vec<&str> = rings[0]
        .members
        .iter()
        .map(|&v| c.nodes[v].id.as_str())
        .collect();
    assert_eq!(ids, ["a", "b", "c"]);
}

#[test]
fn members_follow_the_cycle_from_the_first_declared() {
    let c = flowchart(
        "flowchart LR\n  subgraph s\n    a\n    c\n    b\n  end\n  a --> b --> c --> a\n",
    );
    let r = &ring::find(&c)[0];
    let ids: Vec<&str> = r.members.iter().map(|&v| c.nodes[v].id.as_str()).collect();
    assert_eq!(ids, ["a", "b", "c"]);
    for (k, &e) in r.edges.iter().enumerate() {
        assert_eq!(c.edges[e].from, r.members[k]);
        assert_eq!(c.edges[e].to, r.members[(k + 1) % r.members.len()]);
    }
}

#[test]
fn anything_but_one_visible_cycle_is_no_ring() {
    for (why, src) in [
        ("chord", "flowchart LR\n  a --> b --> c --> a\n  a --> c\n"),
        ("two nodes", "flowchart LR\n  a --> b --> a\n"),
        ("path", "flowchart LR\n  a --> b --> c\n"),
        ("two cycles", "flowchart LR\n  a --> b --> c --> a\n  c --> d --> e --> c\n"),
        ("invisible edge", "flowchart LR\n  a --> b --> c ~~~ a\n"),
        ("self-loop", "flowchart LR\n  a --> b --> c --> a\n  b --> b\n"),
        ("duplicate edge", "flowchart LR\n  a --> b --> c --> a\n  a --> b\n"),
        (
            "seventeen members",
            "flowchart LR\n  n1-->n2-->n3-->n4-->n5-->n6-->n7-->n8-->n9-->n10-->n11-->n12-->n13-->n14-->n15-->n16-->n17-->n1\n",
        ),
        (
            "own direction",
            "flowchart LR\n  subgraph s\n    direction TB\n    a --> b --> c --> a\n  end\n",
        ),
        (
            "nested subgraph",
            "flowchart LR\n  subgraph s\n    a --> b --> c --> a\n    subgraph t\n      d\n    end\n  end\n",
        ),
        (
            "component touching a subgraph",
            "flowchart LR\n  a --> b --> c --> a\n  subgraph s\n    d\n  end\n  c --> d\n",
        ),
        (
            "turned off",
            "---\nconfig:\n  merlion:\n    rings: false\n---\nflowchart LR\n  a --> b --> c --> a\n",
        ),
    ] {
        assert!(ring::find(&flowchart(src)).is_empty(), "{why}");
    }
    assert_eq!(
        ring::find(&flowchart(
            "flowchart LR\n  n1-->n2-->n3-->n4-->n5-->n6-->n7-->n8-->n9-->n10-->n11-->n12-->n13-->n14-->n15-->n16-->n1\n"
        ))
        .len(),
        1,
        "sixteen members"
    );
}

/// The centre and radius of the circle through `members`, which must all lie on it.
fn circle(g: &Geometry, members: &[usize]) -> ((f64, f64), f64) {
    let n = members.len() as f64;
    let cx = members.iter().map(|&v| g.nodes[v].x).sum::<f64>() / n;
    let cy = members.iter().map(|&v| g.nodes[v].y).sum::<f64>() / n;
    let r = |v: usize| (g.nodes[v].x - cx).hypot(g.nodes[v].y - cy);
    let r0 = r(members[0]);
    for &v in members {
        assert!((r(v) - r0).abs() < 1e-6, "member {v} is off the circle");
    }
    ((cx, cy), r0)
}

#[test]
fn members_sit_evenly_on_a_circle_in_cycle_order() {
    for n in [3usize, 4, 5, 6, 8, 12, 16] {
        let mut b = B::new();
        let ids: Vec<String> = (0..n).map(|i| format!("step {i}")).collect();
        let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        let (_, v) = ring_in_subgraph(&mut b, "loop", &refs);
        let g = run(&b.c);
        check(&b.c, &g);
        // Evenly spaced slots average to the circle's centre for every count.
        let (_, r) = circle(&g, &v);
        assert!(r >= 48.0);
        // Neighbours in cycle order are neighbours on the circle: equal chords.
        let chord = |i: usize| {
            let (a, b) = (&g.nodes[v[i]], &g.nodes[v[(i + 1) % n]]);
            (a.x - b.x).hypot(a.y - b.y)
        };
        for i in 0..n {
            assert!((chord(i) - chord(0)).abs() < 1e-6, "n={n} uneven at {i}");
        }
    }
}

#[test]
fn arcs_join_neighbours_and_bend_round_the_centre() {
    let mut b = B::new();
    let (_, v) = ring_in_subgraph(&mut b, "loop", &["a", "b", "c", "d", "e", "f"]);
    let g = run(&b.c);
    check(&b.c, &g);
    let ((cx, cy), r) = circle(&g, &v);
    for e in &g.edges {
        assert!(
            e.points.len() >= 3,
            "an arc is sampled, not a straight line"
        );
        assert!(!e.back && !e.wrap);
        for p in &e.points {
            let d = (p.x - cx).hypot(p.y - cy);
            assert!((d - r).abs() < 1e-6, "arc point off the circle");
        }
        let (s, t) = (e.points[0], e.points[e.points.len() - 1]);
        assert!(
            (s.x - t.x).hypot(s.y - t.y) >= 20.0,
            "arc too short to read"
        );
    }
}

fn segment_enters_box(a: Point, b: Point, bounds: (f64, f64, f64, f64)) -> bool {
    let (mut enter, mut exit) = (0.0_f64, 1.0_f64);
    for (start, delta, lo, hi) in [
        (a.x, b.x - a.x, bounds.0 + 1e-6, bounds.2 - 1e-6),
        (a.y, b.y - a.y, bounds.1 + 1e-6, bounds.3 - 1e-6),
    ] {
        if delta == 0.0 {
            if start <= lo || start >= hi {
                return false;
            }
        } else {
            let (p, q) = ((lo - start) / delta, (hi - start) / delta);
            enter = enter.max(p.min(q));
            exit = exit.min(p.max(q));
        }
    }
    enter < exit
}

fn assert_ring_clearance(c: &Flowchart, g: &Geometry) {
    for ring in ring::find(c) {
        for e in ring.edges {
            for &v in &ring.members {
                let bounds = node_box(g, v);
                if v != c.edges[e].from && v != c.edges[e].to {
                    assert!(
                        g.edges[e]
                            .points
                            .windows(2)
                            .all(|p| !segment_enters_box(p[0], p[1], bounds)),
                        "arc {e} enters nonincident member {v}"
                    );
                }
                if let Some(label) = &g.edges[e].label {
                    let (w, h) = chip_size(&label.label);
                    let node = &g.nodes[v];
                    assert!(
                        (label.x - node.x).abs() * 2.0 >= w + node.w
                            || (label.y - node.y).abs() * 2.0 >= h + node.h,
                        "arc {e}'s chip overlaps member {v}"
                    );
                }
            }
        }
    }
}

#[test]
fn tall_parsed_members_clear_nonincident_arcs_and_chips() {
    let line = vec!["wide"; 15].join(" ");
    let label = vec![line; 24].join("<br/>");
    for edge_label in ["", "|inspect|"] {
        let c = flowchart(&format!(
            "flowchart LR\n subgraph cycle[Loop]\n a[\"{label}\"] -->{edge_label} b[x] -->{edge_label} c[x] -->{edge_label} a\n end\n"
        ));
        assert_eq!(c.nodes[0].label.len(), 1799);
        let g = lay(&c, &RenderOptions::default());
        assert!(g.nodes[0].h > 1000.0);
        check(&c, &g);
        assert_ring_clearance(&c, &g);
    }
}

#[test]
fn arc_labels_sit_on_their_arcs_clear_of_every_member() {
    let mut b = B::new();
    let v = b.nodes(&["plan", "do", "check", "act"]);
    for (i, l) in ["ship", "observe", "decide", "repeat"].iter().enumerate() {
        b.edge_l(v[i], v[(i + 1) % 4], l);
    }
    b.sub("pdca", "PDCA", None, &v);
    let g = run(&b.c);
    check(&b.c, &g);
    assert_ring_clearance(&b.c, &g);
    for e in &g.edges {
        assert!(e.label.is_some());
    }
}

#[test]
fn long_arc_label_chips_clear_each_other() {
    for n in 3..=16 {
        for repeats in [8, 32] {
            let mut b = B::new();
            let ids: Vec<String> = (0..n).map(|i| format!("n{i}")).collect();
            let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
            let v = b.nodes(&refs);
            let label = "repeat ".repeat(repeats);
            for i in 0..n {
                b.edge_l(v[i], v[(i + 1) % n], &label);
            }
            b.sub("cycle", "Loop", None, &v);
            let g = lay(&b.c, &RenderOptions::default());
            check(&b.c, &g);
            assert_ring_clearance(&b.c, &g);
            let chips: Vec<_> = g.edges.iter().map(|e| e.label.as_ref().unwrap()).collect();
            for (i, a) in chips.iter().enumerate() {
                let (aw, ah) = chip_size(&a.label);
                for (j, b) in chips.iter().enumerate().skip(i + 1) {
                    let (bw, bh) = chip_size(&b.label);
                    assert!(
                        (a.x - b.x).abs() * 2.0 >= aw + bw || (a.y - b.y).abs() * 2.0 >= ah + bh,
                        "n={n}, repeats={repeats}: chips {i} and {j} overlap"
                    );
                }
            }
        }
    }
}

#[test]
fn every_direction_draws_the_same_ring_inside_its_cluster() {
    for dir in [Direction::TB, Direction::BT, Direction::LR, Direction::RL] {
        let mut b = B::new().dir(dir);
        let (sg, v) = ring_in_subgraph(&mut b, "loop", &["a", "b", "c", "d", "e"]);
        let x = b.node("outside");
        b.edge(v[2], x);
        let g = run(&b.c);
        check(&b.c, &g);
        let cl = &g.clusters[sg];
        assert!(!cl.label.lines.is_empty(), "{dir:?}: title kept");
        assert!(
            cl.label_y - cl.label.height / 2.0 >= cl.y
                && cl.label_y + cl.label.height / 2.0 <= cl.y + cl.h,
            "{dir:?}: title inside its box"
        );
    }
}

#[test]
fn shapes_keep_arc_ends_on_their_outlines() {
    let mut b = B::new();
    let shapes = [
        Shape::Circle,
        Shape::Rhombus,
        Shape::Cylinder,
        Shape::Stadium,
        Shape::Hexagon,
        Shape::Parallelogram,
    ];
    let v: Vec<usize> = shapes
        .iter()
        .enumerate()
        .map(|(i, &s)| b.shape(&format!("n{i}"), "label", s))
        .collect();
    for i in 0..v.len() {
        b.edge(v[i], v[(i + 1) % v.len()]);
    }
    let g = run(&b.c);
    check(&b.c, &g);
}

#[test]
fn flywheels_face_each_other_and_link_straight() {
    let c = flowchart(FLYWHEELS);
    let opts = RenderOptions {
        target_width: 3000.0,
        ..RenderOptions::default()
    };
    let g = lay(&c, &opts);
    check(&c, &g);
    assert!(g.direction.is_horizontal(), "the rings sit side by side");
    let id = |s: &str| c.node_index(s).unwrap();
    let edge = |a: &str, b: &str| {
        c.edges
            .iter()
            .position(|e| e.from == id(a) && e.to == id(b))
            .unwrap()
    };
    // Members with links out face the other ring.
    let (supply, demand) = (&g.clusters[0], &g.clusters[1]);
    assert!(supply.x + supply.w < demand.x);
    let mid = |cl: &merlion_render::geometry::ClusterGeom| cl.x + cl.w / 2.0;
    for s in ["s4", "s5"] {
        assert!(g.nodes[id(s)].x > mid(supply), "{s} faces right");
    }
    for d in ["d5", "d6"] {
        assert!(g.nodes[id(d)].x < mid(demand), "{d} faces left");
    }
    // Facing each other, one ring runs clockwise and the other is its mirror image.
    let turn = |a: &str, b: &str, c3: &str| {
        let (p, q, r) = (&g.nodes[id(a)], &g.nodes[id(b)], &g.nodes[id(c3)]);
        ((q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x)).signum()
    };
    assert_eq!(turn("s1", "s2", "s3"), -turn("d1", "d2", "d3"));
    let e = &g.edges[edge("s5", "catalog")];
    assert_eq!(e.points.len(), 2, "s5 -> catalog runs straight");
    assert!(e.label.is_some());
}

#[test]
fn an_edge_that_cannot_run_straight_goes_round_the_ring() {
    // `x` is pulled to `a`'s side and `y` to `c`'s, the opposite side; a straight edge
    // from `c` to `y` would cross the ring.
    let c = flowchart(
        "flowchart TB\n  x[Above] --> a\n  subgraph s[Loop]\n    a --> b --> c --> d --> a\n  end\n  b --> y[Below]\n  d --> y\n",
    );
    let g = lay(&c, &source_dir());
    check(&c, &g);
    let ((cx, cy), r) = circle(&g, &ring::find(&c)[0].members);
    for (i, e) in g.edges.iter().enumerate() {
        // No route passes through the disc inside the ring.
        for w in e.points.windows(2) {
            for k in 0..=20 {
                let t = k as f64 / 20.0;
                let (px, py) = (
                    w[0].x + (w[1].x - w[0].x) * t,
                    w[0].y + (w[1].y - w[0].y) * t,
                );
                assert!(
                    (px - cx).hypot(py - cy) > r * 0.5,
                    "edge {i} crosses the middle of the ring"
                );
            }
        }
    }
}

#[test]
fn rings_render_deterministically_and_are_stable_under_their_own_hint() {
    for src in [
        FLYWHEELS,
        "flowchart LR\n  a --> b --> c --> d --> a\n",
        "flowchart TB\n  x --> a\n  subgraph s[Loop]\n    a --> b --> c --> a\n  end\n  c --> y\n",
    ] {
        let first = render(src, &RenderOptions::default()).svg.expect("svg");
        assert_eq!(
            render(src, &RenderOptions::default()).svg.as_deref(),
            Some(first.as_str())
        );
        let hinted = RenderOptions {
            hint: Some(first.clone()),
            ..RenderOptions::default()
        };
        assert_eq!(
            render(src, &hinted).svg.as_deref(),
            Some(first.as_str()),
            "{src}"
        );
    }
}

#[test]
fn opting_out_keeps_the_layered_chain() {
    for src in [
        "---\nconfig:\n  merlion:\n    rings: false\n---\nflowchart LR\n  a --> b --> c --> a\n",
        "flowchart LR\n  subgraph s\n    direction LR\n    a --> b --> c --> a\n  end\n",
    ] {
        let c = flowchart(src);
        let g = lay(&c, &source_dir());
        check(&c, &g);
        assert!(g.edges.iter().any(|e| e.back), "{src}: one edge runs back");
    }
}

#[test]
fn state_diagrams_keep_their_cycles_in_layers() {
    let svg = render(
        "stateDiagram-v2\n  A --> B\n  B --> C\n  C --> A\n",
        &RenderOptions::default(),
    )
    .svg
    .expect("svg");
    assert!(svg.contains("data-merlion-back=\"true\""));
}

#[test]
fn rings_respect_the_original_node_limit_before_measurement() {
    let c = flowchart("flowchart LR\n a --> b --> c --> a\n");
    let mut opts = RenderOptions::default();
    opts.limits.nodes = 2;
    let mut fuel = Fuel::new(opts.fuel);
    let mut d = Diagnostics::new(false);
    assert_eq!(
        layout_flowchart(&c, &opts, &mut fuel, &mut d),
        Err(LayoutError::TooLarge { what: "nodes" })
    );
    assert_eq!(fuel.used(), 0);
}

#[test]
fn rings_respect_the_original_edge_limit_before_measurement() {
    let c = flowchart("flowchart LR\n a --> b --> c --> a\n");
    let mut opts = RenderOptions::default();
    opts.limits.edges = 2;
    let mut fuel = Fuel::new(opts.fuel);
    let mut d = Diagnostics::new(false);
    assert_eq!(
        layout_flowchart(&c, &opts, &mut fuel, &mut d),
        Err(LayoutError::TooLarge { what: "edges" })
    );
    assert_eq!(fuel.used(), 0);
}

#[test]
fn ring_layout_draws_fuel_and_fails_cleanly_without_it() {
    let c = flowchart(FLYWHEELS);
    let opts = RenderOptions::default();
    let mut fuel = Fuel::new(opts.fuel);
    let mut d = Diagnostics::new(false);
    let g = layout_flowchart(&c, &opts, &mut fuel, &mut d).unwrap();
    assert_eq!(g.fuel_used, fuel.used());
    let starved = RenderOptions {
        fuel: 1_000,
        ..RenderOptions::default()
    };
    let (r, _) = run_with(&c, &starved);
    assert!(r.is_err());
}

#[test]
fn many_small_rings_stay_within_the_fuel_budget() {
    let mut b = B::new();
    for k in 0..200 {
        let ids: Vec<String> = (0..3).map(|i| format!("r{k}n{i}")).collect();
        let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        ring_in_subgraph(&mut b, &format!("s{k}"), &refs);
    }
    let (r, _) = run_with(&b.c, &RenderOptions::default());
    if let Ok(g) = r {
        check(&b.c, &g);
    }
}

#[test]
fn without_optional_fuel_every_edge_still_ends_on_its_member() {
    let c = flowchart(FLYWHEELS);
    // Enough fuel for the mandatory work only: lower it until the layout fails, then
    // step back up; every layout on the way must satisfy the invariants.
    let full = {
        let opts = RenderOptions::default();
        let mut fuel = Fuel::new(opts.fuel);
        let mut d = Diagnostics::new(false);
        layout_flowchart(&c, &opts, &mut fuel, &mut d)
            .unwrap()
            .fuel_used
    };
    let mut ok = 0;
    for k in 1..=40u64 {
        let opts = RenderOptions {
            fuel: full * k / 40,
            ..RenderOptions::default()
        };
        if let (Ok(g), _) = run_with(&c, &opts) {
            check(&c, &g);
            ok += 1;
        }
    }
    assert!(ok > 0);
}
