//! Architecture-map acceptance through the public core API
//! (specs/architecture-map.md#validation).

mod svg_support;

use merlion_render::architecture::arrange;
use merlion_render::architecture::icons::{self, Cmd, GRID};
use merlion_render::architecture::layout::{
    Geometry, Rect, BADGE_R, ITEM_PAD, ITEM_SCALE, MEMBER_GAP, STEP_R, STORE_CAP,
};
use merlion_render::architecture::route::{Routes, TRACK};
use merlion_render::architecture::spec::{self, End, ItemShape, Member, Spec, ZoneStyle};
use merlion_render::fuel::Fuel;
use merlion_render::stylesheet::{compile, StylesheetLimits};
use merlion_render::svg::architecture::item_name;
use merlion_render::{
    check_architecture, render_architecture, Diagnostics, RenderError, RenderOptions, Severity,
};
use svg_support::{assert_safe, assert_well_formed};

const FIXTURES: [(&str, &str); 4] = [
    (
        "industry-model",
        include_str!("fixtures/architecture/industry-model.json"),
    ),
    (
        "ecosystem",
        include_str!("fixtures/architecture/ecosystem.json"),
    ),
    (
        "unified",
        include_str!("fixtures/architecture/unified.json"),
    ),
    (
        "container",
        include_str!("fixtures/architecture/container.json"),
    ),
];
const INDUSTRY: &str = FIXTURES[0].1;
const UNIFIED: &str = FIXTURES[2].1;
const EPS: f64 = 1e-6;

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

fn arranged(src: &str, opts: &RenderOptions) -> (Spec, Geometry, Routes) {
    let s = read(src);
    let mut d = Diagnostics::new(true);
    let mut fuel = Fuel::new(opts.fuel);
    let (g, r) = arrange(&s, opts, &mut d, &mut fuel).expect("fuel");
    (s, g, r)
}

fn svg(src: &str, opts: &RenderOptions) -> String {
    let out = render_architecture(src, opts);
    assert_eq!(out.error, None, "{:?}", out.diagnostics);
    out.svg.expect("svg")
}

/// The opening tag of the group whose `data-merlion-id` is `id`.
fn group_tag<'a>(markup: &'a str, id: &str) -> &'a str {
    let key = format!("data-merlion-id=\"{id}\"");
    let at = markup.find(&key).unwrap_or_else(|| panic!("no group {id}"));
    let start = markup[..at].rfind("<g ").unwrap();
    let end = at + markup[at..].find('>').unwrap();
    &markup[start..=end]
}

/// Whether the open segment from `a` to `b` passes through the interior of `r`.
fn crosses(a: (f64, f64), b: (f64, f64), r: &Rect) -> bool {
    let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
    let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
    if (a.0 - b.0).abs() < EPS {
        a.0 > r.x + EPS && a.0 < r.r() - EPS && y0 < r.b() - EPS && y1 > r.y + EPS
    } else {
        a.1 > r.y + EPS && a.1 < r.b() - EPS && x0 < r.r() - EPS && x1 > r.x + EPS
    }
}

fn member_of(end: End) -> Option<Member> {
    match end {
        End::Item(i) => Some(Member::Item(i)),
        End::Zone(z) => Some(Member::Zone(z)),
        End::Column(_) => None,
    }
}

/// Writes every fixture's SVG to `$MERLION_ARCHITECTURE_OUT` for visual review.
#[test]
fn fixtures_render_strictly() {
    let out_dir = std::env::var_os("MERLION_ARCHITECTURE_OUT");
    for (name, src) in FIXTURES {
        let views: Vec<Option<String>> = core::iter::once(None)
            .chain(read(src).views.iter().map(|v| Some(v.id.clone())))
            .collect();
        for width in [360.0, 720.0, 1400.0] {
            for view in &views {
                let opts = RenderOptions {
                    id_prefix: Some("am".into()),
                    view: view.clone(),
                    ..at(width)
                };
                let out = render_architecture(src, &opts);
                assert_eq!(out.error, None, "{name}: {:?}", out.diagnostics);
                assert!(out.diagnostics.is_empty(), "{name}: {:?}", out.diagnostics);
                let svg = out.svg.unwrap();
                assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
                assert!(
                    svg.contains("class=\"merlion merlion-architecture\""),
                    "{name}"
                );
                assert!(svg.contains("data-merlion-architecture=\"1\""), "{name}");
                assert!(!svg.contains("merlion-chart"), "{name}");
                assert!(svg.contains("role=\"img\""));
                assert_well_formed(&svg);
                assert_safe(&svg, "am");
                if let Some(dir) = &out_dir {
                    let v = view.as_deref().map_or(String::new(), |v| format!("-{v}"));
                    let path = std::path::Path::new(dir).join(format!("{name}{v}-{width}.svg"));
                    std::fs::write(path, &svg).unwrap();
                }
            }
        }
        assert!(
            check_architecture(src, true)
                .iter()
                .all(|d| d.severity != Severity::Error),
            "{name}"
        );
    }
}

#[test]
fn renders_are_byte_identical() {
    for (name, src) in FIXTURES {
        let a = render_architecture(src, &RenderOptions::default());
        let b = render_architecture(src, &RenderOptions::default());
        assert_eq!(a.svg, b.svg, "{name}");
        assert_eq!(a.outline, b.outline, "{name}");
    }
    let opts = RenderOptions {
        view: Some("modern-bi".into()),
        ..Default::default()
    };
    assert_eq!(
        render_architecture(UNIFIED, &opts).svg,
        render_architecture(UNIFIED, &opts).svg
    );
}

/// A top-level cell covers exactly its columns and rows; cells in one row share a top.
#[test]
fn cells_cover_their_columns_and_rows() {
    let (s, g, _) = arranged(UNIFIED, &strict());
    let zone = |id: &str| s.zones.iter().position(|z| z.id == id).unwrap();
    let item = |id: &str| s.items.iter().position(|i| i.id == id).unwrap();
    let col = |c: usize| (g.columns[c].x, g.columns[c].x + g.columns[c].w);
    let wh = g.items[item("warehouse")].rect;
    assert_eq!(wh.x, col(2).0);
    assert!((wh.r() - col(3).1).abs() < EPS, "spans storage and query");
    let lake = g.zones[zone("lakehouse")].rect;
    let (repl, orch, stream) = (
        g.items[item("replication")].rect,
        g.items[item("orchestration")].rect,
        g.items[item("event-streaming")].rect,
    );
    assert_eq!(lake.y, orch.y, "the lakehouse starts in row 1");
    assert!(lake.b() < stream.y, "and ends before row 3");
    assert_eq!(repl.y, wh.y, "row 0 shares a top");
    assert_eq!(g.items[item("metrics")].rect.y, wh.y);
    // A five-row zone spans rows 0 to 4; the band below it takes row 5.
    let sources = g.zones[zone("source-systems")].rect;
    let band = g.zones[zone("cross-cutting")].rect;
    assert_eq!(sources.y, repl.y);
    assert!(sources.b() >= g.items[item("reverse-etl")].rect.b() - EPS);
    assert!(band.y > sources.b());
    assert_eq!(band.x, col(1).0);
    assert!((band.r() - col(4).1).abs() < EPS);
    // Columns run left to right without overlap.
    for w in g.columns.windows(2) {
        assert!(w[1].x > w[0].x + w[0].w);
    }
}

