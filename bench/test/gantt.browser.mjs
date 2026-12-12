import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { chromium } from "playwright";
import { initSync, render } from "../../packages/merlion-wasm/index.js";

test("inspect, follow links and scroll a year at 390px", async t => {
  const read = path => readFileSync(new URL("../../packages/" + path, import.meta.url));
  initSync(read("merlion-wasm/merlion.wasm"));
  const source = `gantt
    topAxis
    axisFormat %b
    tickInterval 1month
    section Funding
    Apply :milestone, a, 2026-01-01, 0d
    Decide :milestone, b, 2026-01-01, 0d
    Cohort :c, 2025-12-01, 2026-02-01
    ${Array.from({length: 20}, (_, i) => `Row ${i} :r${i}, 2026-12-08, 7d`).join("\n")}
    Today :vert, today, 2026-01-02, 0d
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
  const scroller = page.locator("main");
  const hit = locator => locator.evaluate(node => {
    const r = node.getBoundingClientRect();
    const x = node.matches(".merlion-shape") ? r.width / 2 : 2;
    return node.contains(document.elementFromPoint(r.left + x, r.top + r.height / 2));
  });
  assert.ok(await hit(page.locator(".merlion-gantt-heading")), "section heading above gutter");
  assert.ok(await hit(page.locator(".merlion-gantt-axis").first()), "top axis above gutter");
  assert.ok(await hit(page.locator('[data-merlion-id="today"] text')), "vertical caption above gutter");
  const january = page.locator(".merlion-gantt-axis").filter({hasText: "Jan"}).nth(2);
  const first = await january.boundingBox();
  assert.ok(first.y >= 190 && first.y + first.height <= 248);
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
  await mark("c").hover();
  assert.match(await panel.textContent(), /Cohort/);
  await mark("b").tap();
  await scroller.evaluate(el => el.scrollTo(0, 120));
  await page.waitForFunction(y => [...document.querySelectorAll(".merlion-gantt-axis")]
    .some(t => t.textContent === "Jan" && Math.abs(t.getBoundingClientRect().y - y) < 1), first.y);
  assert.ok(await hit(january), "the lower date stays visible during vertical scrolling");
  assert.match(await panel.textContent(), /Decide/);

  // Keep the next milestone inside the scroll box, but cover it with the gutter.
  await scroller.evaluate(el => el.scrollTo(80, 0));
  await page.waitForFunction(() => document.querySelector("[data-merlion-section-heading]")
    .parentNode.getAttribute("transform") === "translate(80 0)");
  assert.ok(await hit(page.locator(".merlion-gantt-heading")));
  assert.equal(await hit(mark("a")), false);
  await page.keyboard.press("Shift+Tab");
  assert.match(await panel.textContent(), /Apply/);
  await page.waitForFunction(() => document.querySelector("[data-merlion-section-heading]")
    .parentNode.getAttribute("transform") === "translate(0 0)");
  assert.ok(await hit(mark("a")), "the focused milestone clears the gutter");
  await mark("b").tap();
  await scroller.evaluate(el => el.scrollTo(el.scrollWidth, el.scrollHeight));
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
