// Responsibility: The demo's icon set — five files exactly as Hugeicons ships them.

//! A mark is a **document**, not a path: the file's own bytes, handed to `<svg src=…>`, which parses
//! them once and paints the curves.
//!
//! **The bytes are the vendor's, unmodified** (`assets/hugeicons/README.md` says which package, and how
//! to refresh them). Nothing is re-typed, re-expressed or re-scaled, so a difference between what the
//! bench paints and what the file says is an engine defect — which is what makes the bench worth
//! looking at.
//!
//! Two consequences of that choice:
//!
//! - **The ink is the file's.** These documents state `stroke="#141B34"` rather than `currentColor`, so
//!   no `tint` reaches them; a mark that should follow the theme is a file that says `currentColor`,
//!   and the element resolves it. The chrome therefore takes no tint for its icons at all.
//! - **The geometry is the file's.** A 24-unit `viewBox` in a 24-point box is one unit per point, and
//!   the same file in a 48-point box would be the same drawing at twice the size, pen included.

use riode::prelude::*;

/// The box a mark is authored in, in points — Hugeicons draws every icon in a 24-unit `viewBox`.
pub const UNIT: f32 = 24.0;

/// One mark in the chrome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// The shape tool: the set's `shapes` mark.
    Shapes,
    /// The plus in the zoom bar.
    Plus,
    /// The minus in the zoom bar.
    Minus,
    /// Centre the view: brackets around a ring.
    Focus,
    /// Clear the board: the set's bin.
    Trash,
}

impl Icon {
    /// What the mark is called, for the accessible name of the box that draws it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Shapes => "Add a shape",
            Self::Plus => "Zoom in",
            Self::Minus => "Zoom out",
            Self::Focus => "Centre the view",
            Self::Trash => "Clear the board",
        }
    }

    /// The mark's file, exactly as it ships — read and validated while compiling.
    ///
    /// `include_svg!` parses the document at expansion time with the same parser the element runs, so a
    /// broken or missing asset is a build error here rather than a blank button on first paint.
    pub fn markup(self) -> &'static str {
        match self {
            Self::Shapes => include_svg!("assets/hugeicons/shapes.svg"),
            Self::Plus => include_svg!("assets/hugeicons/plus-sign.svg"),
            Self::Minus => include_svg!("assets/hugeicons/minus-sign.svg"),
            Self::Focus => include_svg!("assets/hugeicons/center-focus.svg"),
            Self::Trash => include_svg!("assets/hugeicons/delete-02.svg"),
        }
    }
}

/// One mark in its box, at the size the chrome gives it.
///
/// No tint: the file states its ink, and a `tint` on a document that does not say `currentColor` would
/// be a prop that silently does nothing.
#[component]
pub fn Glyph(icon: Icon) -> impl IntoElement {
    view! { <svg src={icon.markup()} w=UNIT h=UNIT /> }
}