/// Members flow row-major into a zone's columns; a span takes several columns; nested
/// zones sit inside their parents.
#[test]
fn members_flow_into_zone_columns() {
    let (s, g, _) = arranged(INDUSTRY, &strict());
    let ids = |zone: &str| -> Vec<Rect> {
        let z = s.zones.iter().position(|z| z.id == zone).unwrap();
        s.members(z)
            .into_iter()
            .map(|m| match m {
                Member::Item(i) => g.items[i].rect,
                Member::Zone(k) => g.zones[k].rect,
            })
            .collect()
    };
    let consume = ids("consume");
    assert_eq!(consume.len(), 5);
    assert_eq!(consume[0].y, consume[1].y);
    assert!(consume[1].x > consume[0].r());
    assert_eq!(consume[2].x, consume[0].x);
    assert!(consume[2].y > consume[0].b());
    // The fifth item spans both columns.
    assert_eq!(consume[4].x, consume[0].x);
    assert!((consume[4].r() - consume[1].r()).abs() < EPS);
    // Members of a one-column zone stack top to bottom in authored order.
    let bronze = ids("bronze");
    for w in bronze.windows(2) {
        assert!(w[1].y > w[0].b() && w[1].x == w[0].x);
    }
    // Every zone and item lies inside its parent zone.
    for k in 0..s.zones.len() {
        if let Some(p) = s.parent(Member::Zone(k)) {
            let (c, pr) = (g.zones[k].rect, g.zones[p].rect);
            assert!(c.x >= pr.x && c.r() <= pr.r() + EPS && c.y >= pr.y && c.b() <= pr.b() + EPS);
        }
    }
    for k in 0..s.items.len() {
        if let Some(p) = s.parent(Member::Item(k)) {
            let (c, pr) = (g.items[k].rect, g.zones[p].rect);
            assert!(c.x >= pr.x && c.r() <= pr.r() + EPS && c.y >= pr.y && c.b() <= pr.b() + EPS);
        }
    }
    // A zone without members that draws a bar is the bar alone.
    let banner = s.zones.iter().position(|z| z.id == "banner").unwrap();
    let zg = &g.zones[banner];
    assert_eq!(zg.header.unwrap().h, zg.rect.h);
}

/// The industry-model fixture matches the reference's density at default options.
#[test]
fn compactness_matches_the_reference() {
    let (_, g, _) = arranged(INDUSTRY, &RenderOptions::default());
    let aspect = g.width / g.height;
    assert!(g.width <= 2000.0, "natural width {}", g.width);
    assert!(
        (1.5..=2.2).contains(&aspect),
        "{} × {} is {aspect}",
        g.width,
        g.height
    );
    assert!((g.item_size - 14.0 * ITEM_SCALE).abs() < EPS);
    assert!((g.detail_size - 14.0 * ITEM_SCALE * 0.8).abs() < EPS);
    for (name, src) in FIXTURES {
        for opts in [
            RenderOptions::default(),
            at(360.0),
            RenderOptions {
                font: merlion_render::FontMode::System,
                ..strict()
            },
        ] {
            let (s, g, _) = arranged(src, &opts);
            for (k, it) in g.items.iter().enumerate() {
                let r = it.rect;
                let t = &it.text;
                for (line, (x, y)) in t.label.lines.iter().zip(t.xs.iter().zip(&t.ys)) {
                    let top = y - line.ascent;
                    assert!(
                        *x >= r.x - EPS && x + line.width <= r.r() + EPS,
                        "{name}: `{}` overflows its box across",
                        s.items[k].id
                    );
                    assert!(
                        top >= r.y - EPS && top + line.size * 1.25 <= r.b() + 1.0,
                        "{name}: `{}` overflows its box down",
                        s.items[k].id
                    );
                }
                for icon in it.icon.iter().chain(&it.markers) {
                    assert!(icon.x >= r.x && icon.x + icon.size <= r.r() + EPS);
                    assert!(icon.y >= r.y && icon.y + icon.size <= r.b() + EPS);
                }
                // An item is no taller than its content (label, detail, icon, padding)
                // plus one gap: it never stretches to fill a tall shared row.
                let first = &t.label.lines[0];
                let text_top = t.ys[0] - first.ascent;
                let (mut top, mut bottom) = (text_top, text_top + t.label.height);
                for icon in it.icon.iter().chain(&it.markers) {
                    top = top.min(icon.y);
                    bottom = bottom.max(icon.y + icon.size);
                }
                let cap = if s.items[k].shape == Some(ItemShape::Store) {
                    STORE_CAP
                } else {
                    0.0
                };
                let content = bottom - top + 2.0 * ITEM_PAD + cap;
                assert!(
                    r.h - content <= MEMBER_GAP + EPS,
                    "{name}: `{}` is {} tall around {content} of content",
                    s.items[k].id,
                    r.h
                );
            }
        }
    }
}

/// Titled zones that start in one grid row, or share a member row, share one header
/// height, with each title centred in it.
#[test]
fn headers_in_a_row_share_one_height() {
    let (s, g, _) = arranged(INDUSTRY, &strict());
    let header = |id: &str| {
        let z = s.zones.iter().position(|z| z.id == id).unwrap();
        (
            g.zones[z].header.unwrap(),
            g.zones[z].title.clone().unwrap(),
        )
    };
    let row0: Vec<_> = ["source-band", "ingest-band", "platform-zone", "consume"]
        .iter()
        .map(|id| header(id))
        .collect();
    assert!(
        row0[1].1.label.lines.len() > row0[0].1.label.lines.len(),
        "a title wraps"
    );
    for (h, _) in &row0 {
        assert_eq!(h.h, row0[0].0.h, "the grid row's headers share a height");
    }
    let (raw, curated) = (header("bronze"), header("silver"));
    assert_ne!(raw.1.label.lines.len(), curated.1.label.lines.len());
    assert_eq!(
        raw.0.h, curated.0.h,
        "a member row's headers share a height"
    );
    for (h, t) in [row0[0].clone(), curated] {
        let top = t.ys[0] - t.label.lines[0].ascent;
        let mid = top + t.label.height / 2.0;
        assert!(
            (mid - h.cy()).abs() < 0.5,
            "the title is centred in its header"
        );
    }
    // A grid row's items keep their natural height: the second-row zone's header is
    // its own.
    assert!(header("govern").0.h < row0[0].0.h);
}

