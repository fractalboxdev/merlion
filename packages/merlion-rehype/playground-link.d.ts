/** What a playground link carries: the source and the render options that shape its layout. */
export interface PlaygroundLink {
  source: string;
  /** Render width in px. */
  width?: number;
  /** Only "source" travels; "auto" is the renderer's default. */
  direction?: "auto" | "source";
}

/**
 * `base` with its fragment replaced by `#src=<base64url(deflate-raw(source))>`, then
 * `width` and `direction` when given (specs/integrations.md#playground-links). Node only.
 */
export function playgroundHref(base: string, link: PlaygroundLink): string;
