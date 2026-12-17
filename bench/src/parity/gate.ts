/**
 * `bench parity`: the stylesheet parity gate of specs/benchmark.md.
 *
 * For every compat diagram plus the role fixtures in `fixtures/roles/`, and every theme of
 * `fixtures/parity.css` (compiled with `merlion css --strict`), the reference is the plain
 * SVG inlined in Chromium with the compiled CSS linked and `data-theme` on the host. Three
 * targets must match it:
 *
 *   1. the baked SVG (`render --css --theme`) inlined with no host CSS;
 *   2. the baked SVG with its `<style>` removed (presentation attributes only);
 *   3. the baked SVG rasterised by rsvg-convert, compared by pixels sampled inside each
 *      shape, stroke and marker against a screenshot of the reference, and by glyph colour
 *      inside each text run's box (skipped when rsvg-convert is not on PATH).
 *
 * Chromium's computed fill and stroke are normalised to 8-bit sRGB through a canvas
 * `fillStyle` round trip and compared to ±1 per channel, with dash arrays and the
 * opacity product. Also checks that every named theme of `merlion-themes.css` bakes with
 * no warning.
 */
import { Command, FileSystem, Path } from "@effect/platform";
import { Array as Arr, Console, Effect, Option, Pool, Schema } from "effect";
import { spawnSync, type SpawnSyncReturns } from "node:child_process";
import { readFileSync } from "node:fs";
import { chromium, type Page } from "playwright";
import { COMPAT_DIR, MERLION_BIN, REPO_DIR } from "../paths.ts";
import { parseBatchSummary } from "../renderers/merlion.ts";
import {
  type Comparison,
  compareElements,
  compareInk,
  comparePixels,
  type InkSample,
  type ElementRecord,
  type Mismatch,
  normaliseDash,
  type PixelSample,
  type Rgba,
  sameColour,
  themesOf,
  uniformAt,
} from "./compare.ts";
import { decodePng } from "./png.ts";

export class ParityFailed extends Schema.TaggedError<ParityFailed>()("ParityFailed", {
  message: Schema.String,
}) {}

/** Device pixels per CSS pixel for the screenshot and the rsvg-convert raster. */
const SCALE = 2;
const TOLERANCE = 1;
/** Per channel, for glyph pixels: both rasterisers draw fully covered glyph pixels in the
 * text colour, but antialiasing leaves few of them, so the ink test allows more. */
const INK_TOLERANCE = 8;
const CHUNK = 20;
const HOST = "http://parity.test";

const PARITY_CSS = "bench/fixtures/parity.css";
const THEMES_CSS = "packages/merlion-themes/merlion-themes.css";
const ROLES_DIR = "bench/fixtures/roles";

interface ProbeElement {
  readonly index: number;
  readonly tag: string;
  readonly kind: string;
  readonly label: string;
  readonly fill: Rgba | null;
  readonly stroke: Rgba | null;
  readonly strokeWidth: number;
  readonly dash: string;
  readonly opacity: number;
}

interface ProbeSample {
  readonly index: number;
  readonly paint: "fill" | "stroke";
  /** CSS pixels relative to the diagram's container. */
  readonly x: number;
  readonly y: number;
}

interface ProbeInk {
  readonly index: number;
  /** CSS pixels relative to the diagram's container. */
  readonly x0: number;
  readonly y0: number;
  readonly x1: number;
  readonly y1: number;
}

interface ProbeDiagram {
  readonly name: string;
  readonly svgId: string;
  readonly elements: readonly ProbeElement[];
  readonly samples: readonly ProbeSample[];
  readonly inks: readonly ProbeInk[];
}

const toRecord = (e: ProbeElement): ElementRecord => ({
  index: e.index,
  tag: e.tag,
  kind: e.kind,
  label: e.label,
  props: { fill: e.fill, stroke: e.stroke, dash: normaliseDash(e.dash), opacity: Math.round(e.opacity * 1000) / 1000 },
});

export interface TargetTally {
  compared: number;
  mismatches: (Mismatch & { diagram: string; theme: string })[];
}

const tally = (): TargetTally => ({ compared: 0, mismatches: [] });

const add = (t: TargetTally, c: Comparison, diagram: string, theme: string) => {
  t.compared += c.compared;
  for (const m of c.mismatches) t.mismatches.push({ ...m, diagram, theme });
};

