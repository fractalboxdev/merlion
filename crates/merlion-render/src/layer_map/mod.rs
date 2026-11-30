//! Layer maps from a JSON spec, `merlion-layer-map/1` (specs/layer-map.md).
//!
//! A layer map compares boundaries and layers, not flows: zones hold ordered rows of
//! cards in stable columns, and the drawing keeps the authored order. The pipeline
//! mirrors the chart pipeline: read → layout → draw, each a pure function of its inputs.

pub mod layout;
pub mod spec;

use alloc::vec::Vec;

use crate::diag::{Diagnostic, Diagnostics, Severity};
use crate::options::RenderOptions;
use crate::{RenderError, RenderResult};

fn failed(error: RenderError, diags: Diagnostics, fuel: u64) -> RenderResult {
    let mut items = diags.items;
    if !items.iter().any(|d| d.severity == Severity::Error) {
        items.push(crate::error_diagnostic(&error));
    }
    RenderResult {
        svg: None,
        outline: None,
        diagnostics: items,
        error: Some(error),
        fuel_used: fuel,
    }
}

/// Fuel of a spec: one unit per zone, row and card (specs/layer-map.md#limits).
pub fn fuel_units(spec: &spec::Spec) -> u64 {
    let zones = spec.zones.len() + spec.adjacent.len();
    (zones + spec.row_count() + spec.card_count()) as u64
}

fn read(
    src: &str,
    opts: &RenderOptions,
    diags: &mut Diagnostics,
) -> Result<spec::Spec, RenderError> {
    if src.len() > opts.limits.input_bytes {
        return Err(RenderError::TooLarge { what: "input" });
    }
    match spec::read(src, opts.limits.nesting, diags) {
        Ok(s) => Ok(s),
        Err(spec::ReadError::Invalid) => Err(RenderError::Parse),
        Err(spec::ReadError::TooLarge) => Err(RenderError::TooLarge { what: "cards" }),
    }
}

/// Renders one layer-map spec. Never panics; failures are reported in `error` and
/// `diagnostics`, every spec error with its JSON path and source position.
pub fn render(src: &str, opts: &RenderOptions) -> RenderResult {
    let mut diags = Diagnostics::with_limit(opts.strict, opts.limits.diagnostics);
    let spec = match read(src, opts, &mut diags) {
        Ok(s) => s,
        Err(e) => return failed(e, diags, 0),
    };
    let mut fuel = crate::fuel::Fuel::new(opts.fuel);
    if fuel.burn(fuel_units(&spec)).is_err() {
        return failed(RenderError::TooLarge { what: "fuel" }, diags, fuel.used());
    }
    let geom = layout::layout(&spec, opts, &mut diags);
    let id = crate::diagram_id(src, opts, "layer-map");
    let out = crate::svg::layer_map::draw_layer_map(&spec, &geom, opts, &id, &mut diags);
    if diags.has_errors() {
        return failed(RenderError::Parse, diags, fuel.used());
    }
    RenderResult {
        svg: Some(out.svg),
        outline: Some(out.outline),
        diagnostics: diags.items,
        error: None,
        fuel_used: fuel.used(),
    }
}

/// Reads a spec without drawing it (`merlion check --layer-map`).
pub fn check(src: &str, strict: bool) -> Vec<Diagnostic> {
    let opts = RenderOptions {
        strict,
        ..RenderOptions::default()
    };
    let mut diags = Diagnostics::with_limit(strict, opts.limits.diagnostics);
    match read(src, &opts, &mut diags) {
        Ok(spec) => {
            if crate::fuel::Fuel::new(opts.fuel)
                .burn(fuel_units(&spec))
                .is_err()
            {
                diags.push(crate::error_diagnostic(&RenderError::TooLarge {
                    what: "fuel",
                }));
            }
        }
        Err(e) => {
            if !diags.has_errors() {
                diags.push(crate::error_diagnostic(&e));
            }
        }
    }
    diags.items
}
