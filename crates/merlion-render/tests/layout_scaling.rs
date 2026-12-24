//! Fuel ceilings on generated large inputs (specs/adr/0008-deterministic-work-budget.md).
//! Fuel counts are deterministic, so a ceiling catches a path that scales worse than it
//! did without timing anything. Ceilings are about 1.25 times the measured use; raise
//! one only with a reason.

use merlion_render::{render, RenderOptions, RenderResult};

struct Lcg(u64);

impl Lcg {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % n
    }
}

/// `n` nodes and `3n / 2` edges, pointing from the lower id to the higher unless
/// `cyclic`.
fn graph(n: usize, cyclic: bool) -> String {
    let mut rng = Lcg(n as u64);
    let mut s = String::from("flowchart TD\n");
    for i in 0..n {
        s += &format!("n{i}[node {i}]\n");
    }
    for _ in 0..n * 3 / 2 {
        let (mut a, mut b) = (rng.below(n), rng.below(n));
        if a > b && !cyclic {
            (a, b) = (b, a);
        }
        if a != b {
            s += &format!("n{a} --> n{b}\n");
        }
    }
    s
}

fn draw(source: &str, width: f64, fuel: u64) -> RenderResult {
    let opts = RenderOptions {
        target_width: width,
        fuel,
        ..RenderOptions::default()
    };
    let r = render(source, &opts);
    assert!(r.svg.is_some(), "{:?}", r.error);
    r
}

fn within(r: &RenderResult, ceiling: u64) {
    println!("fuel_used {} (ceiling {ceiling})", r.fuel_used);
    assert!(r.fuel_used <= ceiling, "{} > {ceiling}", r.fuel_used);
}

/// Far more than any of these needs, so nothing is cut short.
const AMPLE: u64 = 1_000_000_000_000;

#[test]
fn container_fit_on_a_large_dag() {
    // Most candidates are provably too wide and are not laid out.
    within(&draw(&graph(500, false), 720.0, AMPLE), CEILING_DAG);
}

#[test]
fn crossing_refinement_on_a_cyclic_graph() {
    within(&draw(&graph(500, true), 720.0, AMPLE), CEILING_CYCLIC);
}

#[test]
fn hopeless_sequence_fit_skips_the_wrap_search() {
    let mut rng = Lcg(3);
    let mut s = String::from("sequenceDiagram\n");
    for i in 0..4_000 {
        let (a, b) = (rng.below(8), rng.below(8));
        s += &format!("p{a}->>p{b}: request the current configuration number {i}\n");
    }
    let free = draw(&s, 100_000.0, AMPLE);
    let narrow = draw(&s, 720.0, AMPLE);
    within(&narrow, CEILING_SEQUENCE);
    // The gap fit only: no wrap step, and the probe at the narrowest wrap draws nothing.
    // Measuring once more would nearly double the fuel.
    assert!(narrow.fuel_used < free.fuel_used * 6 / 5);
}

#[test]
fn parallel_labelled_edges_are_placed_within_the_default_fuel() {
    let mut s = String::from("flowchart TD\n");
    for i in 0..64 {
        s += &format!("A -->|edge label {i}| B\n");
    }
    let r = draw(&s, 720.0, RenderOptions::default().fuel);
    within(&r, CEILING_PARALLEL);
    assert!(r.diagnostics.iter().all(|d| d.code != "I036"));
    let chips = label_chips(r.svg.as_deref().unwrap_or_default());
    assert_eq!(chips.len(), 64);
    for (i, a) in chips.iter().enumerate() {
        for b in &chips[i + 1..] {
            let apart = a.0 >= b.2 || b.0 >= a.2 || a.1 >= b.3 || b.1 >= a.3;
            assert!(apart, "{a:?} overlaps {b:?}");
        }
    }
}

/// The edge label rectangles of `svg`, as `(x0, y0, x1, y1)`.
fn label_chips(svg: &str) -> Vec<(f64, f64, f64, f64)> {
    svg.split("<rect class=\"merlion-edge-label-bg")
        .skip(1)
        .map(|tail| {
            let tag = tail.split('>').next().unwrap_or_default();
            let of = |name: &str| -> f64 {
                let from = tag.split(&format!(" {name}=\"")).nth(1).unwrap_or_default();
                from.split('"').next().unwrap_or_default().parse().unwrap()
            };
            let (x, y) = (of("x"), of("y"));
            (x, y, x + of("width"), y + of("height"))
        })
        .collect()
}

#[test]
fn running_out_of_optional_fuel_is_reported_once() {
    let source = graph(100, true);
    let full = draw(&source, 720.0, AMPLE);
    assert!(full.diagnostics.iter().all(|d| d.code != "I036"));
    // Enough for the mandatory phases, not for every optional pass.
    let short = draw(&source, 720.0, full.fuel_used - 1);
    let told = short.diagnostics.iter().filter(|d| d.code == "I036");
    assert_eq!(told.count(), 1);
}

const CEILING_DAG: u64 = 48_000_000;
const CEILING_CYCLIC: u64 = 43_000_000;
const CEILING_SEQUENCE: u64 = 250_000;
const CEILING_PARALLEL: u64 = 9_000_000;
