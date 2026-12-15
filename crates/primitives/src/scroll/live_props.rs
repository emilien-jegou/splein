// Responsibility: The identity door for each word of the scroll vocabulary, so a literal and a
// signal reach one prop slot.

//! The static half of the pair, for the three values a viewport's props take whole.
//!
//! The live half needs nothing here. `Signal<T>` and `Computed<T>` are `Fn() -> T`, which the blanket
//! `IntoProp<T> for F: Fn() -> T` in [`riode_core::reactive::prop`] already covers, and `Prop<T>` has
//! its own identity door beside it — so the only spelling missing was the literal, the one a
//! literal-prop macro passes: `scrollbar="overlay"` resolves to a `ScrollerStyle` value and hands it
//! to a setter that now takes `impl IntoProp<ScrollerStyle>`.
//!
//! It lives here rather than in core because the three types are this crate's own: an identity door
//! and its type belong in the same crate, or the impl cannot be written at all.

use super::{ScrollSnap, ScrollerStyle, TrackClick};
use riode_core::reactive::prop::{IntoProp, Prop};

macro_rules! identity_door {
    ($($ty:ty),* $(,)?) => {
        $(
            impl IntoProp<$ty> for $ty {
                fn into_prop(self) -> Prop<$ty> {
                    Prop::Static(self)
                }
            }
        )*
    };
}

identity_door!(ScrollerStyle, ScrollSnap, TrackClick);
