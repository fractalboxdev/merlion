//! Flow routing through the gutters (specs/architecture-map.md#flows).
//!
//! The lattice's lines are every gutter's midline plus a line through each port. A flow
//! is a cheapest path over the lattice's nodes by Dijkstra's algorithm, where a node or
//! a segment is open unless it lies inside an item, a title or a zone that holds neither
//! end; a path costs its length plus [`BEND`] per turn, and ties break by node index
//! then direction, so every route is a pure function of the geometry. Segments that two
//! flows share on one line then move apart onto parallel tracks [`TRACK`] px apart, in
//! flow order. The routes also report, per gutter, the width its tracks, arrowheads,
//! labels and badges need, so layout can widen it and route again.

use alloc::collections::{BTreeMap, BinaryHeap};
use alloc::vec::Vec;
use core::cmp::Reverse;

use super::layout::{Geometry, GutterKey, Rect, Side, Widths, STEP_R};
use super::spec::{Around, End, Member, Spec, ZoneStyle};
use crate::fuel::{Fuel, OutOfFuel};
use crate::geometry::Point;
use crate::math::{max, min};
use crate::text::LabelLayout;

/// Parallel tracks on one line are this far apart.
pub const TRACK: f64 = 4.0;
/// The room a track keeps from each side of its gutter.
pub const TRACK_CLEAR: f64 = 4.0;
/// The narrowest gutter an arrowhead ends in: the 10 px head and room to turn.
pub const FLOW_GAP: f64 = 28.0;
/// The cost of one turn, in px of length.
pub const BEND: f64 = 32.0;
/// Two ports' facing sides share a straight run when they overlap by at least this.
pub const MIN_OVERLAP: f64 = 8.0;
/// Room between a flow's step badge and its label chip.
pub const BADGE_GAP: f64 = 3.0;
/// Costs are whole multiples of 1/16 px.
const UNIT: f64 = 16.0;
const EPS: f64 = 1e-6;
const NONE: u32 = u32::MAX;

/// Directions: east, south, west, north.
const DX: [isize; 4] = [1, 0, -1, 0];
const DY: [isize; 4] = [0, 1, 0, -1];

fn outward(side: Side) -> usize {
    match side {
        Side::Right => 0,
        Side::Bottom => 1,
        Side::Left => 2,
        Side::Top => 3,
    }
}

fn opposite(d: usize) -> usize {
    (d + 2) % 4
}

/// A flow end: the side it attaches to and the point on it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Port {
    pub side: Side,
    pub x: f64,
    pub y: f64,
}

