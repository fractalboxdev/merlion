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

test("timeline zoom, calendar periods, lanes and record details at 390px", async t => {
  const read = path => readFileSync(new URL("../../packages/" + path, import.meta.url));
  initSync(read("merlion-wasm/merlion.wasm"));
  const result = render(`gantt
    section Funding
    Application :milestone, a, 2027-12-21, 0d
    Decision :milestone, b, 2027-12-21, 0d
    Programme :p, 2027-11-01, 2028-04-02
    Next :milestone, n, 2028-01-01, 0d
    Leap day :milestone, l, 2028-02-29, 0d
    section Events
    Workshop :milestone, e, 2027-12-15, 0d
    Today :vert, now, 2027-12-13, 0d
    click now href "/calendar"
    click b href "#/records/b"
    click a href "#/records/a"`, {
    ganttRows: { a: "one", b: "one", p: "one", n: "two" },
    ganttDetails: { a: "<b>plain</b>", now: "Calendar reference" },
  });
  assert.equal(result.error, null);
  const browser = await chromium.launch(process.env.MERLION_BENCH_CHROMIUM ? { executablePath: process.env.MERLION_BENCH_CHROMIUM } : {});
  t.after(() => browser.close());
  const page = await browser.newPage({ viewport: { width: 390, height: 600 }, hasTouch: true });
  page.setDefaultTimeout(4000);
  await page.route("**/*", route => {
    if (route.request().url().endsWith("/timeline.js"))
      return route.fulfill({ contentType: "text/javascript", body: read("merlion-view/timeline.js") });
    return route.fulfill({ contentType: "text/html", body: `<!doctype html><main>${result.svg}</main>
      <script type="module">
        import { attachTimeline } from "/timeline.js";
        window.dispose = attachTimeline(document.querySelector("svg"), {
          window: { start: Date.UTC(2027, 11), end: Date.UTC(2028, 1) },
          titles: { one: "Fellowship", two: "Fellowship" }, today: "now",
          marks: { b: { shape: "diamond" }, e: { shape: "square", kind: "Event" } },
        });
      </script>` });
  });
  await page.goto("https://merlion.test/");
  const click = name => page.getByRole("button", { name, exact: true }).click();
  const range = () => page.locator("nav strong").textContent();
  const mark = id => page.locator(`[data-id="${id}"]`);
  const assertEmpty = async message => {
    const empty = page.locator("p.name");
    assert.match(await empty.textContent(), message);
    assert.ok(await empty.evaluate(el => {
      const box = el.closest(".scroll").getBoundingClientRect();
      const text = document.createRange();
      text.selectNodeContents(el);
      const r = text.getBoundingClientRect();
      return r.left >= box.left && r.right <= box.right && r.top >= box.top && r.bottom <= box.bottom;
    }), "empty state text must be visible inside the scrollport");
  };
  assert.equal(await page.locator(".name strong").filter({ hasText: "Fellowship" }).count(), 2);
  assert.ok((await mark("a").boundingBox()).y + 32 <= (await mark("b").boundingBox()).y);
  assert.match(await page.locator("footer").textContent(), /Event/);
  assert.match(await page.locator(".name").allTextContents().then(lines => lines.join()), /Nov 1, 2027.*Apr 2, 2028/);
  await mark("now").tap();
  assert.match(await page.locator("output").textContent(), /Today.*Dec 13, 2027.*Calendar reference/);
  assert.equal(await page.locator("output a").getAttribute("href"), "/calendar");
  await mark("now").focus();
  await page.keyboard.press("Enter");
  assert.ok(await page.locator("output a").evaluate(el => el.matches(":focus")));
  await page.keyboard.press("Escape");
  assert.ok(await mark("now").evaluate(el => el.matches(":focus")));
  await mark("a").focus();
  await page.keyboard.press("Enter");
  assert.ok(await page.locator("output a").evaluate(link => {
    const r = link.getBoundingClientRect();
    return link.matches(":focus") && r.top >= 0 && r.bottom <= innerHeight;
  }), "the focused record link must be on screen");
  await page.keyboard.press("Escape");
  assert.ok(await mark("a").evaluate(el => el.matches(":focus")));
  assert.equal(await page.locator("[data-selected]").count(), 0);
  await mark("a").tap();
  assert.match(await page.locator("output").textContent(), /<b>plain<\/b>/);
  assert.equal(await page.locator("output b").count(), 0);
  assert.equal(await page.locator("output a").getAttribute("href"), "#/records/a");
  await mark("b").hover();
  assert.match(await page.locator(".preview").textContent(), /Decision/);
  assert.equal(await page.locator("output a").getAttribute("href"), "#/records/a");
  await click("Zoom in");
  assert.equal(await range(), "Dec 6, 2027 – Jan 5, 2028");
  await click("Zoom out");
  assert.equal(await range(), "Nov 20, 2027 – Jan 20, 2028");
  await click("Month");
  assert.equal(await range(), "Dec 1, 2027 – Dec 31, 2027");
  assert.equal(await mark("n").count(), 0);
  await click("Next period");
  assert.equal(await range(), "Jan 1, 2028 – Jan 31, 2028");
  await click("Next period");
  assert.equal(await range(), "Feb 1, 2028 – Feb 29, 2028");
  assert.equal(await mark("l").count(), 1);
  await click("Quarter");
  assert.equal(await range(), "Jan 1, 2028 – Mar 31, 2028");
  await click("Previous period");
  assert.equal(await range(), "Oct 1, 2027 – Dec 31, 2027");
  await click("Year");
  assert.equal(await range(), "Jan 1, 2027 – Dec 31, 2027");
  await click("Next period");
  assert.equal(await range(), "Jan 1, 2028 – Dec 31, 2028");
  await click("Funding lane");
  assert.equal(await page.locator(".mark").count(), 0);
  await click("Reset date range");
  assert.equal(await range(), "Dec 1, 2027 – Jan 31, 2028");
  assert.equal(await mark("a").count(), 0);
  await click("Funding lane");
  await click("Events");
  await click("Funding");
  await assertEmpty(/Select a lane/);
  await click("Funding");
  await click("Next period");
  await click("Next period");
  await assertEmpty(/No dates in this period/);
  await click("Reset date range");
  await page.setViewportSize({width: 1280, height: 850});
  await page.locator("main").evaluate(el => el.style.cssText = "width:390px;margin-left:400px");
  await click("Reset date range");
  const assertCentered = async el => {
    const r = await el.boundingBox();
    const box = await page.locator(".scroll").boundingBox();
    const name = await page.locator(".scale .name").boundingBox();
    const mid = (name.x + name.width + box.x + box.width) / 2;
    assert.ok(Math.abs(r.x + r.width / 2 - mid) < 2, "center within plot independently of page offset");
  };
  await assertCentered(page.locator(".scale .line"));
  await mark("a").click();
  await click("Zoom in");
  await assertCentered(mark("a"));
  await page.getByLabel("Show dates").uncheck();
  assert.equal(await page.locator(".name span").count(), 0);
  await page.evaluate(() => window.dispose());
  assert.equal(await page.locator("svg.merlion-gantt").count(), 1);
});
