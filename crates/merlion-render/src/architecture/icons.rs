//! The built-in icon set of architecture maps (specs/architecture-map.md#icons).
//!
//! Every glyph is an original outline drawn on a 24 × 24 grid from lines and circular
//! or elliptical arcs, in absolute `M`, `L`, `H`, `V`, `A` and `Z` commands only, and
//! stays inside that box. A glyph is scaled to its drawn size and printed through
//! `numfmt`, so its path text is the same on every target.

use alloc::string::String;

use crate::numfmt::push_num;

/// One absolute path command on the 24-unit grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    M(f64, f64),
    L(f64, f64),
    H(f64),
    V(f64),
    /// `rx ry 0 large sweep x y` (no rotation).
    A(f64, f64, bool, bool, f64, f64),
    Z,
}

use Cmd::{A, H, L, M, V, Z};

/// The grid every glyph is drawn on.
pub const GRID: f64 = 24.0;

/// A glyph the map draws: the named set, plus the list markers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Icon {
    Database,
    Warehouse,
    Storage,
    File,
    Folder,
    Stream,
    Queue,
    Api,
    App,
    Dashboard,
    Chart,
    Notebook,
    Model,
    User,
    Users,
    Server,
    Cloud,
    Globe,
    Lock,
    Shield,
    Search,
    Gear,
    Catalog,
    Table,
    Pipeline,
    Code,
    /// The checklist marker: a tick in a circle.
    Check,
    /// The bullet-list marker: a small circle.
    Bullet,
}

/// Every name an `icon` member accepts, with its glyph, in alphabetical order.
pub const NAMED: [(&str, Icon); 26] = [
    ("api", Icon::Api),
    ("app", Icon::App),
    ("catalog", Icon::Catalog),
    ("chart", Icon::Chart),
    ("cloud", Icon::Cloud),
    ("code", Icon::Code),
    ("dashboard", Icon::Dashboard),
    ("database", Icon::Database),
    ("file", Icon::File),
    ("folder", Icon::Folder),
    ("gear", Icon::Gear),
    ("globe", Icon::Globe),
    ("lock", Icon::Lock),
    ("model", Icon::Model),
    ("notebook", Icon::Notebook),
    ("pipeline", Icon::Pipeline),
    ("queue", Icon::Queue),
    ("search", Icon::Search),
    ("server", Icon::Server),
    ("shield", Icon::Shield),
    ("storage", Icon::Storage),
    ("stream", Icon::Stream),
    ("table", Icon::Table),
    ("user", Icon::User),
    ("users", Icon::Users),
    ("warehouse", Icon::Warehouse),
];

/// Every glyph, named ones first, then the list markers.
pub const ALL: [Icon; 28] = [
    Icon::Database,
    Icon::Warehouse,
    Icon::Storage,
    Icon::File,
    Icon::Folder,
    Icon::Stream,
    Icon::Queue,
    Icon::Api,
    Icon::App,
    Icon::Dashboard,
    Icon::Chart,
    Icon::Notebook,
    Icon::Model,
    Icon::User,
    Icon::Users,
    Icon::Server,
    Icon::Cloud,
    Icon::Globe,
    Icon::Lock,
    Icon::Shield,
    Icon::Search,
    Icon::Gear,
    Icon::Catalog,
    Icon::Table,
    Icon::Pipeline,
    Icon::Code,
    Icon::Check,
    Icon::Bullet,
];

/// The glyph an `icon` member names.
pub fn by_name(name: &str) -> Option<Icon> {
    NAMED.iter().find(|(n, _)| *n == name).map(|(_, i)| *i)
}

/// A full circle as two half arcs.
macro_rules! circle {
    ($cx:expr, $cy:expr, $r:expr) => {
        [
            M($cx - $r, $cy),
            A($r, $r, true, false, $cx + $r, $cy),
            A($r, $r, true, false, $cx - $r, $cy),
            Z,
        ]
    };
}

const DATABASE: [&[Cmd]; 3] = [
    &[
        M(5.0, 6.0),
        A(7.0, 2.5, false, true, 19.0, 6.0),
        A(7.0, 2.5, false, true, 5.0, 6.0),
        Z,
    ],
    &[
        M(5.0, 6.0),
        V(18.0),
        A(7.0, 2.5, false, false, 19.0, 18.0),
        V(6.0),
    ],
    &[M(5.0, 12.0), A(7.0, 2.5, false, false, 19.0, 12.0)],
];