/// A label chip centred on (`x`, `y`).
#[derive(Clone, Debug, PartialEq)]
pub struct LabelAt {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub label: LabelLayout,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FlowGeom {
    pub points: Vec<Point>,
    pub label: Option<LabelAt>,
    /// The step badge's centre.
    pub step: Option<Point>,
    /// The flow fell back to a direct path: the lattice had no open route.
    pub fallback: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Routes {
    pub flows: Vec<FlowGeom>,
    /// Per gutter, the width the routes need.
    pub needs: Widths,
}

/// The rect a flow end attaches to.
pub fn end_rect(geom: &Geometry, end: End) -> Rect {
    match end {
        End::Item(i) => geom.items[i].rect,
        End::Zone(z) => geom.zones[z].rect,
        End::Column(c) => geom.column_rect(c),
    }
}

/// The ports of a flow from `a` to `b`: the midpoints of the sides that face each other,
/// left and right when one rect is wholly beside the other, else top and bottom. When
/// the facing sides overlap by [`MIN_OVERLAP`] or more, both ports sit at the middle of
/// the overlap, so the flow is straight.
pub fn ports(a: Rect, b: Rect, around: Option<Around>) -> (Port, Port) {
    if let Some(side) = around {
        let s = match side {
            Around::Top => Side::Top,
            Around::Bottom => Side::Bottom,
        };
        let y = |r: Rect| if s == Side::Top { r.y } else { r.b() };
        return (
            Port {
                side: s,
                x: a.cx(),
                y: y(a),
            },
            Port {
                side: s,
                x: b.cx(),
                y: y(b),
            },
        );
    }
    let mid = |a0: f64, a1: f64, b0: f64, b1: f64| -> Option<f64> {
        let (lo, hi) = (max(a0, b0), min(a1, b1));
        (hi - lo >= MIN_OVERLAP).then_some((lo + hi) / 2.0)
    };
    let (sa, sb) = if b.x >= a.r() {
        (Side::Right, Side::Left)
    } else if a.x >= b.r() {
        (Side::Left, Side::Right)
    } else if b.y >= a.b() {
        (Side::Bottom, Side::Top)
    } else if a.y >= b.b() {
        (Side::Top, Side::Bottom)
    } else {
        // Overlapping rects (the reader refuses nesting); face along the larger offset.
        let (dx, dy) = (b.cx() - a.cx(), b.cy() - a.cy());
        if dx.abs() >= dy.abs() {
            if dx >= 0.0 {
                (Side::Right, Side::Left)
            } else {
                (Side::Left, Side::Right)
            }
        } else if dy >= 0.0 {
            (Side::Bottom, Side::Top)
        } else {
            (Side::Top, Side::Bottom)
        }
    };
    let at = |r: Rect, s: Side, along: f64| match s {
        Side::Left => Port {
            side: s,
            x: r.x,
            y: along,
        },
        Side::Right => Port {
            side: s,
            x: r.r(),
            y: along,
        },
        Side::Top => Port {
            side: s,
            x: along,
            y: r.y,
        },
        Side::Bottom => Port {
            side: s,
            x: along,
            y: r.b(),
        },
    };
    if matches!(sa, Side::Left | Side::Right) {
        let m = mid(a.y, a.b(), b.y, b.b());
        (
            at(a, sa, m.unwrap_or(a.cy())),
            at(b, sb, m.unwrap_or(b.cy())),
        )
    } else {
        let m = mid(a.x, a.r(), b.x, b.r());
        (
            at(a, sa, m.unwrap_or(a.cx())),
            at(b, sb, m.unwrap_or(b.cx())),
        )
    }
}

/// One lattice line: its coordinate and the gutter whose midline it is.
#[derive(Clone, Copy, Debug)]
struct Line {
    pos: f64,
    gutter: Option<GutterKey>,
}

fn lines(mut v: Vec<Line>) -> Vec<Line> {
    v.sort_by(|a, b| {
        a.pos
            .total_cmp(&b.pos)
            .then(a.gutter.is_none().cmp(&b.gutter.is_none()))
            .then(a.gutter.cmp(&b.gutter))
    });
    v.dedup_by(|b, a| (b.pos - a.pos).abs() < EPS);
    v
}

/// The lattice: its lines, and what each node and segment lies inside.
struct Lattice {
    xs: Vec<Line>,
    ys: Vec<Line>,
    /// Per node: inside an item or a title.
    blocked: Vec<bool>,
    /// Per node: the innermost drawn zone holding it, or [`NONE`].
    zone: Vec<u32>,
    /// Per horizontal segment (i, j)–(i + 1, j), at `j * (nx − 1) + i`, and per vertical
    /// segment (i, j)–(i, j + 1), at `j * nx + i`: it crosses an item or a title.
    h_blocked: Vec<bool>,
    v_blocked: Vec<bool>,
    /// Segments that pass through a drawn zone with neither end inside it, by segment
    /// index as above, with those zones: a zone with no lattice line inside it, such as
    /// one without members, is crossed without a node inside.
    h_cross: BTreeMap<usize, Vec<u32>>,
    v_cross: BTreeMap<usize, Vec<u32>>,
}

/// Indices of `ls` strictly between `lo` and `hi`.
fn inside(ls: &[Line], lo: f64, hi: f64) -> core::ops::Range<usize> {
    let a = ls.partition_point(|l| l.pos <= lo + EPS);
    let b = ls.partition_point(|l| l.pos < hi - EPS);
    a..b.max(a)
}

impl Lattice {
    fn nx(&self) -> usize {
        self.xs.len()
    }
    fn node(&self, i: usize, j: usize) -> usize {
        j * self.nx() + i
    }
    fn point(&self, n: usize) -> Point {
        let nx = self.nx();
        Point {
            x: self.xs[n % nx].pos,
            y: self.ys[n / nx].pos,
        }
    }

