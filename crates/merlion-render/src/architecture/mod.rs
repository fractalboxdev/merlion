//! Architecture maps from a JSON spec, `merlion-architecture/1`
//! (specs/architecture-map.md).
//!
//! An architecture map is an author-placed grid of zones and items with flows routed
//! through the gutters between them. The pipeline mirrors the layer map's: read →
//! layout → route → draw, each a pure function of its inputs. Layout and routing run
//! up to [`PASSES`] times: each pass widens the gutters the previous pass's routes need,
//! so the drawing stays compact where no flow runs.

pub mod icons;
pub mod layout;
pub mod route;
pub mod spec;

use alloc::vec::Vec;

use crate::diag::{Diagnostic, Diagnostics, Severity};
use crate::fuel::{Fuel, OutOfFuel};
use crate::options::RenderOptions;
use crate::text::{LabelLayout, Weight};
use crate::{RenderError, RenderResult};

use layout::{Geometry, Measure, Widths};
use route::Routes;

/// Layout and routing passes; a gutter only widens, so the passes settle.
pub const PASSES: usize = 4;
/// Flow labels wrap at this width.
pub const FLOW_LABEL_MAX: f64 = 120.0;
/// A flow the lattice could not route (specs/architecture-map.md#diagnostics).
pub const W_UNROUTED: &str = "W028";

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

/// Fuel of a spec before routing: one unit per zone, item and flow
/// (specs/architecture-map.md#limits).
pub fn fuel_units(spec: &spec::Spec) -> u64 {
    (spec.zones.len() + spec.items.len() + spec.flows.len()) as u64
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
        Err(spec::ReadError::TooLarge) => Err(RenderError::TooLarge {
            what: "architecture map",
        }),
    }
}

/// The map laid out and routed: up to [`PASSES`] rounds of layout, then routing, then
/// widening every gutter to what its routes need. Only the first pass reports text
/// diagnostics, so each is reported once. `Err` means the fuel ran out.
pub fn arrange(
    spec: &spec::Spec,
    opts: &RenderOptions,
    diags: &mut Diagnostics,
    fuel: &mut Fuel,
) -> Result<(Geometry, Routes), OutOfFuel> {
    let labels: Vec<Option<LabelLayout>> = {
        let mut m = Measure {
            tolerance: crate::text::width_tolerance(opts.font),
            diags,
        };
        let size = if opts.font_size.is_finite() && opts.font_size > 0.0 {
            opts.font_size
        } else {
            14.0
        } * layout::ITEM_SCALE;
        spec.flows
            .iter()
            .map(|f| {
                f.label
                    .as_ref()
                    .map(|l| m.text(l, size, Weight::Regular, FLOW_LABEL_MAX).0)
            })
            .collect()
    };
    let mut widths = Widths::new();
    let mut scratch = Diagnostics::new(false);
    let mut pass = 0;
    loop {
        let d = if pass == 0 { &mut *diags } else { &mut scratch };
        let geom = layout::layout(spec, opts, &widths, d);
        let routes = route::route(spec, &geom, &labels, fuel)?;
        let mut grew = false;
        for (key, need) in &routes.needs {
            if *need
                > layout::base_width(spec, *key).max(widths.get(key).copied().unwrap_or(0.0)) + 1e-9
            {
                widths.insert(*key, *need);
                grew = true;
            }
        }
        pass += 1;
        if !grew || pass == PASSES {
            return Ok((geom, routes));
        }
    }
}

/// `W028` for flow `k`, which found no open route: located at the flow in `src`, its
/// message prefixed with the flow's JSON Pointer path.
pub fn unrouted(spec: &spec::Spec, src: &str, k: usize) -> Diagnostic {
    let f = &spec.flows[k];
    let name = |e: spec::End| crate::svg::architecture::end_name(spec, e);
    Diagnostic {
        severity: Severity::Warning,
        code: W_UNROUTED,
        span: crate::chart::json::Positions::new(src).span(f.span.0, f.span.1),
        message: alloc::format!(
            "`/flows/{}`: the flow from `{}` to `{}` found no open route through the gutters; it is drawn direct",
            k,
            crate::diag::excerpt(&name(f.from)),
            crate::diag::excerpt(&name(f.to))
        ),
        fix: None,
    }
}

