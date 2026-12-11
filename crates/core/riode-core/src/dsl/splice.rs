// Responsibility: The child-value seam — one child position accepting either an element tree or text the container owns.

use super::children::{flatten_segments, ChildSegment};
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
    note = "a child is an element (`IntoElement`), a `Vec` of them, or text: `String`, `&'static str`, \
            `Prop<String>`, a number or a `bool`, and any `Signal`/`Computed`/`Ctx` of a displayable \
            value"
)]
///
/// A value that is neither fails to compile, and the failure is this bound:
///
/// ```compile_fail,E0277
/// use riode_core::dsl::IntoSplice;
///
/// fn container_child(_child: impl IntoSplice) {}
/// container_child(std::time::Instant::now());
/// ```
///
/// The error *code* is what this pins, not the message: the text below is what a person
/// reads, and asserting it needs a UI-test harness (`trybuild`, `ui_test`) that this
/// workspace does not vendor — a bare `compile_fail` cannot tell one E0277 from another.
pub trait IntoSplice {
    /// Appends this value's elements to `out`, building any text through `run`.
    fn splice_into(self, out: &mut Vec<Element>, run: Run<'_>);
}

impl<T: IntoElement> IntoSplice for T {
    fn splice_into(self, out: &mut Vec<Element>, _run: Run<'_>) {
        out.push(self.into_element());
    }
}

/// A list of children is a child, and its *element* type need not be `Element`.
///
/// `<col>{rows}</col>` with `rows: Vec<GroupElement>` failed while the same `Vec` produced by the
/// macro compiled: the only impl was `Vec<Element>`, so a typed list had to be flattened by hand
/// (`rows.into_iter().map(|r| r.into_element()).collect::<Vec<_>>()`) before it could be spliced.
impl<T: IntoElement> IntoSplice for Vec<T> {
    fn splice_into(self, out: &mut Vec<Element>, _run: Run<'_>) {
        out.extend(self.into_iter().map(IntoElement::into_element));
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

impl_text_splice!(String, &'static str, Prop<String>);

/// A scalar is formatted here, not converted: `{count}` reads as text because the child slot
/// formats it, and no slot elsewhere has to accept `f32` as a `String` for that to work.
///
/// That separation is what keeps inference honest — a source that converts into two slot types makes
/// every untyped slot ambiguous, which is how `@hovered={true}` failed to compile when `bool` was both
/// `IntoProp<bool>` and `IntoProp<String>`.
macro_rules! impl_display_splice {
    ($($ty:ty),* $(,)?) => {
        $(
            impl IntoSplice for $ty {
                fn splice_into(self, out: &mut Vec<Element>, run: Run<'_>) {
                    out.push(run(Prop::Static(self.to_string())));
                }
            }
        )*
    };
}

impl_display_splice!(f32, i32, u32, usize, isize, bool);

/// A handle is a child when what it *reads* is displayable.
///
/// The rule has one shape: `{count}`, `{ready}` and `{12.5}` all become the container's run. Before
/// this, only `Signal<String>` and `Computed<String>` did — the literal half of each pair worked and
/// the handle half did not, so the failure landed on the form every counter in every app writes.
///
/// The value is formatted once per change through `map`, which is what keeps a `Signal<f32>` a
/// *reactive* run rather than a snapshot: the text updates when the number does.
impl<T: std::fmt::Display + Clone + 'static> IntoSplice for Signal<T> {
    fn splice_into(self, out: &mut Vec<Element>, run: Run<'_>) {
        out.push(run(self.map(|value| value.to_string()).into_prop()));
    }
}

/// A context read is a child when what it resolves to is displayable.
///
/// `{label}` with a `Ctx<String>` was the one handle the child slot refused: `Signal` and
/// `Computed` both spliced and the provider's read did not, so the value an app had just put in
/// context had to be copied into a signal before a run could show it. The read stays lazy — it
/// resolves through the ambient node, exactly as it does in a prop slot — and `map` is what turns
/// its `T` into the string the run carries.
impl<T: std::fmt::Display + Clone + 'static> IntoSplice for Ctx<T> {
    fn splice_into(self, out: &mut Vec<Element>, run: Run<'_>) {
        out.push(run(Prop::Context(self.map(|value| value.to_string()))));
    }
}

/// An optional child: `Some` splices, `None` splices nothing.
///
/// `{maybe_label}` with an `Option<String>` used to be rejected, so an optional run meant an `<if>`
/// and an `unwrap_or_default()` — the branch the option already carries, spelled twice. A `None`
/// that contributes no child is the same answer the branch gave, one level up.
impl<T: IntoSplice> IntoSplice for Option<T> {
    fn splice_into(self, out: &mut Vec<Element>, run: Run<'_>) {
        if let Some(value) = self {
            value.splice_into(out, run);
        }
    }
}

/// The same rule for a derived handle — `Computed<T>` for any displayable `T`.
impl<T: std::fmt::Display + Clone + 'static> IntoSplice for Computed<T> {
    fn splice_into(self, out: &mut Vec<Element>, run: Run<'_>) {
        out.push(run(self.map(|value| value.to_string()).into_prop()));
    }
}

/// A control-flow *segment* is a child list too.
///
/// `<if>`/`<match>`/`<for>` and their bare spellings lower to a `ChildSegment`, which is what a
/// container's own children take. A component's children do not go through that path — a component
/// takes `Vec<Element>` — so a control expression in the child position of a component's tag used to
/// fail the child bound with "`ChildSegment` cannot be a child". The segment is the child list it
/// already is; flattening it here is what makes a branch, an arm and a keyed row usable anywhere a
/// child is, with no second lowering.
///
/// It is evaluated where it is spliced, so a control child of a *component* is built with the
/// component's children rather than re-evaluated per frame — which is the same contract a `{expr}`
/// spliced as a child has, and the reason a live region belongs in a prop or in a container's own
/// child list.
impl IntoSplice for ChildSegment {
    fn splice_into(self, out: &mut Vec<Element>, _run: Run<'_>) {
        out.extend(flatten_segments(&[self]));
    }
}

/// A fixed-size array of children, so `child([a, b])` keeps working now that
/// [`GroupElement::child`](riode_primitives::group::GroupElement::child) takes this
/// trait rather than `IntoChildList`.
impl<T: IntoElement, const N: usize> IntoSplice for [T; N] {
    fn splice_into(self, out: &mut Vec<Element>, _run: Run<'_>) {
        out.extend(self.into_iter().map(IntoElement::into_element));
    }
}

/// A tuple of children: two to seven elements, no text.
///
/// The bound is `IntoElement`, not `IntoSplice`, on purpose — a tuple is a group of
/// boxes written inline (`children((header, body))`), and letting text into it would
/// mean deciding which of two containers owns the typography of a value that has no
/// container. `{a}` and `{b}` on their own still splice as text.
macro_rules! impl_tuple_splice {
    ($($T:ident),+) => {
        impl<$($T: IntoElement),+> IntoSplice for ($($T,)+) {
            #[allow(non_snake_case)]
            fn splice_into(self, out: &mut Vec<Element>, _run: Run<'_>) {
                let ($($T,)+) = self;
                $(out.push($T.into_element());)+
            }
        }
    };
}

impl_tuple_splice!(A, B);
impl_tuple_splice!(A, B, C);
impl_tuple_splice!(A, B, C, D);
impl_tuple_splice!(A, B, C, D, E);
impl_tuple_splice!(A, B, C, D, E, F);
impl_tuple_splice!(A, B, C, D, E, F, G);

/// Flattens one child value into elements, routing its text through `run`.
pub fn view_child(expr: impl IntoSplice, run: Run<'_>) -> Vec<Element> {
    let mut out = Vec::new();
    expr.splice_into(&mut out, run);
    out
}
