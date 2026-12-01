//! The typed `merlion-layer-map/1` spec, read from JSON (specs/layer-map.md#spec).
//!
//! Reading checks everything the map needs before layout: member names and types, ids,
//! roles, counts and text lengths. An unknown member is an error, so a misspelt key
//! never silently draws a different map. Every error names its JSON Pointer path.

use alloc::string::String;
use alloc::vec::Vec;

use crate::chart::json::{Kind, Value};
use crate::diag::Diagnostics;
use crate::jsonspec::{self, child, get, index};

/// Codes (specs/layer-map.md#diagnostics). `E020` and `E021` mean what they mean for
/// charts: the same JSON reader, and a spec's shape.
pub use crate::jsonspec::{E_DUPLICATE, E_JSON, E_SPEC, E_TOO_LARGE};

/// Limits of one spec (specs/layer-map.md#limits).
pub const MAX_ZONES: usize = 32;
pub const MAX_ADJACENT: usize = 16;
pub const MAX_ROWS: usize = 64;
pub const MAX_COLUMNS: usize = 32;
pub const MAX_CARDS: usize = 2_000;
pub const MAX_TITLE: usize = 200;
pub const MAX_DESCRIPTION: usize = 2_000;
/// A zone title, a row title or a card label.
pub const MAX_NAME: usize = 80;
pub const MAX_DETAIL: usize = 400;
pub use crate::jsonspec::MAX_ID;

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub id: String,
    pub label: String,
    pub detail: Option<String>,
    pub role: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: String,
    pub title: Option<String>,
    /// One cell per column, in column order; `None` leaves the column empty.
    pub cells: Vec<Option<Card>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub id: String,
    pub title: String,
    pub role: Option<String>,
    pub rows: Vec<Row>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    pub title: String,
    pub description: Option<String>,
    /// The main map's zones, top to bottom.
    pub zones: Vec<Zone>,
    /// Zones beside the main map.
    pub adjacent: Vec<Zone>,
}

impl Spec {
    /// Every zone in authored order: the main zones, then the adjacent ones, each with
    /// whether it is adjacent.
    pub fn all_zones(&self) -> impl Iterator<Item = (&Zone, bool)> {
        self.zones
            .iter()
            .map(|z| (z, false))
            .chain(self.adjacent.iter().map(|z| (z, true)))
    }

    pub fn row_count(&self) -> usize {
        self.all_zones().map(|(z, _)| z.rows.len()).sum()
    }

    pub fn card_count(&self) -> usize {
        self.all_zones()
            .flat_map(|(z, _)| z.rows.iter())
            .map(|r| r.cells.iter().flatten().count())
            .sum()
    }
}

pub use crate::jsonspec::{clean, is_id};

/// The shared shape checks, plus the card count of [`MAX_CARDS`].
struct Reader<'a> {
    base: jsonspec::Reader<'a>,
    cards: usize,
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

/// Why a spec cannot be drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadError {
    /// The diagnostics say why.
    Invalid,
    /// More than [`MAX_CARDS`] cards (`E004`).
    TooLarge,
}

