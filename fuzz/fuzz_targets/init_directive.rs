//! The `%%{init}%%` JSON parser (specs/security.md#fuzzing): no panic, and an input past
//! its depth or string limit returns `E012` through `check`.
#![no_main]

use libfuzzer_sys::fuzz_target;
use merlion_render::check;
use merlion_render::parse::directive::{parse_directive, JsonError};
use merlion_render::Limits;

fuzz_target!(|inner: &str| {
    // `}%%` would close the directive early and change what the body is.
    if inner.contains("}%%") {
        return;
    }
    let parsed = parse_directive(inner, 3, Limits::default().nesting, 4_096);
    let diagnostics = check(&format!("%%{{{inner}}}%%\nflowchart LR\n a\n"), false);
    if matches!(parsed, Err(JsonError::TooLarge { .. })) {
        assert!(
            diagnostics.iter().any(|d| d.code == "E012"),
            "{diagnostics:?}"
        );
    }
});
