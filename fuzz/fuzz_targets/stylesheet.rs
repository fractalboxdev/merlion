//! The stylesheet compiler (specs/security.md#fuzzing): limits return `E013`, compiled
//! page CSS keeps the allowed shapes, and it compiles to itself.
#![no_main]

#[path = "../../crates/merlion-render/tests/stylesheet_support/mod.rs"]
mod stylesheet_support;

use libfuzzer_sys::fuzz_target;
use merlion_render::stylesheet::{compile, StylesheetLimits};
use stylesheet_support::assert_page_css_safe;

fuzz_target!(|css: &str| {
    let limits = StylesheetLimits::default();
    let (sheet, diags) = compile(css, &limits);
    let Some(sheet) = sheet else {
        assert!(diags.items.iter().any(|d| d.code == "E013"));
        return;
    };
    let out = sheet.to_css();
    assert_page_css_safe(&out);
    let (again, diags) = compile(&out, &limits);
    assert_eq!(again.as_ref(), Some(&sheet));
    assert!(diags.items.is_empty(), "{:?}", diags.items);
});
