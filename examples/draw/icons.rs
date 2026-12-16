// Responsibility: The demo's icon set — Hugeicons free, one 24-unit path per mark.

//! The marks are [Hugeicons](https://hugeicons.com) free, vendored by this workspace's documentation
//! site, and reduced to what the vector leaf can draw: every icon becomes **one** path in a 24-unit
//! box. Hugeicons draws some marks with `<circle>`/`<rect>`/`<line>` primitives, and the leaf takes a
//! path, so those were converted to their cubic equivalents once, here, rather than at paint time.
//!
//! Two rules the conversion has to respect, both of which a first attempt at this file broke:
//!
//! - **No arcs.** `PathData::parse` refuses `A` by name ("convert to cubics"), so a circle is four
//!   cubics with the usual 0.5523 control-point factor.
//! - **A stroke weight is in pixels, not path units.** The leaf stretches the path's own units onto
//!   the box it is given, so a width stated in path units thickens as the box shrinks. [`Glyph`]
//!   states a weight in pixels and divides by the stretch.
//!
//! `paths.rs` is the gate: it parses every mark and the whole shape catalogue and exits non-zero on
//! the first one the parser refuses, which is the check that would have caught the arcs.

use riode::foundation::path::{Cap, PathData};
use riode::prelude::*;

use super::art;

/// One mark in the chrome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// The shape tool: a rounded square with a corner cut.
    Shapes,
    /// The plus in the zoom bar.
    Plus,
    /// The minus in the zoom bar.
    Minus,
    /// Centre the view: corner brackets around a crosshair.
    Focus,
    /// Clear the board.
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

    /// The mark, as one path in a 24 × 24 unit box.
    pub fn path(self) -> &'static str {
        match self {
            Self::Shapes => "M2.5 12C2.5 7.522 2.5 5.282 3.891 3.891C5.282 2.5 7.521 2.5 12 2.5C16.478 2.5 18.718 2.5 20.109 3.891C21.5 5.282 21.5 7.521 21.5 12C21.5 16.478 21.5 18.718 20.109 20.109C18.718 21.5 16.479 21.5 12 21.5C7.522 21.5 5.282 21.5 3.891 20.109C2.5 18.718 2.5 16.479 2.5 12Z",
            Self::Plus => "M12 4V20M20 12H4",
            Self::Minus => "M20 12L4 12",
            Self::Focus => "M21 7.73735C20.9133 5.98847 20.654 4.89808 19.8783 4.12242C19.1026 3.34675 18.0121 3.08746 16.2632 3.00079M3 7.73656C3.08668 5.98769 3.34598 4.8973 4.1217 4.12163C4.89741 3.34596 5.98786 3.08667 7.73684 3M21 16.2627C20.9133 18.0115 20.654 19.1019 19.8783 19.8776C19.1026 20.6533 18.0121 20.9125 16.2632 20.9992M3 16.2634C3.08668 18.0123 3.34598 19.1027 4.1217 19.8784C4.89741 20.654 5.98786 20.9133 7.73684 21 M11.9922 9V15M15 11.9941L9 11.9941",
            Self::Trash => "M18.8516 16.3743L19.5 6H4.5L5.14839 16.3743C5.315 19.0401 5.39831 20.373 6.26426 21.1865C7.13021 22 8.46571 22 11.1367 22H12.8633C15.5343 22 16.8698 22 17.7357 21.1865C18.6017 20.373 18.685 19.0401 18.8516 16.3743Z M16 6H21M16 6L15.3778 4.34082C15.0007 3.33524 14.8122 2.83245 14.4402 2.50292C14.3213 2.39765 14.1904 2.3069 14.0501 2.2326C13.6109 2 13.074 2 12 2C10.926 2 10.3891 2 9.9499 2.2326C9.8096 2.3069 9.67865 2.39765 9.55982 2.50292C9.18783 2.83245 8.99928 3.33524 8.62219 4.34082L8 6M16 6H8M3 6H8 M9.5 11V17M14.5 11V17",
        }
    }
}

/// A stroke width in path units for a weight stated in pixels.
fn stroke(size: f32, weight: f32) -> f32 {
    weight * 24.0 / size
}

/// One icon, drawn at `size` points in `tint`.
///
/// The mark is authored in a 24-unit box and scaled into the box the caller asked for: a `<vec>` has
/// no stretch of its own, so without [`art::fit`] every icon would paint at 24 points whatever `size`
/// says — the 12-point marks in the chrome came out 24 points wide, twice their box.
#[component]
pub fn Glyph(icon: Icon, size: f32, tint: Color, weight: f32) -> impl IntoElement {
    let path = PathData::parse(icon.path()).expect("icons parse; `draw_paths` is the gate");
    let stroke = PathStroke::new(stroke(size, weight), tint).capped(Cap::Round);
    view! {
        <g w=size h=size transform={art::fit(&path, size, size)}>
            <vec w=size h=size d={icon.path()} stroke=stroke />
        </g>
    }
}