const viewBox = (svg: string): { w: number; h: number } => {
  const m = /viewBox="[-\d.]+ [-\d.]+ ([\d.]+) ([\d.]+)"/.exec(svg);
  return { w: Number(m?.[1] ?? 100), h: Number(m?.[2] ?? 100) };
};

const withoutStyle = (svg: string): string => svg.replace(/<style>[\s\S]*?<\/style>/, "");

const pageHtml = (theme: string | null, linkCss: boolean, diagrams: readonly { name: string; svg: string }[]): string => {
  let top = 0;
  const blocks = diagrams.map(({ name, svg }) => {
    const { w, h } = viewBox(svg);
    const block = `<div class="parity-d" data-name="${name}" style="top:${top}px;width:${Math.ceil(w)}px;height:${Math.ceil(h)}px">${svg}</div>`;
    top += Math.ceil(h) + 16;
    return block;
  });
  return [
    "<!doctype html>",
    theme === null ? "<html>" : `<html data-theme="${theme}">`,
    "<head><meta charset='utf-8'>",
    linkCss ? `<link rel="stylesheet" href="${HOST}/page.css">` : "",
    "<style>html,body{margin:0;background:#fff}.parity-d{position:absolute;left:0}.parity-d>svg{display:block}</style>",
    "</head><body>",
    ...blocks,
    "</body></html>",
  ].join("\n");
};

const PROBE = readFileSync(new URL("./probe.js", import.meta.url), "utf8");

const load = async (page: Page, html: string, css: string, size: { width: number; height: number }): Promise<void> => {
  await page.setViewportSize({ width: Math.max(1600, size.width), height: Math.max(1200, size.height) });
  await page.unroute(`${HOST}/**`);
  await page.route(`${HOST}/**`, (route) => {
    const url = route.request().url();
    if (url.endsWith("/page.css")) return route.fulfill({ contentType: "text/css", body: css });
    return route.fulfill({ contentType: "text/html", body: html });
  });
  await page.goto(`${HOST}/index.html`, { waitUntil: "load" });
  await page.addScriptTag({ content: PROBE });
};

export const probesMatch = (expected: readonly { name: string }[], actual: readonly { name: string }[]) =>
  actual.length === expected.length && expected.every((d, i) => actual[i]?.name === d.name);

const probe = async (page: Page, withSamples: boolean, expected: readonly { name: string }[]): Promise<ProbeDiagram[]> => {
  const actual = await page.evaluate((w) => (window as unknown as { parityProbe: (w: boolean) => ProbeDiagram[] }).parityProbe(w), withSamples);
  if (!probesMatch(expected, actual)) throw new Error("diagram names or count differ from the input batch");
  return actual;
};

export const batchFailure = (
  run: Pick<SpawnSyncReturns<string>, "status" | "signal" | "error" | "stdout">,
  names: readonly string[],
): string | undefined => {
  if (run.error) return run.error.message;
  if (run.signal) return `signal ${run.signal}`;
  if (run.status !== 0 && run.status !== 1) return `exit ${run.status}`;
  const summary = parseBatchSummary(run.stdout);
  if (summary.size !== names.length || names.some((name) => !summary.has(name))) return "incomplete batch summary";
  if (run.status === 1 && ![...summary.values()].some((d) => !d.ok)) return "exit 1 without a diagram failure";
  return undefined;
};

export interface ParityResult {
  readonly diagrams: number;
  readonly themes: readonly string[];
  readonly elements: number;
  readonly notRendered: readonly string[];
  readonly baked: TargetTally;
  readonly attributes: TargetTally;
  readonly rsvg:
    | (TargetTally & {
        sampledElements: number;
        unsampledElements: number;
        rejectedSamples: number;
        unsampledByKind: Record<string, number>;
        /** Text runs compared by ink, and those whose reference shows no full glyph pixel. */
        textCompared: number;
        textRejected: number;
      })
    | null;
  readonly themesCssBaked: readonly string[];
}

