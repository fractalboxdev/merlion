//! Layer-map acceptance through the public core API (specs/layer-map.md#validation).

mod svg_support;

use std::collections::BTreeMap;

use merlion_render::layer_map::layout::{self, Fit, LayerMapGeometry, CARD_MIN, COLUMN_GAP};
use merlion_render::layer_map::spec::{self, Spec};
use merlion_render::stylesheet::{compile, StylesheetLimits};
use merlion_render::{
    check_layer_map, render_layer_map, Diagnostics, RenderError, RenderOptions, Severity,
};
use svg_support::{assert_safe, assert_well_formed};

const FIXTURES: [(&str, &str); 2] = [
    ("platform", include_str!("fixtures/layer-map/platform.json")),
    ("minimal", include_str!("fixtures/layer-map/minimal.json")),
];
const PLATFORM: &str = FIXTURES[0].1;

fn strict() -> RenderOptions {
    RenderOptions {
        strict: true,
        ..Default::default()
    }
}

fn at(width: f64) -> RenderOptions {
    RenderOptions {
        target_width: width,
        ..strict()
    }
}

fn read(src: &str) -> Spec {
    let mut d = Diagnostics::new(true);
    spec::read(src, 64, &mut d).unwrap_or_else(|e| panic!("{e:?}: {:?}", d.items))
}

fn geometry(src: &str, opts: &RenderOptions) -> LayerMapGeometry {
    let mut d = Diagnostics::new(true);
    layout::layout(&read(src), opts, &mut d)
}

fn svg(src: &str, opts: &RenderOptions) -> String {
    let out = render_layer_map(src, opts);
    assert_eq!(out.error, None, "{:?}", out.diagnostics);
    out.svg.expect("svg")
}

/// Every `data-merlion-id` in document order.
fn ids(markup: &str) -> Vec<String> {
    let key = "data-merlion-id=\"";
    markup
        .match_indices(key)
        .map(|(i, _)| {
            let rest = &markup[i + key.len()..];
            rest[..rest.find('"').unwrap()].to_string()
        })
        .collect()
}

/// Zone, row and card ids in authored order: each zone, then each row followed by
/// its cards.
fn authored_ids(spec: &Spec) -> Vec<String> {
    let mut out = Vec::new();
    for (z, _) in spec.all_zones() {
        out.push(z.id.clone());
        for r in &z.rows {
            out.push(r.id.clone());
            out.extend(r.cells.iter().flatten().map(|c| c.id.clone()));
        }
    }
    out
}

/// Writes every fixture's SVG to `$MERLION_LAYER_MAP_OUT` for visual review.
#[test]
fn fixtures_render_strictly() {
    let out_dir = std::env::var_os("MERLION_LAYER_MAP_OUT");
    for (name, src) in FIXTURES {
        for width in [960.0, 720.0, 600.0, 360.0] {
            let opts = RenderOptions {
                id_prefix: Some("lm".into()),
                ..at(width)
            };
            let svg = svg(src, &opts);
            assert!(
                svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""),
                "{name}"
            );
            assert!(
                svg.contains("class=\"merlion merlion-layer-map\""),
                "{name}"
            );
            assert!(svg.contains("data-merlion-layer-map=\"1\""), "{name}");
            assert!(svg.contains("role=\"img\""), "{name}");
            assert!(
                !svg.contains("class=\"merlion-edge"),
                "{name}: a layer map draws no edge"
            );
            assert!(!svg.contains("merlion-chart"), "{name}");
            assert_well_formed(&svg);
            assert_safe(&svg, "lm");
            if let Some(dir) = &out_dir {
                let path = std::path::Path::new(dir).join(format!("{name}-{width}.svg"));
                std::fs::write(path, &svg).unwrap();
            }
        }
        assert!(
            check_layer_map(src, true)
                .iter()
                .all(|d| d.severity != Severity::Error),
            "{name}"
        );
    }
}

