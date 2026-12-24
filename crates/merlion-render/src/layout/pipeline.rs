//! The layout pipeline for flowcharts: measure, phases 1–7 and container fit
//! (specs/layout.md). Each phase lives in its own module; this module sizes the
//! layered graph for a direction, runs coordinate assignment and routing, places edge
//! labels and cluster boxes, and chooses between container-fit candidates.
//!
//! Frames: phases 2–6 work in the *layout frame* (`x` along a layer, `y` across
//! layers, `TB` orientation). [`route::to_final`] maps it to the screen for the chosen
//! direction, and the result is translated so everything starts at [`MARGIN`].

use alloc::format;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::Cell;

use super::coords::{self, Pad, Rect};
use super::fit;
use super::hint;
use super::lgraph::{self, BuildError, BuildIn, Chain, Clusters, EdgeIn, Extent, Kind, LGraph};
use super::measure;
use super::order::{self, Stable};
use super::pack;
use super::route::{self, NodeShape, RouteIn, WrapFrame};
use super::{acyclic, layering, LayoutError};
use crate::diag::{Diagnostics, Severity, Span};
use crate::fuel::{Fuel, OutOfFuel};
use crate::geometry::{chip_size, ClusterGeom, EdgeGeom, EdgeLabelGeom, Geometry, NodeGeom, Point};
use crate::math::{abs, clamp, hypot, max, min};
use crate::model::ClassIndex;
use crate::model::{Arrow, Flowchart, Reserve};
use crate::options::{Direction, DirectionOption, EdgeStyle, RenderOptions};
use crate::text::{self, LabelLayout, TextStyle, Weight};

/// Blank border around the drawing on every side.
pub const MARGIN: f64 = 8.0;
/// Padding between a cluster box and its members (specs/layout.md#7-clusters-subgraphs).
pub const CLUSTER_PAD: f64 = 12.0;
/// Space above a cluster title inside the box; the title band is
/// `CLUSTER_PAD + title height` and leaves the same space below the title.
pub const TITLE_TOP: f64 = CLUSTER_PAD / 2.0;
/// Clearance kept around an edge-label chip when it is placed and when space is
/// reserved for it.
pub const LABEL_CLEAR: f64 = 8.0;
/// Length of an edge-end marker along its path: markers are 10 × 10 with the tip on
/// the path's end (svg/mod.rs). Label chips keep off it.
pub const MARKER_LEN: f64 = 10.0;
/// Gap between a self-loop and its label.
pub const LOOP_LABEL_GAP: f64 = 4.0;
/// Container fit reduces the wrap width in these steps, down to [`MIN_WRAP_WIDTH`].
pub const WRAP_STEP_PX: f64 = 20.0;
pub const MIN_WRAP_WIDTH: f64 = 120.0;
/// Widest wrap for an edge label at the default wrap width: a chip wider than this
/// spans neighbouring connectors and reads as a caption rather than a label on one
/// edge.
pub const EDGE_LABEL_WRAP: f64 = 150.0;
/// The default `wrap_width` (options.rs).
const DEFAULT_WRAP: f64 = 200.0;

/// Edge-label wrap for label wrap `wrap` under the configured `wrap_width`: capped at
/// [`EDGE_LABEL_WRAP`] unless the diagram asks for a wider wrap than the default.
fn edge_wrap(o: &Opts, wrap: f64) -> f64 {
    if o.wrap_width > DEFAULT_WRAP {
        wrap
    } else {
        min(wrap, EDGE_LABEL_WRAP)
    }
}
/// Rounds of layer splitting (`TB`/`BT`) and of wrapping (`LR`/`RL`) per candidate.
const MAX_FIT_ROUNDS: usize = 8;
/// Label placement tries at most this many positions along an edge.
pub(super) const MAX_LABEL_SAMPLES: usize = 400;

fn too_large_fuel(_: OutOfFuel) -> LayoutError {
    LayoutError::TooLarge { what: "fuel" }
}

fn too_large_build(e: BuildError) -> LayoutError {
    match e {
        BuildError::TooManyNodes => LayoutError::TooLarge {
            what: "layered nodes",
        },
        BuildError::TooManyLayers => LayoutError::TooLarge { what: "layers" },
    }
}

fn cmp_f(a: f64, b: f64) -> core::cmp::Ordering {
    a.partial_cmp(&b).unwrap_or(core::cmp::Ordering::Equal)
}

/// Render options with every number made finite and bounded, so hostile values cannot
/// produce NaN coordinates or unbounded work.
#[derive(Clone, Debug)]
struct Opts {
    target_width: f64,
    max_aspect: f64,
    auto: bool,
    style: EdgeStyle,
    node_spacing: f64,
    rank_spacing: f64,
    stability: usize,
    font_size: f64,
    wrap_width: f64,
    /// Label-box width factor of the font mode (`text::width_tolerance`).
    tolerance: f64,
}

fn finite_or(v: f64, default: f64) -> f64 {
    if v.is_nan() {
        default
    } else {
        v
    }
}

impl Opts {
    fn new(o: &RenderOptions) -> Self {
        Opts {
            // +∞ stays: "never wrap". NaN falls back to the default.
            target_width: max(finite_or(o.target_width, 720.0), 0.0),
            max_aspect: clamp(finite_or(o.max_aspect, 1.6), 0.0, 1e9),
            auto: o.direction == DirectionOption::Auto,
            style: o.edge_style,
            node_spacing: clamp(finite_or(o.node_spacing, 24.0), 0.0, 1_000.0),
            rank_spacing: clamp(finite_or(o.rank_spacing, 48.0), 0.0, 1_000.0),
            stability: usize::try_from(o.stability).unwrap_or(usize::MAX),
            font_size: clamp(finite_or(o.font_size, 14.0), 1.0, 1_000.0),
            wrap_width: clamp(finite_or(o.wrap_width, 200.0), 1.0, 100_000.0),
            tolerance: text::width_tolerance(o.font),
        }
    }
}

/// Measured labels and node sizes (screen frame).
#[derive(Clone, Debug, PartialEq)]
struct Meas {
    node_label: Vec<LabelLayout>,
    /// Outer `(w, h)` of every node.
    size: Vec<(f64, f64)>,
    edge_label: Vec<Option<LabelLayout>>,
    title: Vec<LabelLayout>,
}

impl Meas {
    fn widest_label(&self) -> f64 {
        self.node_label
            .iter()
            .chain(self.edge_label.iter().flatten())
            .map(|l| l.width)
            .fold(0.0, max)
    }
}

fn clean_label(mut l: LabelLayout) -> LabelLayout {
    let fix = |v: f64| if v.is_finite() { max(v, 0.0) } else { 0.0 };
    l.width = fix(l.width);
    l.height = fix(l.height);
    l
}

/// Fuel for measuring labels: one unit per byte of label text
/// (specs/security.md#resource-bounds).
fn measure_cost<'a>(labels: impl Iterator<Item = &'a str>) -> u64 {
    labels.fold(0u64, |a, t| {
        a.saturating_add(u64::try_from(t.len()).unwrap_or(u64::MAX))
    })
}

/// The text of every label `measure_all` lays out.
fn label_texts(chart: &Flowchart) -> impl Iterator<Item = &str> {
    let nodes = chart
        .nodes
        .iter()
        .filter(|n| n.shape.draws_label())
        .map(|n| n.label.as_str());
    let edges = chart.edges.iter().filter_map(|e| e.label.as_deref());
    let titles = chart.subgraphs.iter().map(|s| s.title.as_str());
    nodes.chain(edges).chain(titles)
}

/// A measured label, widened by the font mode's tolerance; lines keep their measured
/// widths and stay centred, so the extra room splits evenly on both sides.
fn measured(o: &Opts, l: LabelLayout) -> LabelLayout {
    let mut l = clean_label(l);
    l.width *= o.tolerance;
    l
}

/// Whether a label measured as `l` can change when wrapped at `wrap`: greedy wrapping at
/// a width no line exceeds reproduces the same lines.
fn may_rewrap(o: &Opts, l: &LabelLayout, wrap: f64) -> bool {
    o.tolerance < 1.0 || l.width > wrap
}

/// `prev` re-measured at the narrower `wrap`: only labels wider than `wrap` are laid out
/// again, each drawing one optional fuel unit per byte first.
fn remeasure(
    chart: &Flowchart,
    o: &Opts,
    prev: &Meas,
    wrap: f64,
    diags: &mut Diagnostics,
    fuel: &mut Fuel,
) -> Result<Meas, OutOfFuel> {
    let mut m = prev.clone();
    let classes = ClassIndex::new(&chart.class_defs);
    for (v, node) in chart.nodes.iter().enumerate() {
        let Some(old) = m.node_label.get(v) else {
            continue;
        };
        if node.fixed_size.is_some() || !node.shape.draws_label() || !may_rewrap(o, old, wrap) {
            continue;
        }
        fuel.burn_optional(measure_cost(core::iter::once(node.label.as_str())))?;
        let style = measure::text_style_in(&classes, node, o.font_size);
        let l = measured(o, text::layout_label(&node.label, &style, wrap, diags));
        if let Some(sz) = m.size.get_mut(v) {
            *sz = measure::node_size(node.shape, l.width, l.height);
        }
        m.node_label[v] = l;
    }
    for (e, edge) in chart.edges.iter().enumerate() {
        let (Some(Some(old)), Some(t)) = (m.edge_label.get(e), edge.label.as_deref()) else {
            continue;
        };
        if !may_rewrap(o, old, wrap) {
            continue;
        }
        fuel.burn_optional(measure_cost(core::iter::once(t)))?;
        let style = measure::style_to_text(&edge.style, o.font_size);
        m.edge_label[e] = Some(measured(
            o,
            text::layout_label(t, &style, edge_wrap(o, wrap), diags),
        ));
    }
    let base = TextStyle {
        font_size: o.font_size,
        weight: Weight::Regular,
        italic: false,
    };
    for (c, sub) in chart.subgraphs.iter().enumerate() {
        let Some(old) = m.title.get(c) else {
            continue;
        };
        if sub.title.is_empty() || !may_rewrap(o, old, wrap) {
            continue;
        }
        fuel.burn_optional(measure_cost(core::iter::once(sub.title.as_str())))?;
        m.title[c] = measured(o, text::layout_label(&sub.title, &base, wrap, diags));
    }
    Ok(m)
}

fn measure_all(chart: &Flowchart, o: &Opts, wrap: f64, diags: &mut Diagnostics) -> Meas {
    let clean_label = |l: LabelLayout| measured(o, l);
    let mut node_label = Vec::with_capacity(chart.nodes.len());
    let mut size = Vec::with_capacity(chart.nodes.len());
    let classes = ClassIndex::new(&chart.class_defs);
    for node in &chart.nodes {
        let style = measure::text_style_in(&classes, node, o.font_size);
        let l = if node.fixed_size.is_none() && node.shape.draws_label() {
            clean_label(text::layout_node_label(&node.label, &style, wrap, diags))
        } else {
            LabelLayout::default()
        };
        size.push(
            node.fixed_size
                .unwrap_or_else(|| measure::node_size(node.shape, l.width, l.height)),
        );
        node_label.push(l);
    }
    let base = TextStyle {
        font_size: o.font_size,
        weight: Weight::Regular,
        italic: false,
    };
    let edge_label = chart
        .edges
        .iter()
        .map(|e| {
            e.label.as_ref().filter(|t| !t.is_empty()).map(|t| {
                let style = measure::style_to_text(&e.style, o.font_size);
                clean_label(text::layout_label(t, &style, edge_wrap(o, wrap), diags))
            })
        })
        .collect();
    let title = chart
        .subgraphs
        .iter()
        .map(|s| {
            if s.title.is_empty() {
                LabelLayout::default()
            } else {
                clean_label(text::layout_label(&s.title, &base, wrap, diags))
            }
        })
        .collect();
    Meas {
        node_label,
        size,
        edge_label,
        title,
    }
}

/// Everything about the chart that does not depend on direction or label size.
struct Base<'a> {
    chart: &'a Flowchart,
    o: Opts,
    cl: Clusters,
    /// Per model edge: whether phase 1 reversed it.
    reversed: Vec<bool>,
    /// Model edges that take part in layering (both ends valid, not a self-loop).
    normal: Vec<usize>,
    /// Self-loop edges of every node, in edge order.
    loops: Vec<Vec<usize>>,
    rank: Vec<u8>,
    /// Hint rank of every surviving node.
    stable_rank: Option<Vec<Option<usize>>>,
    max_nodes: usize,
    max_layers: usize,
}

impl Base<'_> {
    fn endpoints(&self, e: usize) -> Option<(usize, usize)> {
        let edge = self.chart.edges.get(e)?;
        if self.reversed.get(e).copied().unwrap_or(false) {
            Some((edge.to, edge.from))
        } else {
            Some((edge.from, edge.to))
        }
    }

    fn stable_for(&self, g: &LGraph) -> Option<Stable> {
        let ranks = self.stable_rank.as_ref()?;
        let fixed = g
            .nodes
            .iter()
            .map(|v| match v.kind {
                Kind::Real(m) => ranks.get(m).copied().flatten(),
                _ => None,
            })
            .collect();
        Some(Stable {
            fixed,
            stability: self.o.stability,
        })
    }
}

/// Screen size → layout-frame (order extent, layer extent).
fn axes(dir: Direction, w: f64, h: f64) -> (f64, f64) {
    if dir.is_horizontal() {
        (h, w)
    } else {
        (w, h)
    }
}

