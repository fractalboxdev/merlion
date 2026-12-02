//! The typed `merlion-architecture/1` spec, read from JSON (specs/architecture-map.md#spec).
//!
//! Reading checks everything layout needs: member names and types, ids, roles, counts
//! and text lengths (`E021`), placement on the grid and in zones (`E026`), and every id
//! a flow, a view or `in` names (`E027`). An unknown member is an error, so a misspelt key
//! never silently draws a different map. Every error names its JSON Pointer path.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use super::icons::{self, Icon};
use crate::chart::json::{Kind, Value};
use crate::diag::{Diagnostics, Severity};
use crate::jsonspec::{self, child, get, index, E_SPEC, E_TOO_LARGE};

/// Placement (`E026`) and unknown-id (`E027`) errors, and an unknown icon (`W027`).
pub const E_PLACEMENT: &str = "E026";
pub const E_UNKNOWN_ID: &str = "E027";
pub const W_ICON: &str = "W027";

/// Limits of one spec (specs/architecture-map.md#limits).
pub const MAX_COLUMNS: usize = 16;
pub const MAX_ROWS: u32 = 64;
pub const MAX_ZONES: usize = 64;
pub const MAX_ITEMS: usize = 1_000;
pub const MAX_FLOWS: usize = 500;
pub const MAX_VIEWS: usize = 16;
pub const MAX_LIT: usize = 2_000;
pub const MAX_LIST: usize = 12;
pub const MAX_ZONE_COLS: u32 = 8;
/// Zones nest at most this deep; a top-level zone is depth 1.
pub const MAX_DEPTH: usize = 4;
pub const MAX_STEP: u32 = 99;
pub const MAX_TITLE: usize = 200;
pub const MAX_DESCRIPTION: usize = 2_000;
/// A column, zone or view title, an item label, a list entry and a flow label.
pub const MAX_NAME: usize = 80;
pub const MAX_DETAIL: usize = 400;
pub const MAX_NOTE: usize = 200;

#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub id: String,
    pub title: Option<String>,
    /// A dashed rule in the gutter before this column.
    pub separator: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Header {
    Bar,
    Plain,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoneStyle {
    Solid,
    Dashed,
    Filled,
    None,
}

impl ZoneStyle {
    pub fn as_str(self) -> &'static str {
        match self {
            ZoneStyle::Solid => "solid",
            ZoneStyle::Dashed => "dashed",
            ZoneStyle::Filled => "filled",
            ZoneStyle::None => "none",
        }
    }
}

/// A top-level cell: `column`, `column + span − 1` × `row`, `row + rows − 1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct At {
    pub column: usize,
    pub span: usize,
    pub row: usize,
    pub rows: usize,
}

/// Where a zone or an item sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// On the top-level grid.
    Top(At),
    /// A member of zone `zone`, `span` member columns wide.
    In { zone: usize, span: usize },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub id: String,
    pub title: Option<String>,
    pub header: Header,
    pub style: ZoneStyle,
    pub role: Option<String>,
    pub icon: Option<Icon>,
    pub cols: usize,
    pub place: Place,
}

