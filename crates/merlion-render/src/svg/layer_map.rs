//! Layer-map SVG (specs/layer-map.md#svg). Zones and titled rows are cluster groups and
//! cards are node groups, so the embedded style, roles, palettes and the viewer treat
//! them as they treat a flowchart's clusters and nodes. No edge is drawn.

use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use super::escape::push_escaped;
use super::label::{push_label_flow, Flow};
use super::roles::{self, Kind, TONE_CLUSTER_FILL, TONE_FILL};
use super::style::{self, SourceRule};
use super::theme::{Role, Table};
use super::{
    attr, attr_num, built_in_rules, nonneg, palette_rules, safe_root_id, shapes, stroke_attr,
    theme, DrawOutput, Layer, Paint, Roles, CLUSTER_RADIUS,
};
use crate::diag::Diagnostics;
use crate::layer_map::layout::{LayerMapGeometry, TextBox};
use crate::layer_map::spec::{Spec, Zone};
use crate::model::Shape;
use crate::numfmt::push_num;
use crate::options::{FontMode, RenderOptions};

fn count(out: &mut String, n: usize, one: &str, many: &str) {
    let _ = write!(out, "{} {}", n, if n == 1 { one } else { many });
}

/// The plain-text alternative, also written into `<desc>`
/// (specs/layer-map.md#text-alternative): a summary line, the description, the adjacent
/// zones, then one line per card in authored order, `{zone} / {row}: {label} {detail}`.
pub fn outline_layer_map(spec: &Spec) -> String {
    let mut out = alloc::format!("Layer map. {}. ", spec.title);
    count(
        &mut out,
        spec.zones.len() + spec.adjacent.len(),
        "zone",
        "zones",
    );
    out.push_str(", ");
    count(&mut out, spec.row_count(), "row", "rows");
    out.push_str(", ");
    count(&mut out, spec.card_count(), "card", "cards");
    out.push('.');
    if let Some(d) = &spec.description {
        out.push('\n');
        out.push_str(d);
    }
    if !spec.adjacent.is_empty() {
        out.push_str("\nBeside the map: ");
        for (i, z) in spec.adjacent.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            out.push_str(&z.title);
        }
        out.push('.');
    }
    for (z, _) in spec.all_zones() {
        for row in &z.rows {
            for card in row.cells.iter().flatten() {
                out.push('\n');
                out.push_str(&z.title);
                if let Some(t) = &row.title {
                    out.push_str(" / ");
                    out.push_str(t);
                }
                out.push_str(": ");
                out.push_str(&card.label);
                if let Some(d) = &card.detail {
                    out.push(' ');
                    out.push_str(d);
                }
            }
        }
    }
    out
}

/// Each zone's roles: its own, else its automatic series tone when automatic tones are
/// on, counting every zone, main then adjacent (specs/layer-map.md#roles).
fn zone_roles(spec: &Spec, auto_tone: bool) -> Vec<(Option<String>, bool)> {
    spec.all_zones()
        .enumerate()
        .map(|(n, (z, _))| match &z.role {
            Some(r) => (Some(r.clone()), false),
            None if auto_tone => {
                let k = (n % crate::chart::MAX_SERIES) as u8 + 1;
                (Some(String::from(roles::series_name(k))), true)
            }
            None => (None, false),
        })
        .collect()
}

/// The roles the map uses, in the shape the shared role rules read.
fn used_roles(spec: &Spec, zones: &[(Option<String>, bool)]) -> Roles {
    let mut used = BTreeSet::new();
    for (role, _) in zones {
        if let Some(r) = role {
            used.insert((Kind::Cluster, r.clone()));
        }
    }
    for card in spec
        .all_zones()
        .flat_map(|(z, _)| z.rows.iter())
        .flat_map(|r| r.cells.iter().flatten())
    {
        if let Some(r) = &card.role {
            used.insert((Kind::Node, r.clone()));
        }
    }
    Roles {
        node: Vec::new(),
        edge: Vec::new(),
        cluster: Vec::new(),
        node_auto: Vec::new(),
        cluster_auto: Vec::new(),
        used,
    }
}

/// The layer map's own rules: row titles drawn small and muted.
fn source_rules(t: &Table, small: f64) -> Vec<SourceRule> {
    let mut px = String::new();
    push_num(&mut px, small);
    alloc::vec![SourceRule {
        selector: String::from(".merlion-layer-row-title"),
        body: alloc::format!("fill:{};font-size:{}px;", t.var(Role::Muted, false), px),
    }]
}

fn text(out: &mut String, t: &TextBox, class: &str, fill: &str, detail: &str, attrs: &str) {
    let flow = Flow {
        left: true,
        joins: &t.joins,
    };
    push_label_flow(out, &t.label, t.cx, t.cy, class, fill, detail, attrs, &flow);
}