fn node_extent(base: &Base, m: &Meas, dir: Direction, v: usize) -> Extent {
    let (w, h) = m.size.get(v).copied().unwrap_or((0.0, 0.0));
    let (o, t) = axes(dir, w, h);
    let mut e = Extent {
        left: o / 2.0,
        right: o / 2.0,
        thick: t,
    };
    // Self-loops sit on the "after" side of the order axis (right in TB/BT, below in
    // LR/RL); reserve room for the loops and their labels there.
    if let Some(loops) = base.loops.get(v).filter(|l| !l.is_empty()) {
        e.right += route::LOOP_OUT + route::LOOP_STEP * (loops.len() - 1) as f64;
        let mut lab_o: f64 = 0.0;
        for &le in loops {
            if let Some(Some(l)) = m.edge_label.get(le) {
                let (cw, ch) = chip_size(l);
                let (lo, _) = axes(dir, cw, ch);
                lab_o = max(lab_o, lo);
            }
        }
        e.thick = max(e.thick, loop_stack(m, dir, loops) + 2.0 * LABEL_CLEAR);
        if lab_o > 0.0 {
            e.right += LOOP_LABEL_GAP + lab_o + LABEL_CLEAR;
        }
    }
    // Room reserved beside the node, beyond its shape and its self-loops: a state
    // diagram's notes take their boxes out of it (specs/state.md#notes-2).
    if let Some(r) = base.chart.nodes.get(v).map(|n| n.reserve) {
        e.left += max(finite_or(r.before, 0.0), 0.0);
        e.right += max(finite_or(r.after, 0.0), 0.0);
        e.thick = max(e.thick, max(finite_or(r.thick, 0.0), 0.0));
    }
    e
}

/// Layer-axis extent of a node's self-loop labels, stacked in edge order with
/// [`LABEL_CLEAR`] between them; 0 without labels.
fn loop_stack(m: &Meas, dir: Direction, loops: &[usize]) -> f64 {
    let (mut total, mut count) = (0.0, 0usize);
    for &e in loops {
        if let Some(Some(l)) = m.edge_label.get(e) {
            let (cw, ch) = chip_size(l);
            total += axes(dir, cw, ch).1;
            count += 1;
        }
    }
    total + LABEL_CLEAR * count.saturating_sub(1) as f64
}

fn label_extent(m: &Meas, dir: Direction, e: usize) -> Option<Extent> {
    let l = m.edge_label.get(e)?.as_ref()?;
    let (cw, ch) = chip_size(l);
    let (o, t) = axes(dir, cw, ch);
    Some(Extent {
        left: o / 2.0 + LABEL_CLEAR / 2.0,
        right: o / 2.0 + LABEL_CLEAR / 2.0,
        thick: t + LABEL_CLEAR,
    })
}

/// The title filler keeps the cluster at least as wide (on screen) as its title.
fn title_extent(m: &Meas, dir: Direction, c: usize) -> Extent {
    let w = m.title.get(c).map_or(0.0, |t| t.width);
    if dir.is_horizontal() {
        Extent {
            left: 0.0,
            right: 0.0,
            thick: w,
        }
    } else {
        Extent {
            left: w / 2.0,
            right: w / 2.0,
            thick: 0.0,
        }
    }
}

fn title_band(m: &Meas, c: usize) -> f64 {
    let h = m.title.get(c).map_or(0.0, |t| t.height);
    CLUSTER_PAD + h
}

/// A cluster without nodes is drawn as a box around its title.
fn empty_extent(m: &Meas, dir: Direction, c: usize) -> Extent {
    let t = m.title.get(c);
    let w = t.map_or(0.0, |t| t.width) + 2.0 * CLUSTER_PAD;
    let h = t.map_or(0.0, |t| t.height) + 2.0 * CLUSTER_PAD;
    let (o, th) = axes(dir, w, h);
    Extent {
        left: o / 2.0,
        right: o / 2.0,
        thick: th,
    }
}

/// Cluster padding in the layout frame: [`CLUSTER_PAD`] on every side plus the title
/// band on the side that is the top of the screen.
fn pads(m: &Meas, dir: Direction, k: usize) -> Vec<Pad> {
    (0..k)
        .map(|c| {
            let band = title_band(m, c);
            let mut p = Pad {
                order_before: CLUSTER_PAD,
                order_after: CLUSTER_PAD,
                layer_before: CLUSTER_PAD,
                layer_after: CLUSTER_PAD,
            };
            match dir {
                Direction::TB => p.layer_before = band,
                Direction::BT => p.layer_after = band,
                Direction::LR | Direction::RL => p.order_before = band,
            }
            p
        })
        .collect()
}

/// The layered graph plus bookkeeping that survives direction changes.
#[derive(Clone)]
struct Layered {
    g: LGraph,
    /// Layer of every model node.
    layer: Vec<usize>,
    /// Layered nodes that are title fillers.
    title_filler: Vec<bool>,
    /// First layer of every cluster that has layered nodes.
    cluster_lo: Vec<Option<usize>>,
}

fn build_layered(
    base: &Base,
    m: &Meas,
    dir: Direction,
    layer: &[usize],
) -> Result<Layered, BuildError> {
    let n = base.chart.nodes.len();
    let k = base.cl.len();
    let real: Vec<Extent> = (0..n).map(|v| node_extent(base, m, dir, v)).collect();
    let edges: Vec<EdgeIn> = base
        .normal
        .iter()
        .filter_map(|&e| {
            let (u, v) = base.endpoints(e)?;
            Some(EdgeIn {
                edge: e,
                upper: u,
                lower: v,
                reversed: base.reversed.get(e).copied().unwrap_or(false),
                label: label_extent(m, dir, e),
            })
        })
        .collect();
    let titles: Vec<Extent> = (0..k).map(|c| title_extent(m, dir, c)).collect();
    let empty: Vec<Extent> = (0..k).map(|c| empty_extent(m, dir, c)).collect();
    let g = lgraph::build(&BuildIn {
        real: &real,
        layer,
        edges: &edges,
        clusters: &base.cl,
        titles: &titles,
        empty_size: &empty,
        max_nodes: base.max_nodes,
        max_layers: base.max_layers,
    })?;
    // The first filler of a cluster with a non-empty title extent is its title filler
    // (lgraph::build pushes it before the gap fillers, which have zero extent).
    let mut seen = vec![false; k];
    let title_filler = g
        .nodes
        .iter()
        .map(|v| match v.kind {
            Kind::Filler(c) if c < k && !seen[c] => {
                seen[c] = true;
                v.left + v.right > 0.0 || v.thick > 0.0
            }
            _ => false,
        })
        .collect();
    let mut cluster_lo: Vec<Option<usize>> = vec![None; k];
    for v in &g.nodes {
        for c in base.cl.chain(v.cluster) {
            cluster_lo[c] = Some(cluster_lo[c].map_or(v.layer, |l: usize| l.min(v.layer)));
        }
    }
    Ok(Layered {
        g,
        layer: layer.to_vec(),
        title_filler,
        cluster_lo,
    })
}

/// Re-sizes every layered node for `dir` and the measurements `m` (the order and the
/// graph stay as they are).
fn apply_extents(lay: &mut Layered, base: &Base, m: &Meas, dir: Direction) {
    for (i, v) in lay.g.nodes.iter_mut().enumerate() {
        let e = match v.kind {
            Kind::Real(x) => node_extent(base, m, dir, x),
            Kind::Dummy(_) => Extent::default(),
            Kind::Label(e) => label_extent(m, dir, e).unwrap_or_default(),
            Kind::Filler(c) => {
                if lay.title_filler.get(i).copied().unwrap_or(false) {
                    title_extent(m, dir, c)
                } else {
                    Extent::default()
                }
            }
            Kind::EmptyCluster(c) => empty_extent(m, dir, c),
        };
        v.left = e.left;
        v.right = e.right;
        v.thick = e.thick;
    }
}

/// How a dummy node gets its initial-order key.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DummyKey {
    /// Interpolated between the chain's ends.
    Lerp,
    /// The key of the chain's lower end (the dummy sits above its target).
    Lower,
}

/// Initial-order keys for every layered node from a value per model node; cluster
/// placeholders take their cluster's smallest member value.
fn keys_from(g: &LGraph, cl: &Clusters, val: &[f64], dummy: DummyKey) -> Vec<f64> {
    let big = val.iter().copied().fold(0.0, max) + 1.0;
    let mut keys = vec![big; g.nodes.len()];
    for (m, &v) in g.real.iter().enumerate() {
        if let Some(k) = keys.get_mut(v) {
            *k = val.get(m).copied().unwrap_or(big);
        }
    }
    for ch in &g.chains {
        let (Some(&a), Some(&z)) = (ch.nodes.first(), ch.nodes.last()) else {
            continue;
        };
        let (ka, kz) = (keys[a], keys[z]);
        let n = ch.nodes.len();
        for (i, &d) in ch
            .nodes
            .iter()
            .enumerate()
            .take(n.saturating_sub(1))
            .skip(1)
        {
            keys[d] = match dummy {
                DummyKey::Lerp => ka + (kz - ka) * i as f64 / (n - 1) as f64,
                DummyKey::Lower => kz,
            };
        }
    }
    let mut cluster_min = vec![big; cl.len()];
    for (v, node) in g.nodes.iter().enumerate() {
        if let Kind::Real(_) = node.kind {
            for c in cl.chain(node.cluster) {
                cluster_min[c] = min(cluster_min[c], keys[v]);
            }
        }
    }
    for (v, node) in g.nodes.iter().enumerate() {
        match node.kind {
            Kind::Filler(c) | Kind::EmptyCluster(c) => {
                let from = if let Kind::EmptyCluster(_) = node.kind {
                    node.cluster
                } else {
                    Some(c)
                };
                keys[v] = from
                    .and_then(|c| cluster_min.get(c).copied())
                    .unwrap_or(big);
            }
            _ => {}
        }
    }
    keys
}

/// Mandatory work after phase 3 (coordinates, fit, routing, labels), held back from the
/// optional passes (ADR-0008).
fn reserve_for(g: &LGraph) -> u64 {
    let segs: usize = g.down.iter().map(Vec::len).sum();
    let size = (g.nodes.len() + segs + g.chains.len()) as u64;
    size.saturating_mul(64).saturating_add(4_096)
}

/// Phase 3: initial order, mandatory sweeps, then the optional refinement passes.
fn order_layers(
    base: &Base,
    lay: &mut Layered,
    keys: &[f64],
    refine: bool,
    fuel: &mut Fuel,
) -> Result<(), OutOfFuel> {
    let stable = base.stable_for(&lay.g);
    order::initial_order(&mut lay.g, &base.cl, keys, stable.as_ref());
    fuel.set_reserve(reserve_for(&lay.g));
    order::minimise(&mut lay.g, &base.cl, stable.as_ref(), fuel)?;
    if refine {
        order::refine(&mut lay.g, &base.cl, stable.as_ref(), fuel);
    }
    fuel.set_reserve(0);
    Ok(())
}

/// Phase 4 output in the layout frame.
#[derive(Clone)]
struct Coords {
    x: Vec<f64>,
    y: Vec<f64>,
    thick: Vec<f64>,
    boxes: Vec<Option<Rect>>,
    /// Groups whose rendered chips collide despite separate midpoint estimates.
    label_groups: GapLabelGroups,
}

fn coordinates(
    base: &Base,
    m: &Meas,
    lay: &Layered,
    dir: Direction,
    fuel: &mut Fuel,
) -> Result<Coords, OutOfFuel> {
    let g = &lay.g;
    let o = &base.o;
    let p = pads(m, dir, base.cl.len());
    let mut x = coords::assign_x(g, o.node_spacing, fuel)?;
    coords::fit_clusters(g, &base.cl, &p, o.node_spacing, &mut x, fuel)?;
    // A labelled edge between neighbouring layers has no label dummy; its label goes in
    // the gap, which must be wide enough for it. Labels whose edges run side by side
    // are stacked across the gap ([`gap_label_groups`]), so it holds all of them.
    let mut min_gap = vec![0.0f64; g.layers.len()];
    for ch in &g.chains {
        if ch.nodes.len() != 2 {
            continue;
        }
        let Some(Some(l)) = m.edge_label.get(ch.edge) else {
            continue;
        };
        let (cw, chh) = chip_size(l);
        let (_, t) = axes(dir, cw, chh);
        let gap = g.nodes.get(ch.nodes[0]).map_or(0, |v| v.layer);
        if let Some(mg) = min_gap.get_mut(gap) {
            let (up, down) = marker_room(base.chart, ch);
            let a = base.cl.chain(g.nodes[ch.nodes[0]].cluster);
            let b = base.cl.chain(g.nodes[ch.nodes[1]].cluster);
            let boundary: f64 = a
                .iter()
                .filter(|c| !b.contains(c))
                .map(|&c| p[c].layer_after)
                .sum::<f64>()
                + b.iter()
                    .filter(|c| !a.contains(c))
                    .map(|&c| p[c].layer_before)
                    .sum::<f64>();
            *mg = max(*mg, 2.0 * t + 2.0 * LABEL_CLEAR + up + down + boundary);
        }
    }
    for (gap, group) in gap_label_groups(g, m, dir, &x) {
        let (up, down) = group_marker_room(base.chart, g, &group);
        let need: f64 = group
            .iter()
            .map(|&(_, t)| t + 2.0 * LABEL_CLEAR)
            .sum::<f64>()
            + up
            + down;
        if let Some(mg) = min_gap.get_mut(gap) {
            *mg = max(*mg, need);
        }
    }
    let (y, thick) = coords::layer_y(g, &base.cl, &p, o.rank_spacing, &min_gap);
    let boxes = coords::cluster_boxes(g, &base.cl, &p, &x, &y);
    Ok(Coords {
        x,
        y,
        thick,
        boxes,
        label_groups: Vec::new(),
    })
}

/// Chains of one gap whose labels share it: `(chain, chip thickness)` each.
type LabelGroup = Vec<(usize, f64)>;
type GapLabelGroups = Vec<(usize, LabelGroup)>;

