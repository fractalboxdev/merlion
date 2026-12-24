// Types for the hand-written glue (specs/integrations.md#fractalboxdevmerlion-wasm).
// This file is the JavaScript contract of Merlion: @fractalboxdev/merlion-rehype, the
// docs playground and every other JS caller use these names and shapes. Option names are
// camelCase; the core's snake_case names (`target_width`, `id_prefix`, `edge_style`,
// `auto_tone`) throw a TypeError naming the camelCase one, and every other unknown key
// throws a TypeError naming it, so an older module never silently ignores an option.

export interface RenderOptions {
  /** Container width in px the layout fits (`target_width`); default 720. */
  width?: number;
  /** Half-open UTC interval in Unix milliseconds. */
  ganttWindow?: { start: number; end: number };
  /** Task ID to row label (also the section-local key). */
  ganttRows?: Record<string, string>;
  /** Task ID to plain text. */
  ganttDetails?: Record<string, string>;
  /**
   * Default `"auto"` keeps the source direction when it fits and tries the other
   * orientation before wrapping. `"source"` keeps the source direction fixed.
   * A sequence draws its participants in source order whatever this says.
   */
  direction?: "auto" | "source";
  edgeStyle?: "orthogonal" | "polyline" | "spline";
  font?: "link" | "embed" | "system";
  /** Every warning and repair becomes an error. */
  strict?: boolean;
  /**
   * SVG root id, `[a-z][a-z0-9-]{0,31}`; pass one per diagram when a page holds several.
   * Any other value throws a `TypeError` naming the option.
   */
  idPrefix?: string;
  /**
   * The previous SVG of this diagram, for stable layout; over 1 MiB it is ignored with I022.
   * A sequence reads none: its geometry is the source's and repeats byte for byte without one.
   */
  hint?: string;
  /** Work budget in fuel units (a whole number up to 2^53). */
  fuel?: number;
  /**
   * Automatic tones: decisions take `warn`, stores `store`, terminals `ok` and each
   * top-level subgraph a series tone, unless the element has its own class or style.
   * In a sequence, actors take `accent`, database, collections and queue participants
   * `store`, and each fragment kind its own tone (`loop` a series tone, `alt` `warn`,
   * `critical` and `break` `danger`).
   * Default `true`; `false` draws them untoned. Presentation only: layout is unchanged.
   */
  autoTone?: boolean;
  /**
   * Literals to bake into a standalone SVG, from `compileStylesheet`. The glue checks
   * the shape and the core checks every value against its token's grammar; either
   * failure throws a TypeError. Inline SVGs on a page render without one and follow the
   * page's compiled CSS. It never affects layout.
   */
  palette?: Palette;
  /**
   * The id of an architecture map's view to draw: its elements draw normally and the
   * rest dim. An id no view has fails with `E027`. Other formats ignore it.
   */
  view?: string;
}

/** A per-role tone and dash. `dash: []` is `none`. */
export interface PaletteTone {
  /** `#rrggbb` or `#rrggbbaa`. */
  tone?: string;
  /** Up to 8 numbers from 0 to 100. */
  dash?: number[];
}

/**
 * The literals of one theme resolved from a stylesheet (specs/svg-output.md#palette).
 * Role keys are token names without `--merlion-`: colour roles (`bg`, `accent`, …),
 * `series-1` … `series-8`, `stroke` (a number from 0 to 20, as a string) and
 * `c-{class}-{fill|stroke|color}` (a colour, or `none` for fill and stroke). Colours
 * are `#` hex. Tone records keep cascade order: a later role wins on an element that
 * carries both.
 */
export interface Palette {
  roles: Record<string, string>;
  /** Node and edge roles. */
  tones?: Record<string, PaletteTone>;
  /** Cluster roles. */
  clusterTones?: Record<string, PaletteTone>;
  /** The `prefers-color-scheme: dark` variant, same keys as `roles`. */
  dark?: Record<string, string>;
  darkTones?: Record<string, PaletteTone>;
  darkClusterTones?: Record<string, PaletteTone>;
}