const WAREHOUSE: [&[Cmd]; 3] = [
    &[M(3.0, 9.5), L(12.0, 4.0), L(21.0, 9.5)],
    &[M(5.0, 8.5), V(20.0), H(19.0), V(8.5)],
    &[
        M(9.0, 20.0),
        V(14.0),
        H(15.0),
        V(20.0),
        M(9.0, 17.0),
        H(15.0),
    ],
];

const STORAGE: [&[Cmd]; 2] = [
    &[
        M(4.0, 5.0),
        H(20.0),
        V(10.5),
        H(4.0),
        Z,
        M(4.0, 13.5),
        H(20.0),
        V(19.0),
        H(4.0),
        Z,
    ],
    &[M(7.0, 7.75), H(9.0), M(7.0, 16.25), H(9.0)],
];

const FILE: [&[Cmd]; 2] = [
    &[M(6.0, 3.0), H(14.0), L(19.0, 8.0), V(21.0), H(6.0), Z],
    &[
        M(14.0, 3.0),
        V(8.0),
        H(19.0),
        M(9.0, 13.0),
        H(16.0),
        M(9.0, 16.5),
        H(14.0),
    ],
];

const FOLDER: [&[Cmd]; 1] = [&[
    M(3.0, 6.0),
    H(9.5),
    L(11.5, 8.0),
    H(21.0),
    V(19.0),
    H(3.0),
    Z,
    M(3.0, 10.5),
    H(21.0),
]];

const STREAM: [&[Cmd]; 3] = [
    &[
        M(3.0, 7.0),
        A(4.5, 2.0, false, true, 12.0, 7.0),
        A(4.5, 2.0, false, false, 21.0, 7.0),
    ],
    &[
        M(3.0, 12.0),
        A(4.5, 2.0, false, true, 12.0, 12.0),
        A(4.5, 2.0, false, false, 21.0, 12.0),
    ],
    &[
        M(3.0, 17.0),
        A(4.5, 2.0, false, true, 12.0, 17.0),
        A(4.5, 2.0, false, false, 21.0, 17.0),
    ],
];

const QUEUE: [&[Cmd]; 2] = [
    &[
        M(2.5, 8.0),
        H(17.5),
        V(16.0),
        H(2.5),
        Z,
        M(7.5, 8.0),
        V(16.0),
        M(12.5, 8.0),
        V(16.0),
    ],
    &[M(19.0, 9.5), L(21.5, 12.0), L(19.0, 14.5)],
];

const API: [&[Cmd]; 2] = [
    &[
        M(7.5, 8.0),
        H(16.5),
        V(13.0),
        A(4.5, 4.5, false, true, 7.5, 13.0),
        Z,
    ],
    &[
        M(10.0, 3.5),
        V(8.0),
        M(14.0, 3.5),
        V(8.0),
        M(12.0, 17.5),
        V(21.0),
    ],
];

const APP: [&[Cmd]; 2] = [
    &[
        M(3.0, 5.0),
        H(21.0),
        V(19.0),
        H(3.0),
        Z,
        M(3.0, 9.0),
        H(21.0),
    ],
    &[
        M(5.5, 7.0),
        H(6.5),
        M(8.5, 7.0),
        H(9.5),
        M(7.0, 13.0),
        H(17.0),
        M(7.0, 16.0),
        H(13.0),
    ],
];

const DASHBOARD: [&[Cmd]; 2] = [
    &[
        M(3.0, 4.0),
        H(21.0),
        V(20.0),
        H(3.0),
        Z,
        M(3.0, 10.0),
        H(21.0),
        M(11.0, 10.0),
        V(20.0),
    ],
    &[
        M(6.0, 7.0),
        H(10.0),
        M(14.0, 17.0),
        V(14.0),
        M(17.0, 17.0),
        V(12.5),
    ],
];

const CHART: [&[Cmd]; 2] = [
    &[M(4.0, 3.5), V(20.0), H(20.5)],
    &[
        M(8.5, 17.0),
        V(12.0),
        M(12.5, 17.0),
        V(8.0),
        M(16.5, 17.0),
        V(13.5),
    ],
];

const NOTEBOOK: [&[Cmd]; 2] = [
    &[M(6.5, 3.0), H(19.0), V(21.0), H(6.5), Z],
    &[
        M(4.0, 7.5),
        H(9.0),
        M(4.0, 12.0),
        H(9.0),
        M(4.0, 16.5),
        H(9.0),
        M(12.0, 8.0),
        H(16.0),
        M(12.0, 11.5),
        H(16.0),
    ],
];

