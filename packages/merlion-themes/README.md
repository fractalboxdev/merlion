# @fractalboxdev/merlion-themes

The stylesheets for Merlion's SVG: light, dark, harbour and lantern themes, semantic-zoom rules, and an Inter subset for diagram text.

```sh
npm install @fractalboxdev/merlion-themes
```

```html
<link rel="stylesheet" href="/node_modules/@fractalboxdev/merlion-themes/merlion-themes.css" />
<link rel="stylesheet" href="/node_modules/@fractalboxdev/merlion-themes/merlion-font.css" />
```

Set `data-theme` on `<html>`, or on any element around a diagram, to switch theme. The Astro integration links both files for you.

- [Theming guide](https://merlion.fractalbox.dev/guides/theming/)
- [Source](https://github.com/fractalboxdev/merlion/tree/main/packages/merlion-themes)

MIT licence for the stylesheets; the Inter font files are under the SIL Open Font License 1.1 (`OFL.txt`).
