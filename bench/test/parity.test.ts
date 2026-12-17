import { deflateSync } from "node:zlib";
import { describe, expect, it } from "@effect/vitest";
import { Deferred, Effect } from "effect";
import {
  compareElements,
  compareInk,
  comparePixels,
  type ElementRecord,
  type InkSample,
  normaliseDash,
  over,
  type PixelSample,
  sameColour,
  themesOf,
  uniformAt,
} from "../src/parity/compare.ts";
import { batchFailure, checkTheme, emptyCounts, mergeCounts, probesMatch } from "../src/parity/gate.ts";
import { decodePng } from "../src/parity/png.ts";

describe("parity worker results", () => {
  it("rejects broken batches and accepts a complete per-file failure report", () => {
    const run = { signal: null, status: 1, stdout: "" };
    expect(batchFailure({ ...run, error: new Error("ENOENT") }, ["one"])).toBe("ENOENT");
    expect(batchFailure({ ...run, signal: "SIGTERM", status: null }, ["one"])).toBe("signal SIGTERM");
    expect(batchFailure({ ...run, status: 2 }, ["one"])).toBe("exit 2");
    expect(batchFailure(run, ["one"])).toBe("incomplete batch summary");
    const stdout = JSON.stringify({ file: "one.mmd", ok: false, micros: 0, fuel_used: 0, diagnostics: [], error: { kind: "parse" } });
    expect(batchFailure({ ...run, stdout }, ["one"])).toBeUndefined();
  });

  it("requires each probe to match the input count and order", () => {
    const expected = [{ name: "one" }, { name: "two" }];
    expect(probesMatch(expected, expected)).toBe(true);
    expect(probesMatch(expected, expected.slice(1))).toBe(false);
    expect(probesMatch(expected, [...expected].reverse())).toBe(false);
  });

  it.effect("rejects a theme with no comparisons or missing required raster samples", () => Effect.gen(function* () {
    const counts = emptyCounts(true);
    const check = (required: boolean) => checkTheme([["one"]], 1, "dark", required, () => Effect.succeed(counts));
    expect((yield* Effect.flip(check(false))).message).toContain("dark");
    counts.baked.compared = counts.attributes.compared = 1;
    expect((yield* Effect.flip(check(true))).message).toContain("dark");
    expect((yield* check(false)).baked.compared).toBe(1);
  }));

  it.effect("orders missing SVGs and paint mismatches even when the second chunk finishes first", () => Effect.gen(function* () {
    const ready = yield* Deferred.make<void>();
    const result = yield* checkTheme([["z", "missing"], ["a"]], 2, "root", false, ([name]) => Effect.gen(function* () {
      const part = emptyCounts(false);
      const mismatch = { theme: "root", label: "node", property: "fill", reference: "red", target: "blue" };
      if (name === "z") {
        part.baked.mismatches.push({ ...mismatch, diagram: "missing", property: "rendered" });
        yield* Deferred.await(ready);
      }
      part.baked.mismatches.push({ ...mismatch, diagram: name! });
      part.baked.compared = part.attributes.compared = 1;
      if (name === "a") yield* Deferred.succeed(ready, undefined);
      return part;
    }));
    expect(result.baked.mismatches.map((m) => m.diagram)).toEqual(["z", "missing", "a"]);
  }));

  it("combines every target in input order and counts unrendered diagrams once across themes", () => {
    const total = emptyCounts(true);
    const mismatch = { property: "fill", label: "node", reference: "red", target: "blue", theme: "root" };
    for (const diagram of ["z", "a"]) {
      const part = emptyCounts(true);
      part.diagrams = 1;
      part.elements = 3;
      part.notRendered.add("missing");
      for (const target of [part.baked, part.attributes, part.rsvg!]) {
        target.compared = 4;
        target.mismatches.push({ ...mismatch, diagram });
      }
      Object.assign(part.rsvg!, {
        sampledElements: 2, unsampledElements: 1, rejectedSamples: 3, textCompared: 5, textRejected: 6,
        unsampledByKind: { "node:rect": 1 },
      });
      mergeCounts(total, part);
    }
    expect(total.diagrams).toBe(2);
    expect(total.elements).toBe(6);
    expect([...total.notRendered]).toEqual(["missing"]);
    for (const target of [total.baked, total.attributes, total.rsvg!]) {
      expect(target.compared).toBe(8);
      expect(target.mismatches.map((m) => m.diagram)).toEqual(["z", "a"]);
    }
    expect(total.rsvg).toMatchObject({
      sampledElements: 4, unsampledElements: 2, rejectedSamples: 6, textCompared: 10, textRejected: 12,
      unsampledByKind: { "node:rect": 2 },
    });
  });

  it("preserves a skipped pixel target", () => {
    const total = emptyCounts(false);
    mergeCounts(total, emptyCounts(false));
    expect(total.rsvg).toBeNull();
  });
});

