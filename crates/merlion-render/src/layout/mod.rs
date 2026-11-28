//! Layered layout (specs/layout.md): the Sugiyama framework with dominator-based
//! cycle removal, container fit and stable layout. Every algorithm is implemented from
//! the published descriptions cited at its implementation site.
//!
//! | Phase | Module |
//! |---|---|
//! | 1. Cycle removal | [`acyclic`] |
//! | 2. Layer assignment, dummies, clusters | [`layering`], [`lgraph`] |
//! | 3. Crossing minimisation | [`order`] |
//! | 4. Coordinate assignment | [`coords`] |
//! | 5. Container fit | [`pack`], [`fit`], [`pipeline`] |
//! | 6. Edge routing | [`route`] |
//! | 7. Clusters | [`lgraph`], [`coords`], [`pipeline`] |
//! | Stable layout | [`hint`], [`order`] |
//! | Rings | [`ring`] |
//!
//! Sequence diagrams have a fixed geometry and run none of these phases: [`sequence`]
//! (specs/sequence.md#layout). State diagrams run all of them: [`state`] lowers a state
//! machine onto the graph this engine already takes (specs/state.md#lowering).

mod acyclic;
mod coords;
mod fit;
pub mod gantt;
pub mod hint;
mod layering;
mod lgraph;
pub mod measure;
pub mod metrics;
mod order;
mod pack;
mod pipeline;
pub mod quadrant;
pub mod ring;
mod route;
pub mod sequence;
pub mod state;

use crate::diag::Diagnostics;
use crate::fuel::Fuel;
use crate::geometry::Geometry;
use crate::model::Flowchart;
use crate::options::RenderOptions;

pub use gantt::layout_gantt;
pub use pipeline::{CLUSTER_PAD, MARGIN};
pub use quadrant::layout_quadrant;
pub use sequence::layout_sequence;
pub use state::{layout_state, StateLayout};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayoutError {
    /// A size limit or mandatory-phase fuel was exceeded.
    TooLarge { what: &'static str },
}

/// Measures labels (via `crate::text::layout_label`), lays out and routes the flowchart,
/// drawing its rings as rings ([`ring`]). Hint problems are `I020`/`I021`/`I022`
/// diagnostics, never errors.
pub fn layout_flowchart(
    chart: &Flowchart,
    opts: &RenderOptions,
    fuel: &mut Fuel,
    diags: &mut Diagnostics,
) -> Result<Geometry, LayoutError> {
    ring::run(chart, opts, fuel, diags)
}

/// [`layout_flowchart`] without rings: every cycle is laid out in layers. A lowered
/// state machine takes this path (specs/state.md#lowering).
pub fn layout_graph(
    chart: &Flowchart,
    opts: &RenderOptions,
    fuel: &mut Fuel,
    diags: &mut Diagnostics,
) -> Result<Geometry, LayoutError> {
    pipeline::run(chart, opts, fuel, diags)
}
