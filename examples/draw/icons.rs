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

use riode::foundation::path::Cap;
use riode::prelude::*;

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
            Self::Shapes => "M4 8C6.20914 8 8 6.20914 8 4C8 3.2722 8 2.90829 8.02385 2.80107C8.13266 2.31172 8.28121 2.16103 8.76894 2.0452C8.87582 2.01982 9.08666 2.01679 9.50835 2.01074C10.2571 2 11.084 2 12 2C13.3714 2 14.5433 2 15.5518 2.03606C15.9598 2.05065 16.1639 2.05794 16.2867 2.09469C16.7096 2.22123 16.8563 2.37333 16.9677 2.80046C17 2.92452 17 3.28301 17 4C17 6.20914 18.7909 8 21 8C21.4931 8 21.963 8.34313 21.9759 8.83609C22 9.75428 22 10.8009 22 12C22 12.916 22 13.7429 21.9893 14.4916C21.9832 14.9133 21.9802 15.1242 21.9548 15.2311C21.839 15.7188 21.6883 15.8673 21.1989 15.9762C21.0917 16 20.7278 16 20 16C17.7909 16 16 17.7909 16 20C16 20.7278 16 21.0917 15.9762 21.1989C15.8673 21.6883 15.7188 21.839 15.2311 21.9548C15.1242 21.9802 14.9133 21.9832 14.4917 21.9893C13.7429 22 12.916 22 12 22C11.084 22 10.2571 22 9.50835 21.9893C9.08666 21.9832 8.87582 21.9802 8.76894 21.9548C8.28121 21.839 8.13266 21.6883 8.02385 21.1989C8 21.0917 8 20.7278 8 20C8 17.7909 6.20914 16 4 16C3.27219 16 2.90829 16 2.80106 15.9762C2.31172 15.8673 2.16103 15.7188 2.0452 15.2311C2.01982 15.1242 2.01679 14.9133 2.01074 14.4916C2 13.7429 2 12.916 2 12C2 11.084 2 10.2571 2.01074 9.50835C2.01679 9.08666 2.01982 8.87582 2.0452 8.76894C2.16103 8.28121 2.31172 8.13266 2.80107 8.02385C2.90829 8 3.2722 8 4 8Z",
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
#[component]
pub fn Glyph(icon: Icon, size: f32, tint: Color, weight: f32) -> impl IntoElement {
    let d = icon.path();
    let stroke = PathStroke::new(stroke(size, weight), tint).capped(Cap::Round);
    view! {
        <vec w=size h=size d=d stroke=stroke />
    }
}
