/**
 * `bench compare`: per-input comparison of one renderer across two results
 * files, usually a Merlion candidate build against the build it would replace
 * (specs/benchmark.md#comparing-two-builds). A layout change is adopted on the
 * inputs whose maximum crossings on one edge it raises, on `compat` and on the
 * hinted edits (ADR-0029). `compareRuns` and `renderComparison` are pure.
 */
import { FileSystem } from "@effect/platform";
import { Console, Effect, Option, Schema } from "effect";
import { mean, quantile } from "./metrics/metrics.ts";
import { type LayoutMetricsSchema, type RendererResult, ResultsFile } from "./schema.ts";

/** Layout metrics compared per input; lower is better for each. */
export const COMPARE_METRICS = ["maxCrossingsPerEdge", "crossings"] as const;
export type CompareMetric = (typeof COMPARE_METRICS)[number];

export interface Shift {
  /** Inputs where the candidate's value is lower, equal and higher than the base's. */
  readonly lower: number;
  readonly equal: number;
  readonly higher: number;
  /** Names of the inputs counted in `higher`, sorted. */
  readonly raised: readonly string[];
}

export interface CohortComparison {
  readonly cohort: "compat" | "hinted edits";
  /** Inputs in the candidate run. */
  readonly inputs: number;
  /** Inputs both runs drew with layout metrics. */
  readonly compared: number;
  readonly metrics: Readonly<Record<CompareMetric, Shift>>;
  /** Over compared inputs with fuel in both runs. */
  readonly fuel: Shift & { readonly baseMean: number | null; readonly candidateMean: number | null };
  /** Inputs the base drew and the candidate did not, sorted. */
  readonly lost: readonly string[];
}

export interface Comparison {
  readonly renderer: string;
  readonly base: { readonly commit: string; readonly version: string; readonly corpusCommit: string };
  readonly candidate: { readonly commit: string; readonly version: string; readonly corpusCommit: string };
  readonly cohorts: readonly CohortComparison[];
  /** p95 render milliseconds over the `compat` diagrams each run drew; hinted edit times include process start-up and are left out. */
  readonly msP95: { readonly base: number | null; readonly candidate: number | null };
}

type Metrics = typeof LayoutMetricsSchema.Type;

interface Input {
  readonly name: string;
  readonly ok: boolean;
  readonly fuelUsed: number | null;
  readonly metrics: Metrics | null;
}

const shift = (pairs: ReadonlyArray<readonly [string, number, number]>): Shift => {
  let lower = 0;
  let equal = 0;
  const raised: string[] = [];
  for (const [name, cand, base] of pairs) {
    if (cand < base) lower++;
    else if (cand === base) equal++;
    else raised.push(name);
  }
  raised.sort();
  return { lower, equal, higher: raised.length, raised };
};

const compareCohort = (
  cohort: CohortComparison["cohort"],
  candidate: readonly Input[],
  base: readonly Input[],
): CohortComparison => {
  const baseBy = new Map(base.map((x) => [x.name, x]));
  const both = candidate.flatMap((c) => {
    const b = baseBy.get(c.name);
    return b !== undefined && c.metrics !== null && b.metrics !== null ? [{ name: c.name, c, b, cm: c.metrics, bm: b.metrics }] : [];
  });
  const metrics = Object.fromEntries(
    COMPARE_METRICS.map((m) => [m, shift(both.map((x) => [x.name, x.cm[m], x.bm[m]] as const))]),
  ) as Record<CompareMetric, Shift>;
  const fuelled = both.flatMap((x) => (x.c.fuelUsed !== null && x.b.fuelUsed !== null ? [[x.name, x.c.fuelUsed, x.b.fuelUsed] as const] : []));
  const lost = candidate
    .filter((c) => !c.ok && baseBy.get(c.name)?.ok === true)
    .map((c) => c.name)
    .sort();
  return {
    cohort,
    inputs: candidate.length,
    compared: both.length,
    metrics,
    fuel: { ...shift(fuelled), baseMean: mean(fuelled.map((x) => x[2])), candidateMean: mean(fuelled.map((x) => x[1])) },
    lost,
  };
};

export class RendererMissing extends Schema.TaggedError<RendererMissing>()("RendererMissing", { message: Schema.String }) {}

const pick = (res: ResultsFile, renderer: string, role: string): Effect.Effect<RendererResult, RendererMissing> => {
  const r = res.renderers.find((x) => x.renderer === renderer);
  return r === undefined
    ? Effect.fail(new RendererMissing({ message: `${role} results file (${res.commit}) has no ${renderer} run` }))
    : Effect.succeed(r);
};