#[test]
fn renders_are_byte_identical() {
    for (name, src) in FIXTURES {
        let a = render_layer_map(src, &RenderOptions::default());
        let b = render_layer_map(src, &RenderOptions::default());
        assert_eq!(a.svg, b.svg, "{name}");
        assert_eq!(a.outline, b.outline, "{name}");
    }
}

/// Zones keep their authored order, rows stack in order, and a column has one x in every
/// row of every zone of its area, at a desktop width and at narrow ones.
#[test]
fn authored_order_and_column_alignment_hold_at_every_width() {
    let spec = read(PLATFORM);
    for (width, fit) in [
        (960.0, Fit::Beside),
        (720.0, Fit::Beside),
        (600.0, Fit::Below),
        (360.0, Fit::Stacked),
    ] {
        let g = geometry(PLATFORM, &at(width));
        assert_eq!(g.fit, fit, "{width}");
        assert!(g.width <= width, "{width}: {} fits the target", g.width);
        let (main, side): (Vec<_>, Vec<_>) = g.zones.iter().partition(|z| !z.adjacent);
        assert_eq!(main.len(), spec.zones.len());
        assert_eq!(side.len(), spec.adjacent.len());
        for pair in main.windows(2) {
            assert!(
                pair[1].y >= pair[0].y + pair[0].h,
                "{width}: main zones stack in order"
            );
            assert_eq!(pair[0].x, pair[1].x);
            assert_eq!(pair[0].w, pair[1].w, "{width}: one grid for the main map");
        }
        let main_bottom = main.last().map(|z| z.y + z.h).unwrap();
        let main_right = main[0].x + main[0].w;
        for z in &side {
            match fit {
                Fit::Beside => assert!(z.x > main_right && z.y == main[0].y, "{width}"),
                Fit::Below | Fit::Stacked => {
                    assert!(z.y > main_bottom && z.x == main[0].x, "{width}")
                }
            }
        }
        // One x per (area, column); columns run left to right; every card is one width.
        let mut columns: BTreeMap<(bool, usize), f64> = BTreeMap::new();
        for z in &g.zones {
            let mut last_bottom = z.title.cy;
            for row in &z.rows {
                let top = row.cards[0].y;
                assert!(top > last_bottom, "{width}: rows stack in order");
                for pair in row.cards.windows(2) {
                    assert!(pair[0].column < pair[1].column);
                    assert!(pair[1].x > pair[0].x);
                }
                for c in &row.cards {
                    assert_eq!(c.y, top, "{width}: a row's cards share a top");
                    assert_eq!(c.w, g.card_width, "{width}");
                    let x = *columns.entry((z.adjacent, c.column)).or_insert(c.x);
                    assert_eq!(c.x, x, "{width}: column {} aligns", c.column);
                }
                last_bottom = top + row.cards[0].h;
            }
        }
        for ((side, col), x) in &columns {
            if let Some(next) = columns.get(&(*side, col + 1)) {
                assert_eq!(*next - x, g.card_width + COLUMN_GAP, "{width}");
            }
        }
        // The drawing keeps the same order: every id, in document order, as authored.
        let out = svg(PLATFORM, &at(width));
        assert_eq!(ids(&out), authored_ids(&spec), "{width}");
        assert!(out.contains(&format!("data-merlion-fit=\"{}\"", fit.as_str())));
    }
}

/// An empty cell keeps its column: the next card stays in its own column.
#[test]
fn null_cells_leave_their_column_empty() {
    let g = geometry(PLATFORM, &at(960.0));
    let data = &g.zones[1].rows[2];
    assert_eq!(
        data.cards.iter().map(|c| c.column).collect::<Vec<_>>(),
        vec![0, 2]
    );
    let services = &g.zones[1].rows[1];
    assert_eq!(data.cards[1].x, services.cards[2].x);
}