const MODEL: [&[Cmd]; 2] = [
    &[
        M(12.0, 3.0),
        L(20.0, 7.5),
        V(16.5),
        L(12.0, 21.0),
        L(4.0, 16.5),
        V(7.5),
        Z,
    ],
    &[
        M(4.0, 7.5),
        L(12.0, 12.0),
        L(20.0, 7.5),
        M(12.0, 12.0),
        V(21.0),
    ],
];

const USER: [&[Cmd]; 2] = [
    &circle!(12.0, 8.0, 3.75),
    &[M(5.0, 20.0), A(7.0, 7.0, false, true, 19.0, 20.0)],
];

const USERS: [&[Cmd]; 4] = [
    &circle!(9.0, 8.0, 3.0),
    &[M(3.0, 19.5), A(6.0, 6.0, false, true, 15.0, 19.5)],
    &[M(15.0, 5.5), A(2.75, 2.75, false, true, 15.75, 10.9)],
    &[M(17.0, 13.6), A(5.0, 5.0, false, true, 21.0, 19.5)],
];

const SERVER: [&[Cmd]; 2] = [
    &[
        M(4.0, 4.0),
        H(20.0),
        V(10.0),
        H(4.0),
        Z,
        M(4.0, 14.0),
        H(20.0),
        V(20.0),
        H(4.0),
        Z,
    ],
    &[
        M(7.0, 7.0),
        H(9.5),
        M(7.0, 17.0),
        H(9.5),
        M(12.0, 10.0),
        V(14.0),
    ],
];

const CLOUD: [&[Cmd]; 1] = [&[
    M(6.5, 18.5),
    H(17.5),
    A(4.0, 4.0, false, false, 17.5, 10.5),
    A(5.5, 5.5, false, false, 7.0, 11.0),
    A(3.75, 3.75, false, false, 6.5, 18.5),
    Z,
]];

const GLOBE: [&[Cmd]; 3] = [
    &circle!(12.0, 12.0, 9.0),
    &[
        M(12.0, 3.0),
        A(4.0, 9.0, false, false, 12.0, 21.0),
        A(4.0, 9.0, false, false, 12.0, 3.0),
    ],
    &[
        M(3.0, 12.0),
        H(21.0),
        M(4.5, 7.5),
        H(19.5),
        M(4.5, 16.5),
        H(19.5),
    ],
];

const LOCK: [&[Cmd]; 2] = [
    &[M(5.5, 11.0), H(18.5), V(20.5), H(5.5), Z],
    &[
        M(8.5, 11.0),
        V(7.5),
        A(3.5, 3.5, false, true, 15.5, 7.5),
        V(11.0),
        M(12.0, 14.5),
        V(17.0),
    ],
];

const SHIELD: [&[Cmd]; 1] = [&[
    M(12.0, 3.0),
    L(19.0, 6.0),
    V(11.5),
    A(9.0, 9.0, false, true, 12.0, 21.0),
    A(9.0, 9.0, false, true, 5.0, 11.5),
    V(6.0),
    Z,
]];

const SEARCH: [&[Cmd]; 2] = [&circle!(10.5, 10.5, 6.5), &[M(15.25, 15.25), L(20.5, 20.5)]];

// Teeth at 0°, 45°, …, 315° from radius 6.5 to 9; 45° offsets are r / √2.
const GEAR: [&[Cmd]; 3] = [
    &circle!(12.0, 12.0, 6.5),
    &circle!(12.0, 12.0, 2.5),
    &[
        M(18.5, 12.0),
        H(21.0),
        M(3.0, 12.0),
        H(5.5),
        M(12.0, 3.0),
        V(5.5),
        M(12.0, 18.5),
        V(21.0),
        M(16.596, 16.596),
        L(18.364, 18.364),
        M(5.636, 5.636),
        L(7.404, 7.404),
        M(16.596, 7.404),
        L(18.364, 5.636),
        M(5.636, 18.364),
        L(7.404, 16.596),
    ],
];

const CATALOG: [&[Cmd]; 2] = [
    &[
        M(5.0, 5.0),
        A(2.0, 2.0, false, true, 7.0, 3.0),
        H(19.0),
        V(17.0),
        H(7.0),
        A(2.0, 2.0, false, false, 5.0, 19.0),
        Z,
        M(5.0, 19.0),
        A(2.0, 2.0, false, false, 7.0, 21.0),
        H(19.0),
        V(17.0),
    ],
    &[M(9.0, 7.0), H(15.0), M(9.0, 10.5), H(15.0)],
];

