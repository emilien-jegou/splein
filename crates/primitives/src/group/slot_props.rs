// Responsibility: The placement surface a component opts into — where its root box sits in the
// parent's tracks, and how it places itself inside the space it is given.

//! A component's own props say what it *is*; where it lands is the parent's business — except for the
//! five props here, which are the item's. They are a record rather than an automatic passthrough:
//! `span=(3, 1)` on a `<Text>` would have to mean something, and the only honest answer is that a
//! component decides whether placement is part of its API.
//!
//! The door is the one a paint record already uses (`#[prop(expand)]`), so nothing new is generated:
//!
//! ```ignore
//! #[component]
//! fn Header(#[prop(expand)] placement: SlotProps) -> impl IntoElement {
//!     view! { <g {..placement}><Title /></g> }
//! }
//!
//! <row cols=3><Header span=(3, 1) /></row>
//! ```
//!
//! Every field is `#[prop(set)]`, so the record applies through the builder's own setters and a
//! compensation never drifts from the spelling a `<g>` would take. `span` and `at` are positional
//! props in groups: their meaning lives in their parentheses (`(2, 1)`, `(0, _)`), which is why the
//! view's lowering reads them through the pair grammar rather than as an expression.

use riode_core::foundation::{Alignment, At, Span};
use riode_core::reactive::prop::Prop;
use riode_primitives_macros::Props;

/// Where a component's root box sits in its parent's tracks — `span`, `at`, and the two per-item
/// alignments with their `self-place` shorthand.
#[derive(Clone, Props)]
pub struct SlotProps {
    /// How many of the parent's tracks the root covers, physically — `span=(2, 1)` is two columns
    /// and one row whichever way the parent flows.
    ///
    /// Held as a `Prop` because that is the shape a gathered record stores; the value is a
    /// coordinate, so the setter reads it once and writes the slot.
    #[prop(set)]
    pub span: Option<Prop<Span>>,
    /// The cell the root starts at — `at=(0, 1)`, or `at=(0, _)` to pin one axis and let placement
    /// choose the other.
    #[prop(set)]
    pub at: Option<Prop<At>>,
    /// The root's own cross-axis alignment, over the parent's `items=`.
    #[prop(set)]
    pub self_align: Option<Prop<Alignment>>,
    /// The root's own main-axis placement inside the share it is given.
    #[prop(set)]
    pub self_justify: Option<Prop<Alignment>>,
    /// Both per-item axes in one word — the shorthand that loses to whichever axis prop is written
    /// beside it.
    #[prop(set)]
    pub self_place: Option<Prop<Alignment>>,
}
