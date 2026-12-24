# Layout

Graph-shaped diagrams (flowchart, state, class, ER) use one layered layout engine. A state machine reaches it by lowering to the same graph a flowchart is, so it runs every phase below with no step of its own ([state.md](state.md#lowering)). The engine follows the Sugiyama framework with three additions: it fits the container, it keeps nodes stable across edits, and it layers flowcharts by control flow. A flowchart cycle that is the whole of a subgraph or of a connected component is drawn as a ring, and the engine lays out the rest around it ([Rings](#rings)). The origin of the implementation is decided in [ADR-0004](adr/0004-layout-implementation.md). The algorithms are taken from the published literature cited below, never from code under an incompatible licence ([licensing.md](licensing.md)).

## Options

| Option | Default | Meaning |
|---|---|---|
| `target_width` | `720` (px) | Width of the container the SVG will fill at scale 1 |
| `max_aspect` | `1.6` | Maximum height / width that container fit may produce |
| `direction` | `auto` | Keep the source direction (`TB` when absent) when it fits; otherwise try the other orientation before wrapping. `source` fixes the direction |
| `edge_style` | `orthogonal` | `orthogonal`, `polyline`, or `spline` (sleeve routing) |
| `node_spacing` / `rank_spacing` | `24` / `48` (px) | Minimum gaps between nodes and between layers |
| `hint` | none | The previous layout ([Stable layout](#stable-layout)) |
| `stability` | `2` | Largest number of positions a surviving node may move within its layer |
| `fuel` | `20,000,000` | Work limit for all phases ([ADR-0008](adr/0008-deterministic-work-budget.md)) |

## Phases

### 1. Cycle removal

- **Flowcharts and state diagrams.** The engine adds a virtual root with an edge to every entry node and computes the dominator tree from it. Entry nodes are the nodes with no incoming edges; when a strongly connected component of the condensation has no incoming edge from outside it, its first declared node is also an entry. An edge whose target dominates its source is a loop back-edge and is reversed.
- **Remaining cycles.** Irreducible cycles (a jump into the middle of a loop) contain no edge to a dominator, so they survive the step above. So does every cycle in the other graph types. For each strongly connected component that still has a cycle, the engine reverses a feedback arc set chosen by the Eades–Lin–Smyth greedy heuristic.
- Reversed edges are drawn in their original direction and marked as back-edges (`data-merlion-back="true"`).

### 2. Layer assignment

Every forward edge `u → v` gets `layer(v) > layer(u)`.

- **Flowcharts and state diagrams:** longest-path layering from the virtual root over the acyclic graph left by phase 1. A node sits below all of its non-back-edge predecessors, and therefore below its dominators, which keeps the happens-before order readable (VEIL; Schaad, Ben-Nun, Hoefler, 2025). A source (a node with no predecessor) then moves down to one `min_len` above its highest successor, so a second entry point sits next to the node it feeds instead of at the top with a long edge; a source has no predecessor to stay below, so the invariant above still holds. A source inside a cluster moves no lower than the cluster reaches, so it stays beside the cluster's other members instead of stretching the cluster box over layers the cluster does not otherwise use. A cluster reaches the lowest layer of a member that does not move, members of nested clusters included; a cluster whose members all move reaches the smallest of their targets, so they share one layer. A source takes the smallest reach of its cluster and every cluster around it. The dominator tree also orders nodes within a layer: phase 3 starts from a depth-first order of the dominator tree, so a node's dominated region stays contiguous.
- **Class and ER diagrams:** network simplex (Gansner et al.), minimising total edge length.
- Edges spanning more than one layer get dummy nodes, one per intermediate layer. The layered graph's size and layer count are checked against the limits in [architecture.md](architecture.md#boundaries) before phase 3.

### 3. Crossing minimisation

Four passes. Pass 1 is mandatory; passes 2, 3 and 4 are optional and stop when their fuel runs out.

1. **Layer sweeps.** Alternate downward and upward sweeps ordering each layer by the median of its neighbours' positions, with the barycenter as the tie-breaker, and stop after 24 sweeps or after 4 sweeps without improvement. Transpose adjacent nodes greedily after each sweep.
2. **Exact refinement.** For each adjacent pair of layers with at most `k = 8` crossings between them, solve one-sided crossing minimisation exactly (the other layer fixed) by branch and bound over the pairwise crossing matrix, and keep the result if it lowers the total. One-sided crossing minimisation is fixed-parameter tractable in the number of crossings k, in O(φ^k · n²) time with φ the golden ratio (Dujmović and Whitesides, 2004); at k ≤ 8 the search stays small, and it draws fuel like every other pass. The engine refines one pair at a time and never solves more than two layers jointly: exact multi-layer minimisation has no subexponential algorithm for 5 or more layers unless the Exponential Time Hypothesis fails (Fomin et al., SODA 2026). The `k` threshold is a default to be tuned by the benchmark.
3. **Local objective.** Keep an allowed adjacent-node swap when it lowers the maximum crossings on a single segment across the affected layer gaps and preserves the total. [ADR-0029](adr/0029-local-crossing-minimisation.md) records the choice of adjacent swaps. The crossings per segment are counted with two sweeps over a Fenwick tree ([ADR-0031](adr/0031-fuel-for-scaling-paths.md)).
4. **Cluster sides.** A dummy node belongs to the lowest cluster that holds both ends of its edge, so it can sit on either side of each sibling cluster box in its layer. The sweeps place it beside a box by the position of one neighbour alone, and transposition and passes 2 and 3 never move it across a box. For each dummy, the pass tries every position that puts a different set of sibling boxes on its left. A position scores the crossings of the dummy's two segments with other segments, plus 2 for every cluster box a segment passes through: both layers hold the cluster, neither end is inside it, and the ends lie on opposite sides of it. Moving a dummy changes no other segment's crossings or boxes, so the score difference equals the drawing's. A move is kept when it lowers the score, the leftmost of equal scores wins, and rounds alternate downwards and upwards, at most 4, until one moves nothing. [ADR-0030](adr/0030-cluster-sides.md) records the choice.

### 4. Coordinate assignment

Brandes–Köpf horizontal alignment (four alignments, balanced), followed by a compaction step that respects `node_spacing`. Vertical coordinates come from layer heights (the tallest node in each layer) plus `rank_spacing`. The description uses `TB`; the other directions transpose or mirror the result.

### 5. Container fit

A diagram with more than one weakly connected component is laid out one component at a time, and the drawings are packed. A cluster joins the component of its nodes, so a cluster whose nodes lie in several components merges them; a diagram with a cluster that holds no node is laid out as one graph. Each component goes through phases 1–7 and the steps below on its own; the drawings are then packed in declaration order (by each component's first node) along the order axis: `TB`/`BT` components stand in rows `node_spacing` apart, aligned on their layer-0 side, and a component that would pass `target_width` starts a new row `rank_spacing` below; `LR`/`RL` components stack in one column `node_spacing` apart, aligned on their layer-0 side. An edit then moves only its own component and the components after it in the same row. With `direction: auto`, both directions are packed and step 1 chooses between them.

After coordinates are assigned, if the drawing's width exceeds `target_width`, the engine applies these steps in order and stops at the first that fits:

1. With `direction: auto` (the default), keep the source or surviving hint direction when the unwrapped drawing fits. Otherwise lay out in the other orientation before wrapping or splitting. If that drawing fits, keep it; if neither fits, continue the steps below with the narrower one. For disconnected diagrams, this comparison uses unwrapped components packed in each orientation; component wrapping and splitting are attempted only after both packed candidates exceed the width. The continuity and compatibility trade-offs are recorded in [ADR-0011](adr/0011-continuous-container-fit.md).
2. **`LR` / `RL` — wrap the layer sequence.** Layers are columns, so width grows with the number of layers. Split the sequence at the point closest to the midpoint where the fewest edges cross the split, and place the second part below the first. Repeat on the widest part while the result is still too wide and height / width stays at or below `max_aspect`; a wrap that would exceed `max_aspect` is not applied, and the step succeeds only when a wrap reaches `target_width`. Edges that cross a wrap are routed around the outside and marked `data-merlion-wrap="true"`.
3. **`TB` / `BT` — split wide layers.** Layers are rows, so width grows with the widest layer. Split each layer wider than `target_width` into two sub-rows at the position that separates the fewest edges, inserting a pseudo-layer so that edges stay downward. Repeat under the same `max_aspect` rule as step 2.
4. Reduce the label wrap width in steps of 20 px, down to 120 px, and lay out again.
5. When nothing fits, no wrap, split or narrower label wrap is kept: the result is the step-1 drawing, wider than the container, and `<merlion-view>` handles it by zooming ([viewer.md](viewer.md)). A partial wrap or split that stays too wide routes edges around every wrap and splits layers into staircases, and costs more crossings, bends and edge length than zooming the whole drawing.

A candidate that a lower bound on its width proves wider than `target_width` is not laid out, and a diagnostic `I036` reports a render whose optional work ran out of fuel ([ADR-0031](adr/0031-fuel-for-scaling-paths.md)).

Aspect ratio is a soft constraint, following ARCOL (Alsuwaykit et al., 2026).

### 6. Edge routing

- `orthogonal`: horizontal and vertical segments through dummy-node positions, with rounded corners (radius 6 px), and ports spread evenly along the node side. Horizontal jogs in one layer gap are ordered top to bottom to minimise crossings; a vertical leg within 3 px of another jog's end counts as meeting that jog, so two legs never run alongside each other. Jogs whose spans, widened by 3 px, overlap take distinct tracks; jogs with disjoint spans share a track, so both sides of a fan turn at the same height. Tracks are spread evenly across the gap, except where a chain between neighbouring layers carries a label through it: the jogs then keep to one part of the gap and leave the chip's height, clearance and end marker free on the other. That free part is below the jogs, unless the legs above stand more than twice as far apart as the legs below (a fan-in), when it is above them.
- `polyline`: straight segments through dummy-node positions.
- `spline`: sleeve routing (Nachmanson and Chen, 2026). Triangulate the free space with a constrained Delaunay triangulation, find a sequence of triangles (a "sleeve") from source to target in the dual graph, then take the shortest path through it with the funnel algorithm and smooth it into cubic Béziers. Used for dense diagrams and for edges that cross cluster boundaries. Routing consumes fuel; when it runs out, the remaining edges fall back to `polyline`. Until sleeve routing lands ([roadmap.md](roadmap.md) M5), every `spline` edge is routed and drawn exactly as `polyline`; smoothing the routed polyline alone would overshoot its vertices, leave the viewBox and cross clusters.
- Edge labels sit at the midpoint of the longest segment, on an opaque label chip (`--merlion-edge-label-bg`), moved along the edge until they overlap no node, no cluster title, no other label and neither of the edge's own end markers (the last 10 px of the path, 10 px wide). Placement and the space reserved for a label use the chip's outer size, padding included; a gap crossed by a labelled edge also reserves 10 px per end marker. Labels of edges between neighbouring layers whose chips, centred between the edge's ends, would overlap are stacked: the gap between the layers grows to hold every chip of the group plus the markers at both ends, and each chip takes a slot sized for it and its clearance, on its own edge.
- A self-loop's label sits beyond the node's outermost loop. Several labelled self-loops on one node stack their labels along the layer axis in edge order, 8 px apart and centred on the node, and the node's extent holds the stack. They stand 8 px beyond the outermost loop, as does a single label that belongs to an inner loop; a single label of the outermost loop stands 4 px beyond it.

Edge labels wrap at the label wrap width or 150 px, whichever is narrower; a
diagram that sets a wrap width above the default 200 px wraps its edge labels at
that width.
Label chips have 6 px horizontal and 4 px vertical padding, with 4 px clearance
from surrounding geometry. On an `orthogonal` route, placement keeps a chip off the
bends of its own edge (each bend's 6 px rounded corner plus 1 px; self-loops
excepted) when a position clear of everything
else exists; otherwise a chip covers its own bend rather than another connector,
a node or a label. Placement avoids cluster borders and other connectors;
when no on-edge position clears them, a nearby position beside the connector takes
priority over an overlapping position. Labelled layer gaps reserve two chip heights,
marker space and the padding of crossed cluster boundaries. Placement is bounded by
fuel; exhausted placement retains its best available position. An edge with more
than 64 obstacles nearby draws one unit per box test made, not for a scan of them
all ([ADR-0031](adr/0031-fuel-for-scaling-paths.md)).

After unwrapped routing, adjacent-layer label chips that still collide form a group with separate slots. Only affected gaps gain the additional space those chips require. Each layout candidate permits one such repair, with a fuel limit equal to its first routing pass; without that fuel, the original candidate stands.

### 7. Clusters (subgraphs)

Clusters are laid out as compound nodes: each cluster's members occupy a contiguous span in every layer they touch, and the cluster box encloses them with 12 px padding plus the title height. An edge that crosses a cluster boundary enters or leaves through a port on the boundary. The title sits in the band at the top of the box, centred unless an edge route crosses its text or a fixed label chip covers it; it then moves along the band, within the padding, to the nearest position that leaves every crossing route room for its label chip, else to the nearest position clear of the routes themselves, else it stays centred. Edge-label chips treat titles as obstacles, like nodes.

## Rings

Laid out in layers, a cycle becomes a chain with one edge running back from its last node to its first. A flowchart draws two kinds of cycle as a ring instead: the members sit on a circle in cycle order and every cycle edge is an arc of that circle. The rationale is [ADR-0014](adr/0014-rings.md); the module is `layout/ring.rs`.

### Which cycles are rings

- A subgraph is a ring when it has no nested subgraph, has no `direction` statement of its own, holds 3 to 16 member nodes, and the edges among its members are exactly one directed cycle through all of them. A `~~~` edge, a self-loop, a chord or a second edge between two members disqualifies it.
- A connected component whose nodes are all outside every subgraph is a ring under the same rule.
- `config.merlion.rings: false` ([parser.md](parser.md#front-matter-and-directives)) lays every cycle out in layers. A `direction` statement inside a subgraph keeps that subgraph in layers.
- A state diagram never forms a ring: its lowering runs the layered engine alone ([state.md](state.md#lowering)).
- Ring membership depends on the graph alone, so a ring changes positions only; nodes, edges, labels and clusters match mermaid's as [parser.md](parser.md) requires.

### Geometry

- **Order.** Members follow the cycle from the subgraph's first declared member (for a component, the first declared node). Member `i` takes slot `(rot + i) mod n`, or `(rot − i) mod n` when mirrored.
- **Slots.** Slot `k` of `n` sits at angle `−90° + (k + φ) · 360° / n`, clockwise from the positive x axis (screen y points down), on a circle of radius `r`; `φ` is `0` (a slot at the top) or `½`. Every slot is checked as the largest member box, so every rotation and mirror image keeps the clearances below.
- **Radius.** `r` is the least radius of at least 48 px at which every pair of slot boxes is 32 px apart along x or along y; `φ` is the phase giving the smaller `r`, `0` on a tie. `r` then grows by 4 px, at most 256 times, until each arc's drawn part is at least 28 px long, the bounds of each full slot-to-slot arc overlap no nonincident slot box, and each arc label chip, with 4 px clearance, overlaps no slot box or other chip. The chip check bounds every possible midpoint after clipping smaller endpoint outlines. Sizing returns `TooLarge` with `what: "ring radius"` when the growth limit leaves a collision.
- **Arcs.** A cycle edge follows the circle from the point where it leaves its source's outline to the point where it meets its target's, the short way round, as a polyline with a point at least every 4°. Its label chip is centred on the arc's midpoint.
- **Region.** The ring's region is the box around every slot box and the circle (widened by half the largest arc chip), plus a 16 px margin on each side and, for a subgraph, the title's height above. The engine lays out the chart with each ring replaced by one rectangular node of the region's size, placed in the ring's subgraph and carrying its first member's id. A ring's subgraph keeps its title out of the engine's title band, so its cluster box is the region plus the 12 px padding; the title is centred in the region's top band and moves along it off any route or label chip, as in [7. Clusters](#7-clusters-subgraphs). Title placement checks at most 801 positions, with a step of at least 4 px, and stops at the first failed optional fuel burn, retaining the centre.
- **Turn.** After layout, each ring takes the rotation (`n` choices) and mirror image (2 choices) with the least sum of squared distances from each member to the nodes its other edges reach. In a first round, a partner in another ring counts at that ring's centre; in a second round, at its slot from the first round. Ties keep clockwise order with the first member in slot 0.

### Edges that meet a ring

- An edge between a ring member and a node outside its ring runs straight between the two outlines when the segment is at least 28 px long, passes no other node box within 6 px, crosses no arc, no title of a subgraph that is not a ring, no cluster box holding neither end, and no placed label chip. Its label chip then sits at the first of 0.5, 0.4, 0.6, 0.3, 0.7, 0.2 and 0.8 along the segment where it overlaps no node, title, chip or arc and lies wholly inside or wholly outside every cluster box. Without such a position the edge does not run straight.
- An edge that does not run straight keeps the engine's route and label up to the region's boundary. It continues straight to the member when that continuation passes the same test; otherwise it turns at the boundary, follows the margin 8 px outside the ring's box the shorter way round to where the line from the ring's centre through the member meets it, and turns in to the member's outline.
- **Fuel.** Sizing a ring draws `2n²` units plus `2n · (⌊720 / n⌋ + 41) + 3n²` per round of growth; drawing its arcs draws `2n · (⌊720 / n⌋ + 41)` once more. These are mandatory. Each edge that meets a ring draws three units per obstacle as optional fuel before the tests above; without it, the engine's route ends with a straight segment from the region's boundary to the member's outline.

## Stable layout

Formulated as the Constrained Incremental Graph Drawing Problem (C-IGDP; Charytitsch and Nascimento, 2026).

- **Hint.** The previous layout's node order per layer, keyed by source node id ([svg-output.md](svg-output.md#layout-hint)). The CLI and rehype plugin read it from the previous SVG; the core takes it as an argument. The hint is untrusted input: a malformed hint, one with an unknown version, or one larger than the node limits is discarded with `I022 LayoutHintInvalid`, never an error.
- **Direction.** With `direction: auto`, the hint's direction is kept unless it no longer fits `target_width` and the other direction does.
- **Surviving nodes.** Nodes present in both the hint and the new source whose layer is unchanged. A node whose layer changed (for example because its dominators changed) is treated as new.
- **Constraint.** Surviving nodes keep their relative order within each layer, and each moves at most `stability` positions. New nodes are inserted wherever crossings are lowest, subject to that constraint.
- **Procedure.** Phase 3 runs with the survivors' order fixed and only the new nodes free, then lets survivors move within the `stability` limit if that lowers crossings.
- **Unchanged source.** When every node survives and the fresh phase 3 already places each at its hinted position, the fresh layout is kept whole. The hint carries real-node order only, so re-ordering under it could still move dummy nodes; keeping the fresh layout makes a render hinted with its own previous SVG byte-identical to that SVG.
- **Fallback.** When fewer than 50% of the nodes survive, the hint is discarded (per component when components are packed, with `I020`/`I021` reporting the totals once) and the result is a fresh layout plus `I020 LayoutHintDiscarded`. When some but not all nodes survive, the render adds `I021 LayoutHintPartial` with the count of nodes treated as new.
- **Rings.** A ring appears in the hint as its first member, in the layer and position its node took ([Rings](#rings)); its other members are not in the hint. The cycle order and the turn place them.
- **Measure.** The benchmark reports the mean displacement of surviving nodes after a one-line edit ([benchmark.md](benchmark.md)).

## Fixed-geometry diagram types

Sequence, gantt, timeline, pie, XY, packet and kanban do no graph layout. Each has its own module that computes geometry from the model: for example, sequence participants are columns sized to their widest label and messages are rows ([sequence.md](sequence.md#layout)). These modules share the text measurement, `target_width` fitting (columns shrink to a minimum, then the SVG widens), the fuel counter and the SVG contract.

## References

- K. Sugiyama, S. Tagawa, M. Toda. *Methods for Visual Understanding of Hierarchical System Structures.* IEEE Trans. SMC, 1981.
- U. Brandes, B. Köpf. *Fast and Simple Horizontal Coordinate Assignment.* GD 2001.
- E. R. Gansner, E. Koutsofios, S. C. North, K.-P. Vo. *A Technique for Drawing Directed Graphs.* IEEE TSE, 1993.
- P. Eades, X. Lin, W. F. Smyth. *A Fast and Effective Heuristic for the Feedback Arc Set Problem.* IPL, 1993.
- V. Dujmović, S. Whitesides. *An Efficient Fixed Parameter Tractable Algorithm for 1-Sided Crossing Minimization.* Algorithmica 40:15–31, 2004. [doi:10.1007/s00453-004-1093-2](https://link.springer.com/article/10.1007/s00453-004-1093-2)
- F. V. Fomin et al. *Tight Parameterized (In)tractability of Layered Crossing Minimization: Subexponential Algorithms and Kernelization.* SODA 2026. [arXiv:2510.13335](https://arxiv.org/abs/2510.13335)
- P. Schaad, T. Ben-Nun, T. Hoefler. *VEIL: Reading Control Flow Graphs Like Code.* [arXiv:2511.05066](https://arxiv.org/abs/2511.05066)
- Z. Alsuwaykit et al. *ARCOL: Aspect Ratio Constrained Orthogonal Layout.* [arXiv:2603.29618](https://arxiv.org/abs/2603.29618)
- L. Nachmanson, X. Chen. *Browsing Large Graphs with Tile Pyramids and Sleeve Routing in the Browser.* [arXiv:2605.17498](https://arxiv.org/abs/2605.17498)
- B. C. B. Charytitsch, M. C. V. Nascimento. *… the Constrained Incremental Graph Drawing Problem.* EJOR 330(2), 2026. [arXiv:2508.15949](https://arxiv.org/abs/2508.15949)