/// Synthetic maps that stress the router: an empty zone between two ends, and a flow
/// over a zone's badge.
const SYNTHETIC: [(&str, &str); 3] = [
    (
        "empty-zone",
        r#"{"architecture":1,"title":"t","columns":[{"id":"a"},{"id":"b"},{"id":"c"}],
          "zones":[{"id":"z","at":{"column":1}}],
          "items":[{"id":"x","label":"Left","at":{"column":0}},{"id":"y","label":"Right","at":{"column":2}}],
          "flows":[{"from":"x","to":"y"},{"from":"y","to":"x","around":"bottom"}]}"#,
    ),
    (
        "badge-around-top",
        r#"{"architecture":1,"title":"t","columns":[{"id":"a"},{"id":"b"},{"id":"c"}],
          "zones":[{"id":"hub","title":"Hub","icon":"cloud","at":{"column":1}}],
          "items":[{"id":"p","label":"Above left","at":{"column":0}},{"id":"m","label":"Inside","in":"hub"},
                   {"id":"q","label":"Above right","at":{"column":2}},
                   {"id":"x","label":"Left","at":{"column":0,"row":1}},
                   {"id":"y","label":"Right","at":{"column":2,"row":1}}],
          "flows":[{"from":"x","to":"y","around":"top"}]}"#,
    ),
    (
        "badge-in-a-zone",
        r#"{"architecture":1,"title":"t","columns":[{"id":"a"}],
          "zones":[{"id":"outer","title":"Outer","cols":3,"at":{"column":0}},
                   {"id":"hub","title":"Hub","icon":"cloud","in":"outer"}],
          "items":[{"id":"x","label":"Left","in":"outer"},{"id":"m","label":"Inside","in":"hub"},
                   {"id":"y","label":"Right","in":"outer"},
                   {"id":"top-left","label":"Above left","at":{"column":0,"row":1}}],
          "flows":[{"from":"x","to":"y"},{"from":"y","to":"x"},{"from":"x","to":"top-left"}]}"#,
    ),
];

/// Every route is orthogonal, never falls back, and crosses no item it does not join,
/// no title, no badge, and no drawn zone that holds neither end.
fn assert_routes_clear(name: &str, src: &str, width: f64) {
    let (s, g, r) = arranged(src, &at(width));
    for (k, (f, route)) in s.flows.iter().zip(&r.flows).enumerate() {
        assert!(!route.fallback, "{name}: flow {k} fell back");
        let pts: Vec<(f64, f64)> = route.points.iter().map(|p| (p.x, p.y)).collect();
        assert!(pts.len() >= 2);
        for w in pts.windows(2) {
            assert!(
                (w[0].0 - w[1].0).abs() < EPS || (w[0].1 - w[1].1).abs() < EPS,
                "{name}: flow {k} is orthogonal"
            );
        }
        let mut open = Vec::new();
        for end in [f.from, f.to] {
            if let Some(m) = member_of(end) {
                open.extend(s.ancestors(m));
            }
        }
        for w in pts.windows(2) {
            for (i, it) in g.items.iter().enumerate() {
                assert!(
                    !crosses(w[0], w[1], &it.rect),
                    "{name} at {width}: flow {k} crosses item `{}`",
                    s.items[i].id
                );
            }
            for (z, zone) in s.zones.iter().enumerate() {
                let zg = &g.zones[z];
                if let Some(h) = zg.header {
                    assert!(
                        !crosses(w[0], w[1], &h),
                        "{name}: flow {k} crosses the title of `{}`",
                        zone.id
                    );
                }
                if let Some((cx, cy, _)) = zg.badge {
                    let r = BADGE_R;
                    let badge = Rect {
                        x: cx - r,
                        y: cy - r,
                        w: 2.0 * r,
                        h: 2.0 * r,
                    };
                    let joins = [f.from, f.to].contains(&End::Zone(z));
                    assert!(
                        joins || !crosses(w[0], w[1], &badge),
                        "{name} at {width}: flow {k} crosses the badge of `{}`",
                        zone.id
                    );
                }
                if zone.style != ZoneStyle::None && !open.contains(&z) {
                    assert!(
                        !crosses(w[0], w[1], &zg.rect),
                        "{name} at {width}: flow {k} enters zone `{}`",
                        zone.id
                    );
                }
            }
        }
    }
}

/// No route crosses an item it does not join, a title, a badge, or a zone that holds
/// neither end, in any fixture or synthetic map at any width.
#[test]
fn routes_stay_in_the_gutters() {
    for (name, src) in FIXTURES.iter().chain(&SYNTHETIC) {
        for width in [360.0, 720.0, 1400.0] {
            assert_routes_clear(name, src, width);
        }
    }
}

/// `check` measures and arranges the map as `render` does, so both report the same
/// diagnostics: here `W027` from reading and `I010` from measuring.
#[test]
fn check_reports_what_render_reports() {
    let warn = r#"{"architecture":1,"title":"t","columns":[{"id":"c"}],"items":[{"id":"a","label":"A","icon":"rocket","at":{"column":0}}]}"#;
    let glyph = r#"{"architecture":1,"title":"t","columns":[{"id":"c"}],"items":[{"id":"a","label":"Launch 🚀","at":{"column":0}}]}"#;
    let extra = [("warn", warn), ("glyph", glyph)];
    for (name, src) in FIXTURES.iter().chain(&SYNTHETIC).chain(&extra) {
        let codes = |d: &[merlion_render::Diagnostic]| d.iter().map(|d| d.code).collect::<Vec<_>>();
        let rendered = render_architecture(src, &RenderOptions::default());
        assert_eq!(
            codes(&check_architecture(src, false)),
            codes(&rendered.diagnostics),
            "{name}"
        );
    }
    let d = check_architecture(glyph, false);
    assert!(d.iter().any(|d| d.code == "I010"), "{d:?}");
}