/// Renders one architecture-map spec. Never panics; failures are reported in `error`
/// and `diagnostics`, every spec error with its JSON path and source position.
pub fn render(src: &str, opts: &RenderOptions) -> RenderResult {
    let mut diags = Diagnostics::with_limit(opts.strict, opts.limits.diagnostics);
    let spec = match read(src, opts, &mut diags) {
        Ok(s) => s,
        Err(e) => return failed(e, diags, 0),
    };
    let view = match &opts.view {
        Some(id) => match spec::view_index(&spec, id, src, &mut diags) {
            Some(v) => Some(v),
            None => return failed(RenderError::Parse, diags, 0),
        },
        None => None,
    };
    let mut fuel = Fuel::new(opts.fuel);
    if fuel.burn(fuel_units(&spec)).is_err() {
        return failed(RenderError::TooLarge { what: "fuel" }, diags, fuel.used());
    }
    let Ok((geom, routes)) = arrange(&spec, opts, &mut diags, &mut fuel) else {
        return failed(RenderError::TooLarge { what: "fuel" }, diags, fuel.used());
    };
    for (k, g) in routes.flows.iter().enumerate() {
        if g.fallback {
            diags.push(unrouted(&spec, src, k));
        }
    }
    let mut key = alloc::string::String::from("architecture");
    if let Some(v) = view {
        key.push_str("|view=");
        key.push_str(&spec.views[v].id);
    }
    let id = crate::diagram_id(src, opts, &key);
    let out = crate::svg::architecture::draw_architecture(
        &spec, &geom, &routes, view, opts, &id, &mut diags,
    );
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

/// Checks a spec without drawing it (`merlion check --architecture`): reads it, then
/// arranges it at the default options under the same fuel, so it reports what `render`
/// reports, `W028` and fuel exhaustion included.
pub fn check(src: &str, strict: bool) -> Vec<Diagnostic> {
    let opts = RenderOptions {
        strict,
        ..RenderOptions::default()
    };
    let mut diags = Diagnostics::with_limit(strict, opts.limits.diagnostics);
    match read(src, &opts, &mut diags) {
        Ok(spec) => {
            let mut fuel = Fuel::new(opts.fuel);
            let arranged = match fuel.burn(fuel_units(&spec)) {
                Ok(()) => arrange(&spec, &opts, &mut diags, &mut fuel).ok(),
                Err(_) => None,
            };
            match arranged {
                Some((_, routes)) => {
                    for (k, g) in routes.flows.iter().enumerate() {
                        if g.fallback {
                            diags.push(unrouted(&spec, src, k));
                        }
                    }
                }
                None => diags.push(crate::error_diagnostic(&RenderError::TooLarge {
                    what: "fuel",
                })),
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

#[cfg(test)]
mod tests {
    use super::*;

    /// `W028` carries the flow's position in the source and its JSON Pointer path.
    #[test]
    fn an_unrouted_flow_names_its_path_and_position() {
        let src = "{\"architecture\":1,\"title\":\"t\",\"columns\":[{\"id\":\"a\"},{\"id\":\"b\"}],\n\"items\":[{\"id\":\"x\",\"label\":\"X\",\"at\":{\"column\":0}},{\"id\":\"y\",\"label\":\"Y\",\"at\":{\"column\":1}}],\n\"flows\":[{\"from\":\"x\",\"to\":\"y\"},\n  {\"from\":\"y\",\"to\":\"x\"}]}";
        let mut d = Diagnostics::new(false);
        let spec = spec::read(src, 64, &mut d).unwrap();
        let w = unrouted(&spec, src, 1);
        assert_eq!(w.code, W_UNROUTED);
        assert_eq!(w.severity, Severity::Warning);
        assert!(
            w.message
                .starts_with("`/flows/1`: the flow from `Y` to `X`"),
            "{}",
            w.message
        );
        assert_eq!((w.span.line, w.span.column), (4, 3));
        assert_eq!(
            &src[w.span.byte_start as usize..w.span.byte_end as usize],
            "{\"from\":\"y\",\"to\":\"x\"}"
        );
    }
}
