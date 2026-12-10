import { Effect, Exit } from "effect";
import { describe, expect, it } from "vitest";
import { compareRuns, renderComparison } from "../src/compare.ts";
import type { DiagramResult, EditResult, RendererResult, ResultsFile } from "../src/schema.ts";

const metrics = (crossings: number, maxCrossingsPerEdge: number) => ({
  nodes: 3,
  edges: 2,
  crossings,
  maxCrossingsPerEdge,
  bends: 1,
  edgeLength: 100,
  width: 500,
  height: 100,
  area: 50_000,
  aspectRatio: 5,
  labelOverlaps: 0,
  stress: 0.1,
  fits720: true,
});

/** `[crossings, max on one edge, fuel]`, or null for a failed render. */
type Drawn = readonly [number, number, number] | null;

const diag = (name: string, d: Drawn, ms = 1): DiagramResult => ({
  name,
  ok: d !== null,
  error: d === null ? "out of fuel" : null,
  ms,
  fuelUsed: d === null ? null : d[2],
  svgBytes: d === null ? 0 : 1000,
  metrics: d === null ? null : metrics(d[0], d[1]),
  compat: null,
});

const edit = (name: string, d: Drawn): EditResult => ({
  name,
  kind: "add-edge",
  ok: d !== null,
  error: d === null ? "out of fuel" : null,
  matched: 3,
  displacements: [0, 0, 0],
  fuelUsed: d === null ? null : d[2],
  metrics: d === null ? null : metrics(d[0], d[1]),
});

const results = (commit: string, renderer: RendererResult): ResultsFile => ({
  date: "2026-12-10",
  commit,
  corpus: "compat",
  corpusCommit: "98a0945",
  diagrams: renderer.diagrams.length,
  editPairs: renderer.edits.length,
  reference: "mermaid-dagre",
  renderers: [renderer],
  determinism: { status: "skipped", reason: "test", compared: 0, identical: 0, differing: [] },
});

const merlion = (diagrams: DiagramResult[], edits: EditResult[]): RendererResult => ({
  renderer: "merlion",
  version: "merlion 0.6.1",
  diagrams,
  edits,
});

const base = results(
  "aaaaaaa",
  merlion(
    [diag("a", [4, 2, 100], 1), diag("b", [4, 2, 100], 2), diag("c", [4, 2, 100], 3), diag("d", [1, 1, 50], 4)],
    [edit("a-add-edge", [2, 1, 80]), edit("b-add-edge", [2, 1, 80])],
  ),
);
const candidate = results(
  "bbbbbbb",
  merlion(
    [diag("a", [4, 1, 110], 1), diag("b", [4, 2, 100], 2), diag("c", [4, 3, 90], 5), diag("d", null)],
    [edit("a-add-edge", [2, 2, 80]), edit("b-add-edge", null)],
  ),
);

describe("compareRuns", () => {
  const cmp = Effect.runSync(compareRuns(base, candidate, "merlion"));
  const [compat, edits] = cmp.cohorts;

  it("counts each input where the candidate is lower, equal or higher", () => {
    expect(compat!.compared).toBe(3);
    expect(compat!.inputs).toBe(4);
    expect(compat!.metrics.maxCrossingsPerEdge).toEqual({ lower: 1, equal: 1, higher: 1, raised: ["c"] });
    expect(compat!.metrics.crossings).toEqual({ lower: 0, equal: 3, higher: 0, raised: [] });
    expect(compat!.fuel).toMatchObject({ lower: 1, equal: 1, higher: 1, baseMean: 100, candidateMean: 100 });
  });

  it("compares the hinted edits on the drawing of the edited source", () => {
    expect(edits!.compared).toBe(1);
    expect(edits!.metrics.maxCrossingsPerEdge.raised).toEqual(["a-add-edge"]);
    expect(edits!.lost).toEqual(["b-add-edge"]);
  });

  it("lists inputs the candidate no longer draws", () => {
    expect(compat!.lost).toEqual(["d"]);
  });

  it("reports p95 time over the compat diagrams each run drew", () => {
    expect(cmp.msP95.base).toBeCloseTo(3.85);
    expect(cmp.msP95.candidate).toBeCloseTo(4.7);
  });

  it("fails when a results file has no run of the renderer", () => {
    expect(Exit.isFailure(Effect.runSyncExit(compareRuns(base, candidate, "mermaid-elk")))).toBe(true);
  });
});

describe("renderComparison", () => {
  it("renders the cohort table and names the raised inputs", () => {
    const md = renderComparison(Effect.runSync(compareRuns(base, candidate, "merlion")));
    expect(md).toContain("| compat | 3 of 4 | 1 / 1 / 1 | 0 / 3 / 0 | 1 / 1 / 1 | 100 → 100 |");
    expect(md).toContain("| hinted edits | 1 of 2 | 0 / 0 / 1 | 0 / 1 / 0 | 0 / 1 / 0 | 80 → 80 |");
    expect(md).toContain("- compat: `c`");
    expect(md).toContain("- hinted edits: `a-add-edge`");
    expect(md).toContain("- compat: `d`");
    expect(md).not.toContain("corpora differ");
  });
});