struct Ctx<'a> {
    layer: &'a Layer<'a>,
    stroke: String,
    small: f64,
}

fn push_zone(
    out: &mut String,
    cx: &Ctx,
    z: &Zone,
    g: &crate::layer_map::layout::ZoneGeom,
    role: &(Option<String>, bool),
) {
    let roles: Vec<String> = role.0.iter().cloned().collect();
    let mut class = String::from("merlion-cluster merlion-layer-zone");
    if g.adjacent {
        class.push_str(" merlion-layer-adjacent");
    }
    for r in &roles {
        class.push_str(" merlion-cc-");
        class.push_str(r);
    }
    if role.1 {
        class.push(' ');
        class.push_str(super::auto::MARKER);
    }
    out.push_str("<g");
    attr(out, "class", &class);
    attr(out, "data-merlion-id", &z.id);
    out.push_str(">\n");
    let mut paint = Paint {
        fill: cx.layer.lit(Role::ClusterBg),
        stroke: cx.layer.lit(Role::ClusterBorder),
        text: cx.layer.lit(Role::Fg),
        dash: None,
    };
    paint.roles(
        cx.layer,
        Kind::Cluster,
        &roles,
        Role::ClusterBg,
        TONE_CLUSTER_FILL,
        Role::Fg,
    );
    out.push_str("<rect class=\"merlion-cluster-box\"");
    attr_num(out, "x", g.x);
    attr_num(out, "y", g.y);
    attr_num(out, "width", nonneg(g.w));
    attr_num(out, "height", nonneg(g.h));
    attr_num(out, "rx", CLUSTER_RADIUS);
    attr(out, "fill", &paint.fill);
    attr(out, "stroke", &paint.stroke);
    attr(out, "stroke-width", &cx.stroke);
    if let Some(dash) = &paint.dash {
        attr(out, "stroke-dasharray", dash);
    }
    out.push_str("/>");
    let detail = cx.layer.lit(Role::NodeDetail);
    text(
        out,
        &g.title,
        "merlion-cluster-title",
        &paint.text,
        &detail,
        "",
    );
    out.push('\n');
    let muted = cx.layer.lit(Role::Muted);
    let mut size = String::from(" font-size=\"");
    push_num(&mut size, cx.small);
    size.push('"');
    for (row, rg) in z.rows.iter().zip(&g.rows) {
        out.push_str("<g");
        attr(
            out,
            "class",
            if rg.title.is_some() {
                "merlion-cluster merlion-layer-row"
            } else {
                "merlion-layer-row"
            },
        );
        attr(out, "data-merlion-id", &row.id);
        out.push('>');
        if let Some(t) = &rg.title {
            text(
                out,
                t,
                "merlion-cluster-title merlion-layer-row-title",
                &muted,
                &detail,
                &size,
            );
        }
        out.push('\n');
        for (card, cg) in row.cells.iter().flatten().zip(&rg.cards) {
            push_card(out, cx, card, cg);
        }
        out.push_str("</g>\n");
    }
    out.push_str("</g>\n");
}

fn push_card(
    out: &mut String,
    cx: &Ctx,
    card: &crate::layer_map::spec::Card,
    g: &crate::layer_map::layout::CardGeom,
) {
    let roles: Vec<String> = card.role.iter().cloned().collect();
    let mut class = String::from("merlion-node");
    for r in &roles {
        class.push_str(" merlion-c-");
        class.push_str(r);
    }
    out.push_str("<g");
    attr(out, "class", &class);
    attr(out, "data-merlion-id", &card.id);
    let _ = write!(
        out,
        " data-merlion-rank=\"0\" data-merlion-column=\"{}\">",
        g.column
    );
    let mut paint = Paint {
        fill: cx.layer.lit(Role::NodeBg),
        stroke: cx.layer.lit(Role::NodeBorder),
        text: cx.layer.lit(Role::NodeText),
        dash: None,
    };
    paint.roles(
        cx.layer,
        Kind::Node,
        &roles,
        Role::NodeBg,
        TONE_FILL,
        Role::NodeText,
    );
    out.push_str("<path class=\"merlion-shape\"");
    attr(
        out,
        "d",
        &shapes::shape_d(Shape::Round, g.x + g.w / 2.0, g.y + g.h / 2.0, g.w, g.h),
    );
    attr(out, "fill", &paint.fill);
    attr(out, "stroke", &paint.stroke);
    attr(out, "stroke-width", &cx.stroke);
    if let Some(dash) = &paint.dash {
        attr(out, "stroke-dasharray", dash);
    }
    out.push_str("/>");
    let detail = cx.layer.lit(Role::NodeDetail);
    let flow = Flow {
        left: false,
        joins: &g.text.joins,
    };
    push_label_flow(
        out,
        &g.text.label,
        g.text.cx,
        g.text.cy,
        "merlion-label",
        &paint.text,
        &detail,
        "",
        &flow,
    );
    out.push_str("</g>\n");
}

