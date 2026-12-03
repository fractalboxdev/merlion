---
title: Sequence diagrams
description: "sequenceDiagram in Merlion: participants and actors, message arrows, activations, notes, fragments, autonumber, and the diagnostics that repair a broken source."
---

`sequenceDiagram` draws participants as columns in declaration order and messages as rows in source order. The geometry is fixed: there is no layer assignment, no crossing minimisation and no reordering step, so a source draws the same picture every time and a layout hint has nothing to change.

```mermaid
sequenceDiagram
    accTitle: Sign-in with a one-time code
    actor User
    participant App as Web app
    participant Auth as Auth service
    User->>+App: Submit email address
    loop Until the code expires
        User->>App: Enter the code
        App->>Auth: verify(code)
        alt Code matches
            Auth-->>App: session token
            App-->>-User: Signed in
        else Code is wrong
            Auth--xApp: 401 Unauthorized
        end
    end
```

Each gap between two columns widens until the messages and `over` notes between them fit. When the drawing is wider than the target width (720 px by default), the gaps shrink toward 8 px, then labels re-wrap in 20 px steps down to 120 px. A diagram that still does not fit keeps its full wrap width, and [`<merlion-view>`](/guides/viewer/) zooms it. Height is never fitted.

## Participants and actors

`participant X` and `actor X` declare a column, and declaration order is drawing order. A participant a message names before any declaration is declared at that point, with its id as its label. Declaring a participant by naming it is idiomatic, so it carries no diagnostic and no repair.

- `as <text>` sets the label and runs to the end of the line; `<br/>` breaks it.
- `@{ "type": "database", "alias": "Orders DB" }` after the id sets one of eight kinds — `participant`, `actor`, `boundary`, `control`, `entity`, `database`, `collections` or `queue` — and the label. An `as` alias wins over `alias`, and a `type` wins over the `actor` keyword. An actor draws a stick figure, `database` a cylinder, `collections` a stack of boxes and `queue` a horizontal cylinder; `boundary`, `control` and `entity` draw the plain head box.
- `create participant X` starts `X`'s head box at the next message sent to it. `destroy X` ends `X`'s lifeline with a ✕ at the next message that names it, as sender or receiver.
- `box <colour> <label> … end` draws one rectangle behind the participants declared inside it. The colour is a CSS named colour or an `rgb()`, `rgba()`, `hsl()` or `hsla()` call; without one, the box takes the theme's cluster tint. `transparent` lets a label that is itself a colour name through.

```mermaid
sequenceDiagram
    accTitle: A worker created for one job and destroyed when it exits
    participant Queue@{ "type": "queue" } as Job queue
    participant Results@{ "type": "database" }
    create participant Worker
    Queue->>Worker: spawn(job 31)
    Worker->>Results: write 1 200 rows
    destroy Worker
    Worker-->>Queue: exit 0
```

## Messages

A message is `<from><arrow><to>: <text>`. One dash draws a solid line and two dashes a dotted one.

| Solid / dotted | Draws at the receiver |
|---|---|
| `->` / `-->` | No head |
| `->>` / `-->>` | A filled arrowhead |
| `<<->>` / `<<-->>` | A filled arrowhead, and another at the sender |
| `-x` / `--x` | A cross |
| `-)` / `--)` | An async head: the filled head's outline, left open |
| `-\|\` / `--\|\`, `-\|/` / `--\|/` | Half of the arrowhead against a bar |
| `-\\` / `--\\`, `-//` / `--//` | A single barb |

`/|-`, `\|-`, `//-` and `\\-`, with one dash or two, draw the half heads and barbs at the sender. A message from a participant to itself draws as a bracket right of its lifeline. `()` beside the arrow, as in `A->>()B`, ends that side in a 4 px dot on the lifeline instead of at an activation bar. An empty text draws no label. Labels wrap at the wrap width; `:nowrap:` directly after a message's or note's colon keeps the label on one line, and `:wrap:` in the same place wraps it as an unmarked label wraps. A space before the keyword leaves it as text.

```mermaid
sequenceDiagram
    accTitle: Common arrow kinds between a client and a server
    Client->>Server: request
    Server-->>Client: response
    Client-)Server: fire and forget
    Server--xClient: connection reset
    Server->>Server: rotate the session key
    Client->>()Server: central connection
```

## Activations

`+` after the arrow opens an activation on the receiver, and `-` closes the innermost open activation on the sender, as `User->>+App` and `App-->>-User` do in the first example. `activate X` and `deactivate X` do the same as statements of their own. Activations stack: each nested bar sits 5 px right of the one it opens inside, and a message attaches to the innermost open bar. A `deactivate` or `-` with nothing open is dropped with `W023`. An activation still open at the end closes at the last row, also with `W023`.

## Notes

`Note left of X`, `Note right of X`, `Note over X` and `Note over X,Y` take `: <text>` on the same line; `<br/>` breaks the text.

```mermaid
sequenceDiagram
    accTitle: A rate limiter with notes beside and across the participants
    Client->>Limiter: GET /search
    Note right of Limiter: 100 requests per minute<br/>per API key
    Limiter->>API: forward
    Note over Client,API: Every request passes the limiter
    API-->>Client: 200 OK
    Note left of Client: Retries back off on 429
```

## Fragments

`loop`, `alt` … `else`, `opt`, `par` … `and`, `par_over` … `and`, `critical` … `option`, `break` and `rect` each open a fragment that `end` closes. `else`, `and` and `option` start the next section of the innermost open fragment. The label after the opening keyword heads the fragment; the label after `else`, `and` or `option` heads its section. A fragment box spans the columns its items touch, carries its kind in a tab at the top-left corner and divides its sections with dashed lines. Fragments nest up to 64 deep; deeper input is `E010`. `rect` takes the colour forms a `box` takes. Without a colour, it draws the theme's cluster tint and the rest of the line is its label. A hex colour is unavailable, because `#` opens a comment.