impl Zone {
    /// Whether the zone draws its title, which makes it a cluster group.
    pub fn titled(&self) -> bool {
        self.title.is_some() && self.header != Header::None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Chip,
    Icon,
    Row,
    Card,
    List,
}

impl Form {
    pub fn as_str(self) -> &'static str {
        match self {
            Form::Chip => "chip",
            Form::Icon => "icon",
            Form::Row => "row",
            Form::Card => "card",
            Form::List => "list",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemShape {
    Box,
    Store,
    Pill,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub label: String,
    pub detail: Option<String>,
    pub icon: Option<Icon>,
    pub form: Form,
    /// The outline drawn around the item; `None` draws none.
    pub shape: Option<ItemShape>,
    pub role: Option<String>,
    pub list: Vec<String>,
    pub check: bool,
    pub place: Place,
}

/// A flow endpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum End {
    Item(usize),
    Zone(usize),
    Column(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Around {
    Top,
    Bottom,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Flow {
    pub id: Option<String>,
    pub from: End,
    pub to: End,
    pub label: Option<String>,
    pub step: Option<u32>,
    pub note: Option<String>,
    pub dashed: bool,
    pub both: bool,
    pub around: Option<Around>,
    /// The flow object's byte span in the source, for diagnostics found after reading.
    pub span: (usize, usize),
}

/// An element a view lights.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lit {
    Item(usize),
    Zone(usize),
    Flow(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub id: String,
    pub title: String,
    pub lit: Vec<Lit>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    pub title: String,
    pub description: Option<String>,
    pub columns: Vec<Column>,
    pub zones: Vec<Zone>,
    pub items: Vec<Item>,
    pub flows: Vec<Flow>,
    pub views: Vec<View>,
}

/// A zone or an item, as a member of a zone or of the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Member {
    Zone(usize),
    Item(usize),
}

impl Spec {
    /// Where `m` sits.
    pub fn place(&self, m: Member) -> Place {
        match m {
            Member::Zone(z) => self.zones[z].place,
            Member::Item(i) => self.items[i].place,
        }
    }

    /// The zone holding `m`, if any.
    pub fn parent(&self, m: Member) -> Option<usize> {
        match self.place(m) {
            Place::In { zone, .. } => Some(zone),
            Place::Top(_) => None,
        }
    }

    /// The members of zone `z` in drawing order: its zones in `zones` order, then its
    /// items in `items` order.
    pub fn members(&self, z: usize) -> Vec<Member> {
        let zones = (0..self.zones.len())
            .filter(|&k| self.parent(Member::Zone(k)) == Some(z))
            .map(Member::Zone);
        let items = (0..self.items.len())
            .filter(|&k| self.parent(Member::Item(k)) == Some(z))
            .map(Member::Item);
        zones.chain(items).collect()
    }

    /// The top-level cells in drawing order: zones, then items.
    pub fn top(&self) -> Vec<(Member, At)> {
        let zones = self
            .zones
            .iter()
            .enumerate()
            .filter_map(|(k, z)| match z.place {
                Place::Top(at) => Some((Member::Zone(k), at)),
                Place::In { .. } => None,
            });
        let items = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(k, i)| match i.place {
                Place::Top(at) => Some((Member::Item(k), at)),
                Place::In { .. } => None,
            });
        zones.chain(items).collect()
    }

    /// The zones enclosing `m`, innermost first.
    pub fn ancestors(&self, m: Member) -> Vec<usize> {
        let mut out = Vec::new();
        let mut at = self.parent(m);
        while let Some(z) = at {
            if out.contains(&z) || out.len() > MAX_DEPTH {
                break;
            }
            out.push(z);
            at = self.parent(Member::Zone(z));
        }
        out
    }

    /// The top-level cell `m` lies in.
    pub fn cell(&self, m: Member) -> Option<At> {
        let top = match self.ancestors(m).last() {
            Some(&z) => Member::Zone(z),
            None => m,
        };
        match self.place(top) {
            Place::Top(at) => Some(at),
            Place::In { .. } => None,
        }
    }

    /// The step legend: each flow with a note, by step number, then flow order.
    pub fn legend(&self) -> Vec<usize> {
        let mut out: Vec<usize> = (0..self.flows.len())
            .filter(|&f| self.flows[f].note.is_some())
            .collect();
        out.sort_by_key(|&f| (self.flows[f].step, f));
        out
    }
}

/// Why a spec cannot be drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadError {
    /// The diagnostics say why.
    Invalid,
    /// More than [`MAX_ZONES`] zones, [`MAX_ITEMS`] items or [`MAX_FLOWS`] flows (`E004`).
    TooLarge,
}

/// An id named by a member, kept with its position until every id is known.
#[derive(Clone, Debug)]
struct Ref {
    id: String,
    start: usize,
    end: usize,
    path: String,
}

/// A top-level `at` as written, kept until the columns are known.
#[derive(Clone, Debug)]
struct RawAt {
    column: Option<Result<usize, Ref>>,
    span: u32,
    row: u32,
    rows: u32,
    start: usize,
    end: usize,
    path: String,
}

/// A zone or an item's placement as written.
#[derive(Clone, Debug)]
enum RawPlace {
    Top(RawAt),
    In {
        zone: Ref,
        span: u32,
        start: usize,
        end: usize,
        path: String,
    },
    Missing,
}

struct RawFlow {
    flow: Flow,
    from: Option<Ref>,
    to: Option<Ref>,
    start: usize,
    end: usize,
    path: String,
}

struct RawView {
    id: String,
    title: String,
    lit: Vec<Ref>,
}

struct Reader<'a> {
    base: jsonspec::Reader<'a>,
    too_large: bool,
}

impl<'a> core::ops::Deref for Reader<'a> {
    type Target = jsonspec::Reader<'a>;
    fn deref(&self) -> &Self::Target {
        &self.base
    }
}

impl core::ops::DerefMut for Reader<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.base
    }
}

