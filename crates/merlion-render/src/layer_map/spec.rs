//! The typed `merlion-layer-map/1` spec, read from JSON (specs/layer-map.md#spec).
//!
//! Reading checks everything the map needs before layout: member names and types, ids,
//! roles, counts and text lengths. An unknown member is an error, so a misspelt key
//! never silently draws a different map. Every error names its JSON Pointer path.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use crate::chart::json::{self, Kind, Value};
use crate::diag::{Diagnostics, Severity};

/// Codes (specs/layer-map.md#diagnostics). `E020` and `E021` mean what they mean for
/// charts: the same JSON reader, and a spec's shape.
pub const E_JSON: &str = "E020";
pub const E_SPEC: &str = "E021";
pub const E_DUPLICATE: &str = "E025";
pub const E_TOO_LARGE: &str = "E004";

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
pub const MAX_ID: usize = 64;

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

/// Plain text as it is drawn (specs/layer-map.md#text): tab, line feed and carriage
/// return become spaces; other control characters and U+FFFE/U+FFFF are dropped;
/// bidirectional formatting characters are stripped; runs of spaces collapse to one;
/// leading and trailing spaces go. Returns the text and whether a bidirectional
/// formatting character was stripped.
pub fn clean(s: &str) -> (String, bool) {
    let mut out = String::with_capacity(s.len());
    let mut bidi = false;
    let mut space = false;
    for c in s.chars() {
        let c = match c {
            '\t' | '\n' | '\r' => ' ',
            c if crate::text::markup::is_bidi_control(c) => {
                bidi = true;
                continue;
            }
            c if c.is_control() || c == '\u{FFFE}' || c == '\u{FFFF}' => continue,
            c => c,
        };
        if c == ' ' {
            space = !out.is_empty();
            continue;
        }
        if space {
            out.push(' ');
            space = false;
        }
        out.push(c);
    }
    (out, bidi)
}

/// `[A-Za-z0-9_-]{1,64}`: an id (specs/layer-map.md#ids).
pub fn is_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_ID
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

