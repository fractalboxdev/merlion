// specs/chart-interaction.md#testing: the chart module's pure logic, without a DOM.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { scaleOf, valueOf, indexType, nearest, toData, follow, walk, mid, within } from "../interact-chart-model.js";

const time = scaleOf("46.44 59.04 619.32 333.04", "time linear", "2026-11-09T00:00:00Z 2026-11-23T00:00:00Z");
const linear = (d0, d1, w = 600) => scaleOf(`0 0 ${w} 100`, "linear linear", `${d0} ${d1}`);

test("the scale reads the root attributes, and a malformed one leaves the module inactive", () => {
  assert.deepEqual(time.p, [46.44, 59.04, 619.32, 333.04]);
  assert.deepEqual([time.x, time.y], ["time", "linear"]);
  assert.deepEqual(time.d, [Date.UTC(2026, 10, 9), Date.UTC(2026, 10, 23)]);
  assert.deepEqual(scaleOf("1 2 3 4", "band linear", undefined), { p: [1, 2, 3, 4], x: "band", y: "linear", d: null, e: null });
  for (const [plot, axes] of [
    [undefined, "band linear"],
    ["1 2 3", "band linear"],
    ["1 2 3 4 5", "band linear"],
    ["1 2 0 4", "band linear"],
    ["1 2 3 x", "band linear"],
    ["1 2 3 4", undefined],
    ["1 2 3 4", "band"],
    ["1 2 3 4", "band linear time"],
    ["1 2 3 4", "sqrt linear"],
  ]) assert.equal(scaleOf(plot, axes, "0 1"), null, `${plot} / ${axes}`);
  // A continuous x with a missing or reversed domain keeps the crosshair and has no brush.
  for (const domain of [undefined, "", "5", "5 1", "1 1", "a b", "1 2 3"]) assert.equal(linear(0, 1) && scaleOf("0 0 1 1", "linear linear", domain).d, null, domain);
  assert.equal(scaleOf("0 0 1 1", "time linear", "2026-01-01 2025-01-01").d, null);
});

test("values read as numbers or UTC instants in every written form", () => {
  assert.equal(valueOf("-2.40", "linear"), -2.4);
  assert.equal(valueOf("1e3", "linear"), 1000);
  for (const bad of ["", " 1", "+1", "1,5", "5%", "n/a"]) assert.ok(Number.isNaN(valueOf(bad, "linear")), bad);
  assert.equal(valueOf("2024", "time"), Date.UTC(2024, 0, 1));
  assert.equal(valueOf("2024-05", "time"), Date.UTC(2024, 4, 1));
  assert.equal(valueOf("2024-05-07", "time"), Date.UTC(2024, 4, 7));
  assert.equal(valueOf("2024-05-07T10:30Z", "time"), Date.UTC(2024, 4, 7, 10, 30));
  assert.equal(valueOf("2024-05-07T10:30:15Z", "time"), Date.UTC(2024, 4, 7, 10, 30, 15));
  for (const bad of ["2024-05-07T10:30", "24-05", "May 2024", "1714000000000"]) assert.ok(Number.isNaN(valueOf(bad, "time")), bad);
  assert.ok(Number.isNaN(valueOf("Q1", "band")));
});

test("the index axis is y on a band y axis, else x", () => {
  assert.equal(indexType(scaleOf("0 0 1 1", "linear band", "0 1")), "band");
  assert.equal(indexType(scaleOf("0 0 1 1", "band linear")), "band");
  assert.equal(indexType(time), "time");
  assert.equal(indexType(linear(0, 1)), "linear");
});

test("the keyboard walk starts at either end and wraps both ways", () => {
  assert.equal(walk(4, -1, 1), 0);
  assert.equal(walk(4, -1, -1), 3);
  assert.equal(walk(4, 1, 1), 2);
  assert.equal(walk(4, 3, 1), 0);
  assert.equal(walk(4, 0, -1), 3);
  assert.equal(walk(1, 0, 1), 0);
});

