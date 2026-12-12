// Tests of the hand-written glue against the real module, built with the test-only
// `trap` export (scripts/build-wasm.sh --test-trap).
import { test, before } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

import {
  init,
  initSync,
  render,
  check,
  renderChart,
  checkChart,
  renderLayerMap,
  checkLayerMap,
  renderArchitecture,
  checkArchitecture,
  compileStylesheet,
  __trapForTests,
} from "../index.js";

const script = fileURLToPath(new URL("../scripts/build-wasm.sh", import.meta.url));
const wasmPath = fileURLToPath(new URL("./merlion-test.wasm", import.meta.url));
let bytes;

const VALID = "flowchart LR\nA-->B\n";
const INVALID = "this is not a diagram\n";
const CHART = readFileSync(new URL("../../../crates/merlion-render/tests/fixtures/chart/dumbbell.json", import.meta.url), "utf8");
const LAYER_MAP = readFileSync(new URL("../../../crates/merlion-render/tests/fixtures/layer-map/platform.json", import.meta.url), "utf8");
const ARCHITECTURE = readFileSync(new URL("../../../crates/merlion-render/tests/fixtures/architecture/unified.json", import.meta.url), "utf8");
const GANTT = readFileSync(new URL("../../../crates/merlion-render/tests/fixtures/gantt/delivery.mmd", import.meta.url), "utf8");
const QUADRANT = readFileSync(new URL("../../../crates/merlion-render/tests/fixtures/quadrant/campaigns.mmd", import.meta.url), "utf8");

before(() => {
  if (!process.env.MERLION_SKIP_WASM_BUILD) {
    execFileSync("sh", [script, "--test-trap"], { stdio: "inherit" });
  }
  bytes = readFileSync(wasmPath);
});

// --- A minimal hand-assembled module with the same exports, whose `render` returns a
// pointer 2 bytes before the end of memory, to exercise the glue's bounds checks.
function uleb(n) {
  const out = [];
  do {
    let b = n & 0x7f;
    n >>>= 7;
    if (n !== 0) b |= 0x80;
    out.push(b);
  } while (n !== 0);
  return out;
}
const vec = (items) => [...uleb(items.length), ...items.flat()];
const section = (id, body) => [id, ...uleb(body.length), ...body];
const name = (s) => vec([...Buffer.from(s)].map((b) => [b]));
const body = (code) => [...uleb(code.length + 1), 0x00, ...code];
function outOfBoundsModule() {
  const i32 = 0x7f;
  const types = vec([
    [0x60, 1, i32, 1, i32], // (i32) -> i32
    [0x60, 2, i32, i32, 0], // (i32, i32) -> ()
    [0x60, 4, i32, i32, i32, i32, 1, i32], // (i32 x4) -> i32
    [0x60, 1, i32, 0], // (i32) -> ()
  ]);
  const funcs = vec([[0], [1], [2], [2], [3]]);
  const memory = vec([[0x00, 0x01]]); // 1 page, no maximum
  const exp = (n, kind, idx) => [...name(n), kind, idx];
  const exports = vec([
    exp("memory", 2, 0),
    exp("alloc", 0, 0),
    exp("dealloc", 0, 1),
    exp("render", 0, 2),
    exp("check", 0, 3),
    exp("result_free", 0, 4),
  ]);
  const ret16 = [0x41, 16, 0x0b]; // i32.const 16
  const retEnd = [0x41, 0xfe, 0xff, 0x03, 0x0b]; // i32.const 65534
  const code = vec([body(ret16), body([0x0b]), body(retEnd), body(retEnd), body([0x0b])]);
  return new Uint8Array([
    0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
    ...section(1, types),
    ...section(3, funcs),
    ...section(5, memory),
    ...section(7, exports),
    ...section(10, code),
  ]);
}

test("calls before initialisation throw", () => {
  assert.throws(() => render(VALID), /init/);
});

test("initSync then render returns the documented shape", () => {
  initSync(bytes);
  const r = render(INVALID);
  assert.equal(r.svg, null);
  assert.equal(r.outline, null);
  assert.ok(Array.isArray(r.diagnostics) && r.diagnostics.length > 0);
  const d = r.diagnostics.find((x) => x.severity === "error");
  assert.ok(d, JSON.stringify(r));
  assert.match(d.code, /^E0\d\d$/);
  for (const k of ["line", "column", "byteStart", "byteEnd"]) assert.equal(typeof d[k], "number");
  assert.equal(typeof d.message, "string");
  assert.notEqual(r.error, null);
  assert.equal(typeof r.fuelUsed, "number");
});

