// Single responsibility: Generic dynamic property abstraction supporting values, signals, and computations.

use crate::foundation::BlendMode;
use crate::foundation::Color;
use crate::foundation::Mask;
use crate::scene::glyph_shadow::GlyphShadow;
use crate::reactive::computed::Computed;
use crate::reactive::context::Ctx;
use crate::reactive::signal::Signal;
use std::rc::Rc;

/// A reactive-capable component prop: a static value or a live binding.
///
/// `Prop<String>` accepts a literal, `String`, `Signal<String>`, `Computed<String>`,
/// a `move || …` closure, or a `Ctx<T>` context read — anything implementing
/// [`IntoPropValue`]. `Option<Prop<T>>` means omissible; `Prop<Option<T>>` means
/// dynamically absent/present.
///
/// # The prop policy
///
/// One rule, applied everywhere a component takes a prop:
///
/// - **`T`** (plain) — a one-shot constructor value, reconciled per build.
/// - **`Prop<T>`** — a lazily-evaluated binding the component re-reads where
///   liveness matters (property positions that call `.evaluate()`).
///
/// Prefer plain `T` unless the prop genuinely needs to track a signal; mixed
/// signatures are fine *with the rule visible*.
#[derive(Clone)]
pub enum Prop<T> {
    Static(T),
    Dynamic(Rc<dyn Fn() -> T>),
    /// A lazily-resolved context read (see `reactive::context`). Resolves
    /// against the retained ancestor chain during node evaluation — never
    /// eagerly, because component bodies have no node yet.
    Context(Ctx<T>),
}

impl<T: Clone + 'static> Prop<T> {
    /// Evaluates the property value.
    ///
    /// A `Context` read resolves through the ambient evaluation node (set by
    /// reconcile, scheduler rebuilds, and handler dispatch); outside node
    /// evaluation it panics loudly rather than returning a stale guess.
    pub fn evaluate(&self) -> T {
        match self {
            Prop::Static(val) => val.clone(),
            Prop::Dynamic(f) => f(),
            Prop::Context(m) => m.resolve(),
        }
    }

    /// Reads the value without subscribing to what it reads.
    ///
    /// The twin of [`Prop::evaluate`]: a reader that must not become a dependent uses this — a
    /// devtools panel, a test assertion, a comparison that should not re-run when the value changes.
    pub fn peek(&self) -> T {
        crate::reactive::runtime::untracked(|| self.evaluate())
    }

    /// This value while `condition` holds, the value it would have been otherwise.
    ///
    /// The whole of conditional props: `if @hovered { w=320 }` is one of these composed from the
    /// binding that was there and the one the arm states, so there is no second prop system, no
    /// `_when` setter and no schema flag deciding which props may be conditional.
    pub fn when<C: Fn() -> bool + 'static>(self, condition: C, then: impl IntoProp<T>) -> Self
    where
        T: Clone + 'static,
    {
        let then = then.into_prop();
        let base = self;
        Prop::Dynamic(Rc::new(move || {
            if condition() {
                then.evaluate()
            } else {
                base.evaluate()
            }
        }))
    }

    /// Whether this property encapsulates a reactive computation closure.
    ///
    /// Context reads count as dynamic: they subscribe (via the provider
    /// signal read under the observer) and must schedule like any binding.
    #[inline(always)]
    pub fn is_dynamic(&self) -> bool {
        matches!(self, Prop::Dynamic(_) | Prop::Context(_))
    }

    /// Maps the value through `f`, keeping the prop's kind: a static value
    /// maps eagerly, a dynamic binding re-evaluates through `f`, a context
    /// read appends the mapping to its op chain.
    pub fn map<U: 'static>(self, f: impl Fn(T) -> U + 'static) -> Prop<U> {
        match self {
            Prop::Static(v) => Prop::Static(f(v)),
            Prop::Dynamic(g) => Prop::Dynamic(Rc::new(move || f(g()))),
            Prop::Context(m) => Prop::Context(m.map(f)),
        }
    }

    /// Extracts a clone of the dynamic closure handle, if dynamic.
    ///
    /// Context markers resolve through a fresh closure capturing the marker:
    /// re-resolution on every call is what keeps scheduler rebuilds tracking
    /// provider updates.
    #[inline(always)]
    pub fn dynamic_closure(&self) -> Option<Rc<dyn Fn() -> T>> {
        match self {
            Prop::Dynamic(f) => Some(Rc::clone(f)),
            Prop::Context(m) => Some(m.resolving_closure()),
            Prop::Static(_) => None,
        }
    }
}

