import { test } from "node:test";
import assert from "node:assert/strict";
import { parseStep, stepSet } from "../steps.js";
import { adjacency } from "../interact-model.js";
import { readFileSync } from "node:fs";

test("step attributes separate the host id, mode and Mermaid source ids", () => {
  assert.deepEqual(parseStep("  exchange : client\t x25519\n kdf  "), { diagram: "exchange", mode: "set", tokens: ["client", "x25519", "kdf"] });
  assert.deepEqual(parseStep("d1: path kdf"), { diagram: "d1", mode: "path", tokens: ["kdf"] });
  assert.deepEqual(parseStep("d1: nodes all path reveal nodes"), { diagram: "d1", mode: "set", tokens: ["all", "path", "reveal", "nodes"] });
  assert.deepEqual(parseStep("d1: all"), { diagram: "d1", mode: "all", tokens: [] });
  assert.deepEqual(parseStep("d1: reveal 0"), { diagram: "d1", mode: "reveal", tokens: ["0"] });
  assert.deepEqual(parseStep('d1: api.v2 ns:key [x] a"b').tokens, ["api.v2", "ns:key", "[x]", 'a"b'], "source ids are literal strings");
});

test("malformed modes, missing ids and missing bodies bind no step", () => {
  for (const value of ["", "d1", ": A", "two ids: A", "d1:", "d1: nodes", "d1: path", "d1: path A B", "d1: all A", "d1: reveal", "d1: reveal -1", "d1: reveal 1.5", "d1: reveal 1 A", "d1: reveal Infinity"])
    assert.equal(parseStep(value), null, value);
});

const edges = [
  { from: "A", to: "B" },
  { from: "B", to: "C" },
  { from: "A", to: "D" },
  { from: "D", to: "C" },
  { from: "C", to: "E" },
  { from: "X", to: "Y", u: true },
  { from: "E", to: "E" },
  { from: "B", to: "C" },
];
const targets = new Set(["A", "B", "C", "D", "E", "X", "Y", "isolated"]);
const compute = (text, graph = edges, ids = targets, indices) => stepSet(parseStep(`d1: ${text}`), ids, adjacency(graph), graph, indices);
const set = (actual, expected) => assert.deepEqual([...actual].sort(), [...expected].sort());

test("node sets light exactly the named nodes and edges with both endpoints selected", () => {
  const f = compute("A B C B");
  set(f.nodes, ["A", "B", "C"]);
  set(f.edges, [0, 1, 7]);
  set(compute("B").nodes, ["B"]);
  set(compute("B").edges, []);
  set(compute("E").edges, [6]);
  set(compute("isolated").nodes, ["isolated"]);
  set(compute("isolated").edges, []);
});

test("attribute punctuation and reserved mode words remain literal node ids", () => {
  const ids = new Set(["all", "path", "reveal", "nodes", "api.v2", "ns:key", "[x]", 'a"b']);
  const f = compute('nodes all path reveal nodes api.v2 ns:key [x] a"b', [], ids);
  set(f.nodes, ids);
  set(f.edges, []);
  assert.equal(f.invalid, false);
});

test("unknown node and edge ids preserve valid entries and flag the invalid set", () => {
  const f = compute("missing e0 rubbish A B");
  set(f.nodes, ["A", "B"]);
  set(f.edges, [0]);
  assert.equal(f.invalid, true);
  set(compute("missing").nodes, []);
  set(compute("missing").edges, []);
  assert.equal(compute("path missing").invalid, true);
});

test("path mode uses directed reachability, undirected links and cycle termination", () => {
  const f = compute("path B");
  set(f.nodes, ["A", "B", "C", "E"]);
  set(f.edges, [0, 1, 4, 6, 7]);
  set(compute("path Y").nodes, ["X", "Y"]);
  set(compute("path Y").edges, [5]);
  const cycle = [{ from: "a", to: "b" }, { from: "b", to: "a" }];
  set(compute("path a", cycle, new Set(["a", "b"])).edges, [0, 1]);
});

test("all includes every drawn target, including disconnected nodes", () => {
  const f = compute("all");
  set(f.nodes, ["A", "B", "C", "D", "E", "X", "Y", "isolated"]);
  set(f.edges, edges.map((_, i) => i));
});

test("reveal follows source message indices rather than draw order and keeps participants", () => {
  const f = compute("reveal 1", edges, targets, [2, 0, 1, 3, 4, 5, 6, 7]);
  set(f.edges, [1, 2]);
  set(f.nodes, ["A", "B", "C", "D", "E", "X", "Y", "isolated"]);
  assert.equal(f.invalid, false);
  assert.equal(compute("reveal 99", edges, targets, [0, 1]).invalid, true);
  set(compute("reveal 0", edges, targets, [2, 0, 1]).edges, [1]);
});

test("steps are a published, side-effectful opt-in entry with declarations", () => {
  const pkg = JSON.parse(readFileSync(new URL("../package.json", import.meta.url), "utf8"));
  assert.deepEqual(pkg.exports["./steps"], { types: "./steps.d.ts", default: "./steps.js" });
  for (const name of ["steps.js", "steps.d.ts"]) assert.ok(pkg.files.includes(name), name);
  assert.ok(pkg.sideEffects.includes("./steps.js"));
});