test("a valid diagram renders with the camelCase options", () => {
  const r = render(VALID, { width: 640, idPrefix: "t1", font: "embed", edgeStyle: "polyline" });
  assert.ok(r.svg?.startsWith('<svg xmlns="http://www.w3.org/2000/svg" id="t1"'), JSON.stringify(r.diagnostics));
  assert.ok(r.svg.includes("@font-face"), "font: embed reaches the core");
  assert.equal(r.error, null);
  assert.equal(typeof r.outline, "string");
  assert.deepEqual(Object.keys(r).sort(), ["diagnostics", "error", "fuelUsed", "outline", "svg"]);
});

test("Gantt render and check use the real WebAssembly core", () => {
  initSync(bytes);
  const result = render(GANTT, { width: 640, strict: true, font: "embed", idPrefix: "schedule" });
  assert.equal(result.error, null, JSON.stringify(result.diagnostics));
  assert.ok(result.svg.includes("merlion-gantt"));
  assert.ok(result.svg.includes('data-merlion-id="release"'));
  assert.ok(result.svg.includes("@font-face"));
  assert.ok(result.outline.includes("2026-10-13"));
  assert.equal(check(GANTT, { strict: true }).some((d) => d.severity === "error"), false);
  assert.equal(render(GANTT, { width: 640, strict: true, font: "embed", idPrefix: "schedule" }).svg, result.svg);
});

test("renderChart takes a JSON string or an object and returns the render shape", () => {
  initSync(bytes);
  const result = renderChart(CHART, { width: 640, strict: true, idPrefix: "teams" });
  assert.equal(result.error, null, JSON.stringify(result.diagnostics));
  assert.ok(result.svg.includes('class="merlion merlion-chart"'));
  assert.ok(result.svg.includes('data-merlion-series="June"'));
  assert.ok(result.outline.includes("team | jan | jun"));
  assert.equal(renderChart(JSON.parse(CHART), { width: 640, strict: true, idPrefix: "teams" }).svg, result.svg);
  assert.equal(checkChart(CHART, { strict: true }).some((d) => d.severity === "error"), false);
});

/** FNV-1a 64 as 16 hex digits, as `chart_acceptance.rs` records it. */
function fnv1a64(text) {
  let h = 0xcbf29ce484222325n;
  for (const b of new TextEncoder().encode(text)) {
    h ^= BigInt(b);
    h = (h * 0x100000001b3n) & 0xffffffffffffffffn;
  }
  return h.toString(16).padStart(16, "0");
}

test("every chart fixture renders the native bytes recorded in chart-digests.txt", () => {
  initSync(bytes);
  const fixtures = new URL("../../../crates/merlion-render/tests/fixtures/", import.meta.url);
  const lines = readFileSync(new URL("chart-digests.txt", fixtures), "utf8").trim().split("\n");
  assert.ok(lines.some((l) => l.startsWith("stacked-")), "stacked fixtures are recorded");
  for (const line of lines) {
    const [name, svgDigest, outlineDigest] = line.split(" ");
    const spec = readFileSync(new URL(`chart/${name}`, fixtures), "utf8");
    const result = renderChart(spec);
    assert.equal(result.error, null, `${name}: ${JSON.stringify(result.diagnostics)}`);
    const blanked = result.svg.replace(/data-merlion-version="[^"]*"/, 'data-merlion-version=""');
    assert.equal(fnv1a64(blanked), svgDigest, name);
    assert.equal(fnv1a64(result.outline), outlineDigest, name);
  }
});

test("renderLayerMap takes a JSON string or an object and returns the render shape", () => {
  initSync(bytes);
  const result = renderLayerMap(LAYER_MAP, { width: 960, strict: true, idPrefix: "layers" });
  assert.equal(result.error, null, JSON.stringify(result.diagnostics));
  assert.ok(result.svg.includes('class="merlion merlion-layer-map"'));
  assert.ok(result.svg.includes('data-merlion-fit="beside"'));
  assert.ok(result.outline.includes("Delivery / Services: Billing Invoices and usage metering"));
  assert.deepEqual(Object.keys(result).sort(), ["diagnostics", "error", "fuelUsed", "outline", "svg"]);
  assert.equal(renderLayerMap(JSON.parse(LAYER_MAP), { width: 960, strict: true, idPrefix: "layers" }).svg, result.svg);
  assert.equal(checkLayerMap(LAYER_MAP, { strict: true }).some((d) => d.severity === "error"), false);
});

