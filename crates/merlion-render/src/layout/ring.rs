//! Rings (specs/layout.md#rings). A flowchart cycle drawn by the layered engine is a
//! chain with one edge running back from the last node to the first. When a subgraph's
//! members form exactly one directed cycle, or a connected component outside every
//! subgraph is one, the cycle is the diagram's subject, and this module draws it as a
//! ring: the members sit on a circle in cycle order and every cycle edge is an arc.
//!
//! The layered engine still places everything else. Each ring enters it as one
//! placeholder node whose fixed size is the ring's region (the ring, a margin round it
//! and the cluster title), so the engine reserves the room and keeps other nodes and
//! labels out of it. Each ring is then turned, and mirrored where that brings members
//! nearer the nodes their other edges reach. Such an edge runs straight between its two
//! nodes when nothing is in the way; otherwise it keeps the engine's route to the region
//! and goes on round the ring, through the margin, to its member.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use crate::diag::Diagnostics;
use crate::fuel::{Fuel, OutOfFuel};
use crate::geometry::{chip_size, EdgeGeom, EdgeLabelGeom, Geometry, NodeGeom, Point};
use crate::math::{abs, clamp, hypot, max, min, sin_cos_deg};
use crate::model::{ClassIndex, Flowchart, Node, Reserve, Shape, Stroke};
use crate::options::RenderOptions;
use crate::text::{self, LabelLayout, TextStyle, Weight};

use super::{measure, pipeline, LayoutError};

/// Fewest members a ring has: a two-node cycle reads as a pair of opposed edges.
pub const MIN_MEMBERS: usize = 3;
/// Most members a ring has; a longer cycle keeps the layered layout.
pub const MAX_MEMBERS: usize = 16;
/// Least clearance between the boxes of two members, along whichever axis separates
/// them, in px: room for an arc and its arrowhead.
pub const GAP: f64 = 32.0;
/// Least length of the arc drawn between two neighbouring members, in px.
pub const MIN_ARC: f64 = 28.0;
/// Room between the ring's outermost box or arc and its region's boundary, in px. An
/// edge arriving at the boundary crosses it to reach its member.
pub const MARGIN: f64 = 16.0;
/// Least radius of the circle through the members' centres, in px.
const MIN_RADIUS: f64 = 48.0;
/// Radius growth per round while an arc is too short or a label chip overlaps a box.
const GROW: f64 = 4.0;
/// Most rounds of growth before sizing rejects a ring that still has a collision.
const MAX_GROW: usize = 256;
/// Largest angle between two consecutive points of a drawn arc, in degrees.
const ARC_STEP: f64 = 4.0;
/// Clearance between an arc's label chip and the members' boxes, in px.
const LABEL_CLEAR: f64 = 4.0;

/// One cycle drawn as a ring.
#[derive(Clone, Debug, PartialEq)]
pub struct Ring {
    /// The subgraph holding the ring; `None` for a component outside every subgraph.
    pub cluster: Option<usize>,
    /// Members in cycle order, starting from the first declared.
    pub members: Vec<usize>,
    /// `edges[i]` runs from `members[i]` to `members[(i + 1) % n]`.
    pub edges: Vec<usize>,
}

/// The rings of `chart`, in subgraph order then by first member. A subgraph is a ring
/// when it has no nested subgraph and no `direction` of its own, holds 3 to 16 member
/// nodes, and the visible edges among its members are exactly one directed cycle
/// through all of them. A connected component whose nodes are all outside every
/// subgraph is a ring under the same rule. `config.merlion.rings: false` turns rings off.
pub fn find(chart: &Flowchart) -> Vec<Ring> {
    if chart.meta.rings == Some(false) {
        return Vec::new();
    }
    let n = chart.nodes.len();
    let ns = chart.subgraphs.len();
    let mut has_child = vec![false; ns];
    for sg in &chart.subgraphs {
        if let Some(p) = sg.parent.filter(|&p| p < ns) {
            has_child[p] = true;
        }
    }
    let candidate: Vec<bool> = chart
        .subgraphs
        .iter()
        .enumerate()
        .map(|(s, sg)| {
            !has_child[s]
                && sg.direction.is_none()
                && (MIN_MEMBERS..=MAX_MEMBERS).contains(&sg.nodes.len())
        })
        .collect();

    // Components over every edge, so a ring outside the subgraphs touches nothing else.
    let mut parent: Vec<usize> = (0..n).collect();
    for e in &chart.edges {
        if e.from < n && e.to < n {
            let (a, b) = (find_root(&mut parent, e.from), find_root(&mut parent, e.to));
            if a != b {
                parent[max_usize(a, b)] = min_usize(a, b);
            }
        }
    }
    let root: Vec<usize> = (0..n).map(|v| find_root(&mut parent, v)).collect();

    // Edges inside each candidate subgraph, and inside each component.
    let mut inside_sg: Vec<Vec<usize>> = vec![Vec::new(); ns];
    let mut inside_comp: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, e) in chart.edges.iter().enumerate() {
        if e.from >= n || e.to >= n {
            continue;
        }
        inside_comp[root[e.from]].push(i);
        let (a, b) = (chart.nodes[e.from].subgraph, chart.nodes[e.to].subgraph);
        if let (Some(a), Some(b)) = (a, b) {
            if a == b && candidate.get(a).copied().unwrap_or(false) {
                inside_sg[a].push(i);
            }
        }
    }

    let mut rings = Vec::new();
    for (s, sg) in chart.subgraphs.iter().enumerate() {
        if !candidate[s] || sg.nodes.iter().any(|&v| v >= n) {
            continue;
        }
        if let Some((members, edges)) = cycle(chart, &sg.nodes, &inside_sg[s]) {
            rings.push(Ring {
                cluster: Some(s),
                members,
                edges,
            });
        }
    }
    let mut comp_nodes: Vec<Vec<usize>> = vec![Vec::new(); n];
    for v in 0..n {
        comp_nodes[root[v]].push(v);
    }
    for (r, nodes) in comp_nodes.iter().enumerate() {
        if !(MIN_MEMBERS..=MAX_MEMBERS).contains(&nodes.len())
            || nodes.iter().any(|&v| chart.nodes[v].subgraph.is_some())
        {
            continue;
        }
        if let Some((members, edges)) = cycle(chart, nodes, &inside_comp[r]) {
            rings.push(Ring {
                cluster: None,
                members,
                edges,
            });
        }
    }
    rings
}

fn find_root(parent: &mut [usize], mut v: usize) -> usize {
    while parent[v] != v {
        parent[v] = parent[parent[v]];
        v = parent[v];
    }
    v
}

fn max_usize(a: usize, b: usize) -> usize {
    if a > b {
        a
    } else {
        b
    }
}

fn min_usize(a: usize, b: usize) -> usize {
    if a < b {
        a
    } else {
        b
    }
}