const crc32 = (bytes: Uint8Array): number => {
  let c = 0xffffffff;
  for (const b of bytes) {
    c ^= b;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  }
  return (c ^ 0xffffffff) >>> 0;
};

const chunk = (type: string, data: Uint8Array): Uint8Array => {
  const out = new Uint8Array(12 + data.length);
  const v = new DataView(out.buffer);
  v.setUint32(0, data.length);
  out.set(new TextEncoder().encode(type), 4);
  out.set(data, 8);
  v.setUint32(8 + data.length, crc32(out.subarray(4, 8 + data.length)));
  return out;
};

/** A PNG with one scanline filter per row, so every filter type is decoded. */
const png = (width: number, rows: readonly (readonly number[])[], filters: readonly number[], colourType: 2 | 6): Uint8Array => {
  const bpp = colourType === 6 ? 4 : 3;
  const raw: number[] = [];
  const prev = new Array<number>(width * bpp).fill(0);
  rows.forEach((row, y) => {
    const f = filters[y] ?? 0;
    raw.push(f);
    row.forEach((x, i) => {
      const a = i >= bpp ? (row[i - bpp] ?? 0) : 0;
      const b = prev[i] ?? 0;
      const c = i >= bpp ? (prev[i - bpp] ?? 0) : 0;
      const p = a + b - c;
      const pa = Math.abs(p - a);
      const pb = Math.abs(p - b);
      const pc = Math.abs(p - c);
      const paeth = pa <= pb && pa <= pc ? a : pb <= pc ? b : c;
      const pred = [0, a, b, (a + b) >> 1, paeth][f] ?? 0;
      raw.push((x - pred) & 0xff);
    });
    row.forEach((x, i) => (prev[i] = x));
  });
  const ihdr = new Uint8Array(13);
  const v = new DataView(ihdr.buffer);
  v.setUint32(0, width);
  v.setUint32(4, rows.length);
  ihdr.set([8, colourType, 0, 0, 0], 8);
  const parts = [
    new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10]),
    chunk("IHDR", ihdr),
    chunk("IDAT", deflateSync(Uint8Array.from(raw))),
    chunk("IEND", new Uint8Array()),
  ];
  const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
  let o = 0;
  for (const p of parts) {
    out.set(p, o);
    o += p.length;
  }
  return out;
};

describe("decodePng", () => {
  const rgba = [
    [10, 20, 30, 255, 40, 50, 60, 128],
    [11, 21, 31, 255, 45, 55, 65, 0],
    [200, 100, 50, 255, 1, 2, 3, 4],
    [7, 8, 9, 10, 250, 251, 252, 253],
    [0, 0, 0, 0, 255, 255, 255, 255],
  ];

  it("decodes RGBA rows under every filter type", () => {
    const img = decodePng(png(2, rgba, [0, 1, 2, 3, 4], 6));
    expect(img.width).toBe(2);
    expect(img.height).toBe(5);
    expect(Array.from(img.rgba)).toEqual(rgba.flat());
  });

  it("expands RGB to opaque RGBA", () => {
    const rgb = [
      [1, 2, 3, 4, 5, 6],
      [7, 8, 9, 10, 11, 12],
    ];
    const img = decodePng(png(2, rgb, [4, 3], 2));
    expect(Array.from(img.rgba)).toEqual([1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255, 10, 11, 12, 255]);
  });

  it("rejects a file that is not a PNG", () => {
    expect(() => decodePng(new Uint8Array([1, 2, 3]))).toThrow(/not a PNG/);
  });
});

describe("colours", () => {
  it("matches within the tolerance per channel", () => {
    expect(sameColour([10, 20, 30, 255], [11, 19, 30, 255], 1)).toBe(true);
    expect(sameColour([10, 20, 30, 255], [12, 20, 30, 255], 1)).toBe(false);
    expect(sameColour([10, 20, 30, 254], [10, 20, 30, 255], 1)).toBe(true);
  });

  it("treats every fully transparent colour as the same", () => {
    expect(sameColour([10, 20, 30, 0], [200, 0, 0, 0], 1)).toBe(true);
  });

  it("composites a translucent pixel over an opaque backdrop", () => {
    expect(over([255, 0, 0, 128], [255, 255, 255, 255])).toEqual([255, 127, 127, 255]);
    expect(over([1, 2, 3, 0], [9, 9, 9, 255])).toEqual([9, 9, 9, 255]);
  });

  it("normalises dash arrays to comma-separated numbers", () => {
    expect(normaliseDash("6px, 4px")).toBe("6,4");
    expect(normaliseDash("6 4")).toBe("6,4");
    expect(normaliseDash("none")).toBe("none");
    expect(normaliseDash("0px")).toBe("none");
  });
});

describe("themesOf", () => {
  it("lists the base theme and each named theme of compiled CSS once", () => {
    const css = ':root {\n}\n[data-theme="dark"] {\n}\n[data-theme="dark"] .merlion .merlion-c-a {\n}\n[data-theme="sea"] {\n}\n';
    expect(themesOf(css)).toEqual([null, "dark", "sea"]);
  });
});

