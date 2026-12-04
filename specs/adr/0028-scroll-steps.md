# ADR-0028: Scroll steps belong to the host page's viewer

Date: 2026-12-04. Status: Proposed.

## Context

Long-form pages discuss different parts of one diagram in successive prose sections.
The diagram's layout and accessible text remain fixed while the relevant elements
change opacity. Mermaid has no step grammar. The SVG contract forbids scripts and
animation elements, and renderer output is byte-identical across native and WASM.
The viewer already computes incident-edge and path sets and paints class-based highlights.

## Decision

An opt-in `@fractalboxdev/merlion-view/steps` module binds host-page
`data-merlion-step` sections to a named `<merlion-view>`. It imports `interact.js`
before registering an extension and supplies step sets to that module's shared
model and painter. Sections name Mermaid source node ids through `data-merlion-id`;
edges light when both endpoints are selected. Path steps reuse the interaction
model's reachability, and sequence reveal uses `data-merlion-index`.
A pin or keyboard preview takes precedence without losing the
current step. Sequence reveal uses opacity zero on later messages. The prose
supplies the narrative; scrolling does not announce through the live region.

The trigger is 55% of viewport height, or 75% at widths up to 640 CSS px.
Section positions determine the current step in both scroll directions.
[steps.md](../steps.md) owns the syntax, lifecycle and invalid-input behavior.

## Options considered

| Option | Benefit | Cost |
|---|---|---|
| Host-bound viewer module | Reuses the existing accessible SVG, model and painter; loads only on pages with steps | Requires page markup, source node ids and JavaScript for progression |
| SMIL or CSS animation emitted in SVG | Travels with standalone output | Animation elements violate the SVG contract; embedded timing has no host-section binding and expands the renderer's responsibilities |
| Step grammar in Mermaid source | Keeps the narrative bindings near graph declarations | Breaks Mermaid compatibility and couples one graph to a page's prose structure |
| Canvas or WebGL scene renderer | Supports continuous scene animation | Requires another renderer and text-layout integration, loses native accessible SVG text, and exceeds Merlion's rendering scope |

## Criteria

SVG safety and Mermaid compatibility decide the boundary. Reusing the viewer's
highlight painter preserves incident-edge, path and cluster behavior. Opt-in
loading keeps pages without steps within their existing fetch and size budgets.
Position-derived state makes reverse scrolling deterministic. Reduced motion
requires an instantaneous state change without an animation dependency.

## Consequences

- Easier: one pre-rendered diagram accompanies multiple sections without layout changes.
- Easier: click pins and keyboard traversal retain their existing controls and text.
- Harder: renaming source node ids requires matching page edits; sequence message edits may change reveal indices.
- Harder: pages own sticky positioning and enough scroll space for their narrative.
- Expensive to reverse: the attribute grammar, pin precedence and reveal indexing
  form a host-page API. Chart steps require a separate interaction design.
- Unmeasured: reader studies do not establish an optimal trigger-line position;
  the two fixed positions are deterministic defaults, not measured preferences.
