---
title: Gantt diagrams
description: Render dated tasks, dependencies, sections and milestones as static SVG, with explicit UTC dates and accessible schedule text.
---

A `gantt` diagram places tasks on a time axis. Give the first task a date; subsequent tasks can start after another task ends. This schedule renders through the CLI, WASM, Markdown and Astro integrations:

```mermaid
gantt
  title Delivery milestones
  dateFormat YYYY-MM-DD
  axisFormat %b %d
  todayMarker off
  section Build
  API complete :done, api, 2026-10-01, 7d
  Review :active, review, after api, 5d
  Release :milestone, release, after review, 0d
```

The API task ends on October 8. `after api` starts Review at that boundary, and Review ends on October 13. The zero-duration Release appears as a diamond on October 13. A milestone with a nonzero duration sits halfway between its start and end, following Mermaid's convention.

## Schedule tasks

The text before `:` is the visible label. The fields after it contain optional flags, an optional task ID, a start, and an end or duration. IDs let other tasks refer to a task without repeating its dates.

| Task fields | Meaning |
|---|---|
| `api, 2026-10-01, 7d` | An explicit start and duration, with ID `api` |
| `review, after api, 5d` | Starts when `api` ends |
| `after api review, 2d` | Starts at the latest end of both dependencies |
| `2026-10-01, 2026-10-08` | Explicit start and end |
| `3d` | Starts at the previous task's end, including across sections |

`until taskId` uses another task's start as the end boundary. Missing IDs, dependency cycles and ends before starts produce source-located errors. They never substitute the current date.

The flags `done`, `active` and `crit` give task bars distinct theme roles. `milestone` draws a diamond; `vert` draws a vertical marker. Section headings group tasks. Durations accept `ms`, `s`, `m`, `h`, `d`, `w`, `M` and `y`; `M` means calendar months and `m` means minutes.

## Calendar and axis

`excludes weekends` extends duration-based tasks over excluded dates. Explicit start/end dates keep their stated boundaries. `includes YYYY-MM-DD` overrides an exclusion on that date. The [Gantt contract](/reference/specs/gantt/) lists supported formats, calendar rules, axis directives and configuration keys.

All scheduling uses UTC. Full dates remain independent of the machine's time zone and clock. Time-only and incomplete dates use the Unix epoch as a neutral calendar origin and produce an informational diagnostic. A first task without a start is an error. The clock-dependent today marker is omitted; `todayMarker off` states that choice in portable Mermaid source.

Task labels occupy a measured column beside the timeline. Axis labels use measured spacing. An explicit `tickInterval` preserves its requested interval and can increase the diagram's intrinsic width. When it would require more than 512 ticks, the axis uses an aligned multiple and reports the coarser cadence with `I039`; task dates stay unchanged. `<merlion-view>` provides pan and zoom when the chart is wider than its container. `topAxis` adds a top axis. `displayMode compact` shares a row only when both the bars and their labels fit.

## SVG and accessibility

The output contains SVG text and shapes with the same CSS tokens as other Merlion diagrams. It has a title and a generated text alternative listing sections, task dates and statuses. The Markdown plugin captions the figure with the SVG `<title>`: `accTitle`, then the Gantt `title`, then a front-matter title.

Gantt tasks carry schedule metadata for downstream tools; they have no task-details popover.

A roadmap usually ties each bar to the work behind it. `click … href` links a task, its bar and its label, to that URL:

```mermaid
gantt
  title Release links
  dateFormat YYYY-MM-DD
  todayMarker off
  section API
    Auth v2 :done, api_1, 2026-01-05, 12d
    Rate limits :active, api_2, 2026-01-19, 5d
    Launch :milestone, launch, 2026-01-26, 0d
  click api_1 href "https://example.com/demo/pull/42"
  click api_2,launch href "https://example.com/demo/issues/7"
```

