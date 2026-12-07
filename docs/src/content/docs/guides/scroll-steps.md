---
title: Scroll steps
description: Keep one diagram beside a narrative and highlight its routes as each prose section enters the viewport.
---

A long explanation follows one route at a time through the same diagram. The
[live example](/examples/scroll-steps/) keeps the diagram in place while each section lights the route it describes.
Scroll backward to restore the previous route. The complete diagram remains available
to screen readers and when JavaScript is off.

## Bind sections to a diagram

Render a flowchart, sequence or state diagram to inline SVG at build time, then wrap
it in a named `<merlion-view>`. Import the steps entry in the page's JavaScript bundle:

```js
import "@fractalboxdev/merlion-view/steps";
```

The example uses two request routes. The Mermaid source is ordinary Mermaid:

```text
flowchart LR
  accTitle: Request routes
  client[Client] -->|request| cache[(Cache)]
  cache -->|hit| response([Response])
  client -->|request| service[Service]
  service -->|result| response
  class client muted
  class service accent
```

Each section names the host and the Mermaid source node ids on its route:

```html
<merlion-view id="request-routes">
  <!-- Inline SVG from the source above -->
</merlion-view>
<section data-merlion-step="request-routes: client cache response">Read from the cache.</section>
<section data-merlion-step="request-routes: client service response">Ask the service.</section>
<section data-merlion-step="request-routes: all">See both routes.</section>
```

The listed nodes stay lit, along with every edge whose two endpoints are listed.
The first section lights `client`, `cache` and `response`; `service` and its two
edges dim. `path cache` follows all upstream and downstream connections through
the cache. These bindings read `data-merlion-id`, `data-merlion-from` and
`data-merlion-to`; SVG element ids are unnecessary. Renaming a source node requires
the same edit in the section attribute. An unknown entry produces one console
warning and leaves valid entries active. Prefix a list with `nodes` when its first
node is named `all`, `path`, `reveal` or `nodes`.

The section becomes active when its top passes 55% of viewport height, or 75%
on viewports at most 640 px wide. The last section stays active until another
bound section reaches that line. The page owns sticky positioning and section
spacing; the module supplies highlighting.

## Reveal sequence messages

`data-merlion-step="conversation: reveal 0"` shows the first message in the sequence
inside `<merlion-view id="conversation">`. `reveal 2` shows the first three messages.
The index is zero-based and independent of an authored `autonumber` label. Later
messages have zero opacity, while participants, lifelines and activation bars stay
visible. The diagram's dimensions never change.

## Keep reader controls

Clicking a node or edge pins its connections over the current step. Scrolling
retains the pin; Escape or a background click restores the step for the current
section. Arrow-key previews take the same precedence. Steps open no popover and
make no screen-reader announcement because the prose already supplies the content.

Opacity fades for 150 ms when the reader permits motion. Reduced motion changes
the set instantly. Pages without the steps import fetch no steps module.
`interactive="off"` keeps the static view. Charts have no step bindings.
The exact rules are in [steps.md](/reference/specs/steps/).