    fn build(xs: Vec<Line>, ys: Vec<Line>, solid: &[Rect], zones: &[(u32, usize, Rect)]) -> Self {
        let (nx, ny) = (xs.len(), ys.len());
        let mut l = Lattice {
            blocked: alloc::vec![false; nx * ny],
            zone: alloc::vec![NONE; nx * ny],
            h_blocked: alloc::vec![false; nx.saturating_sub(1) * ny],
            v_blocked: alloc::vec![false; nx * ny.saturating_sub(1)],
            h_cross: BTreeMap::new(),
            v_cross: BTreeMap::new(),
            xs,
            ys,
        };
        for r in solid {
            let ii = inside(&l.xs, r.x, r.r());
            let jj = inside(&l.ys, r.y, r.b());
            for j in jj.clone() {
                for i in ii.clone() {
                    let n = l.node(i, j);
                    l.blocked[n] = true;
                }
                // Horizontal segments on row j that overlap the rect's open x-range.
                let a =
                    l.xs.partition_point(|x| x.pos <= r.x + EPS)
                        .saturating_sub(1);
                let b = l.xs.partition_point(|x| x.pos < r.r() - EPS);
                for i in a..b.min(nx.saturating_sub(1)) {
                    l.h_blocked[j * (nx - 1) + i] = true;
                }
            }
            for i in ii {
                let a =
                    l.ys.partition_point(|y| y.pos <= r.y + EPS)
                        .saturating_sub(1);
                let b = l.ys.partition_point(|y| y.pos < r.b() - EPS);
                for j in a..b.min(ny.saturating_sub(1)) {
                    l.v_blocked[j * nx + i] = true;
                }
            }
        }
        // Deeper zones last, so each node keeps its innermost zone.
        for &(_, z, r) in zones {
            let ii = inside(&l.xs, r.x, r.r());
            let jj = inside(&l.ys, r.y, r.b());
            for j in jj.clone() {
                for i in ii.clone() {
                    let n = l.node(i, j);
                    l.zone[n] = z as u32;
                }
            }
            // A segment across the zone between two nodes outside it.
            let strictly = |v: f64, lo: f64, hi: f64| v > lo + EPS && v < hi - EPS;
            for j in jj.clone() {
                let a =
                    l.xs.partition_point(|x| x.pos <= r.x + EPS)
                        .saturating_sub(1);
                let b = l.xs.partition_point(|x| x.pos < r.r() - EPS);
                for i in a..b.min(nx.saturating_sub(1)) {
                    let (x0, x1) = (l.xs[i].pos, l.xs[i + 1].pos);
                    if !strictly(x0, r.x, r.r()) && !strictly(x1, r.x, r.r()) {
                        l.h_cross
                            .entry(j * (nx - 1) + i)
                            .or_default()
                            .push(z as u32);
                    }
                }
            }
            for i in ii {
                let a =
                    l.ys.partition_point(|y| y.pos <= r.y + EPS)
                        .saturating_sub(1);
                let b = l.ys.partition_point(|y| y.pos < r.b() - EPS);
                for j in a..b.min(ny.saturating_sub(1)) {
                    let (y0, y1) = (l.ys[j].pos, l.ys[j + 1].pos);
                    if !strictly(y0, r.y, r.b()) && !strictly(y1, r.y, r.b()) {
                        l.v_cross.entry(j * nx + i).or_default().push(z as u32);
                    }
                }
            }
        }
        l
    }
}

/// A flow's search: which zones it may enter.
struct Search<'a> {
    lat: &'a Lattice,
    open_zone: &'a [bool],
}

impl Search<'_> {
    fn open(&self, n: usize) -> bool {
        !self.lat.blocked[n] && {
            let z = self.lat.zone[n];
            z == NONE || self.open_zone[z as usize]
        }
    }

    /// The node one step from `n` in direction `d`, when the segment and node are open.
    fn step(&self, n: usize, d: usize) -> Option<usize> {
        let nx = self.lat.nx();
        let ny = self.lat.ys.len();
        let (i, j) = ((n % nx) as isize, (n / nx) as isize);
        let (ni, nj) = (i + DX[d], j + DY[d]);
        if ni < 0 || nj < 0 || ni >= nx as isize || nj >= ny as isize {
            return None;
        }
        let (ni, nj) = (ni as usize, nj as usize);
        let (horizontal, seg) = match d {
            0 => (true, j as usize * (nx - 1) + i as usize),
            2 => (true, nj * (nx - 1) + ni),
            1 => (false, j as usize * nx + i as usize),
            _ => (false, nj * nx + ni),
        };
        let (blocked, cross) = if horizontal {
            (&self.lat.h_blocked, &self.lat.h_cross)
        } else {
            (&self.lat.v_blocked, &self.lat.v_cross)
        };
        let closed = |zs: &Vec<u32>| zs.iter().any(|&z| !self.open_zone[z as usize]);
        let seg_blocked = blocked[seg] || cross.get(&seg).is_some_and(closed);
        let m = self.lat.node(ni, nj);
        (!seg_blocked && self.open(m)).then_some(m)
    }

