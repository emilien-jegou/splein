// Responsibility: The demo's icon set — one SVG document per mark, drawn by `<svg>`.

//! A mark is a **document**, not a path: the text a file would carry, root element and all, handed to
//! `<svg src=…>` which parses it once and paints the curves. Two consequences the chrome relies on:
//!
//! - **The mark is geometry, not a bitmap.** It is drawn in a 24-point box here, and the same document
//!   in a 48-point one would be the same drawing at twice the size, pen included — which is why the
//!   chrome can resize a button without a re-bake.
//! - **The ink is the theme's.** Every document says `stroke="currentColor"`, and the element's `tint`
//!   is what that resolves to, so one mark serves every state a control has.
//!
//! ## Provenance, and the one thing still owed
//!
//! The geometry is [Hugeicons](https://hugeicons.com) free, at the 24-unit box and 1.5 stroke the set
//! is authored in — but **the vendor files are not in this repository**. What is here is their path
//! data *re-expressed*: the set writes relative commands with `S`/`s` shorthand, and these strings are
//! the same curves in absolute `C`, which is what an earlier parser could take. The numbers are
//! identical, not approximated — `M2.5 12c0-4.478 0-6.718 1.391-8.109` and `M2.5 12C2.5 7.522 2.5
//! 5.282 3.891 3.891` are one curve, and `S` folds into `C` by the reflection rule. The presentation
//! attributes (`fill="none"`, the 1.5 stroke, the round joins) are the set's convention, written here
//! rather than copied from a file.
//!
//! Replacing a mark with the file it came from is therefore one line per mark —
//! `Self::Plus => include_svg!("assets/plus.svg")` — and needs nothing else to change, because a file's
//! markup and this table's strings are the same type and the same meaning. `roadmap/svg.md` carries
//! that item until the files exist.

use riode::prelude::*;

/// The box a mark is authored in, in points. Hugeicons draws every icon in a 24-unit `viewBox`.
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

    /// The mark, as the document a file would hold.
    ///
    /// `fill="none"` is an absence the scene honours (no fill geometry is generated), the stroke takes
    /// the app's ink through `currentColor`, and the joins are round because the set draws them round.
    pub fn markup(self) -> &'static str {
        match self {
            Self::Shapes => r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round" d="M2.5 12C2.5 7.522 2.5 5.282 3.891 3.891C5.282 2.5 7.521 2.5 12 2.5C16.478 2.5 18.718 2.5 20.109 3.891C21.5 5.282 21.5 7.521 21.5 12C21.5 16.478 21.5 18.718 20.109 20.109C18.718 21.5 16.479 21.5 12 21.5C7.522 21.5 5.282 21.5 3.891 20.109C2.5 18.718 2.5 16.479 2.5 12Z"/></svg>"##,
            Self::Plus => r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="butt" stroke-linejoin="round" d="M12 4V20M20 12H4"/></svg>"##,
            Self::Minus => r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="butt" stroke-linejoin="round" d="M20 12L4 12"/></svg>"##,
            Self::Focus => r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="butt" stroke-linejoin="round" d="M21 7.73735C20.9133 5.98847 20.654 4.89808 19.8783 4.12242C19.1026 3.34675 18.0121 3.08746 16.2632 3.00079M3 7.73656C3.08668 5.98769 3.34598 4.8973 4.1217 4.12163C4.89741 3.34596 5.98786 3.08667 7.73684 3M21 16.2627C20.9133 18.0115 20.654 19.1019 19.8783 19.8776C19.1026 20.6533 18.0121 20.9125 16.2632 20.9992M3 16.2634C3.08668 18.0123 3.34598 19.1027 4.1217 19.8784C4.89741 20.654 5.98786 20.9133 7.73684 21M11.9922 9V15M15 11.9941L9 11.9941"/></svg>"##,
            Self::Trash => r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="butt" stroke-linejoin="round" d="M18.8516 16.3743L19.5 6H4.5L5.14839 16.3743C5.315 19.0401 5.39831 20.373 6.26426 21.1865C7.13021 22 8.46571 22 11.1367 22H12.8633C15.5343 22 16.8698 22 17.7357 21.1865C18.6017 20.373 18.685 19.0401 18.8516 16.3743ZM16 6H21M16 6L15.3778 4.34082C15.0007 3.33524 14.8122 2.83245 14.4402 2.50292C14.3213 2.39765 14.1904 2.3069 14.0501 2.2326C13.6109 2 13.074 2 12 2C10.926 2 10.3891 2 9.9499 2.2326C9.8096 2.3069 9.67865 2.39765 9.55982 2.50292C9.18783 2.83245 8.99928 3.33524 8.62219 4.34082L8 6M16 6H8M3 6H8M9.5 11V17M14.5 11V17"/></svg>"##,
        }
    }
}

/// One mark in its box, at the size the chrome gives it.
///
/// The document is drawn by `<svg>` — a parse once per build, then one `DrawPath` per path — so the
/// mark is sharp at 24 points and at 32, and takes `tint` as its `currentColor`.
#[component]
pub fn Glyph(icon: Icon, tint: Color) -> impl IntoElement {
    view! { <svg src={icon.markup()} w=UNIT h=UNIT tint=tint /> }
}