test("every layer-map fixture renders the native bytes recorded in layer-map-digests.txt", () => {
  initSync(bytes);
  const fixtures = new URL("../../../crates/merlion-render/tests/fixtures/", import.meta.url);
  const lines = readFileSync(new URL("layer-map-digests.txt", fixtures), "utf8").trim().split("\n");
  assert.ok(lines.length >= 2);
  for (const line of lines) {
    const [name, svgDigest, outlineDigest] = line.split(" ");
    const spec = readFileSync(new URL(`layer-map/${name}`, fixtures), "utf8");
    const result = renderLayerMap(spec);
    assert.equal(result.error, null, `${name}: ${JSON.stringify(result.diagnostics)}`);
    const blanked = result.svg.replace(/data-merlion-version="[^"]*"/, 'data-merlion-version=""');
    assert.equal(fnv1a64(blanked), svgDigest, name);
    assert.equal(fnv1a64(result.outline), outlineDigest, name);
  }
});

test("checkLayerMap reports spec errors with their JSON path", () => {
  initSync(bytes);
  const zone = (id, cards) => ({ id, title: "Zone", rows: [{ id: `${id}-row`, cards }] });
  const d = checkLayerMap({ layerMap: 1, title: "t", zones: [zone("a", [{ id: "x", label: "X" }]), zone("b", [{ id: "x", label: "Y" }])] });
  const e = d.find((d) => d.code === "E025");
  assert.ok(e, JSON.stringify(d));
  assert.ok(e.message.startsWith("`/zones/1/rows/0/cards/0/id`"), e.message);
  const unknown = checkLayerMap({ layerMap: 1, title: "t", zones: [zone("a", [{ id: "x", label: "X", colour: "red" }])] });
  assert.ok(unknown.some((d) => d.code === "E021" && d.message.includes("/zones/0/rows/0/cards/0/colour")), JSON.stringify(unknown));
  assert.throws(() => renderLayerMap(42), TypeError);
});

test("renderArchitecture takes a JSON string or an object and draws a view", () => {
  initSync(bytes);
  const result = renderArchitecture(ARCHITECTURE, { width: 960, strict: true, idPrefix: "arch" });
  assert.equal(result.error, null, JSON.stringify(result.diagnostics));
  assert.ok(result.svg.includes('class="merlion merlion-architecture"'));
  assert.ok(result.outline.startsWith("Architecture map. Data infrastructure by stage."));
  assert.deepEqual(Object.keys(result).sort(), ["diagnostics", "error", "fuelUsed", "outline", "svg"]);
  assert.equal(renderArchitecture(JSON.parse(ARCHITECTURE), { width: 960, strict: true, idPrefix: "arch" }).svg, result.svg);
  const view = renderArchitecture(ARCHITECTURE, { view: "modern-bi", idPrefix: "arch" });
  assert.ok(view.svg.includes('data-merlion-view="modern-bi"'));
  assert.ok(view.svg.includes("merlion-arch-dim"));
  const missing = renderArchitecture(ARCHITECTURE, { view: "nope" });
  assert.equal(missing.svg, null);
  assert.ok(missing.diagnostics.some((d) => d.code === "E027"), JSON.stringify(missing.diagnostics));
  assert.equal(checkArchitecture(ARCHITECTURE, { strict: true }).some((d) => d.severity === "error"), false);
});

test("every architecture fixture and view renders the native bytes recorded in architecture-digests.txt", () => {
  initSync(bytes);
  const fixtures = new URL("../../../crates/merlion-render/tests/fixtures/", import.meta.url);
  const lines = readFileSync(new URL("architecture-digests.txt", fixtures), "utf8").trim().split("\n");
  assert.ok(lines.length >= 4);
  for (const line of lines) {
    const [label, svgDigest, outlineDigest] = line.split(" ");
    const [name, view] = label.split("@");
    const spec = readFileSync(new URL(`architecture/${name}`, fixtures), "utf8");
    const result = renderArchitecture(spec, view ? { view } : undefined);
    assert.equal(result.error, null, `${label}: ${JSON.stringify(result.diagnostics)}`);
    const blanked = result.svg.replace(/data-merlion-version="[^"]*"/, 'data-merlion-version=""');
    assert.equal(fnv1a64(blanked), svgDigest, label);
    assert.equal(fnv1a64(result.outline), outlineDigest, label);
  }
});