/// Constructs a dynamic property from a computation closure.
pub fn computed<T, F: Fn() -> T + 'static>(f: F) -> Prop<T> {
    Prop::Dynamic(Rc::new(f))
}

/// Default used when a `#[prop(default)]` prop is omitted from RSX.
///
/// Deliberately *not* `std::default::Default`: inferred defaults lie
/// (`bool::default()` is `false`, wrong for `visible`). Types opt in
/// explicitly; `Option<T>` defaults to `None`.
pub trait PropDefault {
    fn prop_default() -> Self;
}

impl<T> PropDefault for Option<T> {
    fn prop_default() -> Self {
        None
    }
}

/// Conversion into a reactive prop value.
///
/// Like [`IntoProp`] but named for the component-props use case: setters on
/// generated `*Props` builders take `impl IntoPropValue<T>` so literals,
/// signals, derivations, and closures all satisfy one bound.
pub trait IntoPropValue<T> {
    fn into_prop_value(self) -> Prop<T>;
}

impl<T: Clone + 'static> IntoPropValue<T> for Prop<T> {
    fn into_prop_value(self) -> Prop<T> {
        self
    }
}

impl IntoPropValue<String> for &'static str {
    fn into_prop_value(self) -> Prop<String> {
        Prop::Static(self.to_string())
    }
}

impl IntoPropValue<String> for String {
    fn into_prop_value(self) -> Prop<String> {
        Prop::Static(self)
    }
}

impl IntoPropValue<f32> for f32 {
    fn into_prop_value(self) -> Prop<f32> {
        Prop::Static(self)
    }
}

macro_rules! impl_integer_f32_prop_value {
    ($($number:ty),* $(,)?) => {
        $(
            impl IntoPropValue<f32> for $number {
                fn into_prop_value(self) -> Prop<f32> {
                    Prop::Static(self as f32)
                }
            }
        )*
    };
}

impl_integer_f32_prop_value!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize);

impl IntoPropValue<bool> for bool {
    fn into_prop_value(self) -> Prop<bool> {
        Prop::Static(self)
    }
}

impl IntoPropValue<()> for () {
    fn into_prop_value(self) -> Prop<()> {
        Prop::Static(self)
    }
}

impl IntoPropValue<Color> for Color {
    fn into_prop_value(self) -> Prop<Color> {
        Prop::Static(self)
    }
}

impl IntoPropValue<Color> for u32 {
    fn into_prop_value(self) -> Prop<Color> {
        Prop::Static(Color::from(self))
    }
}

impl IntoPropValue<Color> for i32 {
    fn into_prop_value(self) -> Prop<Color> {
        Prop::Static(Color::from(self))
    }
}

impl IntoPropValue<BlendMode> for BlendMode {
    fn into_prop_value(self) -> Prop<BlendMode> {
        Prop::Static(self)
    }
}

impl IntoPropValue<Mask> for Mask {
    fn into_prop_value(self) -> Prop<Mask> {
        Prop::Static(self)
    }
}

impl IntoPropValue<GlyphShadow> for GlyphShadow {
    fn into_prop_value(self) -> Prop<GlyphShadow> {
        Prop::Static(self)
    }
}

