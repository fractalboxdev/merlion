//! Phase 2, layer assignment (specs/layout.md#2-layer-assignment).
//!
//! Flowcharts use longest-path layering from the virtual root: every node sits as high
//! as its predecessors allow, one `min_len` below the lowest of them, and therefore
//! below all its dominators (VEIL, Schaad, Ben-Nun, Hoefler 2025).

use alloc::vec;
use alloc::vec::Vec;

use super::lgraph::Clusters;
use crate::fuel::{Fuel, OutOfFuel};

/// Layers for `n` nodes over acyclic `(upper, lower, min_len)` edges; nodes without
/// predecessors sit at layer 0. Kahn's topological order, processed in index order so
/// the result is deterministic. Edges with an endpoint `>= n` are ignored; lengths
/// saturate instead of overflowing. Should the edges contain a cycle, the nodes on it
/// keep the layer of their processed predecessors (the caller guarantees acyclicity).
pub fn longest_path(
    n: usize,
    edges: &[(usize, usize, usize)],
    fuel: &mut Fuel,
) -> Result<Vec<usize>, OutOfFuel> {
    let mut out: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
    let mut indeg = vec![0usize; n];
    for &(u, v, len) in edges {
        if u < n && v < n && u != v {
            out[u].push((v, len.max(1)));
            indeg[v] += 1;
        }
    }
    let mut layer = vec![0usize; n];
    let mut ready: alloc::collections::BTreeSet<usize> =
        (0..n).filter(|&v| indeg[v] == 0).collect();
    while let Some(u) = ready.pop_first() {
        fuel.burn(1)?;
        for &(v, len) in &out[u] {
            fuel.burn(1)?;
            let cand = layer[u].saturating_add(len);
            if cand > layer[v] {
                layer[v] = cand;
            }
            indeg[v] -= 1;
            if indeg[v] == 0 {
                ready.insert(v);
            }
        }
    }
    Ok(layer)
}

/// Moves every source (a node without predecessors) with at least one successor down
/// to the lowest layer its successors allow, one `min_len` above the highest of them,
/// but no lower than the clusters around it reach, so a source never stretches a
/// cluster box away from its other members. A cluster reaches the lowest layer of a
/// member that does not move (nested clusters' members included); a cluster whose
/// members all move reaches the smallest of their limits, so they share one layer.
/// Only sources move, and a source has no predecessor to stay below, so every edge
/// still points down.
pub fn sink_sources(n: usize, edges: &[(usize, usize, usize)], cl: &Clusters, layer: &mut [usize]) {
    let mut has_pred = vec![false; n];
    let mut limit: Vec<Option<usize>> = vec![None; n];
    for &(u, v, len) in edges {
        if u < n && v < n && u != v {
            has_pred[v] = true;
            let above = layer[v].saturating_sub(len.max(1));
            limit[u] = Some(limit[u].map_or(above, |a: usize| a.min(above)));
        }
    }
    let reach = cluster_reach(n, cl, &has_pred, &limit, layer);
    for v in 0..n {
        if let (false, Some(a)) = (has_pred[v], limit[v]) {
            let c = cl.node_cluster.get(v).copied().flatten();
            let a = c
                .and_then(|c| reach.get(c).copied().flatten())
                .map_or(a, |r| a.min(r));
            layer[v] = layer[v].max(a);
        }
    }
}