/// Labels of edges between neighbouring layers whose chips could collide: per gap,
/// groups of two or more chains whose chips, centred between the chain's ends on the
/// order axis, would overlap, each with its chip's layer-axis thickness. Groups keep the
/// chains in order of their range's start.
fn gap_label_groups(g: &LGraph, m: &Meas, dir: Direction, x: &[f64]) -> GapLabelGroups {
    // (gap, lo, hi, chain, thickness)
    let mut items: Vec<(usize, f64, f64, usize, f64)> = Vec::new();
    for (ci, ch) in g.chains.iter().enumerate() {
        let &[a, b] = ch.nodes.as_slice() else {
            continue;
        };
        let Some(Some(l)) = m.edge_label.get(ch.edge) else {
            continue;
        };
        let (cw, chh) = chip_size(l);
        let (o, t) = axes(dir, cw, chh);
        let (xa, xb) = (
            x.get(a).copied().unwrap_or(0.0),
            x.get(b).copied().unwrap_or(0.0),
        );
        let gap = g.nodes.get(a).map_or(0, |v| v.layer);
        let mid = (xa + xb) / 2.0;
        items.push((
            gap,
            mid - o / 2.0 - LABEL_CLEAR,
            mid + o / 2.0 + LABEL_CLEAR,
            ci,
            t,
        ));
    }
    items.sort_by(|p, q| p.0.cmp(&q.0).then(cmp_f(p.1, q.1)).then(p.3.cmp(&q.3)));
    let mut out: Vec<(usize, LabelGroup)> = Vec::new();
    let mut cur: Option<(usize, f64, LabelGroup)> = None;
    for (gap, lo, hi, ci, t) in items {
        match cur.as_mut() {
            Some((cg, reach, list)) if *cg == gap && lo < *reach => {
                *reach = max(*reach, hi);
                list.push((ci, t));
            }
            _ => {
                if let Some((cg, _, list)) = cur.take() {
                    if list.len() >= 2 {
                        out.push((cg, list));
                    }
                }
                cur = Some((gap, hi, vec![(ci, t)]));
            }
        }
    }
    if let Some((cg, _, list)) = cur {
        if list.len() >= 2 {
            out.push((cg, list));
        }
    }
    out
}

/// Room a chain's end markers take at the (upper, lower) side of a gap it crosses, in
/// the layout frame: the marker at the edge's target end sits at the lower layer unless
/// the chain is reversed.
fn marker_room(chart: &Flowchart, ch: &Chain) -> (f64, f64) {
    let Some(edge) = chart.edges.get(ch.edge) else {
        return (0.0, 0.0);
    };
    let len = |a: Arrow| if a == Arrow::None { 0.0 } else { MARKER_LEN };
    let (start, end) = (len(edge.arrow_start), len(edge.arrow_end));
    if ch.reversed {
        (end, start)
    } else {
        (start, end)
    }
}

/// The largest upper and lower marker room over a group of chains.
fn group_marker_room(chart: &Flowchart, g: &LGraph, group: &LabelGroup) -> (f64, f64) {
    group
        .iter()
        .filter_map(|&(ci, _)| g.chains.get(ci))
        .map(|ch| marker_room(chart, ch))
        .fold((0.0, 0.0), |a, b| (max(a.0, b.0), max(a.1, b.1)))
}

/// Bends a chip on edge `e` keeps off: only orthogonal routes, whose corners are
/// rounded, and never a self-loop, whose chip sits beyond the loop by rule.
fn own_bends(o: &Opts, chart: &Flowchart, e: usize, pts: &[(f64, f64)]) -> Vec<BoxF> {
    let looped = chart.edges.get(e).is_some_and(|x| x.from == x.to);
    if o.style != EdgeStyle::Orthogonal || looped {
        return Vec::new();
    }
    bend_boxes(pts)
}

/// Boxes around the interior bends of `pts`, each covering the 6 px rounded corner
/// plus 1 px. A chip over its own edge's bend hides which way the edge turns, so the
/// bend is an obstacle for that edge's chip (specs/layout.md#6-edge-routing).
fn bend_boxes(pts: &[(f64, f64)]) -> Vec<BoxF> {
    const R: f64 = 7.0;
    pts.windows(3)
        .filter(|w| {
            let (a, b) = (
                (w[1].0 - w[0].0, w[1].1 - w[0].1),
                (w[2].0 - w[1].0, w[2].1 - w[1].1),
            );
            abs(a.0 * b.1 - a.1 * b.0) > 1e-6 * (hypot(a.0, a.1) * hypot(b.0, b.1)).max(1e-9)
        })
        .map(|w| (w[1].0 - R, w[1].1 - R, w[1].0 + R, w[1].1 + R))
        .collect()
}

/// Whether a chip centred at `p` clears nodes, `avoid`, `bends` and placed labels.
fn fully_clear(
    p: (f64, f64),
    w: f64,
    h: f64,
    nodes: &[BoxF],
    avoid: &[BoxF],
    bends: &[BoxF],
    placed: &[BoxF],
) -> bool {
    let b = centred(p.0, p.1, w, h, LABEL_CLEAR / 2.0);
    nodes
        .iter()
        .chain(avoid)
        .chain(bends)
        .chain(placed)
        .all(|&o| !boxes_overlap(o, b))
}

/// [`place_label`] with the edge's own bends as obstacles; when no spot clears them
/// as well as everything else, the placement that ignores bends stands, so a chip
/// covers its own corner rather than another connector.
#[allow(clippy::too_many_arguments)]
fn place_clear_of_bends(
    points: &[(f64, f64)],
    w: f64,
    h: f64,
    nodes: &[BoxF],
    avoid: &[BoxF],
    bends: &[BoxF],
    placed: &[BoxF],
    fuel: &mut Fuel,
) -> Option<(f64, f64)> {
    if !bends.is_empty() {
        let with: Vec<BoxF> = avoid.iter().chain(bends).copied().collect();
        if let Some(p) = place_label(points, w, h, nodes, &with, placed, fuel) {
            if fully_clear(p, w, h, nodes, avoid, bends, placed) {
                return Some(p);
            }
        }
    }
    place_label(points, w, h, nodes, avoid, placed, fuel)
}

/// Boxes covered by the end markers of an edge drawn along `pts` (screen frame): the
/// last (first) [`MARKER_LEN`] px of the path, [`MARKER_LEN`] wide.
fn marker_boxes(pts: &[(f64, f64)], start: Arrow, end: Arrow) -> Vec<BoxF> {
    let mut out = Vec::new();
    let mut add = |tip: (f64, f64), from: (f64, f64)| {
        let (dx, dy) = (tip.0 - from.0, tip.1 - from.1);
        let len = hypot(dx, dy);
        if len.is_nan() || len <= 0.0 {
            return;
        }
        let (ux, uy) = (dx / len, dy / len);
        let base = (tip.0 - ux * MARKER_LEN, tip.1 - uy * MARKER_LEN);
        let (nx, ny) = (-uy * MARKER_LEN / 2.0, ux * MARKER_LEN / 2.0);
        let xs = [tip.0, base.0 + nx, base.0 - nx];
        let ys = [tip.1, base.1 + ny, base.1 - ny];
        out.push((
            xs.iter().copied().fold(f64::MAX, min),
            ys.iter().copied().fold(f64::MAX, min),
            xs.iter().copied().fold(f64::MIN, max),
            ys.iter().copied().fold(f64::MIN, max),
        ));
    };
    if let [a, b, ..] = pts {
        if start != Arrow::None {
            add(*a, *b);
        }
    }
    if let [.., b, a] = pts {
        if end != Arrow::None {
            add(*a, *b);
        }
    }
    out
}

/// Horizontal centre of a cluster title in the box `x..x + w` (screen frame): the
/// centre, or the nearest position within the box's padding whose text no edge
/// segment crosses and no placed label covers (specs/layout.md#7-clusters-subgraphs).
/// `edges` pairs each route with the room its label still needs around it (half the
/// chip's larger side, 0 once placed), so a chip placed later fits beside the title.
/// Without such a position, the nearest one clear of the routes themselves; the centre
/// when none is. Each tried position draws optional fuel.
fn title_x(
    x: f64,
    w: f64,
    y: f64,
    label: &LabelLayout,
    edges: &[(&[(f64, f64)], f64)],
    placed: &[BoxF],
    fuel: &mut Fuel,
) -> f64 {
    let centre = x + w / 2.0;
    let (tw, th) = (label.width, label.height);
    if tw <= 0.0 {
        return centre;
    }
    let span = max(w - 2.0 * CLUSTER_PAD - tw, 0.0) / 2.0;
    let text = |cx: f64, pad: f64| centred(cx, y, tw, th, LABEL_CLEAR / 2.0 + pad);
    let wide = |b: BoxF| (x, b.1, x + w, b.3);
    // (start, end, room for the route's label)
    type Seg = ((f64, f64), (f64, f64), f64);
    let segs: Vec<Seg> = edges
        .iter()
        .flat_map(|&(pts, pad)| pts.windows(2).map(move |s| (s[0], s[1], pad)))
        .filter(|&(a, b, pad)| segment_hits(a, b, wide(text(centre, pad))))
        .collect();
    let band = wide(text(centre, 0.0));
    let chips: Vec<BoxF> = placed
        .iter()
        .copied()
        .filter(|&b| boxes_overlap(b, band))
        .collect();
    if segs.is_empty() && chips.is_empty() {
        return centre;
    }
    let step = max(2.0, span / MAX_LABEL_SAMPLES as f64);
    let mut bare: Option<f64> = None;
    let mut k = 0usize;
    loop {
        let off = step * k.div_ceil(2) as f64;
        if off > span {
            // No position leaves room for every label: keep the text clear of the routes.
            return bare.unwrap_or(centre);
        }
        let cx = if k % 2 == 1 {
            centre + off
        } else {
            centre - off
        };
        k += 1;
        if fuel
            .burn_optional((segs.len() + chips.len()) as u64 + 1)
            .is_err()
        {
            return bare.unwrap_or(centre);
        }
        if chips.iter().any(|&c| boxes_overlap(c, text(cx, 0.0))) {
            continue;
        }
        if segs
            .iter()
            .all(|&(p, q, pad)| !segment_hits(p, q, text(cx, pad)))
        {
            return cx;
        }
        if bare.is_none()
            && segs
                .iter()
                .all(|&(p, q, _)| !segment_hits(p, q, text(cx, 0.0)))
        {
            bare = Some(cx);
        }
    }
}

/// Whether segment `a`–`b` passes through the interior of box `r` (Liang–Barsky).
fn segment_hits(a: (f64, f64), b: (f64, f64), r: BoxF) -> bool {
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
                t0 = max(t0, t);
            } else {
                t1 = min(t1, t);
            }
        }
    }
    t1 - t0 > 1e-9
}

/// The point where a route (layout frame) first reaches layer-axis coordinate `y`.
fn at_layer_y(points: &[(f64, f64)], y: f64) -> Option<(f64, f64)> {
    points.windows(2).find_map(|s| {
        let (a, b) = (s[0], s[1]);
        let (lo, hi) = (min(a.1, b.1), max(a.1, b.1));
        if y < lo || y > hi {
            return None;
        }
        let t = if hi - lo > 1e-9 {
            (y - a.1) / (b.1 - a.1)
        } else {
            0.0
        };
        Some((a.0 + (b.0 - a.0) * t, y))
    })
}

type BoxF = (f64, f64, f64, f64);

fn boxes_overlap(a: BoxF, b: BoxF) -> bool {
    a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3
}

fn centred(x: f64, y: f64, w: f64, h: f64, pad: f64) -> BoxF {
    (
        x - w / 2.0 - pad,
        y - h / 2.0 - pad,
        x + w / 2.0 + pad,
        y + h / 2.0 + pad,
    )
}

/// [`place_label`] indexes its boxes above this many.
const INDEX_MIN: usize = 64;
/// Most grid cells per axis of a [`BoxIndex`].
const INDEX_CELLS: usize = 32;

/// Boxes on a uniform grid over `area`, for overlap queries. Coordinates outside the
/// area fall in the edge cells, for boxes and queries alike, so no overlap is missed.
struct BoxIndex<'a> {
    boxes: &'a [BoxF],
    origin: (f64, f64),
    cell: (f64, f64),
    n: (usize, usize),
    /// Box numbers per cell; empty when the boxes are scanned instead.
    cells: Vec<Vec<usize>>,
}

impl<'a> BoxIndex<'a> {
    /// An index that scans until [`BoxIndex::build`] fills its grid.
    fn new(boxes: &'a [BoxF], area: BoxF, cell: (f64, f64)) -> Self {
        let (width, height) = (area.2 - area.0, area.3 - area.1);
        // Saturating float-to-int conversion, then capped.
        let along = |len: f64, c: f64| {
            (crate::math::ceil(len / max(c, 1.0)) as usize).clamp(1, INDEX_CELLS)
        };
        let n = (along(width, cell.0), along(height, cell.1));
        BoxIndex {
            boxes,
            origin: (area.0, area.1),
            cell: (max(width / n.0 as f64, 1.0), max(height / n.1 as f64, 1.0)),
            n,
            cells: Vec::new(),
        }
    }

    /// Fuel to build: the cells and one unit per box in each cell it touches.
    fn cost(&self) -> u64 {
        self.boxes
            .iter()
            .map(|&b| {
                let (xs, ys) = self.span(b);
                (xs.count() * ys.count()) as u64
            })
            .sum::<u64>()
            + (self.n.0 * self.n.1) as u64
    }

    fn build(&mut self) {
        self.cells = vec![Vec::new(); self.n.0 * self.n.1];
        for (i, &b) in self.boxes.iter().enumerate() {
            let (xs, ys) = self.span(b);
            for y in ys {
                for x in xs.clone() {
                    self.cells[y * self.n.0 + x].push(i);
                }
            }
        }
    }

    /// Cell columns and rows box `b` touches.
    fn span(
        &self,
        b: BoxF,
    ) -> (
        core::ops::RangeInclusive<usize>,
        core::ops::RangeInclusive<usize>,
    ) {
        let at = |v: f64, origin: f64, c: f64, n: usize| (((v - origin) / c) as usize).min(n - 1);
        (
            at(b.0, self.origin.0, self.cell.0, self.n.0)
                ..=at(b.2, self.origin.0, self.cell.0, self.n.0),
            at(b.1, self.origin.1, self.cell.1, self.n.1)
                ..=at(b.3, self.origin.1, self.cell.1, self.n.1),
        )
    }

    /// Whether any box overlaps `b`, adding the boxes tested to `tests`.
    fn hits(&self, b: BoxF, tests: &Cell<u64>) -> bool {
        let test = |o: BoxF| {
            tests.set(tests.get() + 1);
            boxes_overlap(o, b)
        };
        if self.cells.is_empty() {
            return self.boxes.iter().any(|&o| test(o));
        }
        let (xs, ys) = self.span(b);
        for y in ys {
            for x in xs.clone() {
                if self.cells[y * self.n.0 + x]
                    .iter()
                    .any(|&i| test(self.boxes[i]))
                {
                    return true;
                }
            }
        }
        false
    }
}