/// Tuple args, expanded element-wise into the prop's constructor.
impl<A, B, C, D, E, IA, IB, IC, ID, IE> IntoPropValue<(A, B, C, D, E)> for (IA, IB, IC, ID, IE)
where
    A: Clone + 'static,
    B: Clone + 'static,
    C: Clone + 'static,
    D: Clone + 'static,
    E: Clone + 'static,
    IA: IntoPropValue<A>,
    IB: IntoPropValue<B>,
    IC: IntoPropValue<C>,
    ID: IntoPropValue<D>,
    IE: IntoPropValue<E>,
{
    fn into_prop_value(self) -> Prop<(A, B, C, D, E)> {
        let (a, b, c, d, e) = self;
        let a = a.into_prop_value();
        let b = b.into_prop_value();
        let c = c.into_prop_value();
        let d = d.into_prop_value();
        let e = e.into_prop_value();
        match (a, b, c, d, e) {
            (
                Prop::Static(a),
                Prop::Static(b),
                Prop::Static(c),
                Prop::Static(d),
                Prop::Static(e),
            ) => Prop::Static((a, b, c, d, e)),
            (a, b, c, d, e) => Prop::Dynamic(Rc::new(move || {
                (a.evaluate(), b.evaluate(), c.evaluate(), d.evaluate(), e.evaluate())
            })),
        }
    }
}

impl<T: Clone + 'static> IntoPropValue<T> for Signal<T> {
    fn into_prop_value(self) -> Prop<T> {
        Prop::Dynamic(Rc::new(move || self.get()))
    }
}

impl<T: Clone + 'static> IntoPropValue<T> for Computed<T> {
    fn into_prop_value(self) -> Prop<T> {
        Prop::Dynamic(Rc::new(move || self.get()))
    }
}

impl<T: Clone + 'static> IntoPropValue<T> for Ctx<T> {
    fn into_prop_value(self) -> Prop<T> {
        Prop::Context(self)
    }
}

/// A context read is a prop: a component argument typed `Prop<T>` accepts
/// `CONTEXT.get()` directly, and resolves it against the nearest enclosing
/// provider when the prop is evaluated — never in the caller's body, which has
/// no node yet.
impl<T: Clone + 'static> From<Ctx<T>> for Prop<T> {
    fn from(ctx: Ctx<T>) -> Self {
        Prop::Context(ctx)
    }
}

impl<T: Clone + 'static> IntoPropValue<Option<T>> for Option<T> {
    fn into_prop_value(self) -> Prop<Option<T>> {
        Prop::Static(self)
    }
}

impl<T: Clone + 'static, F: Fn() -> T + 'static> IntoPropValue<T> for F {
    fn into_prop_value(self) -> Prop<T> {
        Prop::Dynamic(Rc::new(self))
    }
}

impl<A, B, IA, IB> IntoPropValue<(A, B)> for (IA, IB)
where
    A: Clone + 'static,
    B: Clone + 'static,
    IA: IntoPropValue<A>,
    IB: IntoPropValue<B>,
{
    fn into_prop_value(self) -> Prop<(A, B)> {
        let (a, b) = self;
        let a = a.into_prop_value();
        let b = b.into_prop_value();
        match (a, b) {
            (Prop::Static(a), Prop::Static(b)) => Prop::Static((a, b)),
            (a, b) => Prop::Dynamic(Rc::new(move || (a.evaluate(), b.evaluate()))),
        }
    }
}

impl<A, B, C, IA, IB, IC> IntoPropValue<(A, B, C)> for (IA, IB, IC)
where
    A: Clone + 'static,
    B: Clone + 'static,
    C: Clone + 'static,
    IA: IntoPropValue<A>,
    IB: IntoPropValue<B>,
    IC: IntoPropValue<C>,
{
    fn into_prop_value(self) -> Prop<(A, B, C)> {
        let (a, b, c) = self;
        let a = a.into_prop_value();
        let b = b.into_prop_value();
        let c = c.into_prop_value();
        match (a, b, c) {
            (Prop::Static(a), Prop::Static(b), Prop::Static(c)) => Prop::Static((a, b, c)),
            (a, b, c) => Prop::Dynamic(Rc::new(move || (a.evaluate(), b.evaluate(), c.evaluate()))),
        }
    }
}

