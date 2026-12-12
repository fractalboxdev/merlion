export interface TimelineOptions {
  /** Initial half-open UTC window, in Unix milliseconds. */
  window?: { start: number; end: number };
  /** Row key to display title. Distinct keys may have identical titles. */
  titles?: Record<string, string>;
  /** Task ID to legend text and symbol. Ranges accept bar or outline. */
  marks?: Record<string, {
    kind?: string;
    shape?: "dot" | "diamond" | "square" | "bar" | "outline";
  }>;
  /** ID of a vertical marker used for centering and past styling. */
  today?: string;
  /** BCP 47 locale for dates. Defaults to en-US. */
  locale?: string;
}
/** Replace a mounted Merlion SVG with a read-only timeline. Dispose to restore the SVG. */
export function attachTimeline(svg: SVGSVGElement, options?: TimelineOptions): () => void;
