// Responsibility: The child-value seam — one child position accepting either an element tree or text the container owns.

use super::imports::*;

/// Builds one text run for the container that owns the child.
///
/// The container, not the value, decides how text looks: a `<col text:fs=12>` hands
/// a factory that stamps its own typography, a component hands the unstyled one. That
/// is why the run is an argument and not something a `String` could build on its own —
/// typography belongs to the box that declared it.
pub type Run<'a> = &'a mut dyn FnMut(Prop<String>) -> Element;

/// What may sit in a child position.
///
/// A child is either an element tree or text, and only the *type* knows which —
/// `<col>{value}</col>` is one spelling for both. This trait is that decision, made
/// once, so a container never reads its children twice looking for strings, and so
/// `{message}` needs no annotation to become a run.
///
/// It lives in this crate on purpose: text impls and the blanket element impl
/// cannot coexist anywhere downstream — a foreign `String` impl beside
/// `impl<T: IntoElement>` is a coherence conflict there (E0119, "upstream crates may
/// add a new impl of trait `IntoElement` for type `String`"), while here
/// `IntoElement` is local and the two are provably disjoint.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be a child",
    label = "neither an element nor text",
    note = "a child is an element (`IntoElement`), a `Vec<Element>`, or text: `String`, `&'static str`, \
            `Prop<String>`, `Signal<String>`, `Computed<String>`, a number or a `bool`"
)]
pub trait IntoSplice {
    /// Appends this value's elements to `out`, building any text through `run`.
    fn splice_into(self, out: &mut Vec<Element>, run: Run<'_>);
}

impl<T: IntoElement> IntoSplice for T {
    fn splice_into(self, out: &mut Vec<Element>, _run: Run<'_>) {
        out.push(self.into_element());
    }
}

impl IntoSplice for Vec<Element> {
    fn splice_into(self, out: &mut Vec<Element>, _run: Run<'_>) {
        out.extend(self);
    }
}

/// Text values own no typography, so they all do the one thing they can: hand the
/// string to the container's `run` and let it build the leaves.
///
/// The list is explicit rather than `impl<T: IntoProp<String>>` because that blanket
/// would collide with the element blanket above — two local traits, no way to prove a
/// future type implements only one.
macro_rules! impl_text_splice {
    ($($ty:ty),* $(,)?) => {
        $(
            impl IntoSplice for $ty {
                fn splice_into(self, out: &mut Vec<Element>, run: Run<'_>) {
                    out.push(run(self.into_prop()));
                }
            }
        )*
    };
}

impl_text_splice!(
    String,
    &'static str,
    Prop<String>,
    Signal<String>,
    Computed<String>,
    // The same displayed set `IntoProp<String>` already accepts, so `{count}` and
    // `{ready}` read as text in a child position exactly as they do in an attribute.
    f32,
    i32,
    u32,
    usize,
    isize,
    bool,
);

/// Flattens one child value into elements, routing its text through `run`.
pub fn view_child(expr: impl IntoSplice, run: Run<'_>) -> Vec<Element> {
    let mut out = Vec::new();
    expr.splice_into(&mut out, run);
    out
}