impl<A, B, C, D, IA, IB, IC, ID> IntoPropValue<(A, B, C, D)> for (IA, IB, IC, ID)
where
    A: Clone + 'static,
    B: Clone + 'static,
    C: Clone + 'static,
    D: Clone + 'static,
    IA: IntoPropValue<A>,
    IB: IntoPropValue<B>,
    IC: IntoPropValue<C>,
    ID: IntoPropValue<D>,
{
    fn into_prop_value(self) -> Prop<(A, B, C, D)> {
        let (a, b, c, d) = self;
        let a = a.into_prop_value();
        let b = b.into_prop_value();
        let c = c.into_prop_value();
        let d = d.into_prop_value();
        match (a, b, c, d) {
            (Prop::Static(a), Prop::Static(b), Prop::Static(c), Prop::Static(d)) => {
                Prop::Static((a, b, c, d))
            }
            (a, b, c, d) => Prop::Dynamic(Rc::new(move || {
                (a.evaluate(), b.evaluate(), c.evaluate(), d.evaluate())
            })),
        }
    }
}

/// Conversion trait into a generic dynamic property.
pub trait IntoProp<T> {
    /// Converts `self` into a `Prop<T>`.
    fn into_prop(self) -> Prop<T>;
}

impl<T> IntoProp<T> for Prop<T> {
    fn into_prop(self) -> Prop<T> {
        self
    }
}

/// The identity conversions: the literal already has the prop's type.
macro_rules! impl_identity_prop {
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

impl_identity_prop!(bool, f32);

/// Integer literals into an `f32` prop: the cast is the whole conversion.
macro_rules! impl_integer_f32_prop {
    ($($number:ty),* $(,)?) => {
        $(
            impl IntoProp<f32> for $number {
                fn into_prop(self) -> Prop<f32> {
                    Prop::Static(self as f32)
                }
            }
        )*
    };
}

impl_integer_f32_prop!(i32, u32);

/// Numbers and bools convert for the content element's string prop — the child slot, where
/// `{count}` and `label=true` are spliced and the caller wrote no type.
///
/// Deliberately **not** `IntoPropValue<String>`: that trait is what a slot takes when the slot's type
/// is already known (`expose`, a conditional's compared value), and a scalar that answers two
/// questions at once makes the question unanswerable. `bool` was `IntoPropValue<bool>` and
/// `IntoPropValue<String>`, so `<g @hovered={true} if @hovered { … } />` failed with "type
/// annotations needed" — the one spelling an author reaches for first. A scalar that genuinely
/// belongs in a string slot says so: `label={format!("{n}")}`.
macro_rules! impl_display_prop {
    ($($t:ty),*) => {
        $(
            impl IntoProp<String> for $t {
                fn into_prop(self) -> Prop<String> {
                    Prop::Static(self.to_string())
                }
            }
        )*
    };
}

impl_display_prop!(f32, i32, u32, usize, isize, bool);

/// Integer literals into integer props (`count=7` on a `Prop<usize>`): an
/// unsuffixed literal defaults to `i32`, and `IntoPropValue` is a *local* trait
/// so the cast is legal here (unlike `From<i32> for usize`, which the orphan
/// rule forbids). Mirrors `impl_num_prop!`'s i32/u32 sources.
/// A literal whose value already fits the destination: `From` is the proof, so there is no
/// range to check and no cast to misplace.
macro_rules! impl_widening_int_prop_value {
    ($($src:ty => $($dst:ty),*);* $(;)?) => {
        $(
            $(
                impl IntoPropValue<$dst> for $src {
                    fn into_prop_value(self) -> Prop<$dst> {
                        Prop::Static(<$dst>::from(self))
                    }
                }
            )*
        )*
    };
}

/// A signed literal that may not fit: an out-of-range value saturates at the end it ran past,
/// where `as` wrapped — `count=-1` on a `Prop<u8>` was 255.
macro_rules! impl_signed_int_prop_value {
    ($($src:ty => $($dst:ty),*);* $(;)?) => {
        $(
            $(
                impl IntoPropValue<$dst> for $src {
                    fn into_prop_value(self) -> Prop<$dst> {
                        Prop::Static(<$dst>::try_from(self).unwrap_or_else(|_| {
                            if self < 0 {
                                <$dst>::MIN
                            } else {
                                <$dst>::MAX
                            }
                        }))
                    }
                }
            )*
        )*
    };
}

/// An unsigned literal that may not fit: it can only run past the top, so that is the end it
/// saturates at.
macro_rules! impl_unsigned_int_prop_value {
    ($($src:ty => $($dst:ty),*);* $(;)?) => {
        $(
            $(
                impl IntoPropValue<$dst> for $src {
                    fn into_prop_value(self) -> Prop<$dst> {
                        Prop::Static(<$dst>::try_from(self).unwrap_or(<$dst>::MAX))
                    }
                }
            )*
        )*
    };
}

impl_widening_int_prop_value! {
    i32 => i64, i128;
    u32 => u64, u128, i64, i128;
}

impl_signed_int_prop_value! {
    i32 => u8, u16, u32, u64, u128, usize, i8, i16, isize;
}

impl_unsigned_int_prop_value! {
    u32 => u8, u16, i8, i16, i32, usize, isize;
}

macro_rules! impl_identity_int_prop_value {
    ($($number:ty),* $(,)?) => {
        $(
            impl IntoPropValue<$number> for $number {
                fn into_prop_value(self) -> Prop<$number> {
                    Prop::Static(self)
                }
            }
        )*
    };
}

impl_identity_int_prop_value!(u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);

impl IntoProp<i32> for i32 {
    fn into_prop(self) -> Prop<i32> {
        Prop::Static(self)
    }
}

/// A value into the prop it already is: `Prop::from(100.0)`, `Prop::from("hi")`.
///
/// Concrete impls, not a blanket `impl<T> From<T> for Prop<T>` — a blanket would swallow
/// `Ctx<T>` (which must land on `Prop::Context`, so that a context read resolves at evaluation
/// rather than freezing) and the two impls would overlap. The scalar list is the one the slot macros
/// already keep, so a new scalar joins one place.
macro_rules! impl_from_scalar_prop {
    ($($t:ty),* $(,)?) => {
        $(
            impl From<$t> for Prop<$t> {
                fn from(value: $t) -> Self {
                    Prop::Static(value)
                }
            }
        )*
    };
}

impl_from_scalar_prop!(f32, i32, u32, usize, isize, bool, String, &'static str);

impl IntoProp<String> for String {
    fn into_prop(self) -> Prop<String> {
        Prop::Static(self)
    }
}

impl IntoProp<String> for &'static str {
    fn into_prop(self) -> Prop<String> {
        Prop::Static(self.to_string())
    }
}

impl<T: Clone + 'static> IntoProp<T> for Signal<T> {
    fn into_prop(self) -> Prop<T> {
        Prop::Dynamic(Rc::new(move || self.get()))
    }
}