/// Past the minimum card width the drawing grows wider than the target instead of
/// moving a card out of its column.
#[test]
fn a_narrow_target_keeps_the_minimum_card_width() {
    let cards: Vec<String> = (0..6)
        .map(|i| format!(r#"{{"id":"c{i}","label":"Card {i}"}}"#))
        .collect();
    let src = format!(
        r#"{{"layerMap":1,"title":"t","zones":[{{"id":"z","title":"Zone","rows":[{{"id":"r","title":"Row","cards":[{}]}}]}}]}}"#,
        cards.join(",")
    );
    let g = geometry(&src, &at(240.0));
    assert_eq!(g.fit, Fit::Stacked);
    assert_eq!(g.card_width, CARD_MIN);
    assert!(g.width > 240.0);
    let row = &g.zones[0].rows[0];
    assert!(
        row.title.as_ref().unwrap().cy < row.cards[0].y,
        "title above the cards"
    );
    // A target below the minimum lays out as the minimum.
    assert_eq!(geometry(&src, &at(10.0)), geometry(&src, &at(240.0)));
}

/// A word that a card at the comfortable width would break moves the adjacent zones
/// below the map first.
#[test]
fn a_long_word_moves_adjacent_zones_below_before_it_breaks() {
    let long = PLATFORM.replace("\"Docs site\"", "\"Documentation\"");
    assert_eq!(geometry(PLATFORM, &at(720.0)).fit, Fit::Beside);
    assert_eq!(geometry(&long, &at(720.0)).fit, Fit::Below);
}

#[test]
fn outline_lists_every_card_in_authored_order() {
    let out = render_layer_map(FIXTURES[1].1, &strict());
    let outline = out.outline.unwrap();
    assert_eq!(
        outline,
        "Layer map. Release stages by team. 1 zone, 2 rows, 5 cards.\n\
         Release: Build\n\
         Release: Verify\n\
         Release: Ship\n\
         Release / Owner: Platform team\n\
         Release / Owner: Release team On call during the window"
    );
    let svg = out.svg.unwrap();
    assert!(svg.contains(&format!("-desc\">{}</desc>", outline)));
    assert!(svg.contains(">Release stages by team</title>"));
    let platform = render_layer_map(PLATFORM, &strict()).outline.unwrap();
    let lines: Vec<&str> = platform.lines().collect();
    assert_eq!(
        lines[0],
        "Layer map. How the product organisation is layered. 4 zones, 8 rows, 19 cards."
    );
    assert!(lines[1].starts_with("Each zone is a boundary"));
    assert_eq!(lines[2], "Beside the map: External systems.");
    assert_eq!(
        lines[3],
        "Commercial context / Segments: Enterprise Annual contracts, procurement review"
    );
    assert_eq!(
        *lines.last().unwrap(),
        "External systems / Identity: Customer identity providers"
    );
}

/// The lines of the label of the card group with `id`, as the viewer rebuilds its name:
/// joined by a space, or by nothing after a `data-merlion-join` mark.
fn card_name(markup: &str, id: &str) -> String {
    let start = markup
        .find(&format!("data-merlion-id=\"{id}\""))
        .expect("card");
    let group = &markup[start..start + markup[start..].find("</g>").unwrap()];
    let mut name = String::new();
    for (i, piece) in group.split("<tspan ").skip(1).enumerate() {
        let (attrs, rest) = piece.split_once('>').unwrap();
        let text = &rest[..rest.find('<').unwrap()];
        if i > 0 && !attrs.contains("data-merlion-join=\"true\"") {
            name.push(' ');
        }
        name.push_str(text);
    }
    name
}

/// A word broken at the wrap width carries a join mark, so the name the viewer rebuilds
/// from the drawing is the outline's text and the keyboard walk finds each card's line.
#[test]
fn broken_words_carry_join_marks_and_read_back_as_written() {
    let src = r#"{"layerMap":1,"title":"t","zones":[{"id":"z","title":"Zone","rows":[
        {"id":"r","cards":[
          {"id":"a","label":"Interoperability layer","detail":"Bidirectionally synchronised"},
          {"id":"b","label":"B"},{"id":"c","label":"C"},{"id":"d","label":"D"}]}]}]}"#;
    let out = render_layer_map(src, &at(240.0));
    let svg = out.svg.unwrap();
    assert!(svg.contains("data-merlion-join=\"true\""));
    assert_eq!(
        card_name(&svg, "a"),
        "Interoperability layer Bidirectionally synchronised"
    );
    assert!(out
        .outline
        .unwrap()
        .lines()
        .any(|l| l == "Zone: Interoperability layer Bidirectionally synchronised"));
    // Wide enough to hold every word: no marks.
    assert!(!svg_of(src, 960.0).contains("data-merlion-join"));
}

