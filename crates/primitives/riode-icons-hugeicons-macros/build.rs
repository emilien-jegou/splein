// Responsibility: Tell cargo that the icon set is an input of this crate, so a refreshed file rebuilds it.

//! `proc_macro::tracked::path` is the mechanism that should make the expansion's file reads inputs of
//! the calling crate, and it is not honoured yet — a `touch` on an icon rebuilds nothing. This is the
//! half that cargo does listen to: the whole set is declared as an input of the macro crate, so
//! refreshing a file recompiles the crate, and every crate whose `i="…"` named a mark recompiles with
//! it.

fn main() {
    println!("cargo:rerun-if-changed=assets/icons");
    println!("cargo:rerun-if-changed=assets/LICENSE.md");
}
