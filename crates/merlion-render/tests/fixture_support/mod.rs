//! The fixtures of each input format and the public entry point that renders it.
#![allow(dead_code)]

use std::path::Path;

use merlion_render::{
    render, render_architecture, render_chart, render_layer_map, RenderOptions, RenderResult,
};

#[derive(Clone, Copy, Debug)]
pub enum Format {
    Flowchart,
    Sequence,
    State,
    Gantt,
    Quadrant,
    Chart,
    LayerMap,
    Architecture,
}

impl Format {
    pub const ALL: [Format; 8] = [
        Format::Flowchart,
        Format::Sequence,
        Format::State,
        Format::Gantt,
        Format::Quadrant,
        Format::Chart,
        Format::LayerMap,
        Format::Architecture,
    ];

    /// Directories under `tests/fixtures` and the file extension they use. Invalid
    /// fixtures sit in `invalid/` subdirectories, which are not read.
    fn dirs(self) -> (&'static [&'static str], &'static str) {
        match self {
            Format::Flowchart => (&["flowcharts", "rings"], "mmd"),
            Format::Sequence => (&["sequence"], "mmd"),
            Format::State => (&["state"], "mmd"),
            Format::Gantt => (&["gantt"], "mmd"),
            Format::Quadrant => (&["quadrant"], "mmd"),
            Format::Chart => (&["chart"], "json"),
            Format::LayerMap => (&["layer-map"], "json"),
            Format::Architecture => (&["architecture"], "json"),
        }
    }

    pub fn render(self, source: &str, opts: &RenderOptions) -> RenderResult {
        match self {
            Format::Chart => render_chart(source, opts),
            Format::LayerMap => render_layer_map(source, opts),
            Format::Architecture => render_architecture(source, opts),
            _ => render(source, opts),
        }
    }
}

/// (path below `tests/fixtures`, source), sorted by path.
pub fn fixtures(format: Format) -> Vec<(String, String)> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let (dirs, extension) = format.dirs();
    let mut out = Vec::new();
    for dir in dirs {
        for entry in std::fs::read_dir(base.join(dir)).expect("fixture directory") {
            let path = entry.expect("fixture entry").path();
            if path.extension().is_some_and(|e| e == extension) {
                let name = path.file_name().expect("file name").to_string_lossy();
                let source = std::fs::read_to_string(&path).expect("fixture text");
                out.push((format!("{dir}/{name}"), source));
            }
        }
    }
    out.sort();
    out
}

/// The id of the SVG root element.
pub fn root_id(svg: &str) -> &str {
    let a = svg.find(" id=\"").expect("root id") + 5;
    let b = a + svg[a..].find('"').expect("closing quote");
    &svg[a..b]
}