/// Label position on `points` (screen frame): the midpoint of the longest segment,
/// moved along the edge in both directions until the chip (with [`LABEL_CLEAR`]/2
/// around it) overlaps no node, no box in `avoid` (the edge's own markers) and no
/// placed label (specs/layout.md#6-edge-routing). Falls back to the first spot clear of
/// nodes and labels, then to the first clear of nodes and `avoid`, then to the first
/// clear of nodes, then to the midpoint.
/// Each tried spot draws optional fuel; without fuel the midpoint is used.
fn place_label(
    points: &[(f64, f64)],
    w: f64,
    h: f64,
    nodes: &[BoxF],
    avoid: &[BoxF],
    placed: &[BoxF],
    fuel: &mut Fuel,
) -> Option<(f64, f64)> {
    let mid = route::longest_segment_mid(points)?;
    let lens: Vec<f64> = points
        .windows(2)
        .map(|s| hypot(s[1].0 - s[0].0, s[1].1 - s[0].1))
        .collect();
    let total: f64 = lens.iter().sum();
    // Arc length of the midpoint.
    let mut best_i = 0;
    for (i, &l) in lens.iter().enumerate() {
        if l > lens[best_i] {
            best_i = i;
        }
    }
    let s_mid: f64 =
        lens[..best_i].iter().sum::<f64>() + lens.get(best_i).copied().unwrap_or(0.0) / 2.0;
    let at = |s: f64| -> (f64, f64) {
        let mut rest = clamp(s, 0.0, total);
        for (i, &l) in lens.iter().enumerate() {
            if rest <= l || i + 1 == lens.len() {
                let t = if l > 0.0 {
                    clamp(rest / l, 0.0, 1.0)
                } else {
                    0.0
                };
                let (a, b) = (points[i], points[i + 1]);
                return (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            }
            rest -= l;
        }
        mid
    };
    // Only boxes near the edge can collide.
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for p in points {
        x0 = min(x0, p.0);
        y0 = min(y0, p.1);
        x1 = max(x1, p.0);
        y1 = max(y1, p.1);
    }
    let area = (
        x0 - w - LABEL_CLEAR,
        y0 - h - LABEL_CLEAR,
        x1 + w + LABEL_CLEAR,
        y1 + h + LABEL_CLEAR,
    );
    let near: Vec<BoxF> = nodes
        .iter()
        .copied()
        .filter(|&b| boxes_overlap(b, area))
        .collect();
    let near_avoid: Vec<BoxF> = avoid
        .iter()
        .copied()
        .filter(|&b| boxes_overlap(b, area))
        .collect();
    let near_labels: Vec<BoxF> = placed
        .iter()
        .copied()
        .filter(|&b| boxes_overlap(b, area))
        .collect();
    let count = near.len() + near_avoid.len() + near_labels.len();
    // Many boxes (parallel labelled edges) are looked up on a grid, and a spot is
    // charged for the boxes it tests; a few are scanned, three times each.
    let cell = (w + LABEL_CLEAR, h + LABEL_CLEAR);
    let mut node_set = BoxIndex::new(&near, area, cell);
    let mut avoid_set = BoxIndex::new(&near_avoid, area, cell);
    let mut label_set = BoxIndex::new(&near_labels, area, cell);
    // Building is charged per grid entry, before it happens.
    let indexed = count > INDEX_MIN
        && fuel
            .burn_optional(node_set.cost() + avoid_set.cost() + label_set.cost())
            .is_ok();
    if indexed {
        node_set.build();
        avoid_set.build();
        label_set.build();
    }
    let tests = Cell::new(0u64);
    let step = max(2.0, total / MAX_LABEL_SAMPLES as f64);
    let mut node_free: Option<(f64, f64)> = None;
    let mut label_free: Option<(f64, f64)> = None;
    let mut any_free: Option<(f64, f64)> = None;
    let mut beside: Option<(f64, f64)> = None;
    let mut k = 0usize;
    loop {
        let off = step * k.div_ceil(2) as f64;
        if off > total + step {
            break;
        }
        let s = if k % 2 == 1 { s_mid + off } else { s_mid - off };
        k += 1;
        if s < 0.0 || s > total {
            continue;
        }
        let scan = 3 * count as u64 + 1;
        if !indexed && fuel.burn_optional(scan).is_err() {
            break;
        }
        tests.set(0);
        let p = at(s);
        let b = centred(p.0, p.1, w, h, LABEL_CLEAR / 2.0);
        // A shared source or target can leave two connectors side by side for their
        // full length. Keep a nearby position beside the route when no position on
        // it can show the other connector. Node and label clearance still applies.
        if beside.is_none() {
            let next = at(min(s + 0.5, total));
            let prev = at(max(s - 0.5, 0.0));
            let horizontal = abs(next.0 - prev.0) >= abs(next.1 - prev.1);
            for sign in [-1.0, 1.0] {
                let q = if horizontal {
                    (p.0, p.1 + sign * (h / 2.0 + LABEL_CLEAR))
                } else {
                    (p.0 + sign * (w / 2.0 + LABEL_CLEAR), p.1)
                };
                let b = centred(q.0, q.1, w, h, LABEL_CLEAR / 2.0);
                if !node_set.hits(b, &tests)
                    && !avoid_set.hits(b, &tests)
                    && !label_set.hits(b, &tests)
                {
                    beside = Some(q);
                    break;
                }
            }
        }
        let on_node = node_set.hits(b, &tests);
        let clear_of_labels = !on_node && !label_set.hits(b, &tests);
        let clear_of_avoid = !on_node && !avoid_set.hits(b, &tests);
        // Indexed lookups are charged once the spot's tests are known.
        if indexed && fuel.burn_optional(tests.get() + 1).is_err() {
            break;
        }
        if on_node {
            continue;
        }
        match (clear_of_labels, clear_of_avoid) {
            (true, true) => return Some(p),
            (true, false) if label_free.is_none() => label_free = Some(p),
            (false, true) if node_free.is_none() => node_free = Some(p),
            _ => {}
        }
        any_free.get_or_insert(p);
    }
    Some(
        beside
            .or(label_free)
            .or(node_free)
            .or(any_free)
            .unwrap_or(mid),
    )
}

/// Moves every edge label that covers one of `boxes` — drawn after the layout, such as a
/// state note — along its edge until it clears them, the nodes, the cluster titles and
/// the other labels. A label that covers none, or finds no such spot, stays. Returns the
/// screen boxes of the moved chips.
pub(super) fn move_labels_off(
    geo: &mut Geometry,
    chart: &Flowchart,
    boxes: &[(f64, f64, f64, f64)],
    fuel: &mut Fuel,
) -> Vec<(f64, f64, f64, f64)> {
    let mut moved = Vec::new();
    for e in 0..geo.edges.len() {
        let Some(label) = geo.edges[e].label.as_ref() else {
            continue;
        };
        let (cw, ch) = chip_size(&label.label);
        let chip = centred(label.x, label.y, cw, ch, 0.0);
        if !boxes.iter().any(|&b| boxes_overlap(b, chip)) {
            continue;
        }
        let points = |i: usize| -> Vec<(f64, f64)> {
            geo.edges[i].points.iter().map(|p| (p.x, p.y)).collect()
        };
        let mut obstacles: Vec<BoxF> = boxes.to_vec();
        obstacles.extend(geo.nodes.iter().map(|n| centred(n.x, n.y, n.w, n.h, 0.0)));
        obstacles.extend(
            geo.clusters
                .iter()
                .filter(|c| c.label.width > 0.0)
                .map(|c| centred(c.label_x, c.label_y, c.label.width, c.label.height, 0.0)),
        );
        let mut avoid = chart.edges.get(e).map_or_else(Vec::new, |edge| {
            marker_boxes(&points(e), edge.arrow_start, edge.arrow_end)
        });
        for i in (0..geo.edges.len()).filter(|&i| i != e) {
            avoid.extend(points(i).windows(2).map(|s| {
                (
                    min(s[0].0, s[1].0) - 0.5,
                    min(s[0].1, s[1].1) - 0.5,
                    max(s[0].0, s[1].0) + 0.5,
                    max(s[0].1, s[1].1) + 0.5,
                )
            }));
        }
        let placed: Vec<BoxF> = geo
            .edges
            .iter()
            .enumerate()
            .filter(|&(i, _)| i != e)
            .filter_map(|(_, other)| other.label.as_ref())
            .map(|l| {
                let (w, h) = chip_size(&l.label);
                centred(l.x, l.y, w, h, LABEL_CLEAR / 2.0)
            })
            .collect();
        let found = place_label(&points(e), cw, ch, &obstacles, &avoid, &placed, fuel);
        let Some((x, y)) = found else { continue };
        let to = centred(x, y, cw, ch, 0.0);
        // `place_label` falls back to a covering position when it has none.
        if obstacles
            .iter()
            .chain(&placed)
            .any(|&b| boxes_overlap(b, to))
        {
            continue;
        }
        if let Some(l) = geo.edges[e].label.as_mut() {
            l.x = x;
            l.y = y;
            moved.push(to);
        }
    }
    moved
}

/// Phases 5 (wrap translation), 6 and 7 for one set of coordinates: node, edge,
/// label and cluster geometry in the screen frame. `part_of[l]` is the wrap part of
/// layer `l` (all zero without wrapping).
fn finish(
    base: &Base,
    m: &Meas,
    lay: &Layered,
    dir: Direction,
    co: &Coords,
    part_of: &[usize],
    fuel: &mut Fuel,
) -> Result<Geometry, OutOfFuel> {
    let g = &lay.g;
    let o = &base.o;
    let chart = base.chart;
    let nl = g.layers.len();
    let part = |l: usize| part_of.get(l).copied().unwrap_or(0);
    let np = (0..nl).map(part).max().map_or(1, |p| p + 1);
    let ly = |l: usize| co.y.get(l).copied().unwrap_or(0.0);
    let lt = |l: usize| co.thick.get(l).copied().unwrap_or(0.0);
    let top: Vec<f64> = (0..nl).map(|l| ly(l) - lt(l) / 2.0).collect();
    let bot: Vec<f64> = (0..nl).map(|l| ly(l) + lt(l) / 2.0).collect();
    let cluster_part = |c: usize| lay.cluster_lo.get(c).copied().flatten().map_or(0, part);
    fuel.burn((g.nodes.len() + g.chains.len()) as u64 + 1)?;

    // Wrap translation: part p moves back to the start of the layer axis and after
    // part p − 1 along the order axis, leaving room for the wrap channels.
    let mut shift = vec![(0.0f64, 0.0f64); np];
    let mut frame: Option<WrapFrame> = None;
    if np > 1 {
        let mut o0 = vec![f64::MAX; np];
        let mut o1 = vec![f64::MIN; np];
        let mut l0 = vec![f64::MAX; np];
        let mut l1 = vec![f64::MIN; np];
        for (v, node) in g.nodes.iter().enumerate() {
            let p = part(node.layer);
            let xv = co.x.get(v).copied().unwrap_or(0.0);
            o0[p] = min(o0[p], xv - node.left);
            o1[p] = max(o1[p], xv + node.right);
            l0[p] = min(l0[p], top.get(node.layer).copied().unwrap_or(0.0));
            l1[p] = max(l1[p], bot.get(node.layer).copied().unwrap_or(0.0));
        }
        for (c, b) in co.boxes.iter().enumerate() {
            if let Some(b) = b {
                let p = cluster_part(c).min(np - 1);
                o0[p] = min(o0[p], b.x0);
                o1[p] = max(o1[p], b.x1);
                l0[p] = min(l0[p], b.y0);
                l1[p] = max(l1[p], b.y1);
            }
        }
        for p in 0..np {
            if o0[p] > o1[p] {
                (o0[p], o1[p], l0[p], l1[p]) = (0.0, 0.0, 0.0, 0.0);
            }
        }
        // Wrap crossings per boundary, and the label chips (order axis, clearance
        // included) of edges between neighbouring layers that cross it: such a label
        // sits on the detour's run through the gap, which grows to stack them.
        let mut cnt = vec![0usize; np];
        let mut chips = vec![0.0f64; np];
        let mut chip = vec![0.0f64; g.chains.len()];
        for (ci, ch) in g.chains.iter().enumerate() {
            for w in ch.nodes.windows(2) {
                let (pa, pb) = (part(g.nodes[w[0]].layer), part(g.nodes[w[1]].layer));
                if pa != pb {
                    cnt[pa.min(np - 1)] += 1;
                    if let (2, Some(Some(l))) = (ch.nodes.len(), m.edge_label.get(ch.edge)) {
                        let (cw, chh) = chip_size(l);
                        let (t, _) = axes(dir, cw, chh);
                        chip[ci] = t + LABEL_CLEAR;
                        chips[pa.min(np - 1)] += chip[ci];
                    }
                }
            }
        }
        let mut gap_x = vec![0.0; np];
        for p in 0..np {
            let dy = l0[0] - l0[p];
            let dx = if p == 0 {
                0.0
            } else {
                let prev_end = o1[p - 1] + shift[p - 1].0;
                gap_x[p - 1] = prev_end + o.node_spacing / 2.0 + route::WRAP_STEP / 2.0;
                let channels = route::WRAP_STEP * cnt[p - 1] as f64 + chips[p - 1];
                prev_end + o.node_spacing + channels - o0[p]
            };
            shift[p] = (dx, dy);
        }
        let far = (0..np).map(|p| l1[p] + shift[p].1).fold(f64::MIN, max);
        let out = max(o.rank_spacing / 2.0, route::WRAP_STEP);
        frame = Some(WrapFrame {
            chan_y: far + out,
            gap_x,
            entry_y: vec![l0[0] - out; np],
            chip,
        });
    }
    let sh = |l: usize| shift.get(part(l)).copied().unwrap_or((0.0, 0.0));
    let pos: Vec<(f64, f64)> = g
        .nodes
        .iter()
        .enumerate()
        .map(|(v, node)| {
            let (dx, dy) = sh(node.layer);
            (
                co.x.get(v).copied().unwrap_or(0.0) + dx,
                ly(node.layer) + dy,
            )
        })
        .collect();
    // Jogs between layer l and l + 1 stay clear of cluster boxes that end at l or start
    // at l + 1 (their padding and title bands lie in that gap).
    let mut top_s: Vec<f64> = (0..nl).map(|l| top[l] + sh(l).1).collect();
    let mut bot_s: Vec<f64> = (0..nl).map(|l| bot[l] + sh(l).1).collect();
    let mut cluster_hi: Vec<Option<usize>> = vec![None; base.cl.len()];
    for v in &g.nodes {
        for c in base.cl.chain(v.cluster) {
            cluster_hi[c] = Some(cluster_hi[c].map_or(v.layer, |h: usize| h.max(v.layer)));
        }
    }
    for (c, b) in co.boxes.iter().enumerate() {
        let (Some(b), Some(lo), Some(hi)) = (b, lay.cluster_lo[c], cluster_hi[c]) else {
            continue;
        };
        let dy = sh(lo).1;
        if lo > 0 && part(lo - 1) == part(lo) {
            if let Some(t) = top_s.get_mut(lo) {
                *t = min(*t, b.y0 + dy);
            }
        }
        if hi + 1 < nl && part(hi + 1) == part(hi) {
            if let Some(t) = bot_s.get_mut(hi) {
                *t = max(*t, b.y1 + dy);
            }
        }
    }
    for l in 0..nl.saturating_sub(1) {
        // A band squeezed shut falls back to the plain gap.
        if bot_s[l] >= top_s[l + 1] {
            bot_s[l] = bot[l] + sh(l).1;
            top_s[l + 1] = top[l + 1] + sh(l + 1).1;
        }
    }
    let shapes: Vec<NodeShape> = chart
        .nodes
        .iter()
        .zip(&m.size)
        .map(|(n, &(w, h))| NodeShape {
            shape: n.shape,
            w,
            h,
        })
        .collect();

    // Chains between neighbouring layers carry their chip in the gap they jog in.
    let label_room: Vec<f64> = g
        .chains
        .iter()
        .map(|ch| {
            if ch.nodes.len() != 2 {
                return 0.0;
            }
            label_extent(m, dir, ch.edge).map_or(0.0, |x| x.thick + LABEL_CLEAR + MARKER_LEN)
        })
        .collect();
    let routed = route::route(&RouteIn {
        dir,
        style: o.style,
        g,
        pos: &pos,
        layer_top: &top_s,
        layer_bot: &bot_s,
        part: part_of,
        shapes: &shapes,
        wrap: frame.as_ref(),
        label_room: &label_room,
    });

    // Stacked labels take slots sized for their own chips and clearance.
    let mut stacked: Vec<Option<(f64, f64)>> = vec![None; g.chains.len()];
    let mut label_groups = gap_label_groups(g, m, dir, &co.x);
    label_groups.retain(|(gap, group)| {
        !co.label_groups.iter().any(|(fixed_gap, fixed)| {
            gap == fixed_gap
                && group
                    .iter()
                    .any(|(ci, _)| fixed.iter().any(|(f, _)| ci == f))
        })
    });
    label_groups.extend(co.label_groups.iter().cloned());
    for (gap, group) in label_groups {
        if part(gap) != part(gap + 1) {
            continue;
        }
        // The slots leave the markers at both ends of the gap uncovered.
        let (up, down) = group_marker_room(chart, g, &group);
        let lo = bot.get(gap).copied().unwrap_or(0.0) + sh(gap).1 + up;
        let hi = max(
            top.get(gap + 1).copied().unwrap_or(lo) + sh(gap).1 - down,
            lo,
        );
        let need: f64 = group.iter().map(|&(_, t)| t + 2.0 * LABEL_CLEAR).sum();
        let extra = max(0.0, hi - lo - need) / group.len() as f64;
        let mut cursor = lo;
        for &(ci, t) in &group {
            let slot = t + 2.0 * LABEL_CLEAR + extra;
            let yi = cursor + slot / 2.0;
            cursor += slot;
            if let (Some(slot), Some(r)) = (stacked.get_mut(ci), routed.get(ci)) {
                *slot = at_layer_y(&r.points, yi);
            }
        }
    }

    let fin = |p: (f64, f64)| route::to_final(dir, p.0, p.1);
    let ne = chart.edges.len();
    let mut edge_pts: Vec<Vec<(f64, f64)>> = vec![Vec::new(); ne];
    let mut wrap_flag = vec![false; ne];
    let mut label_at: Vec<Option<(f64, f64)>> = vec![None; ne];
    for ((ch, r), fixed) in g.chains.iter().zip(routed).zip(stacked) {
        let Some(slot) = edge_pts.get_mut(ch.edge) else {
            continue;
        };
        let mut pts: Vec<(f64, f64)> = r.points.into_iter().map(fin).collect();
        if ch.reversed {
            pts.reverse();
        }
        *slot = pts;
        wrap_flag[ch.edge] = r.wrap;
        label_at[ch.edge] = r.label.or(fixed).map(fin);
    }
    // Self-loops, with their labels beyond the outermost loop.
    for (v, loops) in base.loops.iter().enumerate() {
        let (Some(&lv), Some(shape)) = (g.real.get(v), shapes.get(v)) else {
            continue;
        };
        let (cx, cy) = pos[lv];
        let mut outer = cx;
        for (i, &e) in loops.iter().enumerate() {
            let (pts, out) = route::self_loop(dir, shape, cx, cy, i);
            outer = max(outer, out);
            if let Some(slot) = edge_pts.get_mut(e) {
                *slot = pts.into_iter().map(fin).collect();
            }
        }
        // A label beside the outermost loop alone sits close to it. Otherwise the labels
        // stand further out, so none of them touches another label's loop.
        let labelled = |e: &usize| matches!(m.edge_label.get(*e), Some(Some(_)));
        let alone =
            loops.iter().filter(|e| labelled(e)).count() == 1 && loops.last().is_some_and(labelled);
        let gap = if alone { LOOP_LABEL_GAP } else { LABEL_CLEAR };
        let mut along = cy - loop_stack(m, dir, loops) / 2.0;
        for &e in loops {
            if let Some(Some(l)) = m.edge_label.get(e) {
                let (cw, ch) = chip_size(l);
                let (lo, lt) = axes(dir, cw, ch);
                label_at[e] = Some(fin((outer + gap + lo / 2.0, along + lt / 2.0)));
                along += lt + LABEL_CLEAR;
            }
        }
    }

    // Nodes.
    let mut nodes: Vec<NodeGeom> = Vec::with_capacity(chart.nodes.len());
    for (v, label) in m.node_label.iter().enumerate() {
        let (w, h) = m.size.get(v).copied().unwrap_or((0.0, 0.0));
        let (x, y) = g.real.get(v).map_or((0.0, 0.0), |&lv| fin(pos[lv]));
        nodes.push(NodeGeom {
            x,
            y,
            w,
            h,
            label: label.clone(),
            rank: base.rank.get(v).copied().unwrap_or(0),
        });
    }
    let node_boxes: Vec<BoxF> = nodes
        .iter()
        .map(|n| centred(n.x, n.y, n.w, n.h, 0.0))
        .collect();

    // Edge labels: fixed positions first (label dummies, self-loops), then the others
    // moved along their edge until clear.
    let mut placed: Vec<BoxF> = Vec::new();
    let mut labels: Vec<Option<EdgeLabelGeom>> = vec![None; ne];
    // Where each fixed chip sits in `placed`, so it can be moved once the cluster
    // titles are known without colliding with the record of its own old position.
    let mut fixed: Vec<Option<usize>> = vec![None; ne];
    for e in 0..ne {
        if let (Some(p), Some(Some(l))) = (label_at[e], m.edge_label.get(e)) {
            let (cw, ch) = chip_size(l);
            fixed[e] = Some(placed.len());
            placed.push(centred(p.0, p.1, cw, ch, LABEL_CLEAR / 2.0));
            labels[e] = Some(EdgeLabelGeom {
                x: p.0,
                y: p.1,
                label: l.clone(),
            });
        }
    }
    // Routes with the room their unplaced labels need, for title placement.
    let routes: Vec<(&[(f64, f64)], f64)> = edge_pts
        .iter()
        .enumerate()
        .map(|(e, pts)| {
            let room = match (&labels[e], m.edge_label.get(e)) {
                (None, Some(Some(l))) => {
                    let (cw, ch) = chip_size(l);
                    max(cw, ch) / 2.0 + LABEL_CLEAR
                }
                _ => 0.0,
            };
            (pts.as_slice(), room)
        })
        .collect();

    // Clusters: boxes from phase 4, empty clusters from their placeholder (nested empty
    // clusters share the box of their outermost empty ancestor).
    let k = base.cl.len();
    let mut rects: Vec<Option<Rect>> = (0..k)
        .map(|c| {
            co.boxes.get(c).copied().flatten().map(|b| {
                let (dx, dy) = shift.get(cluster_part(c)).copied().unwrap_or((0.0, 0.0));
                Rect {
                    x0: b.x0 + dx,
                    y0: b.y0 + dy,
                    x1: b.x1 + dx,
                    y1: b.y1 + dy,
                }
            })
        })
        .collect();
    for (v, node) in g.nodes.iter().enumerate() {
        if let Kind::EmptyCluster(c) = node.kind {
            if let Some(r) = rects.get_mut(c) {
                let (x, y) = pos[v];
                *r = Some(Rect {
                    x0: x - node.left,
                    y0: y - node.thick / 2.0,
                    x1: x + node.right,
                    y1: y + node.thick / 2.0,
                });
            }
        }
    }
    let mut clusters: Vec<ClusterGeom> = Vec::with_capacity(k);
    for c in 0..k {
        let mut r = rects[c];
        let mut cur = base.cl.parent.get(c).copied().flatten();
        let mut guard = 0;
        while r.is_none() && guard <= lgraph::MAX_CLUSTER_DEPTH {
            let Some(p) = cur else { break };
            r = rects.get(p).copied().flatten();
            cur = base.cl.parent.get(p).copied().flatten();
            guard += 1;
        }
        let r = r.unwrap_or_default();
        let (ax, ay) = fin((r.x0, r.y0));
        let (bx, by) = fin((r.x1, r.y1));
        let (x, y) = (min(ax, bx), min(ay, by));
        let (w, h) = (abs(bx - ax), abs(by - ay));
        let label = m.title.get(c).cloned().unwrap_or_default();
        let label_y = y + TITLE_TOP + label.height / 2.0;
        let label_x = title_x(x, w, label_y, &label, &routes, &placed, fuel);
        clusters.push(ClusterGeom {
            x,
            y,
            w,
            h,
            label_x,
            label_y,
            label,
        });
    }
    // Titles are obstacles for the edge labels placed next, like nodes.
    let titles: Vec<BoxF> = clusters
        .iter()
        .filter(|c| c.label.width > 0.0)
        .map(|c| centred(c.label_x, c.label_y, c.label.width, c.label.height, 0.0))
        .collect();
    let borders: Vec<BoxF> = clusters
        .iter()
        .flat_map(|c| {
            let (x, y, r, b) = (c.x, c.y, c.x + c.w, c.y + c.h);
            [
                (x - 0.5, y, x + 0.5, b),
                (r - 0.5, y, r + 0.5, b),
                (x, y - 0.5, r, y + 0.5),
                (x, b - 0.5, r, b + 0.5),
            ]
        })
        .collect();
    let obstacles: Vec<BoxF> = node_boxes.iter().copied().chain(titles.clone()).collect();
    // A chip masks its own connector deliberately; other connectors stay visible.
    let route_boxes: Vec<(usize, BoxF)> = edge_pts
        .iter()
        .enumerate()
        .flat_map(|(i, pts)| {
            pts.windows(2).map(move |s| {
                (
                    i,
                    (
                        min(s[0].0, s[1].0) - 0.5,
                        min(s[0].1, s[1].1) - 0.5,
                        max(s[0].0, s[1].0) + 0.5,
                        max(s[0].1, s[1].1) + 0.5,
                    ),
                )
            })
        })
        .collect();
    let avoid_for = |e: usize, fuel: &mut Fuel| {
        let mut boxes = chart.edges.get(e).map_or_else(Vec::new, |edge| {
            marker_boxes(&edge_pts[e], edge.arrow_start, edge.arrow_end)
        });
        if fuel
            .burn_optional((borders.len() + route_boxes.len()) as u64)
            .is_ok()
        {
            boxes.extend(borders.iter().copied());
            boxes.extend(route_boxes.iter().filter(|(i, _)| *i != e).map(|(_, b)| *b));
        }
        boxes
    };

    // A chip at a fixed position — a label dummy's slot, or a self-loop's — is placed
    // before the cluster boxes exist and without consulting the chips beside it, so it
    // is the one chip that can land on a cluster title or on another chip. Move those,
    // and only those, along their edge until they clear; a chip that already clears
    // everything stays exactly where it was.
    for e in 0..ne {
        let (Some(pi), Some(l)) = (fixed[e], labels[e].clone()) else {
            continue;
        };
        let (cw, ch) = chip_size(&l.label);
        let chip = centred(l.x, l.y, cw, ch, 0.0);
        let others: Vec<BoxF> = placed
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != pi)
            .map(|(_, &b)| b)
            .collect();
        let markers = avoid_for(e, fuel);
        let clear_chip = centred(l.x, l.y, cw, ch, LABEL_CLEAR / 2.0);
        let clashes = obstacles
            .iter()
            .chain(&markers)
            .any(|&t| boxes_overlap(clear_chip, t))
            || others.iter().any(|&o| boxes_overlap(chip, o));
        let bends = own_bends(o, chart, e, &edge_pts[e]);
        let on_bend = bends.iter().any(|&t| boxes_overlap(clear_chip, t));
        if !clashes && !on_bend || edge_pts[e].len() < 2 {
            continue;
        }
        // A chip that clashes takes the best spot; one that covers only its own bend
        // moves only to a spot clear of everything, else stays where it is.
        let found = place_clear_of_bends(
            &edge_pts[e],
            cw,
            ch,
            &obstacles,
            &markers,
            &bends,
            &others,
            fuel,
        )
        .filter(|&p| clashes || fully_clear(p, cw, ch, &obstacles, &markers, &bends, &others));
        if let Some(p) = found {
            placed[pi] = centred(p.0, p.1, cw, ch, LABEL_CLEAR / 2.0);
            labels[e] = Some(EdgeLabelGeom {
                x: p.0,
                y: p.1,
                label: l.label,
            });
        }
    }

    for e in 0..ne {
        if labels[e].is_some() || edge_pts[e].len() < 2 {
            continue;
        }
        let Some(Some(l)) = m.edge_label.get(e) else {
            continue;
        };
        let (cw, ch) = chip_size(l);
        let markers = avoid_for(e, fuel);
        let bends = own_bends(o, chart, e, &edge_pts[e]);
        if let Some(p) = place_clear_of_bends(
            &edge_pts[e],
            cw,
            ch,
            &obstacles,
            &markers,
            &bends,
            &placed,
            fuel,
        ) {
            placed.push(centred(p.0, p.1, cw, ch, LABEL_CLEAR / 2.0));
            labels[e] = Some(EdgeLabelGeom {
                x: p.0,
                y: p.1,
                label: l.clone(),
            });
        }
    }

    // Translate so the drawing starts at the margin.
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    let mut grow = |b: BoxF| {
        x0 = min(x0, b.0);
        y0 = min(y0, b.1);
        x1 = max(x1, b.2);
        y1 = max(y1, b.3);
    };
    node_boxes.iter().for_each(|&b| grow(b));
    for pts in &edge_pts {
        for &(x, y) in pts {
            grow((x, y, x, y));
        }
    }
    for l in labels.iter().flatten() {
        let (cw, ch) = chip_size(&l.label);
        grow(centred(l.x, l.y, cw, ch, 0.0));
    }
    for c in &clusters {
        grow((c.x, c.y, c.x + c.w, c.y + c.h));
    }
    if x0 > x1 {
        (x0, y0, x1, y1) = (0.0, 0.0, 0.0, 0.0);
    }
    let (dx, dy) = (MARGIN - x0, MARGIN - y0);
    for n in nodes.iter_mut() {
        n.x += dx;
        n.y += dy;
    }
    for c in clusters.iter_mut() {
        c.x += dx;
        c.y += dy;
        c.label_x += dx;
        c.label_y += dy;
    }
    let back = &base.reversed;
    let edges: Vec<EdgeGeom> = edge_pts
        .into_iter()
        .zip(labels)
        .enumerate()
        .map(|(e, (pts, label))| EdgeGeom {
            points: pts
                .into_iter()
                .map(|(x, y)| Point::new(x + dx, y + dy))
                .collect(),
            label: label.map(|mut l| {
                l.x += dx;
                l.y += dy;
                l
            }),
            back: back.get(e).copied().unwrap_or(false),
            wrap: wrap_flag[e],
        })
        .collect();
    Ok(Geometry {
        width: x1 - x0 + 2.0 * MARGIN,
        height: y1 - y0 + 2.0 * MARGIN,
        direction: dir,
        nodes,
        edges,
        clusters,
        layers: Vec::new(),
        fuel_used: 0,
    })
}