export const compareRuns = (base: ResultsFile, candidate: ResultsFile, renderer: string) =>
  Effect.gen(function* () {
    const b = yield* pick(base, renderer, "base");
    const c = yield* pick(candidate, renderer, "candidate");
    const drawnMs = (r: RendererResult) => quantile(r.diagrams.filter((d) => d.ok).map((d) => d.ms), 0.95);
    const comparison: Comparison = {
      renderer,
      base: { commit: base.commit, version: b.version, corpusCommit: base.corpusCommit },
      candidate: { commit: candidate.commit, version: c.version, corpusCommit: candidate.corpusCommit },
      cohorts: [compareCohort("compat", c.diagrams, b.diagrams), compareCohort("hinted edits", c.edits, b.edits)],
      msP95: { base: drawnMs(b), candidate: drawnMs(c) },
    };
    return comparison;
  });

// ---------------------------------------------------------------------------
// Markdown.

const LABELS: Readonly<Record<CompareMetric, string>> = {
  maxCrossingsPerEdge: "Max crossings on one edge",
  crossings: "Crossings",
};

const cell = (s: Shift): string => `${s.lower} / ${s.equal} / ${s.higher}`;
const num = (x: number | null, digits: number): string => (x === null ? "–" : x.toFixed(digits));

export const renderComparison = (cmp: Comparison): string => {
  const lines: string[] = [];
  lines.push(`# ${cmp.renderer}: \`${cmp.base.commit}\` → \`${cmp.candidate.commit}\``);
  lines.push("");
  lines.push(
    `Base \`${cmp.base.commit}\` (${cmp.base.version}), candidate \`${cmp.candidate.commit}\` (${cmp.candidate.version}). ` +
      "Each cell counts inputs where the candidate is lower / equal / higher than the base.",
  );
  if (cmp.base.corpusCommit !== cmp.candidate.corpusCommit) {
    lines.push("");
    lines.push(
      `The corpora differ (\`${cmp.base.corpusCommit}\` and \`${cmp.candidate.corpusCommit}\`): only inputs with the same name in both runs are compared.`,
    );
  }
  lines.push("");
  lines.push(`| Cohort | Compared | ${COMPARE_METRICS.map((m) => LABELS[m]).join(" | ")} | Fuel | Mean fuel |`);
  lines.push(`|---|---|${COMPARE_METRICS.map(() => "---|").join("")}---|---|`);
  for (const c of cmp.cohorts) {
    const metricCells = COMPARE_METRICS.map((m) => cell(c.metrics[m])).join(" | ");
    lines.push(
      `| ${c.cohort} | ${c.compared} of ${c.inputs} | ${metricCells} | ${cell(c.fuel)} | ${num(c.fuel.baseMean, 0)} → ${num(c.fuel.candidateMean, 0)} |`,
    );
  }
  lines.push("");
  lines.push(`Render time p95 over \`compat\`: ${num(cmp.msP95.base, 3)} → ${num(cmp.msP95.candidate, 3)} ms.`);
  const raised = cmp.cohorts.filter((c) => c.metrics.maxCrossingsPerEdge.higher > 0);
  if (raised.length > 0) {
    lines.push("");
    lines.push("## Inputs with more crossings on one edge");
    lines.push("");
    for (const c of raised) lines.push(`- ${c.cohort}: ${c.metrics.maxCrossingsPerEdge.raised.map((n) => `\`${n}\``).join(", ")}`);
  }
  const lost = cmp.cohorts.filter((c) => c.lost.length > 0);
  if (lost.length > 0) {
    lines.push("");
    lines.push("## Inputs the candidate no longer draws");
    lines.push("");
    for (const c of lost) lines.push(`- ${c.cohort}: ${c.lost.map((n) => `\`${n}\``).join(", ")}`);
  }
  lines.push("");
  return lines.join("\n");
};

const readResults = (file: string) =>
  Effect.gen(function* () {
    const fs = yield* FileSystem.FileSystem;
    const text = yield* fs.readFileString(file);
    return yield* Schema.decodeUnknown(Schema.parseJson(ResultsFile))(text);
  });

export const compare = (baseFile: string, candidateFile: string, renderer: string, output: Option.Option<string>) =>
  Effect.gen(function* () {
    const fs = yield* FileSystem.FileSystem;
    const cmp = yield* compareRuns(yield* readResults(baseFile), yield* readResults(candidateFile), renderer);
    const md = renderComparison(cmp);
    if (Option.isSome(output)) yield* fs.writeFileString(output.value, md);
    else yield* Console.log(md);
    return cmp;
  });
