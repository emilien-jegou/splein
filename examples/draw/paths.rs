// Responsibility: The catalogue gate — builds every shape the demo can draw, and exits non-zero on refusal.

//! A mask stage panics in debug when its shape cannot be built (a polygon with two corners, a stroke
//! with no points), and the first version of this demo shipped a path the parser refused — a panic on
//! first paint is the worst place to learn that.
//!
//! **The icons need no gate of their own.** They are files named by `i="…"`, which the icon crate
//! resolves and reads while the crate compiles, with the same parser the element runs at build — so a
//! misspelt, malformed or missing mark is a compile error on the line that names it.
//!
//! What is left here is the shape catalogue, and what it owes is smaller than it used to be: every mark
//! is now a coverage chain a fragment shader evaluates, so there is no `d` string to parse and no
//! tessellation to survive. What can still be wrong is the chain itself — a stage with an impossible
//! corner count, a pen with nowhere to go — so building every mark is the gate.

use draw::shapes::ALL;

fn main() {
    let mut failed = 0usize;
    for kind in ALL {
        // A malformed stage panics on construction in debug; the check catches a release build too,
        // where the assertion would be compiled out and the failure would be a blank mark instead.
        if std::panic::catch_unwind(|| kind.silhouette()).is_err() {
            failed += 1;
            eprintln!("shape {}: its silhouette did not build", kind.name());
        }
    }
    if failed == 0 {
        println!("{} shapes are coverage", ALL.len());
    } else {
        eprintln!("{failed} silhouettes refused");
        std::process::exit(1);
    }
}