impl Reader<'_> {
    fn reference(&mut self, v: &Value, path: &str) -> Option<Ref> {
        let id = self.id_ref(v, path)?;
        Some(Ref {
            id,
            start: v.start,
            end: v.end,
            path: String::from(path),
        })
    }

    /// The elements of `v`, an array of at most `max`; past it, `E004` once.
    fn elements<'v>(&mut self, v: &'v Value, path: &str, max: usize, plural: &str) -> &'v [Value] {
        let Kind::Arr(items) = &v.kind else {
            self.shape(
                v,
                path,
                &alloc::format!("expected an array of {}, found {}", plural, v.type_name()),
            );
            return &[];
        };
        if items.len() > max {
            self.too_large = true;
            self.error(
                E_TOO_LARGE,
                v.start,
                v.end,
                path,
                &alloc::format!("more than {} {}", max, plural),
            );
            return &[];
        }
        items
    }

    fn icon(&mut self, v: &Value, path: &str) -> Option<Icon> {
        let Some(name) = v.as_str() else {
            self.shape(
                v,
                path,
                &alloc::format!("expected an icon name, found {}", v.type_name()),
            );
            return None;
        };
        let found = icons::by_name(name);
        if found.is_none() {
            let message = alloc::format!(
                "unknown icon `{}`; the item draws no icon",
                crate::diag::excerpt(name)
            );
            self.report(Severity::Warning, W_ICON, v.start, v.end, path, &message);
        }
        found
    }

    fn at(&mut self, v: &Value, path: &str) -> Option<RawAt> {
        let m = self.members(v, path)?;
        self.known(m, &["column", "span", "row", "rows"], path);
        let column = self.required(v, m, "column", path).and_then(|c| {
            let p = child(path, "column");
            match &c.kind {
                Kind::Str(_) => self.reference(c, &p).map(Err),
                Kind::Num(_) => self
                    .integer(c, &p, (0, MAX_COLUMNS as u32 - 1))
                    .map(|n| Ok(n as usize)),
                _ => {
                    self.shape(
                        c,
                        &p,
                        &alloc::format!(
                            "expected a column index or a column id, found {}",
                            c.type_name()
                        ),
                    );
                    None
                }
            }
        });
        let num = |r: &mut Self, key: &str, range: (u32, u32), default: u32| match get(m, key) {
            Some(x) => r.integer(x, &child(path, key), range),
            None => Some(default),
        };
        let span = num(self, "span", (1, MAX_COLUMNS as u32), 1);
        let row = num(self, "row", (0, MAX_ROWS - 1), 0);
        let rows = num(self, "rows", (1, MAX_ROWS), 1);
        Some(RawAt {
            column: Some(column?),
            span: span?,
            row: row?,
            rows: rows?,
            start: v.start,
            end: v.end,
            path: String::from(path),
        })
    }

    /// The placement members `in`, `at` and `span` of a zone or an item.
    fn place(&mut self, v: &Value, m: &[(String, Value)], path: &str) -> RawPlace {
        let at = get(m, "at");
        let inside = get(m, "in");
        let span = get(m, "span");
        match (inside, at) {
            (Some(i), None) => {
                let span = match span {
                    Some(s) => self.integer(s, &child(path, "span"), (1, MAX_ZONE_COLS)),
                    None => Some(1),
                };
                match (self.reference(i, &child(path, "in")), span) {
                    (Some(zone), Some(span)) => RawPlace::In {
                        zone,
                        span,
                        start: v.start,
                        end: v.end,
                        path: String::from(path),
                    },
                    _ => RawPlace::Missing,
                }
            }
            (Some(_), Some(a)) => {
                self.shape(
                    a,
                    &child(path, "at"),
                    "`at` places a top-level member; a member `in` a zone flows in order",
                );
                RawPlace::Missing
            }
            (None, Some(a)) => {
                if let Some(s) = span {
                    self.shape(
                        s,
                        &child(path, "span"),
                        "`span` spans zone member columns; a top-level member spans with `at.span`",
                    );
                }
                match self.at(a, &child(path, "at")) {
                    Some(at) => RawPlace::Top(at),
                    None => RawPlace::Missing,
                }
            }
            (None, None) => {
                self.error(
                    E_SPEC,
                    v.start,
                    v.start + 1,
                    path,
                    "missing member `at` (a top-level cell) or `in` (a zone)",
                );
                RawPlace::Missing
            }
        }
    }

    fn column(&mut self, v: &Value, path: &str) -> Option<Column> {
        let m = self.members(v, path)?;
        self.known(m, &["id", "title", "separator"], path);
        let id = self
            .required(v, m, "id", path)
            .and_then(|x| self.id(x, &child(path, "id")));
        let title = get(m, "title").and_then(|x| self.text(x, &child(path, "title"), MAX_NAME));
        let separator = match get(m, "separator") {
            Some(x) => {
                let p = child(path, "separator");
                let on = self.choice(x, &p, &[("dashed", true)]).unwrap_or(false);
                if on && path == "/columns/0" {
                    self.error(
                        E_PLACEMENT,
                        x.start,
                        x.end,
                        &p,
                        "column 0 has no gutter before it for a separator",
                    );
                }
                on
            }
            None => false,
        };
        Some(Column {
            id: id?,
            title,
            separator,
        })
    }

    fn zone(&mut self, v: &Value, path: &str) -> Option<(Zone, RawPlace)> {
        let m = self.members(v, path)?;
        self.known(
            m,
            &[
                "id", "title", "header", "style", "role", "icon", "cols", "in", "at", "span",
            ],
            path,
        );
        let id = self
            .required(v, m, "id", path)
            .and_then(|x| self.id(x, &child(path, "id")));
        let title = get(m, "title").and_then(|x| self.text(x, &child(path, "title"), MAX_NAME));
        let header = match get(m, "header") {
            Some(x) => {
                let h = self.choice(
                    x,
                    &child(path, "header"),
                    &[
                        ("bar", Header::Bar),
                        ("plain", Header::Plain),
                        ("none", Header::None),
                    ],
                );
                if h.is_some_and(|h| h != Header::None) && get(m, "title").is_none() {
                    self.shape(x, &child(path, "header"), "a header needs a `title`");
                }
                h
            }
            None => Some(if get(m, "title").is_some() {
                Header::Plain
            } else {
                Header::None
            }),
        };
        let style = match get(m, "style") {
            Some(x) => self.choice(
                x,
                &child(path, "style"),
                &[
                    ("solid", ZoneStyle::Solid),
                    ("dashed", ZoneStyle::Dashed),
                    ("filled", ZoneStyle::Filled),
                    ("none", ZoneStyle::None),
                ],
            ),
            None => Some(ZoneStyle::Solid),
        };
        let role = get(m, "role").and_then(|x| self.role(x, &child(path, "role")));
        let icon = get(m, "icon").and_then(|x| self.icon(x, &child(path, "icon")));
        let cols = match get(m, "cols") {
            Some(x) => self.integer(x, &child(path, "cols"), (1, MAX_ZONE_COLS)),
            None => Some(1),
        };
        let place = self.place(v, m, path);
        Some((
            Zone {
                id: id?,
                title,
                header: header?,
                style: style?,
                role,
                icon,
                cols: cols? as usize,
                place: Place::Top(At {
                    column: 0,
                    span: 1,
                    row: 0,
                    rows: 1,
                }),
            },
            place,
        ))
    }

    fn item(&mut self, v: &Value, path: &str) -> Option<(Item, RawPlace)> {
        let m = self.members(v, path)?;
        self.known(
            m,
            &[
                "id", "label", "detail", "icon", "form", "shape", "role", "list", "check", "in",
                "at", "span",
            ],
            path,
        );
        let id = self
            .required(v, m, "id", path)
            .and_then(|x| self.id(x, &child(path, "id")));
        let label = self
            .required(v, m, "label", path)
            .and_then(|x| self.text(x, &child(path, "label"), MAX_NAME));
        let detail =
            get(m, "detail").and_then(|x| self.text(x, &child(path, "detail"), MAX_DETAIL));
        let icon = get(m, "icon").and_then(|x| self.icon(x, &child(path, "icon")));
        let form = match get(m, "form") {
            Some(x) => self.choice(
                x,
                &child(path, "form"),
                &[
                    ("chip", Form::Chip),
                    ("icon", Form::Icon),
                    ("row", Form::Row),
                    ("card", Form::Card),
                    ("list", Form::List),
                ],
            ),
            None => Some(Form::Chip),
        };
        let shape = match get(m, "shape") {
            Some(x) => self
                .choice(
                    x,
                    &child(path, "shape"),
                    &[
                        ("box", ItemShape::Box),
                        ("store", ItemShape::Store),
                        ("pill", ItemShape::Pill),
                    ],
                )
                .map(Some),
            None => Some((form == Some(Form::Chip)).then_some(ItemShape::Box)),
        };
        let role = get(m, "role").and_then(|x| self.role(x, &child(path, "role")));
        let mut list = Vec::new();
        match (get(m, "list"), form) {
            (Some(x), Some(Form::List)) => {
                let p = child(path, "list");
                if let Some(entries) = self.array(x, &p, (1, MAX_LIST), ("entry", "entries")) {
                    for (i, e) in entries.iter().enumerate() {
                        if let Some(t) = self.text(e, &index(&p, i), MAX_NAME) {
                            list.push(t);
                        }
                    }
                }
            }
            (Some(x), Some(_)) => {
                self.shape(x, &child(path, "list"), "`list` needs `form: \"list\"`");
            }
            (None, Some(Form::List)) => {
                self.error(
                    E_SPEC,
                    v.start,
                    v.start + 1,
                    path,
                    "missing member `list` (a list item's entries)",
                );
            }
            _ => {}
        }
        let check = match get(m, "check") {
            Some(x) => {
                let b = self.boolean(x, &child(path, "check"));
                if form.is_some_and(|f| f != Form::List) {
                    self.shape(x, &child(path, "check"), "`check` needs `form: \"list\"`");
                }
                b.unwrap_or(false)
            }
            None => false,
        };
        let place = self.place(v, m, path);
        Some((
            Item {
                id: id?,
                label: label?,
                detail,
                icon,
                form: form?,
                shape: shape?,
                role,
                list,
                check,
                place: Place::Top(At {
                    column: 0,
                    span: 1,
                    row: 0,
                    rows: 1,
                }),
            },
            place,
        ))
    }

    fn flow(&mut self, v: &Value, path: &str) -> Option<RawFlow> {
        let m = self.members(v, path)?;
        self.known(
            m,
            &[
                "id", "from", "to", "label", "step", "note", "style", "both", "around",
            ],
            path,
        );
        let id = match get(m, "id") {
            Some(x) => Some(self.id(x, &child(path, "id"))?),
            None => None,
        };
        let from = self
            .required(v, m, "from", path)
            .and_then(|x| self.reference(x, &child(path, "from")));
        let to = self
            .required(v, m, "to", path)
            .and_then(|x| self.reference(x, &child(path, "to")));
        let label = get(m, "label").and_then(|x| self.text(x, &child(path, "label"), MAX_NAME));
        let step =
            get(m, "step").and_then(|x| self.integer(x, &child(path, "step"), (1, MAX_STEP)));
        let note = get(m, "note").and_then(|x| {
            if get(m, "step").is_none() {
                self.shape(
                    x,
                    &child(path, "note"),
                    "a `note` needs a `step` to number it",
                );
            }
            self.text(x, &child(path, "note"), MAX_NOTE)
        });
        let dashed = match get(m, "style") {
            Some(x) => self.choice(
                x,
                &child(path, "style"),
                &[("solid", false), ("dashed", true)],
            )?,
            None => false,
        };
        let both = match get(m, "both") {
            Some(x) => self.boolean(x, &child(path, "both"))?,
            None => false,
        };
        let around = match get(m, "around") {
            Some(x) => Some(self.choice(
                x,
                &child(path, "around"),
                &[("top", Around::Top), ("bottom", Around::Bottom)],
            )?),
            None => None,
        };
        Some(RawFlow {
            flow: Flow {
                id,
                from: End::Item(0),
                to: End::Item(0),
                label,
                step,
                note,
                dashed,
                both,
                around,
                span: (v.start, v.end),
            },
            from,
            to,
            start: v.start,
            end: v.end,
            path: String::from(path),
        })
    }

    fn view(&mut self, v: &Value, path: &str) -> Option<RawView> {
        let m = self.members(v, path)?;
        self.known(m, &["id", "title", "lit"], path);
        let id = self
            .required(v, m, "id", path)
            .and_then(|x| self.id(x, &child(path, "id")));
        let title = self
            .required(v, m, "title", path)
            .and_then(|x| self.text(x, &child(path, "title"), MAX_NAME));
        let mut lit = Vec::new();
        if let Some(x) = self.required(v, m, "lit", path) {
            let p = child(path, "lit");
            if let Some(ids) = self.array(x, &p, (1, MAX_LIT), ("id", "ids")) {
                for (i, e) in ids.iter().enumerate() {
                    if let Some(r) = self.reference(e, &index(&p, i)) {
                        lit.push(r);
                    }
                }
            }
        }
        Some(RawView {
            id: id?,
            title: title?,
            lit,
        })
    }
}