fn fits(g: &Geometry, o: &Opts) -> bool {
    g.width <= o.target_width
}

fn aspect_ok(g: &Geometry, o: &Opts) -> bool {
    g.height <= o.max_aspect * g.width
}

/// Lower bound on the width of a `TB`/`BT` drawing with this layering, whatever the
/// order: per layer the node widths and the gaps `coords::separation` keeps between
/// neighbours, a dummy (one per edge passing through) having no width.
fn layering_width(base: &Base, m: &Meas, layer: &[usize]) -> f64 {
    let through = edges_through(base, layer);
    let mut real = vec![(0usize, 0.0f64); through.len()];
    for (&l, &(w, _)) in layer.iter().zip(&m.size) {
        real[l].0 += 1;
        real[l].1 += w;
    }
    let half = base.o.node_spacing / 2.0;
    let widest = real
        .iter()
        .zip(&through)
        .map(|(&(r, w), &d)| {
            let gaps = (r + d).saturating_sub(1) + r.saturating_sub(d + 1);
            w + half * gaps as f64
        })
        .fold(0.0, max);
    widest + 2.0 * MARGIN
}

/// Edges passing through each layer, one dummy each.
fn edges_through(base: &Base, layer: &[usize]) -> Vec<usize> {
    let nl = layer.iter().max().map_or(0, |&l| l + 1);
    let mut delta = vec![0isize; nl + 1];
    for &e in &base.normal {
        let Some((u, v)) = base.endpoints(e) else {
            continue;
        };
        if layer[v] > layer[u] + 1 {
            delta[layer[u] + 1] += 1;
            delta[layer[v]] -= 1;
        }
    }
    let mut open = 0isize;
    delta
        .iter()
        .take(nl)
        .map(|&d| {
            open += d;
            open.max(0) as usize
        })
        .collect()
}