fn svg_of(src: &str, width: f64) -> String {
    svg(src, &at(width))
}

/// Text is plain: Markdown and `<br>` are drawn as written, whitespace collapses, and
/// bidirectional formatting characters are stripped with `W014`.
#[test]
fn text_is_plain_and_cleaned() {
    let src = r#"{"layerMap":1,"title":"t","zones":[{"id":"z","title":"Zone","rows":[
        {"id":"r","cards":[{"id":"a","label":"  **Bold**\n<br>  x\t"}]}]}]}"#;
    let out = render_layer_map(src, &strict());
    let svg = out.svg.unwrap();
    assert!(svg.contains(">**Bold** &lt;br&gt; x</tspan>"), "{svg}");
    assert!(!svg.contains("merlion-b\" font-weight=\"600\">Bold"));
    assert!(out.outline.unwrap().ends_with("Zone: **Bold** <br> x"));

    let bidi = r#"{"layerMap":1,"title":"t","zones":[{"id":"z","title":"Zone","rows":[
        {"id":"r","cards":[{"id":"a","label":"a\u202Eb"}]}]}]}"#;
    let lax = render_layer_map(bidi, &RenderOptions::default());
    assert!(lax.svg.unwrap().contains(">ab</tspan>"));
    assert!(lax.diagnostics.iter().any(|d| d.code == "W014"));
    let strict = render_layer_map(bidi, &strict());
    assert!(strict.svg.is_none());
    assert!(strict
        .diagnostics
        .iter()
        .any(|d| d.code == "W014" && d.severity == Severity::Error));
}

#[test]
fn spec_errors_name_their_json_path_and_position() {
    let cases = [
        (
            include_str!("fixtures/layer-map/invalid/unknown-member.json"),
            "E021",
            "`/zones/0/rows/0/cards/0/colour`",
            (9, 69),
        ),
        (
            include_str!("fixtures/layer-map/invalid/duplicate-id.json"),
            "E025",
            "`/zones/0/rows/0/cards/1/id`",
            (9, 69),
        ),
        (
            include_str!("fixtures/layer-map/invalid/empty-zone.json"),
            "E021",
            "`/zones/1/rows`",
            (9, 15),
        ),
        (
            include_str!("fixtures/layer-map/invalid/empty-row.json"),
            "E021",
            "`/zones/0/rows/0/cards`",
            (9, 31),
        ),
        (
            include_str!("fixtures/layer-map/invalid/bad-json.json"),
            "E020",
            "invalid JSON",
            (4, 13),
        ),
        (
            include_str!("fixtures/layer-map/invalid/bad-id.json"),
            "E021",
            "`/zones/0/rows/0/cards/0/id`",
            (8, 47),
        ),
        (
            include_str!("fixtures/layer-map/invalid/bad-role.json"),
            "E021",
            "`/zones/0/role`",
            (8, 15),
        ),
        (
            include_str!("fixtures/layer-map/invalid/missing-label.json"),
            "E021",
            "`/zones/0/rows/0/cards/0`",
            (8, 39),
        ),
        (
            include_str!("fixtures/layer-map/invalid/wrong-version.json"),
            "E021",
            "`/layerMap`",
            (3, 15),
        ),
    ];
    for (src, code, path, (line, column)) in cases {
        let errors: Vec<_> = check_layer_map(src, true)
            .into_iter()
            .filter(|d| d.severity == Severity::Error)
            .collect();
        assert_eq!(errors.len(), 1, "{path}: {errors:?}");
        assert_eq!(errors[0].code, code, "{path}");
        assert!(errors[0].message.starts_with(path), "{}", errors[0].message);
        assert_eq!(
            (errors[0].span.line, errors[0].span.column),
            (line, column),
            "{path}"
        );
        let out = render_layer_map(src, &strict());
        assert!(out.svg.is_none(), "{path}");
        assert_eq!(out.error, Some(RenderError::Parse), "{path}");
        assert_eq!(out.diagnostics[0].code, code, "{path}");
    }
    let dup = check_layer_map(
        include_str!("fixtures/layer-map/invalid/duplicate-id.json"),
        false,
    );
    assert!(dup[0].message.ends_with("is already used at `/zones/0/id`"));
}