export const summarise = (r: ParityResult): string => {
  const line = (name: string, t: TargetTally, unit: string) => `  ${name}: ${t.compared} ${unit}, ${t.mismatches.length} mismatches`;
  return [
    `parity: ${r.diagrams} diagrams x ${r.themes.length} themes (${r.themes.join(", ")}), ${r.elements} reference elements, ${r.notRendered.length} not rendered`,
    line("baked, no host CSS", r.baked, "properties"),
    line("baked, <style> removed", r.attributes, "properties"),
    r.rsvg === null
      ? "  rsvg-convert: skipped (not on PATH)"
      : `${line("rsvg-convert", r.rsvg, "pixel samples and text runs")} (${r.rsvg.sampledElements} elements sampled, ${r.rsvg.unsampledElements} shapes/strokes/markers without a clear sample, ${r.rsvg.rejectedSamples} samples rejected as occluded or antialiased; ${r.rsvg.textCompared} text runs compared by glyph colour, ${r.rsvg.textRejected} without a full glyph pixel in the reference)`,
    `  merlion-themes.css: ${r.themesCssBaked.length} named themes bake with no warning (${r.themesCssBaked.join(", ")})`,
  ].join("\n");
};

export const emptyCounts = (rsvg: boolean) => ({
  diagrams: 0,
  elements: 0,
  notRendered: new Set<string>(),
  baked: tally(),
  attributes: tally(),
  rsvg: rsvg
    ? { ...tally(), sampledElements: 0, unsampledElements: 0, rejectedSamples: 0, unsampledByKind: {} as Record<string, number>, textCompared: 0, textRejected: 0 }
    : null,
});

type Counts = ReturnType<typeof emptyCounts>;

const mergeTally = (total: TargetTally, part: TargetTally) => {
  total.compared += part.compared;
  for (const mismatch of part.mismatches) total.mismatches.push(mismatch);
};

export const mergeCounts = (total: Counts, part: Counts) => {
  total.diagrams += part.diagrams;
  total.elements += part.elements;
  for (const name of part.notRendered) total.notRendered.add(name);
  mergeTally(total.baked, part.baked);
  mergeTally(total.attributes, part.attributes);
  if (total.rsvg && part.rsvg) {
    mergeTally(total.rsvg, part.rsvg);
    for (const k of ["sampledElements", "unsampledElements", "rejectedSamples", "textCompared", "textRejected"] as const) {
      total.rsvg[k] += part.rsvg[k];
    }
    for (const [kind, count] of Object.entries(part.rsvg.unsampledByKind)) {
      total.rsvg.unsampledByKind[kind] = (total.rsvg.unsampledByKind[kind] ?? 0) + count;
    }
  }
};

export const checkTheme = <E, R>(
  chunks: readonly (readonly string[])[],
  workers: number,
  theme: string,
  requireRsvg: boolean,
  check: (chunk: readonly string[]) => Effect.Effect<Counts, E, R>,
) => Effect.gen(function* () {
  const parts = yield* Effect.forEach(chunks, check, { concurrency: workers });
  const counts = emptyCounts(parts.some((part) => part.rsvg !== null));
  for (const [i, part] of parts.entries()) {
    // Missing SVGs are detected before the browser comparisons. Restore their input order.
    const inputs = chunks[i]!;
    part.baked.mismatches.sort((a, b) => inputs.indexOf(a.diagram) - inputs.indexOf(b.diagram));
    mergeCounts(counts, part);
  }
  if (!counts.baked.compared || !counts.attributes.compared || (requireRsvg && !counts.rsvg?.compared)) {
    return yield* new ParityFailed({ message: `No comparisons for a required target [${theme}]: ${JSON.stringify(counts)}` });
  }
  return counts;
});