test("the nearest key wins, ties go to the earlier key, ends clamp", () => {
  assert.equal(nearest([], 3), -1);
  assert.equal(nearest([7], -100), 0);
  assert.equal(nearest([7], 100), 0);
  const pos = [0, 10, 20, 40];
  assert.deepEqual([-5, 0, 4, 5, 6, 15, 29, 30, 31, 99].map((v) => nearest(pos, v)), [0, 0, 0, 0, 1, 1, 2, 2, 3, 3]);
});

test("a linear brush rounds outward to the decimals of one viewBox unit", () => {
  assert.deepEqual(toData(150, 300, linear(0, 100)), { from: 25, to: 50 });
  // 16.67 rounds down and 33.33 up, so a value the brush covers stays inside the range.
  assert.deepEqual(toData(100, 200, linear(0, 100)), { from: 16.6, to: 33.4 });
  assert.deepEqual(toData(100, 200, linear(0, 0.001)), { from: 0.000166, to: 0.000334 });
  assert.deepEqual(toData(100, 200, linear(0, 1e9)), { from: 166666666, to: 333333334 });
  assert.deepEqual(toData(100, 200, linear(-50, 50)), { from: -33.4, to: -16.6 });
  // A value on a rounding step keeps it despite float noise: 100.2 units read as 16.700000000000003.
  assert.deepEqual(toData(100, 100.2, linear(0, 100)), { from: 16.6, to: 16.7 });
  // Ends at or past the plot's edge report the domain's own ends.
  assert.deepEqual(toData(-40, 900, linear(0, 100)), { from: 0, to: 100 });
  assert.deepEqual(toData(300, 600, linear(0.1, 0.30000000000000004)), { from: 0.2, to: 0.30000000000000004 });
  // Two ends that are one value report no range.
  assert.equal(toData(150, 150, linear(0, 100)), null);
});

test("a time brush reports instants rounded to the second", () => {
  const s = scaleOf("0 0 1400 10", "time linear", "2026-11-09T00:00:00Z 2026-11-23T00:00:00Z");
  assert.deepEqual(toData(100, 700, s), { from: "2026-11-10T00:00:00Z", to: "2026-11-16T00:00:00Z" });
  const r = toData(46.44 + 100.3, 46.44 + 400, time);
  for (const v of [r.from, r.to]) assert.match(v, /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$/);
  const at = (p) => Date.UTC(2026, 10, 9) + ((p - 46.44) / 619.32) * 14 * 86400000;
  assert.ok(Math.abs(Date.parse(r.from) - at(146.74)) <= 500);
  assert.ok(Math.abs(Date.parse(r.to) - at(446.44)) <= 500);
});

test("a follower matches a band key by text and a continuous key by nearest value inside its domain", () => {
  const band = scaleOf("0 0 1 1", "band linear");
  const cats = [{ k: "Q1" }, { k: "Q2" }, { k: "Q3" }];
  assert.equal(follow(cats, band, "Q2"), 1);
  assert.equal(follow(cats, band, "q2"), -1);
  const days = ["2026-11-10", "2026-11-12", "2026-11-20"].map((k) => ({ k, n: valueOf(k, "time") }));
  assert.equal(follow(days, time, "2026-11-12"), 1);
  assert.equal(follow(days, time, "2026-11-12T23:00Z"), 1);
  assert.equal(follow(days, time, "2026-11-17"), 2);
  assert.equal(follow(days, time, "2026-11-30"), -1, "outside the domain");
  assert.equal(follow(days, time, "Q1"), -1, "not an instant");
  assert.equal(follow(days, time, "2026-11-08"), -1, "before the domain");
});

test("a histogram's bin ranges neither lead nor follow a linked crosshair", () => {
  const linear = scaleOf("0 0 600 100", "linear linear", "0 100");
  const bins = ["[0, 25)", "[25, 50)", "[50, 75]"].map((k) => ({ k, n: valueOf(k, "linear") }));
  assert.ok(bins.every((b) => Number.isNaN(b.n)));
  assert.equal(follow(bins, linear, "30"), -1, "a value finds no bin");
  assert.equal(follow(bins, linear, "[25, 50)"), -1, "nor does a range");
  const points = ["10", "30", "60"].map((k) => ({ k, n: valueOf(k, "linear") }));
  assert.equal(follow(points, linear, "[25, 50)"), -1, "a range finds no point");
  assert.equal(follow(points, linear, "31"), 1);
  assert.equal(follow([], linear, "31"), -1);
});

