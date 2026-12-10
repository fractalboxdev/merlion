# ADR-0029: Adjacent swaps for local crossing minimisation

Date: 2026-12-08. Status: Accepted.

## Context

Merlion's layered layout balances crossings, stable ordering from hints, and
bounded work. Giannopoulos et al.'s Algorithm A gives a 3-approximation for the
maximum crossings per edge in a straight-line, two-layer drawing with one layer
fixed. Merlion evaluates layout under cluster and hint constraints before
routing edges. [ISAAC 2026, Algorithm A and Theorem 9](https://doi.org/10.4230/LIPIcs.ISAAC.2026.31)

## Decision

Use the weighted-median layer sweeps with barycenter tie-breaking and the
adjacent-swap pass for the local crossing objective. The local pass keeps an
allowed swap when the total crossings stay constant and the maximum crossings
on a segment in the affected gaps falls. [Crossing minimisation](../layout.md#3-crossing-minimisation)

## Options considered

| Option | Benefit | Cost |
|---|---|---|
| **Retain weighted medians and adjacent swaps** | Preserves the reference output and fuel behaviour | Forfeits the measured crossing improvements on three documentation diagrams |
| Use Algorithm A in the main sweep | Reduced maximum routed crossings per edge on 3 of 141 documentation diagrams | Raised the same metric on 6 of 106 hinted edits and 3 of 390 compatibility inputs. Documentation p95 rose from 3.960 to 4.408 ms |
| Add a guarded Algorithm A refinement | Preserves the local objective and total segment crossings for accepted moves | Produced identical SVG output at default fuel across 688 inputs. At reduced fuel, 23 outputs changed despite unchanged render success |

## Criteria

The maximum routed crossings per edge on hinted edits and compatibility inputs
decides adoption. The native comparison uses Merlion 0.5.0 at `19db4f1`.
The measured p95 applies to that native benchmark. The 141 documentation
diagrams are flowcharts from this repository's documentation and from the
specifications of other projects; they inform the comparison but are not in the
bench, and adoption does not depend on them.

## Consequences

Merlion retains its reference drawing order and work accounting. A future
one-sided ordering candidate needs routed crossing and fuel comparisons on the
same hinted and compatibility cohorts, which `pnpm bench compare` reports
([benchmark.md](../benchmark.md#comparing-two-builds)).

The adjacent-swap pass acts on dense graphs only. With it disabled, every
compatibility input, hinted edit and documentation diagram draws byte for byte
the same. On 46 synthetic three-level meshes of up to 144 nodes and 864 edges,
it changes 6 drawings: it lowers the busiest routed edge of the densest mesh
from 92 to 87 crossings and raises it on none. The pass costs about 1% more
fuel on compatibility inputs and about 4% more on the meshes.