test("checkArchitecture reports spec errors with their JSON path", () => {
  initSync(bytes);
  const base = { architecture: 1, title: "t", columns: [{ id: "c" }] };
  const d = checkArchitecture({ ...base, items: [{ id: "a", label: "A", at: { column: 0 } }, { id: "b", label: "B", at: { column: 0 } }] });
  const e = d.find((d) => d.code === "E026");
  assert.ok(e, JSON.stringify(d));
  assert.ok(e.message.startsWith("`/items/1/at`"), e.message);
  const unknown = checkArchitecture({ ...base, items: [{ id: "a", label: "A", at: { column: 0 } }], flows: [{ from: "a", to: "ghost" }] });
  assert.ok(unknown.some((d) => d.code === "E027" && d.message.includes("/flows/0/to")), JSON.stringify(unknown));
  assert.throws(() => renderArchitecture(42), TypeError);
});

test("checkChart reports spec errors with their JSON path", () => {
  initSync(bytes);
  const d = checkChart({ chart: 1, title: "t", x: { type: "band" }, y: { type: "linear" }, data: [{ a: "x", v: "1,5" }], marks: [{ type: "bar", x: "a", y: "v" }] });
  const e = d.find((d) => d.code === "E022");
  assert.ok(e, JSON.stringify(d));
  assert.ok(e.message.includes("/data/0/v"));
  assert.throws(() => renderChart(42), TypeError);
});

test("a normalised stack renders shares through WASM and checks its values with their JSON path", () => {
  initSync(bytes);
  const spec = (v) => ({
    chart: 1,
    title: "t",
    x: { type: "band" },
    y: { type: "linear" },
    data: [{ k: "a", s: "p", v: "1.005" }, { k: "a", s: "q", v }],
    marks: [{ type: "bar", x: "k", y: "v", series: "s", stack: "normalize" }],
  });
  const result = renderChart(spec("8.995"), { strict: true });
  assert.equal(result.error, null, JSON.stringify(result.diagnostics));
  assert.ok(result.svg.includes('data-merlion-share="10.1%"'), "the exact half rounds up");
  assert.ok(result.outline.includes("k | v | s | share\na | 1.005 | p | 10.1%"), result.outline);
  const e = checkChart(spec("-1")).find((d) => d.code === "E022");
  assert.ok(e?.message.startsWith("`/data/1/v`: a normalised stack needs values at or above zero"), JSON.stringify(e));
});

test("quadrant chart render and check use the real WebAssembly core", () => {
  initSync(bytes);
  const result = render(QUADRANT, { width: 640, strict: true, font: "embed", idPrefix: "matrix" });
  assert.equal(result.error, null, JSON.stringify(result.diagnostics));
  assert.ok(result.svg.includes("merlion-quadrant"));
  assert.ok(result.svg.includes('data-merlion-id="Spring launch"'));
  assert.ok(result.outline.includes("Quadrant 1, top right: Expand"));
  assert.equal(check(QUADRANT, { strict: true }).some((d) => d.severity === "error"), false);
  const outOfRange = check("quadrantChart\n  A: [1.5, 0.5]\n");
  assert.ok(outOfRange.some((d) => d.code === "E024" && d.severity === "error"));
  assert.equal(render(QUADRANT, { width: 640, strict: true, font: "embed", idPrefix: "matrix" }).svg, result.svg);
});

