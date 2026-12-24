//! The front matter YAML subset (specs/security.md#fuzzing): no panic, and a body outside
//! the subset returns `E011` through `check`.
#![no_main]

use libfuzzer_sys::fuzz_target;
use merlion_render::parse::frontmatter::parse_yaml;
use merlion_render::{check, Limits};

fuzz_target!(|text: &str| {
    // A `---` line would close the block early and change what the body is.
    if text.split('\n').any(|line| line.trim_end() == "---") {
        return;
    }
    let body = format!("{text}\n");
    let rejected = parse_yaml(&body, 4, Limits::default().nesting).is_err();
    let diagnostics = check(&format!("---\n{body}---\nflowchart LR\n a\n"), false);
    if rejected {
        assert!(
            diagnostics.iter().any(|d| d.code == "E011"),
            "{diagnostics:?}"
        );
    }
});