The link is a plain `<a href>` in the SVG, so it needs no script and survives static export. Milestones and `vert` markers link the same way as spans, and several ids separated by commas share one URL. A URL that is not relative, `https`, `http` or `mailto` draws no link and reports `W013`, so a strict build fails on it; `click … call` reports `I031` and runs nothing. A schedule whose links are all accepted passes `merlion check --strict`. See the [Gantt contract](/reference/specs/gantt/) for the attributes and the [viewer guide](/guides/viewer/) for pan and zoom.

Mermaid's complete language reference is the [official Gantt documentation](https://mermaid.js.org/syntax/gantt.html). Unsupported source syntax produces a diagnostic instead of an alternate schedule.

## Keep a year in view while filtering

Use the same window and width for each render. The window includes its start and
excludes its end. Each row name groups tasks within its section. A task keeps
its own dates, label and link even when several milestones share the same day.

After initializing the WASM package, mount the inline SVG in a scrollable element.
Place a separate details panel beside it, for example
`<div id="schedule" style="overflow:auto;max-height:24rem"></div><p id="details" aria-live="polite"></p>`.

```js
import { render } from "@fractalboxdev/merlion-wasm";
import { attachGantt } from "@fractalboxdev/merlion-view/gantt";

const { svg } = render(`gantt
  axisFormat %b
  tickInterval 1month
  section Funding
  Deadline :milestone, apply, 2026-02-05, 0d
  Decision :milestone, decision, 2026-02-05, 0d
  Cohort :course, 2026-03-01, 90d
  click apply href "/records/programme"`, {
  width: 1200,
  ganttWindow: { start: Date.UTC(2026, 0, 1), end: Date.UTC(2027, 0, 1) },
  ganttRows: { apply: "Programme", decision: "Programme", course: "Programme" },
  ganttDetails: { apply: "Submit the application by noon UTC." },
});
if (svg) {
  const host = document.querySelector("#schedule");
  const drawing = new DOMParser().parseFromString(svg, "image/svg+xml").documentElement;
  host.replaceChildren(drawing);
  const dispose = attachGantt(drawing, document.querySelector("#details"));
  // Call dispose() before replacing the chart or unmounting the host.
}
```

Hover, tab to a mark or tap it to inspect its original UTC dates and plain text.
Choose **Open record** to follow its link. Enter or Space moves focus to that
action when available. Escape clears the selection. Row names stay at the left
and dates stay at the bottom as you scroll.

## Zoom and navigate a milestone timeline

[Try the interactive timeline](/examples/timeline/). Select a mark, then use
**+** to halve the visible date span or **−** to double it. **Month**,
**Quarter** and **Year** cover the corresponding UTC calendar period.
The arrows move one period at a time. **Reset** restores the initial window
while keeping your lane filters. Click a lane heading to collapse its rows.

Pass the complete schedule to `render` with `ganttRows` or `ganttDetails`.
Set the initial window on the viewer. A renderer-level `ganttWindow` would
omit tasks outside that window, making them unavailable when zooming out.

```js
import { attachTimeline } from "@fractalboxdev/merlion-view/timeline";

// Use the mounted SVG from render, before calling any other viewer.
const dispose = attachTimeline(document.querySelector("#schedule svg"), {
  window: { start: Date.UTC(2026, 0), end: Date.UTC(2027, 0) },
  titles: { Programme: "Funding programme" },
  marks: {
    apply: { kind: "Deadline", shape: "dot" },
    decision: { kind: "Decision", shape: "diamond" },
    course: { kind: "Cohort", shape: "bar" },
  },
});
// Call dispose() to restore the original SVG.
```

`titles` maps stable row keys to visible names. `marks` maps task IDs to
legend labels and shapes. Points accept `dot`, `diamond` or `square`.
Ranges accept `bar` or `outline`. To center on a supplied vertical marker
and dim past marks, pass its ID as `today`. The viewer never reads the clock.