/// The members in cycle order from `nodes[0]` and the cycle's edges, when `edges` (the
/// edges among `nodes`) are exactly one visible directed cycle through every node.
fn cycle(chart: &Flowchart, nodes: &[usize], edges: &[usize]) -> Option<(Vec<usize>, Vec<usize>)> {
    let k = nodes.len();
    if edges.len() != k {
        return None;
    }
    let mut sorted = nodes.to_vec();
    sorted.sort_unstable();
    let pos = |v: usize| sorted.binary_search(&v).ok();
    let mut out: Vec<Option<usize>> = vec![None; k];
    let mut indeg = vec![0u8; k];
    for &e in edges {
        let edge = &chart.edges[e];
        if edge.stroke == Stroke::Invisible || edge.from == edge.to {
            return None;
        }
        let (a, b) = (pos(edge.from)?, pos(edge.to)?);
        if out[a].replace(e).is_some() {
            return None;
        }
        indeg[b] += 1;
        if indeg[b] > 1 {
            return None;
        }
    }
    let start = *nodes.first()?;
    let mut seen = vec![false; k];
    let mut members = Vec::with_capacity(k);
    let mut order = Vec::with_capacity(k);
    let mut v = start;
    for _ in 0..k {
        let p = pos(v)?;
        if seen[p] {
            return None;
        }
        seen[p] = true;
        members.push(v);
        let e = out[p]?;
        order.push(e);
        v = chart.edges[e].to;
    }
    (v == start).then_some((members, order))
}

/// Angle of slot `k` of `n`, in degrees clockwise from the positive x axis (screen y
/// points down): slot 0 is at the top, or half a step past it when `half` is set.
fn slot_angle(k: usize, n: usize, half: bool) -> f64 {
    let step = 360.0 / n as f64;
    -90.0 + (k as f64 + if half { 0.5 } else { 0.0 }) * step
}

fn unit(deg: f64) -> (f64, f64) {
    let (s, c) = sin_cos_deg(deg);
    (c, s)
}

/// An axis-aligned box by centre and size.
#[derive(Clone, Copy, Debug)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl Rect {
    fn contains(&self, px: f64, py: f64) -> bool {
        abs(px - self.x) <= self.w / 2.0 && abs(py - self.y) <= self.h / 2.0
    }

    fn overlaps(&self, o: &Rect) -> bool {
        abs(self.x - o.x) * 2.0 < self.w + o.w && abs(self.y - o.y) * 2.0 < self.h + o.h
    }
}

/// Bounds of a clockwise circle arc, with angles in the slots' unwrapped range.
fn arc_rect(r: f64, from: f64, to: f64) -> Rect {
    let (ax, ay) = unit(from);
    let (bx, by) = unit(to);
    let (mut x0, mut x1) = (min(ax, bx) * r, max(ax, bx) * r);
    let (mut y0, mut y1) = (min(ay, by) * r, max(ay, by) * r);
    for quarter in -1..=4 {
        let t = quarter as f64 * 90.0;
        if t > from && t < to {
            let (ux, uy) = unit(t);
            x0 = min(x0, ux * r);
            x1 = max(x1, ux * r);
            y0 = min(y0, uy * r);
            y1 = max(y1, uy * r);
        }
    }
    Rect {
        x: (x0 + x1) / 2.0,
        y: (y0 + y1) / 2.0,
        w: x1 - x0,
        h: y1 - y0,
    }
}

