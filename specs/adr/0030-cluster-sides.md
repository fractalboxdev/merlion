# ADR-0030: A cluster-sides pass for long edges between sibling clusters

Date: 2026-12-12. Status: Accepted.

## Context

A long edge runs through one dummy node per layer it crosses, and each dummy belongs to the lowest cluster that holds both ends of the edge. Inside that cluster, the dummy sits beside the boxes of the sibling clusters in its layer, and its side decides whether the edge passes the boxes or cuts through them. Pass 1 chooses that side when it merges a layer's own nodes with its child clusters by key, and the key of a dummy is the position of one neighbour, the one above on a downward sweep and the one below on an upward sweep. Transposition and passes 2 and 3 swap only nodes of the same innermost cluster, so none of them carries a dummy across a box. The crossing count ignores boxes, so it cannot tell the two sides apart.

On a diagram of zones, an edge from a node inside one zone to a node left of every zone could leave on the right, run down the right of the outer box, and cross the whole box back to the left. The state fixture `payment-authorization` drew a transition through the `ThreeDS` box for the same reason.

## Decision

Add pass 4, cluster sides, after the local pass ([layout.md § 3](../layout.md#3-crossing-minimisation)). For each dummy, the pass tries every position that puts a different set of sibling boxes on its left. A position scores the crossings of the dummy's segments with other segments, plus 2 for every box a segment passes through: both layers hold the cluster, neither end is inside it, and the ends lie on opposite sides. Moving a dummy changes no other segment's crossings or boxes, so the score difference equals the drawing's. A move is kept when it lowers the score. Rounds alternate downwards and upwards, at most 4, until one moves nothing. The pass draws optional fuel.

## Options considered

| Option | Benefit | Cost |
|---|---|---|
| **Pass 4: move dummies across sibling boxes on crossings plus box passes** | Exact local score; acts only on dummies with a sibling box in their layer | One more optional pass to maintain |
| Count box passes in pass 1's choice of the best order | No new pass | Pass 1 still has no move that carries a dummy across a box; the objective of the mandatory pass changes for every diagram with clusters |
| Key dummies by both neighbours in the sweeps | No new pass | Changes the sweep order of every long edge, with or without clusters, and still ignores boxes |
| Lay out each cluster on its own and place the result as one node | Compact boxes | Replaces the layering model and the stable-layout hint |

## Criteria

Routed crossings and the maximum crossings on one edge must not rise on the `compat` and hinted-edit cohorts (`pnpm bench compare`, [benchmark.md](../benchmark.md#comparing-two-builds)). Measured against `dbb798f`:

| Cohort | Max crossings on one edge (lower / equal / higher) | Crossings | Fuel | Mean fuel |
|---|---|---|---|---|
| compat | 0 / 384 / 0 | 0 / 384 / 0 | 0 / 361 / 23 | 2,826 → 2,836 |
| hinted edits | 0 / 106 / 0 | 0 / 106 / 0 | 0 / 97 / 9 | 31,520 → 31,557 |

Render time p95 over `compat`: 0.641 → 0.614 ms.

## Consequences

Of 560 sources (390 `compat` flowcharts, 117 `compat-state` diagrams and 53 flowchart, state and ring fixtures), 3 draw differently. In the fixtures `nested-architecture` and `payment-authorization`, an edge that crossed a box now runs around it, and the drawings are 24 px and 162 px narrower. `compat-state`'s `e2e-v2-should-render-edge-labels-correctly` takes other sides for its long transitions and grows 24 px wider and 26 px taller.

The pass decides sides; it does not shorten a box. A box spans every layer its members occupy, and a diagram whose clusters span many layers stays tall.
