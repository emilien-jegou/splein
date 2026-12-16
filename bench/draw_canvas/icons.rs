// Responsibility: The demo's five marks — the Hugeicons set's own documents, named while compiling.

//! A mark is a **document the engine draws**, not a path this crate re-types: `<Icon i="plus-sign" />`
//! resolves the name during expansion, reads the vendor's file, and hands the markup to the `<svg>`
//! element, which parses it once and paints the curves.
//!
//! **The bytes are Hugeicons'**, from `@hugeicons/static` 0.1.5 (MIT, © Hugeicons) — vendored inside
//! `riode-icons-hugeicons`, not copied here. Nothing is re-typed, re-expressed or re-scaled, so a
//! difference between what the bench paints and what the vendor's file says is an engine defect,
//! which is what makes the bench worth looking at.
//!
//! **The ink is the theme's.** The vendor writes `#141B34` and its own component data writes
//! `currentColor` for the same mark, so the shorthand states `currentColor` and the element resolves
//! it — the default `tint` is that same `#141B34`, so the chrome looks exactly as the file says.

use riode::prelude::*;
// A tag is lowered through two names: its props record and its attribute dispatch. So `<HugeIcon>` is
// `HugeIconProps` and `HugeIcon_attr` here, and `Icon` stays the chrome's own vocabulary — one word
// per button — instead of being shadowed by the engine's.
use riode_icons_hugeicons::{IconProps as HugeIconProps, Icon_attr as HugeIcon_attr};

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
}

/// One mark in its box, at the size the chrome gives it.
///
/// Each name is a **literal at the call site**, so every one of them is resolved and read while this
/// crate compiles: a misspelt mark is a build error naming the nearest icons, not a blank button
/// found on screen.
#[component]
pub fn Glyph(icon: Icon) -> impl IntoElement {
    match icon {
        Icon::Shapes => view! { <HugeIcon i="shapes" size=UNIT /> }.into_element(),
        Icon::Plus => view! { <HugeIcon i="plus-sign" size=UNIT /> }.into_element(),
        Icon::Minus => view! { <HugeIcon i="minus-sign" size=UNIT /> }.into_element(),
        Icon::Focus => view! { <HugeIcon i="center-focus" size=UNIT /> }.into_element(),
        Icon::Trash => view! { <HugeIcon i="delete-02" size=UNIT /> }.into_element(),
    }
}