/// The angle in `[from, to]` where the circle of radius `r` leaves the region `inside`
/// holds at `from` (or enters it, walking from `to` back toward `from`): sampled in
/// half-degree steps, then bisected.
fn crossing(r: f64, from: f64, to: f64, inside: &dyn Fn(f64, f64) -> bool) -> f64 {
    let at = |deg: f64| {
        let (ux, uy) = unit(deg);
        inside(ux * r, uy * r)
    };
    let span = to - from;
    let steps = clamp(abs(span) * 2.0, 1.0, 1440.0) as usize;
    let mut lo = from;
    let mut hi = to;
    for i in 1..=steps {
        let t = from + span * i as f64 / steps as f64;
        if !at(t) {
            hi = t;
            break;
        }
        lo = t;
    }
    for _ in 0..40 {
        let mid = (lo + hi) / 2.0;
        if at(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    hi
}

/// The drawn part of the arc from slot `a` to slot `b` (a neighbour): the angles where it
/// leaves `a`'s box and reaches `b`'s, given boxes as predicates relative to the ring centre.
fn arc_span(
    r: f64,
    ta: f64,
    tb: f64,
    in_a: &dyn Fn(f64, f64) -> bool,
    in_b: &dyn Fn(f64, f64) -> bool,
) -> (f64, f64) {
    (crossing(r, ta, tb, in_a), crossing(r, tb, ta, in_b))
}

/// The ring's circle and the room it takes.
#[derive(Clone, Debug)]
struct Plan {
    n: usize,
    half: bool,
    r: f64,
    /// Region size, margin and title included.
    w: f64,
    h: f64,
    /// Centre of the circle relative to the centre of the region.
    ox: f64,
    oy: f64,
    /// Box around the members and arcs, relative to the centre of the circle:
    /// `(left, top, right, bottom)`.
    bbox: (f64, f64, f64, f64),
}

/// Measured sizes of a ring's members, arc labels and title.
struct Sizes {
    node: Vec<(f64, f64)>,
    label: Vec<LabelLayout>,
    edge_label: Vec<Option<LabelLayout>>,
    /// The cluster title, drawn inside the region's top band.
    title: Option<LabelLayout>,
}

/// Fuel for one pass of arc clipping over a ring of `n`: two crossings per arc, each at
/// most `720 / n` samples and 40 bisection steps.
fn arc_cost(n: usize) -> u64 {
    let n = n.max(1) as u64;
    2 * n * (720 / n + 41)
}

fn plan(sizes: &Sizes, fuel: &mut Fuel) -> Result<Plan, LayoutError> {
    let n = sizes.node.len();
    let mandatory = |fuel: &mut Fuel, units: u64| {
        fuel.burn(units)
            .map_err(|_| LayoutError::TooLarge { what: "fuel" })
    };
    mandatory(fuel, 2 * (n * n) as u64)?;
    let bw = sizes.node.iter().map(|s| s.0).fold(0.0, max);
    let bh = sizes.node.iter().map(|s| s.1).fold(0.0, max);
    let (cw, ch) = sizes
        .edge_label
        .iter()
        .flatten()
        .map(chip_size)
        .fold((0.0, 0.0), |(a, b), (w, h)| (max(a, w), max(b, h)));
    let need = |half: bool| -> f64 {
        let mut r: f64 = MIN_RADIUS;
        for i in 0..n {
            for j in (i + 1)..n {
                let (xi, yi) = unit(slot_angle(i, n, half));
                let (xj, yj) = unit(slot_angle(j, n, half));
                let (dx, dy) = (abs(xi - xj), abs(yi - yj));
                let by_x = if dx > 1e-9 {
                    (bw + GAP) / dx
                } else {
                    f64::INFINITY
                };
                let by_y = if dy > 1e-9 {
                    (bh + GAP) / dy
                } else {
                    f64::INFINITY
                };
                r = max(r, min(by_x, by_y));
            }
        }
        r
    };
    let (a, b) = (need(false), need(true));
    let half = b < a;
    let mut r = if half { b } else { a };
    // Every member is checked as the largest box, so any rotation or mirror keeps the
    // arcs and their labels clear.
    let boxed = move |cx: f64, cy: f64| {
        move |x: f64, y: f64| {
            Rect {
                x: cx,
                y: cy,
                w: bw,
                h: bh,
            }
            .contains(x, y)
        }
    };
    let mut fits = false;
    for _ in 0..MAX_GROW {
        mandatory(fuel, arc_cost(n) + 3 * (n * n) as u64)?;
        let boxes: Vec<Rect> = (0..n)
            .map(|k| {
                let (ux, uy) = unit(slot_angle(k, n, half));
                Rect {
                    x: ux * r,
                    y: uy * r,
                    w: bw,
                    h: bh,
                }
            })
            .collect();
        let mut chips: Vec<Rect> = Vec::with_capacity(n);
        let mut ok = true;
        for k in 0..n {
            let (ta, tb) = (slot_angle(k, n, half), slot_angle(k + 1, n, half));
            let (ax, ay) = unit(ta);
            let (bx, by) = unit(tb);
            let in_a = boxed(ax * r, ay * r);
            let in_b = boxed(bx * r, by * r);
            let (s, e) = arc_span(r, ta, tb, &in_a, &in_b);
            if (e - s) * core::f64::consts::PI / 180.0 * r < MIN_ARC {
                ok = false;
                break;
            }
            // Actual outlines clip a subset of the full slot-to-slot arc. Its box
            // contains every drawn segment, even when endpoint sizes differ.
            let arc = arc_rect(r, ta, tb);
            if boxes
                .iter()
                .enumerate()
                .any(|(j, b)| j != k && j != (k + 1) % n && arc.overlaps(b))
            {
                ok = false;
                break;
            }
            if cw > 0.0 {
                // Actual arc endpoints lie in ta..s and e..tb. The chip's centre
                // therefore lies on this interval, for every rotation and mirror.
                let mut chip = arc_rect(r, (ta + e) / 2.0, (s + tb) / 2.0);
                chip.w += cw + 2.0 * LABEL_CLEAR;
                chip.h += ch + 2.0 * LABEL_CLEAR;
                if boxes.iter().any(|b| chip.overlaps(b))
                    || chips.iter().any(|other| chip.overlaps(other))
                {
                    ok = false;
                    break;
                }
                chips.push(chip);
            }
        }
        if ok {
            fits = true;
            break;
        }
        r += GROW;
    }
    if !fits {
        return Err(LayoutError::TooLarge {
            what: "ring radius",
        });
    }
    // The circle (arcs and their chips) and every slot's box bound the ring.
    let (mut x0, mut y0) = (-r - cw / 2.0, -r - ch / 2.0);
    let (mut x1, mut y1) = (r + cw / 2.0, r + ch / 2.0);
    for k in 0..n {
        let (ux, uy) = unit(slot_angle(k, n, half));
        x0 = min(x0, ux * r - bw / 2.0);
        x1 = max(x1, ux * r + bw / 2.0);
        y0 = min(y0, uy * r - bh / 2.0);
        y1 = max(y1, uy * r + bh / 2.0);
    }
    // The title takes a band above the margin, as wide as it needs.
    let (tw, th) = sizes
        .title
        .as_ref()
        .map_or((0.0, 0.0), |t| (t.width, t.height));
    let left = min(x0, -tw / 2.0) - MARGIN;
    let right = max(x1, tw / 2.0) + MARGIN;
    let top = y0 - MARGIN - th;
    let bottom = y1 + MARGIN;
    Ok(Plan {
        n,
        half,
        r,
        w: right - left,
        h: bottom - top,
        ox: -(left + right) / 2.0,
        oy: -(top + bottom) / 2.0,
        bbox: (x0, y0, x1, y1),
    })
}

/// Measures a ring's members, arc labels and title as the layered engine measures its
/// own nodes, edge labels and titles (one fuel unit per byte of label text).
fn measure_ring(
    chart: &Flowchart,
    ring: &Ring,
    opts: &RenderOptions,
    fuel: &mut Fuel,
    diags: &mut Diagnostics,
) -> Result<Sizes, LayoutError> {
    let finite = |v: f64, d: f64| if v.is_nan() { d } else { v };
    let font_size = clamp(finite(opts.font_size, 14.0), 1.0, 1_000.0);
    let wrap = clamp(finite(opts.wrap_width, 200.0), 1.0, 100_000.0);
    let edge_wrap = if wrap > 200.0 {
        wrap
    } else {
        min(wrap, pipeline::EDGE_LABEL_WRAP)
    };
    let tolerance = text::width_tolerance(opts.font);
    let widen = |mut l: LabelLayout| {
        let fix = |v: f64| if v.is_finite() { max(v, 0.0) } else { 0.0 };
        l.width = fix(l.width) * tolerance;
        l.height = fix(l.height);
        l
    };
    let bytes = |t: &str| u64::try_from(t.len()).unwrap_or(u64::MAX);
    let mut cost: u64 = 0;
    let mut node = Vec::with_capacity(ring.members.len());
    let mut label = Vec::with_capacity(ring.members.len());
    let classes = ClassIndex::new(&chart.class_defs);
    for &v in &ring.members {
        let n = &chart.nodes[v];
        let l = if n.shape.draws_label() {
            cost = cost.saturating_add(bytes(&n.label));
            let style = measure::text_style_in(&classes, n, font_size);
            widen(text::layout_node_label(&n.label, &style, wrap, diags))
        } else {
            LabelLayout::default()
        };
        node.push(measure::node_size(n.shape, l.width, l.height));
        label.push(l);
    }
    let mut edge_label = Vec::with_capacity(ring.edges.len());
    for &e in &ring.edges {
        let edge = &chart.edges[e];
        edge_label.push(edge.label.as_deref().filter(|t| !t.is_empty()).map(|t| {
            cost = cost.saturating_add(bytes(t));
            let style = measure::style_to_text(&edge.style, font_size);
            widen(text::layout_label(t, &style, edge_wrap, diags))
        }));
    }
    let title = ring
        .cluster
        .and_then(|s| chart.subgraphs.get(s))
        .filter(|sg| !sg.title.is_empty())
        .map(|sg| {
            cost = cost.saturating_add(bytes(&sg.title));
            let style = TextStyle {
                font_size,
                weight: Weight::Regular,
                italic: false,
            };
            widen(text::layout_label(&sg.title, &style, wrap, diags))
        });
    fuel.burn(cost)
        .map_err(|_| LayoutError::TooLarge { what: "fuel" })?;
    Ok(Sizes {
        node,
        label,
        edge_label,
        title,
    })
}

/// The chart the layered engine lays out: every ring replaced by its placeholder.
struct Outer {
    chart: Flowchart,
    /// Model node → node of `chart` (a ring's members → its placeholder).
    node: Vec<usize>,
    /// Edge of `chart` → model edge.
    edge: Vec<usize>,
    /// Placeholder node of `chart` per ring.
    placeholder: Vec<usize>,
}

fn outer(chart: &Flowchart, rings: &[Ring], plans: &[Plan]) -> Outer {
    let n = chart.nodes.len();
    let mut ring_of: Vec<Option<usize>> = vec![None; n];
    for (i, ring) in rings.iter().enumerate() {
        for &v in &ring.members {
            ring_of[v] = Some(i);
        }
    }
    let mut map = vec![usize::MAX; n];
    let mut placeholder = vec![usize::MAX; rings.len()];
    let mut nodes: Vec<Node> = Vec::with_capacity(n);
    // Declaration order is kept: a placeholder takes the place of the ring's
    // earliest-declared member.
    for v in 0..n {
        match ring_of[v] {
            None => {
                map[v] = nodes.len();
                nodes.push(chart.nodes[v].clone());
            }
            Some(i) => {
                if placeholder[i] == usize::MAX {
                    placeholder[i] = nodes.len();
                    let first = &chart.nodes[rings[i].members[0]];
                    nodes.push(Node {
                        id: first.id.clone(),
                        label: String::new(),
                        shape: Shape::Rect,
                        classes: Vec::new(),
                        style: Default::default(),
                        link: None,
                        subgraph: rings[i].cluster,
                        span: first.span,
                        reserve: Reserve::default(),
                        fixed_size: Some((plans[i].w, plans[i].h)),
                    });
                }
                map[v] = placeholder[i];
            }
        }
    }
    let mut in_ring = vec![false; chart.edges.len()];
    for ring in rings {
        for &e in &ring.edges {
            in_ring[e] = true;
        }
    }
    let mut edges = Vec::with_capacity(chart.edges.len());
    let mut edge_map = Vec::with_capacity(chart.edges.len());
    for (i, e) in chart.edges.iter().enumerate() {
        if in_ring[i] || e.from >= n || e.to >= n {
            continue;
        }
        let mut e = e.clone();
        e.from = map[e.from];
        e.to = map[e.to];
        edges.push(e);
        edge_map.push(i);
    }
    let mut subgraphs = chart.subgraphs.clone();
    for sg in &mut subgraphs {
        let mut seen = Vec::new();
        sg.nodes = sg
            .nodes
            .iter()
            .filter(|&&v| v < n)
            .map(|&v| map[v])
            .filter(|&v| {
                let fresh = !seen.contains(&v);
                if fresh {
                    seen.push(v);
                }
                fresh
            })
            .collect();
    }
    // A ring's title is drawn inside its region, so the engine reserves no band for it.
    for ring in rings {
        if let Some(sg) = ring.cluster.and_then(|s| subgraphs.get_mut(s)) {
            sg.title = String::new();
        }
    }
    Outer {
        chart: Flowchart {
            meta: chart.meta.clone(),
            direction: chart.direction,
            nodes,
            edges,
            subgraphs,
            class_defs: chart.class_defs.clone(),
            default_link_style: chart.default_link_style.clone(),
        },
        node: map,
        edge: edge_map,
        placeholder,
    }
}

/// Where the ring's slots are once placed: member `i` sits in slot `(rot + i) % n`
/// clockwise, or `(rot + n − i) % n` mirrored.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Turn {
    rot: usize,
    mirrored: bool,
}

impl Turn {
    fn slot(&self, i: usize, n: usize) -> usize {
        if self.mirrored {
            (self.rot + n - i % n) % n
        } else {
            (self.rot + i) % n
        }
    }
}

/// The rotation and mirror that bring each member nearest the nodes its other edges
/// reach (least sum of squared distances). Ties keep the clockwise order and the first
/// member in slot 0.
fn choose_turn(p: &Plan, centre: Point, pulls: &[(usize, Point)]) -> Turn {
    let n = p.n;
    let mut best = Turn {
        rot: 0,
        mirrored: false,
    };
    let mut best_cost = f64::INFINITY;
    for mirrored in [false, true] {
        for rot in 0..n {
            let t = Turn { rot, mirrored };
            let mut cost = 0.0;
            for &(m, at) in pulls {
                let (ux, uy) = unit(slot_angle(t.slot(m, n), n, p.half));
                let (dx, dy) = (centre.x + ux * p.r - at.x, centre.y + uy * p.r - at.y);
                cost += dx * dx + dy * dy;
            }
            if cost < best_cost {
                best_cost = cost;
                best = t;
            }
        }
    }
    best
}

/// Lays out `chart`, drawing its rings as rings; a chart without one goes straight to
/// the layered engine.
pub fn run(
    chart: &Flowchart,
    opts: &RenderOptions,
    fuel: &mut Fuel,
    diags: &mut Diagnostics,
) -> Result<Geometry, LayoutError> {
    pipeline::check_limits(chart, opts)?;
    let rings = find(chart);
    if rings.is_empty() {
        return pipeline::run(chart, opts, fuel, diags);
    }
    let mut sizes = Vec::with_capacity(rings.len());
    for ring in &rings {
        sizes.push(measure_ring(chart, ring, opts, fuel, diags)?);
    }
    let mut plans = Vec::with_capacity(rings.len());
    for s in &sizes {
        plans.push(plan(s, fuel)?);
        // The arcs are clipped once more, to the members' own outlines, when drawn.
        fuel.burn(arc_cost(s.node.len()))
            .map_err(|_| LayoutError::TooLarge { what: "fuel" })?;
    }
    let out = outer(chart, &rings, &plans);
    let g = pipeline::run(&out.chart, opts, fuel, diags)?;
    Ok(expand(chart, &rings, &sizes, &plans, &out, g, fuel))
}

/// The ring and member of every model node that is a ring member.
fn ring_index(n: usize, rings: &[Ring]) -> Vec<Option<(usize, usize)>> {
    let mut ring_of = vec![None; n];
    for (i, ring) in rings.iter().enumerate() {
        for (k, &v) in ring.members.iter().enumerate() {
            ring_of[v] = Some((i, k));
        }
    }
    ring_of
}

/// The outer layout with every placeholder replaced by its ring.
fn expand(
    chart: &Flowchart,
    rings: &[Ring],
    sizes: &[Sizes],
    plans: &[Plan],
    out: &Outer,
    g: Geometry,
    fuel: &mut Fuel,
) -> Geometry {
    let n = chart.nodes.len();
    let ring_of = ring_index(n, rings);

    // Each ring's centre, then its turn: two rounds, the first pulling a member toward
    // the centre of a ring its partner is in, the second toward the partner itself.
    let centres: Vec<Point> = plans
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let nd = g.nodes.get(out.placeholder[i]);
            let (x, y) = nd.map_or((0.0, 0.0), |nd| (nd.x, nd.y));
            Point::new(x + p.ox, y + p.oy)
        })
        .collect();
    let slot_point = |i: usize, k: usize, t: &Turn| {
        let p = &plans[i];
        let (ux, uy) = unit(slot_angle(t.slot(k, p.n), p.n, p.half));
        Point::new(centres[i].x + ux * p.r, centres[i].y + uy * p.r)
    };
    let mut turns: Vec<Option<Turn>> = vec![None; rings.len()];
    for _ in 0..2 {
        let mut pulls: Vec<Vec<(usize, Point)>> = (0..rings.len()).map(|_| Vec::new()).collect();
        for &e in &out.edge {
            let edge = &chart.edges[e];
            let at = |v: usize| match ring_of[v] {
                None => {
                    let nd = &g.nodes[out.node[v]];
                    Point::new(nd.x, nd.y)
                }
                Some((j, k)) => match &turns[j] {
                    Some(t) => slot_point(j, k, t),
                    None => centres[j],
                },
            };
            if let Some((i, k)) = ring_of[edge.from] {
                pulls[i].push((k, at(edge.to)));
            }
            if let Some((i, k)) = ring_of[edge.to] {
                pulls[i].push((k, at(edge.from)));
            }
        }
        turns = plans
            .iter()
            .enumerate()
            .map(|(i, p)| Some(choose_turn(p, centres[i], &pulls[i])))
            .collect();
    }
    let turns: Vec<Turn> = turns
        .into_iter()
        .map(|t| {
            t.unwrap_or(Turn {
                rot: 0,
                mirrored: false,
            })
        })
        .collect();

    let mut nodes = Vec::with_capacity(n);
    for (v, slot) in ring_of.iter().enumerate() {
        match *slot {
            None => nodes.push(g.nodes[out.node[v]].clone()),
            Some((i, k)) => {
                let at = slot_point(i, k, &turns[i]);
                let (w, h) = sizes[i].node[k];
                let rank = g.nodes.get(out.placeholder[i]).map_or(0, |nd| nd.rank);
                nodes.push(NodeGeom {
                    x: at.x,
                    y: at.y,
                    w,
                    h,
                    label: sizes[i].label[k].clone(),
                    rank,
                });
            }
        }
    }

    // A ring's title sits in the band at the top of its cluster, centred.
    let mut clusters = g.clusters;
    for (i, ring) in rings.iter().enumerate() {
        let (Some(c), Some(t)) = (
            ring.cluster.and_then(|s| clusters.get_mut(s)),
            &sizes[i].title,
        ) else {
            continue;
        };
        c.label = t.clone();
        c.label_x = c.x + c.w / 2.0;
        c.label_y = c.y + pipeline::TITLE_TOP + t.height / 2.0;
    }

    let mut edges: Vec<EdgeGeom> = (0..chart.edges.len())
        .map(|_| EdgeGeom {
            points: Vec::new(),
            label: None,
            back: false,
            wrap: false,
        })
        .collect();
    for (i, ring) in rings.iter().enumerate() {
        let p = &plans[i];
        let c = centres[i];
        for (k, &e) in ring.edges.iter().enumerate() {
            let (a, b) = (ring.members[k], ring.members[(k + 1) % p.n]);
            let ta = slot_angle(turns[i].slot(k, p.n), p.n, p.half);
            // The neighbouring slot, one step clockwise or back: the short way round.
            let step = 360.0 / p.n as f64;
            let tb = if turns[i].mirrored {
                ta - step
            } else {
                ta + step
            };
            let (na, nb) = (&nodes[a], &nodes[b]);
            let (sha, shb) = (chart.nodes[a].shape, chart.nodes[b].shape);
            let in_a =
                |x: f64, y: f64| measure::inside(sha, na.w, na.h, x + c.x - na.x, y + c.y - na.y);
            let in_b =
                |x: f64, y: f64| measure::inside(shb, nb.w, nb.h, x + c.x - nb.x, y + c.y - nb.y);
            let (s, t) = arc_span(p.r, ta, tb, &in_a, &in_b);
            let segs = clamp(abs(t - s) / ARC_STEP, 1.0, 90.0) as usize;
            let mut pts = Vec::with_capacity(segs + 1);
            for j in 0..=segs {
                let (ux, uy) = unit(s + (t - s) * j as f64 / segs as f64);
                pts.push(Point::new(c.x + ux * p.r, c.y + uy * p.r));
            }
            let label = sizes[i].edge_label[k].clone().map(|l| {
                let (ux, uy) = unit((s + t) / 2.0);
                EdgeLabelGeom {
                    x: c.x + ux * p.r,
                    y: c.y + uy * p.r,
                    label: l,
                }
            });
            if let Some(slot) = edges.get_mut(e) {
                *slot = EdgeGeom {
                    points: pts,
                    label,
                    back: false,
                    wrap: false,
                };
            }
        }
    }
    for (k, &e) in out.edge.iter().enumerate() {
        if let (Some(slot), Some(eg)) = (edges.get_mut(e), g.edges.get(k)) {
            *slot = eg.clone();
        }
    }

    // An edge that meets a ring runs straight between its two nodes when nothing is in
    // the way; otherwise it keeps the engine's route and continues to the member.
    let mut obstacles = Obstacles::new(chart, &nodes, &clusters, &edges, rings);
    let channel = |i: usize| {
        let (x0, y0, x1, y1) = plans[i].bbox;
        let h = MARGIN / 2.0;
        let c = centres[i];
        Rect {
            x: c.x + (x0 + x1) / 2.0,
            y: c.y + (y0 + y1) / 2.0,
            w: x1 - x0 + 2.0 * h,
            h: y1 - y0 + 2.0 * h,
        }
    };
    for &e in &out.edge {
        let edge = &chart.edges[e];
        let (from, to) = (edge.from, edge.to);
        if ring_of[from].is_none() && ring_of[to].is_none() {
            continue;
        }
        // Optional work: each check of a segment against the obstacles draws one unit
        // per obstacle. Without the fuel the engine's route turns at the region's
        // boundary straight toward the member.
        if fuel.burn_optional(3 * obstacles.cost()).is_err() {
            let points = &mut edges[e].points;
            if ring_of[from].is_some() {
                points.reverse();
                toward(points, &nodes[from], chart.nodes[from].shape);
                points.reverse();
            }
            if ring_of[to].is_some() {
                toward(points, &nodes[to], chart.nodes[to].shape);
            }
            continue;
        }
        let lab = edges[e].label.as_ref().map(|l| l.label.clone());
        let straight = straight_route(chart, &nodes, &obstacles, e, lab);
        let mut points = core::mem::take(&mut edges[e].points);
        match straight {
            Some((pts, label)) => {
                points = pts;
                edges[e].label = label;
            }
            None => {
                if let Some((i, _)) = ring_of[from] {
                    points.reverse();
                    arrive(
                        &mut points,
                        from,
                        to,
                        e,
                        chart,
                        &nodes,
                        channel(i),
                        centres[i],
                        &obstacles,
                    );
                    points.reverse();
                }
                if let Some((i, _)) = ring_of[to] {
                    arrive(
                        &mut points,
                        to,
                        from,
                        e,
                        chart,
                        &nodes,
                        channel(i),
                        centres[i],
                        &obstacles,
                    );
                }
            }
        }
        edges[e].points = points;
        obstacles.set_label(e, edges[e].label.as_ref());
    }

    // A ring's title moves along its band, off every route and chip, as a title the
    // engine places does (specs/layout.md#7-clusters-subgraphs).
    for (i, ring) in rings.iter().enumerate() {
        let (Some(s), Some(t)) = (ring.cluster, &sizes[i].title) else {
            continue;
        };
        let Some(c) = clusters.get(s) else {
            continue;
        };
        let (lo, hi) = (
            c.x + pipeline::CLUSTER_PAD + t.width / 2.0,
            c.x + c.w - pipeline::CLUSTER_PAD - t.width / 2.0,
        );
        let segments: u64 = edges.iter().map(|g| g.points.len() as u64 + 1).sum();
        let clear = |x: f64| {
            fuel.burn_optional(segments)?;
            let r = Rect {
                x,
                y: c.label_y,
                w: t.width + 2.0 * LABEL_CLEAR,
                h: t.height,
            };
            Ok(edges.iter().all(|g| {
                g.points
                    .windows(2)
                    .all(|w| !segment_hits_rect(w[0], w[1], &r))
                    && g.label.as_ref().is_none_or(|l| !chip_rect(l).overlaps(&r))
            }))
        };
        let best = title_x(c.label_x, lo, hi, clear);
        if let Some(c) = clusters.get_mut(s) {
            c.label_x = best;
        }
    }

    // A placeholder in the layout hint stands for its ring's first member, whose id it
    // carries, so the next render finds it in the same place.
    let mut back = vec![usize::MAX; out.chart.nodes.len()];
    for (v, &o) in out.node.iter().enumerate() {
        if back[o] == usize::MAX {
            back[o] = v;
        }
    }
    for (i, ring) in rings.iter().enumerate() {
        if let Some(slot) = back.get_mut(out.placeholder[i]) {
            *slot = ring.members[0];
        }
    }
    let layers = g
        .layers
        .iter()
        .map(|l| {
            l.iter()
                .filter_map(|&o| back.get(o).copied().filter(|&v| v < n))
                .collect()
        })
        .collect();
    Geometry {
        width: g.width,
        height: g.height,
        direction: g.direction,
        nodes,
        edges,
        clusters,
        layers,
        fuel_used: fuel.used(),
    }
}