struct Reader<'a> {
    positions: json::Positions<'a>,
    diags: &'a mut Diagnostics,
    /// Each id and the path of the member that first used it.
    ids: BTreeMap<String, String>,
    cards: usize,
    too_large: bool,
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
    fn error(&mut self, code: &'static str, start: usize, end: usize, path: &str, message: &str) {
        self.diags.emit_lazy(Severity::Error, code, || {
            (
                self.positions.span(start, end),
                alloc::format!("`{}`: {}", path, message),
            )
        });
    }

    fn shape(&mut self, v: &Value, path: &str, message: &str) {
        self.error(E_SPEC, v.start, v.end, path, message);
    }

    fn members<'v>(&mut self, v: &'v Value, path: &str) -> Option<&'v [(String, Value)]> {
        match &v.kind {
            Kind::Obj(m) => Some(m),
            _ => {
                self.shape(
                    v,
                    path,
                    &alloc::format!("expected an object, found {}", v.type_name()),
                );
                None
            }
        }
    }

    /// Reports every member of `members` whose name is not in `known`.
    fn known(&mut self, members: &[(String, Value)], known: &[&str], path: &str) {
        for (k, v) in members {
            if !known.contains(&k.as_str()) {
                self.diags.emit_lazy(Severity::Error, E_SPEC, || {
                    (
                        self.positions.span(v.start, v.end),
                        alloc::format!(
                            "`{}`: unknown member; expected one of {}",
                            child(path, k),
                            known.join(", ")
                        ),
                    )
                });
            }
        }
    }

    /// The member `key` of an object, or an error naming it as missing.
    fn required<'v>(
        &mut self,
        obj: &Value,
        m: &'v [(String, Value)],
        key: &str,
        path: &str,
    ) -> Option<&'v Value> {
        let found = get(m, key);
        if found.is_none() {
            self.error(
                E_SPEC,
                obj.start,
                obj.start + 1,
                path,
                &alloc::format!("missing member `{}`", key),
            );
        }
        found
    }

    fn text(&mut self, v: &Value, path: &str, max: usize) -> Option<String> {
        let Kind::Str(s) = &v.kind else {
            self.shape(
                v,
                path,
                &alloc::format!("expected a string, found {}", v.type_name()),
            );
            return None;
        };
        let (text, bidi) = clean(s);
        if bidi {
            let span = self.positions.span(v.start, v.end);
            self.diags.emit_once(
                Severity::Warning,
                "W014",
                span,
                "bidirectional formatting characters removed from a label",
            );
        }
        if text.is_empty() {
            self.shape(v, path, "must not be empty");
            return None;
        }
        if text.chars().count() > max {
            self.shape(v, path, &alloc::format!("longer than {} characters", max));
            return None;
        }
        Some(text)
    }

    fn id(&mut self, v: &Value, path: &str) -> Option<String> {
        let Some(s) = v.as_str() else {
            self.shape(
                v,
                path,
                &alloc::format!("expected an id string, found {}", v.type_name()),
            );
            return None;
        };
        if !is_id(s) {
            self.shape(
                v,
                path,
                "expected an id of 1 to 64 ASCII letters, digits, `-` and `_`",
            );
            return None;
        }
        if let Some(first) = self.ids.get(s) {
            let message = alloc::format!(
                "id `{}` is already used at `{}`",
                s,
                crate::diag::excerpt(first)
            );
            self.error(E_DUPLICATE, v.start, v.end, path, &message);
            return None;
        }
        self.ids.insert(String::from(s), String::from(path));
        Some(String::from(s))
    }

    fn role(&mut self, v: &Value, path: &str) -> Option<String> {
        match v.as_str() {
            Some(s) if crate::svg::is_valid_class_name(s) => Some(String::from(s)),
            _ => {
                self.shape(
                    v,
                    path,
                    "expected a role name matching `[A-Za-z_][A-Za-z0-9_-]{0,63}`",
                );
                None
            }
        }
    }

    /// An array of `min` to `max` items; `singular` and `plural` name them in messages.
    fn array<'v>(
        &mut self,
        v: &'v Value,
        path: &str,
        (min, max): (usize, usize),
        (singular, plural): (&str, &str),
    ) -> Option<&'v [Value]> {
        let Kind::Arr(items) = &v.kind else {
            self.shape(
                v,
                path,
                &alloc::format!("expected an array of {}, found {}", plural, v.type_name()),
            );
            return None;
        };
        if items.is_empty() && min > 0 {
            self.shape(v, path, &alloc::format!("needs at least one {}", singular));
            return None;
        }
        if items.len() > max {
            self.shape(v, path, &alloc::format!("more than {} {}", max, plural));
            return None;
        }
        Some(items)
    }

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

fn get<'v>(m: &'v [(String, Value)], key: &str) -> Option<&'v Value> {
    m.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// `path/key` with the RFC 6901 escapes of `key`.
fn child(path: &str, key: &str) -> String {
    let mut p = String::from(path);
    p.push('/');
    for c in key.chars() {
        match c {
            '~' => p.push_str("~0"),
            '/' => p.push_str("~1"),
            c => p.push(c),
        }
    }
    p
}

fn index(path: &str, i: usize) -> String {
    alloc::format!("{}/{}", path, i)
}

/// Reads a spec. Errors go to `diags`.
pub fn read(src: &str, max_depth: usize, diags: &mut Diagnostics) -> Result<Spec, ReadError> {
    let root = match json::parse(src, max_depth) {
        Ok(v) => v,
        Err(e) => {
            diags.emit(
                Severity::Error,
                E_JSON,
                json::span(src, e.at, e.at + 1),
                alloc::format!("invalid JSON: {}", e.message),
            );
            return Err(ReadError::Invalid);
        }
    };
    let mut r = Reader {
        positions: json::Positions::new(src),
        diags,
        ids: BTreeMap::new(),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_collapses_spaces_and_drops_controls() {
        assert_eq!(clean("  a \t b\r\n c  "), (String::from("a b c"), false));
        assert_eq!(clean("x\u{7}y\u{FFFE}"), (String::from("xy"), false));
        assert_eq!(clean("a\u{202E}b"), (String::from("ab"), true));
        assert_eq!(clean(" \n "), (String::new(), false));
        assert_eq!(clean("é\u{00A0}😀"), (String::from("é\u{00A0}😀"), false));
    }

    #[test]
    fn ids_are_ascii_words() {
        assert!(is_id("api-gateway_2"));
        for bad in ["", "a b", "é", "a.b", &"x".repeat(65)] {
            assert!(!is_id(bad), "{bad}");
        }
        assert!(is_id(&"x".repeat(64)));
    }
}
