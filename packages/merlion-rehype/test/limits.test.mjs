import assert from "node:assert/strict";
import { test } from "node:test";
import { svgCaption } from "../index.js";

test("reading the caption from a long SVG costs linear time", () => {
  const long = "a".repeat(200_000);
  const start = performance.now();
  assert.equal(svgCaption(`<svg data-x="${long}">\n<title id="t">${long}</title></svg>`), long);
  assert.equal(svgCaption(`<svg ${" ".repeat(200_000)}`), null);
  assert.equal(svgCaption(`<svg>${" ".repeat(200_000)}<title>`), null);
  const ms = performance.now() - start;
  assert.ok(ms < 2000, `took ${ms.toFixed(0)} ms`);
});
