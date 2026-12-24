// The browser module and the Node module are two builds of one core, so every call must
// return the same result from both (specs/architecture.md#determinism). This covers what
// `bench determinism` does not: the JSON spec types, outlines, diagnostics, fuel, and the
// nesting limits, where an optimisation level can change how much stack a render needs.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";

import { initSync, render, renderChart, renderLayerMap, renderArchitecture } from "../index.js";

const fixtures = new URL("../../../crates/merlion-render/tests/fixtures/", import.meta.url);
const load = (name) => new WebAssembly.Module(readFileSync(new URL(`../${name}`, import.meta.url)));
const browser = load("merlion.wasm");
const node = load("merlion-node.wasm");

const cases = [];
for (const [dir, extension, draw] of [
  ["flowcharts", ".mmd", render],
  ["sequence", ".mmd", render],
  ["state", ".mmd", render],
  ["gantt", ".mmd", render],
  ["quadrant", ".mmd", render],
  ["rings", ".mmd", render],
  ["chart", ".json", renderChart],
  ["layer-map", ".json", renderLayerMap],
  ["architecture", ".json", renderArchitecture],
]) {
  const files = readdirSync(new URL(`${dir}/`, fixtures)).filter((f) => f.endsWith(extension));
  assert.ok(files.length > 0, `no ${extension} fixtures in ${dir}`);
  for (const f of files) cases.push([`${dir}/${f}`, draw, readFileSync(new URL(`${dir}/${f}`, fixtures), "utf8")]);
}

// Both sides of the parser's nesting limit of 64.
for (const depth of [64, 65]) {
  const open = (line) => Array.from({ length: depth }, (_, i) => line(i)).join("\n");
  const close = (line) => Array.from({ length: depth }, () => line).join("\n");
  cases.push([`subgraphs ${depth} deep`, render, `flowchart TD\n${open((i) => `subgraph s${i}`)}\na --> b\n${close("end")}\n`]);
  cases.push([`states ${depth} deep`, render, `stateDiagram-v2\n${open((i) => `state s${i} {`)}\na --> b\n--\nc --> d\n${close("}")}\n`]);
}

const results = (module) => {
  initSync(module);
  return cases.map(([, draw, source]) => draw(source));
};

test("the Node module returns what the browser module returns", () => {
  const expected = results(browser);
  const actual = results(node);
  for (const [i, [name]] of cases.entries()) assert.deepEqual(actual[i], expected[i], name);
  // A trap returns the same `E001` result from both, which would compare equal.
  for (const [i, [name]] of cases.entries()) {
    assert.ok(!actual[i].diagnostics.some((d) => d.code === "E001"), `${name} trapped`);
  }
});