const TABLE: [&[Cmd]; 1] = [&[
    M(3.0, 5.0),
    H(21.0),
    V(19.0),
    H(3.0),
    Z,
    M(3.0, 9.75),
    H(21.0),
    M(3.0, 14.25),
    H(21.0),
    M(9.0, 5.0),
    V(19.0),
    M(15.0, 5.0),
    V(19.0),
]];

const PIPELINE: [&[Cmd]; 2] = [
    &[
        M(2.5, 9.0),
        H(8.0),
        V(15.0),
        H(2.5),
        Z,
        M(16.0, 9.0),
        H(21.5),
        V(15.0),
        H(16.0),
        Z,
    ],
    &[
        M(8.0, 12.0),
        H(15.0),
        M(12.5, 9.5),
        L(15.0, 12.0),
        L(12.5, 14.5),
    ],
];

const CODE: [&[Cmd]; 1] = [&[
    M(8.0, 7.0),
    L(3.0, 12.0),
    L(8.0, 17.0),
    M(16.0, 7.0),
    L(21.0, 12.0),
    L(16.0, 17.0),
    M(14.0, 5.0),
    L(10.0, 19.0),
]];

const CHECK: [&[Cmd]; 2] = [
    &circle!(12.0, 12.0, 9.0),
    &[M(7.5, 12.5), L(10.5, 15.5), L(16.5, 9.0)],
];

const BULLET: [&[Cmd]; 1] = [&circle!(12.0, 12.0, 3.0)];

/// The glyph's subpaths on the 24-unit grid.
pub fn commands(icon: Icon) -> &'static [&'static [Cmd]] {
    match icon {
        Icon::Database => &DATABASE,
        Icon::Warehouse => &WAREHOUSE,
        Icon::Storage => &STORAGE,
        Icon::File => &FILE,
        Icon::Folder => &FOLDER,
        Icon::Stream => &STREAM,
        Icon::Queue => &QUEUE,
        Icon::Api => &API,
        Icon::App => &APP,
        Icon::Dashboard => &DASHBOARD,
        Icon::Chart => &CHART,
        Icon::Notebook => &NOTEBOOK,
        Icon::Model => &MODEL,
        Icon::User => &USER,
        Icon::Users => &USERS,
        Icon::Server => &SERVER,
        Icon::Cloud => &CLOUD,
        Icon::Globe => &GLOBE,
        Icon::Lock => &LOCK,
        Icon::Shield => &SHIELD,
        Icon::Search => &SEARCH,
        Icon::Gear => &GEAR,
        Icon::Catalog => &CATALOG,
        Icon::Table => &TABLE,
        Icon::Pipeline => &PIPELINE,
        Icon::Code => &CODE,
        Icon::Check => &CHECK,
        Icon::Bullet => &BULLET,
    }
}

/// The glyph's path `d` on its own grid, unscaled.
pub fn grid_d(icon: Icon) -> String {
    d(icon, 0.0, 0.0, GRID)
}

/// The path `d` of `icon` drawn `size` px square with its top-left corner at (`x`, `y`).
pub fn d(icon: Icon, x: f64, y: f64, size: f64) -> String {
    let s = size / GRID;
    let mut out = String::new();
    for part in commands(icon) {
        for c in part.iter() {
            match *c {
                M(px, py) | L(px, py) => {
                    out.push(if matches!(c, M(..)) { 'M' } else { 'L' });
                    push_num(&mut out, x + px * s);
                    out.push(' ');
                    push_num(&mut out, y + py * s);
                }
                H(px) => {
                    out.push('H');
                    push_num(&mut out, x + px * s);
                }
                V(py) => {
                    out.push('V');
                    push_num(&mut out, y + py * s);
                }
                A(rx, ry, large, sweep, px, py) => {
                    out.push('A');
                    push_num(&mut out, rx * s);
                    out.push(' ');
                    push_num(&mut out, ry * s);
                    out.push_str(" 0 ");
                    out.push(if large { '1' } else { '0' });
                    out.push(' ');
                    out.push(if sweep { '1' } else { '0' });
                    out.push(' ');
                    push_num(&mut out, x + px * s);
                    out.push(' ');
                    push_num(&mut out, y + py * s);
                }
                Z => out.push('Z'),
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_sorted_unique_and_resolve() {
        for w in NAMED.windows(2) {
            assert!(w[0].0 < w[1].0, "{:?}", w);
        }
        for (name, icon) in NAMED {
            assert_eq!(by_name(name), Some(icon));
        }
        assert_eq!(by_name("check"), None);
        assert_eq!(by_name("Database"), None);
    }
}