/// Lower bound on the width of any drawing of `m`, in any direction: its widest node.
fn node_width_bound(m: &Meas) -> f64 {
    m.size.iter().map(|s| s.0).fold(0.0, max) + 2.0 * MARGIN
}

/// Lower bound on the dummies of the densest layer under any row split: a split only
/// pushes layers apart, so an edge passing through a layer still passes through its
/// first row.
fn passing_width(base: &Base, layer: &[usize]) -> f64 {
    let most = edges_through(base, layer).into_iter().max().unwrap_or(0);
    base.o.node_spacing / 2.0 * most.saturating_sub(1) as f64 + 2.0 * MARGIN
}

/// Whether a drawing at least `bound` wide is certainly wider than the target. The slack
/// absorbs rounding in the coordinate sums.
fn too_wide(bound: f64, o: &Opts) -> bool {
    bound > o.target_width + 1e-6
}

/// Whether no container-fit candidate of `m`, laid out in `dir` or derived from it,
/// can reach the target width.
fn hopeless(base: &Base, m: &Meas, layer: &[usize], dir: Direction) -> bool {
    let nodes = node_width_bound(m);
    let vertical = too_wide(max(nodes, passing_width(base, layer)), &base.o);
    let horizontal = too_wide(nodes, &base.o);
    let own = if dir.is_horizontal() {
        horizontal
    } else {
        vertical
    };
    // `auto` also tries the other direction.
    own && (!base.o.auto || (vertical && horizontal))
}

/// Container-fit attempts are skipped once the fuel left would not cover another
/// candidate of the size of the first one; a candidate that runs out of fuel is
/// dropped and ends the search.
struct Budget {
    unit: u64,
    done: bool,
}

impl Budget {
    fn attempt<T>(
        &mut self,
        fuel: &mut Fuel,
        f: impl FnOnce(&mut Fuel) -> Result<T, OutOfFuel>,
    ) -> Option<T> {
        if self.done || fuel.remaining() < self.unit {
            fuel.mark_short();
            self.done = true;
            return None;
        }
        match f(fuel) {
            Ok(v) => Some(v),
            Err(OutOfFuel) => {
                fuel.mark_short();
                self.done = true;
                None
            }
        }
    }
}

/// A laid-out candidate and what container fit needs to refine it.
struct Cand {
    geom: Geometry,
    lay: Layered,
    co: Coords,
    dir: Direction,
}

fn plain(
    base: &Base,
    m: &Meas,
    mut lay: Layered,
    dir: Direction,
    fuel: &mut Fuel,
) -> Result<Cand, OutOfFuel> {
    apply_extents(&mut lay, base, m, dir);
    let mut co = coordinates(base, m, &lay, dir, fuel)?;
    let zeros = vec![0usize; lay.g.layers.len()];
    let before = fuel.used();
    let mut geom = finish(base, m, &lay, dir, &co, &zeros, fuel)?;
    let unit = fuel.used() - before;
    if let Some((extra, groups)) = colliding_gap_space(base, m, &lay.g, &co, &geom, dir, fuel) {
        if !groups.is_empty() && fuel.remaining() < unit {
            fuel.mark_short();
        } else if !groups.is_empty() {
            let mut next = co.clone();
            next.label_groups = groups;
            let mut shift = 0.0;
            for (l, y) in next.y.iter_mut().enumerate() {
                *y += shift;
                shift += extra[l];
            }
            next.boxes = coords::cluster_boxes(
                &lay.g,
                &base.cl,
                &pads(m, dir, base.cl.len()),
                &next.x,
                &next.y,
            );
            // The optional repair is bounded by the first routing pass's work.
            let mut repair_fuel = Fuel::new(unit);
            let repaired = finish(base, m, &lay, dir, &next, &zeros, &mut repair_fuel);
            fuel.burn_optional(repair_fuel.used())?;
            if let Ok(repaired) = repaired {
                co = next;
                geom = repaired;
            }
        }
    }
    Ok(Cand { geom, lay, co, dir })
}

/// Adjacent-layer labels can converge at a shared target even when their midpoint
/// estimates are separate. Only gaps with colliding rendered chips grow.
fn colliding_gap_space(
    base: &Base,
    m: &Meas,
    g: &LGraph,
    co: &Coords,
    geom: &Geometry,
    dir: Direction,
    fuel: &mut Fuel,
) -> Option<(Vec<f64>, GapLabelGroups)> {
    fuel.burn_optional((g.chains.len() + g.layers.len()) as u64)
        .ok()?;
    let mut groups = vec![Vec::new(); g.layers.len()];
    for (ci, ch) in g.chains.iter().enumerate() {
        if ch.nodes.len() == 2 && m.edge_label[ch.edge].is_some() {
            groups[g.nodes[ch.nodes[0]].layer].push(ci);
        }
    }
    let mut extra = vec![0.0; g.layers.len()];
    let mut repaired_groups = Vec::new();
    for (gap, group) in groups.iter().enumerate().filter(|(_, g)| g.len() > 1) {
        let n = group.len() as u64;
        fuel.burn_optional(n * (n - 1) / 2 + n).ok()?;
        let bounds = |ci: usize| {
            geom.edges[g.chains[ci].edge].label.as_ref().map(|l| {
                let (w, h) = chip_size(&l.label);
                centred(l.x, l.y, w, h, 0.0)
            })
        };
        let mut colliding = vec![false; group.len()];
        for (i, &a) in group.iter().enumerate() {
            for (j, &b) in group.iter().enumerate().skip(i + 1) {
                if matches!((bounds(a), bounds(b)), (Some(a), Some(b)) if boxes_overlap(a, b)) {
                    colliding[i] = true;
                    colliding[j] = true;
                }
            }
        }
        if !colliding.iter().any(|&c| c) {
            continue;
        }
        let labels: LabelGroup = group
            .iter()
            .enumerate()
            .filter(|&(i, _)| colliding[i])
            .map(|(_, &ci)| {
                let (w, h) = chip_size(m.edge_label[g.chains[ci].edge].as_ref().unwrap());
                (ci, axes(dir, w, h).1)
            })
            .collect();
        let (up, down) = group_marker_room(base.chart, g, &labels);
        let need = labels
            .iter()
            .map(|&(_, t)| t + 2.0 * LABEL_CLEAR)
            .sum::<f64>()
            + up
            + down;
        let gap_size = co.y[gap + 1] - co.thick[gap + 1] / 2.0 - co.y[gap] - co.thick[gap] / 2.0;
        extra[gap] = max(need - gap_size, 0.0);
        repaired_groups.push((gap, labels));
    }
    Some((extra, repaired_groups))
}

/// Lower bound on the width of an `LR`/`RL` drawing wrapped into `parts`: the nodes of
/// the part that reaches furthest along the layer axis.
fn wrapped_width(m: &Meas, layer: &[usize], y: &[f64], parts: &[(usize, usize)]) -> f64 {
    let widest = parts
        .iter()
        .map(|&(a, b)| {
            let (mut lo, mut hi) = (f64::MAX, f64::MIN);
            for (&l, &(w, _)) in layer.iter().zip(&m.size) {
                if (a..b).contains(&l) {
                    lo = min(lo, y[l] - w / 2.0);
                    hi = max(hi, y[l] + w / 2.0);
                }
            }
            max(hi - lo, 0.0)
        })
        .fold(0.0, max);
    widest + 2.0 * MARGIN
}

/// Step 2 (`LR`/`RL`): wrap the layer sequence while the drawing is too wide and the
/// aspect ratio allows. Only a wrap that fits is returned; a partial wrap is dropped.
fn wrap_layers(
    base: &Base,
    m: &Meas,
    c: &Cand,
    budget: &mut Budget,
    fuel: &mut Fuel,
) -> Option<Geometry> {
    let g = &c.lay.g;
    let nl = g.layers.len();
    let start: Vec<f64> = (0..nl).map(|l| c.co.y[l] - c.co.thick[l] / 2.0).collect();
    let end: Vec<f64> = (0..nl).map(|l| c.co.y[l] + c.co.thick[l] / 2.0).collect();
    let mut crossing = vec![0usize; nl];
    for (s, layer) in g.layers.iter().enumerate() {
        crossing[s] = layer.iter().map(|&v| g.up[v].len()).sum();
    }
    let mut blocked = vec![false; nl];
    let mut hi = vec![0usize; base.cl.len()];
    for v in &g.nodes {
        for cc in base.cl.chain(v.cluster) {
            hi[cc] = hi[cc].max(v.layer);
        }
    }
    for (cc, lo) in c.lay.cluster_lo.iter().enumerate() {
        if let Some(lo) = *lo {
            for b in blocked.iter_mut().take(hi[cc] + 1).skip(lo + 1) {
                *b = true;
            }
        }
    }
    // Splits the part that is longest along the layer axis.
    let split = |parts: &[(usize, usize)]| -> Option<Vec<(usize, usize)>> {
        let (i, &(a, b)) = parts.iter().enumerate().max_by(|x, y| {
            cmp_f(
                end[x.1 .1 - 1] - start[x.1 .0],
                end[y.1 .1 - 1] - start[y.1 .0],
            )
            .then(y.0.cmp(&x.0))
        })?;
        let s = fit::wrap_split(a, b, &start, &end, &crossing, &blocked)?;
        let mut next = parts.to_vec();
        next[i] = (a, s);
        next.insert(i + 1, (s, b));
        Some(next)
    };
    // Parts only shorten, so when the last partition is too long none can fit.
    let mut last = vec![(0, nl)];
    for _ in 0..MAX_FIT_ROUNDS {
        let Some(next) = split(&last) else { break };
        last = next;
    }
    if too_wide(wrapped_width(m, &c.lay.layer, &c.co.y, &last), &base.o) {
        return None;
    }
    let mut parts: Vec<(usize, usize)> = vec![(0, nl)];
    for _ in 0..MAX_FIT_ROUNDS {
        let next = split(&parts)?;
        let mut part_of = vec![0usize; nl];
        for (p, &(a, b)) in next.iter().enumerate() {
            for po in part_of.iter_mut().take(b).skip(a) {
                *po = p;
            }
        }
        let geom = budget.attempt(fuel, |f| finish(base, m, &c.lay, c.dir, &c.co, &part_of, f))?;
        if !aspect_ok(&geom, &base.o) {
            break;
        }
        if fits(&geom, &base.o) {
            return Some(geom);
        }
        parts = next;
    }
    None
}

