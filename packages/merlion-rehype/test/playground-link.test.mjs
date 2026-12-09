import { test } from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { deflateRawSync } from "node:zlib";
import { playgroundHref } from "../playground-link.js";
import { MAX_SOURCE_BYTES, readPlaygroundHash } from "../playground-read.js";

const FIXTURES = new URL("../../../crates/merlion-render/tests/fixtures/", import.meta.url);

const fixtureSources = () =>
  readdirSync(FIXTURES, { withFileTypes: true })
    .filter((d) => d.isDirectory())
    .flatMap((d) =>
      readdirSync(new URL(`${d.name}/`, FIXTURES))
        .filter((n) => n.endsWith(".mmd"))
        .map((n) => [`${d.name}/${n}`, readFileSync(new URL(`${d.name}/${n}`, FIXTURES), "utf8")]),
    );

const hashOf = (href) => href.slice(href.indexOf("#"));

test("every fixture survives the round trip through the browser decoder", async () => {
  const sources = fixtureSources();
  assert.ok(sources.length > 50, `${sources.length} fixtures`);
  for (const [name, source] of sources) {
    const link = await readPlaygroundHash(hashOf(playgroundHref("/playground/", { source, width: 720 })));
    assert.deepEqual(link, { source, width: 720 }, name);
  }
});

test("non-ASCII, empty and multi-line sources survive the round trip", async () => {
  for (const source of ["", "flowchart LR\n  a[\"Café → 東京 🚀\"] --> b\n", "flowchart TD\r\n  a --> b\r\n"]) {
    assert.deepEqual(await readPlaygroundHash(hashOf(playgroundHref("/playground/", { source }))), { source });
  }
});

test("the href keeps the base, replaces its fragment and carries width and direction", () => {
  const href = playgroundHref("https://example.com/playground/#old", { source: "x", width: 1600, direction: "source" });
  assert.match(href, /^https:\/\/example\.com\/playground\/#src=[A-Za-z0-9_-]+&width=1600&direction=source$/);
  // "auto" is the renderer's default and stays out of the link.
  assert.doesNotMatch(playgroundHref("/p/", { source: "x", direction: "auto" }), /direction/);
});

test("width and direction are read back, and invalid values are ignored", async () => {
  const src = deflateRawSync(Buffer.from("flowchart LR\n")).toString("base64url");
  assert.deepEqual(await readPlaygroundHash(`#src=${src}&width=560&direction=source`), {
    source: "flowchart LR\n",
    width: 560,
    direction: "source",
  });
  assert.deepEqual(await readPlaygroundHash(`src=${src}&width=-3&direction=up`), { source: "flowchart LR\n" });
  assert.deepEqual(await readPlaygroundHash(`#src=${src}&width=wide`), { source: "flowchart LR\n" });
});

test("a fragment without src is no link", async () => {
  assert.equal(await readPlaygroundHash(""), null);
  assert.equal(await readPlaygroundHash("#"), null);
  assert.equal(await readPlaygroundHash("#width=720"), null);
});

test("a src that cannot be read rejects with the reason", async () => {
  await assert.rejects(readPlaygroundHash("#src=a+b/c"), /not base64url/);
  await assert.rejects(readPlaygroundHash("#src=abcde"), /not base64url/);
  const whole = deflateRawSync(Buffer.from("flowchart LR\n  a --> b\n".repeat(20)));
  await assert.rejects(readPlaygroundHash(`#src=${whole.subarray(0, whole.length >> 1).toString("base64url")}`), /not valid deflate/);
  await assert.rejects(readPlaygroundHash(`#src=${deflateRawSync(Buffer.from([0xff, 0xfe, 0x80])).toString("base64url")}`), /not UTF-8/);
});

test("inflation stops past the core's 1 MiB input limit", async () => {
  // About 1 KiB of link that inflates to 2 MiB.
  const bomb = deflateRawSync(Buffer.alloc(2 * MAX_SOURCE_BYTES, 0x61), { level: 9 }).toString("base64url");
  assert.ok(bomb.length < 4096, `${bomb.length} chars`);
  await assert.rejects(readPlaygroundHash(`#src=${bomb}`), /larger than 1048576 bytes/);
  const limit = deflateRawSync(Buffer.alloc(MAX_SOURCE_BYTES, 0x61)).toString("base64url");
  assert.equal((await readPlaygroundHash(`#src=${limit}`)).source.length, MAX_SOURCE_BYTES);
});
