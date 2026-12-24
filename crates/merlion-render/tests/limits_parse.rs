//! Inputs under the size limit whose cost or output grew quadratically, or without a
//! bound (specs/architecture.md#boundaries).

use std::time::Instant;

use merlion_render::{render, RenderOptions, Severity};

fn codes(source: &str) -> Vec<&'static str> {
    render(source, &RenderOptions::default())
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code)
        .collect()
}

fn class_names(n: usize) -> String {
    (0..n)
        .map(|i| format!("c{i}"))
        .collect::<Vec<_>>()
        .join(",")
}

#[test]
fn flowchart_class_names_are_bounded() {
    let at = format!(
        "flowchart LR\n a:::c1\n classDef {} fill:#f00\n",
        class_names(2_000)
    );
    assert_eq!(codes(&at), Vec::<&str>::new());
    let over = format!(
        "flowchart LR\n a\n classDef {} fill:#f00\n",
        class_names(2_001)
    );
    assert_eq!(codes(&over), ["E004"]);
}

#[test]
fn state_class_names_are_bounded() {
    let at = format!(
        "stateDiagram-v2\n a:::c1\n classDef {} fill:#f00\n",
        class_names(2_000)
    );
    assert_eq!(codes(&at), Vec::<&str>::new());
    let over = format!(
        "stateDiagram-v2\n a\n classDef {} fill:#f00\n",
        class_names(2_001)
    );
    assert_eq!(codes(&over), ["E004"]);
}

#[test]
fn a_repeated_class_name_still_merges() {
    let svg = render(
        "flowchart LR\n a:::x\n classDef x fill:#f00\n classDef y,x stroke:#00f\n",
        &RenderOptions::default(),
    )
    .svg
    .unwrap();
    assert!(svg.contains("#f00") || svg.contains("#ff0000"));
    assert!(svg.contains("#00f") || svg.contains("#0000ff"));
}

#[test]
fn sequence_sections_count_against_the_row_limit() {
    for (open, word) in [("alt", "else"), ("par", "and"), ("critical", "option")] {
        let body = |n: usize| {
            format!(
                "sequenceDiagram\n a->>b: x\n {open} y\n{} end\n",
                format!(" {word} z\n").repeat(n)
            )
        };
        // The message and the fragment take a row each.
        assert_eq!(codes(&body(3_998)), Vec::<&str>::new(), "{word}");
        assert_eq!(codes(&body(3_999)), ["E004"], "{word}");
    }
}

#[test]
fn front_matter_duplicate_keys_are_found_without_a_scan_per_key() {
    let keys: String = (0..90_000).map(|i| format!("k{i}: v\n")).collect();
    let source = format!("---\n{keys}---\nflowchart LR\n a\n");
    assert!(source.len() < 1 << 20);
    let start = Instant::now();
    assert_eq!(codes(&source), Vec::<&str>::new());
    let secs = start.elapsed().as_secs();
    assert!(secs < 15, "took {secs} s");
    let duplicate = "---\nk: v\nk: v\n---\nflowchart LR\n a\n";
    assert_eq!(codes(duplicate), ["E011"]);
}

/// One op per (id, name) pair would be 400 million here, and exhaust memory.
#[test]
fn a_class_statement_is_not_expanded_into_every_pair() {
    let ids: Vec<String> = (0..20_000).map(|i| format!("i{i}")).collect();
    let ids = ids.join(",");
    for header in ["flowchart LR", "stateDiagram-v2"] {
        let source = format!("{header}\n a\n class a,{ids} {}\n", class_names(20_000));
        assert!(source.len() < 1 << 20);
        let start = Instant::now();
        assert_eq!(codes(&source), Vec::<&str>::new(), "{header}");
        let secs = start.elapsed().as_secs();
        assert!(secs < 15, "{header}: took {secs} s");
    }
}

#[test]
fn a_class_statement_reports_overflow_by_overflowing_name_then_id() {
    for header in ["flowchart LR", "stateDiagram-v2"] {
        // `b` has one class already, so it overflows one name before `a` does.
        let source = format!(
            "{header}\n a\n b\n class b z\n class a,b,a {}\n",
            class_names(40)
        );
        let messages: Vec<String> = render(&source, &RenderOptions::default())
            .diagnostics
            .iter()
            .filter(|d| d.code == "W020")
            .map(|d| d.message.chars().take(3).collect())
            .collect();
        assert_eq!(messages, ["`b`", "`a`"], "{header}");
    }
}