export interface StylesheetOptions {
  /** A `[data-theme="<name>"]` block resolved over `:root`; default `:root` alone. */
  theme?: string;
  /** A named block baked as the `prefers-color-scheme: dark` variant. */
  autoDark?: string;
  /** W017-W019 become errors; any error returns `css: null` and `palette: null`. */
  strict?: boolean;
}

export interface CompiledStylesheet {
  /** Page CSS: literal values under fixed selector shapes; null on an error. */
  css: string | null;
  palette: Palette | null;
  diagnostics: Diagnostic[];
}

export interface Fix {
  byteStart: number;
  byteEnd: number;
  replacement: string;
}

export interface Diagnostic {
  severity: "error" | "warning" | "repair" | "info";
  /** `E0xx`, `W0xx`, `R0xx` or `I0xx`. */
  code: string;
  /** 1-based; 0 when the diagnostic has no location. */
  line: number;
  /** 1-based, in Unicode scalar values; 0 when the diagnostic has no location. */
  column: number;
  /** UTF-8 byte offsets into the source. */
  byteStart: number;
  byteEnd: number;
  message: string;
  /** Present for every repair. */
  fix: Fix | null;
}

export type RenderError =
  | { kind: "parse" }
  | { kind: "unsupported_diagram"; header: string }
  | { kind: "too_large"; what: string }
  | { kind: "invalid_input"; message: string }
  | { kind: "internal" };

export interface RenderResult {
  svg: string | null;
  outline: string | null;
  diagnostics: Diagnostic[];
  error: RenderError | null;
  fuelUsed: number;
}

/** Browser: instantiates from `wasm`, or fetches `merlion.wasm` next to this module. */
export function init(
  wasm?: BufferSource | WebAssembly.Module | URL | string | Response | Promise<Response>,
): Promise<void>;
/** Node, at build time. */
export function initSync(wasm: BufferSource | WebAssembly.Module): void;
/** Synchronous after initialisation; throws `TypeError` on invalid arguments or options. */
export function render(source: string, options?: RenderOptions): RenderResult;
export function check(source: string, options?: { strict?: boolean }): Diagnostic[];
/** A value as written: a decimal string such as `"-3.15"`, a number, a date or a category. */
export type ChartValue = string | number;
/** A field name in the data rows, or a constant. */
export type ChartChannel = string | { value: ChartValue };

export interface ChartAxis {
  /** `"log"` places positive numbers by `log10`: ticks at powers of ten, no bars or stacked areas. */
  type: "band" | "linear" | "log" | "time";
  label?: string;
  /** Band: the categories in order. Linear, log or time: `[min, max]`; log ends above zero. */
  domain?: ChartValue[];
  /** Linear only: include zero. Bars and areas without `y2` always do. */
  zero?: boolean;
  /** Linear or log: tick label format. Time: a D3 time format such as `"%b %Y"`. */
  format?: { decimals?: number; prefix?: string; suffix?: string; group?: boolean } | string;
}

/**
 * A mark on a chart with axes. A `boxplot` reads one value per row on its linear or log
 * axis and draws one box per category, or per series in a category: type 7 quartiles,
 * whiskers to the furthest values within 1.5 interquartile ranges of the box, and the
 * values beyond them as rings, every statistic an exact decimal (specs/chart.md#box-plots).
 */
