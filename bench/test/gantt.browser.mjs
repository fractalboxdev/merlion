import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { chromium } from "playwright";
import { initSync, render } from "../../packages/merlion-wasm/index.js";

test("inspect, follow links and scroll a year at 390px", async t => {
  const read = path => readFileSync(new URL("../../packages/" + path, import.meta.url));
  initSync(read("merlion-wasm/merlion.wasm"));
  const source = `gantt
    axisFormat %b
    tickInterval 1month
    section Funding
    Apply :milestone, a, 2026-01-01, 0d
    Decide :milestone, b, 2026-01-01, 0d
    Cohort :c, 2025-12-01, 2026-02-01
    ${Array.from({length: 20}, (_, i) => `Row ${i} :r${i}, 2026-12-08, 7d`).join("\n")}
    click a href "#/workspace/a"
    click b href "/records/b"`;
  const result = render(source, {
    width: 1280,
    ganttRows: { a: "Programme", b: "Programme", c: "Programme" },
    ganttWindow: { start: Date.UTC(2026, 0), end: Date.UTC(2027, 0) },
    ganttDetails: { c: "<b>plain</b>", a: "deadline", b: "decision" },
  });
  assert.equal(result.error, null);
  const browser = await chromium.launch(process.env.MERLION_BENCH_CHROMIUM ? { executablePath: process.env.MERLION_BENCH_CHROMIUM } : {});
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 390, height: 600 }, hasTouch: true });
  page.setDefaultTimeout(4000);
  await page.route("**/*", route => {
    const path = new URL(route.request().url()).pathname;
    if (path === "/viewer.js") return route.fulfill({ contentType: "text/javascript", body: read("merlion-view/gantt.js") });
    return route.fulfill({ contentType: "text/html", body: `<!doctype html>
      <main style="overflow:auto;height:240px">${result.svg}</main>
      <aside aria-live="polite"></aside><script type="module">
      import { attachGantt } from "/viewer.js";
      window.dispose = attachGantt(document.querySelector("svg"),document.querySelector("aside"));
      </script>` });
  });
  await page.goto("https://merlion.test/");
  const mark = id => page.locator(`[data-merlion-id="${id}"] .merlion-shape`);
  const panel = page.locator("aside");
  const january = page.locator(".merlion-gantt-axis").first();
  const first = await january.boundingBox();
  assert.ok(first.y >= 8 && first.y + first.height <= 248);
  await mark("c").hover();
  assert.match(await panel.textContent(), /Cohort.*2025-12-01.*2026-02-01.*<b>plain<\/b>/);
  assert.equal(await panel.locator("b").count(), 0);
  await page.keyboard.press("Tab");
  assert.match(await panel.textContent(), /Apply.*deadline/);
  await page.keyboard.press("Enter");
  assert.equal(await page.evaluate(() => document.activeElement.textContent), "Open record");
  await page.keyboard.press("Enter");
  await page.waitForURL("**/#/workspace/a");
  await mark("b").tap();
  assert.match(await panel.textContent(), /Decide.*decision/);
  assert.match(page.url(), /workspace/);
  await page.locator("main").evaluate(el => el.scrollTo(el.scrollWidth, el.scrollHeight));
  await page.waitForFunction(() => {
    const visible = text => [...document.querySelectorAll("text")].some(node => {
      const r = node.getBoundingClientRect();
      return node.textContent === text && r.left >= 8 && r.right <= 382 && r.top >= 8 && r.bottom <= 248;
    });
    return visible("Row 19") && visible("Dec");
  });
  await panel.locator("a").tap();
  await page.waitForURL("**/records/b");
  await page.evaluate(() => window.dispose());
  assert.equal(await page.locator("svg a").count(), 2);
});
