//! Architecture-map SVG (specs/architecture-map.md#svg). Titled zones are cluster
//! groups, items are node groups and flows are edge groups, so the embedded style,
//! roles, palettes and the viewer's pin, path highlighting and keyboard walk reach them
//! as they reach a flowchart's clusters, nodes and edges.

use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

use super::escape::push_escaped;
use super::roles::{self, mix_lit, Kind, Tone, TONE_CLUSTER_FILL, TONE_FILL, TONE_TEXT};
use super::style::{self, RoleRule};
use super::theme::{Role, Table};
use super::{
    attr, attr_num, built_in_rules, nonneg, palette_rules, push_defs, safe_root_id, shapes,
    stroke_attr, theme, DrawOutput, Layer, MarkerDef, Paint, Roles, CHIP_RADIUS, CLUSTER_RADIUS,
};
use crate::architecture::icons;
use crate::architecture::layout::{Geometry, IconAt, Text, STEP_R, STORE_CAP};
use crate::architecture::route::Routes;
use crate::architecture::spec::{End, Header, ItemShape, Lit, Member, Place, Spec, ZoneStyle};
use crate::diag::Diagnostics;
use crate::model::{Arrow, Shape};
use crate::numfmt::push_num;
use crate::options::{EdgeStyle, FontMode, RenderOptions};
use crate::text::{TextStyle, Weight};

/// The dash of a dashed zone, the share of tone in a filled zone's fill, the opacity
/// of an element a view dims, and the stroke of every icon.
pub const ZONE_DASH: &str = "5 3";
pub const FILLED_PCT: u8 = 20;
pub const DIM_OPACITY: &str = "0.3";
pub const ICON_STROKE: f64 = 1.25;
const SEPARATOR_DASH: &str = "4 4";

fn count(out: &mut String, n: usize, one: &str, many: &str) {
    let _ = write!(out, "{} {}", n, if n == 1 { one } else { many });
}

/// The titles of the titled zones enclosing `m`, outermost first: the cluster path the
/// viewer reads.
fn path(spec: &Spec, m: Member) -> Vec<&str> {
    let mut out: Vec<&str> = spec
        .ancestors(m)
        .into_iter()
        .filter(|&z| spec.zones[z].titled())
        .filter_map(|z| spec.zones[z].title.as_deref())
        .collect();
    out.reverse();
    out
}

/// An item's name as the viewer rebuilds it from the drawing: its label, detail and
/// list entries, joined by spaces.
pub fn item_name(spec: &Spec, i: usize) -> String {
    let it = &spec.items[i];
    let mut s = it.label.clone();
    for part in it.detail.iter().chain(&it.list) {
        s.push(' ');
        s.push_str(part);
    }
    s
}

/// The name a flow line gives an end: an item's label, a zone's or a column's title, or
/// its id when it has none.
pub fn end_name(spec: &Spec, e: End) -> String {
    match e {
        End::Item(i) => spec.items[i].label.clone(),
        End::Zone(z) => {
            let zone = &spec.zones[z];
            zone.title.clone().unwrap_or_else(|| zone.id.clone())
        }
        End::Column(c) => {
            let col = &spec.columns[c];
            col.title.clone().unwrap_or_else(|| col.id.clone())
        }
    }
}

/// The members in drawing order, depth first: each top-level cell, and inside each zone
/// its members.
fn drawing_order(spec: &Spec) -> Vec<Member> {
    fn walk(spec: &Spec, m: Member, out: &mut Vec<Member>) {
        out.push(m);
        if let Member::Zone(z) = m {
            for c in spec.members(z) {
                walk(spec, c, out);
            }
        }
    }
    let mut out = Vec::new();
    for (m, _) in spec.top() {
        walk(spec, m, &mut out);
    }
    out
}

/// What a view lights (specs/architecture-map.md#views).
struct LitSet {
    items: Vec<bool>,
    zones: Vec<bool>,
    flows: Vec<bool>,
}

fn lit_set(spec: &Spec, view: usize) -> LitSet {
    let v = &spec.views[view];
    let listed_zone: Vec<bool> = (0..spec.zones.len())
        .map(|z| v.lit.contains(&Lit::Zone(z)))
        .collect();
    let under_listed = |m: Member| {
        let own = matches!(m, Member::Zone(z) if listed_zone[z]);
        own || spec.ancestors(m).iter().any(|&z| listed_zone[z])
    };
    let items: Vec<bool> = (0..spec.items.len())
        .map(|i| v.lit.contains(&Lit::Item(i)) || under_listed(Member::Item(i)))
        .collect();
    let mut zones: Vec<bool> = (0..spec.zones.len())
        .map(|z| under_listed(Member::Zone(z)))
        .collect();
    for (i, lit) in items.iter().enumerate() {
        if *lit {
            for z in spec.ancestors(Member::Item(i)) {
                zones[z] = true;
            }
        }
    }
    for z in 0..spec.zones.len() {
        if zones[z] {
            for a in spec.ancestors(Member::Zone(z)) {
                zones[a] = true;
            }
        }
    }
    let end_lit = |e: End| match e {
        End::Item(i) => items[i],
        End::Zone(z) => zones[z],
        End::Column(_) => true,
    };
    let flows = spec
        .flows
        .iter()
        .enumerate()
        .map(|(k, f)| v.lit.contains(&Lit::Flow(k)) || (end_lit(f.from) && end_lit(f.to)))
        .collect();
    LitSet {
        items,
        zones,
        flows,
    }
}