const el = (index: number, props: Partial<ElementRecord["props"]> = {}): ElementRecord => ({
  index,
  tag: "path",
  kind: "node",
  label: `node#${index}`,
  props: { fill: [1, 2, 3, 255], stroke: [4, 5, 6, 255], dash: "none", opacity: 1, ...props },
});

describe("compareElements", () => {
  it("counts every compared property and reports each one outside the tolerance", () => {
    const reference = [el(0), el(1)];
    const target = [el(0), el(1, { stroke: [9, 5, 6, 255], dash: "6,4" })];
    const r = compareElements(reference, target, 1);
    expect(r.compared).toBe(8);
    expect(r.mismatches.map((m) => `${m.label} ${m.property}`)).toEqual(["node#1 stroke", "node#1 dash"]);
  });

  it("compares a missing paint (none) as a value of its own", () => {
    const r = compareElements([el(0, { fill: null })], [el(0, { fill: [0, 0, 0, 0] })], 1);
    expect(r.mismatches.map((m) => m.property)).toEqual(["fill"]);
  });

  it("reports a structure mismatch when the element lists differ", () => {
    const r = compareElements([el(0), el(1)], [el(0)], 1);
    expect(r.structure).toBe(false);
    expect(r.mismatches.map((m) => m.property)).toEqual(["structure"]);
  });
});

describe("pixels", () => {
  const img = { width: 3, height: 3, rgba: new Uint8Array(3 * 3 * 4) };
  for (let i = 0; i < 9; i++) img.rgba.set([50, 60, 70, 255], i * 4);

  it("detects a uniform neighbourhood and a disturbed one", () => {
    expect(uniformAt(img, 1, 1, 1)).toBe(true);
    const spotted = { ...img, rgba: Uint8Array.from(img.rgba) };
    spotted.rgba.set([90, 60, 70, 255], 0);
    expect(uniformAt(spotted, 1, 1, 1)).toBe(false);
    expect(uniformAt(img, 0, 0, 1)).toBe(false);
  });

  it("compares the reference pixel with the other raster over white", () => {
    const other = { width: 3, height: 3, rgba: new Uint8Array(3 * 3 * 4) };
    other.rgba.set([50, 60, 71, 255], (1 * 3 + 1) * 4);
    other.rgba.set([0, 0, 0, 0], 0);
    const samples: PixelSample[] = [
      { label: "a", x: 1, y: 1 },
      { label: "b", x: 0, y: 0 },
    ];
    const r = comparePixels(img, other, samples, 1);
    expect(r.compared).toBe(2);
    expect(r.mismatches.map((m) => m.label)).toEqual(["b"]);
  });
});

describe("text ink", () => {
  const WHITE = [255, 255, 255, 255];
  /** A 10 x 6 white raster with the given pixels painted. */
  const raster = (paint: readonly [number, number, readonly number[]][]) => {
    const img = { width: 10, height: 6, rgba: new Uint8Array(10 * 6 * 4) };
    for (let i = 0; i < 60; i++) img.rgba.set(WHITE, i * 4);
    for (const [x, y, c] of paint) img.rgba.set(c, (y * 10 + x) * 4);
    return img;
  };
  const RED = [161, 45, 48, 255] as const;
  const GREY = [31, 35, 40, 255] as const;
  const box: InkSample = { label: "edge label", expected: RED, x0: 1, y0: 1, x1: 8, y1: 4 };

  it("finds the glyph colour anywhere in the box, whatever the glyph outline", () => {
    const reference = raster([[2, 2, RED], [3, 2, [200, 150, 150, 255]]]);
    const shifted = raster([[6, 3, [162, 45, 48, 255]], [5, 3, [220, 180, 180, 255]]]);
    const r = compareInk(reference, shifted, [box], 8);
    expect(r.compared).toBe(1);
    expect(r.mismatches).toEqual([]);
    expect(r.rejected).toBe(0);
  });

  it("reports text drawn in another colour", () => {
    const reference = raster([[2, 2, RED]]);
    const grey = raster([[2, 2, GREY], [3, 2, [120, 122, 125, 255]]]);
    const r = compareInk(reference, grey, [box], 8);
    expect(r.compared).toBe(1);
    expect(r.mismatches).toHaveLength(1);
    expect(r.mismatches[0]?.property).toBe("text ink");
  });

  it("skips a box whose reference never shows the expected colour", () => {
    const r = compareInk(raster([[2, 2, GREY]]), raster([[2, 2, RED]]), [box], 8);
    expect(r.compared).toBe(0);
    expect(r.rejected).toBe(1);
  });

  it("ignores pixels outside the box", () => {
    const r = compareInk(raster([[2, 2, RED]]), raster([[9, 5, RED]]), [box], 8);
    expect(r.mismatches).toHaveLength(1);
  });
});
