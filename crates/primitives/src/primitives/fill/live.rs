// Responsibility: Lists the paint conversions that have live twins, so `fill={ink}` and
// `fill={ink_signal}` are one spelling.

use riode_core::foundation::Color;

use super::{Gradient, Paint};
// The static doors are in this module and in `gradient.rs`; the live ones are generated from them.
// A pair with no entry here is a colour that paints once and never follows.
//
// Only pairs whose *slot* is a type of this crate can appear: the generated impl is
// `impl IntoProp<Slot> for Signal<Source>`, and the orphan rule needs an uncovered local type in it,
// which here can only be `Paint`. A live twin for the `Chain` slot — `fill={fill_signal}` where the
// signal carries a `Fill` or a `Gradient` — has none: `Chain` is core's and `Signal<Fill>`'s only
// local type is covered by `Signal`. That spelling therefore has no live door, and adding one means
// either a core-side slot or a local wrapper; `Signal<Paint>` reaches the same slots today.
riode_core::impl_live_prop! {
    u32 => Paint,
    Color => Paint,
    Gradient => Paint,
    &'static str => Paint,
    String => Paint,
}
