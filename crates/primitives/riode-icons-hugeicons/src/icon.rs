// Responsibility: The `Icon` component — one Hugeicons mark drawn through the `<svg>` element.

use riode_core::dsl::element::IntoElement;
use riode_core::dsl::primitive::PrimitiveBuilder as _;
use riode_core::foundation::{Color, ImageFit};
use riode_macros::component;

/// The ink Hugeicons states on every mark, so an untinted icon looks like the file it came from.
const INK: Color = Color::hex(0x141B34);

/// One Hugeicons mark, drawn by the engine as the curves the file states.
///
/// - `i` — the icon's name in the set, the file stem: `i="minus-sign"`. It is resolved and validated
///   while compiling, so a typo is a build error listing the nearest names (see the crate docs).
/// - `size` — the square the mark is drawn in, in points. `24.0` is the set's own grid; any other size
///   scales the geometry and the pen together, so the mark stays the same drawing.
/// - `tint` — the colour the mark's `currentColor` resolves to. The default is the vendor's ink.
#[component]
pub fn Icon(
    #[prop(grammar = riode_icons_hugeicons::icon)] i: &'static str,
    #[prop(default = 24.0)] size: f32,
    #[prop(default = INK)] tint: Color,
) -> impl IntoElement {
    riode_primitives::svg::build()
        .src(i)
        .fit(ImageFit::Contain)
        .tint(tint)
        .w(size)
        .h(size)
        .into_element()
}
