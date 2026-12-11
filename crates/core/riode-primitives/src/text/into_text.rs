// Responsibility: The conversion a text leaf's content slot takes — anything a run can read.

//! `<text>` used to take exactly `String`, while the container's `IntoSplice` already accepted
//! numbers, `bool`, `Option`, `Prop<String>` and `Signal<T: Display>`. Nine documentation pages wrote
//! a signal or an `Option` and got "expected `String`" — an error that pushes the reader back toward
//! the `<text>` wrapper the anonymous passthrough exists to remove.
//!
//! One trait, explicit impls, and no blanket over `Display`: a blanket would collide with the
//! `Option<T>` and handle impls, and the compiler cannot see that `Option` is not `Display`. The
//! scalar list is the one the slot macros already keep, so a new scalar joins one place.

use std::fmt::Display;
use std::rc::Rc;

use riode_core::reactive::prop::Prop;
use riode_core::reactive::{Computed, Signal};

/// What a text leaf can hold: a value, a handle, or an expression that produces one.
pub trait IntoText {
    /// The content, as the prop the leaf stores and re-reads.
    fn into_text(self) -> Prop<String>;
}

impl IntoText for Prop<String> {
    fn into_text(self) -> Prop<String> {
        self
    }
}

impl IntoText for String {
    fn into_text(self) -> Prop<String> {
        Prop::Static(self)
    }
}

impl IntoText for &'static str {
    fn into_text(self) -> Prop<String> {
        Prop::Static(self.to_string())
    }
}

impl IntoText for &String {
    fn into_text(self) -> Prop<String> {
        Prop::Static(self.clone())
    }
}

/// A scalar is its own text: `{count}`, `{ratio}`, `{ready}`.
macro_rules! impl_display_text {
    ($($t:ty),* $(,)?) => {
        $(
            impl IntoText for $t {
                fn into_text(self) -> Prop<String> {
                    Prop::Static(self.to_string())
                }
            }
        )*
    };
}

impl_display_text!(f32, f64, i32, i64, u32, u64, usize, isize, bool, char);

/// `None` is an empty run, not a missing child: a text leaf always exists, it just says nothing.
impl<T: IntoText> IntoText for Option<T> {
    fn into_text(self) -> Prop<String> {
        match self {
            Some(value) => value.into_text(),
            None => Prop::Static(String::new()),
        }
    }
}

/// A handle, read where the leaf re-reads it — so the run follows the value.
impl<T: Display + Clone + 'static> IntoText for Signal<T> {
    fn into_text(self) -> Prop<String> {
        Prop::Dynamic(Rc::new(move || self.get().to_string()))
    }
}

impl<T: Display + Clone + 'static> IntoText for Computed<T> {
    fn into_text(self) -> Prop<String> {
        Prop::Dynamic(Rc::new(move || self.get().to_string()))
    }
}

/// An expression in braces, formatted where the leaf reads it.
impl<T: Display + 'static, F: Fn() -> T + 'static> IntoText for F {
    fn into_text(self) -> Prop<String> {
        Prop::Dynamic(Rc::new(move || self().to_string()))
    }
}
