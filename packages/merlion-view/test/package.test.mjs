import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const pkg = JSON.parse(readFileSync(new URL("../package.json", import.meta.url), "utf8"));

test("published package has no runtime dependencies (specs/supply-chain.md)", () => {
  assert.deepEqual(pkg.dependencies, {});
  assert.equal(pkg.peerDependencies, undefined);
  assert.ok(Array.isArray(pkg.files) && pkg.files.length > 0, "files is an allow-list");
});

test("the element module loads outside a browser and registers nothing", async () => {
  const mod = await import("../merlion-view.js");
  assert.equal(typeof mod.MerlionView, "function");
  assert.equal(globalThis.customElements, undefined);
});

test("interact is its own export and loads outside a browser", async () => {
  assert.equal(pkg.exports["./interact"].default, "./interact.js");
  assert.ok(pkg.files.includes("interact.js") && pkg.files.includes("interact-model.js"));
  const mod = await import("../interact.js");
  assert.equal(typeof mod.interact, "function");
});

test("the base element exposes the extension hook", async () => {
  const { MerlionView } = await import("../merlion-view.js");
  assert.equal(typeof MerlionView.extend, "function");
});

test("the host reserves a strip above the drawing for the controls", async () => {
  const src = (await import("node:fs")).readFileSync(new URL("../merlion-view.js", import.meta.url), "utf8");
  assert.match(src, /:host\(:not\(\[controls="never"\]\)\)\{padding-top:38px\}/);
});

test("interact-chart is its own export and loads outside a browser", async () => {
  assert.equal(pkg.exports["./interact-chart"].default, "./interact-chart.js");
  for (const f of ["interact-chart.js", "interact-chart.d.ts", "interact-chart-model.js", "interact-chart-dom.js", "interact-arc.js", "interact-cell.js", "interact-facet.js"]) assert.ok(pkg.files.includes(f), f);
  assert.ok(pkg.sideEffects.includes("./interact-chart.js"));
  const mod = await import("../interact-chart.js");
  assert.equal(typeof mod.chart, "function");
  assert.equal(mod.chart.chart, true, "marked as the extension that covers charts");
});
