// Responsibility: The `<Icon>` component — one Hugeicons mark, named by its build-time shorthand.

//! ```ignore
//! use riode_icons_hugeicons::Icon;
//!
//! view! {
//!     <Icon i="minus-sign" size=20.0 tint=ink />
//!     <Icon i="delete-02" tint=0xE5484D />
//! }
//! ```
//!
//! # The name is checked while compiling
//!
//! `i="minus-sign"` is not a string the component looks up at run time: the shorthand resolves the
//! icon in the set **during expansion**, reads the file, and hands the document to the `<svg>` element.
//! A typo is therefore a compile error with the nearest names in it —
//!
//! ```text
//! error: `mniuss` is not an icon in this set
//!   help: did you mean `minus-sign`, `minus-sign-circle`, `minus-sign-square`, `minus-plus-01`?
//! ```
//!
//! — instead of a blank box discovered on screen. The names are the set's file stems: kebab-case, no
//! `.svg`. 4 497 of them ship, from Hugeicons' free set (`@hugeicons/static` 0.1.5, MIT).
//!
//! # What is drawn
//!
//! The vendor's document, unchanged but for its ink: Hugeicons states `#141B34` on `stroke`, and its
//! own component data states `currentColor` for the same icon, so that one value is what the
//! shorthand writes — which is what lets `tint` reach a mark at all. Geometry, widths, caps and joins
//! are the file's, and the element draws them as curves at whatever box it is given.
//!
//! # The box
//!
//! `size` is the square the mark is drawn in, `24.0` by default — the set's own grid, so one unit is
//! one point and the 1.5 stroke lands where the designer put it. Any other size scales the geometry
//! and the pen together, so the mark stays the same drawing.

mod icon;

pub use icon::{Icon, IconProps};

/// The shorthand: an icon name, resolved and validated while compiling.
///
/// Re-exported from the macro crate because it is the door both spellings go through — the component's
/// `i` argument names it as its grammar, and a caller can hold the markup directly:
/// `let mark = icon!("minus-sign");`.
pub use riode_icons_hugeicons_macros::icon;

// A tag is lowered through two names — its props record and its attribute dispatch — so `<Icon>` needs
// `IconProps` and `Icon_attr` in scope, and nothing else:
//
//     use riode_icons_hugeicons::{IconProps, Icon_attr};
//
// `Icon_attr` is `#[macro_export]`ed by the component and therefore sits at this crate's root, and it
// cannot be re-exported from a module of this crate (a `macro_export` macro may not be named by an
// absolute path inside the crate that defines it), which is why the pair is documented rather than
// gathered into a prelude. `use riode_icons_hugeicons::*;` brings both in.