impl Reader<'_> {
    fn card(&mut self, v: &Value, path: &str) -> Option<Card> {
        let m = self.members(v, path)?;
        self.known(m, &["id", "label", "detail", "role"], path);
        self.cards += 1;
        if self.cards > MAX_CARDS && !self.too_large {
            self.too_large = true;
            self.error(
                E_TOO_LARGE,
                v.start,
                v.end,
                path,
                &alloc::format!("more than {} cards", MAX_CARDS),
            );
        }
        let id = self
            .required(v, m, "id", path)
            .and_then(|x| self.id(x, &child(path, "id")));
        let label = self
            .required(v, m, "label", path)
            .and_then(|x| self.text(x, &child(path, "label"), MAX_NAME));
        let detail =
            get(m, "detail").and_then(|x| self.text(x, &child(path, "detail"), MAX_DETAIL));
        let role = get(m, "role").and_then(|x| self.role(x, &child(path, "role")));
        Some(Card {
            id: id?,
            label: label?,
            detail,
            role,
        })
    }

    fn row(&mut self, v: &Value, path: &str) -> Option<Row> {
        let m = self.members(v, path)?;
        self.known(m, &["id", "title", "cards"], path);
        let id = self
            .required(v, m, "id", path)
            .and_then(|x| self.id(x, &child(path, "id")));
        let title = get(m, "title").and_then(|x| self.text(x, &child(path, "title"), MAX_NAME));
        let mut cells = Vec::new();
        if let Some(cards) = self.required(v, m, "cards", path) {
            let p = child(path, "cards");
            if let Some(items) = self.array(cards, &p, (1, MAX_COLUMNS), ("card", "cards")) {
                for (i, it) in items.iter().enumerate() {
                    match &it.kind {
                        Kind::Null => cells.push(None),
                        // A card that fails to read has reported why; the spec fails.
                        Kind::Obj(_) => cells.push(self.card(it, &index(&p, i))),
                        _ => self.shape(
                            it,
                            &index(&p, i),
                            &alloc::format!(
                                "expected a card object or null, found {}",
                                it.type_name()
                            ),
                        ),
                    }
                }
                if items.iter().all(|it| matches!(it.kind, Kind::Null)) {
                    self.shape(
                        cards,
                        &p,
                        "needs at least one card; `null` only leaves a column empty",
                    );
                }
            }
        }
        Some(Row {
            id: id?,
            title,
            cells,
        })
    }

    fn zone(&mut self, v: &Value, path: &str) -> Option<Zone> {
        let m = self.members(v, path)?;
        self.known(m, &["id", "title", "role", "rows"], path);
        let id = self
            .required(v, m, "id", path)
            .and_then(|x| self.id(x, &child(path, "id")));
        let title = self
            .required(v, m, "title", path)
            .and_then(|x| self.text(x, &child(path, "title"), MAX_NAME));
        let role = get(m, "role").and_then(|x| self.role(x, &child(path, "role")));
        let mut rows = Vec::new();
        if let Some(rs) = self.required(v, m, "rows", path) {
            let p = child(path, "rows");
            if let Some(items) = self.array(rs, &p, (1, MAX_ROWS), ("row", "rows")) {
                for (i, it) in items.iter().enumerate() {
                    if let Some(row) = self.row(it, &index(&p, i)) {
                        rows.push(row);
                    }
                }
            }
        }
        Some(Zone {
            id: id?,
            title: title?,
            role,
            rows,
        })
    }

    fn zones(&mut self, v: &Value, path: &str, counts: (usize, usize)) -> Vec<Zone> {
        let mut out = Vec::new();
        if let Some(items) = self.array(v, path, counts, ("zone", "zones")) {
            for (i, it) in items.iter().enumerate() {
                if let Some(z) = self.zone(it, &index(path, i)) {
                    out.push(z);
                }
            }
        }
        out
    }
}

/// Reads a spec. Errors go to `diags`.
pub fn read(src: &str, max_depth: usize, diags: &mut Diagnostics) -> Result<Spec, ReadError> {
    let Some(root) = jsonspec::parse(src, max_depth, diags) else {
        return Err(ReadError::Invalid);
    };
    let mut r = Reader {
        base: jsonspec::Reader::new(src, diags),
        cards: 0,
        too_large: false,
    };
    let Some(m) = r.members(&root, "") else {
        return Err(ReadError::Invalid);
    };
    r.known(
        m,
        &["layerMap", "title", "description", "zones", "adjacent"],
        "",
    );
    match get(m, "layerMap") {
        Some(v) if matches!(&v.kind, Kind::Num(n) if n == "1") => {}
        Some(v) => r.shape(v, "/layerMap", "expected the format version 1"),
        None => r.error(
            E_SPEC,
            root.start,
            root.start + 1,
            "",
            "missing member `layerMap` (the format version, 1)",
        ),
    }
    let title = r
        .required(&root, m, "title", "")
        .and_then(|v| r.text(v, "/title", MAX_TITLE));
    let description =
        get(m, "description").and_then(|v| r.text(v, "/description", MAX_DESCRIPTION));
    let zones = match r.required(&root, m, "zones", "") {
        Some(v) => r.zones(v, "/zones", (1, MAX_ZONES)),
        None => Vec::new(),
    };
    let adjacent = match get(m, "adjacent") {
        Some(v) => r.zones(v, "/adjacent", (0, MAX_ADJACENT)),
        None => Vec::new(),
    };
    if r.too_large {
        return Err(ReadError::TooLarge);
    }
    if r.diags.has_errors() {
        return Err(ReadError::Invalid);
    }
    Ok(Spec {
        title: title.ok_or(ReadError::Invalid)?,
        description,
        zones,
        adjacent,
    })
}
