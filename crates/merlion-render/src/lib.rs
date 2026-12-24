//! Merlion renders Mermaid diagrams to static, themeable, accessible SVG.
//!
//! Pipeline (specs/architecture.md): parse → measure → layout → draw. Every stage is a
//! pure function of its inputs; identical source, options and hint give byte-identical
//! SVG on every target.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod architecture;
pub mod chart;
pub mod color;
pub mod diag;
pub mod fuel;
pub mod geometry;
pub mod ids;
pub mod json;
pub mod jsonspec;
pub mod layer_map;
pub mod layout;
pub mod math;
pub mod model;
pub mod numfmt;
pub mod options;
pub mod parse;
pub mod stylesheet;
pub mod svg;
pub mod text;

use alloc::string::String;
use alloc::vec::Vec;

pub use diag::{Diagnostic, Diagnostics, Severity, Span};
pub use options::{Direction, DirectionOption, EdgeStyle, FontMode, Limits, RenderOptions};

use model::Diagram;

/// Crate version, written as `data-merlion-version`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenderError {
    UnsupportedDiagram {
        header: String,
    },
    /// Parsing failed; the diagnostics say why.
    Parse,
    /// A limit or mandatory-phase fuel was exceeded (CLI exit code 3).
    TooLarge {
        what: &'static str,
    },
}

#[derive(Clone, Debug)]
pub struct RenderResult {
    pub svg: Option<String>,
    pub outline: Option<String>,
    pub diagnostics: Vec<Diagnostic>,
    pub error: Option<RenderError>,
    pub fuel_used: u64,
}

/// The `Error` diagnostic for a failure: `E002` parse, `E003` unsupported diagram,
/// `E004` a size limit or exhausted mandatory fuel (specs/parser.md#codes).
pub fn error_diagnostic(e: &RenderError) -> Diagnostic {
    let (code, message) = match e {
        RenderError::UnsupportedDiagram { header } if header.is_empty() => {
            ("E003", String::from("no supported diagram type found"))
        }
        RenderError::UnsupportedDiagram { header } => (
            "E003",
            alloc::format!("unsupported diagram type `{}`", diag::excerpt(header)),
        ),
        RenderError::TooLarge { what } => ("E004", alloc::format!("{} exceeds its limit", what)),
        RenderError::Parse => ("E002", String::from("the diagram failed to parse")),
    };
    Diagnostic {
        severity: Severity::Error,
        code,
        span: Span::default(),
        message,
        fix: None,
    }
}

/// Appends the diagnostic of `error` unless an `Error` diagnostic already explains it.
fn explain(diagnostics: &mut Vec<Diagnostic>, error: &RenderError) {
    if !diagnostics.iter().any(|d| d.severity == Severity::Error) {
        diagnostics.push(error_diagnostic(error));
    }
}

impl RenderResult {
    /// A failed result for an error found before the core runs (an input the caller
    /// refused to read, for example), with its diagnostic.
    pub fn from_error(error: RenderError) -> Self {
        Self::failed(error, Vec::new(), 0)
    }

    fn failed(error: RenderError, mut diagnostics: Vec<Diagnostic>, fuel_used: u64) -> Self {
        explain(&mut diagnostics, &error);
        RenderResult {
            svg: None,
            outline: None,
            diagnostics,
            error: Some(error),
            fuel_used,
        }
    }
}

fn parse_opts(opts: &RenderOptions) -> parse::ParseOptions {
    parse::ParseOptions {
        strict: opts.strict,
        limits: opts.limits,
    }
}

fn map_parse_error(e: parse::ParseError) -> RenderError {
    match e {
        parse::ParseError::UnsupportedDiagram { header } => {
            RenderError::UnsupportedDiagram { header }
        }
        parse::ParseError::Failed => RenderError::Parse,
        parse::ParseError::TooLarge { what } => RenderError::TooLarge { what },
    }
}

