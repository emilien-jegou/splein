// Responsibility: The document gate — parses every icon and every shape, and exits non-zero on refusal.

//! A malformed document is a box that paints nothing, and the first version of this demo shipped arcs
//! (`A`) that the path parser refused by name. A blank button is the worst place to learn that, so the
//! whole catalogue is parsed here instead, with the failing mark named.
//!
//! Two grammars, because the demo draws two kinds of thing: a **document** through `<svg>` (the icons,
//! `riode::svg::SvgTree`) and a bare `d` through `<vec>` (the shape catalogue, `PathData`).

use draw::icons::Icon;
use draw::shapes::ALL;
use riode::foundation::path::PathData;
use riode::svg::SvgTree;

/// Every mark the demo can draw, named so a failure says which one.
static ICONS: [(Icon, &str); 5] = [
    (Icon::Shapes, "Shapes"),
    (Icon::Plus, "Plus"),
    (Icon::Minus, "Minus"),
    (Icon::Focus, "Focus"),
    (Icon::Trash, "Trash"),
];

fn main() {
    let mut failed = 0usize;
    for (icon, name) in ICONS {
        if let Err(error) = SvgTree::parse(icon.markup()) {
            failed += 1;
            eprintln!("icon {name}: {error}");
        }
    }
    for kind in ALL {
        if let Err(error) = PathData::parse(kind.path()) {
            failed += 1;
            eprintln!("shape {}: {error}", kind.name());
        }
    }
    if failed == 0 {
        println!("{} icons and {} shapes parse", ICONS.len(), ALL.len());
    } else {
        eprintln!("{failed} paths refused");
        std::process::exit(1);
    }
}
