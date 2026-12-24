import assert from "node:assert/strict";
import { test } from "node:test";
import { diagramTitle } from "../index.js";

// A lazy capture followed by `[ \t]*$` takes tens of seconds on these; the linear form, milliseconds.
const blanks = " ".repeat(200_000);
const within = (source, expected) => {
  const start = performance.now();
  assert.equal(diagramTitle(source), expected);
  const ms = performance.now() - start;
  assert.ok(ms < 2000, `took ${ms.toFixed(0)} ms`);
};

test("a long blank run in a title line costs linear time", () => {
  within(`---\ntitle: a${blanks}b  \n---\nflowchart LR\n`, `a${blanks}b`);
  within(`flowchart LR\naccTitle: a${blanks}b\t \n`, `a${blanks}b`);
  within(`gantt\ntitle a${blanks}b \n`, `a${blanks}b`);
  within(`---\naccTitle: a${blanks}b\n---\nquadrantChart\n`, `a${blanks}b`);
});

test("trailing blanks after many quadrant statements cost linear time", () => {
  within(`quadrantChart\ntitle T\n${"x;".repeat(50_000)}${blanks}\n`, "T");
});

test("titles are trimmed and blank ones fall through", () => {
  assert.equal(diagramTitle("---\ntitle: 'F'  \n---\nflowchart LR\naccTitle:   \n"), "F");
  assert.equal(diagramTitle("gantt\ntitle    \ntitle  G \t\n"), "G");
  assert.equal(diagramTitle("flowchart LR\n"), null);
});