const log = (d0, d1, w = 600) => scaleOf(`0 0 ${w} 100`, "log linear", `${d0} ${d1}`);

test("a log axis reads values and its domain as log10, and only above zero", () => {
  assert.deepEqual(log(10, 10000000).d, [1, 7]);
  assert.equal(indexType(log(10, 10000000)), "log");
  assert.equal(valueOf("100", "log"), 2);
  assert.equal(valueOf("1e-3", "log"), -3);
  assert.equal(valueOf("0.0020", "log"), Math.log10(0.002));
  for (const bad of ["0", "-1", "0.000", "n/a", ""]) assert.ok(Number.isNaN(valueOf(bad, "log")), bad);
  // A domain with an end at or below zero has no brush.
  for (const domain of ["0 100", "-1 10", "100 10"]) assert.equal(scaleOf("0 0 1 1", "log linear", domain).d, null, domain);
});

test("a log brush converts in log space and keeps the significant digits one viewBox unit resolves", () => {
  // Six decades over 600 units: 0.01 decade per unit, a factor of 1.023, so three digits.
  const s = log(10, 10000000);
  assert.deepEqual(toData(100, 400, s), { from: 100, to: 100000 });
  // 316.23 rounds down and 316,228 up.
  assert.deepEqual(toData(150, 450, s), { from: 316, to: 317000 });
  // Two decades over 1,000 units: a factor of 1.0046 per unit, so four digits.
  assert.deepEqual(toData(250, 750, log(1, 100, 1000)), { from: 3.162, to: 31.63 });
  // Rounding down across a decade keeps the digits of the value: 999.7 to 999, not 990.
  const decade = log(1, 1000);
  assert.equal(toData(599.974, 599.99, decade).from, 999);
  // Ends at or past the plot's edge report the domain's own ends, so a brush to the edge of
  // [1, 316.2] ends at 316.2, not 316; values stay above zero.
  assert.deepEqual(toData(-40, 900, s), { from: 10, to: 10000000 });
  assert.deepEqual(toData(300, 700, log(1, 316.2)), { from: 17.78, to: 316.2 });
  assert.deepEqual(toData(0, 300, log(0.001, 1)), { from: 0.001, to: 0.0317 });
  // Two ends that are one value report no range.
  assert.equal(toData(100, 100, s), null);
});

test("a log follower takes the key nearest in log10, inside its domain", () => {
  const s = log(10, 10000);
  const keys = ["10", "100", "1000"].map((k) => ({ k, n: valueOf(k, "log") }));
  assert.equal(follow(keys, s, "100"), 1);
  assert.equal(follow(keys, s, "1e2"), 1);
  // 500 is nearer 100 by value but nearer 1,000 on the axis.
  assert.equal(follow(keys, s, "500"), 2);
  assert.equal(follow(keys, s, "0"), -1, "not a value on a log axis");
  assert.equal(follow(keys, s, "100000"), -1, "outside the domain");
});

test("a key stands at the middle of its entries, and the hit test includes the plot's edges", () => {
  assert.equal(mid([{ lo: 10, hi: 14 }]), 12);
  assert.equal(mid([{ lo: 30, hi: 34 }, { lo: 10, hi: 14 }]), 22);
  const p = [10, 20, 100, 50];
  for (const q of [[10, 20], [110, 70], [60, 45]]) assert.equal(within(q, p), true, String(q));
  for (const q of [[9.9, 30], [110.1, 30], [50, 19.9], [50, 70.1]]) assert.equal(within(q, p), false, String(q));
});

test("the model names no DOM API, so it stays testable without one", () => {
  const src = readFileSync(new URL("../interact-chart-model.js", import.meta.url), "utf8").replace(/\/\/.*|\/\*[\s\S]*?\*\//g, "");
  for (const api of ["document", "window", "getBBox", "getComputedStyle", "querySelector", "classList", "createElement", "setAttribute", "dataset", "getBoundingClientRect"])
    assert.ok(!src.includes(api), api);
});
