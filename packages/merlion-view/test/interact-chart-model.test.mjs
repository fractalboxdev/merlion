// specs/chart-interaction.md#testing: the chart module's pure logic, without a DOM.
import { test } from "node:test";
import assert from "node:assert/strict";
import { scaleOf, valueOf, indexType, nearest, toData, follow } from "../interact-chart-model.js";

const time = scaleOf("46.44 59.04 619.32 333.04", "time linear", "2026-11-09T00:00:00Z 2026-11-23T00:00:00Z");
const linear = (d0, d1, w = 600) => scaleOf(`0 0 ${w} 100`, "linear linear", `${d0} ${d1}`);

test("the scale reads the root attributes, and a malformed one leaves the module inactive", () => {
  assert.deepEqual(time.p, [46.44, 59.04, 619.32, 333.04]);
  assert.deepEqual([time.x, time.y], ["time", "linear"]);
  assert.deepEqual(time.d, [Date.UTC(2026, 10, 9), Date.UTC(2026, 10, 23)]);
  assert.deepEqual(scaleOf("1 2 3 4", "band linear", undefined), { p: [1, 2, 3, 4], x: "band", y: "linear", d: null });
  for (const [plot, axes] of [
    [undefined, "band linear"],
    ["1 2 3", "band linear"],
    ["1 2 3 4 5", "band linear"],
    ["1 2 0 4", "band linear"],
    ["1 2 3 x", "band linear"],
    ["1 2 3 4", undefined],
    ["1 2 3 4", "band"],
    ["1 2 3 4", "band linear time"],
    ["1 2 3 4", "log linear"],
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

test("the nearest key wins, ties go to the earlier key, ends clamp", () => {
  assert.equal(nearest([], 3), -1);
  assert.equal(nearest([7], -100), 0);
  assert.equal(nearest([7], 100), 0);
  const pos = [0, 10, 20, 40];
  assert.deepEqual([-5, 0, 4, 5, 6, 15, 29, 30, 31, 99].map((v) => nearest(pos, v)), [0, 0, 0, 0, 1, 1, 2, 2, 3, 3]);
});

test("a linear brush rounds to the decimals of one viewBox unit", () => {
  assert.deepEqual(toData(150, 300, linear(0, 100)), { from: 25, to: 50 });
  assert.deepEqual(toData(100, 200, linear(0, 100)), { from: 16.7, to: 33.3 });
  assert.deepEqual(toData(100, 200, linear(0, 0.001)), { from: 0.000167, to: 0.000333 });
  assert.deepEqual(toData(100, 200, linear(0, 1e9)), { from: 166666667, to: 333333333 });
  assert.deepEqual(toData(100, 200, linear(-50, 50)), { from: -33.3, to: -16.7 });
  // Ends past the plot clamp to the domain.
  assert.deepEqual(toData(-40, 900, linear(0, 100)), { from: 0, to: 100 });
  // Two ends that round to one value report no range.
  assert.equal(toData(100, 100.2, linear(0, 100)), null);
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
