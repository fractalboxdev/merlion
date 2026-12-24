//! Seeded mutation test of every input format through the whole pipeline
//! (specs/security.md#fuzzing): gantt, quadrant, flowchart, sequence and state sources,
//! chart, layer-map and architecture JSON, front matter, `%%{init}%%` directives and
//! Markdown fences. No input panics, and every SVG produced is well formed and passes the
//! output-safety checker. The generator is a fixed xorshift, so every run checks the same
//! cases.

mod fixture_support;
mod svg_support;

use std::panic::{catch_unwind, AssertUnwindSafe};

use fixture_support::{fixtures, root_id, Format};
use merlion_render::{
    check, check_architecture, check_chart, check_layer_map, outline, RenderOptions,
};
use svg_support::{assert_safe, assert_well_formed, markup_only};

/// Mutants per seed group; the debug-build runtime scales with it.
const CASES: usize = 170;
/// Mutants longer than this are cut, so duplication cannot grow a case without bound.
const MAX_BYTES: usize = 16 * 1024;

const DICT: &[&str] = &[
    "\n",
    " ",
    "\t",
    ":",
    ":::",
    ",",
    ";",
    "[",
    "]",
    "{",
    "}",
    "(",
    ")",
    "\"",
    "'",
    "`",
    "\\",
    "<",
    ">",
    "&",
    "#",
    "|",
    "%%",
    "-->",
    "]]>",
    "<script>",
    "</style>",
    "javascript:alert(1)",
    "url(#x)",
    "\u{0}",
    "\u{b}",
    "\u{202e}",
    "\u{feff}",
    "é",
    "漢",
    "🦁",
    "0",
    "-1",
    "1e308",
    "-1e308",
    "1e999",
    "NaN",
    "null",
    "true",
    "9223372036854775807",
    "99999999999999999999",
    "0.0000000001",
    "9999-12-31",
    "0001-01-01",
    "\n---\n",
    "\n```\n",
    "\n```mermaid\n",
    "~~~",
    "%%{init: {",
    "}}%%",
    "\"config\":",
    "config:\n  ",
    "title: ",
    "&a ",
    "*a",
    "!!str ",
    "\n    ",
    "section ",
    "after ",
    "until ",
    "dateFormat ",
    "axisFormat %",
    "tickInterval 1millisecond\n",
    "excludes weekends\n",
    "click a href \"x\"\n",
    "classDef a fill:#f00,stroke-width:9999px\n",
    "quadrant-1 ",
    "radius: ",
];

const PREAMBLES: &[&str] = &[
    "---\ntitle: \"A <b> & c\"\ndisplayMode: compact\nconfig:\n  theme: dark\n  gantt:\n    topAxis: true\n    axisFormat: \"%d\"\n    tickInterval: 1week\n  flowchart:\n    curve: basis\n    nodeSpacing: 10\n  quadrantChart:\n    chartWidth: 400\n    pointRadius: 9\n  themeVariables:\n    quadrant1Fill: \"#ff0000\"\n  layout: elk\n---\n",
    "%%{init: {\"theme\": \"dark\", \"flowchart\": {\"curve\": \"step\", \"rankSpacing\": 90}, \"gantt\": {\"displayMode\": \"compact\"}, \"quadrantChart\": {\"chartHeight\": 300}, \"themeVariables\": {\"quadrantPointFill\": \"#123456\"}, \"securityLevel\": \"loose\", \"a\": [1, [2, {\"b\": null}]]}}%%\n",
    "```mermaid\n",
    "```mermaid\n---\naccTitle: t\naccDescr: [a, b]\n---\n%%{ initialize: {'sequence': {'mirrorActors': false}} }%%\n",
];

fn rng(state: &mut u64) -> u64 {
    *state ^= *state >> 12;
    *state ^= *state << 25;
    *state ^= *state >> 27;
    state.wrapping_mul(0x2545_f491_4f6c_dd1d)
}

fn pick(st: &mut u64, n: usize) -> usize {
    (rng(st) % n.max(1) as u64) as usize
}

