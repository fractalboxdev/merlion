// Size budgets (specs/viewer.md#constraints, specs/interaction.md#performance-and-budgets):
// the base <merlion-view> ≤ 6 KB, the interact module ≤ 3.5 KB, the interact-chart module ≤ 4 KB,
// the timeline module ≤ 6 KB, the Gantt module ≤ 2 KB, the opt-in steps module ≤ 1.5 KB, and the other optional modules ≤ 1.25 KB each,
// minified and gzipped. Each entry is bundled with esbuild on its own, gzipped at level 9, and
// fails above its budget. Every module loads on demand, so no bundle counts another.
import { build } from "esbuild";
import { gzipSync } from "node:zlib";
import { fileURLToPath } from "node:url";

export const BUDGETS = [
  ["merlion-view", "../merlion-view.js", 6 * 1024, ["./interact.js", "./interact-chart.js"]],
  ["merlion-view/interact", "../interact.js", 3.5 * 1024, ["./merlion-view.js", "./interact-seq.js", "./interact-state.js", "./interact-details.js"]],
  ["merlion-view/timeline", "../timeline.js", 6 * 1024, []],
  ["merlion-view/gantt", "../gantt.js", 2 * 1024, []],
  ["merlion-view/steps", "../steps.js", 1.5 * 1024, ["./merlion-view.js", "./interact.js", "./interact-model.js"]],
  ["merlion-view/interact-details", "../interact-details.js", 1.25 * 1024, []],
  ["merlion-view/interact-seq", "../interact-seq.js", 1.25 * 1024, []],
  ["merlion-view/interact-state", "../interact-state.js", 1.25 * 1024, ["./interact-model.js"]],
  // The chart module holds the crosshair, legend, brush and link for every axis chart, the readout
  // of every mark kind, and the loaders of the arc, heatmap and facet modules.
  ["merlion-view/interact-chart", "../interact-chart.js", 4 * 1024, ["./merlion-view.js", "./interact-arc.js", "./interact-cell.js", "./interact-facet.js"]],
  ["merlion-view/interact-arc", "../interact-arc.js", 1.25 * 1024, ["./merlion-view.js"]],
  ["merlion-view/interact-cell", "../interact-cell.js", 1.25 * 1024, ["./merlion-view.js"]],
  // The facet module shares the model and the crosshair's DOM helpers with interact-chart,
  // which has loaded and counts them.
  ["merlion-view/interact-facet", "../interact-facet.js", 1.25 * 1024, ["./merlion-view.js", "./interact-chart-model.js", "./interact-chart-dom.js"]],
];

let failed = false;
for (const [name, file, budget, external] of BUDGETS) {
  const out = await build({
    entryPoints: [fileURLToPath(new URL(file, import.meta.url))],
    bundle: true,
    minify: true,
    format: "esm",
    target: "es2022",
    external,
    write: false,
  });
  const min = out.outputFiles[0].contents;
  const gz = gzipSync(min, { level: 9 }).length;
  console.log(`${name}: ${min.length} B minified, ${gz} B min+gzip (budget ${budget} B)`);
  if (gz > budget) {
    console.error(`${name} exceeds its size budget by ${gz - budget} B`);
    failed = true;
  }
}
if (failed) process.exit(1);