/// What an id names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Named {
    Column(usize),
    Zone(usize),
    Item(usize),
    Flow(usize),
    View,
    /// An element whose id is valid but which failed its own shape: references to it
    /// are not unknown ids, and what depends on it is not checked further.
    Failed,
}

/// Resolves placements, flow ends and view ids, and checks the placement rules.
struct Resolve<'r, 'a> {
    r: &'r mut Reader<'a>,
    names: BTreeMap<String, Named>,
}

impl Resolve<'_, '_> {
    fn unknown(&mut self, re: &Ref, what: &str) {
        let message = alloc::format!("`{}` names no {}", crate::diag::excerpt(&re.id), what);
        self.r
            .error(E_UNKNOWN_ID, re.start, re.end, &re.path, &message);
    }

    fn placement(&mut self, start: usize, end: usize, path: &str, message: &str) {
        self.r.error(E_PLACEMENT, start, end, path, message);
    }

    fn at(&mut self, raw: &RawAt, columns: usize) -> Option<At> {
        let column = match raw.column.as_ref()? {
            Ok(n) => *n,
            Err(re) => match self.names.get(&re.id) {
                Some(Named::Column(c)) => *c,
                _ => {
                    let re = re.clone();
                    self.unknown(&re, "column");
                    return None;
                }
            },
        };
        let (span, row, rows) = (raw.span as usize, raw.row as usize, raw.rows as usize);
        if column >= columns {
            self.placement(
                raw.start,
                raw.end,
                &raw.path,
                &alloc::format!("column {} is outside the {} columns", column, columns),
            );
            return None;
        }
        if column + span > columns {
            self.placement(
                raw.start,
                raw.end,
                &raw.path,
                &alloc::format!(
                    "spans columns {} to {}, past the last column {}",
                    column,
                    column + span - 1,
                    columns - 1
                ),
            );
            return None;
        }
        if row + rows > MAX_ROWS as usize {
            self.placement(
                raw.start,
                raw.end,
                &raw.path,
                &alloc::format!(
                    "spans rows {} to {}, past row {}",
                    row,
                    row + rows - 1,
                    MAX_ROWS - 1
                ),
            );
            return None;
        }
        Some(At {
            column,
            span,
            row,
            rows,
        })
    }
}