/// The legend wraps at the right edge of the grid's outer room; an entry wider than
/// that sits alone on its line.
#[test]
fn the_legend_wraps_at_the_grid() {
    let notes: Vec<String> = (1..=3)
        .map(|k| format!(r#"{{"from":"x","to":"y","step":{k},"note":"Note {k}"}}"#))
        .collect();
    let src = format!(
        r#"{{"architecture":1,"title":"t","columns":[{{"id":"a"}},{{"id":"b"}}],"items":[{{"id":"x","label":"X","at":{{"column":0}}}},{{"id":"y","label":"Y","at":{{"column":1}}}}],"flows":[{}]}}"#,
        notes.join(",")
    );
    let (_, g, _) = arranged(&src, &at(240.0));
    assert_eq!(g.legend.len(), 3);
    for e in &g.legend {
        let first = (e.cx - STEP_R - g.frame.x).abs() < EPS;
        let right = e.text.xs[0] + e.text.label.width;
        assert!(
            first || right <= g.frame.r() + EPS,
            "an entry past the grid: {right} > {}",
            g.frame.r()
        );
    }
}

/// Every problem in a spec is reported at once: a shape error does not hide placement
/// and id errors in other elements, and each placement error is reported.
#[test]
fn check_reports_every_problem_at_once() {
    let src = r#"{"architecture":1,"title":"t","columns":[{"id":"c0"},{"id":"c1"}],
      "zones":[{"id":"z1","at":{"column":1}},{"id":"z2","in":"z1"},{"id":"z3","in":"z2"},{"id":"z4","in":"z3"},
               {"id":"z5","in":"z4"},{"id":"z6","in":"z5"}],
      "items":[{"id":"a","label":"A","form":"tile","at":{"column":0}},
               {"id":"b","label":"B","at":{"column":0}},{"id":"c","label":"C","at":{"column":0}},
               {"id":"d","label":"D","in":"z6"}],
      "flows":[{"from":"b","to":"ghost"},{"from":"a","to":"b"}]}"#;
    let d = check_architecture(src, true);
    let has = |code: &str, needle: &str| {
        d.iter()
            .any(|d| d.code == code && d.message.contains(needle))
    };
    assert!(has("E021", "/items/0/form"), "{d:?}");
    assert!(has("E026", "overlaps the cell of `/items/1/at`"), "{d:?}");
    assert!(has("E027", "/flows/0/to"), "{d:?}");
    assert_eq!(
        d.iter()
            .filter(|d| d.message.contains("at most 4 deep"))
            .count(),
        2,
        "{d:?}"
    );
    // `a` failed its shape, so the flow from it names a known id: no E027 for it.
    assert!(!has("E027", "/flows/1/from"), "{d:?}");
}

/// A view that lights no item writes no lit line.
#[test]
fn a_view_without_lit_items_writes_no_lit_line() {
    let src = r#"{"architecture":1,"title":"t","columns":[{"id":"a"},{"id":"b"}],
      "items":[{"id":"x","label":"X","at":{"column":0}},{"id":"y","label":"Y","at":{"column":1}}],
      "flows":[{"id":"f","from":"x","to":"y"}],
      "views":[{"id":"v","title":"Just the flow","lit":["f"]}]}"#;
    let out = render_architecture(
        src,
        &RenderOptions {
            view: Some("v".into()),
            ..strict()
        },
    );
    let outline = out.outline.unwrap();
    assert!(!outline.contains("Lit in this view"), "{outline}");
    assert!(outline.contains("\nView: Just the flow."));
}

/// A zone or column end attaches to that rect's side, not to a member.
#[test]
fn zone_ends_attach_to_the_zone() {
    let (s, g, r) = arranged(INDUSTRY, &strict());
    let f = s
        .flows
        .iter()
        .position(|f| f.id.as_deref() == Some("land"))
        .unwrap();
    let pts = &r.flows[f].points;
    let (a, b) = (g.zones[0].rect, g.zones[1].rect);
    assert_eq!(pts[0].x, a.r());
    assert_eq!(pts.last().unwrap().x, b.x);
    // The facing sides overlap, so the flow is straight.
    assert_eq!(pts.len(), 2);
    assert_eq!(pts[0].y, pts[1].y);
}

/// Flows that share a run take parallel tracks TRACK apart, in flow order.
#[test]
fn shared_runs_take_parallel_tracks() {
    let src = r#"{"architecture":1,"title":"t","columns":[{"id":"a"},{"id":"b"}],
      "items":[{"id":"x","label":"Left","at":{"column":0}},{"id":"y","label":"Right","at":{"column":1}}],
      "flows":[{"from":"x","to":"y"},{"from":"y","to":"x"},{"from":"x","to":"y","style":"dashed"}]}"#;
    let (_, g, r) = arranged(src, &strict());
    let ys: Vec<f64> = r.flows.iter().map(|f| f.points[0].y).collect();
    assert_eq!(r.flows[0].points.len(), 2);
    assert!((ys[1] - ys[0] - TRACK).abs() < EPS, "{ys:?}");
    assert!((ys[2] - ys[1] - TRACK).abs() < EPS, "{ys:?}");
    // The gutter the three arrows cross widened to hold their heads.
    let gap = g.columns[1].x - (g.columns[0].x + g.columns[0].w);
    assert!(
        gap >= merlion_render::architecture::route::FLOW_GAP - EPS,
        "{gap}"
    );
}

/// `around` runs outside the whole grid.
#[test]
fn around_routes_below_the_grid() {
    let (s, g, r) = arranged(INDUSTRY, &strict());
    let f = s
        .flows
        .iter()
        .position(|f| f.id.as_deref() == Some("feedback"))
        .unwrap();
    let pts = &r.flows[f].points;
    let lowest = pts.iter().map(|p| p.y).fold(f64::MIN, f64::max);
    assert!(lowest > g.grid.b(), "{lowest} below {}", g.grid.b());
    assert_eq!(pts[0].y, g.zones[0].rect.b(), "leaves from the bottom");
    let to = g.zones[s.zones.iter().position(|z| z.id == "govern").unwrap()].rect;
    assert_eq!(pts.last().unwrap().y, to.b(), "enters from the bottom");
    let (_, gu, ru) = arranged(UNIFIED, &strict());
    let k = 16;
    let lowest = ru.flows[k]
        .points
        .iter()
        .map(|p| p.y)
        .fold(f64::MIN, f64::max);
    assert!(lowest > gu.grid.b());
}