/// `I036` when the layout left optional work out for lack of fuel: the drawing is
/// valid, but a larger `fuel` may give a better one.
fn note_short_fuel(fuel: &fuel::Fuel, diags: &mut diag::Diagnostics) {
    if fuel.ran_short() {
        diags.emit_once(
            diag::Severity::Info,
            "I036",
            diag::Span::default(),
            "layout fuel ran out, so some optional improvement was skipped",
        );
    }
}

/// The SVG root id: the `id_prefix` when valid, else `m` + 8 hex of FNV-1a 64 over
/// (source, options, palette digest when a palette is given, layout). `layout` is the
/// drawn layout's hint string, not the input hint: re-rendering in place with the
/// previous SVG as the hint then reproduces the same bytes, because the same layout gives
/// the same id. With no palette nothing is hashed for it, so ids stay as they were.
/// `auto_tone: false` appends `|auto_tone=false` to the options key; the default adds
/// nothing.
pub fn diagram_id(source: &str, opts: &RenderOptions, layout: &str) -> String {
    if let Some(p) = &opts.id_prefix {
        if ids::is_valid_id_prefix(p) {
            return p.clone();
        }
    }
    let mut opt_key = alloc::format!(
        "{}|{}|{:?}|{:?}|{}|{}|{}|{}|{:?}|{}|{}|{}",
        opts.target_width,
        opts.max_aspect,
        opts.direction,
        opts.edge_style,
        opts.node_spacing,
        opts.rank_spacing,
        opts.stability,
        opts.fuel,
        opts.font,
        opts.font_size,
        opts.wrap_width,
        opts.background
    );
    if opts.gantt_window.is_some() || !opts.gantt_rows.is_empty() || !opts.gantt_details.is_empty()
    {
        opt_key.push_str(&alloc::format!(
            "|gantt={:?}{:?}{:?}",
            opts.gantt_window,
            opts.gantt_rows,
            opts.gantt_details
        ));
    }
    if !opts.auto_tone {
        opt_key.push_str("|auto_tone=false");
    }
    let digest = opts
        .palette
        .as_ref()
        .map(|p| alloc::format!("{:016x}", p.digest()));
    match &digest {
        Some(d) => ids::default_id(ids::fnv1a64_parts(&[
            source.as_bytes(),
            opt_key.as_bytes(),
            d.as_bytes(),
            layout.as_bytes(),
        ])),
        None => ids::default_id(ids::fnv1a64_parts(&[
            source.as_bytes(),
            opt_key.as_bytes(),
            layout.as_bytes(),
        ])),
    }
}

