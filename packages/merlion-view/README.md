# @fractalboxdev/merlion-view

`<merlion-view>` adds pan, zoom and fullscreen to any inline SVG diagram, Mermaid's included. On Merlion's own output it also highlights what you click, and gives charts a crosshair, legend toggle and brush. No dependencies, at most 6 KB gzipped.

```sh
npm install @fractalboxdev/merlion-view
```

```html
<script type="module">import "@fractalboxdev/merlion-view";</script>

<merlion-view>
  <svg class="merlion merlion-flowchart" viewBox="0 0 …">…</svg>
</merlion-view>
```

Without JavaScript, or before the element upgrades, the SVG shows as a normal static diagram.

- [The viewer guide](https://merlion.fractalbox.dev/guides/viewer/)
- [Source](https://github.com/fractalboxdev/merlion/tree/main/packages/merlion-view)

MIT licence.
