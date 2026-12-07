# Scroll steps

A prose section names a diagram and the targets it discusses. As the section reaches
the viewport's trigger line, the viewer lights those targets and dims the rest.
Scrolling back restores the earlier section's set. Steps change opacity only;
layout, source, renderer output and the SVG's embedded style stay unchanged.
[ADR-0028](adr/0028-scroll-steps.md) records the decision.

## Host syntax

```html
<script type="module">import "@fractalboxdev/merlion-view/steps";</script>
<merlion-view id="exchange"><!-- pre-rendered inline Merlion SVG --></merlion-view>
<section data-merlion-step="exchange: client x25519 kdf">The first branch.</section>
<section data-merlion-step="exchange: path kdf">The complete path through KDF.</section>
<section data-merlion-step="exchange: all">The complete diagram.</section>
```

| After `diagram-id:` | Lit set |
|---|---|
| Space-separated Mermaid source node ids, optionally prefixed by `nodes` | Exactly those nodes; an edge lights when both `data-merlion-from` and `data-merlion-to` name listed nodes. Parallel edges all light |
| `path` followed by one source node id | That node's upstream and downstream [path set](interaction.md#highlight-set), under the same direction, incidence and undirected-link rules as Shift+click |
| `all` | Every node and edge |
| `reveal k` | Sequence messages whose zero-based `data-merlion-index` is at most integer `k`; every participant and its activation bars stays lit |

- `diagram-id` must name the `id` of a `<merlion-view>` in the section's document
  or shadow root. The SVG's id prefix may differ from the host id.
- Node ids must match `.merlion-node` groups' `data-merlion-id` values exactly.
  Attribute values must be compared as JavaScript strings, never interpolated into
  CSS selectors. Punctuation requires no escaping. SVG element ids and DOM order
  must not determine the binding. Invisible links contribute no edge.
- `nodes` makes every following token a literal source node id, including `all`,
  `path`, `reveal` and `nodes`. A list beginning with one of those words must use
  this prefix. Source ids containing whitespace are outside this attribute grammar.
  Edge ids and cluster ids are not step targets; selecting member nodes lights
  their connecting edges while the [cluster rule](interaction.md#highlight-set) keeps boxes visible.
- Whitespace around the colon and between tokens is insignificant. Indices must be
  nonnegative decimal integers. `path` must have exactly one target; `all` and
  `reveal k` must have no extra tokens.
- Each section binds one diagram. Multiple sections may bind the same diagram.
  The module reads sections once per SVG adoption, after `DOMContentLoaded` when
  the document is still parsing. Replacing the SVG reads the bindings again.
- The module must ignore unknown target entries, warn once per invalid attribute
  value per module instance, and light the valid entries. A syntactically invalid
  attribute or an unknown host id must warn under the same rule and must bind no step.
  A set with no valid targets lights nothing and dims every node and edge.
- `reveal` on a non-sequence SVG or an index naming no message must warn and bind
  no step. Unknown host ids must not become selectors, URLs or markup.

## Active section

- An `IntersectionObserver` watches section boundaries at a one-pixel trigger line
  55% down the viewport. At viewport widths at most 640 CSS px, the line is 75%
  down, allowing space for a diagram stacked above the prose.
- At initialization, each crossing, scroll and resize, the active section must be
  the last bound section in document order whose top is at or above the line.
  Before the first section reaches the line, no step is active and the diagram is full.
  After the last section reaches it, that section stays active.
- Gaps between sections retain the preceding step. A scroll that skips a section
  must select the section at the final position. Scroll handling is passive and
  coalesces into one animation-frame callback.
- Active state must depend only on section positions. Scrolling backward must
  restore the same set without accumulating targets or reveal indices.

## Interaction and rendering

- `steps.js` imports `interact.js` before registering through `MerlionView.extend`.
  Its registration therefore must not suppress click-to-pin support. It uses the
  interaction module's existing model and painter; it must not attach another
  click handler or implement another highlight renderer.
- A pin overrides the step until the reader clears the pin. A step change must
  not clear a pin. A keyboard preview also overrides the step until cleared.
  Clearing either restores the step for the current scroll position.
- Steps must use `merlion-lit`, `data-merlion-state` and the existing dim-opacity
  token. Clusters must never dim. Hide and collapse keep their existing precedence.
  A step must not open a popover or thicken a stroke.
- Reveal must set later message groups to opacity `0` and disable their pointer
  hit testing while the step is shown. It must not use `display` or `visibility`.
  Participants, lifelines and activation bars stay visible; geometry stays fixed.
  A pin or keyboard preview temporarily restores ordinary highlight behavior.
- Opacity transitions last 150 ms only inside
  `@media (prefers-reduced-motion: no-preference)`. Reduced motion switches instantly.
- The SVG must retain `role="img"`, its title and its complete `<desc>`. Step changes
  must not call `host.say`; the section's prose supplies the narrative.
- Cleanup on disconnect, SVG replacement or `interactive="off"` must disconnect
  observers, remove listeners, cancel pending callbacks, and remove step state.
  Reconnection must initialize from the current scroll position.

## Loading and limits

The page explicitly imports `@fractalboxdev/merlion-view/steps`. The base element
must not fetch it automatically. Without the import, before it runs, with JavaScript
off, or with `interactive="off"`, the full static diagram remains visible.

The module supports flowcharts, sequences and state diagrams only. It has zero
runtime dependencies and a budget of 1.5 KB minified and gzipped, enforced by
`packages/merlion-view/scripts/size.mjs`. The base's 6 KB and interaction module's
3.5 KB budgets remain in force. The core, WASM and [SVG contract](svg-output.md)
must remain unchanged. Chart steps (`merlion-chart`, `interact-chart.js`) are a follow-up.

## Testing

- Pure unit tests cover parsing, literal source ids, reserved words, invalid entries,
  exact node sets, parallel edges, self-loops, directed and undirected paths, cycles,
  all, and sequence reveal indices independent of draw order.
- Browser regressions use three sections over a flowchart and a sequence, assert
  lit and dimmed sets at each section and after scrolling back, and check pin
  precedence, clearing, reduced motion, no announcements and markup restoration.
- State coverage checks nested clusters and their member targets. Lifecycle coverage
  checks late loading, replacement, disconnect, reconnect and `interactive="off"`.
