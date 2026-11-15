// Responsibility: Standard IntoElement implementations for strings, primitives, and reactive sources.

use crate::dsl::element::{Element, IntoElement};

impl IntoElement for String {
    fn into_element(self) -> Element { crate::dsl::leaf_def::plain_text(self) }
}

impl IntoElement for &'static str {
    fn into_element(self) -> Element { crate::dsl::leaf_def::plain_text(self) }
}

impl IntoElement for crate::reactive::Signal<String> {
    fn into_element(self) -> Element { crate::dsl::leaf_def::plain_text(self) }
}

impl IntoElement for crate::reactive::Computed<String> {
    fn into_element(self) -> Element { crate::dsl::leaf_def::plain_text(self) }
}

impl<F: Fn() -> String + 'static> IntoElement for F {
    fn into_element(self) -> Element { crate::dsl::leaf_def::plain_text(self) }
}

impl IntoElement for crate::reactive::Prop<String> {
    fn into_element(self) -> Element { crate::dsl::leaf_def::plain_text(self) }
}

macro_rules! impl_display_element {
    ($($t:ty),*) => {
        $(impl IntoElement for $t {
            fn into_element(self) -> Element { crate::dsl::leaf_def::plain_text(self.to_string()) }
        })*
    };
}

impl_display_element!(f32, i32, u32, usize, isize, bool);
