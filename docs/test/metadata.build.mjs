import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { sep } from "node:path";
import { test } from "node:test";

const textLength = (text) => text.replace(/&(?:amp|lt|gt|quot|#39);/g, "_").length;
const dist = new URL("../dist/", import.meta.url);
const pages = new Map();
for (const file of readdirSync(dist, { recursive: true })) {
  if (!file.endsWith("index.html")) continue;
  const path = file.split(sep).join("/");
  const route = "/" + path.replace(/index\.html$/, "");
  const head = readFileSync(new URL(path, dist), "utf8").split("</head>", 1)[0];
  pages.set(new URL(route, "https://merlion.fractalbox.dev").href, head);
}

test("each page has a distinct title and a canonical URL matching its route", () => {
  assert.ok(pages.size > 0);
  const titles = new Map();
  for (const [url, head] of pages) {
    const title = head.match(/<title>([^<]+)<\/title>/)?.[1];
    assert.ok(title && textLength(title) <= 60, `${url} has an invalid title: ${title}`);
    const description = head.match(/<meta name="description" content="([^"]+)"/)?.[1];
    assert.ok(description && textLength(description) <= 160, `${url} has an invalid description`);
    assert.ok(!titles.has(title), `${url} duplicates the title of ${titles.get(title)}`);
    titles.set(title, url);
    assert.equal(head.match(/<link rel="canonical" href="([^"]+)"/)?.[1], url);
    assert.equal(head.match(/<meta property="og:url" content="([^"]+)"/)?.[1], url);
  }
});

test("article breadcrumbs link to built pages and end at the current page", () => {
  for (const [url, head] of pages) {
    if (!/^\/(getting-started|guides|how-it-works)\//.test(new URL(url).pathname)) continue;
    const json = head.match(/<script type="application\/ld\+json">([^<]+)<\/script>/)?.[1];
    assert.ok(json, `Missing structured data on ${url}`);
    const crumbs = JSON.parse(json)["@graph"].find((node) => node["@type"] === "BreadcrumbList")?.itemListElement;
    assert.ok(crumbs?.length >= 2, `Missing breadcrumbs on ${url}`);
    for (const { item } of crumbs) assert.ok(pages.has(item), `${url} links to missing page ${item}`);
    assert.equal(crumbs.at(-1).item, url);
  }
});
