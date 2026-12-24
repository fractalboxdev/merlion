//! Every fixture of every diagram, chart and map format renders to an SVG that passes the
//! well-formedness and output-safety checkers (specs/security.md#output). The fixture
//! directories are read at run time, so a new fixture is covered without listing it here.

mod fixture_support;
mod svg_support;

use fixture_support::{fixtures, root_id, Format};
use merlion_render::RenderOptions;
use svg_support::{assert_safe, assert_well_formed, markup_only};

#[test]
fn every_fixture_renders_safe_well_formed_svg() {
    let mut failures = Vec::new();
    for format in Format::ALL {
        let all = fixtures(format);
        assert!(!all.is_empty(), "{format:?} has no fixtures");
        for (name, source) in all {
            let result = format.render(&source, &RenderOptions::default());
            let Some(svg) = result.svg else {
                failures.push(format!("{name}: {:?}", result.diagnostics));
                continue;
            };
            let checked = std::panic::catch_unwind(|| {
                assert_well_formed(&svg);
                assert_safe(&markup_only(&svg), root_id(&svg));
            });
            if checked.is_err() {
                failures.push(format!("{name}: unsafe or malformed SVG"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