/// The lowest layer a moving source may take inside each cluster: the smallest reach
/// over the cluster and its ancestors. O(n + k log k) in nodes and clusters.
fn cluster_reach(
    n: usize,
    cl: &Clusters,
    has_pred: &[bool],
    limit: &[Option<usize>],
    layer: &[usize],
) -> Vec<Option<usize>> {
    let k = cl.len();
    let lo = |a: Option<usize>, b: Option<usize>| match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    // Per cluster, over its members and nested clusters: the lowest layer of a member
    // that stays, and the smallest limit of a member that moves.
    let mut stays: Vec<Option<usize>> = vec![None; k];
    let mut moves: Vec<Option<usize>> = vec![None; k];
    for v in 0..n {
        let Some(c) = cl.node_cluster.get(v).copied().flatten().filter(|&c| c < k) else {
            continue;
        };
        match (has_pred[v], limit[v]) {
            (false, Some(a)) => moves[c] = lo(moves[c], Some(a)),
            _ => stays[c] = stays[c].max(Some(layer[v])),
        }
    }
    // Deepest clusters first, so each child is complete before it folds into its parent.
    let mut order: Vec<usize> = (0..k).collect();
    order.sort_by_key(|&c| (core::cmp::Reverse(cl.depth.get(c).copied().unwrap_or(0)), c));
    for &c in &order {
        if let Some(p) = cl.parent.get(c).copied().flatten().filter(|&p| p < k) {
            stays[p] = stays[p].max(stays[c]);
            moves[p] = lo(moves[p], moves[c]);
        }
    }
    let mut reach: Vec<Option<usize>> = vec![None; k];
    for &c in order.iter().rev() {
        let own = stays[c].or(moves[c]);
        let up = cl
            .parent
            .get(c)
            .copied()
            .flatten()
            .filter(|&p| p < k)
            .and_then(|p| reach[p]);
        reach[c] = lo(own, up);
    }
    reach
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(n: usize, e: &[(usize, usize, usize)]) -> Vec<usize> {
        longest_path(n, e, &mut Fuel::new(100_000)).unwrap()
    }

    #[test]
    fn chain_gets_consecutive_layers() {
        assert_eq!(run(3, &[(0, 1, 1), (1, 2, 1)]), [0, 1, 2]);
    }

    #[test]
    fn node_sits_below_all_predecessors() {
        // 0 -> 1 -> 2 -> 3 and 0 -> 3: 3 sits at layer 3.
        assert_eq!(
            run(4, &[(0, 1, 1), (1, 2, 1), (2, 3, 1), (0, 3, 1)]),
            [0, 1, 2, 3]
        );
    }

    #[test]
    fn min_len_is_respected() {
        let l = run(3, &[(0, 1, 3), (1, 2, 1), (0, 2, 1)]);
        assert_eq!(l, [0, 3, 4]);
        assert!(l[1] - l[0] >= 3);
    }

    #[test]
    fn sources_start_at_layer_zero() {
        assert_eq!(run(3, &[(1, 2, 1)]), [0, 0, 1]);
    }

    #[test]
    fn sources_sink_to_just_above_their_highest_successor() {
        // 0 -> 1 -> 2 -> 3, 4 -> 3 (min_len 1), 5 -> 3 (min_len 2), 6 -> 1 and 6 -> 3,
        // and 7 isolated.
        let e = [
            (0, 1, 1),
            (1, 2, 1),
            (2, 3, 1),
            (4, 3, 1),
            (5, 3, 2),
            (6, 1, 1),
            (6, 3, 1),
        ];
        let mut l = run(8, &e);
        sink_sources(8, &e, &Clusters::default(), &mut l);
        assert_eq!(l, [0, 1, 2, 3, 2, 1, 0, 0]);
    }

    fn clusters(parent: &[Option<usize>], node_cluster: &[Option<usize>]) -> Clusters {
        let depth = (0..parent.len())
            .map(|c| {
                let (mut d, mut cur) = (0, parent[c]);
                while let Some(p) = cur {
                    d += 1;
                    cur = parent[p];
                }
                d
            })
            .collect();
        Clusters {
            parent: parent.to_vec(),
            depth,
            node_cluster: node_cluster.to_vec(),
            too_deep: Vec::new(),
        }
    }

    #[test]
    fn sources_stop_where_their_clusters_end() {
        // Chain 0 -> 1 -> 2 -> 3 at the top level. Cluster 0 holds 4 -> 3 and 0 -> 5;
        // cluster 1 holds the sources 6 -> 1 and 7 -> 3; cluster 2 holds 0 -> 8 and
        // cluster 3, which holds 9 -> 3. Node 10 -> 3 is at the top level.
        let e = [
            (0, 1, 1),
            (1, 2, 1),
            (2, 3, 1),
            (4, 3, 1),
            (0, 5, 1),
            (6, 1, 1),
            (7, 3, 1),
            (0, 8, 1),
            (9, 3, 1),
            (10, 3, 1),
        ];
        // Node v's cluster, `-` for the top level.
        let of = |c: char| c.to_digit(10).map(|d| d as usize);
        let cl = clusters(
            &[None, None, None, Some(2)],
            &"----001123-".chars().map(of).collect::<Vec<_>>(),
        );
        let mut l = run(11, &e);
        sink_sources(11, &e, &cl, &mut l);
        // 4 stops beside 5; 6 and 7 share 6's layer; 9 stops beside 8 in its parent
        // cluster; 10 sinks next to 3 as before.
        assert_eq!(l, [0, 1, 2, 3, 1, 1, 0, 0, 1, 1, 2]);
    }

    #[test]
    fn nested_member_limits_a_source_in_its_parent_cluster() {
        // Source 4 could sink to layer 2, but the parent's only stationary
        // member is node 1 in its child cluster, on layer 1.
        let e = [(0, 1, 1), (1, 2, 1), (2, 3, 1), (4, 3, 1)];
        let cl = clusters(&[None, Some(0)], &[None, Some(1), None, None, Some(0)]);
        let mut l = run(5, &e);
        sink_sources(5, &e, &cl, &mut l);
        assert_eq!(l, [0, 1, 2, 3, 1]);
    }

    #[test]
    fn every_edge_points_down_on_random_dags() {
        let mut s: u64 = 5;
        let mut next = || {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (s >> 33) as usize
        };
        for _ in 0..100 {
            let n = 2 + next() % 40;
            let e: Vec<(usize, usize, usize)> = (0..next() % 100)
                .map(|_| {
                    let a = next() % n;
                    let b = next() % n;
                    (a.min(b), a.max(b), 1 + next() % 3)
                })
                .filter(|&(a, b, _)| a != b)
                .collect();
            // Up to 5 clusters, each nested in a lower-numbered one or at the top level.
            let k = next() % 6;
            let parent: Vec<Option<usize>> = (0..k)
                .map(|c| (c > 0 && next() % 2 == 0).then(|| next() % c))
                .collect();
            let node_cluster: Vec<Option<usize>> = (0..n)
                .map(|_| (k > 0 && next() % 3 != 0).then(|| next() % k))
                .collect();
            let cl = clusters(&parent, &node_cluster);
            let mut l = run(n, &e);
            let before = l.clone();
            sink_sources(n, &e, &cl, &mut l);
            for &(a, b, len) in &e {
                assert!(l[b] >= l[a] + len);
            }
            // Only sources move, and only down.
            for v in 0..n {
                assert!(l[v] >= before[v]);
                if e.iter().any(|&(_, b, _)| b == v) {
                    assert_eq!(l[v], before[v]);
                }
            }
        }
    }

    #[test]
    fn fuel_exhaustion_is_reported() {
        let e: Vec<(usize, usize, usize)> = (0..50).map(|i| (i, i + 1, 1)).collect();
        assert!(longest_path(51, &e, &mut Fuel::new(5)).is_err());
    }
}