export interface ChartMark {
  type: "bar" | "line" | "area" | "dot" | "interval" | "rule" | "span" | "candlestick" | "waterfall" | "boxplot" | "histogram";
  x?: ChartChannel;
  y?: ChartChannel;
  x2?: ChartChannel;
  y2?: ChartChannel;
  /** Candlestick: the four values of each candle, on the linear `y` axis. */
  open?: ChartChannel;
  high?: ChartChannel;
  low?: ChartChannel;
  close?: ChartChannel;
  /**
   * Waterfall: a field whose value is `"relative"` (the default), `"total"` or `"absolute"`
   * in each row. A total draws the running sum from zero; its value, when written, must
   * equal that sum.
   */
  measure?: string;
  /** A field whose value names the series, or a constant series name. */
  series?: ChartChannel;
  /**
   * Dot: a field or constant of decimals above zero, each drawn as a circle whose area is
   * proportional to it (a bubble). Needs a linear, log or time axis for both `x` and `y`.
   */
  size?: ChartChannel;
  /** A field whose value is drawn beside each mark, as written. */
  label?: string;
  /** The note of a rule or span. */
  text?: string;
  tone?: "series" | "neutral" | "accent";
  /** Interval or rule stroke width, 1 to 40 px. */
  thickness?: number;
  dash?: boolean;
  /**
   * Bar or area: stack series in series order, values at or above zero up from zero and
   * negative values down. Needs `series`; an area with `y2` cannot stack. `"normalize"`
   * draws each stack from 0 to 100% of its own total: values at or above zero, a total
   * above zero, a value axis read in percent, and each segment's share in
   * `data-merlion-share`.
   */
  stack?: boolean | "normalize";
  /**
   * Stacked bar: write each stack's exact total beyond its end, absolute when normalised.
   * Waterfall: write the running sum of each total and absolute bar beyond its end, in
   * place of its label.
   */
  total?: boolean;
  /**
   * Histogram: bins of width `step`, above zero with at most 19 significant digits, with
   * edges at `anchor + k × step` (`anchor` defaults to 0). Without `step`, the width is a
   * nice step for ⌈log2 n⌉ + 1 bins over the values, no finer than their last written digit.
   */
  bin?: { step?: ChartValue; anchor?: ChartValue };
}

/**
 * A donut or pie of one row per slice (specs/chart.md#arcs). `theta`, `series`, `label`
 * and `tone` name fields; `inner` and `centre` are values.
 */
export interface ChartArcMark {
  type: "arc";
  /** The field of each slice's value, a decimal above zero. */
  theta: string;
  /** The field of each slice's series name, unique across rows. */
  series: string;
  /** A field whose value is written on or beside each slice, as written. */
  label?: string;
  /** A field whose value, `"series"` or `"neutral"`, sets each slice's tone. */
  tone?: string;
  /** The hole's radius as a fraction of the ring's, 0 (a pie) to 0.9. Default 0.6. */
  inner?: number;
  /** Text in the hole, up to 80 characters. Needs `inner` above 0. */
  centre?: string;
}

/**
 * A heatmap's cell (specs/chart.md#heatmaps): one per row, at its `x` column and `y` row,
 * shaded by its `fill` value. Every member names a field.
 */
export interface ChartCellMark {
  type: "cell";
  /** The field of each cell's column, a category of the band `x` axis. */
  x: string;
  /** The field of each cell's row, a category of the band `y` axis. */
  y: string;
  /** The field of each cell's value, a decimal that sets its shade. */
  fill: string;
  /** A field whose value is written in the middle of each cell, as written. */
  label?: string;
}

/** A heatmap's scale: how cell values map to shades. */
export interface ChartFillScale {
  /** `"sequential"` (default): one colour, light to full. `"diverging"`: two colours out from `mid`. */
  type?: "sequential" | "diverging";
  /** `[min, max]`; every value must lie inside. Default: the values' extent, symmetric around `mid` when diverging. */
  domain?: [ChartValue, ChartValue];
  /** Diverging only: the midpoint, default `0`; strictly inside `domain` when both are given. */
  mid?: ChartValue;
  /** The scale's title above its strip, up to 80 characters. */
  label?: string;
}

/** Small multiples: one panel per value of `field`, every panel on the chart's scales. */
export interface ChartFacet {
  /** The field whose value names each row's panel; a row without it draws in no panel. */
  field: string;
  /** The most columns, 1 to 8. Default: the square root of the panel count, rounded up. Fewer when a plot would be under 120 px wide. */
  columns?: number;
  /** The panel values in panel order, 1 to 24, each once. Default: first appearance in `data`. */
  domain?: ChartValue[];
}

