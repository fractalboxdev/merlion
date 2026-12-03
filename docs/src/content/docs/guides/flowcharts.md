---
title: Flowcharts
description: "flowchart and graph in Merlion: direction, node shapes, edges and their lengths, subgraphs, classDef and roles, accessible titles, and where Merlion's drawing differs from mermaid's."
---

`flowchart` and `graph` both open a flowchart. They parse to the same model and draw the same diagram. Merlion reads the syntax mermaid 12.0.0 documents and draws the same nodes, edges, labels and clusters; the positions are its own.

```mermaid
flowchart TD
    accTitle: A pull request from push to merge
    push([Push]) --> ci[Run CI]
    ci --> green{Checks pass?}
    green -->|yes| review[Request review]
    green -->|no| fix[Fix the build]
    fix --> push
    review --> merged(((Merged)))
```

A flowchart runs through the layered engine: [cycle removal](/how-it-works/layout/cycle-removal/) finds each loop's header from the control flow, so `fix --> push` is the one edge drawn against the direction, and [layer assignment](/how-it-works/layout/layer-assignment/) places every node below everything that must happen before it.

## Header and direction

The header word takes a direction: `TB` or `TD` (top to bottom, the default when none is given), `BT`, `LR` or `RL`. A statement ends at a newline or a `;`, and `%%` starts a comment that runs to the end of the line.

The source direction is the first one Merlion tries. When that drawing is wider than its container (720 px by default), the other orientation is tried before the layout wraps or splits it; `--direction source` on the CLI keeps the source direction ([Container fit](/how-it-works/layout/container-fit/)).

## Nodes and shapes

An id alone declares a node labelled with its id. Brackets after the id set the label and the shape; later mentions need only the id.

| Source | Shape | Source | Shape |
|---|---|---|---|
| `id[…]` | Rectangle | `id[(…)]` | Cylinder |
| `id(…)` | Rounded rectangle | `id((…))` | Circle |
| `id([…])` | Stadium | `id(((…)))` | Double circle |
| `id[[…]]` | Subroutine | `id>…]` | Asymmetric |
| `id{…}` | Rhombus | `id{{…}}` | Hexagon |
| `id[/…/]` | Lean right | `id[\…\]` | Lean left |
| `id[/…\]` | Trapezoid | `id[\…/]` | Inverted trapezoid |

`id@{ shape: <name>, label: "<text>" }` selects one of mermaid 12's expanded shapes. Most draw their own outline; the small symbol shapes (`sm-circ`, `f-circ`, `fork`, `bolt`, …) draw at a fixed size without their label. `bang`, `cloud`, `folder`, `bucket`, `console`, `browser`, `person` and any unknown name draw as a rectangle with `W015`, and any key other than `shape` and `label` is ignored with `W015`.

```mermaid
flowchart TB
    accTitle: An invoice import with one shape per kind of step
    inbox@{ shape: docs, label: "Invoices" } --> parse[[Parse the PDF]]
    parse --> match{Totals match?}
    match -->|yes| ledger[(Ledger)]
    match -->|no| review[/Manual review/]
    review --> ledger
```

A label holding `()`, `[]`, `{}` or `:` goes in quotes: `id["Retry (3 times)"]`. Unquoted, the parser quotes it and records `R001`. Mermaid's entity codes write a character a label cannot hold as itself: `#quot;` for `"`, `#35;` for `#`. Markdown, `<br>` line breaks and title + detail labels are covered in [Labels and titles](/guides/labels/).

A node that appears only as a bare edge endpoint, never with brackets and never alone on a line, is declared with its id as the label and recorded as `R005`, because a misspelt id looks exactly like that. Give every node its brackets once and a source carries no `R005`.

## Edges

| Link | Draws |
|---|---|
| `-->` | A solid line with an arrowhead |
| `---` | A solid line with no arrowhead |
| `-.->`, `-.-` | A dotted line, with or without an arrowhead |
| `==>`, `===` | A thick line, twice the stroke width |
| `--o`, `--x` | A circle or a cross at the target |
| `<-->`, `o--o`, `x--x` | A marker at both ends |
| `~~~` | No line; the edge still places its nodes in layers |