/// Step 3 (`TB`/`BT`): split every layer wider than the target into sub-rows, each
/// row a pseudo-layer below the previous one so edges keep pointing down. Round `i`
/// splits a layer of width `w` into `ceil(w / target) + i` rows of the original
/// candidate; the first round that fits wins, and a round beyond `max_aspect` ends the
/// search. When no round fits, the unsplit candidate stands.
fn split_layers(base: &Base, m: &Meas, c: Cand, budget: &mut Budget, fuel: &mut Fuel) -> Cand {
    if too_wide(passing_width(base, &c.lay.layer), &base.o) {
        return c;
    }
    let inner = base.o.target_width - 2.0 * MARGIN;
    let g = &c.lay.g;
    let wide: Vec<(usize, f64)> = g
        .layers
        .iter()
        .enumerate()
        .filter_map(|(l, layer)| {
            // A layer's width includes the boxes of the clusters around its nodes.
            let (mut lo, mut hi) = (f64::MAX, f64::MIN);
            for &v in layer {
                lo = min(lo, c.co.x[v] - g.nodes[v].left);
                hi = max(hi, c.co.x[v] + g.nodes[v].right);
                for cc in base.cl.chain(g.nodes[v].cluster) {
                    if let Some(Some(b)) = c.co.boxes.get(cc) {
                        lo = min(lo, b.x0);
                        hi = max(hi, b.x1);
                    }
                }
            }
            (hi - lo > inner).then_some((l, hi - lo))
        })
        .collect();
    let prev_x: Vec<f64> = g.real.iter().map(|&v| c.co.x[v]).collect();
    let mut narrowest_w = c.geom.width;
    let splits_for = |round: usize| -> Vec<(usize, Vec<Vec<usize>>)> {
        wide.iter()
            .filter_map(|&(l, w)| {
                let need = if inner > 1.0 {
                    crate::math::ceil(w / inner)
                } else {
                    f64::MAX
                };
                // Saturating float-to-int conversion; layer_rows caps it at the node count.
                let rows = (need as usize).saturating_add(round).max(2);
                fit::layer_rows(g, l, &c.co.x, rows).map(|r| (l, r))
            })
            .collect()
    };
    // No round after the last one that could fit can be returned.
    let Some(last) = (0..MAX_FIT_ROUNDS).rev().find(|&round| {
        let new_layer = fit::apply_splits(&c.lay.layer, &splits_for(round));
        !too_wide(layering_width(base, m, &new_layer), &base.o)
    }) else {
        return c;
    };
    for round in 0..=last {
        let splits = splits_for(round);
        if splits.is_empty() {
            break;
        }
        let new_layer = fit::apply_splits(&c.lay.layer, &splits);
        // Every moved row starts its initial order under row 0 (its keys shifted by
        // the distance between the rows' first nodes), so the dummies of edges into
        // lower rows interleave with row 0 instead of widening it to one side.
        let mut key_x = prev_x.clone();
        for (l, rows) in &splits {
            let row0 = g.layers[*l].iter().find_map(|&v| match g.nodes[v].kind {
                Kind::Real(m) => Some(m),
                _ => None,
            });
            let Some(x0) = row0.and_then(|m| prev_x.get(m).copied()) else {
                continue;
            };
            for (i, row) in rows.iter().enumerate() {
                let Some(first) = row.first().and_then(|&m| prev_x.get(m).copied()) else {
                    continue;
                };
                // Row i + 1 sorts just after row i at equal offsets.
                let tie = 1e-3 * (i + 1) as f64;
                for &m in row {
                    if let (Some(k), Some(&xm)) = (key_x.get_mut(m), prev_x.get(m)) {
                        *k = x0 + (xm - first) + tie;
                    }
                }
            }
        }
        let attempt = budget.attempt(fuel, |f| {
            let Ok(mut lay) = build_layered(base, m, c.dir, &new_layer) else {
                return Ok(None);
            };
            let keys = keys_from(&lay.g, &base.cl, &key_x, DummyKey::Lower);
            order_layers(base, &mut lay, &keys, false, f)?;
            plain(base, m, lay, c.dir, f).map(Some)
        });
        let Some(Some(next)) = attempt else { break };
        if !aspect_ok(&next.geom, &base.o) {
            break;
        }
        // More rows only help while they make the drawing narrower.
        if next.geom.width >= narrowest_w {
            break;
        }
        if fits(&next.geom, &base.o) {
            return next;
        }
        narrowest_w = next.geom.width;
    }
    c
}

/// Steps 1–3 of container fit for one measurement.
fn fit_steps(base: &Base, m: &Meas, first: Cand, budget: &mut Budget, fuel: &mut Fuel) -> Cand {
    if fits(&first.geom, &base.o) {
        return first;
    }
    let mut best = first;
    if base.o.auto {
        let other = if best.dir.is_horizontal() {
            Direction::TB
        } else {
            Direction::LR
        };
        // A candidate that is neither narrower nor fits changes nothing.
        let useless = !other.is_horizontal() && {
            let bound = layering_width(base, m, &best.lay.layer);
            too_wide(bound, &base.o) && bound > best.geom.width + 1e-6
        };
        let tried = (!useless)
            .then(|| best.lay.clone())
            .and_then(|lay| budget.attempt(fuel, |f| plain(base, m, lay, other, f)));
        if let Some(c) = tried {
            if fits(&c.geom, &base.o) {
                return c;
            }
            if c.geom.width < best.geom.width {
                best = c;
            }
        }
    }
    if best.dir.is_horizontal() {
        if let Some(geom) = wrap_layers(base, m, &best, budget, fuel) {
            best.geom = geom;
        }
        best
    } else {
        split_layers(base, m, best, budget, fuel)
    }
}

/// Stable layout: survivors and the `I020`/`I021`/`I022` diagnostics
/// (specs/layout.md#stable-layout).
fn read_hint(
    chart: &Flowchart,
    parsed: Option<&ParsedHint>,
    layer: &[usize],
    diags: &mut Diagnostics,
    stats: Option<&mut HintStats>,
) -> Option<(Vec<Option<usize>>, Direction)> {
    let Ok(h) = parsed? else {
        if let Some(s) = stats {
            s.malformed = true;
            return None;
        }
        diags.emit(
            Severity::Info,
            "I022",
            Span::default(),
            "layout hint is malformed, of an unknown version, or too large; laid out afresh",
        );
        return None;
    };
    let ranks: Vec<Option<usize>> = chart
        .nodes
        .iter()
        .enumerate()
        .map(|(v, node)| {
            h.place
                .get(&node.id)
                .filter(|&&(l, _)| Some(&l) == layer.get(v))
                .map(|&(_, i)| i)
        })
        .collect();
    let n = chart.nodes.len();
    let survivors = ranks.iter().filter(|r| r.is_some()).count();
    if let Some(s) = stats {
        s.nodes += n;
        s.survivors += survivors;
        return (survivors * 2 >= n).then_some((ranks, h.direction));
    }
    if survivors * 2 < n {
        diags.emit(
            Severity::Info,
            "I020",
            Span::default(),
            format!(
                "layout hint discarded: {} of {} nodes survive, fewer than half",
                survivors, n
            ),
        );
        return None;
    }
    if survivors < n {
        diags.emit(
            Severity::Info,
            "I021",
            Span::default(),
            format!(
                "layout hint partial: {} of {} nodes treated as new",
                n - survivors,
                n
            ),
        );
    }
    Some((ranks, h.direction))
}

/// The layout hint, parsed once per render: `Err` when it is malformed, of an unknown
/// version, too large, or costs more fuel than is left.
type ParsedHint = Result<hint::Hint, ()>;

/// Parses `opts.hint`, charging one optional fuel unit per byte before parsing
/// (specs/security.md#resource-bounds). A hint the fuel cannot cover is dropped.
fn parse_hint(opts: &RenderOptions, fuel: &mut Fuel) -> Option<ParsedHint> {
    let text = opts.hint.as_deref()?;
    let cost = u64::try_from(text.len()).unwrap_or(u64::MAX);
    if fuel.burn_optional(cost).is_err() {
        return Some(Err(()));
    }
    let lim = opts.limits;
    Some(hint::parse(text, lim.nodes, lim.layers, lim.input_bytes).ok_or(()))
}

/// Whether every layer of `g` holds its real nodes exactly at their hint ranks.
fn reproduces_hint(g: &LGraph, ranks: &[Option<usize>]) -> bool {
    g.layers.iter().all(|l| {
        l.iter()
            .filter_map(|&v| match g.nodes[v].kind {
                Kind::Real(m) => Some(m),
                _ => None,
            })
            .enumerate()
            .all(|(i, m)| ranks.get(m).copied().flatten() == Some(i))
    })
}

/// Hint survival summed over the components of a packed layout; the diagnostics are
/// emitted once for the whole diagram.
#[derive(Default)]
struct HintStats {
    malformed: bool,
    nodes: usize,
    survivors: usize,
}

pub(super) fn check_limits(chart: &Flowchart, opts: &RenderOptions) -> Result<(), LayoutError> {
    if chart.nodes.len() > opts.limits.nodes {
        return Err(LayoutError::TooLarge { what: "nodes" });
    }
    if chart.edges.len() > opts.limits.edges {
        return Err(LayoutError::TooLarge { what: "edges" });
    }
    Ok(())
}

pub fn run(
    chart: &Flowchart,
    opts: &RenderOptions,
    fuel: &mut Fuel,
    diags: &mut Diagnostics,
) -> Result<Geometry, LayoutError> {
    check_limits(chart, opts)?;
    let parsed = parse_hint(opts, fuel);
    match pack::components(chart) {
        Some(comps) => run_packed(chart, opts, parsed.as_ref(), &comps, fuel, diags),
        None => run_one(chart, opts, parsed.as_ref(), fuel, diags, None),
    }
}

/// Component packing: every component is laid out on its own (container fit included)
/// and the drawings are packed. With `direction: auto` both directions are packed and
/// step 1 of container fit chooses between them.
fn run_packed(
    chart: &Flowchart,
    opts: &RenderOptions,
    parsed: Option<&ParsedHint>,
    comps: &[pack::Component],
    fuel: &mut Fuel,
    diags: &mut Diagnostics,
) -> Result<Geometry, LayoutError> {
    let o = Opts::new(opts);
    let hint_dir = parsed.and_then(|h| h.as_ref().ok()).map(|h| h.direction);
    let first_dir = match hint_dir {
        Some(d) if o.auto => d,
        _ => chart.direction,
    };
    let classes = ClassIndex::new(&chart.class_defs);
    let lay_out = |dir: Direction,
                   fit_components: bool,
                   fuel: &mut Fuel,
                   diags: &mut Diagnostics|
     -> Result<(Geometry, HintStats), LayoutError> {
        let mut stats = HintStats::default();
        let mut geoms = Vec::with_capacity(comps.len());
        let sub_opts = RenderOptions {
            direction: DirectionOption::FromSource,
            target_width: if fit_components {
                o.target_width
            } else {
                f64::INFINITY
            },
            ..opts.clone()
        };
        for c in comps {
            let sub = pack::sub_chart(chart, &classes, c, dir);
            geoms.push(run_one(
                &sub,
                &sub_opts,
                parsed,
                fuel,
                diags,
                Some(&mut stats),
            )?);
        }
        let pads: Vec<pack::Pad> = comps
            .iter()
            .zip(&geoms)
            .map(|(c, g)| reserve_pad(chart, c, g, dir))
            .collect();
        let g = pack::merge(
            chart,
            comps,
            &geoms,
            &pads,
            dir,
            pack::Spacing {
                target_width: o.target_width,
                node: o.node_spacing,
                rank: o.rank_spacing,
            },
        );
        Ok((g, stats))
    };
    let (mut geom, mut stats) = lay_out(first_dir, !o.auto, fuel, diags)?;
    if o.auto && !fits(&geom, &o) {
        let other = if first_dir.is_horizontal() {
            Direction::TB
        } else {
            Direction::LR
        };
        let mut scratch = Diagnostics::new(false);
        if let Ok((g, s)) = lay_out(other, false, fuel, &mut scratch) {
            if fits(&g, &o) || g.width < geom.width {
                (geom, stats) = (g, s);
            }
        }
        if !fits(&geom, &o) {
            if let Ok((g, s)) = lay_out(geom.direction, true, fuel, &mut scratch) {
                if fits(&g, &o) {
                    (geom, stats) = (g, s);
                }
            }
        }
    }
    if stats.malformed {
        diags.emit(
            Severity::Info,
            "I022",
            Span::default(),
            "layout hint is malformed, of an unknown version, or too large; laid out afresh",
        );
    } else if opts.hint.is_some() {
        let (n, survivors) = (stats.nodes, stats.survivors);
        if survivors * 2 < n {
            diags.emit(
                Severity::Info,
                "I020",
                Span::default(),
                format!(
                    "layout hint discarded: {} of {} nodes survive, fewer than half",
                    survivors, n
                ),
            );
        } else if survivors < n {
            diags.emit(
                Severity::Info,
                "I021",
                Span::default(),
                format!(
                    "layout hint partial: {} of {} nodes treated as new",
                    n - survivors,
                    n
                ),
            );
        }
    }
    geom.fuel_used = fuel.used();
    Ok(geom)
}