interface ChartSpecBase {
  chart: 1;
  /** The chart's accessible name, written into `<title>`; the host draws any visible title. */
  title: string;
  description?: string;
  data: Record<string, ChartValue | null>[];
  series?: { domain: ChartValue[] };
  legend?: boolean;
}

/** A bubble chart's size scale: how dot sizes map to circle area. */
export interface ChartSizeScale {
  /** The size legend's title, up to 80 characters. */
  label?: string;
  /** The value drawn at the largest radius, a decimal above zero; every size must be at or below it. Default: the largest size. */
  max?: ChartValue;
}

/** `merlion-chart/1` on two axes (specs/chart.md). Unknown members are errors. */
export interface ChartSpec extends ChartSpecBase {
  x: ChartAxis;
  y: ChartAxis;
  marks: ChartMark[];
  /** Needs a dot mark with `size`. */
  size?: ChartSizeScale;
  /** Total SVG height in px, 120 to 2000, for charts without a band y axis or `facet`. */
  height?: number;
  /** Draws the chart once per value of a field, in a grid of up to 24 panels. No `waterfall`, `boxplot` or `histogram` mark. */
  facet?: ChartFacet;
}

/** `merlion-chart/1` with one arc mark and no axes; it sets its own height. */
export interface ChartArcSpec extends ChartSpecBase {
  marks: [ChartArcMark];
}

/** `merlion-chart/1` with one cell mark on two band axes and no series; its rows set its height. */
export interface ChartCellSpec extends Omit<ChartSpecBase, "series"> {
  x: ChartAxis & { type: "band" };
  y: ChartAxis & { type: "band" };
  fill?: ChartFillScale;
  marks: [ChartCellMark];
}

/** Renders a chart spec; a string is passed through, an object serialised. */
export function renderChart(spec: ChartSpec | ChartArcSpec | ChartCellSpec | string, options?: RenderOptions): RenderResult;
export function checkChart(spec: ChartSpec | ChartArcSpec | ChartCellSpec | string, options?: { strict?: boolean }): Diagnostic[];
/** One item of a layer map: a node group in the SVG, keyed by `id`. */
export interface LayerMapCard {
  /** 1 to 64 ASCII letters, digits, `-` and `_`; unique across the map. */
  id: string;
  /** Plain text, at most 80 characters, drawn as the card's title. */
  label: string;
  /** Plain text, at most 400 characters, drawn below the label in smaller muted text. */
  detail?: string;
  /** A role class (`merlion-c-{role}`): `accent`, `ok`, `warn`, `danger`, `muted`, `store` or your own. */
  role?: string;
}

/** A comparison layer: one card or `null` (an empty column) per column, in column order. */
export interface LayerMapRow {
  id: string;
  /** Drawn in the gutter left of the cards, or above them at narrow widths. */
  title?: string;
  cards: (LayerMapCard | null)[];
}

/** A boundary holding ordered rows. */
export interface LayerMapZone {
  id: string;
  title: string;
  /** A cluster role class (`merlion-cc-{role}`): `group`, `series-1` … `series-8` or your own. */
  role?: string;
  rows: LayerMapRow[];
}

/** `merlion-layer-map/1` (specs/layer-map.md). Unknown members are errors. */
export interface LayerMapSpec {
  layerMap: 1;
  /** The map's accessible name, written into `<title>`. */
  title: string;
  description?: string;
  /** The main map's zones, top to bottom. */
  zones: LayerMapZone[];
  /** Zones beside the main map, or below it at narrow widths. */
  adjacent?: LayerMapZone[];
}

/** Renders a layer-map spec; a string is passed through, an object serialised. */
export function renderLayerMap(spec: LayerMapSpec | string, options?: RenderOptions): RenderResult;
export function checkLayerMap(spec: LayerMapSpec | string, options?: { strict?: boolean }): Diagnostic[];

/** A top-level cell of an architecture map's grid: 0-based column and row. */
export interface ArchitectureAt {
  /** A column index or a column id. */
  column: number | string;
  /** Columns covered, default 1. */
  span?: number;
  /** Default 0. */
  row?: number;
  /** Rows covered, default 1. */
  rows?: number;
}

