//! (source, stylesheet), split at the first NUL byte, through the whole pipeline
//! (specs/security.md#fuzzing). A source that opens with `{` also goes to the JSON spec
//! renderers.
#![no_main]

#[path = "../../crates/merlion-render/tests/svg_support/mod.rs"]
mod svg_support;

use libfuzzer_sys::fuzz_target;
use merlion_render::stylesheet::{compile, StylesheetLimits};
use merlion_render::{
    render, render_architecture, render_chart, render_layer_map, RenderOptions, RenderResult,
};
use svg_support::{assert_safe, assert_well_formed, markup_only};

fn check(result: RenderResult) {
    let Some(svg) = result.svg else { return };
    assert_well_formed(&svg);
    let start = svg.find(" id=\"").expect("root id") + 5;
    let len = svg[start..].find('"').expect("closing quote");
    let markup = markup_only(&svg);
    assert_safe(&markup, &svg[start..start + len]);
    for reference in markup.split("url(#").skip(1) {
        let target = &reference[..reference.find(')').expect("closed url()")];
        assert!(
            svg.contains(&format!(" id=\"{target}\"")),
            "url(#{target}) names no element"
        );
    }
}

fuzz_target!(|data: &[u8]| {
    let mut parts = data.splitn(2, |&b| b == 0);
    let Ok(source) = std::str::from_utf8(parts.next().unwrap_or(&[])) else {
        return;
    };
    let css = String::from_utf8_lossy(parts.next().unwrap_or(&[]));
    let mut opts = RenderOptions {
        // Keeps one case fast; exhausted fuel is a path worth reaching too.
        fuel: 1_000_000,
        ..RenderOptions::default()
    };
    if let (Some(sheet), _) = compile(&css, &StylesheetLimits::default()) {
        let theme = sheet.theme_names().first().copied();
        opts.palette = sheet.palette(theme, theme);
    }
    check(render(source, &opts));
    if source.trim_start().starts_with('{') {
        check(render_chart(source, &opts));
        check(render_layer_map(source, &opts));
        check(render_architecture(source, &opts));
    }
});