export const parity = (opts: { readonly limit: Option.Option<number>; readonly requireRsvg: boolean; readonly workers: number }) =>
  Effect.gen(function* () {
    const fs = yield* FileSystem.FileSystem;
    const path = yield* Path.Path;
    const fail = (message: string) => new ParityFailed({ message });
    if (!(yield* fs.exists(MERLION_BIN))) return yield* fail("target/release/merlion not built (cargo build --release -p merlion-cli)");

    const run = (...args: string[]) =>
      Command.make(MERLION_BIN, ...args).pipe(Command.workingDirectory(REPO_DIR), Command.stderr("inherit"), Command.exitCode);
    const runCapture = (...args: string[]) =>
      Effect.sync(() => {
        const r = spawnSync(MERLION_BIN, args, { cwd: REPO_DIR, encoding: "utf8" });
        return { stderr: r.stderr ?? "", code: r.status ?? 1 };
      });

    const work = path.join(REPO_DIR, "target", "parity");
    const rel = (p: string) => path.relative(REPO_DIR, p);
    if (yield* fs.exists(work)) yield* fs.remove(work, { recursive: true });
    yield* fs.makeDirectory(path.join(work, "src"), { recursive: true });

    // Inputs: the compat corpus plus the role fixtures, in one directory for --batch.
    const compat = (yield* fs.readDirectory(COMPAT_DIR)).filter((f) => f.endsWith(".mmd")).sort();
    const roles = (yield* fs.readDirectory(path.join(REPO_DIR, ROLES_DIR))).filter((f) => f.endsWith(".mmd")).sort();
    const allNames: string[] = [];
    for (const f of roles) {
      yield* fs.copyFile(path.join(REPO_DIR, ROLES_DIR, f), path.join(work, "src", `roles-${f}`));
      allNames.push(`roles-${f.slice(0, -4)}`);
    }
    for (const f of compat) {
      yield* fs.copyFile(path.join(COMPAT_DIR, f), path.join(work, "src", f));
      allNames.push(f.slice(0, -4));
    }
    const names = Option.match(opts.limit, { onNone: () => allNames, onSome: (n) => allNames.slice(0, n) });

    // The gate's stylesheet compiles with no dropped declaration.
    const pageCssPath = path.join(work, "page.css");
    if ((yield* run("css", "--strict", PARITY_CSS, "-o", rel(pageCssPath))) !== 0) {
      return yield* fail(`${PARITY_CSS} does not compile under --strict`);
    }
    const pageCss = yield* fs.readFileString(pageCssPath);
    const themes = themesOf(pageCss);

    // Every named theme of merlion-themes.css bakes with no warning.
    if ((yield* run("css", "--strict", THEMES_CSS, "-o", rel(path.join(work, "themes.css")))) !== 0) {
      return yield* fail(`${THEMES_CSS} does not compile under --strict`);
    }
    const themesCssBaked: string[] = [];
    for (const t of themesOf(yield* fs.readFileString(path.join(work, "themes.css")))) {
      if (t === null) continue;
      const probeSrc = path.join(REPO_DIR, ROLES_DIR, roles[0] ?? "");
      const { stderr, code } = yield* runCapture("render", rel(probeSrc), "-o", rel(path.join(work, `themes-${t}.svg`)), "--no-hint", "--css", THEMES_CSS, "--theme", t);
      const stylesheetWarnings = stderr.split("\n").filter((l) => l.startsWith(THEMES_CSS) && / (warning|error) /.test(l));
      if (code !== 0 || stylesheetWarnings.length > 0) {
        return yield* fail(`merlion-themes.css theme ${t} does not bake cleanly: ${stylesheetWarnings.join("; ") || `exit ${code}`}`);
      }
      themesCssBaked.push(t);
    }

    // The batch includes all files, even when --limit narrows browser comparisons.
    const batch = (out: string, ...extra: string[]) =>
      Effect.gen(function* () {
        const result = spawnSync(MERLION_BIN, ["render", "--batch", rel(path.join(work, "src")), "-o", rel(out), "--no-hint", "--json-summary", ...extra], {
          cwd: REPO_DIR, stdio: ["ignore", "pipe", "ignore"], encoding: "utf8", maxBuffer: 16 * 1024 * 1024,
        });
        const error = batchFailure(result, allNames);
        if (error) return yield* fail(`batch ${rel(out)}: ${error}`);
      });
    const plainDir = path.join(work, "plain");
    yield* batch(plainDir);
    const themeKey = (t: string | null) => t ?? "root";
    for (const t of themes) {
      yield* batch(path.join(work, `baked-${themeKey(t)}`), "--css", PARITY_CSS, ...(t === null ? [] : ["--theme", t]));
    }

    const readSvg = (dir: string, name: string) =>
      Effect.gen(function* () {
        const f = path.join(dir, `${name}.svg`);
        return (yield* fs.exists(f)) ? Option.some(yield* fs.readFileString(f)) : Option.none<string>();
      });

    const rsvgAvailable = (yield* Command.make("which", "rsvg-convert").pipe(Command.stdout("pipe"), Command.exitCode, Effect.orElseSucceed(() => 1))) === 0;

    if (!rsvgAvailable && opts.requireRsvg) return yield* fail("rsvg-convert is not on PATH (--require-rsvg)");

    const total = emptyCounts(rsvgAvailable);

    const browser = yield* Effect.acquireRelease(
      Effect.tryPromise({ try: () => chromium.launch(process.env.MERLION_BENCH_CHROMIUM ? { executablePath: process.env.MERLION_BENCH_CHROMIUM } : {}), catch: (e) => fail(`chromium launch failed: ${String(e)}`) }),
      (b) => Effect.promise(() => b.close()),
    );
    const newPage = (scale: number) =>
      Effect.tryPromise({
        try: async () => {
          const ctx = await browser.newContext({ deviceScaleFactor: scale, colorScheme: "light", viewport: { width: 1600, height: 1200 } });
          return ctx.newPage();
        },
        catch: (e) => fail(`page: ${String(e)}`),
      });
    const chunks = Arr.chunksOf(names, CHUNK);
    const workers = Math.min(opts.workers, Math.max(1, chunks.length));
    const pages = yield* Pool.make({
      acquire: Effect.all({ refPage: newPage(SCALE), plainPage: newPage(1) }),
      size: workers,
    });
    const promise = <A>(what: string, f: () => Promise<A>) => Effect.tryPromise({ try: f, catch: (e) => fail(`${what}: ${String(e)}`) });

    for (const theme of themes) {
      const key = themeKey(theme);
      const bakedDir = path.join(work, `baked-${key}`);
      const pngDir = path.join(work, `png-${key}`);
      yield* fs.makeDirectory(pngDir, { recursive: true });
      const checkChunk = (inputs: readonly string[]) => Effect.gen(function* () {
        const result = emptyCounts(rsvgAvailable);
        const chunk: { name: string; plain: string; baked: string }[] = [];
        for (const name of inputs) {
          const plain = yield* readSvg(plainDir, name);
          const baked = yield* readSvg(bakedDir, name);
          if (Option.isNone(plain) && Option.isNone(baked)) {
            result.notRendered.add(name);
            continue;
          }
          if (Option.isNone(plain) || Option.isNone(baked)) {
            result.baked.mismatches.push({ diagram: name, theme: key, label: "diagram", property: "rendered", reference: String(Option.isSome(plain)), target: String(Option.isSome(baked)) });
            continue;
          }
          chunk.push({ name, plain: plain.value, baked: baked.value });
        }
        if (chunk.length === 0) return result;
        const { refPage, plainPage } = yield* Pool.get(pages);
        const size = chunk.reduce(
          (acc, d) => {
            const { w, h } = viewBox(d.plain);
            return { width: Math.max(acc.width, Math.ceil(w)), height: Math.max(acc.height, Math.ceil(h)) };
          },
          { width: 0, height: 0 },
        );

        yield* promise("reference page", () => load(refPage, pageHtml(theme, true, chunk.map((d) => ({ name: d.name, svg: d.plain }))), pageCss, size));
        const reference = yield* promise("reference probe", () => probe(refPage, rsvgAvailable, chunk));
        yield* promise("baked page", () => load(plainPage, pageHtml(theme, false, chunk.map((d) => ({ name: d.name, svg: d.baked }))), pageCss, size));
        const baked = yield* promise("baked probe", () => probe(plainPage, false, chunk));
        yield* promise("attribute page", () => load(plainPage, pageHtml(theme, false, chunk.map((d) => ({ name: d.name, svg: withoutStyle(d.baked) }))), pageCss, size));
        const attributes = yield* promise("attribute probe", () => probe(plainPage, false, chunk));

        for (const [i, d] of chunk.entries()) {
          const ref = reference[i];
          if (ref === undefined) return yield* fail(`Missing reference probe for ${d.name} [${key}]`);
          const refRecords = ref.elements.map(toRecord);
          if (theme === themes[0]) {
            result.diagrams += 1;
          }
          result.elements += refRecords.length;
          add(result.baked, compareElements(refRecords, (baked[i]?.elements ?? []).map(toRecord), TOLERANCE), d.name, key);
          add(result.attributes, compareElements(refRecords, (attributes[i]?.elements ?? []).map(toRecord), TOLERANCE), d.name, key);

          if (result.rsvg !== null) {
            const pngPath = path.join(pngDir, `${d.name}.png`);
            const [png, code] = yield* Effect.all([
              promise("screenshot", () => refPage.locator(".parity-d").nth(i).screenshot({ animations: "disabled" })),
              Command.make("rsvg-convert", "-z", String(SCALE), "-f", "png", "-o", pngPath, path.join(bakedDir, `${d.name}.svg`)).pipe(
                Command.exitCode,
                Effect.orElseSucceed(() => 1),
              ),
            ], { concurrency: 2 });
            if (code !== 0) {
              result.rsvg.mismatches.push({ diagram: d.name, theme: key, label: "diagram", property: "rsvg-convert", reference: "rendered", target: `exit ${code}` });
              continue;
            }
            const shot = decodePng(png);
            const raster = decodePng(new Uint8Array(yield* fs.readFile(pngPath)));
            const samples: PixelSample[] = [];
            const sampled = new Set<number>();
            for (const s of ref.samples) {
              const x = Math.floor(s.x * SCALE);
              const y = Math.floor(s.y * SCALE);
              const e = ref.elements[s.index];
              if (e === undefined) continue;
              const paint = s.paint === "fill" ? e.fill : e.stroke;
              const solid = paint !== null && paint[3] === 255 && e.opacity === 1;
              const o = (y * shot.width + x) * 4;
              const px: Rgba = [shot.rgba[o] ?? 0, shot.rgba[o + 1] ?? 0, shot.rgba[o + 2] ?? 0, shot.rgba[o + 3] ?? 0];
              // A sample counts only where the reference shows the element's own paint
              // (opaque) or a flat area (translucent), so occlusion and antialiasing are excluded.
              const clear = solid ? sameColour(px, paint, TOLERANCE) : s.paint === "fill" && uniformAt(shot, x, y, 1);
              if (!clear) {
                result.rsvg.rejectedSamples += 1;
                continue;
              }
              sampled.add(s.index);
              samples.push({ label: `${e.label} ${s.paint}`, x, y });
            }
            add(result.rsvg, comparePixels(shot, raster, samples, TOLERANCE), d.name, key);
            // Text: the glyph colour must appear inside each run's box in both rasters.
            const inks: InkSample[] = [];
            for (const k of ref.inks) {
              const e = ref.elements[k.index];
              if (e === undefined || e.fill === null || e.fill[3] !== 255 || e.opacity !== 1) continue;
              inks.push({ label: `${e.label} text`, expected: e.fill, x0: k.x0 * SCALE, y0: k.y0 * SCALE, x1: k.x1 * SCALE, y1: k.y1 * SCALE });
            }
            const ink = compareInk(shot, raster, inks, INK_TOLERANCE);
            add(result.rsvg, ink, d.name, key);
            result.rsvg.textCompared += ink.compared;
            result.rsvg.textRejected += ink.rejected;
            result.rsvg.sampledElements += sampled.size;
            const candidates = ref.elements.filter((e) => e.tag !== "text" && e.tag !== "tspan" && (e.fill !== null || e.stroke !== null));
            const missed = candidates.filter((e) => !sampled.has(e.index));
            result.rsvg.unsampledElements += missed.length;
            for (const e of missed) {
              const k = `${e.kind}:${e.tag}`;
              result.rsvg.unsampledByKind[k] = (result.rsvg.unsampledByKind[k] ?? 0) + 1;
            }
          }
        }
        return result;
      }).pipe(Effect.scoped);
      mergeCounts(total, yield* checkTheme(chunks, workers, key, opts.requireRsvg, checkChunk));
    }
    const result: ParityResult = {
      diagrams: total.diagrams,
      themes: themes.map(themeKey),
      elements: total.elements,
      notRendered: [...total.notRendered],
      baked: total.baked,
      attributes: total.attributes,
      rsvg: total.rsvg,
      themesCssBaked,
    };

    yield* fs.writeFileString(path.join(work, "report.json"), JSON.stringify(result, null, 2));
    yield* Console.log(summarise(result));
    const all = [...result.baked.mismatches, ...result.attributes.mismatches, ...(result.rsvg?.mismatches ?? [])];
    if (all.length > 0) {
      // Clean CI checkouts are temporary. The retained log includes each target's mismatches.
      yield* Console.error(JSON.stringify(result));
      return yield* fail(`${all.length} mismatches (full list in ${rel(path.join(work, "report.json"))})`);
    }
    return result;
  }).pipe(Effect.scoped);