fn floor(s: &str, mut i: usize) -> usize {
    i = i.min(s.len());
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// Text that stays inside a JSON string, so a spec mutant still parses.
const WORDS: &[&str] = &[
    "<script>",
    "</style>",
    "&amp;",
    "]]>",
    "url(#x)",
    "javascript:alert(1)",
    "\\u0000",
    "\\u202e",
    "\\n",
    "\\\"",
    "é漢🦁",
    "onload=",
    " a very long label that has to wrap onto several lines ",
];

const NUMBERS: &[&str] = &[
    "0",
    "1",
    "-1",
    "65",
    "4097",
    "4294967296",
    "1e308",
    "99999999999999999999",
];

/// Replaces the first run of digits at or after `at` with a boundary value.
fn boundary_number(s: &mut String, at: usize, st: &mut u64) {
    if let Some(i) = s[at..].find(|c: char| c.is_ascii_digit()) {
        let from = at + i;
        let len = s[from..]
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(s.len() - from);
        s.replace_range(from..from + len, NUMBERS[pick(st, NUMBERS.len())]);
    }
}

/// Edits that mostly keep the input valid, so that mutants reach layout and drawing:
/// hostile text inside a string or at the end of a line, a boundary number, or a line
/// removed or repeated.
fn gentle(s: &mut String, st: &mut u64) {
    let at = floor(s, pick(st, s.len() + 1));
    let line_start = s[..at].rfind('\n').map_or(0, |i| i + 1);
    let line_end = s[at..].find('\n').map_or(s.len(), |i| at + i + 1);
    match pick(st, 4) {
        0 => {
            let word = WORDS[pick(st, WORDS.len())];
            match s[at..].find(": \"") {
                Some(i) => s.insert_str(at + i + 3, word),
                None => s.insert_str(floor(s, line_end.saturating_sub(1)), word),
            }
        }
        1 => boundary_number(s, at, st),
        2 => s.replace_range(line_start..line_end, ""),
        _ => {
            let line = s[line_start..line_end].to_string();
            s.insert_str(line_start, &line);
        }
    }
}

/// Raw edits: any bytes anywhere.
fn rough(s: &mut String, seeds: &[String], st: &mut u64) {
    for _ in 0..1 + pick(st, 5) {
        let at = floor(s, pick(st, s.len() + 1));
        let end = floor(s, at + pick(st, 80));
        match pick(st, 8) {
            0 | 1 => s.insert_str(at, DICT[pick(st, DICT.len())]),
            2 => s.replace_range(at..end, DICT[pick(st, DICT.len())]),
            3 => s.replace_range(at..end, ""),
            4 => {
                let chunk = s[at..end].repeat(1 + pick(st, 20));
                s.insert_str(at, &chunk);
            }
            // A line or fragment of another seed of the same format.
            5 => {
                let other = &seeds[pick(st, seeds.len())];
                let a = floor(other, pick(st, other.len() + 1));
                let b = floor(other, a + pick(st, 200));
                s.insert_str(at, &other[a..b]);
            }
            6 => boundary_number(s, at, st),
            _ => s.truncate(at),
        }
    }
}

fn mutate(seeds: &[String], case: usize, st: &mut u64) -> String {
    let mut s = seeds[pick(st, seeds.len())].clone();
    if case % 2 == 0 {
        for _ in 0..1 + pick(st, 3) {
            gentle(&mut s, st);
        }
    } else {
        rough(&mut s, seeds, st);
    }
    let end = floor(&s, MAX_BYTES);
    s.truncate(end);
    s
}

fn options(st: &mut u64) -> RenderOptions {
    let mut opts = RenderOptions {
        // Bounds the work of one case; exhausted fuel is a path worth reaching too.
        fuel: [1_000, 50_000, 1_000_000, 1_000_000, 1_000_000][pick(st, 5)],
        strict: pick(st, 8) == 0,
        ..RenderOptions::default()
    };
    if pick(st, 8) == 0 {
        opts.target_width = [0.0, 1.0, 100_000.0, f64::NAN, f64::INFINITY, -5.0][pick(st, 6)];
        opts.max_aspect = [0.0, f64::NAN, 1e9][pick(st, 3)];
        opts.wrap_width = [0.0, 1.0, f64::NAN, 1e9][pick(st, 4)];
        opts.font_size = [0.0, 1.0, 1000.0, f64::NAN][pick(st, 4)];
    }
    opts
}

fn run(format: Format, source: &str, opts: &RenderOptions) -> bool {
    match format {
        Format::Chart => drop(check_chart(source, opts.strict)),
        Format::LayerMap => drop(check_layer_map(source, opts.strict)),
        Format::Architecture => drop(check_architecture(source, opts.strict)),
        _ => {
            drop(check(source, opts.strict));
            drop(outline(source));
        }
    }
    let Some(svg) = format.render(source, opts).svg else {
        return false;
    };
    assert_well_formed(&svg);
    assert_safe(&markup_only(&svg), root_id(&svg));
    true
}

fn drive(format: Format, seeds: &[String], seed: u64) {
    let mut st = seed;
    let mut rendered = 0usize;
    for case in 0..CASES {
        let source = mutate(seeds, case, &mut st);
        let opts = options(&mut st);
        match catch_unwind(AssertUnwindSafe(|| run(format, &source, &opts))) {
            Ok(drawn) => rendered += usize::from(drawn),
            Err(_) => panic!("{format:?} case {case} failed on:\n{source:?}\n{opts:?}"),
        }
    }
    // Mutants that all fail to parse would leave layout and drawing untested.
    assert!(
        rendered > CASES / 20,
        "{format:?}: only {rendered} rendered"
    );
}

fn seeds(format: Format) -> Vec<String> {
    fixtures(format).into_iter().map(|(_, s)| s).collect()
}

macro_rules! mutation_tests {
    ($($name:ident: $format:ident = $seed:expr;)*) => {$(
        #[test]
        fn $name() {
            drive(Format::$format, &seeds(Format::$format), $seed);
        }
    )*};
}

mutation_tests! {
    flowchart_mutants: Flowchart = 0x9e37_79b9_7f4a_7c15;
    sequence_mutants: Sequence = 0x6a09_e667_f3bc_c909;
    state_mutants: State = 0xbb67_ae85_84ca_a73b;
    gantt_mutants: Gantt = 0x3c6e_f372_fe94_f82b;
    quadrant_mutants: Quadrant = 0xa54f_f53a_5f1d_36f1;
    chart_mutants: Chart = 0x510e_527f_ade6_82d1;
    layer_map_mutants: LayerMap = 0x9b05_688c_2b3e_6c1f;
    architecture_mutants: Architecture = 0x1f83_d9ab_fb41_bd6b;
}

/// Front matter, init directives and Markdown fences, in front of real diagrams of every
/// type the `render` entry point detects.
#[test]
fn preamble_mutants() {
    let bodies = [
        "flowchart LR\n a[A] --> b{B}\n",
        "sequenceDiagram\n a->>b: hi\n",
        "stateDiagram-v2\n [*] --> a\n",
        "gantt\n dateFormat YYYY-MM-DD\n T: t, 2026-01-01, 3d\n",
        "quadrantChart\n A: [0.5, 0.5]\n",
    ];
    let mut all = Vec::new();
    for preamble in PREAMBLES {
        for body in bodies {
            all.push(format!("{preamble}{body}"));
        }
    }
    drive(Format::Flowchart, &all, 0x5be0_cd19_137e_2179);
}