A label goes between pipes after the link, `a -->|label| b`, or inside it: `a -- label --> b`, `a == label ==> b`, `a -. label .-> b`. `a --> b --> c` draws two edges. `a & b --> c & d` draws one edge from each node on the left to each node on the right, four in all.

Each extra `-`, `=`, `.` or `~` asks for one more layer between the two nodes: `-->` spans at least one layer, `--->` and `-..->` at least two. Layer assignment honours the length, so a longer link pushes its target further down.

```mermaid
flowchart TB
    accTitle: Edge kinds, labels and a longer link
    req[Request] --> auth{Signed in?}
    auth -->|yes| api[Call the API]
    auth -. no .-> login[Show the sign-in page]
    login --> auth
    api ==> cache[(Response cache)]
    api -- times out ----> retry[Queue a retry]
    cache & retry --> done([Respond])
```

`a e1@--> b` gives the edge the id `e1`, so `class e1 failure` can give it a role. An id names one edge; on a second edge it is dropped with `R008`.

A label that only repeats its endpoints, such as `idle -->|to on hold| on_hold`, carries no information and draws with `W026`. Name the event that causes the step, or leave the label out.

## Subgraphs

`subgraph <id> [<title>]` opens a cluster and `end` closes it. `subgraph <id>` alone uses the id as the title. `subgraph "<title>"`, or a title of several words without brackets, gets a generated id. A `subgraph` with no `end` is closed at the end of input with `R002`, and nesting deeper than 64 is `E010`.

A node belongs to the first subgraph that mentions it; a nested subgraph that mentions it while its parent is still open takes it from the parent. A subgraph named inside another nests there, even when it is declared later. An edge whose endpoint is a subgraph id connects to that subgraph and is drawn to its first member node; an edge between a subgraph and one of its own members is dropped, as mermaid drops it.

```mermaid
flowchart TB
    accTitle: A web tier and a data tier, one region nested in the data tier
    user((User)) --> web
    subgraph web [Web tier]
        lb[Load balancer] --> app[App server]
    end
    subgraph data [Data tier]
        subgraph primary [Primary region]
            db[(Postgres)]
        end
        replica[(Read replica)]
    end
    app --> db
    db -. replication .-> replica
```

`direction LR` inside a subgraph is recorded on the subgraph; the diagram's direction still decides the drawing. The statement also keeps that subgraph from being drawn as a [ring](/guides/rings/).

## Styles and roles

`classDef critical fill:#ffeef0,stroke:#cf222e` names a style; `class db,cache critical` and `db:::critical` apply it. `style lb stroke-dasharray:4 4` styles one node, and `style` or `class` on a subgraph id styles the cluster's box and title only. `linkStyle 0,2 stroke:#cf222e` styles edges by index, counted from 0 in source order, and `linkStyle default` styles every edge; an index past the last edge is `W010`.

Each property is read into a typed value: `fill`, `stroke`, `color`, `stroke-width`, `stroke-dasharray`, `opacity`, `fill-opacity`, `stroke-opacity`, `font-weight` and `font-style`. Any other property, or a value outside its grammar, is dropped with `W010`. A colour written in the source ignores the theme and is reported with `I030`.

A class name given with `class` or `:::` is a role whether or not a `classDef` defines it. Seventeen roles are styled with no stylesheet: `accent`, `ok`, `warn`, `danger`, `muted` and `store` on nodes, `failure` and `async` on edges, `group` and `series-1` … `series-8` on clusters. A stylesheet colours any other role in every theme ([Roles and stylesheets](/guides/roles-and-stylesheets/)).

```mermaid
flowchart TB
    accTitle: A release gate with written roles, an edge role and a classDef
    classDef manual stroke-dasharray:4 4
    build[Build the image] --> scan{Vulnerabilities?}
    scan -->|none| deploy[Deploy]:::accent
    scan e1@-->|critical| block[Block the release]
    approve[Manual approval]:::manual --> deploy
    deploy --> live([Live])
    class block danger
    class e1 failure
```