/// The plain-text alternative, also written into `<desc>`
/// (specs/architecture-map.md#text-alternative).
pub fn outline_architecture(spec: &Spec, view: Option<usize>) -> String {
    let mut out = alloc::format!("Architecture map. {}. ", spec.title);
    count(&mut out, spec.columns.len(), "column", "columns");
    out.push_str(", ");
    count(&mut out, spec.zones.len(), "zone", "zones");
    out.push_str(", ");
    count(&mut out, spec.items.len(), "item", "items");
    out.push_str(", ");
    count(&mut out, spec.flows.len(), "flow", "flows");
    out.push('.');
    if let Some(d) = &spec.description {
        out.push('\n');
        out.push_str(d);
    }
    if let Some(v) = view {
        out.push_str("\nView: ");
        out.push_str(&spec.views[v].title);
        out.push('.');
    }
    let titled: Vec<&str> = spec
        .columns
        .iter()
        .filter_map(|c| c.title.as_deref())
        .collect();
    if !titled.is_empty() {
        out.push_str("\nColumns: ");
        out.push_str(&titled.join(", "));
        out.push('.');
    }
    for m in drawing_order(spec) {
        match m {
            Member::Zone(z) => {
                let zone = &spec.zones[z];
                if let (true, Some(t)) = (zone.titled(), &zone.title) {
                    let mut p = path(spec, m);
                    p.push(t);
                    out.push_str("\nZone: ");
                    out.push_str(&p.join(" / "));
                }
            }
            Member::Item(i) => {
                out.push('\n');
                let p = path(spec, m);
                if !p.is_empty() {
                    out.push_str(&p.join(" / "));
                    out.push_str(": ");
                }
                out.push_str(&item_name(spec, i));
            }
        }
    }
    for f in &spec.flows {
        out.push('\n');
        out.push_str(&end_name(spec, f.from));
        out.push_str(if f.both { " ↔ " } else { " → " });
        out.push_str(&end_name(spec, f.to));
        if let Some(l) = &f.label {
            out.push_str(" [");
            out.push_str(l);
            out.push(']');
        }
        if let Some(s) = f.step {
            let _ = write!(out, " (step {})", s);
        }
    }
    for k in spec.legend() {
        let f = &spec.flows[k];
        if let (Some(s), Some(n)) = (f.step, &f.note) {
            let _ = write!(out, "\nStep {}: {}", s, n);
        }
    }
    if let Some(v) = view {
        let lit = lit_set(spec, v);
        let names: Vec<String> = (0..spec.items.len())
            .filter(|&i| lit.items[i])
            .map(|i| spec.items[i].label.clone())
            .collect();
        if !names.is_empty() {
            out.push_str("\nLit in this view: ");
            out.push_str(&names.join(", "));
            out.push('.');
        }
    }
    out
}

/// Each zone's roles: its own, else, for a top-level zone with automatic tones on, its
/// series tone by top-level zone number (specs/architecture-map.md#roles).
fn zone_roles(spec: &Spec, auto_tone: bool) -> Vec<(Option<String>, bool)> {
    let mut n = 0usize;
    spec.zones
        .iter()
        .map(|z| {
            let top = matches!(z.place, Place::Top(_));
            let k = n;
            if top {
                n += 1;
            }
            match &z.role {
                Some(r) => (Some(r.clone()), false),
                None if auto_tone && top => {
                    let s = (k % crate::chart::MAX_SERIES) as u8 + 1;
                    (Some(String::from(roles::series_name(s))), true)
                }
                None => (None, false),
            }
        })
        .collect()
}