impl<T: Clone + 'static> IntoProp<T> for Computed<T> {
    fn into_prop(self) -> Prop<T> {
        Prop::Dynamic(Rc::new(move || self.get()))
    }
}

impl<T: Clone + 'static> IntoProp<T> for Ctx<T> {
    fn into_prop(self) -> Prop<T> {
        Prop::Context(self)
    }
}

impl<T: 'static, F: Fn() -> T + 'static> IntoProp<T> for F {
    fn into_prop(self) -> Prop<T> {
        Prop::Dynamic(Rc::new(self))
    }
}

#[cfg(test)]
mod into_prop_value_tests {
    use super::{IntoPropValue, Prop};
    use crate::foundation::{BlendMode, Color};

    #[test]
    fn color_and_blend_constructor_arguments_become_static_props() {
        let from_u32 = <u32 as IntoPropValue<Color>>::into_prop_value(0x336699);
        let from_i32 = <i32 as IntoPropValue<Color>>::into_prop_value(0x336699);
        let color = Color::from(0x336699);
        let direct = <Color as IntoPropValue<Color>>::into_prop_value(color);
        let blend = <BlendMode as IntoPropValue<BlendMode>>::into_prop_value(BlendMode::Screen);

        assert!(matches!(from_u32, Prop::Static(value) if value == color));
        assert!(matches!(from_i32, Prop::Static(value) if value == color));
        assert!(matches!(direct, Prop::Static(value) if value == color));
        assert!(matches!(blend, Prop::Static(BlendMode::Screen)));
    }
}
