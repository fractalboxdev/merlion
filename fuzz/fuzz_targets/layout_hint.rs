//! The layout hint parser (specs/security.md#fuzzing): no panic, and a hint it rejects
//! returns `I022` while the diagram still renders.
#![no_main]

use libfuzzer_sys::fuzz_target;
use merlion_render::layout::hint;
use merlion_render::{render, RenderOptions};

fuzz_target!(|text: &str| {
    let mut opts = RenderOptions::default();
    let limits = opts.limits;
    let parsed = hint::parse(text, limits.nodes, limits.layers, limits.input_bytes);
    opts.hint = Some(text.to_string());
    let result = render("flowchart LR\n a --> b --> c\n a --> c\n", &opts);
    assert!(result.svg.is_some(), "{:?}", result.diagnostics);
    if parsed.is_none() {
        assert!(
            result.diagnostics.iter().any(|d| d.code == "I022"),
            "{:?}",
            result.diagnostics
        );
    }
});
