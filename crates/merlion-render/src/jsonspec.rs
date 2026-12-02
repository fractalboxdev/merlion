//! The shape checks shared by the JSON specs that name elements by id: layer maps
//! (specs/layer-map.md) and architecture maps (specs/architecture-map.md).
//!
//! A [`Reader`] walks the source-spanned values of the chart's JSON reader and reports
//! every shape error with its JSON Pointer path and its byte span in the source: an
//! unknown or missing member, a wrong type, text that is empty or too long, an id or a
//! role outside its grammar, an array outside its length, and a duplicate id.

use alloc::collections::BTreeMap;
use alloc::string::String;

use crate::chart::json::{self, Kind, Value};
use crate::diag::{Diagnostics, Severity};

/// Codes shared by both specs. `E020` and `E021` mean what they mean for charts: the
/// same JSON reader, and a spec's shape.
pub const E_JSON: &str = "E020";
pub const E_SPEC: &str = "E021";
pub const E_DUPLICATE: &str = "E025";
pub const E_TOO_LARGE: &str = "E004";

/// The longest id, in bytes.
pub const MAX_ID: usize = 64;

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

/// The member `key` of an object's members.
pub fn get<'v>(m: &'v [(String, Value)], key: &str) -> Option<&'v Value> {
    m.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// `path/key` with the RFC 6901 escapes of `key`.
pub fn child(path: &str, key: &str) -> String {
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

/// `path/i`.
pub fn index(path: &str, i: usize) -> String {
    alloc::format!("{}/{}", path, i)
}

/// Parses `src`, reporting invalid JSON as `E020` at the byte where reading stopped.
pub fn parse(src: &str, max_depth: usize, diags: &mut Diagnostics) -> Option<Value> {
    match json::parse(src, max_depth) {
        Ok(v) => Some(v),
        Err(e) => {
            diags.emit(
                Severity::Error,
                E_JSON,
                json::span(src, e.at, e.at + 1),
                alloc::format!("invalid JSON: {}", e.message),
            );
            None
        }
    }
}

/// Reports shape errors of one spec into `diags`.
pub(crate) struct Reader<'a> {
    pub(crate) positions: json::Positions<'a>,
    pub(crate) diags: &'a mut Diagnostics,
    /// Each id and the path of the member that first used it.
    pub(crate) ids: BTreeMap<String, String>,
}

impl<'a> Reader<'a> {
    pub fn new(src: &'a str, diags: &'a mut Diagnostics) -> Self {
        Reader {
            positions: json::Positions::new(src),
            diags,
            ids: BTreeMap::new(),
        }
    }

    /// An `Error` with `code` at the bytes `start..end`, its message prefixed with the
    /// JSON Pointer `path`.
    pub fn error(
        &mut self,
        code: &'static str,
        start: usize,
        end: usize,
        path: &str,
        message: &str,
    ) {
        self.report(Severity::Error, code, start, end, path, message);
    }

    /// A diagnostic of `severity` with `code`, located and prefixed like [`Reader::error`].
    pub fn report(
        &mut self,
        severity: Severity,
        code: &'static str,
        start: usize,
        end: usize,
        path: &str,
        message: &str,
    ) {
        self.diags.emit_lazy(severity, code, || {
            (
                self.positions.span(start, end),
                alloc::format!("`{}`: {}", path, message),
            )
        });
    }

    /// An `E021` shape error at `v`.
    pub fn shape(&mut self, v: &Value, path: &str, message: &str) {
        self.error(E_SPEC, v.start, v.end, path, message);
    }

    pub fn members<'v>(&mut self, v: &'v Value, path: &str) -> Option<&'v [(String, Value)]> {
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
    pub fn known(&mut self, members: &[(String, Value)], known: &[&str], path: &str) {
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
    pub fn required<'v>(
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

    /// Plain text of 1 to `max` characters after [`clean`]; stripped bidirectional
    /// formatting characters report `W014` once.
    pub fn text(&mut self, v: &Value, path: &str, max: usize) -> Option<String> {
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

    /// An id string in the id grammar, not checked against the ids already used.
    pub fn id_ref(&mut self, v: &Value, path: &str) -> Option<String> {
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
        Some(String::from(s))
    }

    /// A new id: in the id grammar, and not used by an earlier element (`E025`).
    pub fn id(&mut self, v: &Value, path: &str) -> Option<String> {
        let s = self.id_ref(v, path)?;
        if let Some(first) = self.ids.get(&s) {
            let message = alloc::format!(
                "id `{}` is already used at `{}`",
                s,
                crate::diag::excerpt(first)
            );
            self.error(E_DUPLICATE, v.start, v.end, path, &message);
            return None;
        }
        self.ids.insert(s.clone(), String::from(path));
        Some(s)
    }

    pub fn role(&mut self, v: &Value, path: &str) -> Option<String> {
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

    /// One of `choices`, by name.
    pub fn choice<T: Copy>(&mut self, v: &Value, path: &str, choices: &[(&str, T)]) -> Option<T> {
        let found = v
            .as_str()
            .and_then(|s| choices.iter().find(|(name, _)| *name == s));
        if found.is_none() {
            let names: alloc::vec::Vec<String> = choices
                .iter()
                .map(|(n, _)| alloc::format!("`{}`", n))
                .collect();
            self.shape(
                v,
                path,
                &alloc::format!("expected one of {}", names.join(", ")),
            );
        }
        found.map(|(_, t)| *t)
    }

    pub fn boolean(&mut self, v: &Value, path: &str) -> Option<bool> {
        match v.kind {
            Kind::Bool(b) => Some(b),
            _ => {
                self.shape(
                    v,
                    path,
                    &alloc::format!("expected true or false, found {}", v.type_name()),
                );
                None
            }
        }
    }

    /// A whole number from `min` to `max`, written without a fraction or an exponent.
    pub fn integer(&mut self, v: &Value, path: &str, (min, max): (u32, u32)) -> Option<u32> {
        let n = match &v.kind {
            Kind::Num(n) => n
                .parse::<u32>()
                .ok()
                .filter(|_| n.bytes().all(|b| b.is_ascii_digit())),
            _ => None,
        };
        match n {
            Some(n) if (min..=max).contains(&n) => Some(n),
            _ => {
                self.shape(
                    v,
                    path,
                    &alloc::format!("expected a whole number from {} to {}", min, max),
                );
                None
            }
        }
    }

    /// An array of `min` to `max` items; `singular` and `plural` name them in messages.
    pub fn array<'v>(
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