fn used_roles(spec: &Spec, zones: &[(Option<String>, bool)]) -> Roles {
    let mut used = BTreeSet::new();
    for (role, _) in zones {
        if let Some(r) = role {
            used.insert((Kind::Cluster, r.clone()));
        }
    }
    for it in &spec.items {
        if let Some(r) = &it.role {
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

/// The tone of role `name` on `kind`: a cluster tone role, a built-in role, or a palette
/// tone, the last that applies winning as the rules do.
fn role_tone(layer: &Layer, kind: Kind, name: &str) -> Option<Tone> {
    let mut tone = None;
    if kind == Kind::Cluster {
        if let Some((_, r)) = super::sequence::CLUSTER_TONES
            .iter()
            .find(|(n, _)| *n == name)
        {
            tone = Some(Tone::of_role(&layer.table, *r));
        }
    }
    for b in layer
        .builtins
        .iter()
        .filter(|b| b.kind == kind && b.name == name)
    {
        if let Some(t) = b.tone {
            tone = Some(Tone::of(&layer.table, t));
        }
    }
    if let Some((_, t)) = layer.tone(kind, name) {
        if let Some(c) = t.tone {
            tone = Some(Tone::literal(c.to_hex()));
        }
    }
    tone
}

fn rule(selector: &str, plain: String, mixed: String) -> RoleRule {
    RoleRule {
        selector: String::from(selector),
        plain,
        mixed,
    }
}

fn px(v: f64) -> String {
    let mut s = String::new();
    push_num(&mut s, v);
    s.push_str("px");
    s
}

/// `prop` reading role `r`, outside and inside `@supports`.
fn role_decl(t: &Table, prop: &str, r: Role) -> (String, String) {
    let plain = alloc::format!("{}:{};", prop, t.var(r, false));
    let mixed = if t.is_mixed(r) {
        alloc::format!("{}:{};", prop, t.var(r, true))
    } else {
        String::new()
    };
    (plain, mixed)
}

/// `prop` mixing the per-element tone into role `r` at `pct`.
fn tone_mix_decl(t: &Table, prop: &str, r: Role, pct: u8) -> (String, String) {
    let chain = t.var(r, true);
    (
        alloc::format!("{}:{};", prop, t.var(r, false)),
        alloc::format!(
            "{}:color-mix(in oklab, var(--merlion-tone, {}) {}%, {});",
            prop,
            chain,
            pct,
            chain
        ),
    )
}

/// The architecture map's own rules (specs/architecture-map.md#embedded-style), before
/// the role rules so that a role rule of equal specificity wins.
fn base_rules(t: &Table, item: f64) -> Vec<RoleRule> {
    let stroke = alloc::format!("stroke-width:var(--merlion-stroke, {});", px(t.stroke_px()));
    let mut out = Vec::new();
    let (fill_p, fill_m) = role_decl(t, "fill", Role::ClusterBg);
    let (st_p, st_m) = role_decl(t, "stroke", Role::ClusterBorder);
    out.push(rule(
        ".merlion-arch-untitled>.merlion-cluster-box",
        alloc::format!(
            "{}{}{}stroke-dasharray:var(--merlion-dash, none);",
            fill_p,
            st_p,
            stroke
        ),
        alloc::format!("{}{}", fill_m, st_m),
    ));
    out.push(rule(
        ".merlion-arch-dashed>.merlion-cluster-box",
        alloc::format!("stroke-dasharray:var(--merlion-dash, {});", ZONE_DASH),
        String::new(),
    ));
    let filled_lit = mix_lit(
        &t.lit(Role::ClusterBorder),
        &t.lit(Role::ClusterBg),
        FILLED_PCT,
    );
    out.push(rule(
        ".merlion-arch-zone.merlion-arch-filled>.merlion-cluster-box",
        alloc::format!("fill:{};stroke:none;", filled_lit),
        alloc::format!(
            "fill:color-mix(in oklab, var(--merlion-tone, {}) {}%, {});",
            t.var(Role::ClusterBorder, true),
            FILLED_PCT,
            t.var(Role::ClusterBg, true)
        ),
    ));
    out.push(rule(
        ".merlion-arch-bar",
        alloc::format!("fill:var(--merlion-tone, {});", t.var(Role::Fg, false)),
        String::new(),
    ));
    let (bg_p, bg_m) = role_decl(t, "fill", Role::Bg);
    out.push(rule(
        ".merlion-arch-zone>text.merlion-arch-bar-title",
        bg_p.clone(),
        bg_m.clone(),
    ));
    out.push(rule(
        ".merlion-arch-badge>circle",
        alloc::format!(
            "{}stroke:var(--merlion-tone, {});{}",
            bg_p,
            t.var(Role::ClusterBorder, false),
            stroke
        ),
        alloc::format!(
            "{}stroke:var(--merlion-tone, {});",
            bg_m,
            t.var(Role::ClusterBorder, true)
        ),
    ));
    let (ip, im) = tone_mix_decl(t, "color", Role::NodeText, TONE_TEXT);
    out.push(rule(".merlion-arch-icon", ip, im));
    let (bp, bm) = tone_mix_decl(t, "color", Role::Fg, TONE_TEXT);
    out.push(rule(".merlion-arch-badge>.merlion-arch-icon", bp, bm));
    out.push(rule(
        ".merlion-arch-item>.merlion-shape.merlion-arch-bare",
        String::from("fill:none;stroke:none;"),
        String::new(),
    ));
    out.push(rule(
        ".merlion-arch-item>.merlion-label",
        alloc::format!("font-size:{};", px(item)),
        String::new(),
    ));
    out.push(rule(
        ".merlion-arch-flow>.merlion-edge-label>.merlion-edge-text",
        alloc::format!("font-size:{};", px(item)),
        String::new(),
    ));
    let column_lit = mix_lit(&t.lit(Role::Border), &t.lit(Role::Bg), 50);
    out.push(rule(
        ".merlion-arch-column-box",
        alloc::format!("fill:{};stroke:none;", column_lit),
        alloc::format!(
            "fill:color-mix(in oklab, {} 50%, {});",
            t.var(Role::Border, true),
            t.var(Role::Bg, true)
        ),
    ));
    let (fg_p, fg_m) = role_decl(t, "fill", Role::Fg);
    out.push(rule(
        ".merlion-arch-column-title",
        alloc::format!("{}text-anchor:start;white-space:pre;", fg_p),
        fg_m.clone(),
    ));
    out.push(rule(
        ".merlion-arch-step>circle",
        alloc::format!(
            "fill:var(--merlion-tone, {});stroke:none;",
            t.var(Role::Accent, false)
        ),
        String::new(),
    ));
    out.push(rule(
        ".merlion-arch-step>text",
        alloc::format!(
            "{}font-size:{};font-weight:600;text-anchor:start;white-space:pre;",
            bg_p_of(t),
            px(item)
        ),
        bg_m,
    ));
    out.push(rule(
        ".merlion-arch-legend-text",
        alloc::format!(
            "{}font-size:{};text-anchor:start;white-space:pre;",
            fg_p,
            px(item)
        ),
        fg_m,
    ));
    let (sp, sm) = role_decl(t, "stroke", Role::Border);
    out.push(rule(
        ".merlion-arch-separator",
        alloc::format!(
            "fill:none;{}{}stroke-dasharray:{};",
            sp,
            stroke,
            SEPARATOR_DASH
        ),
        sm,
    ));
    out.push(rule(
        ".merlion-arch-dim",
        alloc::format!("opacity:{};", DIM_OPACITY),
        String::new(),
    ));
    out
}

fn bg_p_of(t: &Table) -> String {
    role_decl(t, "fill", Role::Bg).0
}

/// The per-role rules of the map's own elements: a zone role tones its header bar,
/// its filled box and its badge; an item role tones its icons.
fn tone_rules(t: &Table, used: &Roles, layer: &Layer) -> Vec<RoleRule> {
    let mut out = Vec::new();
    for (kind, name) in &used.used {
        let Some(tone) = role_tone(layer, *kind, name) else {
            continue;
        };
        let mixed_or_empty = |prop: &str| {
            if tone.mixed != tone.plain {
                alloc::format!("{}:{};", prop, tone.mixed)
            } else {
                String::new()
            }
        };
        match kind {
            Kind::Cluster => {
                out.push(rule(
                    &alloc::format!(".merlion-cc-{}>.merlion-arch-bar", name),
                    alloc::format!("fill:{};", tone.plain),
                    mixed_or_empty("fill"),
                ));
                out.push(rule(
                    &alloc::format!(
                        ".merlion-cc-{}.merlion-arch-filled>.merlion-cluster-box",
                        name
                    ),
                    alloc::format!(
                        "fill:{};",
                        mix_lit(&tone.lit, &t.lit(Role::ClusterBg), FILLED_PCT)
                    ),
                    alloc::format!(
                        "fill:color-mix(in oklab, {} {}%, {});",
                        tone.mixed,
                        FILLED_PCT,
                        t.var(Role::ClusterBg, true)
                    ),
                ));
                out.push(rule(
                    &alloc::format!(".merlion-cc-{}>.merlion-arch-badge>circle", name),
                    alloc::format!("stroke:{};", tone.plain),
                    mixed_or_empty("stroke"),
                ));
                out.push(rule(
                    &alloc::format!(
                        ".merlion-cc-{}>.merlion-arch-badge>.merlion-arch-icon",
                        name
                    ),
                    alloc::format!("color:{};", mix_lit(&tone.lit, &t.lit(Role::Fg), TONE_TEXT)),
                    alloc::format!(
                        "color:color-mix(in oklab, {} {}%, {});",
                        tone.mixed,
                        TONE_TEXT,
                        t.var(Role::Fg, true)
                    ),
                ));
            }
            Kind::Node => {
                out.push(rule(
                    &alloc::format!(".merlion-c-{}>.merlion-arch-icon", name),
                    alloc::format!(
                        "color:{};",
                        mix_lit(&tone.lit, &t.lit(Role::NodeText), TONE_TEXT)
                    ),
                    alloc::format!(
                        "color:color-mix(in oklab, {} {}%, {});",
                        tone.mixed,
                        TONE_TEXT,
                        t.var(Role::NodeText, true)
                    ),
                ));
            }
            Kind::Edge => {}
        }
    }
    out
}

/// The literal tone of `roles` on `kind`, for presentation attributes.
fn tone_lit(layer: &Layer, kind: Kind, roles: &[String]) -> Option<String> {
    let mut tone = None;
    for r in roles {
        if let Some(t) = role_tone(layer, kind, r) {
            tone = Some(t.lit);
        }
    }
    tone
}

/// Lines of `t` as one `<text>`: each line a `<tspan>` with its own `x` and baseline;
/// detail lines carry `merlion-detail`, their size and the detail fill; SemiBold lines
/// carry `merlion-b`; a line that continues a broken word carries `data-merlion-join`.
fn push_text(out: &mut String, t: &Text, class: &str, fill: &str, detail: &str, attrs: &str) {
    if t.label.lines.is_empty() {
        return;
    }
    out.push_str("<text");
    attr(out, "class", class);
    attr(out, "fill", fill);
    out.push_str(attrs);
    out.push('>');
    for (k, line) in t.label.lines.iter().enumerate() {
        out.push_str("<tspan");
        attr_num(out, "x", t.xs.get(k).copied().unwrap_or(0.0));
        attr_num(out, "y", t.ys.get(k).copied().unwrap_or(0.0));
        if t.joins.get(k).copied().unwrap_or(false) {
            out.push_str(" data-merlion-join=\"true\"");
        }
        let bold = line
            .runs
            .first()
            .is_some_and(|r| r.weight == Weight::SemiBold);
        if line.detail {
            out.push_str(" class=\"merlion-detail\"");
            attr_num(out, "font-size", line.size);
            attr(out, "fill", detail);
        } else if bold {
            out.push_str(" class=\"merlion-b\" font-weight=\"600\"");
        }
        out.push('>');
        for run in &line.runs {
            push_escaped(out, &run.text);
        }
        out.push_str("</tspan>");
    }
    out.push_str("</text>");
}

fn push_icon(out: &mut String, at: &IconAt, colour: &str) {
    out.push_str("<path class=\"merlion-arch-icon\"");
    attr(out, "d", &icons::d(at.icon, at.x, at.y, at.size));
    out.push_str(" fill=\"none\" stroke=\"currentColor\"");
    attr(out, "color", colour);
    attr_num(out, "stroke-width", ICON_STROKE);
    out.push_str(" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>");
}

/// Path commands, each number printed through `numfmt`.
fn cmds(parts: &[(char, &[f64])]) -> String {
    let mut d = String::new();
    for (c, v) in parts {
        d.push(*c);
        for (k, n) in v.iter().enumerate() {
            if k > 0 {
                d.push(' ');
            }
            push_num(&mut d, *n);
        }
    }
    d
}

/// A rect with rounded top corners and a square bottom.
fn bar_d(x: f64, y: f64, w: f64, h: f64, r: f64) -> String {
    let r = r.min(w / 2.0).min(h);
    cmds(&[
        ('M', &[x, y + h]),
        ('V', &[y + r]),
        ('A', &[r, r, 0.0, 0.0, 1.0, x + r, y]),
        ('H', &[x + w - r]),
        ('A', &[r, r, 0.0, 0.0, 1.0, x + w, y + r]),
        ('V', &[y + h]),
        ('Z', &[]),
    ])
}

/// A cylinder with caps [`STORE_CAP`] tall: the body, then the front rim of the top cap.
fn store_d(x: f64, y: f64, w: f64, h: f64) -> String {
    let (rx, ry) = (w / 2.0, STORE_CAP / 2.0);
    cmds(&[
        ('M', &[x, y + ry]),
        ('A', &[rx, ry, 0.0, 0.0, 1.0, x + w, y + ry]),
        ('V', &[y + h - ry]),
        ('A', &[rx, ry, 0.0, 0.0, 1.0, x, y + h - ry]),
        ('Z', &[]),
        ('M', &[x + w, y + ry]),
        ('A', &[rx, ry, 0.0, 0.0, 1.0, x, y + ry]),
    ])
}

struct Ctx<'a> {
    spec: &'a Spec,
    geom: &'a Geometry,
    layer: &'a Layer<'a>,
    zone_roles: &'a [(Option<String>, bool)],
    lit: Option<LitSet>,
    stroke: String,
    item_size: String,
}

impl Ctx<'_> {
    fn dimmed(&self, m: Member) -> bool {
        let Some(l) = &self.lit else { return false };
        let own = match m {
            Member::Item(i) => !l.items[i],
            Member::Zone(z) => !l.zones[z],
        };
        // Only the outermost dimmed element carries the class, so opacity never compounds.
        own && self.spec.parent(m).is_none_or(|p| l.zones[p])
    }

    fn zone(&self, out: &mut String, z: usize) {
        let spec = self.spec;
        let zone = &spec.zones[z];
        let g = &self.geom.zones[z];
        let (role, auto) = &self.zone_roles[z];
        let roles: Vec<String> = role.iter().cloned().collect();
        let mut class = String::new();
        if zone.titled() {
            class.push_str("merlion-cluster ");
        }
        class.push_str("merlion-arch-zone merlion-arch-");
        class.push_str(zone.style.as_str());
        if !zone.titled() {
            class.push_str(" merlion-arch-untitled");
        }
        for r in &roles {
            class.push_str(" merlion-cc-");
            class.push_str(r);
        }
        if *auto {
            class.push(' ');
            class.push_str(super::auto::MARKER);
        }
        if self.dimmed(Member::Zone(z)) {
            class.push_str(" merlion-arch-dim");
        }
        out.push_str("<g");
        attr(out, "class", &class);
        attr(out, "data-merlion-id", &zone.id);
        if self.dimmed(Member::Zone(z)) {
            out.push_str(" opacity=\"");
            out.push_str(DIM_OPACITY);
            out.push('"');
        }
        out.push_str(">\n");
        let tone = tone_lit(self.layer, Kind::Cluster, &roles);
        let mut paint = Paint {
            fill: self.layer.lit(Role::ClusterBg),
            stroke: self.layer.lit(Role::ClusterBorder),
            text: self.layer.lit(Role::Fg),
            dash: None,
        };
        if let Some(t) = &tone {
            paint.fill = mix_lit(t, &self.layer.lit(Role::ClusterBg), TONE_CLUSTER_FILL);
            paint.text = mix_lit(t, &self.layer.lit(Role::Fg), TONE_TEXT);
            paint.stroke = t.clone();
        }
        let (_, dash) = self.layer.role_paint(Kind::Cluster, &roles);
        paint.dash = dash;
        if zone.style == ZoneStyle::Dashed && paint.dash.is_none() {
            paint.dash = Some(String::from(ZONE_DASH));
        }
        if zone.style != ZoneStyle::None {
            out.push_str("<rect class=\"merlion-cluster-box\"");
            attr_num(out, "x", g.rect.x);
            attr_num(out, "y", g.rect.y);
            attr_num(out, "width", nonneg(g.rect.w));
            attr_num(out, "height", nonneg(g.rect.h));
            attr_num(out, "rx", CLUSTER_RADIUS);
            if zone.style == ZoneStyle::Filled {
                let base = tone
                    .clone()
                    .unwrap_or_else(|| self.layer.lit(Role::ClusterBorder));
                attr(
                    out,
                    "fill",
                    &mix_lit(&base, &self.layer.lit(Role::ClusterBg), FILLED_PCT),
                );
                out.push_str(" stroke=\"none\"");
            } else {
                attr(out, "fill", &paint.fill);
                attr(out, "stroke", &paint.stroke);
            }
            attr(out, "stroke-width", &self.stroke);
            if let Some(d) = &paint.dash {
                attr(out, "stroke-dasharray", d);
            }
            out.push_str("/>");
        }
        let detail = self.layer.lit(Role::NodeDetail);
        if let (Some(t), Some(h)) = (&g.title, g.header) {
            if zone.header == Header::Bar {
                out.push_str("<path class=\"merlion-arch-bar\"");
                attr(out, "d", &bar_d(h.x, h.y, h.w, h.h, CLUSTER_RADIUS));
                let fill = tone.clone().unwrap_or_else(|| self.layer.lit(Role::Fg));
                attr(out, "fill", &fill);
                out.push_str("/>");
                push_text(
                    out,
                    t,
                    "merlion-cluster-title merlion-arch-bar-title",
                    &self.layer.lit(Role::Bg),
                    &detail,
                    "",
                );
            } else {
                push_text(out, t, "merlion-cluster-title", &paint.text, &detail, "");
            }
        }
        if let Some((cx, cy, icon)) = &g.badge {
            out.push_str("<g class=\"merlion-arch-badge\"><circle");
            attr_num(out, "cx", *cx);
            attr_num(out, "cy", *cy);
            attr_num(out, "r", crate::architecture::layout::BADGE_R);
            attr(out, "fill", &self.layer.lit(Role::Bg));
            attr(out, "stroke", &paint.stroke);
            attr(out, "stroke-width", &self.stroke);
            out.push_str("/>");
            push_icon(out, icon, &paint.text);
            out.push_str("</g>");
        }
        out.push('\n');
        for m in spec.members(z) {
            match m {
                Member::Zone(k) => self.zone(out, k),
                Member::Item(i) => self.item(out, i),
            }
        }
        out.push_str("</g>\n");
    }

    fn item(&self, out: &mut String, i: usize) {
        let it = &self.spec.items[i];
        let g = &self.geom.items[i];
        let roles: Vec<String> = it.role.iter().cloned().collect();
        let mut class = String::from("merlion-node merlion-arch-item merlion-arch-");
        class.push_str(it.form.as_str());
        for r in &roles {
            class.push_str(" merlion-c-");
            class.push_str(r);
        }
        let dim = self.dimmed(Member::Item(i));
        if dim {
            class.push_str(" merlion-arch-dim");
        }
        out.push_str("<g");
        attr(out, "class", &class);
        attr(out, "data-merlion-id", &it.id);
        out.push_str(" data-merlion-rank=\"0\"");
        if dim {
            out.push_str(" opacity=\"");
            out.push_str(DIM_OPACITY);
            out.push('"');
        }
        out.push('>');
        let mut paint = Paint {
            fill: self.layer.lit(Role::NodeBg),
            stroke: self.layer.lit(Role::NodeBorder),
            text: self.layer.lit(Role::NodeText),
            dash: None,
        };
        paint.roles(
            self.layer,
            Kind::Node,
            &roles,
            Role::NodeBg,
            TONE_FILL,
            Role::NodeText,
        );
        let r = g.rect;
        let d = match it.shape {
            Some(ItemShape::Box) => shapes::shape_d(Shape::Round, r.cx(), r.cy(), r.w, r.h),
            Some(ItemShape::Pill) => shapes::shape_d(Shape::Stadium, r.cx(), r.cy(), r.w, r.h),
            Some(ItemShape::Store) => store_d(r.x, r.y, r.w, r.h),
            None => shapes::shape_d(Shape::Rect, r.cx(), r.cy(), r.w, r.h),
        };
        out.push_str("<path");
        if it.shape.is_some() {
            out.push_str(" class=\"merlion-shape\"");
            attr(out, "d", &d);
            attr(out, "fill", &paint.fill);
            attr(out, "stroke", &paint.stroke);
            attr(out, "stroke-width", &self.stroke);
            if let Some(dash) = &paint.dash {
                attr(out, "stroke-dasharray", dash);
            }
        } else {
            out.push_str(" class=\"merlion-shape merlion-arch-bare\"");
            attr(out, "d", &d);
            out.push_str(" fill=\"none\" stroke=\"none\" pointer-events=\"all\"");
        }
        out.push_str("/>");
        for icon in g.icon.iter().chain(&g.markers) {
            push_icon(out, icon, &paint.text);
        }
        let mut size = String::from(" font-size=\"");
        size.push_str(&self.item_size);
        size.push('"');
        push_text(
            out,
            &g.text,
            "merlion-label",
            &paint.text,
            &self.layer.lit(Role::NodeDetail),
            &size,
        );
        out.push_str("</g>\n");
    }
}

/// The number `n` centred on (`cx`, `cy`) inside a step badge.
fn push_step(out: &mut String, cx: f64, cy: f64, n: u32, size: f64, layer: &Layer) {
    let label = alloc::format!("{}", n);
    let mut scratch = Diagnostics::new(false);
    let l = crate::text::layout_plain(
        &label,
        &TextStyle {
            font_size: size,
            weight: Weight::SemiBold,
            italic: false,
        },
        f64::INFINITY,
        &mut scratch,
    );
    out.push_str("<g class=\"merlion-arch-step\"><circle");
    attr_num(out, "cx", cx);
    attr_num(out, "cy", cy);
    attr_num(out, "r", STEP_R);
    attr(out, "fill", &layer.lit(Role::Accent));
    out.push_str("/><text");
    attr_num(out, "x", cx - l.width / 2.0);
    attr_num(out, "y", cy - l.height / 2.0 + l.ascent);
    attr(out, "fill", &layer.lit(Role::Bg));
    attr_num(out, "font-size", size);
    out.push_str(" font-weight=\"600\">");
    out.push_str(&label);
    out.push_str("</text></g>");
}

pub fn draw_architecture(
    spec: &Spec,
    geom: &Geometry,
    routes: &Routes,
    view: Option<usize>,
    opts: &RenderOptions,
    id: &str,
    diags: &mut Diagnostics,
) -> DrawOutput {
    let id = safe_root_id(id);
    let outline = outline_architecture(spec, view);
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
    let rules_of = |layer: &Layer, palette: Vec<RoleRule>| {
        let mut r = base_rules(&layer.table, geom.item_size);
        r.extend(built_in_rules(&used, layer));
        r.extend(super::sequence::cluster_tone_rules(&used, layer));
        r.extend(palette);
        r.extend(tone_rules(&layer.table, &used, layer));
        r
    };
    let light_roles = rules_of(&light, palette_light);
    let dark_roles = dark.as_ref().map(|d| rules_of(d, palette_dark));

    let (w, h) = (nonneg(geom.width), nonneg(geom.height));
    let mut out = String::with_capacity(8192 + spec.items.len() * 600 + spec.flows.len() * 300);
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
    out.push_str(" class=\"merlion merlion-architecture\" data-merlion-architecture=\"1\"");
    if let Some(v) = view {
        attr(&mut out, "data-merlion-view", &spec.views[v].id);
    }
    attr(&mut out, "data-merlion-version", crate::VERSION);
    out.push_str(">\n");
    let _ = write!(out, "<title id=\"{id}-title\">");
    push_escaped(&mut out, &spec.title);
    if let Some(v) = view {
        out.push_str(": ");
        push_escaped(&mut out, &spec.views[v].title);
    }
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
        source: &[],
        sequence: false,
    };
    let dark_style = match (&dark, &dark_roles) {
        (Some(d), Some(roles)) => Some(style::Layer {
            table: &d.table,
            roles,
            source: &[],
            sequence: false,
        }),
        _ => None,
    };
    let has_detail = spec.items.iter().any(|i| i.detail.is_some());
    out.push_str("<style>");
    out.push_str(&style::build(
        &id,
        opts.font,
        geom.font_size,
        has_detail.then_some(geom.detail_size),
        font_css.as_deref(),
        &light_style,
        dark_style.as_ref(),
    ));
    out.push_str("</style>\n");
    if !spec.flows.is_empty() {
        push_defs(
            &mut out,
            &id,
            &[MarkerDef {
                kind: Arrow::Arrow,
                roles: Vec::new(),
                name: String::from("arrow"),
                colour: light.lit(Role::Edge),
            }],
        );
        out.push('\n');
    }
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
    let mut item_size = String::new();
    push_num(&mut item_size, geom.item_size);
    let cx = Ctx {
        spec,
        geom,
        layer: &light,
        zone_roles: &zones,
        lit: view.map(|v| lit_set(spec, v)),
        stroke: stroke_attr(&light.table),
        item_size,
    };

    if spec.columns.iter().any(|c| c.title.is_some()) {
        out.push_str("<g class=\"merlion-arch-columns\">");
        let column_fill = mix_lit(&light.lit(Role::Border), &light.lit(Role::Bg), 50);
        for (c, g) in spec.columns.iter().zip(&geom.columns) {
            let Some((r, t)) = &g.header else { continue };
            out.push_str("<g class=\"merlion-arch-column\"");
            attr(&mut out, "data-merlion-id", &c.id);
            out.push_str("><rect class=\"merlion-arch-column-box\"");
            attr_num(&mut out, "x", r.x);
            attr_num(&mut out, "y", r.y);
            attr_num(&mut out, "width", nonneg(r.w));
            attr_num(&mut out, "height", nonneg(r.h));
            attr_num(&mut out, "rx", CLUSTER_RADIUS);
            attr(&mut out, "fill", &column_fill);
            out.push_str(" stroke=\"none\"/>");
            push_text(
                &mut out,
                t,
                "merlion-arch-column-title",
                &light.lit(Role::Fg),
                &light.lit(Role::NodeDetail),
                "",
            );
            out.push_str("</g>");
        }
        out.push_str("</g>\n");
    }
    for &(x, y0, y1) in &geom.separators {
        out.push_str("<path class=\"merlion-arch-separator\"");
        let mut d = String::from("M");
        push_num(&mut d, x);
        d.push(' ');
        push_num(&mut d, y0);
        d.push('V');
        push_num(&mut d, y1);
        attr(&mut out, "d", &d);
        out.push_str(" fill=\"none\"");
        attr(&mut out, "stroke", &light.lit(Role::Border));
        attr(&mut out, "stroke-width", &cx.stroke);
        attr(&mut out, "stroke-dasharray", SEPARATOR_DASH);
        out.push_str("/>\n");
    }
    for (m, _) in spec.top() {
        match m {
            Member::Zone(z) => cx.zone(&mut out, z),
            Member::Item(i) => cx.item(&mut out, i),
        }
    }
    let edge = light.lit(Role::Edge);
    let text = light.lit(Role::Fg);
    for (k, (f, g)) in spec.flows.iter().zip(&routes.flows).enumerate() {
        let id_of = |e: End| match e {
            End::Item(i) => spec.items[i].id.as_str(),
            End::Zone(z) => spec.zones[z].id.as_str(),
            End::Column(c) => spec.columns[c].id.as_str(),
        };
        let dim = cx.lit.as_ref().is_some_and(|l| !l.flows[k]);
        out.push_str("<g");
        attr(
            &mut out,
            "class",
            if dim {
                "merlion-edge merlion-arch-flow merlion-arch-dim"
            } else {
                "merlion-edge merlion-arch-flow"
            },
        );
        attr(&mut out, "data-merlion-from", id_of(f.from));
        attr(&mut out, "data-merlion-to", id_of(f.to));
        if let Some(fid) = &f.id {
            attr(&mut out, "data-merlion-id", fid);
        }
        if let Some(s) = f.step {
            let _ = write!(out, " data-merlion-step=\"{}\"", s);
        }
        if dim {
            out.push_str(" opacity=\"");
            out.push_str(DIM_OPACITY);
            out.push('"');
        }
        out.push('>');
        out.push_str("<path");
        attr(
            &mut out,
            "class",
            if f.dashed {
                "merlion-edge-path merlion-dotted"
            } else {
                "merlion-edge-path"
            },
        );
        attr(
            &mut out,
            "d",
            &super::path::edge_d(&g.points, EdgeStyle::Orthogonal),
        );
        out.push_str(" fill=\"none\"");
        attr(&mut out, "stroke", &edge);
        attr(&mut out, "stroke-width", &cx.stroke);
        if f.dashed {
            out.push_str(" stroke-dasharray=\"3 3\"");
        }
        if f.both {
            let _ = write!(out, " marker-start=\"url(#{}-arrow)\"", id);
        }
        let _ = write!(out, " marker-end=\"url(#{}-arrow)\"/>", id);
        if let Some(l) = &g.label {
            out.push_str("<g class=\"merlion-edge-label\"><rect class=\"merlion-edge-label-bg\"");
            attr_num(&mut out, "x", l.x - l.w / 2.0);
            attr_num(&mut out, "y", l.y - l.h / 2.0);
            attr_num(&mut out, "width", nonneg(l.w));
            attr_num(&mut out, "height", nonneg(l.h));
            attr_num(&mut out, "rx", CHIP_RADIUS);
            attr(&mut out, "fill", &light.lit(Role::EdgeLabelBg));
            out.push_str("/>");
            let mut size = String::from(" font-size=\"");
            size.push_str(&cx.item_size);
            size.push('"');
            super::label::push_label_with(
                &mut out,
                &l.label,
                l.x,
                l.y,
                "merlion-edge-text",
                &text,
                &light.lit(Role::NodeDetail),
                &size,
            );
            out.push_str("</g>");
        }
        if let (Some(p), Some(n)) = (g.step, f.step) {
            push_step(&mut out, p.x, p.y, n, geom.item_size, &light);
        }
        out.push_str("</g>\n");
    }
    if !geom.legend.is_empty() {
        out.push_str("<g class=\"merlion-arch-legend\">");
        for e in &geom.legend {
            let f = &spec.flows[e.flow];
            let dim = cx.lit.as_ref().is_some_and(|l| !l.flows[e.flow]);
            out.push_str("<g");
            attr(
                &mut out,
                "class",
                if dim {
                    "merlion-arch-legend-entry merlion-arch-dim"
                } else {
                    "merlion-arch-legend-entry"
                },
            );
            if dim {
                out.push_str(" opacity=\"");
                out.push_str(DIM_OPACITY);
                out.push('"');
            }
            out.push('>');
            if let Some(n) = f.step {
                push_step(&mut out, e.cx, e.cy, n, geom.item_size, &light);
            }
            let mut size = String::from(" font-size=\"");
            size.push_str(&cx.item_size);
            size.push('"');
            push_text(
                &mut out,
                &e.text,
                "merlion-arch-legend-text",
                &text,
                &light.lit(Role::NodeDetail),
                &size,
            );
            out.push_str("</g>");
        }
        out.push_str("</g>\n");
    }
    out.push_str("</g>\n</svg>\n");
    DrawOutput { svg: out, outline }
}