/** A built-in icon: an original outline glyph drawn in the item's text colour. */
export type ArchitectureIcon =
  | "api" | "app" | "catalog" | "chart" | "cloud" | "code" | "dashboard" | "database"
  | "file" | "folder" | "gear" | "globe" | "lock" | "model" | "notebook" | "pipeline"
  | "queue" | "search" | "server" | "shield" | "storage" | "stream" | "table" | "user"
  | "users" | "warehouse";

export interface ArchitectureColumn {
  id: string;
  /** Drawn in the header strip above the grid. */
  title?: string;
  /** `"dashed"` draws a dashed rule in the gutter before this column. */
  separator?: "dashed";
}

/** A boundary: a top-level cell (`at`) or a member of another zone (`in`). */
export interface ArchitectureZone {
  id: string;
  title?: string;
  /** Default `"plain"` with a title, `"none"` without. */
  header?: "bar" | "plain" | "none";
  /** `"none"` is an invisible layout container. Default `"solid"`. */
  style?: "solid" | "dashed" | "filled" | "none";
  /** A cluster role class (`merlion-cc-{role}`). */
  role?: string;
  /** A badge at the centre of the top edge. */
  icon?: ArchitectureIcon;
  /** Member columns, 1 to 8; members flow into them in authored order. Default 1. */
  cols?: number;
  in?: string;
  at?: ArchitectureAt;
  /** Member columns this zone covers inside its zone. */
  span?: number;
}

/** One component: a node group in the SVG. */
export interface ArchitectureItem {
  id: string;
  label: string;
  detail?: string;
  icon?: ArchitectureIcon;
  /** Default `"chip"`. `"list"` needs `list`. */
  form?: "chip" | "icon" | "row" | "card" | "list";
  /** The outline: a chip defaults to `"box"`, the other forms draw none. */
  shape?: "box" | "store" | "pill";
  /** A node role class (`merlion-c-{role}`). */
  role?: string;
  /** The entries of a list item, 1 to 12. */
  list?: string[];
  /** Draws each entry with a check mark instead of a bullet. */
  check?: boolean;
  in?: string;
  at?: ArchitectureAt;
  span?: number;
}

/** A flow between items, zones or columns, routed through the gutters. */
export interface ArchitectureFlow {
  /** Lets a view light this flow by id. */
  id?: string;
  from: string;
  to: string;
  label?: string;
  /** A numbered badge on the flow, 1 to 99. */
  step?: number;
  /** A legend entry for the step; needs `step`. */
  note?: string;
  style?: "solid" | "dashed";
  /** Arrowheads at both ends. */
  both?: boolean;
  /** Routes outside the whole grid. */
  around?: "top" | "bottom";
}

/** One highlighted path: its elements draw normally and the rest dim. */
export interface ArchitectureView {
  id: string;
  title: string;
  /** Item, zone and flow ids; a zone lights everything inside it. */
  lit: string[];
}

/** `merlion-architecture/1` (specs/architecture-map.md). Unknown members are errors. */
export interface ArchitectureSpec {
  architecture: 1;
  title: string;
  description?: string;
  columns: ArchitectureColumn[];
  zones?: ArchitectureZone[];
  items: ArchitectureItem[];
  flows?: ArchitectureFlow[];
  views?: ArchitectureView[];
}

/** Renders an architecture-map spec; a string is passed through, an object serialised. */
export function renderArchitecture(spec: ArchitectureSpec | string, options?: RenderOptions): RenderResult;
export function checkArchitecture(spec: ArchitectureSpec | string, options?: { strict?: boolean }): Diagnostic[];
/**
 * Compiles a stylesheet in Merlion's CSS subset. Over 64 KiB of UTF-8 returns `E013`
 * without calling the module; a theme name the stylesheet does not define throws
 * `RangeError`; an unknown option throws `TypeError`.
 */
export function compileStylesheet(css: string, options?: StylesheetOptions): CompiledStylesheet;

/** @internal Exercises the trap-recovery path of a module built with `test-trap`. */
export function __trapForTests(): RenderResult;