```mermaid
sequenceDiagram
    accTitle: A card payment drawn with four kinds of fragment
    rect the capture window
        critical Reserve the funds
            Shop->>Payments: authorise(49.00 EUR)
        option Authorisation times out
            Payments--xShop: 504 Gateway Timeout
        end
        par Record the charge
            Payments->>Ledger: insert(charge 7731)
        and Notify the shop
            Payments-)Shop: webhook(charge.succeeded)
        end
    end
    break Card reported stolen
        Payments-->>Shop: 402 Payment Required
    end
```

## Autonumber

`autonumber`, `autonumber <start>`, `autonumber <start> <step>` and `autonumber off`; `start` and `step` take up to two decimals. One setting applies to the whole diagram: the last `autonumber` statement numbers every message, and `off` removes every badge. Message `n`, counted from 0 in source order, shows `start + n × step`.

```mermaid
sequenceDiagram
    accTitle: A token refresh numbered from 10 in steps of 10
    autonumber 10 10
    Client->>Auth: POST /token (refresh_token)
    Auth-->>Client: access_token, expires_in=3600
    Client->>Auth: GET /userinfo
    Auth-->>Client: 200 OK
```

## Accessibility and comments

`accTitle: …`, `accDescr: …`, `accDescr { … }` and `title <text>` behave as in flowcharts. The SVG's `<desc>` carries the diagram as text unless `accDescr` replaces it: the participants, then each message with its number, indented under a heading per fragment and section. The autonumber example reads:

```
Sequence diagram. 2 participants, 4 messages.
Participants: Client, Auth.
10. Client → Auth: POST /token (refresh_token)
20. Auth --> Client: access_token, expires_in=3600
30. Client → Auth: GET /userinfo
40. Auth --> Client: 200 OK
```

`%%` starts a comment on a line of its own; `#` starts one in the rest of a `participant`, alias or fragment-header line. A `;` ends a statement, and `#59;` writes a literal semicolon.

## Theming and tones

Sequence diagrams add no token: head boxes and activation bars take the node tokens, messages `--merlion-edge`, lifelines `--merlion-line`, notes `--merlion-surface` and `--merlion-border`, and fragments and boxes the cluster tokens ([Theming](/guides/theming/)). A `rect` or `box` colour is a literal that ignores the theme, so it emits `I030`. The grammar has no `classDef`, `class` or `:::`, so the only roles are the automatic tones. `actor` takes `accent`; `database`, `collections` and `queue` take `store`; `loop` takes `series-1`, `par` and `par_over` `series-2`, `alt` `warn`, `opt` `muted`, and `critical` and `break` `danger`. `--no-auto-tone` and `autoTone: false` turn them off.

## Interaction

Inside `<merlion-view>`, tapping a participant lights its lifeline, head and foot boxes, activation bars and every message it sends or receives; tapping a message lights it and both participants. Tapping a fragment's title pins the messages in its rows and the participants they name, and a box's title pins its participants and the messages between them; neither collapses. The keyboard walks the participants in declaration order, then the messages in the order the text alternative numbers them ([The viewer](/guides/viewer/)).

## Differences from mermaid

- `link`, `links`, `properties` and `details` drive a popup menu built by page JavaScript. The SVG carries no script, so Merlion drops them with `W021`.
- mermaid overlaps the sections of a `par_over`; Merlion stacks them in one box.
- `theme`, `themeVariables` and `look` are ignored with `I011`: themes are CSS custom properties.

## Diagnostics

Codes shared with flowcharts keep their meaning ([Diagnostics](/guides/diagnostics/)). These are the sequence grammar's own:

| Code | Severity | Meaning |
|---|---|---|
| `W021` | Warning | `link`, `links`, `properties` or `details`, dropped |
| `W022` | Warning | An `@{…}` key other than `type` or `alias`, a non-string value, or a `type` outside the eight kinds; the participant draws plain |
| `W023` | Warning | A `deactivate` or `-` with nothing open (dropped), or an activation open at the end (closed at the last row) |
| `R009` | Repair | A fragment or `box` with no `end`; closed at end of input |
| `R010` | Repair | `else`, `and` or `option` with no open fragment; the keyword is dropped |
| `R011` | Repair | `end` with no open fragment or box; dropped |
| `R012` | Repair | `destroy X` with no later message naming `X`; dropped, and the lifeline runs to the last row |
| `R013` | Repair | A message with no `:` before its text; the `:` is inserted after the receiver |

Every repair carries a fix, so `merlion check <file> --fix` edits the source into one that parses without it. A source with missing colons and an unclosed fragment still draws, with `R013` on lines 3 and 5 and `R009` on the `loop`:

```mermaid
sequenceDiagram
    accTitle: A source with missing colons and an open loop, drawn through the repairs
    Scheduler->>Worker lease(job 91)
    loop until the lease expires
        Worker->>Scheduler heartbeat(job 91)
    Worker-->>Scheduler: done(job 91)
```

A diagram holds up to 2,000 participants, and up to 4,000 messages, notes, fragments and activation statements together; past either limit the render fails with `E004`. A label over 4,096 bytes is truncated with `W012`. Every sequence fixture of the core's test suite renders in the [gallery](/gallery/sequence-diagrams/), the LLM-style repairs included. The geometry, constants and SVG contract are in [sequence.md](/reference/specs/sequence/).
