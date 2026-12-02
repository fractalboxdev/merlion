// Field labels in authored detail panels (specs/interaction.md#authored-details), no DOM.
import { test } from "node:test";
import assert from "node:assert/strict";
import { runs } from "../interact-details.js";

const L = (t) => [t, true];
const T = (t) => [t, false];

test("a leading field label is its own run", () => {
  assert.deepEqual(runs("Partner fit: high. The only vendor."), [L("Partner fit:"), T(" high. The only vendor.")]);
});

test("a label after a · separator is a run too", () => {
  assert.deepEqual(runs("Support: vendor SLA · Hardware: any GPU."), [
    L("Support:"),
    T(" vendor SLA · "),
    L("Hardware:"),
    T(" any GPU."),
  ]);
});

test("prose without a leading label stays one run", () => {
  assert.deepEqual(runs("Workspace apps — A visual platform for building RAG apps."), [
    T("Workspace apps — A visual platform for building RAG apps."),
  ]);
});

test("a colon mid-sentence, a URL or a time is not a label", () => {
  for (const line of [
    "The vendor ships one thing. Its catch: a licence.",
    "See https://example.com: docs.",
    "Opens at 10:30 daily.",
    "A sentence well past the label length limit before it reaches: the colon.",
    " Leading space: no label.",
  ])
    assert.deepEqual(runs(line), [T(line)], line);
});

test("an empty line has no runs", () => {
  assert.deepEqual(runs(""), []);
});