/// Renders one diagram. Never panics; failures are reported in `error` and `diagnostics`.
pub fn render(source: &str, opts: &RenderOptions) -> RenderResult {
    let mut diags = Diagnostics::with_limit(opts.strict, opts.limits.diagnostics);
    if source.len() > opts.limits.input_bytes {
        return RenderResult::failed(RenderError::TooLarge { what: "input" }, diags.items, 0);
    }
    let diagram = match parse::parse(source, &parse_opts(opts), &mut diags) {
        Ok(d) => d,
        Err(e) => return RenderResult::failed(map_parse_error(e), diags.items, 0),
    };
    if diags.has_errors() {
        return RenderResult::failed(RenderError::Parse, diags.items, 0);
    }
    let mut fuel = fuel::Fuel::new(opts.fuel);
    match &diagram {
        Diagram::Flowchart(chart) => {
            // Draw-time role work: one unit per class applied to an element and per
            // palette tone (specs/adr/0008-deterministic-work-budget.md).
            if fuel.burn(svg::role_units(chart, opts)).is_err() {
                return RenderResult::failed(
                    RenderError::TooLarge { what: "fuel" },
                    diags.items,
                    fuel.used(),
                );
            }
            let geom = match layout::layout_flowchart(chart, opts, &mut fuel, &mut diags) {
                Ok(g) => g,
                Err(layout::LayoutError::TooLarge { what }) => {
                    return RenderResult::failed(
                        RenderError::TooLarge { what },
                        diags.items,
                        fuel.used(),
                    )
                }
            };
            note_short_fuel(&fuel, &mut diags);
            let id = diagram_id(source, opts, &svg::layout_hint(chart, &geom));
            let out = svg::draw_flowchart(chart, &geom, opts, &id, &mut diags);
            if diags.has_errors() {
                return RenderResult::failed(RenderError::Parse, diags.items, fuel.used());
            }
            RenderResult {
                svg: Some(out.svg),
                outline: Some(out.outline),
                diagnostics: diags.items,
                error: None,
                fuel_used: fuel.used(),
            }
        }
        Diagram::Sequence(seq) => {
            let geom = match layout::layout_sequence(seq, opts, &mut fuel, &mut diags) {
                Ok(g) => g,
                Err(layout::LayoutError::TooLarge { what }) => {
                    return RenderResult::failed(
                        RenderError::TooLarge { what },
                        diags.items,
                        fuel.used(),
                    )
                }
            };
            note_short_fuel(&fuel, &mut diags);
            let id = diagram_id(source, opts, &svg::sequence::layout_hint(seq));
            let out = svg::draw_sequence(seq, &geom, opts, &id, &mut diags);
            if diags.has_errors() {
                return RenderResult::failed(RenderError::Parse, diags.items, fuel.used());
            }
            RenderResult {
                svg: Some(out.svg),
                outline: Some(out.outline),
                diagnostics: diags.items,
                error: None,
                fuel_used: fuel.used(),
            }
        }
        Diagram::Gantt(chart) => {
            if opts.gantt_window.is_some_and(|(a, b)| a >= b) {
                diags.emit(
                    diag::Severity::Error,
                    "E002",
                    diag::Span::default(),
                    "Gantt window end must follow its start",
                );
                return RenderResult::failed(RenderError::Parse, diags.items, fuel.used());
            }
            let geom = match layout::layout_gantt(chart, opts, &mut fuel, &mut diags) {
                Ok(g) => g,
                Err(layout::LayoutError::TooLarge { what }) => {
                    return RenderResult::failed(
                        RenderError::TooLarge { what },
                        diags.items,
                        fuel.used(),
                    )
                }
            };
            note_short_fuel(&fuel, &mut diags);
            let id = diagram_id(source, opts, &svg::gantt::layout_hint(chart));
            let out = svg::draw_gantt(chart, &geom, opts, &id, &mut diags);
            if diags.has_errors() {
                return RenderResult::failed(RenderError::Parse, diags.items, fuel.used());
            }
            RenderResult {
                svg: Some(out.svg),
                outline: Some(out.outline),
                diagnostics: diags.items,
                error: None,
                fuel_used: fuel.used(),
            }
        }
        Diagram::Quadrant(chart) => {
            if fuel.burn(svg::quadrant::role_units(chart, opts)).is_err() {
                return RenderResult::failed(
                    RenderError::TooLarge { what: "fuel" },
                    diags.items,
                    fuel.used(),
                );
            }
            let geom = match layout::layout_quadrant(chart, opts, &mut fuel, &mut diags) {
                Ok(g) => g,
                Err(layout::LayoutError::TooLarge { what }) => {
                    return RenderResult::failed(
                        RenderError::TooLarge { what },
                        diags.items,
                        fuel.used(),
                    )
                }
            };
            note_short_fuel(&fuel, &mut diags);
            let id = diagram_id(source, opts, &svg::quadrant::layout_hint(chart));
            let out = svg::draw_quadrant(chart, &geom, opts, &id, &mut diags);
            if diags.has_errors() {
                return RenderResult::failed(RenderError::Parse, diags.items, fuel.used());
            }
            RenderResult {
                svg: Some(out.svg),
                outline: Some(out.outline),
                diagnostics: diags.items,
                error: None,
                fuel_used: fuel.used(),
            }
        }
        Diagram::State(sm) => {
            // Draw-time role work, charged before layout as a flowchart's is
            // (specs/state.md#fuel).
            if fuel.burn(svg::state::role_units(sm, opts)).is_err() {
                return RenderResult::failed(
                    RenderError::TooLarge { what: "fuel" },
                    diags.items,
                    fuel.used(),
                );
            }
            let layout = match layout::layout_state(sm, opts, &mut fuel, &mut diags) {
                Ok(l) => l,
                Err(layout::LayoutError::TooLarge { what }) => {
                    return RenderResult::failed(
                        RenderError::TooLarge { what },
                        diags.items,
                        fuel.used(),
                    )
                }
            };
            note_short_fuel(&fuel, &mut diags);
            let id = diagram_id(source, opts, &svg::state::layout_hint(&layout));
            let out = svg::draw_state(sm, &layout, opts, &id, &mut diags);
            if diags.has_errors() {
                return RenderResult::failed(RenderError::Parse, diags.items, fuel.used());
            }
            RenderResult {
                svg: Some(out.svg),
                outline: Some(out.outline),
                diagnostics: diags.items,
                error: None,
                fuel_used: fuel.used(),
            }
        }
    }
}