/// The `id` of an element object, when it is a valid id, whatever else the element holds.
fn peek_id(v: &Value) -> Option<String> {
    match &v.kind {
        Kind::Obj(m) => get(m, "id")
            .and_then(|i| i.as_str())
            .filter(|i| jsonspec::is_id(i))
            .map(String::from),
        _ => None,
    }
}

fn overlaps(a: &At, b: &At) -> bool {
    a.column < b.column + b.span
        && b.column < a.column + a.span
        && a.row < b.row + b.rows
        && b.row < a.row + a.rows
}

/// Reads a spec. Errors go to `diags`.
pub fn read(src: &str, max_depth: usize, diags: &mut Diagnostics) -> Result<Spec, ReadError> {
    let Some(root) = jsonspec::parse(src, max_depth, diags) else {
        return Err(ReadError::Invalid);
    };
    let mut r = Reader {
        base: jsonspec::Reader::new(src, diags),
        too_large: false,
    };
    let Some(m) = r.members(&root, "") else {
        return Err(ReadError::Invalid);
    };
    r.known(
        m,
        &[
            "architecture",
            "title",
            "description",
            "columns",
            "zones",
            "items",
            "flows",
            "views",
        ],
        "",
    );
    match get(m, "architecture") {
        Some(v) if matches!(&v.kind, Kind::Num(n) if n == "1") => {}
        Some(v) => r.shape(v, "/architecture", "expected the format version 1"),
        None => r.error(
            E_SPEC,
            root.start,
            root.start + 1,
            "",
            "missing member `architecture` (the format version, 1)",
        ),
    }
    let title = r
        .required(&root, m, "title", "")
        .and_then(|v| r.text(v, "/title", MAX_TITLE));
    let description =
        get(m, "description").and_then(|v| r.text(v, "/description", MAX_DESCRIPTION));

    // Ids of elements that failed their own shape.
    let mut failed: Vec<String> = Vec::new();
    let mut columns = Vec::new();
    if let Some(v) = r.required(&root, m, "columns", "") {
        if let Some(items) = r.array(v, "/columns", (1, MAX_COLUMNS), ("column", "columns")) {
            for (i, c) in items.iter().enumerate() {
                match r.column(c, &index("/columns", i)) {
                    Some(c) => columns.push(c),
                    None => failed.extend(peek_id(c)),
                }
            }
        }
    }
    let mut zones = Vec::new();
    let mut zone_places = Vec::new();
    if let Some(v) = get(m, "zones") {
        for (i, z) in r
            .elements(v, "/zones", MAX_ZONES, "zones")
            .iter()
            .enumerate()
        {
            match r.zone(z, &index("/zones", i)) {
                Some((z, p)) => {
                    zones.push(z);
                    zone_places.push(p);
                }
                None => failed.extend(peek_id(z)),
            }
        }
    }
    let mut items = Vec::new();
    let mut item_places = Vec::new();
    if let Some(v) = r.required(&root, m, "items", "") {
        let list = r.elements(v, "/items", MAX_ITEMS, "items");
        if list.is_empty() && !r.too_large && matches!(v.kind, Kind::Arr(_)) {
            r.shape(v, "/items", "needs at least one item");
        }
        for (i, it) in list.iter().enumerate() {
            match r.item(it, &index("/items", i)) {
                Some((x, p)) => {
                    items.push(x);
                    item_places.push(p);
                }
                None => failed.extend(peek_id(it)),
            }
        }
    }
    let mut flows = Vec::new();
    if let Some(v) = get(m, "flows") {
        for (i, f) in r
            .elements(v, "/flows", MAX_FLOWS, "flows")
            .iter()
            .enumerate()
        {
            match r.flow(f, &index("/flows", i)) {
                Some(x) => flows.push(x),
                None => failed.extend(peek_id(f)),
            }
        }
    }
    let mut views = Vec::new();
    if let Some(v) = get(m, "views") {
        if let Some(list) = r.array(v, "/views", (0, MAX_VIEWS), ("view", "views")) {
            for (i, x) in list.iter().enumerate() {
                match r.view(x, &index("/views", i)) {
                    Some(v) => views.push(v),
                    None => failed.extend(peek_id(x)),
                }
            }
        }
    }
    if r.too_large {
        return Err(ReadError::TooLarge);
    }
    // Every element above read its own shape. The stages below resolve what the
    // elements that read name, each stage independent of the others' errors, so one
    // check reports every problem; what depends on a failed element is skipped.
    let mut names = BTreeMap::new();
    for (k, c) in columns.iter().enumerate() {
        names.insert(c.id.clone(), Named::Column(k));
    }
    for (k, z) in zones.iter().enumerate() {
        names.insert(z.id.clone(), Named::Zone(k));
    }
    for (k, it) in items.iter().enumerate() {
        names.insert(it.id.clone(), Named::Item(k));
    }
    for (k, f) in flows.iter().enumerate() {
        if let Some(id) = &f.flow.id {
            names.insert(id.clone(), Named::Flow(k));
        }
    }
    for v in &views {
        names.insert(v.id.clone(), Named::View);
    }
    for id in failed {
        names.entry(id).or_insert(Named::Failed);
    }
    let mut res = Resolve { r: &mut r, names };

    // Placements: each cell and each `in`, on its own.
    let ncols = columns.len();
    let mut cells: Vec<(At, String)> = Vec::new();
    let mut resolve_place = |res: &mut Resolve, raw: &RawPlace| -> Option<Place> {
        match raw {
            RawPlace::Top(a) => {
                let at = res.at(a, ncols)?;
                if let Some((_, first)) = cells.iter().find(|(c, _)| overlaps(c, &at)) {
                    let message =
                        alloc::format!("overlaps the cell of `{}`", crate::diag::excerpt(first));
                    res.placement(a.start, a.end, &a.path, &message);
                    return None;
                }
                cells.push((at, a.path.clone()));
                Some(Place::Top(at))
            }
            RawPlace::In { zone, span, .. } => match res.names.get(&zone.id) {
                Some(Named::Zone(z)) => Some(Place::In {
                    zone: *z,
                    span: *span as usize,
                }),
                Some(Named::Failed) => None,
                _ => {
                    res.unknown(zone, "zone");
                    None
                }
            },
            RawPlace::Missing => None,
        }
    };
    let zone_place: Vec<Option<Place>> = zone_places
        .iter()
        .map(|raw| resolve_place(&mut res, raw))
        .collect();
    let item_place: Vec<Option<Place>> = item_places
        .iter()
        .map(|raw| resolve_place(&mut res, raw))
        .collect();

    // Nesting: each zone on its own, no cycle and at most MAX_DEPTH deep. A chain
    // through an unresolved zone, or into a cycle elsewhere, is not measured.
    for (k, raw) in zone_places.iter().enumerate() {
        let (
            RawPlace::In {
                start, end, path, ..
            },
            Some(Place::In { zone, .. }),
        ) = (raw, zone_place[k])
        else {
            continue;
        };
        let mut chain = alloc::vec![k];
        let mut at = Some(zone);
        let mut measured = true;
        while let Some(z) = at {
            if z == k {
                res.placement(*start, *end, path, "`in` forms a cycle of zones");
                measured = false;
                break;
            }
            if chain.contains(&z) {
                measured = false;
                break;
            }
            chain.push(z);
            at = match zone_place[z] {
                Some(Place::In { zone, .. }) => Some(zone),
                Some(Place::Top(_)) => None,
                None => {
                    measured = false;
                    None
                }
            };
        }
        if measured && chain.len() > MAX_DEPTH {
            let message = alloc::format!("zones nest at most {} deep", MAX_DEPTH);
            res.placement(*start, *end, path, &message);
        }
    }
    // Spans within the zone's columns.
    let members = zone_places
        .iter()
        .zip(&zone_place)
        .chain(item_places.iter().zip(&item_place));
    for (raw, place) in members {
        let (
            RawPlace::In {
                start,
                end,
                path,
                span,
                ..
            },
            Some(Place::In { zone, .. }),
        ) = (raw, place)
        else {
            continue;
        };
        let cols = zones[*zone].cols;
        if *span as usize > cols {
            let message = alloc::format!(
                "`span` {} is wider than the {} columns of zone `{}`",
                span,
                cols,
                crate::diag::excerpt(&zones[*zone].id)
            );
            res.placement(*start, *end, path, &message);
        }
    }

    // The spec as placed; an unresolved element sits at a placeholder cell, which no
    // check below reads as a fact about it.
    let placeholder = Place::Top(At {
        column: 0,
        span: 1,
        row: 0,
        rows: 1,
    });
    let placed = zone_place.iter().chain(&item_place).all(Option::is_some);
    for (z, p) in zones.iter_mut().zip(&zone_place) {
        z.place = p.unwrap_or(placeholder);
    }
    for (it, p) in items.iter_mut().zip(&item_place) {
        it.place = p.unwrap_or(placeholder);
    }
    let mut spec = Spec {
        title: title.unwrap_or_default(),
        description,
        columns,
        zones,
        items,
        flows: Vec::new(),
        views: Vec::new(),
    };

    // Flows: both ends resolve, differ, and neither holds the other.
    let end_of = |res: &mut Resolve, re: &Ref| -> Option<End> {
        match res.names.get(&re.id) {
            Some(Named::Item(k)) => Some(End::Item(*k)),
            Some(Named::Zone(k)) => Some(End::Zone(*k)),
            Some(Named::Column(k)) => Some(End::Column(*k)),
            Some(Named::Failed) => None,
            _ => {
                res.unknown(re, "item, zone or column");
                None
            }
        }
    };
    for raw in flows {
        let from = raw.from.as_ref().and_then(|re| end_of(&mut res, re));
        let to = raw.to.as_ref().and_then(|re| end_of(&mut res, re));
        let (Some(from), Some(to)) = (from, to) else {
            continue;
        };
        if placed {
            if let Some(why) = joins_itself(&spec, from, to) {
                res.placement(raw.start, raw.end, &raw.path, why);
                continue;
            }
        }
        let mut f = raw.flow;
        f.from = from;
        f.to = to;
        spec.flows.push(f);
    }
    for raw in views {
        let mut lit = Vec::new();
        for re in &raw.lit {
            match res.names.get(&re.id) {
                Some(Named::Item(k)) => lit.push(Lit::Item(*k)),
                Some(Named::Zone(k)) => lit.push(Lit::Zone(*k)),
                Some(Named::Flow(k)) => lit.push(Lit::Flow(*k)),
                Some(Named::Failed) => {}
                _ => res.unknown(re, "item, zone or flow"),
            }
        }
        lit.sort();
        lit.dedup();
        spec.views.push(View {
            id: raw.id,
            title: raw.title,
            lit,
        });
    }
    if res.r.diags.has_errors() || !placed || spec.title.is_empty() {
        return Err(ReadError::Invalid);
    }
    Ok(spec)
}