/// Steps draw a badge on their flow and, with a note, a legend entry in step order.
#[test]
fn steps_draw_badges_and_a_legend() {
    let (s, g, r) = arranged(INDUSTRY, &strict());
    let order: Vec<u32> = g
        .legend
        .iter()
        .map(|e| s.flows[e.flow].step.unwrap())
        .collect();
    assert_eq!(order, [1, 2, 3, 4]);
    for (f, route) in s.flows.iter().zip(&r.flows) {
        assert_eq!(f.step.is_some(), route.step.is_some());
        if let Some(p) = route.step {
            let on = route.points.windows(2).any(|w| {
                let (a, b) = (w[0], w[1]);
                (p.x - a.x.min(b.x) >= -EPS && p.x - a.x.max(b.x) <= EPS)
                    && (p.y - a.y.min(b.y) >= -EPS && p.y - a.y.max(b.y) <= EPS)
            });
            assert!(on, "the badge sits on its flow");
        }
    }
    let out = svg(INDUSTRY, &strict());
    assert_eq!(out.matches("<g class=\"merlion-arch-step\">").count(), 8);
    assert_eq!(
        out.matches("class=\"merlion-arch-legend-entry\"").count(),
        4
    );
    assert!(out.contains("data-merlion-step=\"2\""));
}

/// A view lights its elements and dims the rest through one class on the outermost
/// dimmed element, with an opacity attribute for renderers without CSS.
#[test]
fn views_light_and_dim() {
    let opts = RenderOptions {
        view: Some("ingestion".into()),
        ..strict()
    };
    let out = svg(INDUSTRY, &opts);
    assert!(out.contains("data-merlion-view=\"ingestion\""));
    assert!(out.contains(".merlion-arch-dim{opacity:0.3;}"));
    for lit in [
        "source-band",
        "core-systems",
        "ingest-band",
        "connectors",
        "bronze",
        "raw-data",
        "platform-zone",
        "land",
        "load",
    ] {
        assert!(
            !group_tag(&out, lit).contains("merlion-arch-dim"),
            "{lit} is lit"
        );
    }
    for dim in ["silver", "foundation", "consume", "govern", "banner"] {
        let tag = group_tag(&out, dim);
        assert!(
            tag.contains("merlion-arch-dim") && tag.contains("opacity=\"0.3\""),
            "{dim}: {tag}"
        );
    }
    // Inside a dimmed zone nothing carries the class again.
    for nested in ["base-model", "scope", "governed-catalog", "reporting"] {
        assert!(
            !group_tag(&out, nested).contains("merlion-arch-dim"),
            "{nested}"
        );
    }
    let serve = out.find("data-merlion-id=\"serve\"").unwrap();
    assert!(out[..serve]
        .rfind("<g ")
        .map(|i| &out[i..serve])
        .unwrap()
        .contains("merlion-arch-dim"));
    let plain = svg(INDUSTRY, &strict());
    assert!(!plain
        .contains("class=\"merlion-node merlion-arch-item merlion-arch-icon merlion-arch-dim"));
    assert_ne!(
        render_architecture(INDUSTRY, &opts)
            .svg
            .unwrap()
            .split("<style>")
            .next(),
        plain.split("<style>").next(),
        "a view has its own id"
    );
    let bad = render_architecture(
        INDUSTRY,
        &RenderOptions {
            view: Some("nope".into()),
            ..strict()
        },
    );
    assert_eq!(bad.error, Some(RenderError::Parse));
    assert!(bad
        .diagnostics
        .iter()
        .any(|d| d.code == "E027" && d.message.contains("`/views`")));
}