fn zone_json(id: &str, rows: usize, cards: usize, prefix: &str) -> String {
    let rows: Vec<String> = (0..rows)
        .map(|r| {
            let cs: Vec<String> = (0..cards)
                .map(|c| format!(r#"{{"id":"{prefix}{r}-{c}","label":"C"}}"#))
                .collect();
            format!(r#"{{"id":"{prefix}r{r}","cards":[{}]}}"#, cs.join(","))
        })
        .collect();
    format!(
        r#"{{"id":"{id}","title":"Zone","rows":[{}]}}"#,
        rows.join(",")
    )
}

fn map_json(zones: &[String]) -> String {
    format!(
        r#"{{"layerMap":1,"title":"t","zones":[{}]}}"#,
        zones.join(",")
    )
}

fn first_error(src: &str) -> (String, String) {
    let d = check_layer_map(src, true);
    let e = d.iter().find(|d| d.severity == Severity::Error).unwrap();
    (e.code.to_string(), e.message.clone())
}

#[test]
fn limits_are_enforced() {
    let many_zones: Vec<String> = (0..33)
        .map(|i| zone_json(&format!("z{i}"), 1, 1, &format!("z{i}c")))
        .collect();
    assert_eq!(
        first_error(&map_json(&many_zones)),
        ("E021".into(), "`/zones`: more than 32 zones".into())
    );
    assert_eq!(
        first_error(&map_json(&[zone_json("z", 65, 1, "c")])),
        ("E021".into(), "`/zones/0/rows`: more than 64 rows".into())
    );
    assert_eq!(
        first_error(&map_json(&[zone_json("z", 1, 33, "c")])),
        (
            "E021".into(),
            "`/zones/0/rows/0/cards`: more than 32 cards".into()
        )
    );
    let long = format!(
        r#"{{"layerMap":1,"title":"t","zones":[{{"id":"z","title":"{}","rows":[{{"id":"r","cards":[{{"id":"a","label":"A"}}]}}]}}]}}"#,
        "x".repeat(81)
    );
    assert_eq!(
        first_error(&long),
        (
            "E021".into(),
            "`/zones/0/title`: longer than 80 characters".into()
        )
    );

    // 63 rows of 32 cards: the 2,001st card fails with `E004` at its path.
    let big = map_json(&[zone_json("z", 63, 32, "c")]);
    let (code, message) = first_error(&big);
    assert_eq!(code, "E004");
    assert_eq!(message, "`/zones/0/rows/62/cards/16`: more than 2000 cards");
    assert_eq!(
        render_layer_map(&big, &strict()).error,
        Some(RenderError::TooLarge { what: "cards" })
    );
    let fits = map_json(&[zone_json("z", 62, 32, "c")]);
    assert_eq!(render_layer_map(&fits, &strict()).error, None);

    // Input bytes and fuel: one unit per zone, row and card.
    let small = FIXTURES[1].1;
    let tight = RenderOptions {
        limits: merlion_render::Limits {
            input_bytes: 16,
            ..Default::default()
        },
        ..strict()
    };
    let out = render_layer_map(small, &tight);
    assert_eq!(out.error, Some(RenderError::TooLarge { what: "input" }));
    assert_eq!(out.diagnostics[0].code, "E004");
    let full = render_layer_map(small, &strict());
    assert_eq!(full.fuel_used, 1 + 2 + 5);
    let starved = RenderOptions {
        fuel: 7,
        ..strict()
    };
    let out = render_layer_map(small, &starved);
    assert_eq!(out.error, Some(RenderError::TooLarge { what: "fuel" }));
    assert!(out.diagnostics.iter().any(|d| d.code == "E004"));
}

/// Cards are node groups and titled rows and zones are cluster groups, so the viewer's
/// pin, popover, keyboard walk and collapse apply unchanged (specs/layer-map.md#viewer).
#[test]
fn groups_carry_the_viewer_contract() {
    let out = svg(FIXTURES[1].1, &strict());
    assert!(out.contains(
        "<g class=\"merlion-cluster merlion-layer-zone merlion-cc-series-1 merlion-auto\" data-merlion-id=\"release\">"
    ));
    assert!(out.contains("<g class=\"merlion-layer-row\" data-merlion-id=\"stages\">"));
    assert!(out.contains("<g class=\"merlion-cluster merlion-layer-row\" data-merlion-id=\"owners\"><text class=\"merlion-cluster-title merlion-layer-row-title\""));
    assert!(out.contains(
        "<g class=\"merlion-node merlion-c-ok\" data-merlion-id=\"ship\" data-merlion-rank=\"0\" data-merlion-column=\"2\"><path class=\"merlion-shape\""
    ));
    // The zone title is the zone group's own `<text>`, after its box.
    let zone = out.find("data-merlion-id=\"release\">").unwrap();
    assert!(out[zone..]
        .starts_with("data-merlion-id=\"release\">\n<rect class=\"merlion-cluster-box\""));
    assert!(out[zone..].contains("/><text class=\"merlion-cluster-title\""));
    // Detail lines are `merlion-detail` tspans, styled by the shared rule.
    assert!(out.contains("class=\"merlion-detail\" font-size=\"11.2\""));
    assert!(out.contains(".merlion-detail{"));
    assert!(out
        .contains(".merlion-layer-row-title{fill:var(--merlion-muted, #7b7d81);font-size:12px;}"));
}

#[test]
fn roles_and_automatic_zone_tones() {
    let out = svg(PLATFORM, &strict());
    for k in 1..=4 {
        assert!(
            out.contains(&format!("merlion-cc-series-{k} merlion-auto")),
            "{k}"
        );
        assert!(out.contains(&format!(".merlion-cc-series-{k}>.merlion-cluster-box{{")));
    }
    assert!(out.contains("merlion-layer-zone merlion-layer-adjacent merlion-cc-series-4"));
    for role in ["accent", "warn", "ok", "store", "muted"] {
        assert!(
            out.contains(&format!("class=\"merlion-node merlion-c-{role}\"")),
            "{role}"
        );
        assert!(
            out.contains(&format!(".merlion-c-{role}>.merlion-shape{{")),
            "{role}"
        );
    }
    assert!(
        !out.contains(".merlion-c-danger>"),
        "only used roles get rules"
    );

    let plain = svg(
        PLATFORM,
        &RenderOptions {
            auto_tone: false,
            ..strict()
        },
    );
    assert!(!plain.contains("merlion-auto") && !plain.contains("merlion-cc-series"));

    let grouped = PLATFORM.replacen(
        r#""title": "Delivery","#,
        r#""title": "Delivery", "role": "group","#,
        1,
    );
    let out = svg(&grouped, &strict());
    assert!(out.contains(
        "<g class=\"merlion-cluster merlion-layer-zone merlion-cc-group\" data-merlion-id=\"delivery\">"
    ));
    assert!(out.contains(
        ".merlion-cc-group>.merlion-cluster-box{stroke-dasharray:var(--merlion-dash, 6 4);}"
    ));
    // The zone after it keeps its number: series follow position, styled or not.
    assert!(out.contains("merlion-cc-series-3 merlion-auto\" data-merlion-id=\"offering\""));
}

/// A stylesheet's tone for a custom card role reaches the baked SVG, as it reaches a
/// flowchart node with that class.
#[test]
fn a_palette_tones_custom_roles() {
    let (sheet, d) = compile(
        ":root { --merlion-accent: #0f766e; }\n.merlion-c-legacy { --merlion-tone: #b45309; }\n",
        &StylesheetLimits::default(),
    );
    assert!(d.items.is_empty(), "{:?}", d.items);
    let src = PLATFORM.replacen(
        r#""label": "Ledger", "role": "store""#,
        r#""label": "Ledger", "role": "legacy""#,
        1,
    );
    let opts = RenderOptions {
        palette: sheet.unwrap().palette(None, None),
        ..strict()
    };
    let out = svg(&src, &opts);
    assert!(out.contains(".merlion-c-legacy>.merlion-shape{"), "{out}");
    assert!(out.contains("var(--merlion-tone, #b45309)"));
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Every fixture renders to the bytes recorded in `fixtures/layer-map-digests.txt`:
/// FNV-1a 64 of the SVG with `data-merlion-version` blanked, and of the outline, under
/// default options. `packages/merlion-wasm/test/glue.test.mjs` checks the WASM build
/// against the same file, so native and WASM output are byte-identical. Run with
/// `MERLION_BLESS=1` to rewrite it after an intended change, and read the diff first.
#[test]
fn layer_map_fixtures_render_the_recorded_bytes() {
    const DIGESTS: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/layer-map-digests.txt"
    );
    let mut fresh = String::new();
    for (name, src) in FIXTURES {
        let out = render_layer_map(src, &RenderOptions::default());
        let svg = out.svg.expect("svg");
        let key = "data-merlion-version=\"";
        let i = svg.find(key).unwrap() + key.len();
        let end = i + svg[i..].find('"').unwrap();
        let blanked = format!("{}{}", &svg[..i], &svg[end..]);
        fresh.push_str(&format!(
            "{name}.json {:016x} {:016x}\n",
            fnv1a64(blanked.as_bytes()),
            fnv1a64(out.outline.unwrap().as_bytes())
        ));
    }
    if std::env::var_os("MERLION_BLESS").is_some() {
        std::fs::write(DIGESTS, &fresh).expect("write digests");
        return;
    }
    let recorded = std::fs::read_to_string(DIGESTS).expect("read digests");
    assert_eq!(
        recorded, fresh,
        "layer-map output changed; rerun with MERLION_BLESS=1 when the change is intended"
    );
}

/// A row title that sizes the gutter fits it on one line in every font mode, including
/// `system`, whose widths carry the 1.06 tolerance: the wrap limit is the width the
/// title was measured at, never that width scaled and unscaled again.
#[test]
fn the_title_that_sizes_the_gutter_never_wraps() {
    let letters = "Interoperabilityguaranteedwmxkq";
    let mut checked = 0;
    for font in [
        merlion_render::FontMode::System,
        merlion_render::FontMode::Link,
    ] {
        for n in 1..=letters.len() {
            for start in 0..4 {
                let word: String = letters.chars().cycle().skip(start).take(n).collect();
                let src = format!(
                    r#"{{"layerMap":1,"title":"t","zones":[{{"id":"z","title":"Zone","rows":[{{"id":"r","title":"{word}","cards":[{{"id":"a","label":"A"}}]}}]}}]}}"#
                );
                let g = geometry(&src, &RenderOptions { font, ..at(720.0) });
                let (zone, row) = (&g.zones[0], &g.zones[0].rows[0]);
                let title = row.title.as_ref().unwrap();
                let gutter = row.cards[0].x - zone.x - layout::ZONE_PAD - layout::GUTTER_GAP;
                // Below the cap the title alone sizes the gutter; at the cap it may wrap.
                if gutter < layout::GUTTER_MAX {
                    assert_eq!(
                        title.label.lines.len(),
                        1,
                        "{font:?} {word:?} wraps in the gutter it sized"
                    );
                    assert!(title.joins.iter().all(|j| !j), "{font:?} {word:?}");
                    checked += 1;
                }
            }
        }
    }
    assert!(checked > 100, "{checked} titles sized their gutter");
}
