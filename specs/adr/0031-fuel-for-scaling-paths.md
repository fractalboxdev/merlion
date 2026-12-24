# ADR-0031: Fuel for the scaling paths, and reporting when it runs out

Date: 2026-12-24. Status: Proposed. Amends the fuel model of [ADR-0008](0008-deterministic-work-budget.md).

## Context

Large diagrams spent the default fuel on work that could not change the output, or that was charged far above what it did. The all-pairs count of crossings per segment took over half the fuel of a 500-node cyclic graph. Container fit laid out candidates that were wider than the target whatever their order. Label placement among many parallel edges ran out and left labels overlapping without saying so.

## Decision

- **Crossings per segment** are counted by two sweeps over a Fenwick tree. The charge for `n` segments between two layers is `min(n², 4 n b) + 1`, where `b` is the bit length of the lower layer's width, so no layer pair costs more than before.
- **Container fit** skips a candidate that a lower bound proves too wide: the node widths and minimum gaps of a layering, the nodes of the longest part of a wrap, or the narrowest columns of a sequence diagram. A bound never exceeds the width of the drawing it stands for, so a skipped candidate could not have been chosen. The bounds draw no fuel; each is linear in the diagram.
- **Label placement** with more than 64 boxes near an edge indexes them on a grid of at most 32 × 32 cells. It draws one unit per cell and grid entry to build, then per tried spot one unit plus one per box tested. At 64 boxes or fewer the linear scan and its charge are unchanged.
- **`I036`** is emitted once when any optional work of a flowchart, state, sequence, gantt or quadrant render was refused or skipped for lack of fuel.

## Options considered

| Option | Buys | Costs |
|---|---|---|
| **Charge the work done, and skip provably useless work** | More optional passes finish within the default fuel | Output changes for diagrams that reached the limit |
| Keep the charges and only make the code faster | No output change at the limit | The limit still cuts the same passes, so the drawings stay as they were |
| Raise the default fuel | Fewer diagrams reach the limit | Raises the worst-case render time, the bound ADR-0008 exists for |

## Criteria

Unlimited-fuel output must be byte-identical to the previous engine's, so that every difference at the default comes from the fuel limit.

## Consequences

- Diagrams that stay under the limit draw byte for byte as before; `fuel_used` falls for some of them.
- Diagrams at the limit change: passes that were cut now finish. A render can take longer than before at the same fuel, because the work it was refused is now done.
- The index lowers the units charged, not the wall-clock time of placement: the scan it replaces stopped at the first overlap and was charged for every box.
- A fit search that the sequence bound cannot close may measure the narrowest wrap once more than before.
- `tests/layout_scaling.rs` holds fuel ceilings for these paths.