/// The room a component reserved beyond what it drew, on each screen side.
///
/// [`node_extent`] grows a node's extent by its [`Reserve`], so the room is free of every
/// other node, cluster and edge — but nothing is drawn in it, and the drawing is
/// translated from what it draws, which trims the reserve at the edge of the component.
/// Packing the trimmed box would let the next component sit in room a note is about to
/// take, so the reserve is packed as part of the component
/// (specs/state.md#what-the-lowering-guarantees). A flowchart reserves nothing and pads
/// by zero, which packs exactly the drawn boxes.
fn reserve_pad(chart: &Flowchart, c: &pack::Component, g: &Geometry, dir: Direction) -> pack::Pad {
    let reserved: Vec<(usize, Reserve)> = c
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(i, &v)| {
            let r = chart.nodes.get(v)?.reserve;
            (r != Reserve::default()).then_some((i, r))
        })
        .collect();
    if reserved.is_empty() {
        return pack::Pad::default();
    }
    let horizontal = dir.is_horizontal();
    // Self-loops sit on the `after` side of the order axis and an `after` note starts
    // beyond them, so the room there runs from the far edge of the loop, not the node.
    let mut reach = vec![f64::MIN; c.nodes.len()];
    for (i, &e) in c.edges.iter().enumerate() {
        let Some(edge) = chart.edges.get(e).filter(|x| x.from == x.to) else {
            continue;
        };
        let (Ok(k), Some(eg)) = (c.nodes.binary_search(&edge.from), g.edges.get(i)) else {
            continue;
        };
        let Some(slot) = reach.get_mut(k) else {
            continue;
        };
        for p in &eg.points {
            *slot = max(*slot, if horizontal { p.y } else { p.x });
        }
        if let Some(l) = &eg.label {
            let (cw, ch) = chip_size(&l.label);
            *slot = max(
                *slot,
                if horizontal {
                    l.y + ch / 2.0
                } else {
                    l.x + cw / 2.0
                },
            );
        }
    }
    let (mut lo_o, mut hi_o) = (f64::MAX, f64::MIN);
    let (mut lo_l, mut hi_l) = (f64::MAX, f64::MIN);
    for (i, r) in reserved {
        let Some(n) = g.nodes.get(i) else { continue };
        let (o_c, o_half, l_c, l_half) = if horizontal {
            (n.y, n.h / 2.0, n.x, n.w / 2.0)
        } else {
            (n.x, n.w / 2.0, n.y, n.h / 2.0)
        };
        let far = max(o_c + o_half, reach.get(i).copied().unwrap_or(f64::MIN));
        lo_o = min(lo_o, o_c - o_half - max(finite_or(r.before, 0.0), 0.0));
        hi_o = max(hi_o, far + max(finite_or(r.after, 0.0), 0.0));
        let half = max(l_half, max(finite_or(r.thick, 0.0), 0.0) / 2.0);
        lo_l = min(lo_l, l_c - half);
        hi_l = max(hi_l, l_c + half);
    }
    let ((lo_x, hi_x), (lo_y, hi_y)) = if horizontal {
        ((lo_l, hi_l), (lo_o, hi_o))
    } else {
        ((lo_o, hi_o), (lo_l, hi_l))
    };
    pack::Pad {
        left: max(MARGIN - lo_x, 0.0),
        top: max(MARGIN - lo_y, 0.0),
        right: max(hi_x - (g.width - MARGIN), 0.0),
        bottom: max(hi_y - (g.height - MARGIN), 0.0),
    }
}

/// Phases 1–7 and container fit for one connected drawing.
fn run_one(
    chart: &Flowchart,
    opts: &RenderOptions,
    parsed: Option<&ParsedHint>,
    fuel: &mut Fuel,
    diags: &mut Diagnostics,
    stats: Option<&mut HintStats>,
) -> Result<Geometry, LayoutError> {
    let lim = opts.limits;
    let o = Opts::new(opts);
    let n = chart.nodes.len();
    fuel.burn(measure_cost(label_texts(chart)))
        .map_err(too_large_fuel)?;
    let meas = measure_all(chart, &o, o.wrap_width, diags);

    // Phase 1: cycle removal over the edges between distinct, valid nodes.
    let mut normal: Vec<usize> = Vec::new();
    let mut loops: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (e, edge) in chart.edges.iter().enumerate() {
        if edge.from >= n || edge.to >= n {
            continue;
        }
        if edge.from == edge.to {
            loops[edge.from].push(e);
        } else {
            normal.push(e);
        }
    }
    let pairs: Vec<(usize, usize)> = normal
        .iter()
        .map(|&e| (chart.edges[e].from, chart.edges[e].to))
        .collect();
    let info = acyclic::remove_cycles(n, &pairs, fuel).map_err(too_large_fuel)?;
    let mut reversed = vec![false; chart.edges.len()];
    for (k, &e) in normal.iter().enumerate() {
        reversed[e] = info.reversed.get(k).copied().unwrap_or(false);
    }

    // Phase 2: longest-path layering honouring `min_len`, sources sunk to their successors.
    let cap = lim.layers.saturating_add(1);
    let lp_edges: Vec<(usize, usize, usize)> = normal
        .iter()
        .map(|&e| {
            let edge = &chart.edges[e];
            let len = usize::try_from(edge.min_len).unwrap_or(cap).clamp(1, cap);
            if reversed[e] {
                (edge.to, edge.from, len)
            } else {
                (edge.from, edge.to, len)
            }
        })
        .collect();
    let cl = Clusters::from_chart(chart);
    let mut layer = layering::longest_path(n, &lp_edges, fuel).map_err(too_large_fuel)?;
    layering::sink_sources(n, &lp_edges, &cl, &mut layer);
    if layer.iter().any(|&l| l >= lim.layers) {
        return Err(LayoutError::TooLarge { what: "layers" });
    }

    let hinted = read_hint(chart, parsed, &layer, diags, stats);
    let base_dir = match (&hinted, o.auto) {
        (Some((_, d)), true) => *d,
        _ => chart.direction,
    };
    // A cluster nested past the layout's own depth is drawn at the top level, outside
    // the cluster it named. Say so rather than draw a truncated hierarchy as a correct
    // one (specs/architecture.md#boundaries).
    if let Some(&i) = cl.too_deep.first() {
        let n = cl.too_deep.len();
        let span = chart.subgraphs.get(i).map(|s| s.span).unwrap_or_default();
        diags.emit(
            Severity::Error,
            "E010",
            span,
            alloc::format!(
                "{n} cluster(s) nest deeper than {}; they are drawn at the top level",
                lgraph::MAX_CLUSTER_DEPTH
            ),
        );
    }
    let mut base = Base {
        chart,
        o,
        cl,
        reversed,
        normal,
        loops,
        rank: info.rank.clone(),
        stable_rank: hinted.map(|(r, _)| r),
        max_nodes: lim.layered_nodes,
        max_layers: lim.layers,
    };

    // Phase 3, from a depth-first order of the dominator tree.
    let mut lay = build_layered(&base, &meas, base_dir, &layer).map_err(too_large_build)?;
    let dfs: Vec<f64> = info.dfs_key.iter().map(|&k| k as f64).collect();
    let keys = keys_from(&lay.g, &base.cl, &dfs, DummyKey::Lerp);
    let every_node_survives = base
        .stable_rank
        .as_ref()
        .is_some_and(|r| r.iter().all(Option::is_some));
    if every_node_survives {
        // The hint records real-node order only. When the fresh order already
        // reproduces it, the hint adds nothing and the unhinted layout (dummies and
        // container fit included) is kept, so re-rendering in place is byte-stable.
        let ranks = base.stable_rank.take();
        let mut fresh = lay.clone();
        order_layers(&base, &mut fresh, &keys, true, fuel).map_err(too_large_fuel)?;
        if reproduces_hint(&fresh.g, ranks.as_deref().unwrap_or(&[])) {
            lay = fresh;
        } else {
            base.stable_rank = ranks;
            order_layers(&base, &mut lay, &keys, true, fuel).map_err(too_large_fuel)?;
        }
    } else {
        order_layers(&base, &mut lay, &keys, true, fuel).map_err(too_large_fuel)?;
    }
    let hint_layers: Vec<Vec<usize>> = lay
        .g
        .layers
        .iter()
        .map(|l| {
            l.iter()
                .filter_map(|&v| match lay.g.nodes[v].kind {
                    Kind::Real(m) => Some(m),
                    _ => None,
                })
                .collect()
        })
        .collect();

    // Phases 4–7 (mandatory), then container fit (phase 5) by trying alternatives.
    let before = fuel.used();
    let first = plain(&base, &meas, lay, base_dir, fuel).map_err(too_large_fuel)?;
    let mut budget = Budget {
        unit: fuel.used() - before,
        done: false,
    };
    let chosen = if fits(&first.geom, &base.o) {
        first
    } else {
        let lay0 = first.lay.clone();
        let fitted = fit_steps(&base, &meas, first, &mut budget, fuel);
        if fits(&fitted.geom, &base.o) {
            fitted
        } else {
            reduce_wrap(&base, &meas, lay0, base_dir, &mut budget, fuel).unwrap_or(fitted)
        }
    };
    let mut geom = chosen.geom;
    geom.layers = hint_layers;
    geom.fuel_used = fuel.used();
    Ok(geom)
}

/// Step 4: re-measure with a narrower wrap width (20 px steps, down to 120 px) and run
/// steps 1–3 again; the first candidate that fits wins.
fn reduce_wrap(
    base: &Base,
    m0: &Meas,
    lay: Layered,
    dir: Direction,
    budget: &mut Budget,
    fuel: &mut Fuel,
) -> Option<Cand> {
    let mut wrap = base.o.wrap_width;
    let mut prev = m0.clone();
    let mut scratch = Diagnostics::new(false);
    for _ in 0..MAX_FIT_ROUNDS {
        let widest = prev.widest_label();
        // Wrapping at a width no label reaches changes nothing: jump to the first step
        // below the widest label.
        let mut next = wrap - WRAP_STEP_PX;
        while next >= widest && next >= MIN_WRAP_WIDTH {
            next -= WRAP_STEP_PX;
        }
        if next < MIN_WRAP_WIDTH {
            return None;
        }
        wrap = next;
        let m = remeasure(base.chart, &base.o, &prev, wrap, &mut scratch, fuel).ok()?;
        if m == prev {
            continue;
        }
        if hopeless(base, &m, &lay.layer, dir) {
            prev = m;
            continue;
        }
        let lay = lay.clone();
        let c = budget.attempt(fuel, |f| plain(base, &m, lay, dir, f))?;
        let c = fit_steps(base, &m, c, budget, fuel);
        if fits(&c.geom, &base.o) {
            return Some(c);
        }
        prev = m;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hostile_options_are_bounded() {
        let o = Opts::new(&RenderOptions {
            node_spacing: f64::NAN,
            rank_spacing: -5.0,
            max_aspect: f64::NAN,
            font_size: 0.0,
            wrap_width: f64::INFINITY,
            target_width: f64::NAN,
            ..RenderOptions::default()
        });
        assert_eq!(o.node_spacing, 24.0);
        assert_eq!(o.rank_spacing, 0.0);
        assert_eq!(o.max_aspect, 1.6);
        assert_eq!(o.font_size, 1.0);
        assert_eq!(o.wrap_width, 100_000.0);
        assert_eq!(o.target_width, 720.0);
    }

    #[test]
    fn box_index_answers_like_a_scan() {
        let mut state = 9u64;
        let mut next = move |m: u64| {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            ((state >> 33) % m) as f64
        };
        let area = (0.0, 0.0, 500.0, 300.0);
        let boxes: Vec<BoxF> = (0..200)
            .map(|_| {
                let (x, y) = (next(600) - 50.0, next(400) - 50.0);
                (x, y, x + next(60), y + next(200))
            })
            .collect();
        let mut index = BoxIndex::new(&boxes, area, (40.0, 20.0));
        index.build();
        let tests = Cell::new(0);
        for _ in 0..5_000 {
            let (x, y) = (next(700) - 100.0, next(500) - 100.0);
            let q = (x, y, x + next(40), y + next(20));
            let scan = boxes.iter().any(|&b| boxes_overlap(b, q));
            assert_eq!(index.hits(q, &tests), scan, "{:?}", q);
        }
    }

    #[test]
    fn label_moves_along_the_edge_off_a_node() {
        // A vertical edge from y = 0 to 100 whose midpoint is covered by a node.
        let pts = [(0.0, 0.0), (0.0, 100.0)];
        let node = (-20.0, 40.0, 20.0, 60.0);
        let mut fuel = Fuel::new(1_000_000);
        let (x, y) = place_label(&pts, 10.0, 10.0, &[node], &[], &[], &mut fuel).unwrap();
        assert_eq!(x, 0.0);
        assert!(!boxes_overlap(
            centred(x, y, 10.0, 10.0, LABEL_CLEAR / 2.0),
            node
        ));
        // Without fuel the midpoint is used.
        let mut empty = Fuel::new(0);
        assert_eq!(
            place_label(&pts, 10.0, 10.0, &[node], &[], &[], &mut empty),
            Some((0.0, 50.0))
        );
    }

    #[test]
    fn keys_interpolate_along_chains() {
        use super::super::lgraph::build;
        let real = [Extent::default(); 2];
        let edges = [EdgeIn {
            edge: 0,
            upper: 0,
            lower: 1,
            reversed: false,
            label: None,
        }];
        let g = build(&BuildIn {
            real: &real,
            layer: &[0, 4],
            edges: &edges,
            clusters: &Clusters::default(),
            titles: &[],
            empty_size: &[],
            max_nodes: 100,
            max_layers: 100,
        })
        .unwrap();
        let keys = keys_from(&g, &Clusters::default(), &[0.0, 8.0], DummyKey::Lerp);
        let chain: Vec<f64> = g.chains[0].nodes.iter().map(|&v| keys[v]).collect();
        assert_eq!(chain, vec![0.0, 2.0, 4.0, 6.0, 8.0]);
        let keys = keys_from(&g, &Clusters::default(), &[0.0, 8.0], DummyKey::Lower);
        let chain: Vec<f64> = g.chains[0].nodes.iter().map(|&v| keys[v]).collect();
        assert_eq!(chain, vec![0.0, 8.0, 8.0, 8.0, 8.0]);
    }
}
