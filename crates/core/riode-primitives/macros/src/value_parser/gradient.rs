// Responsibility: The one derivation the gradient rendering needs — the `radial` sibling of the
// declared `linear` constructor.

use quote::format_ident;
use syn::Path;

/// The `radial-gradient` constructor path, derived from the declared linear one.
///
/// The grammar declares `Gradient::linear` (a path into `riode-primitives`, resolved downstream) and
/// the radial arm calls the sibling `radial` on the same type, so neither constructor has to be
/// declared twice in the prop table. The rest of the gradient grammar — the angle table, the stop
/// spread, the radial header — is `riode-grammar::paint`'s, and the tests for it live there.
pub(super) fn radial_ctor(gradient_ctor: &Path) -> Path {
    let mut path: Path = gradient_ctor.clone();
    if let Some(segment) = path.segments.last_mut() {
        segment.ident = format_ident!("radial");
    }
    path
}