// Reads a playground link's fragment (playground-link.js) in the browser. No Node APIs:
// base64url through atob, deflate-raw through DecompressionStream.

/** The core's input limit (specs/architecture.md#boundaries): inflation stops past it. */
export const MAX_SOURCE_BYTES = 1 << 20;

const BASE64URL = /^[A-Za-z0-9_-]+$/;

/** @param {string} s @returns {Uint8Array} */
const fromBase64url = (s) => {
  if (!BASE64URL.test(s) || s.length % 4 === 1) throw new Error("the link's src is not base64url");
  const bin = atob(s.replace(/-/g, "+").replace(/_/g, "/").padEnd(Math.ceil(s.length / 4) * 4, "="));
  return Uint8Array.from(bin, (c) => c.charCodeAt(0));
};

/** @param {Uint8Array} bytes @returns {Promise<Uint8Array>} */
const inflate = async (bytes) => {
  const reader = new Blob([bytes]).stream().pipeThrough(new DecompressionStream("deflate-raw")).getReader();
  const chunks = [];
  let total = 0;
  for (;;) {
    let step;
    try {
      step = await reader.read();
    } catch {
      throw new Error("the link's src is not valid deflate data");
    }
    if (step.done) break;
    total += step.value.byteLength;
    if (total > MAX_SOURCE_BYTES) {
      await reader.cancel().catch(() => {});
      throw new Error(`the link's diagram is larger than ${MAX_SOURCE_BYTES} bytes`);
    }
    chunks.push(step.value);
  }
  const out = new Uint8Array(total);
  let at = 0;
  for (const c of chunks) {
    out.set(c, at);
    at += c.byteLength;
  }
  return out;
};

/**
 * The diagram a playground link carries, or null when the fragment holds no `src`.
 * Rejects with an Error that says what is wrong when `src` cannot be read. A `width`
 * that is not a positive number and a `direction` other than "source" are ignored.
 * @param {string} hash `location.hash`, with or without the leading `#`.
 * @returns {Promise<{ source: string, width?: number, direction?: "source" } | null>}
 */
export const readPlaygroundHash = async (hash) => {
  const params = new URLSearchParams(String(hash).replace(/^#/, ""));
  const src = params.get("src");
  if (src === null) return null;
  let source;
  try {
    source = new TextDecoder("utf-8", { fatal: true }).decode(await inflate(fromBase64url(src)));
  } catch (err) {
    if (err instanceof TypeError) throw new Error("the link's diagram is not UTF-8 text");
    throw err;
  }
  /** @type {{ source: string, width?: number, direction?: "source" }} */
  const link = { source };
  const width = Number(params.get("width"));
  if (params.has("width") && Number.isFinite(width) && width > 0) link.width = width;
  if (params.get("direction") === "source") link.direction = "source";
  return link;
};