/// Clearance a straight edge keeps from boxes it passes, in px.
const STRAIGHT_CLEAR: f64 = 6.0;

/// What a straight edge must not cross: node boxes, cluster titles, the arcs of every
/// ring, the boxes of clusters holding neither of its ends, and placed label chips.
struct Obstacles<'a> {
    chart: &'a Flowchart,
    nodes: Vec<Rect>,
    titles: Vec<Rect>,
    clusters: Vec<Rect>,
    arcs: Vec<(usize, Vec<Point>)>,
    labels: Vec<Option<Rect>>,
}

fn chip_rect(l: &EdgeLabelGeom) -> Rect {
    let (w, h) = chip_size(&l.label);
    Rect {
        x: l.x,
        y: l.y,
        w,
        h,
    }
}

impl<'a> Obstacles<'a> {
    fn new(
        chart: &'a Flowchart,
        nodes: &[NodeGeom],
        clusters: &[crate::geometry::ClusterGeom],
        edges: &[EdgeGeom],
        rings: &[Ring],
    ) -> Self {
        let mut ring_cluster = vec![false; clusters.len()];
        for ring in rings {
            if let Some(slot) = ring.cluster.and_then(|s| ring_cluster.get_mut(s)) {
                *slot = true;
            }
        }
        let mut arcs = Vec::new();
        for ring in rings {
            for &e in &ring.edges {
                if let Some(eg) = edges.get(e) {
                    arcs.push((e, eg.points.clone()));
                }
            }
        }
        Obstacles {
            chart,
            nodes: nodes
                .iter()
                .map(|n| Rect {
                    x: n.x,
                    y: n.y,
                    w: n.w + 2.0 * STRAIGHT_CLEAR,
                    h: n.h + 2.0 * STRAIGHT_CLEAR,
                })
                .collect(),
            // A ring's title moves off the routes afterwards, so it is no obstacle.
            titles: clusters
                .iter()
                .enumerate()
                .filter(|&(s, _)| !ring_cluster[s])
                .map(|(_, c)| Rect {
                    x: c.label_x,
                    y: c.label_y,
                    w: c.label.width + 2.0 * STRAIGHT_CLEAR,
                    h: c.label.height + 2.0 * STRAIGHT_CLEAR,
                })
                .collect(),
            clusters: clusters
                .iter()
                .map(|c| Rect {
                    x: c.x + c.w / 2.0,
                    y: c.y + c.h / 2.0,
                    w: c.w,
                    h: c.h,
                })
                .collect(),
            arcs,
            labels: edges
                .iter()
                .map(|g| g.label.as_ref().map(chip_rect))
                .collect(),
        }
    }

