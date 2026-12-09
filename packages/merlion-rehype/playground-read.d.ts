/** The core's input limit: decoding stops once the inflated source passes it. */
export const MAX_SOURCE_BYTES: number;

/**
 * Decodes a playground link's fragment in the browser (no Node APIs). Resolves null when
 * the fragment holds no `src`; rejects with an Error naming the problem when `src` is not
 * base64url, not deflate-raw, larger than `MAX_SOURCE_BYTES` inflated, or not UTF-8.
 * A `width` that is not a positive number and a `direction` other than "source" are ignored.
 */
export function readPlaygroundHash(hash: string): Promise<{ source: string; width?: number; direction?: "source" } | null>;
