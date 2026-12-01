//! Gantt acceptance through the public core API, shared by native and WASM callers.

use merlion_render::{check, outline, render, RenderError, RenderOptions, Severity};

const DELIVERY: &str = include_str!("fixtures/gantt/delivery.mmd");
const LINKS: &str = include_str!("fixtures/gantt/links.mmd");

#[test]
fn delivery_schedule_renders_through_the_public_api() {
    let out = render(
        DELIVERY,
        &RenderOptions {
            strict: true,
            ..Default::default()
        },
    );
    assert_eq!(out.error, None, "{:?}", out.diagnostics);
    let svg = out.svg.expect("static SVG");
    assert!(svg.contains("merlion-gantt"));
    assert!(svg.contains("role=\"img\""));
    assert!(svg.contains("<title"));
    assert!(svg.contains("<desc"));
    for id in ["api", "review", "release"] {
        assert!(svg.contains(&format!("data-merlion-id=\"{id}\"")), "{id}");
    }
    let text = out.outline.expect("accessible schedule");
    for label in [
        "Build",
        "API complete",
        "Review",
        "Release",
        "2026-10-01",
        "2026-10-08",
        "2026-10-13",
    ] {
        assert!(text.contains(label), "{label}: {text}");
    }
    assert_eq!(outline(DELIVERY).unwrap(), text);
    assert!(!check(DELIVERY, true)
        .iter()
        .any(|d| d.severity == Severity::Error));
}

#[test]
fn repeated_and_self_hinted_renders_have_identical_bytes() {
    let opts = RenderOptions::default();
    let first = render(DELIVERY, &opts);
    assert_eq!(first.error, None, "{:?}", first.diagnostics);
    let svg = first.svg.unwrap();
    assert_eq!(render(DELIVERY, &opts).svg.as_deref(), Some(svg.as_str()));
    assert_eq!(
        render(
            DELIVERY,
            &RenderOptions {
                hint: Some(svg.clone()),
                ..opts
            }
        )
        .svg
        .as_deref(),
        Some(svg.as_str())
    );
}

#[test]
fn mandatory_gantt_work_respects_the_fuel_budget() {
    let out = render(
        DELIVERY,
        &RenderOptions {
            fuel: 0,
            ..Default::default()
        },
    );
    assert!(matches!(
        out.error,
        Some(RenderError::TooLarge { what: "fuel" })
    ));
    assert!(out.svg.is_none());
}

#[test]
fn unsupported_schedule_statements_have_source_locations() {
    let out = render(
        "gantt\n  unsupportedDirective value\n",
        &RenderOptions::default(),
    );
    assert!(out.svg.is_none());
    assert!(
        out.diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error && d.span.line == 2 && d.span.column > 0),
        "{:?}",
        out.diagnostics
    );
}

#[test]
fn untrusted_titles_and_task_labels_remain_inert_svg_text() {
    let src = "gantt\n title <script>alert(1)</script> & schedule\n todayMarker off\n Task <img src=x onerror=alert(1)> :x, 2026-10-01, 1d\n";
    let out = render(src, &RenderOptions::default());
    assert_eq!(out.error, None, "{:?}", out.diagnostics);
    let svg = out.svg.unwrap();
    assert!(!svg.contains("<script>"));
    assert!(!svg.contains("<img"));
    assert!(!svg.contains("<foreignObject"));
    assert!(svg.contains("&lt;script&gt;"));
    assert!(svg.contains("&lt;img"));
}

/// A linked task's group sits inside `<a href>`: its shape and label are one link, for a
/// span, a milestone and a marker, with the URL escaped. Unlinked tasks stay bare.
#[test]
fn linked_tasks_render_inside_one_link_each() {
    let out = render(
        LINKS,
        &RenderOptions {
            strict: true,
            ..Default::default()
        },
    );
    assert_eq!(out.error, None, "{:?}", out.diagnostics);
    let svg = out.svg.expect("static SVG");
    let linked = |id: &str| -> Option<&str> {
        let at = svg.find(&format!("data-merlion-id=\"{id}\""))?;
        let open = svg[..at].rfind('<')?;
        let before = &svg[..open];
        before.ends_with('>').then_some(())?;
        let a = before.rfind("<a ")?;
        (!before[a..].contains("</a>")).then(|| before[a..].split('"').nth(1).unwrap_or(""))
    };
    assert_eq!(linked("api_1"), Some("https://example.com/demo/pull/42"));
    assert_eq!(
        linked("api_2"),
        Some("https://example.com/demo/issues/7?view=board&amp;sort=new")
    );
    assert_eq!(
        linked("launch"),
        linked("api_2"),
        "a milestone links like a span"
    );
    assert_eq!(
        linked("freeze"),
        Some("/guides/gantt-diagrams/"),
        "a marker links like a span"
    );
    assert_eq!(linked("notes"), Some("https://example.com/demo/notes"));
    assert_eq!(svg.matches("<a ").count(), 5);
    assert_eq!(
        svg.matches("</g></a>").count(),
        5,
        "each link closes right after its task group"
    );
    for id in ["api_1", "api_2", "launch", "freeze", "notes"] {
        let at = svg.find(&format!("data-merlion-id=\"{id}\"")).unwrap();
        let group_end = at + svg[at..].find("</g>").unwrap();
        assert!(
            svg[at..group_end].contains("merlion-shape"),
            "{id}: the shape is inside the link"
        );
        assert!(
            svg[at..group_end].contains("merlion-gantt-task-text"),
            "{id}: the label is inside the link"
        );
    }
    // Without the clicks, the same schedule draws no link.
    let bare: String = LINKS
        .lines()
        .filter(|l| !l.trim_start().starts_with("click"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!render(&bare, &RenderOptions::default())
        .svg
        .unwrap()
        .contains("<a "));
}

/// The SVG checks a link's URL again, so a model built without the parser cannot carry a
/// rejected scheme into the output; it reports `W013` instead.
#[test]
fn a_model_link_outside_the_accepted_schemes_draws_no_link() {
    use merlion_render::diag::Diagnostics;
    use merlion_render::fuel::Fuel;
    use merlion_render::layout::layout_gantt;
    use merlion_render::model::{gantt::Gantt, Diagram, Link};
    let Ok(Diagram::Gantt(mut g)) = merlion_render::parse::parse(
        LINKS,
        &merlion_render::parse::ParseOptions {
            strict: false,
            limits: Default::default(),
        },
        &mut Diagnostics::new(false),
    ) else {
        panic!("links fixture parses")
    };
    for (i, t) in g.tasks.iter_mut().enumerate() {
        t.link = Some(Link {
            url: String::from(if i == 0 {
                "javascript:alert(1)"
            } else {
                "https://example.com/ok"
            }),
            target_blank: i == 1,
            tooltip: None,
        });
    }
    let g: Gantt = g;
    let opts = RenderOptions::default();
    let mut diags = Diagnostics::new(false);
    let geom = layout_gantt(&g, &opts, &mut Fuel::new(opts.fuel), &mut diags).expect("layout");
    let svg = merlion_render::svg::draw_gantt(&g, &geom, &opts, "m1", &mut diags).svg;
    assert!(!svg.contains("javascript:"), "{svg}");
    assert_eq!(svg.matches("<a ").count(), g.tasks.len() - 1);
    assert_eq!(
        svg.matches(" target=\"_blank\" rel=\"noopener noreferrer\"")
            .count(),
        1
    );
    assert!(diags.items.iter().any(|d| d.code == "W013"));
}