    /// Units one segment check draws: one per obstacle it is tested against.
    fn cost(&self) -> u64 {
        let arcs: usize = self.arcs.iter().map(|(_, p)| p.len()).sum();
        (self.nodes.len() + self.titles.len() + self.clusters.len() + arcs + self.labels.len())
            as u64
    }

    fn set_label(&mut self, e: usize, l: Option<&EdgeLabelGeom>) {
        if let Some(slot) = self.labels.get_mut(e) {
            *slot = l.map(chip_rect);
        }
    }

    /// Whether `v` lies in cluster `c` or one of its descendants.
    fn holds(&self, c: usize, v: usize) -> bool {
        let mut s = self.chart.nodes.get(v).and_then(|n| n.subgraph);
        let mut depth = 0;
        while let Some(x) = s {
            if x == c {
                return true;
            }
            depth += 1;
            if depth > self.chart.subgraphs.len() {
                return false;
            }
            s = self.chart.subgraphs.get(x).and_then(|sg| sg.parent);
        }
        false
    }

    /// Whether the segment `a`–`b` of edge `e` (from `u` to `v`) is clear.
    fn segment_clear(&self, e: usize, u: usize, v: usize, a: Point, b: Point) -> bool {
        for (i, r) in self.nodes.iter().enumerate() {
            if i != u && i != v && segment_hits_rect(a, b, r) {
                return false;
            }
        }
        for r in &self.titles {
            if r.w > 2.0 * STRAIGHT_CLEAR && segment_hits_rect(a, b, r) {
                return false;
            }
        }
        for (c, r) in self.clusters.iter().enumerate() {
            if !self.holds(c, u) && !self.holds(c, v) && segment_hits_rect(a, b, r) {
                return false;
            }
        }
        for (arc_edge, pts) in &self.arcs {
            if *arc_edge == e {
                continue;
            }
            for w in pts.windows(2) {
                if segments_cross(a, b, w[0], w[1]) {
                    return false;
                }
            }
        }
        for (i, l) in self.labels.iter().enumerate() {
            if i != e {
                if let Some(r) = l {
                    if segment_hits_rect(a, b, r) {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// Whether a label chip at `r` for edge `e` overlaps a node, title or other chip.
    fn chip_clear(&self, e: usize, r: &Rect) -> bool {
        let pad = Rect {
            x: r.x,
            y: r.y,
            w: r.w + 2.0 * LABEL_CLEAR,
            h: r.h + 2.0 * LABEL_CLEAR,
        };
        // A chip lies wholly inside or wholly outside every cluster box, never on a border.
        let within = |c: &Rect| {
            abs(pad.x - c.x) * 2.0 + pad.w <= c.w && abs(pad.y - c.y) * 2.0 + pad.h <= c.h
        };
        self.nodes.iter().all(|n| !pad.overlaps(n))
            && self.clusters.iter().all(|c| !pad.overlaps(c) || within(c))
            && self
                .titles
                .iter()
                .all(|t| t.w <= 2.0 * STRAIGHT_CLEAR || !pad.overlaps(t))
            && self
                .labels
                .iter()
                .enumerate()
                .all(|(i, l)| i == e || l.as_ref().is_none_or(|l| !pad.overlaps(l)))
            && self
                .arcs
                .iter()
                .all(|(_, pts)| pts.windows(2).all(|w| !segment_hits_rect(w[0], w[1], &pad)))
    }
}

/// The straight route of edge `e` between its nodes' outlines, with its label chip on
/// it, when the route and the chip are clear.
fn straight_route(
    chart: &Flowchart,
    nodes: &[NodeGeom],
    obs: &Obstacles,
    e: usize,
    label: Option<LabelLayout>,
) -> Option<(Vec<Point>, Option<EdgeLabelGeom>)> {
    let edge = chart.edges.get(e)?;
    let (u, v) = (edge.from, edge.to);
    let (nu, nv) = (nodes.get(u)?, nodes.get(v)?);
    let (dx, dy) = (nv.x - nu.x, nv.y - nu.y);
    if hypot(dx, dy) <= 0.0 {
        return None;
    }
    let (ax, ay) = measure::boundary_toward(chart.nodes[u].shape, nu.w, nu.h, dx, dy);
    let (bx, by) = measure::boundary_toward(chart.nodes[v].shape, nv.w, nv.h, -dx, -dy);
    let a = Point::new(nu.x + ax, nu.y + ay);
    let b = Point::new(nv.x + bx, nv.y + by);
    // Room for both arrowheads and a visible stroke.
    if hypot(b.x - a.x, b.y - a.y) < MIN_ARC {
        return None;
    }
    if !obs.segment_clear(e, u, v, a, b) {
        return None;
    }
    let Some(l) = label else {
        return Some((vec![a, b], None));
    };
    for t in [0.5, 0.4, 0.6, 0.3, 0.7, 0.2, 0.8] {
        let at = Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
        let g = EdgeLabelGeom {
            x: at.x,
            y: at.y,
            label: l.clone(),
        };
        if obs.chip_clear(e, &chip_rect(&g)) {
            return Some((vec![a, b], Some(g)));
        }
    }
    None
}

/// Whether segment `a`–`b` meets the box `r` (Liang–Barsky clipping).
fn segment_hits_rect(a: Point, b: Point, r: &Rect) -> bool {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let (x0, x1) = (r.x - r.w / 2.0, r.x + r.w / 2.0);
    let (y0, y1) = (r.y - r.h / 2.0, r.y + r.h / 2.0);
    let mut t0: f64 = 0.0;
    let mut t1: f64 = 1.0;
    for (p, q) in [
        (-dx, a.x - x0),
        (dx, x1 - a.x),
        (-dy, a.y - y0),
        (dy, y1 - a.y),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = max(t0, t);
            } else {
                t1 = min(t1, t);
            }
            if t0 > t1 {
                return false;
            }
        }
    }
    true
}

/// Whether segments `a`–`b` and `c`–`d` cross at a point inside both.
fn segments_cross(a: Point, b: Point, c: Point, d: Point) -> bool {
    let orient =
        |p: Point, q: Point, r: Point| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    let (d1, d2) = (orient(a, b, c), orient(a, b, d));
    let (d3, d4) = (orient(c, d, a), orient(c, d, b));
    ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
}

/// Ends a route at `node`'s outline, on the line from its last point to the centre.
fn toward(points: &mut Vec<Point>, node: &NodeGeom, shape: Shape) {
    let Some(&at) = points.last() else {
        return;
    };
    let (bx, by) = measure::boundary_toward(shape, node.w, node.h, at.x - node.x, at.y - node.y);
    points.push(Point::new(node.x + bx, node.y + by));
}

/// Step of a ring title's move along its band, in px.
const TITLE_STEP: f64 = 4.0;

/// Nearest sampled position clear of routes and chips. The band has at most the
/// layered engine's number of candidates per side; fuel exhaustion keeps the centre.
fn title_x(
    centre: f64,
    lo: f64,
    hi: f64,
    mut clear: impl FnMut(f64) -> Result<bool, OutOfFuel>,
) -> f64 {
    match clear(centre) {
        Ok(false) => {}
        Ok(true) | Err(_) => return centre,
    }
    let span = max(hi - lo, 0.0) / 2.0;
    let step = max(TITLE_STEP, span / pipeline::MAX_LABEL_SAMPLES as f64);
    for k in 1..=pipeline::MAX_LABEL_SAMPLES {
        let off = step * k as f64;
        if off > span {
            break;
        }
        for x in [centre - off, centre + off] {
            if x < lo || x > hi {
                continue;
            }
            match clear(x) {
                Ok(true) => return x,
                Ok(false) => {}
                Err(_) => return centre,
            }
        }
    }
    centre
}

/// Where a route ending at `at` after `prev` meets `node` when carried straight on.
fn continuation(at: Point, prev: Point, node: &NodeGeom, shape: Shape) -> Option<Point> {
    let inside = |x: f64, y: f64| measure::inside(shape, node.w, node.h, x - node.x, y - node.y);
    let (dx, dy) = (at.x - prev.x, at.y - prev.y);
    let len = hypot(dx, dy);
    if len.is_nan() || len <= 0.0 || !len.is_finite() {
        return None;
    }
    let (ux, uy) = (dx / len, dy / len);
    let far = hypot(node.x - at.x, node.y - at.y) + hypot(node.w, node.h);
    let steps = clamp(far / 2.0, 1.0, 4096.0) as usize;
    let mut hi = None;
    for i in 1..=steps {
        let t = far * i as f64 / steps as f64;
        if inside(at.x + ux * t, at.y + uy * t) {
            hi = Some(t);
            break;
        }
    }
    let mut hi = hi?;
    let mut lo = hi - far / steps as f64;
    for _ in 0..40 {
        let mid = (lo + hi) / 2.0;
        if inside(at.x + ux * mid, at.y + uy * mid) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    Some(Point::new(at.x + ux * hi, at.y + uy * hi))
}

/// Extends a route that ends on a ring's region to member `m` of edge `e` (whose other
/// end is `other`). The route carries straight on when that meets the member and
/// crosses nothing; otherwise it goes round the ring through the channel the margin
/// leaves, to the point straight out from the member, and turns in.
#[allow(clippy::too_many_arguments)]
fn arrive(
    points: &mut Vec<Point>,
    m: usize,
    other: usize,
    e: usize,
    chart: &Flowchart,
    nodes: &[NodeGeom],
    channel: Rect,
    centre: Point,
    obs: &Obstacles,
) {
    let (Some(node), Some(&at)) = (nodes.get(m), points.last()) else {
        return;
    };
    let shape = chart.nodes[m].shape;
    if let Some(&prev) = points.len().checked_sub(2).and_then(|i| points.get(i)) {
        if let Some(b) = continuation(at, prev, node, shape) {
            if obs.segment_clear(e, other, m, at, b) {
                points.push(b);
                return;
            }
        }
    }
    let (x0, x1) = (channel.x - channel.w / 2.0, channel.x + channel.w / 2.0);
    let (y0, y1) = (channel.y - channel.h / 2.0, channel.y + channel.h / 2.0);
    let q = Point::new(clamp(at.x, x0, x1), clamp(at.y, y0, y1));
    // Straight out from the ring's centre through the member, to the channel.
    let (dx, dy) = (node.x - centre.x, node.y - centre.y);
    let reach_axis = |d: f64, c: f64, lo: f64, hi: f64| {
        if d > 0.0 {
            (hi - c) / d
        } else if d < 0.0 {
            (lo - c) / d
        } else {
            f64::INFINITY
        }
    };
    let t = min(
        reach_axis(dx, centre.x, x0, x1),
        reach_axis(dy, centre.y, y0, y1),
    );
    let p = if t.is_finite() {
        Point::new(centre.x + dx * t, centre.y + dy * t)
    } else {
        q
    };
    if q != at {
        points.push(q);
    }
    points.extend(round_channel(q, p, x0, y0, x1, y1));
    points.push(p);
    let (bx, by) = measure::boundary_toward(shape, node.w, node.h, p.x - node.x, p.y - node.y);
    points.push(Point::new(node.x + bx, node.y + by));
}

/// Corners passed walking the box `x0..x1 × y0..y1` from `q` to `p` (both on its
/// outline) the shorter way round.
fn round_channel(q: Point, p: Point, x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Point> {
    let (w, h) = (x1 - x0, y1 - y0);
    let len = 2.0 * (w + h);
    let pos = |a: Point| {
        let (dt, dr, db, dl) = (abs(a.y - y0), abs(a.x - x1), abs(a.y - y1), abs(a.x - x0));
        let m = min(min(dt, dr), min(db, dl));
        if m == dt {
            a.x - x0
        } else if m == dr {
            w + a.y - y0
        } else if m == db {
            w + h + x1 - a.x
        } else {
            2.0 * w + h + y1 - a.y
        }
    };
    let wrap = |d: f64| if d < 0.0 { d + len } else { d };
    let (sq, sp) = (pos(q), pos(p));
    let fwd = wrap(sp - sq);
    let corners = [
        (0.0, Point::new(x0, y0)),
        (w, Point::new(x1, y0)),
        (w + h, Point::new(x1, y1)),
        (2.0 * w + h, Point::new(x0, y1)),
    ];
    let mut passed: Vec<(f64, Point)> = if fwd <= len - fwd {
        corners
            .iter()
            .map(|&(s, c)| (wrap(s - sq), c))
            .filter(|&(d, _)| d > 0.0 && d < fwd)
            .collect()
    } else {
        corners
            .iter()
            .map(|&(s, c)| (wrap(sq - s), c))
            .filter(|&(d, _)| d > 0.0 && d < len - fwd)
            .collect()
    };
    passed.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(core::cmp::Ordering::Equal));
    passed.into_iter().map(|(_, c)| c).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_search_stops_at_the_first_failed_optional_burn() {
        let mut fuel = Fuel::new(7);
        fuel.set_reserve(3);
        let mut attempts = 0;
        let x = title_x(0.0, -1e12, 1e12, |_| {
            attempts += 1;
            fuel.burn_optional(2)?;
            Ok(false)
        });
        assert_eq!(x, 0.0);
        assert_eq!(attempts, 3);
        assert_eq!(fuel.used(), 4);
    }

    #[test]
    fn title_search_bounds_candidates_even_with_a_wide_band_and_full_fuel() {
        let mut fuel = Fuel::new(10_000);
        let mut tried = Vec::new();
        let x = title_x(0.0, -1e12, 1e12, |x| {
            tried.push(x);
            fuel.burn_optional(1)?;
            Ok(false)
        });
        assert_eq!(x, 0.0);
        assert_eq!(tried.len(), 801);
        assert_eq!(fuel.used(), tried.len() as u64);
        assert!(tried.contains(&-1e12) && tried.contains(&1e12));
    }

    #[test]
    fn title_search_keeps_the_nearest_clear_position() {
        let mut fuel = Fuel::new(10);
        let x = title_x(0.0, -100.0, 100.0, |x| {
            fuel.burn_optional(1)?;
            Ok(x <= -4.0)
        });
        assert_eq!(x, -4.0);
        assert_eq!(fuel.used(), 2);
    }
}
