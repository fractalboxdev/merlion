// Real-browser regressions for XML descriptions, native detail-panel scrolling, layer-map cards and
// architecture maps.
import { after, before, test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";

const repo = new URL("../../", import.meta.url);
const binary = process.env.MERLION_BIN ?? fileURLToPath(new URL("target/release/merlion", repo));
const modules = new Map(["merlion-view.js", "zoom.js", "interact.js", "interact-details.js", "interact-model.js", "interact-seq.js", "interact-state.js", "steps.js"].map((name) => [
  `/${name}`, readFileSync(new URL(`packages/merlion-view/${name}`, repo), "utf8"),
]));
const render = (source, prefix = "viewer-test") => {
  const result = JSON.parse(execFileSync(binary, ["render", "--json", "--id-prefix", prefix], { input: source, encoding: "utf8" }));
  assert.equal(result.error, null, JSON.stringify(result.diagnostics));
  return result.svg;
};
const renderLayerMap = (spec, width = 960) => {
  const args = ["render", "--layer-map", "--json", "--id-prefix", "viewer-test", "--width", String(width)];
  const result = JSON.parse(execFileSync(binary, args, { input: spec, encoding: "utf8" }));
  assert.equal(result.error, null, JSON.stringify(result.diagnostics));
  return result;
};
const renderArchitecture = (spec, view = null) => {
  const args = ["render", "--architecture", "--json", "--id-prefix", "viewer-test", ...(view ? ["--view", view] : [])];
  const result = JSON.parse(execFileSync(binary, args, { input: spec, encoding: "utf8" }));
  assert.equal(result.error, null, JSON.stringify(result.diagnostics));
  return result;
};
let browser;
before(async () => {
  browser = await chromium.launch(process.env.MERLION_BENCH_CHROMIUM ? { executablePath: process.env.MERLION_BENCH_CHROMIUM } : {});
});
after(async () => { await browser?.close(); });

// `box` sizes the host and the drawing for a diagram larger than the default 440 × 260 box.
const open = async (svg, wide = false, box = null) => {
  const page = await browser.newPage({ viewport: { width: 1100, height: 700 }, reducedMotion: "reduce" });
  page.setDefaultTimeout(5000);
  await page.context().route("**/*", async (route) => {
    const path = new URL(route.request().url()).pathname;
    if (path === "/") return route.fulfill({ contentType: "text/html", body: '<!doctype html><style>merlion-view{display:block;width:440px;height:260px;margin:70px;--merlion-bg:white}</style><script type="module">import "/interact.js";window.ready=true;</script>' });
    if (path === "/details") return route.fulfill({ contentType: "text/html", body: "<!doctype html><title>Details</title>" });
    if (modules.has(path)) return route.fulfill({ contentType: "application/javascript", body: modules.get(path) });
    return route.abort();
  });
  await page.goto("http://merlion.test/");
  await page.waitForFunction(() => window.ready);
  const parsed = await page.evaluate(({ svg, wide, box }) => {
    const xml = new DOMParser().parseFromString(svg, "image/svg+xml");
    const error = xml.querySelector("parsererror")?.textContent;
    if (error) return { error };
    const node = xml.querySelector("[data-merlion-description]");
    const description = node?.getAttribute("data-merlion-description");
    const host = document.createElement("merlion-view");
    host.setAttribute("controls", "always");
    const drawing = document.importNode(xml.documentElement, true);
    drawing.style.cssText = `width:${box?.draw ?? (wide ? 1000 : 400)}px;max-width:none;flex:none`;
    if (box) host.style.cssText = `width:${box.width}px;height:${box.height}px`;
    host.append(drawing);
    document.body.append(host);
    return { description };
  }, { svg, wide, box });
  assert.equal(parsed.error, undefined);
  await page.waitForFunction(() => document.querySelector("merlion-view")?.hasAttribute("data-merlion-interactive"));
  return { page, description: parsed.description };
};

for (const header of ["flowchart LR\nA[Alpha] --> B[Beta]", 'stateDiagram-v2\nstate "Alpha" as A\nA --> B']) {
  test(`${header.split("\n")[0]} descriptions survive an XML round trip`, async () => {
    const svg = render(`${header}\nclick A href "/details" "First line.<br/>Second line."\n`);
    const { page, description } = await open(svg);
    try {
      assert.equal(description, "First line.\nSecond line.");
      await page.locator('[data-merlion-id="A"]').click();
      await page.getByRole("button", { name: "Close details" }).waitFor();
      assert.equal(await page.getByRole("region", { name: "Alpha details" }).locator("div").nth(1).textContent(), "First line.\nSecond line.");
      assert.equal(await page.getByRole("region", { name: "Alpha details" }).locator("p").count(), 2);
      assert.equal(await page.getByRole("link", { name: "Read more" }).getAttribute("href"), "http://merlion.test/details");
      assert.equal(page.url(), "http://merlion.test/");
      const [source] = await Promise.all([
        page.context().waitForEvent("page"),
        page.locator('[data-merlion-id="A"]').click({ modifiers: ["ControlOrMeta"] }),
      ]);
      try { await source.waitForURL("http://merlion.test/details"); }
      finally { await source.close(); }
    } finally { await page.close(); }
  });
}

for (const fullscreen of [false, true]) {
  test(`detail-panel arrow keys scroll natively${fullscreen ? " in fullscreen" : ""} and Escape closes details`, async () => {
    const details = Array.from({ length: 70 }, (_, i) => `Explanation paragraph ${i + 1}.`).join("<br/>");
    const { page } = await open(render(`flowchart LR\nA[Alpha] --> B[Beta]\nclick A href "/details" "${details}"\n`), true);
    try {
      if (fullscreen) await page.getByRole("button", { name: "Fullscreen", exact: true }).click();
      await page.locator('[data-merlion-id="A"]').click();
      const close = page.getByRole("button", { name: "Close details" });
      await close.waitFor();
      await close.focus();
      const before = await page.evaluate(() => {
        const host = document.querySelector("merlion-view");
        const pop = host.shadowRoot.querySelector('[part="tooltip"]') ?? host.querySelector('[part="tooltip"]');
        pop.scrollTop = pop.scrollHeight;
        return { scroll: pop.scrollTop, transform: host.querySelector("svg").style.transform, panel: { height: pop.clientHeight, content: pop.scrollHeight, css: pop.style.cssText, text: pop.textContent.length } };
      });
      assert.ok(before.scroll > 0, `the explanation genuinely overflows its panel: ${JSON.stringify(before.panel)}`);
      await page.keyboard.press("ArrowUp");
      await page.waitForFunction((scroll) => {
        const host = document.querySelector("merlion-view");
        const pop = host.shadowRoot.querySelector('[part="tooltip"]') ?? host.querySelector('[part="tooltip"]');
        return pop.scrollTop < scroll;
      }, before.scroll, { timeout: 3000 });
      assert.equal(await page.locator("merlion-view svg").first().evaluate((svg) => svg.style.transform), before.transform, "scrolling the panel never pans the drawing");
      await page.keyboard.press("Escape");
      await close.waitFor({ state: "detached" });
      if (fullscreen) assert.equal(await page.locator("dialog").evaluate((dialog) => dialog.open), true);
      else {
        assert.equal(await page.locator("merlion-view").evaluate((host) => document.activeElement === host), true);
        await page.keyboard.press("Shift+ArrowRight");
        assert.notEqual(await page.locator("merlion-view svg").first().evaluate((svg) => svg.style.transform), before.transform, "diagram keyboard panning remains available after closing details");
      }
    } finally { await page.close(); }
  });
}

// Charts (specs/chart-interaction.md#testing): fixtures rendered by the CLI, inlined in
// <merlion-view> hosts on a page that imports only the base element.
const chartModules = new Map(["merlion-view.js", "zoom.js", "interact.js", "interact-model.js", "interact-chart.js", "interact-chart-model.js", "interact-chart-dom.js", "interact-arc.js", "interact-cell.js", "interact-facet.js"].map((name) => [
  `/${name}`, readFileSync(new URL(`packages/merlion-view/${name}`, repo), "utf8"),
]));
/** Renders a chart fixture by name, or a spec given as JSON text. */
const renderChart = (name, prefix) => {
  const input = name.startsWith("{") ? name : readFileSync(new URL(`crates/merlion-render/tests/fixtures/chart/${name}.json`, repo), "utf8");
  const result = JSON.parse(execFileSync(binary, ["render", "--chart", "--json", "--id-prefix", prefix], { input, encoding: "utf8" }));
  assert.equal(result.error, null, JSON.stringify(result.diagnostics));
  return result.svg;
};

/** A page of hosts, one per `[fixture, attributes]`; resolves once every host is interactive. */
const openCharts = async (charts, { pan = false } = {}) => {
  const page = await browser.newPage({ viewport: { width: 1100, height: 1400 }, reducedMotion: "reduce" });
  page.setDefaultTimeout(5000);
  const fetched = [];
  await page.context().route("**/*", async (route) => {
    const path = new URL(route.request().url()).pathname;
    fetched.push(path);
    if (path === "/") return route.fulfill({ contentType: "text/html", body: `<!doctype html><style>merlion-view{display:block;width:760px;${pan ? "height:300px;" : ""}margin:10px;--merlion-bg:white}</style><script type="module">import "/merlion-view.js";window.ready=true;</script>` });
    if (chartModules.has(path)) return route.fulfill({ contentType: "application/javascript", body: chartModules.get(path) });
    return route.abort();
  });
  await page.goto("http://merlion.test/");
  await page.waitForFunction(() => window.ready);
  const svgs = charts.map(([name], i) => renderChart(name, `chart-${i}`));
  await page.evaluate(({ svgs, attrs }) => {
    window.brushes = [];
    svgs.forEach((svg, i) => {
      const host = document.createElement("merlion-view");
      host.setAttribute("controls", "always");
      for (const [k, v] of Object.entries(attrs[i] ?? {})) host.setAttribute(k, v);
      host.addEventListener("merlion-brush", (e) => window.brushes.push({ i, detail: e.detail }));
      const drawing = new DOMParser().parseFromString(svg, "image/svg+xml").documentElement;
      host.append(document.importNode(drawing, true));
      document.body.append(host);
    });
    // viewBox units → client coordinates of host i's SVG.
    window.at = (i, x, y) => {
      const svg = document.querySelectorAll("merlion-view")[i].querySelector("svg");
      const r = svg.getBoundingClientRect();
      const b = svg.viewBox.baseVal;
      const z = Math.min(r.width / b.width, r.height / b.height);
      return [r.left + (r.width - b.width * z) / 2 + (x - b.x) * z, r.top + (r.height - b.height * z) / 2 + (y - b.y) * z];
    };
    window.html = () => [...document.querySelectorAll("merlion-view svg")].map((s) => s.outerHTML);
  }, { svgs, attrs: charts.map(([, a]) => a) });
  await page.waitForFunction((n) => [...document.querySelectorAll("merlion-view")].filter((h) => h.hasAttribute("data-merlion-interactive")).length === n, charts.length);
  const host = (i = 0) => page.locator("merlion-view").nth(i);
  const plot = (i = 0) => host(i).locator(":scope > svg").evaluate((svg) => svg.dataset.merlionPlot.split(" ").map(Number));
  const move = async (i, x, y) => {
    const [cx, cy] = await page.evaluate(([i, x, y]) => window.at(i, x, y), [i, x, y]);
    await page.mouse.move(cx, cy);
  };
  const readout = () => page.evaluate(() => {
    const pops = [...document.querySelectorAll("merlion-view")].map((h) => h.shadowRoot.querySelector('[part="tooltip"]') ?? h.querySelector('[part="tooltip"]'));
    return pops.map((p) => (p?.isConnected ? [...p.children].map((d) => d.textContent) : null));
  });
  const guide = (i = 0) => host(i).locator(":scope > svg").evaluate((svg) => {
    const g = svg.querySelector(":scope>.merlion-chart-guide");
    return g && ["x1", "y1", "x2", "y2"].map((k) => +g.getAttribute(k));
  });
  return { page, fetched, host, plot, move, readout, guide };
};

/** The entries of the key whose index-axis text is `key`, as the readout lists them: each colour and text once. */
const rows = (svg, key, onY = false) => svg.evaluate((svg, [key, onY]) => {
  const sel = ".merlion-chart-bar>.merlion-chart-item,.merlion-chart-dot>.merlion-chart-item,.merlion-chart-point";
  const seen = new Set();
  return [...svg.querySelectorAll(sel)]
    .filter((el) => (onY ? el.dataset.merlionY : el.dataset.merlionX) === key)
    .map((el) => {
      const d = el.dataset;
      const v = (onY ? d.merlionX : d.merlionY) + (d.merlionY2 ? ` – ${d.merlionY2}` : "") + (d.merlionShare ? ` (${d.merlionShare})` : "") + (d.merlionQ1 ? ` (${d.merlionQ1} – ${d.merlionQ3})` : "") + (d.merlionSize ? `, size ${d.merlionSize}` : "");
      return [getComputedStyle(el).color, `■ ${d.merlionSeries != null ? `${d.merlionSeries}: ` : ""}${v}`];
    })
    .filter((r) => !seen.has(r.join()) && seen.add(r.join()))
    .map((r) => r[1]);
}, [key, onY]);

test("a pointer move that stays on a key costs one search over cached positions", async () => {
  const t = await openCharts([["time-lines"]]);
  try {
    const [px, py, pw, ph] = await t.plot();
    await t.move(0, px + pw / 2, py + ph / 2);
    assert.ok(await t.guide());
    // Count the arrays built while the pointer moves within the same key's reach.
    await t.page.evaluate(() => {
      const map = Array.prototype.map;
      window.maps = 0;
      Array.prototype.map = function (...a) { window.maps++; return map.apply(this, a); };
      window.unmap = () => (Array.prototype.map = map);
    });
    await t.move(0, px + pw / 2 + 0.5, py + ph / 2 + 3);
    const maps = await t.page.evaluate(() => (window.unmap(), window.maps));
    assert.equal(maps, 0);
    assert.ok(await t.guide());
  } finally { await t.page.close(); }
});

test("a chart loads the chart module and not the diagram module", async () => {
  const { page, fetched } = await openCharts([["time-lines"]]);
  try {
    assert.ok(fetched.includes("/interact-chart.js"));
    assert.ok(!fetched.includes("/interact.js"), fetched.join(" "));
    assert.ok(!fetched.includes("/interact-arc.js"), "an axis chart never fetches the arc module");
    assert.ok(!fetched.includes("/interact-cell.js"), "an axis chart never fetches the heatmap module");
    assert.ok(!fetched.includes("/interact-facet.js"), "a single-plot chart never fetches the facet module");
  } finally { await page.close(); }
});

for (const [name, onY] of [["area-range", false], ["grouped-bars", false], ["stacked-area", false], ["dumbbell", true], ["ranked-bars", true], ["waterfall-revenue", false], ["waterfall-budget", true], ["normalize-revenue-mix", false], ["normalize-market-share", false], ["normalize-survey", true], ["boxplot-salaries", false], ["boxplot-multiples", true], ["boxplot-latency", true], ["bubble-software", false], ["bubble-countries", false], ["histogram-deal-sizes", false], ["histogram-returns", false]]) {
  test(`${name}: the crosshair snaps to the nearest key and reads out its entries as written`, async () => {
    const t = await openCharts([[name]]);
    try {
      const svg = t.host().locator(":scope > svg");
      const [px, py, pw, ph] = await t.plot();
      // Every entry's key and position along the index axis, from its geometry.
      const keys = await svg.evaluate((svg, onY) => {
        const m = new Map();
        for (const el of svg.querySelectorAll(".merlion-chart-bar>.merlion-chart-item,.merlion-chart-dot>.merlion-chart-item,.merlion-chart-point")) {
          const k = onY ? el.dataset.merlionY : el.dataset.merlionX;
          const b = el.getBBox();
          const [lo, hi] = onY ? [b.y, b.y + b.height] : [b.x, b.x + b.width];
          const e = m.get(k) ?? [Infinity, -Infinity];
          m.set(k, [Math.min(e[0], lo), Math.max(e[1], hi)]);
        }
        return [...m].map(([k, [lo, hi]]) => [k, (lo + hi) / 2]).sort((a, b) => a[1] - b[1]);
      }, onY);
      assert.ok(keys.length >= 2, name);
      for (const [k, at] of [keys[0], keys[Math.floor(keys.length / 2)], keys.at(-1)]) {
        // Point a little off the key, toward the plot's centre, still nearer it than its neighbours.
        if (onY) await t.move(0, px + pw / 2, at + (at < py + ph / 2 ? 1 : -1));
        else await t.move(0, at + (at < px + pw / 2 ? 1 : -1), py + ph / 2);
        const g = await t.guide();
        assert.ok(g, `${name} ${k}: a guide`);
        if (onY) assert.deepEqual([g[1], g[3]].map((v) => +v.toFixed(2)), [+at.toFixed(2), +at.toFixed(2)], `${name} ${k}`);
        else assert.deepEqual([g[0], g[2]].map((v) => +v.toFixed(2)), [+at.toFixed(2), +at.toFixed(2)], `${name} ${k}`);
        const [shown] = await t.readout();
        assert.deepEqual(shown, [k, ...(await rows(svg, k, onY))], `${name} ${k}`);
        // Every row fits one line: the popover is never capped below its own width.
        const heights = await t.page.evaluate(() => [...document.querySelector("merlion-view").shadowRoot.querySelector('[part="tooltip"]').children].map((d) => d.getBoundingClientRect().height));
        assert.ok(heights.every((h) => h < 25), `${name} ${k}: ${heights}`);
      }
      // Out of the plot, the pointer's crosshair hides and the markup is back as it was.
      await t.move(0, px - 20, py - 20);
      assert.equal(await t.guide(), null);
      assert.equal(await t.host().evaluate((h) => h.hasAttribute("data-merlion-state")), false);
      assert.equal(await svg.evaluate((s) => s.querySelectorAll(".merlion-lit").length), 0);
    } finally { await t.page.close(); }
  });
}

// A waterfall's mark group carries `merlion-chart-bar`, so each bar is an entry of its own
// category, read out by its change as written; the connectors are not entries.
for (const [name, onY] of [["waterfall-ebitda", false], ["waterfall-budget", true]]) {
  test(`${name}: each bar reads out its change as written, and the walk follows the rows`, async () => {
    const t = await openCharts([[name]]);
    try {
      const svg = t.host().locator(":scope > svg");
      const [initial] = await t.page.evaluate(() => window.html());
      const bars = await svg.evaluate((s, onY) => [...s.querySelectorAll(".merlion-chart-waterfall>.merlion-chart-item")].map((el) => {
        const d = el.dataset;
        return [onY ? d.merlionY : d.merlionX, onY ? d.merlionX : d.merlionY];
      }), onY);
      assert.ok(bars.length >= 6, name);
      await t.host().focus();
      const said = () => t.host().evaluate((h) => h.shadowRoot.querySelector('[role="status"]').textContent);
      for (const [key, change] of bars) {
        await t.page.keyboard.press(onY ? "ArrowDown" : "ArrowRight");
        const [shown] = await t.readout();
        assert.deepEqual(shown, [key, `■ ${change}`], `${name} ${key}`);
        assert.equal(await said(), `${key}. ${change}`);
        const lit = await svg.evaluate((s) => [...s.querySelectorAll(".merlion-lit")].map((el) => el.getAttribute("class")));
        assert.equal(lit.length, 1, `${name} ${key}: one bar lit`);
        assert.ok(lit[0].startsWith("merlion-chart-item "), lit[0]);
      }
      // The walk wraps from the last bar to the first.
      await t.page.keyboard.press(onY ? "ArrowDown" : "ArrowRight");
      assert.equal((await t.readout())[0][0], bars[0][0]);
      assert.equal(await svg.evaluate((s) => s.querySelector(".merlion-chart-connector").classList.length), 1);
      await t.page.keyboard.press("Escape");
      assert.equal(await t.guide(), null);
      assert.equal((await t.page.evaluate(() => window.html()))[0], initial);
    } finally { await t.page.close(); }
  });
}

// A box plot's mark group carries `merlion-chart-bar`, so each box is an entry of its
// category, read out by its median and quartiles; its outliers are not entries.
for (const [name, onY] of [["boxplot-salaries", false], ["boxplot-latency", true]]) {
  test(`${name}: each box reads out its median and quartiles, and the walk follows the categories`, async () => {
    const t = await openCharts([[name]]);
    try {
      const svg = t.host().locator(":scope > svg");
      const [initial] = await t.page.evaluate(() => window.html());
      // Each category's readout rows, from the boxes' attributes in document order.
      const keys = await svg.evaluate((s, onY) => {
        const m = new Map();
        for (const el of s.querySelectorAll(".merlion-chart-boxplot>.merlion-chart-item")) {
          const d = el.dataset;
          const k = onY ? d.merlionY : d.merlionX;
          const row = `■ ${d.merlionSeries != null ? `${d.merlionSeries}: ` : ""}${onY ? d.merlionX : d.merlionY} (${d.merlionQ1} – ${d.merlionQ3})`;
          m.set(k, [...(m.get(k) ?? []), row]);
        }
        return [...m];
      }, onY);
      assert.ok(keys.length >= 5, name);
      await t.host().focus();
      const said = () => t.host().evaluate((h) => h.shadowRoot.querySelector('[role="status"]').textContent);
      for (const [key, lines] of keys) {
        await t.page.keyboard.press(onY ? "ArrowDown" : "ArrowRight");
        const [shown] = await t.readout();
        assert.deepEqual(shown, [key, ...lines], `${name} ${key}`);
        assert.equal(await said(), [key, ...lines.map((l) => l.slice(2))].join(". "));
        // The category's boxes are lit, never an outlier on its own.
        const lit = await svg.evaluate((s) => [...s.querySelectorAll(".merlion-lit")].map((el) => el.getAttribute("class")));
        assert.equal(lit.length, lines.length, `${name} ${key}`);
        assert.ok(lit.every((c) => c.startsWith("merlion-chart-item ")), lit.join());
      }
      assert.ok(await svg.evaluate((s) => s.querySelectorAll(".merlion-chart-outlier").length) > 0);
      await t.page.keyboard.press(onY ? "ArrowDown" : "ArrowRight");
      assert.equal((await t.readout())[0][0], keys[0][0]);
      await t.page.keyboard.press("Escape");
      assert.equal(await t.guide(), null);
      assert.equal((await t.page.evaluate(() => window.html()))[0], initial);
    } finally { await t.page.close(); }
  });
}

test("a box plot's legend hides a series' boxes with their outliers, and Show all restores the markup", async () => {
  const t = await openCharts([["boxplot-latency"]]);
  try {
    const svg = t.host().locator(":scope > svg");
    const [initial] = await t.page.evaluate(() => window.html());
    await t.host().focus();
    await t.page.keyboard.press("2");
    const hidden = await svg.evaluate((s) => [...s.querySelectorAll(".merlion-chart-boxplot .merlion-hidden")].map((el) => [el.getAttribute("class").split(" ")[0], el.dataset.merlionSeries]));
    assert.ok(hidden.length > 5);
    assert.ok(hidden.every(([, series]) => series === "p95"), JSON.stringify(hidden));
    assert.ok(hidden.some(([c]) => c === "merlion-chart-outlier"));
    // The readout lists the visible series only.
    await t.page.keyboard.press("ArrowDown");
    const [shown] = await t.readout();
    assert.equal(shown.length, 2);
    assert.ok(shown[1].startsWith("■ p50: "), shown[1]);
    await t.page.keyboard.press("Escape");
    await t.page.keyboard.press("2");
    assert.equal((await t.page.evaluate(() => window.html()))[0], initial);
  } finally { await t.page.close(); }
});

test("a normalised stack reads out each segment's value as written and its share, and announces both", async () => {
  const t = await openCharts([["normalize-survey"]]);
  try {
    await t.host().focus();
    await t.page.keyboard.press("ArrowRight");
    const [shown] = await t.readout();
    assert.deepEqual(shown, ["Banking", "■ Raise a lot: 98 (31.4%)", "■ Raise a little: 112 (35.9%)", "■ Keep flat: 71 (22.8%)", "■ Cut: 18 (5.8%)", "■ Not decided: 13 (4.2%)"]);
    const said = await t.host().evaluate((h) => h.shadowRoot.querySelector('[role="status"]').textContent);
    assert.equal(said, "Banking. Raise a lot: 98 (31.4%). Raise a little: 112 (35.9%). Keep flat: 71 (22.8%). Cut: 18 (5.8%). Not decided: 13 (4.2%)");
    // The brush on a horizontal normalised stack reports shares, on the 0–100 x domain.
    assert.equal(await t.host().locator(":scope > svg").evaluate((s) => s.dataset.merlionXDomain), "0 100");
  } finally { await t.page.close(); }
});

// A histogram's mark group carries `merlion-chart-bar`, so each bin is an entry keyed by its
// range and read out by its count, empty bins included; its ranges read as no number, so it
// neither leads nor follows a linked crosshair.
// Dots on a linear `x` axis whose keys lie inside the latency histogram's domain.
const SIZES = JSON.stringify({
  chart: 1,
  title: "Larger responses take longer",
  x: { type: "linear", label: "Latency (ms)" },
  y: { type: "linear", label: "Response (kB)" },
  data: [{ ms: 48, kb: 2 }, { ms: 120, kb: 8 }, { ms: 303, kb: 20 }],
  marks: [{ type: "dot", x: "ms", y: "kb" }],
});

test("histogram-latency: each bin reads out its range and count, and linked hover passes it by", async () => {
  const t = await openCharts([["histogram-latency", { link: "h" }], [SIZES, { link: "h" }]]);
  try {
    const svg = t.host().locator(":scope > svg");
    const [initial] = await t.page.evaluate(() => window.html());
    const bins = await svg.evaluate((s) => [...s.querySelectorAll(".merlion-chart-histogram>.merlion-chart-item")].map((el) => [el.dataset.merlionX, el.dataset.merlionY]));
    assert.ok(bins.length >= 20);
    assert.ok(bins.some(([, n]) => n === "0"), "an empty bin");
    assert.equal(bins.at(-1)[0].at(-1), "]", "the last bin is closed");
    await t.host().focus();
    const said = () => t.host().evaluate((h) => h.shadowRoot.querySelector('[role="status"]').textContent);
    for (const [range, count] of bins) {
      await t.page.keyboard.press("ArrowRight");
      const [shown, follower] = await t.readout();
      assert.deepEqual(shown, [range, `■ ${count}`], range);
      assert.equal(await said(), `${range}. ${count}`);
      assert.equal(follower, null, `${range}: the linked chart does not move`);
      assert.equal(await svg.evaluate((s) => s.querySelectorAll(".merlion-lit").length), 1, range);
    }
    await t.page.keyboard.press("Escape");
    assert.equal(await t.guide(), null);
    assert.equal((await t.page.evaluate(() => window.html()))[0], initial);
    // A dot's key reads as a number inside the histogram's domain, which finds no bin.
    const [px, py, pw, ph] = await t.plot(1);
    await t.move(1, px + pw / 2, py + ph / 2);
    assert.ok(await t.guide(1), "the dots show their crosshair");
    assert.equal((await t.readout())[1][0], "120");
    assert.equal(await t.guide(0), null, "the histogram does not follow");
  } finally { await t.page.close(); }
});

test("a bubble reads out its size as written after its y value, and announces it", async () => {
  const t = await openCharts([["bubble-software"]]);
  try {
    await t.host().focus();
    await t.page.keyboard.press("ArrowRight");
    const [shown] = await t.readout();
    assert.deepEqual(shown, ["3.6", "■ Infrastructure: 22.9, size 31.9"]);
    const said = await t.host().evaluate((h) => h.shadowRoot.querySelector('[role="status"]').textContent);
    assert.equal(said, "3.6. Infrastructure: 22.9, size 31.9");
    // The size legend is not an entry, and its circles never light.
    await t.page.keyboard.press("ArrowRight");
    const svg = t.host().locator(":scope > svg");
    assert.equal(await svg.evaluate((s) => s.querySelectorAll(".merlion-chart-sizes .merlion-lit").length), 0);
  } finally { await t.page.close(); }
});

test("arrow keys walk the keys and announce each readout; Esc hides it, and a second Esc closes fullscreen", async () => {
  const t = await openCharts([["area-range"]]);
  try {
    await t.host().focus();
    await t.page.keyboard.press("ArrowRight");
    const [first] = await t.readout();
    const said = () => t.host().evaluate((h) => h.shadowRoot.querySelector('[role="status"]').textContent);
    assert.equal(await said(), [first[0], ...first.slice(1).map((r) => r.slice(2))].join(". "));
    await t.page.keyboard.press("ArrowRight");
    const [second] = await t.readout();
    assert.notEqual(second[0], first[0]);
    await t.page.keyboard.press("ArrowLeft");
    assert.equal((await t.readout())[0][0], first[0]);
    await t.page.keyboard.press("ArrowLeft");
    const last = (await t.readout())[0][0];
    assert.notEqual(last, first[0], "wraps to the last key");
    const before = await t.host().locator(":scope > svg").evaluate((s) => s.style.transform);
    assert.equal(before, "", "plain arrows never pan");
    await t.page.keyboard.press("Escape");
    assert.equal(await t.guide(), null);
    await t.page.getByRole("button", { name: "Fullscreen", exact: true }).click();
    await t.page.keyboard.press("ArrowDown");
    assert.ok(await t.page.locator("dialog svg .merlion-chart-guide").count());
    await t.page.keyboard.press("Escape");
    assert.equal(await t.page.locator("dialog").evaluate((d) => d.open), true);
    assert.equal(await t.page.locator("dialog svg .merlion-chart-guide").count(), 0);
    await t.page.keyboard.press("Escape");
    assert.equal(await t.page.locator("dialog").evaluate((d) => d.open), false);
  } finally { await t.page.close(); }
});

test("the legend hides exactly one series' elements, and Show all restores the markup byte for byte", async () => {
  const t = await openCharts([["grouped-bars"]]);
  try {
    const svg = t.host().locator(":scope > svg");
    const [initial] = await t.page.evaluate(() => window.html());
    const series = await svg.evaluate((s) => [...s.querySelectorAll(".merlion-chart-key")].map((k) => k.dataset.merlionSeries));
    assert.ok(series.length >= 2);
    await svg.locator(".merlion-chart-key").first().click();
    const state = await svg.evaluate((s, name) => ({
      hidden: [...s.querySelectorAll(".merlion-hidden")].map((el) => el.dataset.merlionSeries),
      expected: s.querySelectorAll(`.merlion-chart-mark [data-merlion-series="${name}"],.merlion-chart-labels [data-merlion-series="${name}"]`).length,
      labels: s.querySelectorAll(`.merlion-chart-labels [data-merlion-series="${name}"]`).length,
      off: [...s.querySelectorAll(".merlion-chart-off")].map((k) => k.dataset.merlionSeries),
    }), series[0]);
    assert.ok(state.hidden.length > 0 && state.labels > 0);
    assert.equal(state.hidden.length, state.expected);
    assert.ok(state.hidden.every((s) => s === series[0]));
    assert.deepEqual(state.off, [series[0]]);
    assert.equal(await t.host().evaluate((h) => h.hasAttribute("data-merlion-hidden")), true);
    // The hidden series leaves the readout.
    await t.host().focus();
    await t.page.keyboard.press("ArrowRight");
    const [shown] = await t.readout();
    assert.ok(shown.slice(1).every((r) => !r.startsWith(`■ ${series[0]}:`)), shown.join(" | "));
    await t.page.keyboard.press("Escape");
    // Digit 2 toggles the second series.
    await t.page.keyboard.press("2");
    assert.deepEqual(await svg.evaluate((s) => [...s.querySelectorAll(".merlion-chart-off")].map((k) => k.dataset.merlionSeries)), series.slice(0, 2));
    await t.page.getByRole("button", { name: "Show all" }).click();
    assert.equal((await t.page.evaluate(() => window.html()))[0], initial);
    // Hiding every series on the crosshair's key hides the crosshair with its readout.
    await t.host().focus();
    await t.page.keyboard.press("ArrowRight");
    for (const k of ["1", "2"]) await t.page.keyboard.press(k);
    assert.equal(await t.guide(), null);
    assert.deepEqual(await t.readout(), [null]);
    assert.equal(await svg.evaluate((s) => s.querySelectorAll(".merlion-lit").length), 0);
    await t.page.getByRole("button", { name: "Show all" }).click();
    await t.page.keyboard.press("Escape");
    assert.equal((await t.page.evaluate(() => window.html()))[0], initial);
    assert.equal(await t.host().evaluate((h) => h.hasAttribute("data-merlion-hidden")), false);
  } finally { await t.page.close(); }
});

test("a drag across a time axis reports its range once, and a tap clears it", async () => {
  const t = await openCharts([["area-range"]]);
  try {
    const [initial] = await t.page.evaluate(() => window.html());
    const [px, py, pw, ph] = await t.plot();
    const domain = await t.host().locator(":scope > svg").evaluate((s) => s.dataset.merlionXDomain.split(" ").map(Date.parse));
    const drag = async (a, b) => {
      await t.move(0, a, py + ph / 2);
      await t.page.mouse.down();
      await t.move(0, (a + b) / 2, py + ph / 2);
      await t.move(0, b, py + ph / 2);
      await t.page.mouse.up();
    };
    const [a, b] = [px + pw * 0.25, px + pw * 0.6];
    await drag(a, b);
    const brushes = await t.page.evaluate(() => window.brushes);
    assert.equal(brushes.length, 1);
    const value = (p) => domain[0] + ((p - px) / pw) * (domain[1] - domain[0]);
    // The pointer lands on whole CSS px, so the range matches the dragged positions to a pixel's width.
    const slack = ((domain[1] - domain[0]) / pw) * 1.5;
    assert.ok(Math.abs(Date.parse(brushes[0].detail.from) - value(a)) <= slack, JSON.stringify(brushes[0]));
    assert.ok(Math.abs(Date.parse(brushes[0].detail.to) - value(b)) <= slack, JSON.stringify(brushes[0]));
    assert.match(brushes[0].detail.from, /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$/);
    const rect = await t.host().locator(":scope > svg .merlion-chart-brush").evaluate((r) => [+r.getAttribute("y"), +r.getAttribute("height")]);
    assert.deepEqual(rect, [py, ph]);
    assert.equal(await t.page.evaluate(() => getSelection().toString()), "", "the drag selects no text");
    // A tap inside the plot clears the brush.
    const [cx, cy] = await t.page.evaluate(([x, y]) => window.at(0, x, y), [px + pw * 0.8, py + ph / 2]);
    await t.page.mouse.click(cx, cy);
    assert.deepEqual((await t.page.evaluate(() => window.brushes)).at(-1), { i: 0, detail: null });
    assert.equal(await t.host().locator(":scope > svg .merlion-chart-brush").count(), 0);
    await t.page.keyboard.press("Escape");
    await t.move(0, px - 20, py - 20);
    assert.equal((await t.page.evaluate(() => window.html()))[0], initial);
  } finally { await t.page.close(); }
});

test("a drag across a log axis reports its range through log10 of the domain", async () => {
  const t = await openCharts([["log-scatter"]]);
  try {
    const [px, py, pw, ph] = await t.plot();
    const svg = t.host().locator(":scope > svg");
    assert.equal(await svg.evaluate((s) => s.dataset.merlionAxes), "log log");
    const [lo, hi] = (await svg.evaluate((s) => s.dataset.merlionXDomain.split(" ").map(Number))).map(Math.log10);
    const [a, b] = [px + pw * 0.25, px + pw * 0.6];
    await t.move(0, a, py + ph / 2);
    await t.page.mouse.down();
    await t.move(0, (a + b) / 2, py + ph / 2);
    await t.move(0, b, py + ph / 2);
    await t.page.mouse.up();
    const brushes = await t.page.evaluate(() => window.brushes);
    assert.equal(brushes.length, 1);
    const { from, to } = brushes[0].detail;
    assert.ok(typeof from === "number" && typeof to === "number" && 0 < from && from < to, JSON.stringify(brushes[0]));
    // Whole CSS px and the rounding to the digits one viewBox unit resolves keep each end within
    // two viewBox units, in decades, of the dragged position.
    const at = (p) => lo + ((p - px) / pw) * (hi - lo);
    const slack = ((hi - lo) / pw) * 2;
    assert.ok(Math.abs(Math.log10(from) - at(a)) <= slack, `${from} vs 10^${at(a)}`);
    assert.ok(Math.abs(Math.log10(to) - at(b)) <= slack, `${to} vs 10^${at(b)}`);
    const rect = await svg.locator(".merlion-chart-brush").evaluate((r) => [+r.getAttribute("x"), +r.getAttribute("width")]);
    assert.ok(Math.abs(rect[0] - a) < 2 && Math.abs(rect[0] + rect[1] - b) < 2, JSON.stringify(rect));
  } finally { await t.page.close(); }
});

test("zoomed in, a plot drag pans and reports nothing", async () => {
  const t = await openCharts([["area-range"]], { pan: true });
  try {
    await t.host().focus();
    for (let i = 0; i < 4; i++) await t.page.keyboard.press("+");
    await t.page.waitForFunction(() => document.querySelector("merlion-view").hasAttribute("pannable"));
    const before = await t.host().locator(":scope > svg").evaluate((s) => s.style.transform);
    const box = await t.host().boundingBox();
    await t.page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await t.page.mouse.down();
    await t.page.mouse.move(box.x + box.width / 2 - 60, box.y + box.height / 2, { steps: 4 });
    await t.page.mouse.up();
    assert.notEqual(await t.host().locator(":scope > svg").evaluate((s) => s.style.transform), before);
    assert.deepEqual(await t.page.evaluate(() => window.brushes), []);
  } finally { await t.page.close(); }
});

test("charts sharing a link attribute mirror the crosshair; another link value does not move", async () => {
  const t = await openCharts([["area-range", { link: "a" }], ["area-range", { link: "a" }], ["area-range", { link: "b" }], ["grouped-bars", { link: "a" }]]);
  try {
    const [px, py, pw, ph] = await t.plot(0);
    await t.move(0, px + pw / 2, py + ph / 2);
    const [mine, linked, other, bars] = await t.readout();
    assert.ok(mine);
    assert.deepEqual(linked, mine);
    assert.equal(other, null);
    assert.equal(bars, null, "a band chart has no key with a date's text");
    assert.deepEqual(await t.guide(1), await t.guide(0));
    assert.equal(await t.guide(2), null);
    // The follower announces nothing.
    assert.equal(await t.host(1).evaluate((h) => h.shadowRoot.querySelector('[role="status"]').textContent), "");
    await t.move(0, px - 20, py - 20);
    assert.equal(await t.guide(1), null);
  } finally { await t.page.close(); }
});

test("a linked chart that is not rendered builds nothing, and mirrors the crosshair once shown", async () => {
  const t = await openCharts([["area-range", { link: "a" }], ["area-range", { link: "a" }]]);
  try {
    // A closed tab: the panel is `display: none`, so every bounding box inside it is empty.
    await t.page.evaluate(() => {
      const tab = Object.assign(document.createElement("div"), { hidden: true, id: "tab" });
      document.body.append(tab);
      tab.append(document.querySelectorAll("merlion-view")[1]);
    });
    await t.page.waitForFunction(() => document.querySelectorAll("merlion-view")[1].hasAttribute("data-merlion-interactive"));
    const [px, py, pw, ph] = await t.plot(0);
    await t.move(0, px + pw * 0.6, py + ph / 2);
    assert.ok(await t.guide(0));
    assert.equal(await t.guide(1), null, "a chart in a closed tab shows no crosshair");
    await t.page.evaluate(() => (document.getElementById("tab").hidden = false));
    await t.move(0, px + pw * 0.3, py + ph / 2);
    assert.deepEqual(await t.guide(1), await t.guide(0), "once shown, the follower sits on the same key");
  } finally { await t.page.close(); }
});

test("a legend toggle on a chart without a crosshair leaves the linked charts alone", async () => {
  const t = await openCharts([["stacked-area", { link: "g" }], ["grouped-bars", { link: "g" }]]);
  try {
    await t.host(1).focus();
    await t.page.keyboard.press("ArrowRight");
    assert.ok(await t.guide(1));
    assert.equal(await t.guide(0), null, "a time chart has no key named like a quarter");
    await t.host(0).locator(":scope > svg .merlion-chart-key").first().click();
    assert.ok(await t.guide(1), "the keyboard's crosshair on the bars stays");
  } finally { await t.page.close(); }
});

test("a late extension registration keeps a chart's hidden series and brush", async () => {
  const t = await openCharts([["stacked-area"]]);
  try {
    const svg = t.host().locator(":scope > svg");
    await svg.locator(".merlion-chart-key").first().click();
    const [px, py, pw, ph] = await t.plot();
    await t.move(0, px + pw * 0.2, py + ph / 2);
    await t.page.mouse.down();
    await t.move(0, px + pw * 0.5, py + ph / 2);
    await t.page.mouse.up();
    const before = await svg.evaluate((s) => [s.querySelectorAll(".merlion-hidden").length, !!s.querySelector(".merlion-chart-brush")]);
    assert.ok(before[0] > 0 && before[1]);
    await t.page.evaluate(() => import("/merlion-view.js").then((m) => m.MerlionView.extend(() => undefined)));
    assert.deepEqual(await svg.evaluate((s) => [s.querySelectorAll(".merlion-hidden").length, !!s.querySelector(".merlion-chart-brush")]), before);
    assert.equal((await t.page.evaluate(() => window.brushes)).length, 1, "no event: the brush is unchanged");
  } finally { await t.page.close(); }
});

// Arcs (specs/chart-interaction.md#arcs): each slice is an entry of its own.
/** A client point well inside the slice of `series` on host `i`: every point 4 px around it hits the same path. */
const inSlice = (t, series, i = 0) => t.host(i).locator(":scope > svg").evaluate((svg, series) => {
  const item = [...svg.querySelectorAll(".merlion-chart-arc>.merlion-chart-item")].find((el) => el.dataset.merlionSeries === series);
  const path = item.querySelector("path");
  const r = path.getBoundingClientRect();
  const hits = (x, y) => document.elementFromPoint(x, y) === path;
  for (let y = r.top + 2; y < r.bottom; y += 2)
    for (let x = r.left + 2; x < r.right; x += 2)
      if ([[0, 0], [4, 0], [-4, 0], [0, 4], [0, -4]].every(([dx, dy]) => hits(x + dx, y + dy))) return [x, y];
  return null;
}, series);
const sliceOf = (svg) => svg.evaluate((s) => [...s.querySelectorAll(".merlion-chart-arc>.merlion-chart-item")].map((el) => ({
  series: el.dataset.merlionSeries,
  row: `■ ${el.dataset.merlionTheta} (${el.dataset.merlionShare})`,
})));

test("a donut loads the arc module, and the slice, label or legend key under the pointer reads that slice out", async () => {
  const t = await openCharts([["arc-ownership"]]);
  try {
    assert.ok(t.fetched.includes("/interact-arc.js"));
    const svg = t.host().locator(":scope > svg");
    const slices = await sliceOf(svg);
    assert.equal(slices.length, 4);
    const lit = () => svg.evaluate((s) => [...s.querySelectorAll(".merlion-lit")].map((el) => el.dataset.merlionSeries));
    const [x, y] = await inSlice(t, slices[1].series);
    await t.page.mouse.move(x, y);
    assert.deepEqual(await t.readout(), [[slices[1].series, slices[1].row]]);
    assert.deepEqual(await lit(), [slices[1].series]);
    // The other slices dim while one is lit.
    const opacity = await svg.evaluate((s) => [...s.querySelectorAll(".merlion-chart-arc>.merlion-chart-item")].map((el) => getComputedStyle(el).opacity));
    assert.deepEqual(opacity, ["0.35", "1", "0.35", "0.35"]);
    // A legend key lights its slice; so does a label outside the ring.
    await svg.locator(".merlion-chart-key").nth(2).hover();
    assert.deepEqual(await t.readout(), [[slices[2].series, slices[2].row]]);
    await svg.locator(`.merlion-chart-label[data-merlion-series="${slices[3].series}"]`).hover();
    assert.deepEqual(await lit(), [slices[3].series]);
    // Leaving the host hides what the pointer placed.
    await t.page.mouse.move(1050, 1300);
    assert.deepEqual(await t.readout(), [null]);
    assert.deepEqual(await lit(), []);
    assert.equal(await t.host().evaluate((h) => h.hasAttribute("data-merlion-state")), false);
    // A tap keeps the slice lit after the pointer leaves; a tap off every slice clears it.
    await t.page.mouse.click(x, y);
    await t.page.mouse.move(1050, 1300);
    assert.deepEqual(await lit(), [slices[1].series]);
    const centre = await svg.evaluate((s) => {
      const r = s.querySelector(".merlion-chart-arc").getBoundingClientRect();
      return [r.left + r.width / 2, r.top + r.height / 2];
    });
    await t.page.mouse.click(...centre);
    assert.deepEqual(await lit(), []);
    assert.deepEqual(await t.readout(), [null]);
  } finally { await t.page.close(); }
});

test("the arrow keys walk a donut's slices clockwise and announce each, and Esc clears", async () => {
  const t = await openCharts([["arc-ownership"]]);
  try {
    const svg = t.host().locator(":scope > svg");
    const [initial] = await t.page.evaluate(() => window.html());
    const slices = await sliceOf(svg);
    const said = () => t.host().evaluate((h) => h.shadowRoot.querySelector('[role="status"]').textContent);
    await t.host().focus();
    await t.page.keyboard.press("ArrowRight");
    assert.deepEqual(await t.readout(), [[slices[0].series, slices[0].row]]);
    assert.equal(await said(), `${slices[0].series}. ${slices[0].row.slice(2)}`);
    await t.page.keyboard.press("ArrowRight");
    assert.deepEqual((await t.readout())[0][0], slices[1].series);
    await t.page.keyboard.press("ArrowLeft");
    await t.page.keyboard.press("ArrowLeft");
    assert.deepEqual((await t.readout())[0][0], slices[3].series, "wraps from the first to the last");
    // The keyboard's slice stays when the pointer leaves the host.
    await t.page.mouse.move(1050, 1300);
    assert.deepEqual((await t.readout())[0][0], slices[3].series);
    const view = await svg.evaluate((s) => s.style.transform);
    await t.page.keyboard.press("Escape");
    assert.deepEqual(await t.readout(), [null]);
    assert.equal(await svg.evaluate((s) => s.style.transform), view, "consumed keys never pan");
    assert.equal((await t.page.evaluate(() => window.html()))[0], initial);
  } finally { await t.page.close(); }
});

test("a legend key hides exactly its slice, label and leader, and Show all restores the markup byte for byte", async () => {
  const t = await openCharts([["arc-budget"]]);
  try {
    const svg = t.host().locator(":scope > svg");
    const [initial] = await t.page.evaluate(() => window.html());
    const slices = await sliceOf(svg);
    await t.host().focus();
    await t.page.keyboard.press("ArrowRight");
    assert.deepEqual((await t.readout())[0][0], slices[0].series);
    await svg.locator(".merlion-chart-key").first().click();
    const state = await svg.evaluate((s, name) => ({
      hidden: [...s.querySelectorAll(".merlion-hidden")].map((el) => el.dataset.merlionSeries),
      expected: [...s.querySelectorAll(".merlion-chart-mark [data-merlion-series],.merlion-chart-labels [data-merlion-series]")].filter((el) => el.dataset.merlionSeries === name).length,
      off: [...s.querySelectorAll(".merlion-chart-off")].map((k) => k.dataset.merlionSeries),
    }), slices[0].series);
    assert.ok(state.expected >= 2, "the slice and its label");
    assert.equal(state.hidden.length, state.expected);
    assert.ok(state.hidden.every((s) => s === slices[0].series));
    assert.deepEqual(state.off, [slices[0].series]);
    assert.deepEqual(await t.readout(), [null], "hiding the lit slice clears the readout");
    assert.equal(await t.host().evaluate((h) => h.hasAttribute("data-merlion-hidden")), true);
    // The walk skips the hidden slice.
    await t.host().focus();
    await t.page.keyboard.press("ArrowRight");
    assert.deepEqual((await t.readout())[0][0], slices[1].series);
    await t.page.keyboard.press("Escape");
    // Digit 2 toggles the second key.
    await t.page.keyboard.press("2");
    assert.deepEqual(await svg.evaluate((s) => [...s.querySelectorAll(".merlion-chart-off")].map((k) => k.dataset.merlionSeries)), [slices[0].series, slices[1].series]);
    await t.page.getByRole("button", { name: "Show all" }).click();
    assert.equal((await t.page.evaluate(() => window.html()))[0], initial);
  } finally { await t.page.close(); }
});

// Heatmaps (specs/chart-interaction.md#heatmaps): each cell is an entry of its own.
const cellsOf = (svg) => svg.evaluate((s) => [...s.querySelectorAll(".merlion-chart-cell>.merlion-chart-item")].map((el) => ({
  x: el.dataset.merlionX,
  y: el.dataset.merlionY,
  value: el.dataset.merlionFill,
})));
/** The client centre of cell `i` on host 0, and its tile's bounding box. */
const cellAt = (t, i) => t.host().locator(":scope > svg").evaluate((s, i) => {
  const r = s.querySelectorAll(".merlion-chart-cell>.merlion-chart-item>rect")[i].getBoundingClientRect();
  return [r.left + r.width / 4, r.top + r.height / 4];
}, i);

test("a heatmap loads the cell module, and the cell under the pointer reads out and marks the scale", async () => {
  const t = await openCharts([["cell-returns"]]);
  try {
    assert.ok(t.fetched.includes("/interact-cell.js"));
    assert.ok(!t.fetched.includes("/interact-arc.js"));
    const svg = t.host().locator(":scope > svg");
    const [initial] = await t.page.evaluate(() => window.html());
    const cells = await cellsOf(svg);
    assert.equal(cells.length, 95);
    const lit = () => svg.evaluate((s) => [...s.querySelectorAll(".merlion-lit")].map((el) => `${el.dataset.merlionY} ${el.dataset.merlionX}`));
    // Mar 2020, the deepest month: row 2020 is the second, March its third column.
    const at = cells.findIndex((c) => c.y === "2020" && c.x === "Mar");
    await t.page.mouse.move(...(await cellAt(t, at)));
    assert.deepEqual(await t.readout(), [["2020 · Mar", "-12.4"]]);
    assert.deepEqual(await lit(), ["2020 Mar"]);
    // The lit cell is outlined; the others keep their shade and draw no outline.
    const strokes = await svg.evaluate((s) => [...s.querySelectorAll(".merlion-chart-cell>.merlion-chart-item>rect")].map((r) => getComputedStyle(r).strokeWidth));
    assert.equal(strokes[at], "2px");
    assert.ok(strokes.every((w, i) => i === at || w !== "2px"));
    // The scale's strip marks the value where the strip shades it: -12.4 of -12.8 to 12.8.
    const mark = await svg.evaluate((s) => {
      const strip = s.querySelector(".merlion-chart-strip");
      const g = s.querySelector(".merlion-chart-scale>.merlion-chart-guide");
      return g && { x: +g.getAttribute("x1"), want: +strip.getAttribute("x") + +strip.getAttribute("width") * (0.4 / 25.6) };
    });
    assert.ok(mark && Math.abs(mark.x - mark.want) < 1e-6, JSON.stringify(mark));
    // Its label reads the same cell out.
    const label = await svg.evaluate((s, i) => {
      const r = s.querySelectorAll(".merlion-chart-cell>.merlion-chart-item")[i].querySelector("text").getBoundingClientRect();
      return [r.left + r.width / 2, r.top + r.height / 2];
    }, at + 1);
    await t.page.mouse.move(...label);
    assert.deepEqual((await t.readout())[0][0], `${cells[at + 1].y} · ${cells[at + 1].x}`);
    // Leaving the host clears what the pointer placed, and the markup is back as it was.
    await t.page.mouse.move(1050, 1300);
    assert.deepEqual(await t.readout(), [null]);
    assert.deepEqual(await lit(), []);
    assert.equal(await t.host().evaluate((h) => h.hasAttribute("data-merlion-state")), false);
    assert.equal((await t.page.evaluate(() => window.html()))[0], initial);
    // A tap keeps the cell lit after the pointer leaves; a tap off every cell clears it.
    await t.page.mouse.click(...(await cellAt(t, 0)));
    await t.page.mouse.move(1050, 1300);
    assert.deepEqual(await lit(), [`${cells[0].y} ${cells[0].x}`]);
    const [px, py] = await t.plot();
    await t.move(0, px - 20, py + 4);
    await t.page.mouse.down();
    await t.page.mouse.up();
    assert.deepEqual(await lit(), []);
    assert.equal((await t.page.evaluate(() => window.html()))[0], initial);
  } finally { await t.page.close(); }
});

test("the arrow keys walk a heatmap's row and column with wrapping and announce each cell, and Esc clears", async () => {
  const t = await openCharts([["cell-retention"]]);
  try {
    const svg = t.host().locator(":scope > svg");
    const [initial] = await t.page.evaluate(() => window.html());
    const cells = await cellsOf(svg);
    const said = () => t.host().evaluate((h) => h.shadowRoot.querySelector('[role="status"]').textContent);
    const head = () => t.readout().then((r) => r[0]?.[0]);
    await t.host().focus();
    await t.page.keyboard.press("ArrowRight");
    assert.deepEqual(await t.readout(), [[`${cells[0].y} · ${cells[0].x}`, cells[0].value]]);
    assert.equal(await said(), `${cells[0].y} · ${cells[0].x}: ${cells[0].value}`);
    // Along the first cohort's row, then back past its start to its last month.
    await t.page.keyboard.press("ArrowRight");
    assert.equal(await head(), "Mar 2026 · Month 2");
    await t.page.keyboard.press("ArrowLeft");
    await t.page.keyboard.press("ArrowLeft");
    assert.equal(await head(), "Mar 2026 · Month 8", "wraps within the row");
    // Down a column: Month 8 holds one cohort only, so the walk stays on it and announces it again.
    await t.host().evaluate((h) => { h.shadowRoot.querySelector('[role="status"]').textContent = ""; });
    await t.page.keyboard.press("ArrowDown");
    assert.equal(await head(), "Mar 2026 · Month 8");
    assert.equal(await said(), `Mar 2026 · Month 8: ${cells.find((c) => c.x === "Month 8").value}`);
    await t.page.keyboard.press("ArrowRight");
    await t.page.keyboard.press("ArrowDown");
    assert.equal(await head(), "Apr 2026 · Month 1");
    await t.page.keyboard.press("ArrowUp");
    await t.page.keyboard.press("ArrowUp");
    assert.equal(await head(), "Oct 2026 · Month 1", "wraps within the column");
    // The keyboard's cell stays when the pointer leaves the host.
    await t.page.mouse.move(1050, 1300);
    assert.equal(await head(), "Oct 2026 · Month 1");
    const view = await svg.evaluate((s) => s.style.transform);
    await t.page.keyboard.press("Escape");
    assert.deepEqual(await t.readout(), [null]);
    assert.equal(await svg.evaluate((s) => s.style.transform), view, "consumed keys never pan");
    assert.equal((await t.page.evaluate(() => window.html()))[0], initial);
  } finally { await t.page.close(); }
});

test("a heatmap whose values are all equal marks the centre of its flat strip", async () => {
  // Every cell at the diverging midpoint: the domain's ends are equal, and the strip is one shade.
  const rows = ["Q1", "Q2", "Q3"].map((x) => `{"x": "${x}", "y": "EMEA", "v": "0.0"}`);
  const spec = `{"chart": 1, "title": "No region moved", "x": {"type": "band"}, "y": {"type": "band"}, "fill": {"type": "diverging"}, "data": [${rows}], "marks": [{"type": "cell", "x": "x", "y": "y", "fill": "v"}]}`;
  const t = await openCharts([[spec]]);
  try {
    const svg = t.host().locator(":scope > svg");
    assert.equal(await svg.getAttribute("data-merlion-fill-domain"), "0.0 0.0");
    await t.page.mouse.move(...(await cellAt(t, 1)));
    assert.deepEqual(await t.readout(), [["EMEA · Q2", "0.0"]]);
    const mark = await svg.evaluate((s) => {
      const strip = s.querySelector(".merlion-chart-strip");
      const g = s.querySelector(".merlion-chart-scale>.merlion-chart-guide");
      return g && { x: +g.getAttribute("x1"), want: +strip.getAttribute("x") + +strip.getAttribute("width") / 2 };
    });
    assert.ok(mark && Math.abs(mark.x - mark.want) < 1e-6, JSON.stringify(mark));
  } finally { await t.page.close(); }
});

// Small multiples (specs/chart-interaction.md#facets): each panel group is a plot of its own.
/** Each panel's value, plot box and keys along the index axis with their middles, from its geometry. */
const panelsOf = (svg, onY = false) => svg.evaluate((s, onY) => [...s.querySelectorAll(".merlion-chart-panel")].map((g) => {
  const m = new Map();
  for (const el of g.querySelectorAll(".merlion-chart-bar>.merlion-chart-item,.merlion-chart-dot>.merlion-chart-item,.merlion-chart-point")) {
    const k = onY ? el.dataset.merlionY : el.dataset.merlionX;
    const b = el.getBBox();
    const [lo, hi] = onY ? [b.y, b.y + b.height] : [b.x, b.x + b.width];
    const e = m.get(k) ?? [Infinity, -Infinity];
    m.set(k, [Math.min(e[0], lo), Math.max(e[1], hi)]);
  }
  return {
    name: g.dataset.merlionPanel,
    plot: g.dataset.merlionPlot.split(" ").map(Number),
    keys: [...m].map(([k, [lo, hi]]) => [k, (lo + hi) / 2]).sort((a, b) => a[1] - b[1]),
  };
}), onY);
/** The guides in host 0's SVG: the panel each sits in, and its ends. */
const guidesOf = (svg) => svg.evaluate((s) => [...s.querySelectorAll(".merlion-chart-guide")].map((g) => [g.parentElement.dataset.merlionPanel ?? null, ...["x1", "y1", "x2", "y2"].map((k) => +g.getAttribute(k))]));

test("small multiples load the facet module, and the crosshair snaps within the panel under the pointer", async () => {
  const t = await openCharts([["facet-revenue-regions"]]);
  try {
    assert.ok(t.fetched.includes("/interact-facet.js"));
    assert.ok(!t.fetched.includes("/interact-arc.js") && !t.fetched.includes("/interact-cell.js"));
    const svg = t.host().locator(":scope > svg");
    const [initial] = await t.page.evaluate(() => window.html());
    const panels = await panelsOf(svg);
    assert.equal(panels.length, 6);
    for (const p of [panels[0], panels[4], panels[5]]) {
      const [px, py, pw, ph] = p.plot;
      for (const [k, at] of [p.keys[0], p.keys.at(-1)]) {
        await t.move(0, at + (at < px + pw / 2 ? 1 : -1), py + ph / 2);
        // One guide, in this panel's group, across this panel's plot at the key.
        const guides = (await guidesOf(svg)).map(([name, ...v]) => [name, ...v.map((n) => +n.toFixed(2))]);
        assert.deepEqual(guides, [[p.name, ...[at, py, at, py + ph].map((n) => +n.toFixed(2))]], `${p.name} ${k}`);
        const value = await svg.evaluate((s, [name, k]) => [...s.querySelectorAll(".merlion-chart-panel")].find((g) => g.dataset.merlionPanel === name).querySelector(`.merlion-chart-item[data-merlion-x="${k}"]`).dataset.merlionY, [p.name, k]);
        assert.deepEqual(await t.readout(), [[`${p.name} · ${k}`, `■ ${value}`]]);
        assert.equal(await svg.evaluate((s) => s.querySelectorAll(".merlion-lit").length), 1);
      }
    }
    // Between panels and over a panel's title, no plot is under the pointer: the crosshair hides
    // and the markup is back as it was.
    const [ax, ay, aw] = panels[0].plot;
    await t.move(0, ax + aw + 6, ay + 10);
    assert.deepEqual(await guidesOf(svg), []);
    assert.deepEqual(await t.readout(), [null]);
    assert.equal(await t.host().evaluate((h) => h.hasAttribute("data-merlion-state")), false);
    assert.equal((await t.page.evaluate(() => window.html()))[0], initial);
    // A tap keeps the key lit after the pointer leaves; a tap off every plot clears it.
    const [k, at] = panels[1].keys[2];
    await t.page.mouse.click(...(await t.page.evaluate(([x, y]) => window.at(0, x, y), [at, panels[1].plot[1] + 20])));
    await t.page.mouse.move(1050, 1300);
    assert.deepEqual((await t.readout())[0][0], `${panels[1].name} · ${k}`);
    await t.page.mouse.click(...(await t.page.evaluate(([x, y]) => window.at(0, x, y), [ax + aw + 6, ay + 10])));
    assert.deepEqual(await t.readout(), [null]);
    assert.equal((await t.page.evaluate(() => window.html()))[0], initial);
  } finally { await t.page.close(); }
});

test("the arrow keys walk every panel's keys in order and announce the panel; the legend hides a series in every panel", async () => {
  const t = await openCharts([["facet-channel-years"]]);
  try {
    const svg = t.host().locator(":scope > svg");
    const [initial] = await t.page.evaluate(() => window.html());
    const panels = await panelsOf(svg, true);
    assert.deepEqual(panels.map((p) => p.name), ["2025", "2026"]);
    const said = () => t.host().evaluate((h) => h.shadowRoot.querySelector('[role="status"]').textContent);
    await t.host().focus();
    await t.page.keyboard.press("ArrowDown");
    assert.deepEqual(await t.readout(), [["2025 · Payments", "■ Direct: 48.2", "■ Partner: 31.5", "■ Online: 12.4"]]);
    assert.equal(await said(), "2025 · Payments. Direct: 48.2. Partner: 31.5. Online: 12.4");
    // Past the first panel's last key, the walk goes on in the next panel; it wraps at the end.
    for (let i = 0; i < 5; i++) await t.page.keyboard.press("ArrowDown");
    assert.deepEqual((await t.readout())[0][0], "2026 · Payments");
    assert.deepEqual((await guidesOf(svg)).map((g) => g[0]), ["2026"]);
    await t.page.keyboard.press("ArrowUp");
    assert.deepEqual((await t.readout())[0][0], "2025 · Insurance");
    for (let i = 0; i < 5; i++) await t.page.keyboard.press("ArrowUp");
    assert.deepEqual((await t.readout())[0][0], "2026 · Insurance", "wraps to the last key");
    // Digit 2 hides Partner in both panels; the readout keeps its key without it.
    await t.page.keyboard.press("2");
    assert.deepEqual(await t.readout(), [["2026 · Insurance", "■ Direct: 13.9", "■ Online: 11.5"]]);
    const hiddenIn = await svg.evaluate((s) => [...s.querySelectorAll(".merlion-hidden")].map((el) => [el.closest(".merlion-chart-panel")?.dataset.merlionPanel, el.dataset.merlionSeries]));
    assert.equal(hiddenIn.length, 10);
    assert.ok(hiddenIn.every(([, series]) => series === "Partner"));
    assert.deepEqual([...new Set(hiddenIn.map(([p]) => p))], ["2025", "2026"]);
    assert.equal(await t.host().evaluate((h) => h.hasAttribute("data-merlion-hidden")), true);
    const view = await svg.evaluate((s) => s.style.transform);
    await t.page.keyboard.press("Escape");
    assert.deepEqual(await t.readout(), [null]);
    assert.equal(await svg.evaluate((s) => s.style.transform), view, "consumed keys never pan");
    await t.page.getByRole("button", { name: "Show all" }).click();
    assert.equal((await t.page.evaluate(() => window.html()))[0], initial);
    // Fullscreen keeps the crosshair; zoom and pan move the drawing as on any chart.
    await t.page.getByRole("button", { name: "Fullscreen", exact: true }).click();
    await t.page.keyboard.press("ArrowRight");
    assert.equal(await t.page.locator("dialog svg .merlion-chart-panel > .merlion-chart-guide").count(), 1);
    await t.page.keyboard.press("Escape");
    await t.page.keyboard.press("Escape");
    assert.equal(await t.page.locator("dialog").evaluate((d) => d.open), false);
    for (let i = 0; i < 3; i++) await t.page.keyboard.press("+");
    await t.page.waitForFunction(() => document.querySelector("merlion-view").hasAttribute("pannable"));
    const zoomed = await svg.evaluate((s) => s.style.transform);
    assert.notEqual(zoomed, view);
    await t.page.keyboard.press("Shift+ArrowRight");
    assert.notEqual(await svg.evaluate((s) => s.style.transform), zoomed);
  } finally { await t.page.close(); }
});

test("after a legend toggle the keyboard walk follows each key's visible entries along the axis", async () => {
  // Two panels of dots: key 10 has an A dot at 10 and a B dot moved to 90, so it stands at 50
  // before 60 while both show, and at 90 after 60 once A hides.
  const data = ["North", "South"].flatMap((panel) => [["A", "10", "1"], ["B", "90", "2"], ["B", "60", "3"]].map(([series, x, y]) => ({ panel, series, x, y })));
  const spec = JSON.stringify({
    chart: 1,
    title: "t",
    x: { type: "linear", domain: [0, 100] },
    y: { type: "linear" },
    facet: { field: "panel" },
    data,
    marks: [{ type: "dot", x: "x", y: "y", series: "series" }],
  });
  const t = await openCharts([[spec]]);
  try {
    const svg = t.host().locator(":scope > svg");
    await svg.evaluate((s) => {
      for (const el of s.querySelectorAll('.merlion-chart-item[data-merlion-x="90"]')) el.dataset.merlionX = "10";
    });
    await t.host().focus();
    await t.page.keyboard.press("ArrowRight");
    assert.deepEqual((await t.readout())[0][0], "North · 10");
    await t.page.keyboard.press("Escape");
    await t.page.keyboard.press("1");
    const walked = [];
    for (let i = 0; i < 4; i++) {
      await t.page.keyboard.press("ArrowRight");
      walked.push((await t.readout())[0][0]);
    }
    assert.deepEqual(walked, ["North · 60", "North · 10", "South · 60", "South · 10"]);
    const at = (await guidesOf(svg))[0][1];
    await t.page.keyboard.press("ArrowLeft");
    assert.ok((await guidesOf(svg))[0][1] < at, "the walk moves back along the axis");
  } finally { await t.page.close(); }
});

// A layer map draws cards with no edges (specs/layer-map.md#viewer): the viewer pins a card, shows its
// detail and zone / row path in the popover, walks every card in authored order with announcements,
// and restores the markup exactly when it clears.
test("layer-map cards pin, show their detail, walk in authored order and clear", async () => {
  const spec = readFileSync(new URL("crates/merlion-render/tests/fixtures/layer-map/platform.json", repo), "utf8");
  const { svg, outline } = renderLayerMap(spec);
  const { page } = await open(svg, false, { width: 980, height: 600, draw: 900 });
  try {
    const host = page.locator("merlion-view");
    const drawing = page.locator("merlion-view > svg");
    const before = await drawing.evaluate((el) => el.outerHTML);
    assert.equal(await host.getAttribute("aria-label"), "How the product organisation is layered");
    const state = () => page.evaluate(() => {
      const host = document.querySelector("merlion-view");
      const pop = host.shadowRoot.querySelector('[part="tooltip"]');
      return {
        lit: [...host.querySelectorAll(".merlion-lit")].map((el) => el.dataset.merlionId),
        primary: [...host.querySelectorAll(".merlion-primary")].map((el) => el.dataset.merlionId),
        active: [...host.querySelectorAll(".merlion-active")].map((el) => el.dataset.merlionId),
        pinned: host.hasAttribute("data-merlion-state"),
        popover: pop?.isConnected ? [...pop.children].map((d) => d.textContent) : null,
        said: host.shadowRoot.querySelector('[role="status"]').textContent,
        dimmed: [...host.querySelectorAll(".merlion-node")].filter((g) => getComputedStyle(g).opacity === "0.2").length,
      };
    });
    const cards = await page.evaluate(() => [...document.querySelectorAll("merlion-view .merlion-node")].map((g) => g.dataset.merlionId));
    assert.equal(cards.length, 19);

    // A tap pins the card: it alone stays lit, and the popover holds its label, detail and path.
    await page.locator('[data-merlion-id="billing"]').click();
    let s = await state();
    assert.deepEqual(s.primary, ["billing"]);
    assert.deepEqual(s.lit, ["billing"]);
    assert.equal(s.pinned, true);
    assert.equal(s.dimmed, cards.length - 1);
    assert.deepEqual(s.popover, ["Billing", "Invoices and usage metering", "Delivery / Services"]);
    assert.equal(s.said, "Delivery / Services: Billing Invoices and usage metering");
    // A second tap clears it.
    await page.locator('[data-merlion-id="billing"]').click();
    s = await state();
    assert.deepEqual(s.primary, []);
    assert.equal(s.pinned, false);
    assert.equal(s.popover, null);
    assert.equal(await drawing.evaluate((el) => el.outerHTML), before);

    // The arrow keys walk every card in authored order and announce its outline line.
    // The outline's card lines follow its summary, description and adjacent-zone lines.
    const lines = outline.split("\n").slice(3);
    assert.equal(lines.length, cards.length);
    await host.focus();
    for (let i = 0; i < cards.length; i++) {
      await page.keyboard.press("ArrowDown");
      s = await state();
      assert.deepEqual(s.active, [cards[i]], `step ${i}`);
      assert.equal(s.said, lines[i], `step ${i}`);
    }
    await page.keyboard.press("ArrowDown");
    assert.deepEqual((await state()).active, [cards[0]], "the walk wraps around");
    await page.keyboard.press("ArrowUp");
    assert.deepEqual((await state()).active, [cards.at(-1)]);
    // The keyboard preview shows the same popover a tap does; Enter pins; Esc clears.
    await page.keyboard.press("ArrowUp");
    s = await state();
    assert.deepEqual(s.active, ["payments"]);
    assert.deepEqual(s.popover, ["Payment processor", "Cards and bank transfers", "External systems / Providers"]);
    await page.keyboard.press("Enter");
    assert.deepEqual((await state()).primary, ["payments"]);
    await page.keyboard.press("Escape");
    s = await state();
    assert.deepEqual([s.primary, s.active, s.pinned], [[], [], false]);
    assert.equal(await drawing.evaluate((el) => el.outerHTML), before);

    // A zone title collapses the zone under the cluster rules, and Show all restores the markup.
    await page.locator('[data-merlion-id="delivery"] > .merlion-cluster-title').click();
    const hidden = await page.evaluate(() => [...document.querySelectorAll("merlion-view .merlion-node.merlion-hidden")].map((g) => g.dataset.merlionId));
    assert.deepEqual(hidden, ["admin-console", "web-app", "cli", "billing", "workspaces", "public-api", "ledger", "event-log"]);
    assert.equal(await page.locator('[data-merlion-id="delivery"] .merlion-badge').textContent(), " +8");
    await page.getByRole("button", { name: "Show all" }).click();
    assert.equal(await drawing.evaluate((el) => el.outerHTML), before);
  } finally { await page.close(); }
});

// An architecture map's items are node groups, its titled zones cluster groups and its flows edge
// groups (specs/architecture-map.md#viewer): interact.js pins an item and lights its flows, Shift+tap
// lights the transitive path, the arrow keys walk the items in outline order, and clearing restores
// the markup exactly.
test("architecture-map items pin with their flows, light paths, walk and clear", async () => {
  const spec = readFileSync(new URL("crates/merlion-render/tests/fixtures/architecture/container.json", repo), "utf8");
  const { svg, outline } = renderArchitecture(spec);
  const { page } = await open(svg, false, { width: 980, height: 600, draw: 900 });
  try {
    const host = page.locator("merlion-view");
    const drawing = page.locator("merlion-view > svg");
    const before = await drawing.evaluate((el) => el.outerHTML);
    assert.equal(await host.getAttribute("aria-label"), "Online ordering system: containers");
    const state = () => page.evaluate(() => {
      const host = document.querySelector("merlion-view");
      const edges = [...host.querySelectorAll(".merlion-edge")];
      return {
        nodes: [...host.querySelectorAll(".merlion-node.merlion-lit")].map((el) => el.dataset.merlionId),
        flows: edges.filter((e) => e.classList.contains("merlion-lit")).map((e) => `${e.dataset.merlionFrom}>${e.dataset.merlionTo}`),
        primary: [...host.querySelectorAll(".merlion-primary")].map((el) => el.dataset.merlionId),
        active: [...host.querySelectorAll(".merlion-active")].map((el) => el.dataset.merlionId),
        said: host.shadowRoot.querySelector('[role="status"]').textContent,
      };
    });
    // A tap pins the item and lights its flows and their other ends.
    await page.locator('[data-merlion-id="web-shop"]').click();
    let s = await state();
    assert.deepEqual(s.primary, ["web-shop"]);
    assert.deepEqual(s.nodes.sort(), ["api", "customer", "web-shop"]);
    assert.deepEqual(s.flows.sort(), ["customer>web-shop", "web-shop>api"]);
    assert.equal(s.said, "Online ordering system: Web shop Single-page app");
    await page.locator('[data-merlion-id="web-shop"]').click();
    assert.equal(await drawing.evaluate((el) => el.outerHTML), before);
    // Shift+tap lights the transitive path: everything downstream of the customer.
    await page.locator('[data-merlion-id="customer"]').click({ modifiers: ["Shift"], position: { x: 3, y: 3 } });
    s = await state();
    assert.deepEqual(s.nodes.sort(), ["api", "customer", "email", "fulfilment", "mobile-app", "orders-db", "payments", "web-shop"]);
    assert.equal(s.flows.length, 8);
    await page.locator('[data-merlion-id="customer"]').click();
    assert.equal(await drawing.evaluate((el) => el.outerHTML), before);
    // The arrow keys walk every item in outline order and announce its outline line.
    const items = await page.evaluate(() => [...document.querySelectorAll("merlion-view .merlion-node")].map((g) => g.dataset.merlionId));
    const lines = outline.split("\n");
    const walk = ["web-shop", "mobile-app", "api", "orders-db", "fulfilment", "customer", "payments", "email"];
    assert.deepEqual([...items].sort(), [...walk].sort());
    await host.focus();
    for (const id of walk) {
      await page.keyboard.press("ArrowDown");
      s = await state();
      assert.deepEqual(s.active, [id]);
      assert.ok(lines.includes(s.said), `${id}: ${s.said}`);
    }
    await page.keyboard.press("Enter");
    assert.deepEqual((await state()).primary, ["email"]);
    await page.keyboard.press("Escape");
    s = await state();
    assert.deepEqual([s.primary, s.active], [[], []]);
    assert.equal(await drawing.evaluate((el) => el.outerHTML), before);
  } finally { await page.close(); }
});

// A view's dimmed elements stay interactive, and the viewer's own lit set still applies to them.
test("an architecture-map view keeps every item interactive", async () => {
  const spec = readFileSync(new URL("crates/merlion-render/tests/fixtures/architecture/unified.json", repo), "utf8");
  const { svg } = renderArchitecture(spec, "modern-bi");
  const { page } = await open(svg, false, { width: 980, height: 600, draw: 900 });
  try {
    const drawing = page.locator("merlion-view > svg");
    const before = await drawing.evaluate((el) => el.outerHTML);
    assert.ok(await page.locator('[data-merlion-id="spark"]').evaluate((g) => g.closest(".merlion-arch-dim") !== null));
    await page.locator('[data-merlion-id="warehouse"]').click();
    const lit = await page.evaluate(() => [...document.querySelectorAll("merlion-view .merlion-node.merlion-lit")].map((g) => g.dataset.merlionId).sort());
    assert.deepEqual(lit, ["metrics", "replication", "warehouse"]);
    await page.keyboard.press("Escape");
    assert.equal(await drawing.evaluate((el) => el.outerHTML), before);
  } finally { await page.close(); }
});

// At a narrow width a card can break a long word; its join mark keeps the name the viewer rebuilds equal
// to the outline line, so the walk still follows authored order and announces each line.
test("layer-map cards with broken words keep the authored walk", async () => {
  const card = (id, label, detail) => ({ id, label, ...(detail && { detail }) });
  const spec = JSON.stringify({
    layerMap: 1,
    title: "Narrow",
    zones: [{ id: "z", title: "Zone", rows: [{ id: "r", title: "Row", cards: [card("a", "Interoperability layer", "Bidirectionally synchronised"), card("b", "B"), card("c", "Characteristically"), card("d", "D")] }] }],
  });
  const { svg, outline } = renderLayerMap(spec, 240);
  assert.ok(svg.includes('data-merlion-join="true"'));
  const { page } = await open(svg);
  try {
    await page.locator("merlion-view").focus();
    const lines = outline.split("\n").slice(1);
    for (const [i, id] of ["a", "b", "c", "d"].entries()) {
      await page.keyboard.press("ArrowDown");
      const s = await page.evaluate(() => {
        const host = document.querySelector("merlion-view");
        return { active: host.querySelector(".merlion-active")?.dataset.merlionId, said: host.shadowRoot.querySelector('[role="status"]').textContent };
      });
      assert.deepEqual(s, { active: id, said: lines[i] });
    }
  } finally { await page.close(); }
});

test("Gantt task links take their labels as names and are reachable by keyboard", async () => {
  const source = readFileSync(new URL("crates/merlion-render/tests/fixtures/gantt/links.mmd", repo), "utf8");
  const { page } = await open(render(source), true);
  try {
    assert.equal(await page.getByRole("link", { name: /Auth v2/ }).getAttribute("href"), "https://example.com/demo/pull/42");
    for (const name of [/Rate limits/, /Launch/, /Code freeze/, /Release notes/]) {
      assert.equal(await page.getByRole("link", { name }).count(), 1, String(name));
    }
    // Each link holds the task's mark and its label.
    const parts = await page.locator("merlion-view svg a").evaluateAll((as) => as.map((a) => [!!a.querySelector(".merlion-shape"), !!a.querySelector(".merlion-gantt-task-text")]));
    assert.deepEqual(parts, Array(5).fill([true, true]));
    await page.locator("merlion-view").focus();
    await page.keyboard.press("Tab");
    assert.equal(await page.evaluate(() => document.activeElement?.closest("svg") && document.activeElement.localName), "a", "Tab from the host reaches the first task link");
  } finally { await page.close(); }
});

// Scroll steps use real viewport scrolling, with both diagrams fixed beside three sections.
const openSteps = async ({ late = false, motion = "reduce", width = 1100, invalid = false } = {}) => {
  const flow = render("flowchart LR\nA[A] --> B[B] --> E[E]\nA --> C[C] --> E", "step-flow");
  const seq = render("sequenceDiagram\nparticipant A\nparticipant B\nA->>B: First\nactivate B\nB-->>A: Second\nA->>B: Third\ndeactivate B", "step-seq");
  const page = await browser.newPage({ viewport: { width, height: 800 }, reducedMotion: motion });
  const warnings = [], errors = [], fetched = [];
  page.on("console", (m) => { if (m.type() === "warning") warnings.push(m.text()); });
  page.on("pageerror", (e) => errors.push(e.message));
  await page.route("**/*", (route) => {
    const path = new URL(route.request().url()).pathname;
    fetched.push(path);
    if (modules.has(path)) return route.fulfill({ contentType: "application/javascript", body: modules.get(path) });
    if (path !== "/") return route.abort();
    return route.fulfill({ contentType: "text/html", body: `<!doctype html>
      <style>body{margin:0}.drawing{position:fixed;top:0;left:0;display:flex;width:100%;background:white}
      merlion-view{width:45%;height:300px}.spacer{height:1100px}.pair{height:900px;position:relative}
      .pair section{position:absolute;top:0;left:0}.pair section+section{left:50%}</style>
      <div class="drawing"><merlion-view id="flow">${flow}</merlion-view><merlion-view id="seq">${seq}</merlion-view></div>
      <div class="spacer"></div>
      ${["A B E", "A C E", "all"].map((s, i) => `<div class="pair" id="section-${i}">
        <section data-merlion-step="flow: ${s}${invalid && !i ? " missing e999" : ""}">Route ${i}</section>
        <section data-merlion-step="seq: reveal ${i}">Message ${i}</section></div>`).join("")}
      ${invalid ? '<section data-merlion-step="missing: A"></section><section data-merlion-step="flow:"></section>' : ""}
      <div class="spacer"></div><script type="module">import "/${late ? "merlion-view" : "steps"}.js";window.ready=true;</script>` });
  });
  await page.goto("http://merlion.test/");
  await page.waitForFunction(() => window.ready && [...document.querySelectorAll("merlion-view")].every((h) => h.hasAttribute("data-merlion-interactive")));
  const original = await page.locator("merlion-view > svg").evaluateAll((svgs) => svgs.map((s) => s.outerHTML));
  const read = () => page.locator("merlion-view").evaluateAll((hosts) => hosts.map((h) => {
    const key = (g) => g.classList.contains("merlion-node") ? `n:${g.dataset.merlionId}`
      : g.classList.contains("merlion-edge") ? `e:${g.dataset.merlionIndex ?? `${g.dataset.merlionFrom}>${g.dataset.merlionTo}`}`
      : g.classList[0];
    return {
      lit: [...h.querySelectorAll(".merlion-node.merlion-lit,.merlion-edge.merlion-lit")].map(key).sort(),
      opacity: [...h.querySelectorAll(".merlion-node,.merlion-edge,.merlion-activation,.merlion-lifeline")].map((g) => [key(g), +getComputedStyle(g).opacity]),
      transition: [...h.querySelectorAll(".merlion-node,.merlion-edge")].map((g) => getComputedStyle(g).transitionDuration),
      said: h.shadowRoot.querySelector('[role="status"]').textContent,
      role: h.querySelector("svg").getAttribute("role"),
      desc: h.querySelector("desc").textContent,
    };
  }));
  const scroll = async (i, past = 20) => {
    await page.evaluate(({ i, past }) => {
      const el = document.getElementById(`section-${i}`);
      scrollTo(0, scrollY + el.getBoundingClientRect().top - innerHeight * (innerWidth <= 640 ? .75 : .55) + past);
    }, { i, past });
    await page.waitForFunction((expected) => {
      const svg = document.querySelector("#seq svg");
      return svg.querySelectorAll(".merlion-edge.merlion-lit").length === expected;
    }, past > 0 ? i + 1 : i);
  };
  return { page, read, scroll, original, warnings, errors, fetched };
};

for (const width of [1100, 600]) test(`scroll steps restore exact flow and sequence sets at ${width}px`, async () => {
  const t = await openSteps({ width });
  try {
    assert.ok(t.fetched.includes("/interact.js"), "the steps extension preserves click-to-pin loading");
    assert.equal(await t.page.locator("#flow .merlion-node[id],#flow .merlion-edge[id]").count(), 0, "flowchart element ids are unnecessary");
    assert.ok((await t.read()).every((s) => !s.lit.length && s.opacity.every(([, a]) => a === 1)));
    await t.scroll(0, -20);
    assert.ok((await t.read()).every((s) => !s.lit.length), "the section has not reached the trigger line");
    for (const i of [0, 1, 2, 0]) {
      await t.scroll(i);
      const [flow, seq] = await t.read();
      const expected = [
        ["n:A", "n:B", "n:E", "e:A>B", "e:B>E"],
        ["n:A", "n:C", "n:E", "e:A>C", "e:C>E"],
        ["n:A", "n:B", "n:C", "n:E", "e:A>B", "e:B>E", "e:A>C", "e:C>E"],
      ][i].sort();
      assert.deepEqual(flow.lit, expected);
      for (const [id, opacity] of flow.opacity) assert.equal(opacity, expected.includes(id) ? 1 : .2, id);
      assert.deepEqual(seq.lit, ["n:A", "n:B", ...Array.from({ length: i + 1 }, (_, k) => `e:${k}`)].sort());
      for (const [id, opacity] of seq.opacity) assert.equal(opacity, id.startsWith("e:") && +id.slice(2) > i ? 0 : 1, id);
      for (const s of [flow, seq]) {
        assert.ok(s.transition.every((d) => d === "0s"));
        assert.equal(s.said, "");
        assert.equal(s.role, "img");
        assert.ok(s.desc.length > 0);
      }
    }
    const widths = await t.page.locator("#flow .merlion-edge-path").evaluateAll((els) => els.map((g) => getComputedStyle(g).strokeWidth));
    assert.ok(widths.every((w) => w === "1.25px"), "a prose step changes opacity only");
    assert.deepEqual(await t.page.locator("#seq .merlion-edge").evaluateAll((gs) => gs.map((g) => getComputedStyle(g).pointerEvents)), ["auto", "none", "none"]);
    await t.scroll(0, -20);
    assert.ok((await t.read()).every((s) => !s.lit.length && s.opacity.every(([, a]) => a === 1)), "scrolling above the first step restores the static view");
    await t.page.evaluate(() => document.querySelectorAll("merlion-view").forEach((h) => h.setAttribute("interactive", "off")));
    assert.deepEqual(await t.page.locator("merlion-view > svg").evaluateAll((svgs) => svgs.map((s) => s.outerHTML)), t.original);
    assert.deepEqual(t.errors, []);
  } finally { await t.page.close(); }
});

test("pins and keyboard previews override steps until cleared without losing scroll state", async () => {
  const t = await openSteps();
  try {
    await t.scroll(0);
    await t.page.evaluate(() => {
      window.announcements = [];
      for (const h of document.querySelectorAll("merlion-view")) {
        const say = h.say.bind(h);
        h.say = (text) => { window.announcements.push(text); say(text); };
      }
    });
    await t.page.locator("#flow [data-merlion-id=C]").click();
    const pin = (await t.read())[0];
    const announced = await t.page.evaluate(() => window.announcements.length);
    await t.scroll(2);
    assert.deepEqual((await t.read())[0].lit, pin.lit, "scrolling never clears a pin");
    assert.equal(await t.page.evaluate(() => window.announcements.length), announced, "step changes never announce an existing pin again");
    await t.page.locator("#flow").focus();
    await t.page.keyboard.press("Escape");
    assert.equal((await t.read())[0].lit.length, 8, "clearing restores the latest step");
    await t.scroll(0);
    await t.page.locator("#seq").focus();
    await t.page.keyboard.press("ArrowDown");
    assert.ok((await t.read())[1].opacity.filter(([id]) => id.startsWith("e:")).every(([, a]) => a > 0), "keyboard previews suspend reveal");
    await t.page.keyboard.press("Escape");
    assert.equal((await t.read())[1].opacity.find(([id]) => id === "e:2")[1], 0);
    assert.deepEqual(t.errors, []);
  } finally { await t.page.close(); }
});

test("steps load late, warn once, resume after reconnection and replace the adopted SVG", async () => {
  const t = await openSteps({ late: true, invalid: true });
  try {
    assert.ok(!t.fetched.includes("/steps.js"), "the base never fetches steps");
    await t.page.evaluate(() => scrollTo(0, 1000));
    await t.page.evaluate(() => import("/steps.js"));
    await t.page.waitForFunction(() => document.querySelector("#flow .merlion-lit"));
    const first = (await t.read())[0].lit;
    assert.equal(t.warnings.length, 3, t.warnings.join("\n"));
    await t.page.evaluate(() => {
      const host = document.getElementById("flow");
      window.savedHost = host;
      host.remove();
    });
    await t.page.evaluate(() => document.querySelector(".drawing").prepend(window.savedHost));
    await t.page.waitForFunction(() => document.querySelector("#flow .merlion-lit"));
    assert.deepEqual((await t.read())[0].lit, first);
    assert.equal(t.warnings.length, 3, "adoption does not repeat an invalid-value warning");
    await t.page.evaluate(() => {
      const host = document.getElementById("flow");
      host.querySelector("svg").replaceWith(host.querySelector("svg").cloneNode(true));
    });
    await t.page.waitForFunction(() => document.querySelector("#flow .merlion-lit"));
    await t.scroll(1);
    assert.deepEqual((await t.read())[0].lit, ["e:A>C", "e:C>E", "n:A", "n:C", "n:E"].sort());
    assert.deepEqual(t.errors, []);
  } finally { await t.page.close(); }
});

test("scroll-step opacity transitions follow the reader's motion preference", async () => {
  const t = await openSteps({ motion: "no-preference" });
  try {
    await t.scroll(0);
    assert.ok((await t.read()).every((s) => s.transition.every((d) => d === "0.15s")));
    await t.page.emulateMedia({ reducedMotion: "reduce" });
    assert.ok((await t.read()).every((s) => s.transition.every((d) => d === "0s")));
  } finally { await t.page.close(); }
});

test("resizing across the narrow viewport boundary recomputes the active section", async () => {
  const t = await openSteps();
  try {
    await t.scroll(0, -80);
    assert.equal((await t.read())[0].lit.length, 0);
    await t.page.setViewportSize({ width: 600, height: 800 });
    await t.page.waitForFunction(() => document.querySelector("#flow .merlion-lit"));
    assert.deepEqual((await t.read())[0].lit, ["n:A", "n:B", "n:E", "e:A>B", "e:B>E"].sort());
    await t.page.setViewportSize({ width: 1100, height: 800 });
    await t.page.waitForFunction(() => !document.querySelector("#flow .merlion-lit"));
  } finally { await t.page.close(); }
});

test("literal source ids bind without selectors and invalid reveals bind no step", async () => {
  const { page } = await open(render("flowchart LR\napi.v2[API] --> path[Path]\npath --> all[All]"));
  const warnings = [];
  page.on("console", (m) => { if (m.type() === "warning") warnings.push(m.text()); });
  try {
    await page.evaluate(async () => {
      document.querySelector("merlion-view").id = "literal";
      for (const value of ["literal: nodes api.v2 path", "literal: reveal 0"]) {
        const section = document.createElement("section");
        section.setAttribute("data-merlion-step", value);
        document.body.prepend(section);
      }
      await import("/steps.js");
    });
    await page.waitForFunction(() => document.querySelector(".merlion-lit"));
    assert.deepEqual(await page.locator(".merlion-node.merlion-lit").evaluateAll((gs) => gs.map((g) => g.dataset.merlionId).sort()), ["api.v2", "path"]);
    assert.equal(await page.locator(".merlion-edge.merlion-lit").count(), 1);
    assert.equal(warnings.length, 1);
    assert.equal(await page.locator("merlion-view").evaluate((h) => h.hasAttribute("data-merlion-reveal")), false);
  } finally { await page.close(); }
});

test("state steps light nested member paths without dimming cluster groups", async () => {
  const { page } = await open(render("stateDiagram-v2\nstate Outer {\nstate Inner {\nA --> B\n}\nB --> C\n}\nC --> D"));
  try {
    await page.evaluate(async () => {
      const h = document.querySelector("merlion-view");
      h.id = "states";
      const section = document.createElement("section");
      section.setAttribute("data-merlion-step", "states: path A");
      document.body.prepend(section);
      await import("/steps.js");
    });
    await page.waitForFunction(() => document.querySelector(".merlion-lit"));
    assert.ok(await page.locator(".merlion-cluster").evaluateAll((gs) => gs.every((g) => getComputedStyle(g).opacity === "1" && !g.classList.contains("merlion-lit"))));
    assert.ok(await page.locator(".merlion-node,.merlion-edge").evaluateAll((gs) => gs.every((g) => g.classList.contains("merlion-lit"))));
  } finally { await page.close(); }
});
