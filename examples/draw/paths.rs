// Responsibility: The path gate — parses every shape the demo can draw, and exits non-zero on refusal.

//! `PathData::parse` panics in debug on a malformed path, and the first version of this demo shipped
//! arcs (`A`), which it refused by name — a panic on first paint is the worst place to learn that.
//!
//! **The icons need no gate of their own any more.** They are files named by `i="…"`, which the icon
//! crate resolves and reads while the crate compiles, with the same parser the element runs at build —
//! so a misspelt, malformed or missing mark is a compile error on the line that names it. What is left here is the shape catalogue, whose
//! `d` strings are runtime values a `<vec>` receives.

use draw::shapes::ALL;
use riode::foundation::path::PathData;

fn main() {
    let mut failed = 0usize;
    for kind in ALL {
        if let Err(error) = PathData::parse(kind.path()) {
            failed += 1;
            eprintln!("shape {}: {error}", kind.name());
        }
    }
    if failed == 0 {
        println!("{} shapes parse", ALL.len());
    } else {
        eprintln!("{failed} paths refused");
        std::process::exit(1);
    }
}
