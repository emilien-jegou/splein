// Responsibility: The demo's icon set — Hugeicons free, one 24-unit path per mark.

//! The marks are [Hugeicons](https://hugeicons.com) free, drawn at the size they were authored at.
//!
//! **A mark is never scaled.** Hugeicons draws every icon in a 24-unit box with a 1.5 stroke, and a
//! `<vec>` paints in path units, so a 24-unit path in a 24-point box is one path unit per point: the
//! stroke lands on exactly 1.5 points and the geometry falls on integer coordinates. Handing a mark a
//! fractional box instead — `size * 0.58` — resamples it to 0.68 units per point, and a 1.5-point
//! stroke straddled across a fractional offset is the grey mush this file used to paint. The box is
//! the design size, and the button is an even number of points larger on each side.
//!
//! Two rules the conversion has to respect, one of which a first attempt broke:
//!
//! - **No arcs.** `PathData::parse` refuses `A` by name ("convert to cubics"), so a circle is four
//!   cubics with the usual 0.5523 control-point factor.
//! - **A stroke weight is in path units.** Which, at one unit per point, is the same number.
//!
//! `paths.rs` is the gate: it parses every mark and the whole shape catalogue and exits non-zero on
//! the first one the parser refuses, which is the check that would have caught the arcs.

use riode::foundation::path::{Cap, PathStroke};
use riode::prelude::*;

/// The box a Hugeicons mark is authored in, in points.
pub const UNIT: f32 = 24.0;

/// One mark in the chrome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    /// The shape tool: a rounded square.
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
            Self::Focus => "M21 7.73735C20.9133 5.98847 20.654 4.89808 19.8783 4.12242C19.1026 3.34675 18.0121 3.08746 16.2632 3.00079M3 7.73656C3.08668 5.98769 3.34598 4.8973 4.1217 4.12163C4.89741 3.34596 5.98786 3.08667 7.73684 3M21 16.2627C20.9133 18.0115 20.654 19.1019 19.8783 19.8776C19.1026 20.6533 18.0121 20.9125 16.2632 20.9992M3 16.2634C3.08668 18.0123 3.34598 19.1027 4.1217 19.8784C4.89741 20.654 5.98786 20.9133 7.73684 21M11.9922 9V15M15 11.9941L9 11.9941",
            Self::Trash => "M18.8516 16.3743L19.5 6H4.5L5.14839 16.3743C5.315 19.0401 5.39831 20.373 6.26426 21.1865C7.13021 22 8.46571 22 11.1367 22H12.8633C15.5343 22 16.8698 22 17.7357 21.1865C18.6017 20.373 18.685 19.0401 18.8516 16.3743ZM16 6H21M16 6L15.3778 4.34082C15.0007 3.33524 14.8122 2.83245 14.4402 2.50292C14.3213 2.39765 14.1904 2.3069 14.0501 2.2326C13.6109 2 13.074 2 12 2C10.926 2 10.3891 2 9.9499 2.2326C9.8096 2.3069 9.67865 2.39765 9.55982 2.50292C9.18783 2.83245 8.99928 3.33524 8.62219 4.34082L8 6M16 6H8M3 6H8M9.5 11V17M14.5 11V17",
        }
    }
}

/// One icon, drawn at its authored size: `24 × 24` points, a 1.5-point stroke, no transform.
///
/// Hugeicons states the weight as `stroke-width="1.5"` with no cap, so the ends are butt: a rounded
/// cap on the plus's arms fattens them past what the file draws.
#[component]
pub fn Glyph(icon: Icon, tint: Color) -> impl IntoElement {
    let stroke = PathStroke::new(1.5, tint).capped(Cap::Butt);
    view! { <vec w=UNIT h=UNIT d={icon.path()} stroke=stroke /> }
}
