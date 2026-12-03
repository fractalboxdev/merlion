/**
 * `@fractalboxdev/merlion-view/interact-chart`: a crosshair with a value readout, a legend that
 * hides series, a brush that reports an x range, and crosshairs linked by the host's `link`
 * attribute, for `merlion-chart/1` SVGs in `<merlion-view>`; on a donut or pie, a readout per
 * slice, the legend toggle and the keyboard walk; on a heatmap, a readout per cell and a walk
 * along its rows and columns; on small multiples, a crosshair per panel, the legend toggle and
 * the keyboard walk (specs/chart-interaction.md).
 * Importing it registers the extension with `MerlionView.extend`. The base element loads it on
 * its own for any chart SVG unless `interactive="off"`.
 */
export declare function chart(host: HTMLElement, svg: SVGSVGElement): (() => void) | undefined;

/** The range a brush reports: numbers on a `linear` or `log` axis, `YYYY-MM-DDTHH:MM:SSZ` on a `time` axis. */
export interface MerlionBrushRange {
  from: number | string;
  to: number | string;
}

declare global {
  interface HTMLElementEventMap {
    /** Dispatched on the host when a brush ends (`detail` is the range) or clears (`detail` is `null`). */
    "merlion-brush": CustomEvent<MerlionBrushRange | null>;
  }
}