/// Renders a `merlion-chart/1` JSON spec (specs/chart.md). Never panics; failures are
/// reported in `error` and `diagnostics`.
pub fn render_chart(spec: &str, opts: &RenderOptions) -> RenderResult {
    chart::render(spec, opts)
}

/// Checks a chart spec without drawing it.
pub fn check_chart(spec: &str, strict: bool) -> Vec<Diagnostic> {
    chart::check(spec, strict)
}

/// Renders a `merlion-layer-map/1` JSON spec (specs/layer-map.md). Never panics;
/// failures are reported in `error` and `diagnostics`.
pub fn render_layer_map(spec: &str, opts: &RenderOptions) -> RenderResult {
    layer_map::render(spec, opts)
}

/// Checks a layer-map spec without drawing it.
pub fn check_layer_map(spec: &str, strict: bool) -> Vec<Diagnostic> {
    layer_map::check(spec, strict)
}

/// Renders a `merlion-architecture/1` JSON spec (specs/architecture-map.md), drawing
/// the view `opts.view` names when it is set. Never panics; failures are reported in
/// `error` and `diagnostics`.
pub fn render_architecture(spec: &str, opts: &RenderOptions) -> RenderResult {
    architecture::render(spec, opts)
}

/// Checks an architecture-map spec without drawing it.
pub fn check_architecture(spec: &str, strict: bool) -> Vec<Diagnostic> {
    architecture::check(spec, strict)
}

/// Parses without rendering (`merlion check`).
pub fn check(source: &str, strict: bool) -> Vec<Diagnostic> {
    let opts = RenderOptions {
        strict,
        ..RenderOptions::default()
    };
    let mut diags = Diagnostics::with_limit(strict, opts.limits.diagnostics);
    if source.len() > opts.limits.input_bytes {
        explain(&mut diags.items, &RenderError::TooLarge { what: "input" });
        return diags.items;
    }
    if let Err(e) = parse::parse(source, &parse_opts(&opts), &mut diags) {
        explain(&mut diags.items, &map_parse_error(e));
    }
    diags.items
}

/// Plain-text outline without layout (`merlion outline`).
pub fn outline(source: &str) -> Result<String, RenderError> {
    let opts = RenderOptions::default();
    let mut diags = Diagnostics::new(false);
    match parse::parse(source, &parse_opts(&opts), &mut diags).map_err(map_parse_error)? {
        Diagram::Flowchart(c) => Ok(svg::outline_flowchart(&c)),
        Diagram::Sequence(s) => Ok(svg::outline_sequence(&s)),
        Diagram::State(s) => Ok(svg::outline_state(&s)),
        Diagram::Gantt(g) => Ok(svg::outline_gantt(&g)),
        Diagram::Quadrant(q) => Ok(svg::outline_quadrant(&q)),
    }
}