pub fn draw_layer_map(
    spec: &Spec,
    geom: &LayerMapGeometry,
    opts: &RenderOptions,
    id: &str,
    diags: &mut Diagnostics,
) -> DrawOutput {
    let id = safe_root_id(id);
    let outline = outline_layer_map(spec);
    let builtins: Vec<_> = roles::BUILT_IN.iter().collect();
    let light = Layer::new(opts.palette.as_ref().map(|p| &p.light), builtins.clone());
    let dark = opts
        .palette
        .as_ref()
        .and_then(|p| p.dark.as_ref())
        .map(|d| Layer::new(Some(d), builtins));
    let zones = zone_roles(spec, opts.auto_tone);
    let used = used_roles(spec, &zones);
    let (palette_light, palette_dark) = palette_rules(&used, &id, &light, dark.as_ref(), diags);
    let mut light_roles = built_in_rules(&used, &light);
    light_roles.extend(palette_light);
    let dark_rules = dark.as_ref().map(|d| {
        let mut r = built_in_rules(&used, d);
        r.extend(palette_dark);
        (r, source_rules(&d.table, geom.small))
    });
    let light_source = source_rules(&light.table, geom.small);

    let (w, h) = (nonneg(geom.width), nonneg(geom.height));
    let cards = spec.card_count();
    let mut out = String::with_capacity(4096 + cards * 400);
    out.push_str("<svg xmlns=\"http://www.w3.org/2000/svg\"");
    attr(&mut out, "id", &id);
    out.push_str(" viewBox=\"0 0 ");
    push_num(&mut out, w);
    out.push(' ');
    push_num(&mut out, h);
    out.push_str("\" width=\"100%\" style=\"max-width:");
    push_num(&mut out, w);
    out.push_str("px\" role=\"img\"");
    let _ = write!(out, " aria-labelledby=\"{0}-title {0}-desc\"", id);
    out.push_str(" class=\"merlion merlion-layer-map\" data-merlion-layer-map=\"1\"");
    attr(&mut out, "data-merlion-fit", geom.fit.as_str());
    attr(&mut out, "data-merlion-version", crate::VERSION);
    out.push_str(">\n");
    let _ = write!(out, "<title id=\"{id}-title\">");
    push_escaped(&mut out, &spec.title);
    out.push_str("</title>\n");
    let _ = write!(out, "<desc id=\"{id}-desc\">");
    push_escaped(&mut out, &outline);
    out.push_str("</desc>\n");
    let font_css = if opts.font == FontMode::Embed {
        out.push_str(&crate::text::ofl_xml_comment());
        out.push('\n');
        Some(crate::text::embedded_font_css(theme::EMBED_FONT_FAMILY))
    } else {
        None
    };
    let light_style = style::Layer {
        table: &light.table,
        roles: &light_roles,
        source: &light_source,
        sequence: false,
    };
    let dark_style = match (&dark, &dark_rules) {
        (Some(d), Some((roles, source))) => Some(style::Layer {
            table: &d.table,
            roles,
            source,
            sequence: false,
        }),
        _ => None,
    };
    out.push_str("<style>");
    out.push_str(&style::build(
        &id,
        opts.font,
        geom.font_size,
        geom.detail_size,
        font_css.as_deref(),
        &light_style,
        dark_style.as_ref(),
    ));
    out.push_str("</style>\n");
    if opts.background {
        out.push_str("<rect class=\"merlion-bg\" x=\"0\" y=\"0\"");
        attr_num(&mut out, "width", w);
        attr_num(&mut out, "height", h);
        attr(&mut out, "fill", &light.lit(Role::Bg));
        out.push_str("/>\n");
    }
    out.push_str("<g class=\"merlion-diagram\"");
    attr(&mut out, "font-family", theme::font_stack(opts.font));
    attr_num(&mut out, "font-size", geom.font_size);
    out.push_str(">\n");
    let cx = Ctx {
        layer: &light,
        stroke: stroke_attr(&light.table),
        small: geom.small,
    };
    for (((z, _), g), role) in spec.all_zones().zip(&geom.zones).zip(&zones) {
        push_zone(&mut out, &cx, z, g, role);
    }
    out.push_str("</g>\n</svg>\n");
    DrawOutput { svg: out, outline }
}