    fn cost(&self, a: usize, b: usize) -> u64 {
        let (p, q) = (self.lat.point(a), self.lat.point(b));
        crate::math::round(((q.x - p.x).abs() + (q.y - p.y).abs()) * UNIT) as u64
    }

    /// The cheapest path from `start`, leaving in direction `dir`, to `goal`, entering
    /// the goal's port in direction `inward` (any direction when `None`). Returns the
    /// nodes in order, or `None` when there is no open path or the fuel runs out.
    fn path(
        &self,
        start: usize,
        dir: usize,
        goal: usize,
        inward: Option<usize>,
        fuel: &mut Fuel,
    ) -> Result<Option<Vec<usize>>, OutOfFuel> {
        let n = self.lat.blocked.len();
        // A search sets up state for every lattice node before it settles any, so it
        // pays for that up front: the fuel bounds the work, not just the nodes settled.
        fuel.burn(n as u64)?;
        let bend = (BEND * UNIT) as u64;
        let goal_state = n * 4;
        let mut dist = alloc::vec![u64::MAX; n * 4 + 1];
        let mut prev = alloc::vec![NONE; n * 4 + 1];
        let mut heap = BinaryHeap::new();
        let finish = |d: usize| -> Option<u64> {
            match inward {
                None => Some(0),
                Some(w) if d == w => Some(0),
                Some(w) if d == opposite(w) => None,
                Some(_) => Some(bend),
            }
        };
        let s = start * 4 + dir;
        dist[s] = 0;
        heap.push(Reverse((0u64, s as u32)));
        while let Some(Reverse((c, st))) = heap.pop() {
            let st = st as usize;
            if c > dist[st] {
                continue;
            }
            fuel.burn(1)?;
            if st == goal_state {
                let mut out = Vec::new();
                let mut at = prev[goal_state];
                while at != NONE {
                    out.push(at as usize / 4);
                    at = prev[at as usize];
                }
                out.reverse();
                out.dedup();
                return Ok(Some(out));
            }
            let (node, d) = (st / 4, st % 4);
            if node == goal {
                if let Some(extra) = finish(d) {
                    let nc = c + extra;
                    if nc < dist[goal_state] {
                        dist[goal_state] = nc;
                        prev[goal_state] = st as u32;
                        heap.push(Reverse((nc, goal_state as u32)));
                    }
                }
            }
            for nd in 0..4 {
                if nd == opposite(d) {
                    continue;
                }
                let Some(m) = self.step(node, nd) else {
                    continue;
                };
                let nc = c + self.cost(node, m) + if nd == d { 0 } else { bend };
                let ns = m * 4 + nd;
                if nc < dist[ns] {
                    dist[ns] = nc;
                    prev[ns] = st as u32;
                    heap.push(Reverse((nc, ns as u32)));
                }
            }
        }
        Ok(None)
    }
}

/// The first lattice node outward from `port`, on the line through it.
fn stub(lat: &Lattice, port: &Port) -> Option<usize> {
    let find = |ls: &[Line], v: f64| ls.iter().position(|l| (l.pos - v).abs() < EPS);
    match port.side {
        Side::Left | Side::Right => {
            let j = find(&lat.ys, port.y)?;
            let i = if port.side == Side::Right {
                lat.xs.iter().position(|l| l.pos > port.x + EPS)?
            } else {
                lat.xs.iter().rposition(|l| l.pos < port.x - EPS)?
            };
            Some(lat.node(i, j))
        }
        Side::Top | Side::Bottom => {
            let i = find(&lat.xs, port.x)?;
            let j = if port.side == Side::Bottom {
                lat.ys.iter().position(|l| l.pos > port.y + EPS)?
            } else {
                lat.ys.iter().rposition(|l| l.pos < port.y - EPS)?
            };
            Some(lat.node(i, j))
        }
    }
}