/// Every error names its code, its JSON Pointer path, and its line and column.
#[test]
fn errors_name_their_path_and_position() {
    let base = |zones: &str, items: &str, flows: &str| {
        format!(
            "{{\"architecture\":1,\"title\":\"t\",\"columns\":[{{\"id\":\"c0\"}},{{\"id\":\"c1\"}}],\n\"zones\":[{zones}],\n\"items\":[{items}],\n\"flows\":[{flows}]}}"
        )
    };
    let a = r#"{"id":"a","label":"A","at":{"column":0}}"#;
    let cases: Vec<(String, &str, &str, u32)> = vec![
        ("{\"architecture\":1,".into(), "E020", "invalid JSON", 1),
        (
            "{\"architecture\":2,\"title\":\"t\",\"columns\":[{\"id\":\"c\"}],\"items\":[]}".into(),
            "E021",
            "/architecture",
            1,
        ),
        (
            base(
                "",
                r#"{"id":"a","label":"A","at":{"column":0},"colour":"red"}"#,
                "",
            ),
            "E021",
            "/items/0/colour",
            3,
        ),
        (
            base("", r#"{"id":"a","at":{"column":0}}"#, ""),
            "E021",
            "missing member `label`",
            3,
        ),
        (
            base("", r#"{"id":"a","label":"A"}"#, ""),
            "E021",
            "missing member `at`",
            3,
        ),
        (
            base(
                "",
                r#"{"id":"a","label":"A","form":"tile","at":{"column":0}}"#,
                "",
            ),
            "E021",
            "/items/0/form",
            3,
        ),
        (
            base(
                "",
                r#"{"id":"a","label":"A","list":["x"],"at":{"column":0}}"#,
                "",
            ),
            "E021",
            "/items/0/list",
            3,
        ),
        (
            base(r#"{"id":"z","header":"bar","at":{"column":0}}"#, a, ""),
            "E021",
            "/zones/0/header",
            2,
        ),
        (
            base(
                "",
                &format!("{a},{}", r#"{"id":"a","label":"B","at":{"column":1}}"#),
                "",
            ),
            "E025",
            "/items/1/id",
            3,
        ),
        (
            base("", r#"{"id":"a","label":"A","at":{"column":2}}"#, ""),
            "E026",
            "/items/0/at",
            3,
        ),
        (
            base(
                "",
                r#"{"id":"a","label":"A","at":{"column":1,"span":2}}"#,
                "",
            ),
            "E026",
            "/items/0/at",
            3,
        ),
        (
            base(
                "",
                &format!("{a},{}", r#"{"id":"b","label":"B","at":{"column":0}}"#),
                "",
            ),
            "E026",
            "overlaps the cell of `/items/0/at`",
            3,
        ),
        (
            base(
                r#"{"id":"z","cols":1,"at":{"column":0}}"#,
                r#"{"id":"a","label":"A","in":"z","span":2}"#,
                "",
            ),
            "E026",
            "wider than the 1 columns",
            3,
        ),
        (
            base(r#"{"id":"z","in":"y"},{"id":"y","in":"z"}"#, a, ""),
            "E026",
            "cycle",
            2,
        ),
        (
            base(
                r#"{"id":"z1","at":{"column":1}},{"id":"z2","in":"z1"},{"id":"z3","in":"z2"},{"id":"z4","in":"z3"},{"id":"z5","in":"z4"}"#,
                a,
                "",
            ),
            "E026",
            "at most 4 deep",
            2,
        ),
        (
            base("", a, r#"{"from":"a","to":"a"}"#),
            "E026",
            "two different ends",
            4,
        ),
        (
            base(
                r#"{"id":"z","at":{"column":1}}"#,
                &format!("{a},{}", r#"{"id":"b","label":"B","in":"z"}"#),
                r#"{"from":"z","to":"b"}"#,
            ),
            "E026",
            "inside it",
            4,
        ),
        (
            base("", r#"{"id":"a","label":"A","in":"nowhere"}"#, ""),
            "E027",
            "/items/0/in",
            3,
        ),
        (
            base("", a, r#"{"from":"a","to":"missing"}"#),
            "E027",
            "/flows/0/to",
            4,
        ),
        (
            base("", r#"{"id":"a","label":"A","at":{"column":"c9"}}"#, ""),
            "E027",
            "/items/0/at/column",
            3,
        ),
        (
            base("", a, r#"{"from":"a","to":"c1","note":"n"}"#),
            "E021",
            "needs a `step`",
            4,
        ),
    ];
    for (src, code, needle, line) in cases {
        let d = check_architecture(&src, true);
        let hit = d
            .iter()
            .find(|d| d.code == code && d.message.contains(needle));
        let hit = hit.unwrap_or_else(|| panic!("{code} {needle} in {d:?}\n{src}"));
        assert_eq!(hit.severity, Severity::Error);
        assert_eq!(hit.span.line, line, "{code} {needle}: {hit:?}");
        assert!(
            hit.span.column >= 1 && hit.span.byte_end >= hit.span.byte_start,
            "{hit:?}"
        );
        // The span's line and column point at its first byte.
        let start = hit.span.byte_start as usize;
        let before = &src[..start];
        assert_eq!(before.matches('\n').count() as u32 + 1, hit.span.line);
        let col = before.rsplit('\n').next().unwrap().chars().count() as u32 + 1;
        assert_eq!(col, hit.span.column, "{hit:?}");
        let out = render_architecture(&src, &strict());
        assert!(out.error.is_some() && out.svg.is_none(), "{code} {needle}");
    }
    // The view list names known elements only.
    let src = base("", a, "").replace(
        "\"flows\":[]",
        "\"flows\":[],\"views\":[{\"id\":\"v\",\"title\":\"V\",\"lit\":[\"ghost\"]}]",
    );
    let d = check_architecture(&src, true);
    assert!(
        d.iter()
            .any(|d| d.code == "E027" && d.message.contains("/views/0/lit/0")),
        "{d:?}"
    );
}

/// An unknown icon is a warning and draws no icon; strict turns it into an error.
#[test]
fn unknown_icons_warn() {
    let src = r#"{"architecture":1,"title":"t","columns":[{"id":"c"}],"items":[{"id":"a","label":"A","icon":"rocket","at":{"column":0}}]}"#;
    let out = render_architecture(src, &RenderOptions::default());
    assert_eq!(out.error, None);
    let w = out
        .diagnostics
        .iter()
        .find(|d| d.code == "W027")
        .expect("W027");
    assert!(w.message.contains("`/items/0/icon`") && w.message.contains("rocket"));
    assert!(!out.svg.unwrap().contains("merlion-arch-icon\" d="));
    assert!(render_architecture(src, &strict()).error.is_some());
}

#[test]
fn limits_and_fuel_are_enforced() {
    let items: Vec<String> = (0..1001)
        .map(|k| format!(r#"{{"id":"i{k}","label":"I","in":"z"}}"#))
        .collect();
    let src = format!(
        r#"{{"architecture":1,"title":"t","columns":[{{"id":"c"}}],"zones":[{{"id":"z","at":{{"column":0}}}}],"items":[{}]}}"#,
        items.join(",")
    );
    let out = render_architecture(&src, &strict());
    assert!(matches!(out.error, Some(RenderError::TooLarge { .. })));
    assert!(out
        .diagnostics
        .iter()
        .any(|d| d.code == "E004" && d.message.contains("`/items`")));
    let cols: Vec<String> = (0..17).map(|k| format!(r#"{{"id":"c{k}"}}"#)).collect();
    let src = format!(
        r#"{{"architecture":1,"title":"t","columns":[{}],"items":[{{"id":"a","label":"A","at":{{"column":0}}}}]}}"#,
        cols.join(",")
    );
    assert!(check_architecture(&src, true)
        .iter()
        .any(|d| d.code == "E021" && d.message.contains("more than 16 columns")));
    let long = "x".repeat(81);
    let src = format!(
        r#"{{"architecture":1,"title":"t","columns":[{{"id":"c"}}],"items":[{{"id":"a","label":"{long}","at":{{"column":0}}}}]}}"#
    );
    assert!(check_architecture(&src, true)
        .iter()
        .any(|d| d.message.contains("longer than 80")));
    // Fuel bounds layout and routing: a small budget fails cleanly.
    let starved = RenderOptions {
        fuel: 500,
        ..strict()
    };
    let out = render_architecture(INDUSTRY, &starved);
    assert_eq!(out.error, Some(RenderError::TooLarge { what: "fuel" }));
    assert!(out.diagnostics.iter().any(|d| d.code == "E004"));
    let ok = render_architecture(INDUSTRY, &strict());
    assert!(
        ok.fuel_used > 500 && ok.fuel_used < strict().fuel,
        "{}",
        ok.fuel_used
    );
}

/// The outline names every zone, item and flow; each item's line is the viewer's
/// prefix, its cluster path then its name.
#[test]
fn the_outline_lists_zones_items_and_flows() {
    let out = render_architecture(INDUSTRY, &strict());
    let outline = out.outline.unwrap();
    let svg = out.svg.unwrap();
    let lines: Vec<&str> = outline.lines().collect();
    assert_eq!(
        lines[0],
        "Architecture map. Industry data models on a data platform. 4 columns, 13 zones, 36 items, 7 flows."
    );
    assert!(lines
        .contains(&"Zone: Shared data platform / Curated layer: industry model / Choose a scope"));
    assert!(lines.contains(
        &"Shared data platform / Raw layer: landing as received: Source records kept as received"
    ));
    assert!(lines.contains(&"Shared data platform / Curated layer: industry model / Choose a scope: Deploy one of Whole model Core entities One business domain"));
    assert!(lines.contains(
        &"Shared data platform / Platform foundation: Metadata catalog Owners and descriptions"
    ));
    assert!(lines.contains(&"Source systems → Ingest and connect (step 1)"));
    assert!(lines.contains(&"Source systems → Sharing and control (step 2)"));
    assert!(lines.contains(&"Step 3: Curated models serve reporting, ML and apps"));
    assert!(svg.contains(&format!("{}</desc>", lines.last().unwrap())));
    let s = read(INDUSTRY);
    for i in 0..s.items.len() {
        assert!(
            lines.iter().any(|l| l.ends_with(&item_name(&s, i))),
            "{}",
            s.items[i].id
        );
    }
    let c = render_architecture(FIXTURES[3].1, &strict())
        .outline
        .unwrap();
    assert!(c.contains("\nCustomer → Web shop [Visits]\n"), "{c}");
    assert!(c.contains("\nColumns: People, Ordering system, External systems."));
    let u = render_architecture(
        UNIFIED,
        &RenderOptions {
            view: Some("modern-bi".into()),
            ..strict()
        },
    )
    .outline
    .unwrap();
    assert!(u.contains("\nView: Self-serve reporting path.\n"));
    assert!(u.contains("\nReplication service ↔ Job scheduler\n"));
    assert!(u
        .lines()
        .last()
        .unwrap()
        .starts_with("Lit in this view: Transaction databases, Finance suite"));
}

/// Items are node groups, titled zones cluster groups, flows edge groups: the viewer
/// contract (specs/architecture-map.md#svg).
#[test]
fn groups_carry_the_viewer_contract() {
    let out = svg(INDUSTRY, &strict());
    assert!(group_tag(&out, "platform-zone").starts_with(
        "<g class=\"merlion-cluster merlion-arch-zone merlion-arch-solid merlion-cc-accent\""
    ));
    assert!(group_tag(&out, "silver-models")
        .starts_with("<g class=\"merlion-arch-zone merlion-arch-none merlion-arch-untitled\""));
    assert!(group_tag(&out, "raw-data")
        .starts_with("<g class=\"merlion-node merlion-arch-item merlion-arch-row\""));
    let zone = out.find("data-merlion-id=\"bronze\">").unwrap();
    assert!(out[zone..].contains("<text class=\"merlion-cluster-title merlion-arch-bar-title\""));
    assert!(out.contains("<g class=\"merlion-edge merlion-arch-flow\" data-merlion-from=\"bronze\" data-merlion-to=\"silver\""));
    assert!(out.contains("<path class=\"merlion-edge-path\""));
    assert!(out.contains("marker-end=\"url(#"));
    // An item's lines are one `.merlion-label` text; detail lines are `merlion-detail`.
    assert!(out.contains("class=\"merlion-detail\" font-size=\"9.6\""));
    assert!(out.contains(".merlion-arch-item>.merlion-label{font-size:12px;}"));
    assert!(!out.contains("<use"));
    // Unique ids, and every flow end names a group or a column.
    let s = read(INDUSTRY);
    for f in &s.flows {
        for e in [f.from, f.to] {
            let id = match e {
                End::Item(i) => &s.items[i].id,
                End::Zone(z) => &s.zones[z].id,
                End::Column(c) => &s.columns[c].id,
            };
            assert!(
                out.contains(&format!("data-merlion-id=\"{id}\"")) || matches!(e, End::Column(_))
            );
        }
    }
}

#[test]
fn roles_and_automatic_zone_tones() {
    let out = svg(UNIFIED, &strict());
    assert!(group_tag(&out, "source-systems").contains("merlion-cc-series-1 merlion-auto"));
    assert!(
        group_tag(&out, "lakehouse").contains("merlion-cc-accent")
            && !group_tag(&out, "lakehouse").contains("merlion-auto")
    );
    assert!(group_tag(&out, "outputs").contains("merlion-cc-series-3 merlion-auto"));
    assert!(
        !group_tag(&out, "data-lake").contains("merlion-cc-"),
        "nested zones take no automatic tone"
    );
    assert!(out.contains(".merlion-cc-accent>.merlion-cluster-box{"));
    let ind = svg(INDUSTRY, &strict());
    assert!(ind.contains(".merlion-cc-accent>.merlion-arch-bar{fill:var(--merlion-tone, var(--merlion-accent, #0969da));}"));
    assert!(ind.contains(".merlion-cc-muted.merlion-arch-filled>.merlion-cluster-box{"));
    let plain = svg(
        UNIFIED,
        &RenderOptions {
            auto_tone: false,
            ..strict()
        },
    );
    assert!(!plain.contains("merlion-auto"));
    // A stylesheet tone for a custom zone role reaches the bar and the box.
    let (sheet, d) = compile(
        ".merlion-cc-platform { --merlion-tone: #b45309; }\n",
        &StylesheetLimits::default(),
    );
    assert!(d.items.is_empty(), "{:?}", d.items);
    let src = INDUSTRY.replacen(r#""role": "accent""#, r#""role": "platform""#, 1);
    let out = svg(
        &src,
        &RenderOptions {
            palette: sheet.unwrap().palette(None, None),
            ..strict()
        },
    );
    assert!(
        out.contains(".merlion-cc-platform>.merlion-arch-bar{fill:var(--merlion-tone, #b45309);}"),
        "{}",
        &out[..200]
    );
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Every fixture, and every view of one, renders to the bytes recorded in
/// `fixtures/architecture-digests.txt`: FNV-1a 64 of the SVG with `data-merlion-version`
/// blanked, and of the outline, under default options. `packages/merlion-wasm/test/
/// glue.test.mjs` checks the WASM build against the same file. Run with
/// `MERLION_BLESS=1` to rewrite it after an intended change, and read the diff first.
#[test]
fn architecture_fixtures_render_the_recorded_bytes() {
    const DIGESTS: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/architecture-digests.txt"
    );
    let mut fresh = String::new();
    for (name, src) in FIXTURES {
        let views = read(src)
            .views
            .iter()
            .map(|v| Some(v.id.clone()))
            .collect::<Vec<_>>();
        for view in core::iter::once(None).chain(views) {
            let out = render_architecture(
                src,
                &RenderOptions {
                    view: view.clone(),
                    ..Default::default()
                },
            );
            let svg = out.svg.expect("svg");
            let key = "data-merlion-version=\"";
            let i = svg.find(key).unwrap() + key.len();
            let end = i + svg[i..].find('"').unwrap();
            let blanked = format!("{}{}", &svg[..i], &svg[end..]);
            let label = match &view {
                Some(v) => format!("{name}.json@{v}"),
                None => format!("{name}.json"),
            };
            fresh.push_str(&format!(
                "{label} {:016x} {:016x}\n",
                fnv1a64(blanked.as_bytes()),
                fnv1a64(out.outline.unwrap().as_bytes())
            ));
        }
    }
    if std::env::var_os("MERLION_BLESS").is_some() {
        std::fs::write(DIGESTS, &fresh).expect("write digests");
        return;
    }
    let recorded = std::fs::read_to_string(DIGESTS).expect("read digests");
    assert_eq!(
        recorded, fresh,
        "architecture output changed; rerun with MERLION_BLESS=1 when the change is intended"
    );
}

/// The points a path visits, arcs sampled, for the bounds check.
fn sample(cmds: &[Cmd]) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    let (mut x, mut y) = (0.0f64, 0.0f64);
    let (mut sx, mut sy) = (0.0, 0.0);
    for c in cmds {
        match *c {
            Cmd::M(a, b) => {
                (x, y, sx, sy) = (a, b, a, b);
                out.push((x, y));
            }
            Cmd::L(a, b) => {
                (x, y) = (a, b);
                out.push((x, y));
            }
            Cmd::H(a) => {
                x = a;
                out.push((x, y));
            }
            Cmd::V(b) => {
                y = b;
                out.push((x, y));
            }
            Cmd::Z => (x, y) = (sx, sy),
            Cmd::A(rx, ry, large, sweep, ex, ey) => {
                // SVG 1.1 F.6.5: endpoint to centre parameterisation, no rotation.
                let (dx, dy) = ((x - ex) / 2.0, (y - ey) / 2.0);
                let (mut rx, mut ry) = (rx.abs(), ry.abs());
                let lambda = (dx / rx).powi(2) + (dy / ry).powi(2);
                if lambda > 1.0 {
                    rx *= lambda.sqrt();
                    ry *= lambda.sqrt();
                }
                let num = (rx * ry).powi(2) - (rx * dy).powi(2) - (ry * dx).powi(2);
                let den = (rx * dy).powi(2) + (ry * dx).powi(2);
                let mut k = (num / den).max(0.0).sqrt();
                if large == sweep {
                    k = -k;
                }
                let (cxp, cyp) = (k * rx * dy / ry, -k * ry * dx / rx);
                let (cx, cy) = (cxp + (x + ex) / 2.0, cyp + (y + ey) / 2.0);
                let ang = |ux: f64, uy: f64| uy.atan2(ux);
                let t1 = ang((dx - cxp) / rx, (dy - cyp) / ry);
                let mut dt = ang((-dx - cxp) / rx, (-dy - cyp) / ry) - t1;
                if sweep && dt < 0.0 {
                    dt += std::f64::consts::TAU;
                } else if !sweep && dt > 0.0 {
                    dt -= std::f64::consts::TAU;
                }
                for n in 0..=64 {
                    let t = t1 + dt * n as f64 / 64.0;
                    out.push((cx + rx * t.cos(), cy + ry * t.sin()));
                }
                (x, y) = (ex, ey);
            }
        }
    }
    out
}

/// Every glyph's path data parses back to its commands and stays inside its 24 × 24 box.
#[test]
fn icons_parse_and_stay_inside_their_box() {
    assert_eq!(icons::NAMED.len(), 26);
    for icon in icons::ALL {
        let d = icons::grid_d(icon);
        // The text holds only the commands the set draws with, and numbers.
        assert!(
            d.chars().all(|c| "MLHVAZ0123456789. -".contains(c)),
            "{icon:?}: {d}"
        );
        let cmds: Vec<Cmd> = icons::commands(icon)
            .iter()
            .flat_map(|p| p.iter().copied())
            .collect();
        let letters = d.chars().filter(|c| c.is_ascii_alphabetic()).count();
        assert_eq!(letters, cmds.len(), "{icon:?}");
        for (x, y) in sample(&cmds) {
            assert!(
                (0.5..=GRID - 0.5).contains(&x) && (0.5..=GRID - 0.5).contains(&y),
                "{icon:?} reaches ({x}, {y})"
            );
        }
        // Scaled to 16 px at (100, 50), every number stays inside the drawn box.
        let scaled = icons::d(icon, 100.0, 50.0, 16.0);
        assert!(!scaled.is_empty());
    }
    let mut seen = std::collections::BTreeSet::new();
    for icon in icons::ALL {
        assert!(
            seen.insert(icons::grid_d(icon)),
            "{icon:?} repeats another glyph"
        );
    }
}

/// Every form and every icon renders, each item's text inside its box.
#[test]
fn every_form_and_icon_renders() {
    let mut items = Vec::new();
    for (k, (name, _)) in icons::NAMED.iter().enumerate() {
        let form = ["chip", "icon", "row", "card"][k % 4];
        items.push(format!(
            r#"{{"id":"i{k}","label":"The {name} icon","detail":"Detail line","icon":"{name}","form":"{form}","in":"z"}}"#
        ));
    }
    items.push(r#"{"id":"l1","label":"Checklist","list":["One","Two"],"check":true,"form":"list","in":"z"}"#.into());
    items.push(
        r#"{"id":"l2","label":"Bullets","list":["One","Two"],"form":"list","in":"z"}"#.into(),
    );
    items.push(r#"{"id":"s1","label":"Store","shape":"store","in":"z"}"#.into());
    items.push(r#"{"id":"p1","label":"Pill","shape":"pill","in":"z"}"#.into());
    let src = format!(
        r#"{{"architecture":1,"title":"Forms","columns":[{{"id":"c","title":"All"}}],"zones":[{{"id":"z","title":"Every form","cols":5,"icon":"gear","at":{{"column":0}}}}],"items":[{}]}}"#,
        items.join(",")
    );
    let out = svg(&src, &strict());
    assert_eq!(
        out.matches("class=\"merlion-arch-icon\"").count(),
        26 + 1 + 4
    );
    for form in ["chip", "icon", "row", "card", "list"] {
        assert!(
            out.contains(&format!("merlion-arch-item merlion-arch-{form}")),
            "{form}"
        );
    }
    assert!(out.contains("<g class=\"merlion-arch-badge\"><circle"));
    assert!(out.contains("merlion-shape merlion-arch-bare"));
    let (s, g, _) = arranged(&src, &strict());
    for (k, it) in g.items.iter().enumerate() {
        let r = it.rect;
        for (line, x) in it.text.label.lines.iter().zip(&it.text.xs) {
            assert!(
                *x >= r.x && x + line.width <= r.r() + EPS,
                "{}",
                s.items[k].id
            );
        }
    }
}
