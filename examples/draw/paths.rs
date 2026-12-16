// Responsibility: The path gate — parses every icon and every shape, and exits non-zero on refusal.

//! `PathData::parse` panics in debug on a malformed path, and the first version of this demo shipped
//! arcs (`A`), which it refuses by name. A panic on first paint is the worst place to learn that, so
//! the whole catalogue is parsed here instead, with the failing mark named.

use draw::icons::Icon;
use draw::shapes::ALL;
use riode::foundation::path::PathData;

/// Every mark the demo can draw, named so a failure says which one.
static ICONS: [(Icon, &str); 19] = [
    (Icon::Sidebar, "Sidebar"),
    (Icon::Back, "Back"),
    (Icon::Text, "Text"),
    (Icon::Shapes, "Shapes"),
    (Icon::Library, "Library"),
    (Icon::Pen, "Pen"),
    (Icon::Share, "Share"),
    (Icon::Edit, "Edit"),
    (Icon::Search, "Search"),
    (Icon::Minus, "Minus"),
    (Icon::Plus, "Plus"),
    (Icon::Fit, "Fit"),
    (Icon::Cursor, "Cursor"),
    (Icon::Grid, "Grid"),
    (Icon::Clock, "Clock"),
    (Icon::Person, "Person"),
    (Icon::Heart, "Heart"),
    (Icon::Stack, "Stack"),
    (Icon::Trash, "Trash"),
];

fn main() {
    let mut failed = 0usize;
    for (icon, name) in ICONS {
        if let Err(error) = PathData::parse(icon.path()) {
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