/// Drops points that do not turn.
fn simplify(pts: Vec<Point>) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::with_capacity(pts.len());
    for p in pts {
        if let Some(last) = out.last() {
            if (last.x - p.x).abs() < EPS && (last.y - p.y).abs() < EPS {
                continue;
            }
        }
        if out.len() >= 2 {
            let (a, b) = (out[out.len() - 2], out[out.len() - 1]);
            let straight = ((a.x - b.x).abs() < EPS && (b.x - p.x).abs() < EPS)
                || ((a.y - b.y).abs() < EPS && (b.y - p.y).abs() < EPS);
            if straight {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

/// A segment of one route, for track assignment.
struct Seg {
    flow: usize,
    k: usize,
    vertical: bool,
    at: f64,
    lo: f64,
    hi: f64,
}

/// What each flow end and label asks of the gutter it sits in.
struct Asks {
    needs: Widths,
}

impl Asks {
    fn ask(&mut self, key: GutterKey, w: f64) {
        let e = self.needs.entry(key).or_insert(0.0);
        *e = max(*e, w);
    }
}

/// The innermost gutter holding (`x`, `y`).
fn gutter_at(geom: &Geometry, x: f64, y: f64) -> Option<(GutterKey, bool)> {
    geom.gutters
        .iter()
        .filter(|g| {
            x >= g.rect.x - EPS
                && x <= g.rect.r() + EPS
                && y >= g.rect.y - EPS
                && y <= g.rect.b() + EPS
        })
        .min_by(|a, b| {
            (a.rect.w * a.rect.h)
                .total_cmp(&(b.rect.w * b.rect.h))
                .then(a.key.cmp(&b.key))
        })
        .map(|g| (g.key, g.vertical))
}

/// Routes every flow of `spec` over `geom`, burning one unit of fuel per lattice node
/// for the lattice and again for each search, and one per search step.
pub fn route(
    spec: &Spec,
    geom: &Geometry,
    labels: &[Option<LabelLayout>],
    fuel: &mut Fuel,
) -> Result<Routes, OutOfFuel> {
    // Ports first: each adds a line through itself.
    let ports: Vec<(Port, Port)> = spec
        .flows
        .iter()
        .map(|f| ports(end_rect(geom, f.from), end_rect(geom, f.to), f.around))
        .collect();
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    for g in &geom.gutters {
        if g.across() <= EPS {
            continue;
        }
        let l = Line {
            pos: g.mid(),
            gutter: Some(g.key),
        };
        if g.vertical {
            xs.push(l);
        } else {
            ys.push(l);
        }
    }
    for (a, b) in &ports {
        for p in [a, b] {
            match p.side {
                Side::Left | Side::Right => ys.push(Line {
                    pos: p.y,
                    gutter: None,
                }),
                Side::Top | Side::Bottom => xs.push(Line {
                    pos: p.x,
                    gutter: None,
                }),
            }
        }
    }
    let (xs, ys) = (lines(xs), lines(ys));
    fuel.burn((xs.len() * ys.len()) as u64)?;

    let mut solid: Vec<Rect> = geom.items.iter().map(|g| g.rect).collect();
    for z in &geom.zones {
        if let Some(h) = z.header {
            solid.push(h);
        }
    }
    for c in &geom.columns {
        if let Some((r, _)) = &c.header {
            solid.push(*r);
        }
    }
    // A zone's badge is solid: it sits on the zone's top edge and reaches above it.
    for z in &geom.zones {
        if let Some((cx, cy, _)) = z.badge {
            let r = super::layout::BADGE_R;
            solid.push(Rect {
                x: cx - r,
                y: cy - r,
                w: 2.0 * r,
                h: 2.0 * r,
            });
        }
    }
    let mut zones: Vec<(u32, usize, Rect)> = spec
        .zones
        .iter()
        .enumerate()
        .filter(|(_, z)| z.style != ZoneStyle::None)
        .map(|(k, _)| {
            (
                spec.ancestors(Member::Zone(k)).len() as u32,
                k,
                geom.zones[k].rect,
            )
        })
        .collect();
    zones.sort_by_key(|z| (z.0, z.1));
    let lat = Lattice::build(xs, ys, &solid, &zones);

    let mut routes: Vec<Vec<Point>> = Vec::with_capacity(spec.flows.len());
    let mut fallback = Vec::with_capacity(spec.flows.len());
    let mut open_zone = alloc::vec![false; spec.zones.len()];
    let lane = |side: Around| -> Option<usize> {
        let key = GutterKey::Outer(match side {
            Around::Top => Side::Top,
            Around::Bottom => Side::Bottom,
        });
        lat.ys.iter().position(|l| l.gutter == Some(key))
    };
    for (f, (pa, pb)) in spec.flows.iter().zip(&ports) {
        for o in open_zone.iter_mut() {
            *o = false;
        }
        for end in [f.from, f.to] {
            let m = match end {
                End::Item(i) => Some(Member::Item(i)),
                End::Zone(z) => Some(Member::Zone(z)),
                End::Column(_) => None,
            };
            if let Some(m) = m {
                for z in spec.ancestors(m) {
                    open_zone[z] = true;
                }
            }
        }
        let search = Search {
            lat: &lat,
            open_zone: &open_zone,
        };
        let (sa, sb) = (stub(&lat, pa), stub(&lat, pb));
        let found = match (sa, sb, f.around) {
            (Some(s), Some(t), None) => search.path(
                s,
                outward(pa.side),
                t,
                Some(opposite(outward(pb.side))),
                fuel,
            )?,
            (Some(s), Some(t), Some(side)) => match lane(side) {
                Some(j) => {
                    let nx = lat.nx();
                    let (i_s, i_t) = (s % nx, t % nx);
                    let (l1, l2) = (lat.node(i_s, j), lat.node(i_t, j));
                    let along = if i_t >= i_s { 0 } else { 2 };
                    let first = search.path(s, outward(pa.side), l1, None, fuel)?;
                    let last = search.path(l2, along, t, Some(opposite(outward(pb.side))), fuel)?;
                    match (first, last) {
                        (Some(mut a), Some(b)) => {
                            a.extend(b);
                            Some(a)
                        }
                        _ => None,
                    }
                }
                None => None,
            },
            _ => None,
        };
        let mut pts = alloc::vec![Point { x: pa.x, y: pa.y }];
        let ok = found.is_some();
        match found {
            Some(nodes) => pts.extend(nodes.iter().map(|&n| lat.point(n))),
            None => {
                // A direct orthogonal path, reported by the caller.
                if matches!(pa.side, Side::Left | Side::Right) {
                    let mx = (pa.x + pb.x) / 2.0;
                    pts.push(Point { x: mx, y: pa.y });
                    pts.push(Point { x: mx, y: pb.y });
                } else {
                    let my = (pa.y + pb.y) / 2.0;
                    pts.push(Point { x: pa.x, y: my });
                    pts.push(Point { x: pb.x, y: my });
                }
            }
        }
        pts.push(Point { x: pb.x, y: pb.y });
        routes.push(simplify(pts));
        fallback.push(!ok);
    }

    // Tracks: segments that overlap on one line take parallel tracks, in flow order.
    let mut segs: Vec<Seg> = Vec::new();
    for (fi, pts) in routes.iter().enumerate() {
        for k in 0..pts.len().saturating_sub(1) {
            let (a, b) = (pts[k], pts[k + 1]);
            let vertical = (a.x - b.x).abs() < EPS;
            let (at, lo, hi) = if vertical {
                (a.x, min(a.y, b.y), max(a.y, b.y))
            } else {
                (a.y, min(a.x, b.x), max(a.x, b.x))
            };
            segs.push(Seg {
                flow: fi,
                k,
                vertical,
                at,
                lo,
                hi,
            });
        }
    }
    // Group by line, in a fixed order.
    let mut order: Vec<usize> = (0..segs.len()).collect();
    order.sort_by(|&a, &b| {
        let (p, q) = (&segs[a], &segs[b]);
        p.vertical
            .cmp(&q.vertical)
            .then(p.at.total_cmp(&q.at))
            .then(p.flow.cmp(&q.flow))
            .then(p.k.cmp(&q.k))
    });
    let mut offset = alloc::vec![0.0f64; segs.len()];
    let mut line_tracks: BTreeMap<(bool, u64), usize> = BTreeMap::new();
    let mut g = 0;
    while g < order.len() {
        let mut h = g;
        while h < order.len()
            && segs[order[h]].vertical == segs[order[g]].vertical
            && (segs[order[h]].at - segs[order[g]].at).abs() < EPS
        {
            h += 1;
        }
        let group = &order[g..h];
        // Each segment takes the lowest track no overlapping earlier segment holds.
        let mut track = alloc::vec![0usize; group.len()];
        for (x, &a) in group.iter().enumerate() {
            let mut used = Vec::new();
            for (y, &b) in group[..x].iter().enumerate() {
                let (p, q) = (&segs[a], &segs[b]);
                if p.flow != q.flow && p.lo < q.hi - EPS && q.lo < p.hi - EPS {
                    used.push(track[y]);
                }
            }
            let mut t = 0;
            while used.contains(&t) {
                t += 1;
            }
            track[x] = t;
        }
        // Components of overlapping segments share their centring.
        let mut comp: Vec<usize> = (0..group.len()).collect();
        fn find(c: &mut [usize], x: usize) -> usize {
            let mut r = x;
            while c[r] != r {
                r = c[r];
            }
            let mut y = x;
            while c[y] != r {
                let next = c[y];
                c[y] = r;
                y = next;
            }
            r
        }
        for x in 0..group.len() {
            for y in 0..x {
                let (p, q) = (&segs[group[x]], &segs[group[y]]);
                if p.lo < q.hi - EPS && q.lo < p.hi - EPS {
                    let (rx, ry) = (find(&mut comp, x), find(&mut comp, y));
                    if rx != ry {
                        comp[rx.max(ry)] = rx.min(ry);
                    }
                }
            }
        }
        let mut count: BTreeMap<usize, usize> = BTreeMap::new();
        for (x, t) in track.iter().enumerate() {
            let r = find(&mut comp, x);
            let e = count.entry(r).or_insert(0);
            *e = (*e).max(t + 1);
        }
        let mut widest = 1;
        for (x, (&seg, t)) in group.iter().zip(&track).enumerate() {
            let n = count[&find(&mut comp, x)];
            widest = widest.max(n);
            offset[seg] = (*t as f64 - (n as f64 - 1.0) / 2.0) * TRACK;
        }
        let s0 = &segs[order[g]];
        line_tracks.insert((s0.vertical, s0.at.to_bits()), widest);
        g = h;
    }
    // Move each route onto its tracks; a port slides along its side.
    let mut flows = Vec::with_capacity(routes.len());
    let mut by_flow: Vec<Vec<f64>> = routes
        .iter()
        .map(|p| alloc::vec![0.0; p.len().saturating_sub(1)])
        .collect();
    let mut seg_vertical: Vec<Vec<bool>> = by_flow
        .iter()
        .map(|v| alloc::vec![false; v.len()])
        .collect();
    for (s, o) in segs.iter().zip(&offset) {
        by_flow[s.flow][s.k] = *o;
        seg_vertical[s.flow][s.k] = s.vertical;
    }
    let mut asks = Asks {
        needs: Widths::new(),
    };
    for (fi, pts) in routes.iter().enumerate() {
        let offs = &by_flow[fi];
        let vert = &seg_vertical[fi];
        let mut out = pts.clone();
        let last = pts.len() - 1;
        for (k, p) in out.iter_mut().enumerate() {
            let mut shift = |seg: usize| {
                if seg >= offs.len() {
                    return;
                }
                if vert[seg] {
                    p.x += offs[seg];
                } else {
                    p.y += offs[seg];
                }
            };
            if k > 0 {
                shift(k - 1);
            }
            if k < last {
                shift(k);
            }
        }
        // A port stays on its side, within the side's length.
        let flow = &spec.flows[fi];
        let (pa, pb) = ports[fi];
        for (end, idx, port) in [(flow.from, 0, pa), (flow.to, last, pb)] {
            let r = end_rect(geom, end);
            let p = &mut out[idx];
            match port.side {
                Side::Left | Side::Right => {
                    p.x = port.x;
                    p.y = clamp_inside(p.y, r.y, r.b());
                }
                Side::Top | Side::Bottom => {
                    p.y = port.y;
                    p.x = clamp_inside(p.x, r.x, r.r());
                }
            }
        }
        if out.len() >= 2 {
            let (a, b) = (out[0], out[1]);
            if (a.x - b.x).abs() < EPS {
                out[1].x = a.x;
            } else {
                out[1].y = a.y;
            }
            let (a, b) = (out[last], out[last - 1]);
            if (a.x - b.x).abs() < EPS {
                out[last - 1].x = a.x;
            } else {
                out[last - 1].y = a.y;
            }
        }
        flows.push(out);
    }

    // What each gutter needs: room for its tracks, arrowheads, labels and badges.
    for g in &geom.gutters {
        let n = line_tracks
            .get(&(g.vertical, g.mid().to_bits()))
            .copied()
            .unwrap_or(0);
        if n > 1 {
            asks.ask(g.key, (n - 1) as f64 * TRACK + 2.0 * TRACK_CLEAR);
        }
    }
    let tracks_of = |key: GutterKey| -> usize {
        geom.gutter(key)
            .and_then(|g| line_tracks.get(&(g.vertical, g.mid().to_bits())).copied())
            .unwrap_or(1)
            .max(1)
    };
    let mut out_flows = Vec::with_capacity(flows.len());
    for (fi, pts) in flows.into_iter().enumerate() {
        let flow = &spec.flows[fi];
        let raw = &routes[fi];
        // Arrowheads: the end of every flow, and its start when it runs both ways.
        let mut ends = alloc::vec![(raw.len() - 1, raw.len().saturating_sub(2))];
        if flow.both {
            ends.push((0, 1.min(raw.len() - 1)));
        }
        for (port, next) in ends {
            let (p, q) = (raw[port], raw[next]);
            let (mx, my) = ((p.x + q.x) / 2.0, (p.y + q.y) / 2.0);
            if let Some((key, _)) = gutter_at(geom, mx, my) {
                let n = tracks_of(key);
                asks.ask(key, FLOW_GAP + (n - 1) as f64 * TRACK);
            }
        }
        // The label and the badge sit on the longest horizontal segment that fits
        // them, else on the longest segment.
        let label = labels.get(fi).and_then(|l| l.clone());
        let (cw, ch) = label
            .as_ref()
            .map_or((0.0, 0.0), crate::geometry::chip_size);
        let badge = if flow.step.is_some() {
            2.0 * STEP_R
        } else {
            0.0
        };
        let along = cw
            + badge
            + if cw > 0.0 && badge > 0.0 {
                BADGE_GAP
            } else {
                0.0
            };
        let mut best: Option<(usize, f64, bool)> = None;
        for k in 0..pts.len().saturating_sub(1) {
            let (a, b) = (pts[k], pts[k + 1]);
            let len = (a.x - b.x).abs() + (a.y - b.y).abs();
            let horizontal = (a.y - b.y).abs() < EPS;
            let better = match best {
                None => true,
                Some((_, bl, bh)) => {
                    let fits = horizontal && len >= along;
                    let best_fits = bh && bl >= along;
                    (fits && !best_fits) || (fits == best_fits && len > bl + EPS)
                }
            };
            if better {
                best = Some((k, len, horizontal));
            }
        }
        let mut label_at = None;
        let mut step = None;
        if let (Some((k, _, horizontal)), true) = (best, along > 0.0) {
            let (a, b) = (pts[k], pts[k + 1]);
            let (mx, my) = ((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
            // The badge leads, then the chip, centred together on the segment.
            let (ux, uy) = if horizontal { (1.0, 0.0) } else { (0.0, 1.0) };
            let extent = if horizontal {
                along
            } else {
                ch + badge
                    + if ch > 0.0 && badge > 0.0 {
                        BADGE_GAP
                    } else {
                        0.0
                    }
            };
            let start = -extent / 2.0;
            if badge > 0.0 {
                step = Some(Point {
                    x: mx + ux * (start + STEP_R),
                    y: my + uy * (start + STEP_R),
                });
            }
            if let Some(l) = label {
                let off = if badge > 0.0 {
                    2.0 * STEP_R + BADGE_GAP
                } else {
                    0.0
                };
                let half = if horizontal { cw / 2.0 } else { ch / 2.0 };
                label_at = Some(LabelAt {
                    x: mx + ux * (start + off + half),
                    y: my + uy * (start + off + half),
                    w: cw,
                    h: ch,
                    label: l,
                });
            }
            let across = if horizontal {
                max(ch, badge)
            } else {
                max(cw, badge)
            };
            if let Some((key, vertical)) = gutter_at(geom, mx, my) {
                let parallel = vertical != horizontal;
                let need = if parallel {
                    across + 2.0 * TRACK_CLEAR
                } else {
                    extent + FLOW_GAP
                };
                let n = tracks_of(key);
                asks.ask(key, need + (n - 1) as f64 * TRACK);
            }
        }
        out_flows.push(FlowGeom {
            points: pts,
            label: label_at,
            step,
            fallback: fallback[fi],
        });
    }
    // A zone's badge reaches into the gutter above it, whose tracks must clear it.
    for z in &geom.zones {
        if let Some((cx, cy, _)) = z.badge {
            let r = super::layout::BADGE_R;
            if let Some((key, _)) = gutter_at(geom, cx, cy - r / 2.0 - 1.0) {
                let n = tracks_of(key);
                asks.ask(key, 2.0 * (r + TRACK_CLEAR) + (n - 1) as f64 * TRACK);
            }
        }
    }
    Ok(Routes {
        flows: out_flows,
        needs: asks.needs,
    })
}

/// `v` within `lo..hi`, 2 px from each end when the range allows.
fn clamp_inside(v: f64, lo: f64, hi: f64) -> f64 {
    if hi - lo <= 4.0 {
        return (lo + hi) / 2.0;
    }
    max(lo + 2.0, min(hi - 2.0, v))
}
