// Links that open a diagram in a playground (specs/integrations.md#playground-links).
// The fragment carries the source and the render options that shape its layout:
//
//   <base>#src=<base64url(deflate-raw(UTF-8 source))>&width=<px>[&direction=source]
//
// A fragment never reaches the server, so a static playground page reads it, and no
// diagram source appears in request logs. playground-read.js decodes it in the browser.
import { deflateRawSync } from "node:zlib";

/**
 * The playground URL for `source`: `base` with any fragment replaced by the link's.
 * @param {string} base The playground's URL, absolute or root-relative.
 * @param {{ source: string, width?: number, direction?: "auto" | "source" }} link
 * @returns {string}
 */
export const playgroundHref = (base, { source, width, direction }) => {
  const params = new URLSearchParams();
  params.set("src", deflateRawSync(Buffer.from(source, "utf8"), { level: 9 }).toString("base64url"));
  if (width !== undefined) params.set("width", String(width));
  // "auto" is the renderer's default, so only "source" travels.
  if (direction === "source") params.set("direction", direction);
  return `${base.split("#")[0]}#${params}`;
};