With no role written, decisions (`{…}`, `{{…}}`) take `warn`, stores (`[(…)]`) take `store`, terminals (`([…])`, `((…))`, `(((…)))`) take `ok`, and each top-level subgraph takes the next series tone. Any `class`, `:::` or `style` on an element replaces its automatic tone, and `--no-auto-tone` turns the tones off.

## Links

`click <id> href "<url>"` wraps the node in a link, with an optional quoted tooltip and `_blank` to open it in a separate tab. Only relative, `https`, `http` and `mailto` URLs are kept; any other is dropped with `W013`. `click <id> <callback>` and `call` are dropped with `I031`, because the SVG never calls page JavaScript.

## Accessible title and description

`accTitle: <text>` sets the SVG's `<title>`; `accDescr: <text>` on one line, or `accDescr { … }` over several, sets its `<desc>`. Without them, `<title>` is the front-matter `title` or "Flowchart diagram", and `<desc>` is a generated outline of the graph ([Labels and titles](/guides/labels/#accessible-title-and-description)).

## Where Merlion differs from mermaid

**Repairs.** Merlion repairs the mistakes people and LLMs make most, records each repair with its fix and draws the diagram: brackets or `:` in an unquoted label (`R001`), a missing `end` (`R002`), typographic quotes (`R003`), `end`, `graph` or `subgraph` as a node id (`R004`) and a Markdown fence left in the source (`R006`). `R005` records an undeclared node, which mermaid also accepts, because it often hides a typo. `merlion check --fix` writes every fix back to the file, and `--strict` turns every repair into an error ([Diagnostics](/guides/diagnostics/)).

```mermaid
flowchart TD
    accTitle: A source with LLM-style mistakes, drawn through the repairs
    req[“Incoming request”] --> parse[Parse the body (JSON)]
    parse --> ok{Valid: yes?}
    ok -->|no| end
    subgraph Workers
        ok -->|yes| queue[(Job queue)]
```

```
$ merlion check llm-mistakes.mmd
llm-mistakes.mmd:3:9: repair R003 typographic quote used as a string delimiter; read as `"`
llm-mistakes.mmd:3:26: repair R003 typographic quote used as a string delimiter; read as `"`
llm-mistakes.mmd:3:39: repair R001 unquoted label contains `()`, `[]`, `{}` or `:`; quoted
llm-mistakes.mmd:4:18: repair R001 unquoted label contains `()`, `[]`, `{}` or `:`; quoted
llm-mistakes.mmd:5:16: repair R004 `end` is a reserved word; node renamed to `end_`
llm-mistakes.mmd:6:5: repair R002 subgraph `Workers` has no matching `end`; closed at end of input
```

**Stable layout.** Every SVG records its layer order in `data-merlion-layout`. Rendered with the previous SVG as a hint, an edited source keeps surviving nodes in their order, each within 2 positions of where it was, so an edit moves only the part of the drawing it touched. The CLI reuses an existing output file as the hint ([Stable layout](/guides/stable-layout/)).

**Rings.** A subgraph whose 3 to 16 nodes are joined by exactly one directed cycle, or a connected group of 3 to 16 nodes outside every subgraph that is exactly one cycle, is drawn as a ring instead of in layers. `merlion.rings: false` in front matter or `%%{init}%%` keeps every cycle in layers ([Rings](/guides/rings/)).

**Themes.** `theme`, `themeVariables` and `look` are ignored with `I011`: colours come from CSS custom properties, so one SVG follows the page's light and dark themes ([Theming](/guides/theming/)).

## Limits and further reading

A flowchart holds at most 2,000 nodes and 4,000 edges (`E004`). A label over 4,096 bytes is truncated with `W012`, and an element keeps at most 32 classes (`W020`).

Every flowchart fixture of the core's test suite renders in the [gallery](/gallery/fixtures/). How the drawing is built, phase by phase: [cycle removal](/how-it-works/layout/cycle-removal/), [layer assignment](/how-it-works/layout/layer-assignment/), [crossing minimisation](/how-it-works/layout/crossing-minimisation/), [coordinate assignment](/how-it-works/layout/coordinate-assignment/), [container fit](/how-it-works/layout/container-fit/) and [edge routing](/how-it-works/layout/edge-routing/).