/// Why a flow between `a` and `b` cannot be drawn: one end is the other, or holds it.
fn joins_itself(spec: &Spec, a: End, b: End) -> Option<&'static str> {
    if a == b {
        return Some("a flow joins two different ends");
    }
    let holds = |outer: End, inner: End| -> bool {
        let m = match inner {
            End::Item(k) => Member::Item(k),
            End::Zone(k) => Member::Zone(k),
            End::Column(_) => return false,
        };
        match outer {
            End::Zone(z) => spec.ancestors(m).contains(&z),
            End::Column(c) => spec
                .cell(m)
                .is_some_and(|at| at.column <= c && c < at.column + at.span),
            End::Item(_) => false,
        }
    };
    if holds(a, b) || holds(b, a) {
        return Some("a flow cannot join a zone or a column to an element inside it");
    }
    None
}

/// The view `id` names, or `E027` at `/views` when none has that id.
pub fn view_index(spec: &Spec, id: &str, src: &str, diags: &mut Diagnostics) -> Option<usize> {
    let found = spec.views.iter().position(|v| v.id == id);
    if found.is_none() {
        let positions = crate::chart::json::Positions::new(src);
        diags.emit(
            Severity::Error,
            E_UNKNOWN_ID,
            positions.span(0, src.len().min(1)),
            alloc::format!(
                "`/views`: the `view` option `{}` names no view",
                crate::diag::excerpt(id)
            ),
        );
    }
    found
}