test("default orientation keeps assurance relationships continuous and source is an explicit override", () => {
  initSync(bytes);
  for (const name of ["assurance-pipeline", "assurance-backtest"]) {
    const source = readFileSync(new URL(`../../../crates/merlion-render/tests/fixtures/flowcharts/${name}.mmd`, import.meta.url), "utf8");
    const automatic = render(source, { idPrefix: "orientation" });
    assert.equal(automatic.error, null);
    assert.match(automatic.svg, /data-merlion-layout="v1;TB;/);
    assert.ok(!automatic.svg.includes('data-merlion-wrap="true"'));
    const [, width] = automatic.svg.match(/viewBox="0 0 ([\d.]+) /);
    assert.ok(Number(width) <= 720, width);
    assert.equal(render(source, { idPrefix: "orientation", hint: automatic.svg }).svg, automatic.svg);
    const fixed = render(source, { direction: "source" });
    assert.equal(fixed.error, null);
    assert.match(fixed.svg, /data-merlion-layout="v1;LR;/);
    assert.equal(render(source, { idPrefix: "orientation", hint: fixed.svg }).svg, automatic.svg);
  }
});

test("snake_case option names are rejected with the camelCase name", () => {
  assert.throws(() => render(VALID, { target_width: 600 }), /`target_width`.*`width`/);
  assert.throws(() => render(VALID, { id_prefix: "x" }), /`id_prefix`.*`idPrefix`/);
  assert.throws(() => render(VALID, { edge_style: "spline" }), /`edge_style`.*`edgeStyle`/);
});

test("autoTone: false draws the untoned diagram; the flag is typed", () => {
  const src = "flowchart LR\nsubgraph g [G]\n  d{D} --> c[(C)]\nend\nc --> s([S])\n";
  const on = render(src, { idPrefix: "a1" }).svg;
  assert.ok(on.includes('class="merlion-node merlion-c-warn merlion-auto"'), on);
  assert.ok(on.includes('class="merlion-cluster merlion-cc-series-1 merlion-auto"'));
  const off = render(src, { idPrefix: "a1", autoTone: false }).svg;
  assert.ok(!off.includes("merlion-auto"));
  const directive = render(`%%{init: {"merlion": {"autoTone": false}}}%%\n${src}`, { idPrefix: "a1" }).svg;
  assert.equal(directive, off);
  assert.equal(render(src, { idPrefix: "a1", autoTone: true }).svg, on);
  assert.throws(() => render(src, { autoTone: "no" }), TypeError);
  assert.throws(() => render(src, { auto_tone: false }), /`auto_tone`.*`autoTone`/);
  assert.throws(() => render(src, { autoTones: false }), /unknown option `autoTones`/);
});

test("diagnostics have the flat documented shape", () => {
  const r = render("flowchart LR\nA -->\n");
  const d = r.diagnostics.find((x) => x.code === "E002");
  assert.ok(d, JSON.stringify(r.diagnostics));
  assert.deepEqual(Object.keys(d).sort(), ["byteEnd", "byteStart", "code", "column", "fix", "line", "message", "severity"]);
  assert.equal(d.line, 2);
});

test("check returns diagnostics", () => {
  const ds = check(INVALID, { strict: true });
  assert.ok(Array.isArray(ds));
  assert.ok(ds.some((d) => d.severity === "error"));
});

test("invalid arguments throw instead of reaching the module", () => {
  assert.throws(() => render(42), TypeError);
  assert.throws(() => render(VALID, { width: -1 }), TypeError);
  assert.throws(() => render(VALID, { direction: "up" }), TypeError);
  // Unknown option keys throw, so an older module never silently ignores one.
  assert.throws(() => render(VALID, { zoom: 3 }), /unknown option `zoom`/);
  assert.throws(() => check(VALID, { zoom: 3 }), /unknown option `zoom`/);
});

const SEQ = "sequenceDiagram\n    actor Alice\n    participant Bob\n    Alice->>+Bob: Hello\n    Bob-->>-Alice: Hi\n";

test("a sequence renders through the same API and returns its outline", () => {
  const r = render(SEQ, { idPrefix: "s1" });
  assert.ok(r.svg?.includes('class="merlion merlion-sequence"'), JSON.stringify(r.diagnostics));
  assert.ok(r.svg.includes('data-merlion-layout="v1;SEQ;0:Alice,Bob"'), r.svg.slice(0, 400));
  assert.equal(r.error, null);
  assert.ok(r.outline.startsWith("Sequence diagram. 2 participants, 2 messages."), r.outline);
  assert.ok(r.outline.includes("1. Alice → Bob: Hello"), r.outline);
  assert.deepEqual(Object.keys(r).sort(), ["diagnostics", "error", "fuelUsed", "outline", "svg"]);
});

test("a sequence ignores direction and a layout hint: its order is the source's", () => {
  const plain = render(SEQ, { idPrefix: "s1" }).svg;
  assert.equal(render(SEQ, { idPrefix: "s1", direction: "auto" }).svg, plain);
  const again = render(SEQ, { idPrefix: "s1", hint: plain });
  assert.equal(again.svg, plain);
  // No I020-I022: a sequence reads no hint, so none can be stale or invalid.
  assert.deepEqual(again.diagnostics.filter((d) => d.code.startsWith("I02")), []);
});

test("automatic tones reach a sequence's participants and fragments", () => {
  const src = "sequenceDiagram\n    actor A\n    participant DB@{ \"type\": \"database\" }\n    loop twice\n        A->>DB: read\n    end\n";
  const on = render(src, { idPrefix: "s2" }).svg;
  assert.ok(on.includes("merlion-c-accent merlion-auto"), on);
  assert.ok(on.includes("merlion-c-store merlion-auto"), on);
  assert.ok(on.includes("merlion-cc-series-1 merlion-auto"), on);
  assert.ok(!render(src, { idPrefix: "s2", autoTone: false }).svg.includes("merlion-auto"));
});

test("a sequence repair crosses the boundary with its fix", () => {
  const ds = check("sequenceDiagram\n    Alice->>Bob Hello\n");
  const r013 = ds.find((d) => d.code === "R013");
  assert.ok(r013, JSON.stringify(ds));
  assert.equal(r013.severity, "repair");
  assert.equal(r013.line, 2);
  assert.equal(typeof r013.fix.replacement, "string");
  assert.ok(check(SEQ).every((d) => d.severity !== "error"), JSON.stringify(check(SEQ)));
});

const STATE =
  "stateDiagram-v2\n    [*] --> Idle\n    Idle --> Busy : work arrives\n    Busy --> Idle : the queue drains\n    Busy --> [*]\n";

test("a state diagram renders through the same API and returns its outline", () => {
  const r = render(STATE, { idPrefix: "t1" });
  assert.ok(r.svg?.includes('class="merlion merlion-state"'), JSON.stringify(r.diagnostics));
  assert.equal(r.error, null);
  assert.ok(r.outline.startsWith("State diagram, top to bottom. 4 states, 4 transitions."), r.outline);
  assert.ok(r.outline.includes("Idle → Busy [work arrives]"), r.outline);
  assert.deepEqual(Object.keys(r).sort(), ["diagnostics", "error", "fuelUsed", "outline", "svg"]);
});

test("a state diagram reads the flowchart layout hint it writes", () => {
  const plain = render(STATE, { idPrefix: "t1" }).svg;
  assert.match(plain, /data-merlion-layout="v1;TB;/);
  const again = render(STATE, { idPrefix: "t1", hint: plain });
  assert.equal(again.svg, plain);
  assert.deepEqual(again.diagnostics.filter((d) => d.code.startsWith("I02")), []);
  // A `direction` statement turns the drawing, as it turns a flowchart's.
  const lr = render(`stateDiagram-v2\n    direction LR\n${STATE.slice("stateDiagram-v2\n".length)}`, { idPrefix: "t1" });
  assert.match(lr.svg, /data-merlion-layout="v1;LR;/);
});

test("automatic tones reach a choice and a top-level composite state", () => {
  const src =
    "stateDiagram-v2\n    state pick <<choice>>\n    state Working {\n        [*] --> Step\n    }\n    [*] --> pick\n    pick --> Working\n";
  const on = render(src, { idPrefix: "t2" }).svg;
  assert.ok(on.includes("merlion-c-warn merlion-auto"), on);
  assert.ok(on.includes("merlion-cc-series-1 merlion-auto"), on);
  assert.ok(!render(src, { idPrefix: "t2", autoTone: false }).svg.includes("merlion-auto"));
});

test("a state repair crosses the boundary with its fix", () => {
  const ds = check("stateDiagram-v2\n    [*] --> Idle\n    Idle ->> Busy : work arrives\n");
  const r018 = ds.find((d) => d.code === "R018");
  assert.ok(r018, JSON.stringify(ds));
  assert.equal(r018.severity, "repair");
  assert.equal(r018.line, 3);
  assert.equal(typeof r018.fix.replacement, "string");
  assert.ok(check(STATE).every((d) => d.severity !== "error"), JSON.stringify(check(STATE)));
});

const SHEET = `
:root { --merlion-accent: #0f766e; --merlion-fg: #202830; --merlion-stroke: 1.5px; }
[data-theme="dark"] { --merlion-bg: #101418; --merlion-fg: #e6e6e6; }
.merlion-c-store { --merlion-tone: #b8408f; --merlion-dash: 4 2; }
.merlion-cc-zone { --merlion-tone: #1b98a6; }
.viewer { color: red; }
`;
const ROLES = "flowchart LR\nsubgraph z [Zone]\nA-->B\nend\nclass A store\nclass z zone\n";

test("compileStylesheet returns page CSS, the palette and diagnostics", () => {
  const r = compileStylesheet(SHEET);
  assert.deepEqual(Object.keys(r).sort(), ["css", "diagnostics", "palette"]);
  assert.ok(r.css.startsWith(":root {\n  --merlion-fg: #202830;\n"), r.css);
  assert.ok(r.css.includes(".merlion .merlion-c-store {"), r.css);
  assert.ok(!r.css.includes("viewer"));
  assert.deepEqual(r.palette, {
    roles: { fg: "#202830", accent: "#0f766e", stroke: "1.5" },
    tones: { store: { tone: "#b8408f", dash: [4, 2] } },
    clusterTones: { zone: { tone: "#1b98a6" } },
  });
  assert.deepEqual(
    r.diagnostics.map((d) => [d.severity, d.code]),
    [["info", "I032"]],
  );
  // Compiling the output again is a fixed point.
  assert.equal(compileStylesheet(r.css).css, r.css);
});

test("compileStylesheet resolves a theme and an automatic dark variant", () => {
  const { palette } = compileStylesheet(SHEET, { theme: "dark", autoDark: "dark" });
  assert.equal(palette.roles.bg, "#101418");
  assert.equal(palette.dark.fg, "#e6e6e6");
  assert.deepEqual(palette.darkTones, { store: { tone: "#b8408f", dash: [4, 2] } });
  assert.throws(() => compileStylesheet(SHEET, { theme: "nope" }), RangeError);
  assert.throws(() => compileStylesheet(SHEET, { them: "dark" }), /unknown option `them`/);
  assert.throws(() => compileStylesheet(42), TypeError);
});

test("compileStylesheet strict mode and limits", () => {
  const bad = ":root { --merlion-bg: #fff; --merlion-font: Comic; }";
  const lax = compileStylesheet(bad);
  assert.ok(lax.css !== null && lax.diagnostics.some((d) => d.code === "W018" && d.severity === "warning"));
  const strict = compileStylesheet(bad, { strict: true });
  assert.equal(strict.css, null);
  assert.equal(strict.palette, null);
  assert.ok(strict.diagnostics.some((d) => d.code === "W018" && d.severity === "error"));
  // Over 64 KiB of UTF-8: E013 without crossing the boundary.
  const big = compileStylesheet(`:root{--merlion-bg:#fff}/*${"é".repeat(33 * 1024)}*/`);
  assert.deepEqual(big.diagnostics.map((d) => d.code), ["E013"]);
  assert.equal(big.css, null);
});

test("render bakes a palette from compileStylesheet", () => {
  const plain = render(ROLES, { idPrefix: "p1" }).svg;
  const { palette } = compileStylesheet(SHEET, { theme: "dark" });
  const baked = render(ROLES, { idPrefix: "p1", palette }).svg;
  assert.ok(baked.includes('stroke="#b8408f"'), "node tone in the attribute");
  assert.ok(baked.includes("#101418"), "dark background");
  const layout = (s) => /data-merlion-layout="([^"]*)"/.exec(s)[1];
  assert.equal(layout(baked), layout(plain));
  // Without an id prefix the palette joins the id: another palette, another id.
  const a = render(ROLES, { palette }).svg;
  const b = render(ROLES, { palette: compileStylesheet(SHEET).palette }).svg;
  const id = (s) => /^<svg [^>]*id="([^"]+)"/.exec(s)[1];
  assert.notEqual(id(a), id(b));
  assert.equal(render(ROLES, { palette }).svg, a);
  const dark = render(ROLES, { palette: compileStylesheet(SHEET, { autoDark: "dark" }).palette }).svg;
  assert.ok(dark.includes("@media (prefers-color-scheme: dark)"));
});

test("render validates the palette in the glue and the core", () => {
  for (const palette of [
    "palette-v1|",
    [],
    { roles: { bg: 1 } },
    { roles: { bg: "red" } },
    { roles: { "bg;fg": "#000" } },
    { roles: { bg: "#000;fg=#fff" } },
    { roles: {}, extra: {} },
    { roles: {}, tones: { a: { tone: "#000", dash: ["4"] } } },
    { roles: {}, tones: { a: { tone: "#000", dash: [Infinity] } } },
    { roles: {}, tones: { a: { hue: "#000" } } },
    { roles: {}, tones: { "a:b": {} } },
    { roles: {}, darkTones: {} },
    { roles: { stroke: "30" } },
    // More tones than a compiled stylesheet can produce (256 per table).
    { roles: {}, tones: Object.fromEntries(Array.from({ length: 257 }, (_, i) => [`r${i}`, { tone: "#123456" }])) },
  ]) {
    assert.throws(() => render(VALID, { palette }), TypeError, JSON.stringify(palette).slice(0, 80));
  }
  assert.doesNotThrow(() => render(VALID, { palette: { roles: {} } }));
  const full = Object.fromEntries(Array.from({ length: 256 }, (_, i) => [`r${i}`, { tone: "#123456" }]));
  assert.doesNotThrow(() => render(VALID, { palette: { roles: {}, tones: full } }));
});

test("non-ASCII and lone surrogates cross the boundary", () => {
  const r = render("flowchart LR\nA[é\u{1F600}\uD800]-->B\n");
  assert.ok(Array.isArray(r.diagnostics));
});

test("oversized input is reported as E004 / too_large", () => {
  const r = render("a".repeat((1 << 20) + 1));
  assert.equal(r.error?.kind, "too_large");
  assert.ok(r.diagnostics.some((d) => d.code === "E004"));
});

test("memory growth between calls does not break later calls", () => {
  for (let i = 0; i < 3; i++) {
    render("x".repeat(900_000 + i));
  }
  assert.ok(render(INVALID).diagnostics.length > 0);
});

test("a trap returns E001 and the next call runs on a fresh instance", () => {
  const r = __trapForTests();
  assert.equal(r.svg, null);
  assert.deepEqual(
    r.diagnostics.map((d) => d.code),
    ["E001"],
  );
  const next = render(INVALID);
  assert.ok(!next.diagnostics.some((d) => d.code === "E001"), JSON.stringify(next));
  assert.ok(check(INVALID).length > 0);
});

test("an out-of-bounds result pointer is an internal error, not a bad read", () => {
  initSync(outOfBoundsModule());
  const r = render(VALID);
  assert.deepEqual(
    r.diagnostics.map((d) => d.code),
    ["E001"],
  );
  assert.deepEqual(
    check(VALID).map((d) => d.code),
    ["E001"],
  );
  initSync(bytes);
});

test("init accepts bytes, a Module and a Response", async () => {
  await init(bytes);
  assert.ok(render(INVALID).diagnostics.length > 0);
  await init(new WebAssembly.Module(bytes));
  assert.ok(render(INVALID).diagnostics.length > 0);
  await init(new Response(bytes, { headers: { "content-type": "application/wasm" } }));
  assert.ok(render(INVALID).diagnostics.length > 0);
  // A Response with the wrong MIME type falls back to compiling the bytes.
  await init(new Response(bytes, { headers: { "content-type": "application/octet-stream" } }));
  assert.ok(render(INVALID).diagnostics.length > 0);
  await assert.rejects(init(new Response("nope", { status: 404 })), /404/);
});

test("worker.js answers render and check messages", async () => {
  const posted = [];
  let handler;
  globalThis.self = {
    addEventListener: (type, fn) => {
      if (type === "message") handler = fn;
    },
    postMessage: (m) => posted.push(m),
  };
  await import("../worker.js");
  assert.equal(typeof handler, "function");
  await handler({ data: { id: 1, type: "render", source: INVALID, wasm: bytes } });
  await handler({ data: { id: 2, type: "check", source: INVALID } });
  await handler({ data: { id: 3, type: "render", source: 7 } });
  await handler({ data: { id: 4, type: "compileStylesheet", source: SHEET, options: { theme: "dark" } } });
  assert.equal(posted.length, 4);
  assert.equal(posted[3].result.palette.roles.bg, "#101418");
  assert.equal(posted[0].id, 1);
  assert.equal(posted[0].result.svg, null);
  assert.ok(Array.isArray(posted[1].result));
  assert.equal(posted[2].id, 3);
  assert.match(posted[2].error, /string/);
  delete globalThis.self;
});

test("timeline rows, original timestamps, literal details and half-open windows", () => {
  const source = `gantt
  section Funding
  Apply :milestone, a, 2026-01-01, 0d
  Decide :milestone, b, 2026-01-01, 0d
  Cohort :c, 2025-12-01, 2026-04-01
  Outside :milestone, d, 2027-01-01, 0d
  section Projects
  Plan :p, 2026-04-01, 2d
  click a href "javascript:alert(1)"
  click b href "#/workspace/b"
  click c href "/records/c"`;
  const start = Date.UTC(2026, 0, 1);
  const options = {
    ganttWindow: { start, end: Date.UTC(2027, 0, 1) },
    ganttRows: { a: "Programme", b: "Programme", c: "Programme", p: "Programme" },
    ganttDetails: { a: '<b>"hello"</b>' },
  };
  const { svg, error, outline } = render(source, options);
  assert.equal(error, null);
  assert.equal(svg.match(/>Programme</g).length, 2);
  assert.equal(svg.match(/data-merlion-id=/g).length, 4);
  for (const id of ["a", "b", "c", "p"]) assert.ok(svg.includes(`data-merlion-id="${id}"`));
  assert.ok(svg.includes(`data-merlion-start="${Date.UTC(2025, 11, 1)}"`));
  assert.match(svg, /&lt;b&gt;&quot;hello&quot;&lt;\/b&gt;/);
  assert.doesNotMatch(svg + outline, /javascript:|Outside/);
  assert.match(svg, /href="#\/workspace\/b"/);
  assert.match(svg, /href="\/records\/c"/);
  for (const end of [start, start - 1]) {
    const result = render(source, { ganttWindow: { start, end } });
    assert.equal(result.svg, null);
    assert.ok(result.diagnostics.some(d => d.code === "E002"));
  }
});
