// Single responsibility: Generic dynamic property abstraction supporting values, signals, and computations.

use crate::foundation::BlendMode;
use crate::foundation::Color;
use crate::foundation::Mask;
use crate::reactive::context::Ctx;
use crate::scene::glyph_shadow::GlyphShadow;
use std::rc::Rc;

/// A reactive-capable component prop: a static value or a live binding.
///
/// `Prop<String>` accepts a literal, `String`, `Signal<String>`, `Computed<String>`,
/// a `move || …` closure, or a `Ctx<T>` context read — anything implementing
/// [`IntoProp`]. `Option<Prop<T>>` means omissible; `Prop<Option<T>>` means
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

    /// Two props as one value, folded through `merge` wherever this is resolved.
    ///
    /// The composing twin of [`Prop::when`], for a slot an author writes in *parts*: padding, margin
    /// and gap are one field (`p=8 px=4`), so a live part has to compose with the parts around it
    /// instead of replacing them. `merge` is the field's own rule — `Padding::merged` is precedence by
    /// specificity, not `+` — which is why it is a parameter rather than an operator.
    ///
    /// Both static is static: `p=8 px=4` is a plain `Padding` at build time, not a closure per frame.
    pub fn combine<U: Clone + 'static>(
        self,
        other: Prop<U>,
        merge: impl Fn(T, U) -> T + 'static,
    ) -> Self {
        match (self, other) {
            (Prop::Static(base), Prop::Static(part)) => Prop::Static(merge(base, part)),
            (base, part) => Prop::Dynamic(Rc::new(move || merge(base.evaluate(), part.evaluate()))),
        }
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

    /// A property whose value is recomputed from `f` wherever it is resolved.
    ///
    /// The constructor for the `Dynamic` arm, named for the arm: a prop slot asks for a `Prop<T>`,
    /// and this is how one is built from a closure. It used to be a free `computed(f)`, which read
    /// as the same word as the `Computed<T>` read handle — three things named `computed`, none of
    /// them the one a prop wanted.
    pub fn dynamic(f: impl Fn() -> T + 'static) -> Self {
        Prop::Dynamic(Rc::new(f))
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

/// A value whose own default is what a slot states when nothing was written.
///
/// The licence for [`Prop`]'s `Default`: a slot that has to hold a `Prop` from the first line
/// (`GroupElement::padding`, one rule its parts merge into) needs a starting value, and `T::default()`
/// is the one that states nothing — *provided the slot's merge treats the default as its identity*.
/// That is a property of the type, not of the slot, so it is declared here once per type instead of
/// being assumed at every field: a future `Prop<Something>` whose default is not its identity cannot
/// inherit the lie, because it will not compile.
pub trait PropIdentity: Default {}

impl PropIdentity for bool {}
impl PropIdentity for f32 {}
impl PropIdentity for i32 {}
impl PropIdentity for crate::foundation::Margin {}
impl PropIdentity for crate::foundation::Padding {}
impl PropIdentity for crate::foundation::Inset {}

/// "Nothing written" is the value's own default, stated. See [`PropIdentity`].
impl<T: PropIdentity> Default for Prop<T> {
    fn default() -> Self {
        Prop::Static(T::default())
    }
}

impl<T: Clone + 'static> IntoProp<T> for Prop<T> {
    fn into_prop(self) -> Prop<T> {
        self
    }
}

impl IntoProp<String> for &'static str {
    fn into_prop(self) -> Prop<String> {
        Prop::Static(self.to_string())
    }
}

impl IntoProp<String> for String {
    fn into_prop(self) -> Prop<String> {
        Prop::Static(self)
    }
}

macro_rules! impl_integer_f32_prop_value {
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

impl_integer_f32_prop_value!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize);

impl IntoProp<()> for () {
    fn into_prop(self) -> Prop<()> {
        Prop::Static(self)
    }
}

/// One side of a box, in whatever unit the author wrote: `pl="10%"`, `pl="2px"`, `pl=8`.
///
/// A number is points, because a computed value is — a device pixel and a share are spellings an
/// author writes, and each one says so in the string form, so the grammar builds an `Inset` and a
/// bare number needs no suffix.
macro_rules! impl_inset_prop_value {
    ($($ty:ty),* $(,)?) => {
        $(
            impl IntoProp<crate::foundation::Inset> for $ty {
                fn into_prop(self) -> Prop<crate::foundation::Inset> {
                    Prop::Static(crate::foundation::Inset::from(self as f32))
                }
            }
        )*
    };
}

impl IntoProp<crate::foundation::Inset> for f32 {
    fn into_prop(self) -> Prop<crate::foundation::Inset> {
        Prop::Static(crate::foundation::Inset::from(self))
    }
}

impl IntoProp<crate::foundation::Inset> for crate::foundation::Inset {
    fn into_prop(self) -> Prop<crate::foundation::Inset> {
        Prop::Static(self)
    }
}

impl_inset_prop_value!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize);

/// A distance reaching a `Length` slot.
///
/// [`IntoProp<Length>`](IntoProp) cannot cover a **closure**, and that gap is worth a trait of its
/// own: the blanket `impl<T, F: Fn() -> T> IntoProp<T> for F` keys the prop type to the closure's
/// *output*, so `move || x * 0.6` becomes a `Prop<f32>` and nothing can turn that into a
/// `Prop<Length>` — a second blanket over the same `F` would overlap the first.
///
/// This trait asks the other question — *what distance is this?* — so one blanket answers for every
/// callable whose output converts, `f32` and `Length` alike. It is why `fs={move || size() *
/// 0.6}`, `x={move || cursor.x}`, `gap_y={move || row_height()}` and `fs={size}` all reach the same
/// slot, which is the ergonomics the number-typed props had before they learned their unit.
///
/// A `Signal<f32>` and a `Computed<f32>` are covered by the closure door, because both are callable
/// — that is the same fact `IntoProp` rests on, used the other way round.
pub trait IntoLength {
    /// This value as the length slot it fills.
    fn into_length(self) -> Prop<crate::foundation::Length>;
}

impl IntoLength for crate::foundation::Length {
    fn into_length(self) -> Prop<crate::foundation::Length> {
        Prop::Static(self)
    }
}

impl IntoLength for Prop<crate::foundation::Length> {
    fn into_length(self) -> Prop<crate::foundation::Length> {
        self
    }
}

/// A prop that already produced a number is a distance in points.
impl IntoLength for Prop<f32> {
    fn into_length(self) -> Prop<crate::foundation::Length> {
        self.map(crate::foundation::Length::from)
    }
}

impl IntoLength for f32 {
    fn into_length(self) -> Prop<crate::foundation::Length> {
        Prop::Static(crate::foundation::Length::from(self))
    }
}

/// Every callable whose output is a distance: a closure, a `Signal`, a `Computed`.
impl<F, V> IntoLength for F
where
    F: Fn() -> V + 'static,
    V: Into<crate::foundation::Length> + 'static,
{
    fn into_length(self) -> Prop<crate::foundation::Length> {
        Prop::dynamic(move || self().into())
    }
}

/// A distance with its unit kept — `gap_x="2px"` today, and the spelling a bound or a radius takes
/// once the same door reaches them.
///
/// A number is points; a `px` is the grammar's, because it is a spelling an author writes and a
/// program cannot compute a device pixel.
macro_rules! impl_length_prop_value {
    ($($ty:ty),* $(,)?) => {
        $(
            impl IntoProp<crate::foundation::Length> for $ty {
                fn into_prop(self) -> Prop<crate::foundation::Length> {
                    Prop::Static(crate::foundation::Length::from(self as f32))
                }
            }
        )*
    };
}

impl IntoProp<crate::foundation::Length> for f32 {
    fn into_prop(self) -> Prop<crate::foundation::Length> {
        Prop::Static(crate::foundation::Length::from(self))
    }
}

impl IntoProp<crate::foundation::Length> for crate::foundation::Length {
    fn into_prop(self) -> Prop<crate::foundation::Length> {
        Prop::Static(self)
    }
}

/// A live distance stays live: `gap_x={gutter}` with a `Signal<f32>` keeps following it.
impl IntoProp<crate::foundation::Length> for crate::reactive::signal::Signal<f32> {
    fn into_prop(self) -> Prop<crate::foundation::Length> {
        Prop::dynamic(move || crate::foundation::Length::from(self()))
    }
}

/// A live `f32` prop is a distance in points, so a hole that already produced one (`text:fs={size}`,
/// where `size` is a `Prop<f32>` the view lowered) still reaches a `Length` slot without the author
/// unwrapping it.
impl IntoProp<crate::foundation::Length> for Prop<f32> {
    fn into_prop(self) -> Prop<crate::foundation::Length> {
        self.map(crate::foundation::Length::from)
    }
}

/// A derived number is points too: `fs={size.map(|s| s * 0.6)}` is a `Computed<f32>`, and it reaches
/// a length slot the same way a signal does.
///
/// A bare closure returning `f32` is the one spelling this cannot cover — the blanket
/// `Fn() -> T` impl already claims it for `T = f32`, and two blanket impls would overlap. `map` is
/// the spelling that says what the derivation is, so that is the one the docs teach.
impl IntoProp<crate::foundation::Length> for crate::reactive::computed::Computed<f32> {
    fn into_prop(self) -> Prop<crate::foundation::Length> {
        Prop::dynamic(move || crate::foundation::Length::from(self()))
    }
}

impl_length_prop_value!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize);

/// A written integer is a distance in points, the same way a number is.
macro_rules! impl_into_length_integer {
    ($($ty:ty),* $(,)?) => {
        $(
            impl IntoLength for $ty {
                fn into_length(self) -> Prop<crate::foundation::Length> {
                    Prop::Static(crate::foundation::Length::from(self as f32))
                }
            }
        )*
    };
}

impl_into_length_integer!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize);

/// A live side stays live: `pl={gutter}` with a `Signal<f32>` keeps following the signal.
impl IntoProp<crate::foundation::Inset> for crate::reactive::signal::Signal<f32> {
    fn into_prop(self) -> Prop<crate::foundation::Inset> {
        Prop::dynamic(move || crate::foundation::Inset::from(self()))
    }
}

impl IntoProp<crate::foundation::Padding> for crate::foundation::Padding {
    fn into_prop(self) -> Prop<crate::foundation::Padding> {
        Prop::Static(self)
    }
}

impl IntoProp<crate::foundation::Padding> for f32 {
    fn into_prop(self) -> Prop<crate::foundation::Padding> {
        Prop::Static(crate::foundation::Padding::from(self))
    }
}

impl IntoProp<crate::foundation::Margin> for crate::foundation::Margin {
    fn into_prop(self) -> Prop<crate::foundation::Margin> {
        Prop::Static(self)
    }
}

impl IntoProp<crate::foundation::Margin> for f32 {
    fn into_prop(self) -> Prop<crate::foundation::Margin> {
        Prop::Static(crate::foundation::Margin::from(self))
    }
}

impl IntoProp<Color> for Color {
    fn into_prop(self) -> Prop<Color> {
        Prop::Static(self)
    }
}

impl IntoProp<Color> for u32 {
    fn into_prop(self) -> Prop<Color> {
        Prop::Static(Color::from(self))
    }
}

impl IntoProp<Color> for i32 {
    fn into_prop(self) -> Prop<Color> {
        Prop::Static(Color::from(self))
    }
}

impl IntoProp<BlendMode> for BlendMode {
    fn into_prop(self) -> Prop<BlendMode> {
        Prop::Static(self)
    }
}

impl IntoProp<Mask> for Mask {
    fn into_prop(self) -> Prop<Mask> {
        Prop::Static(self)
    }
}

impl IntoProp<GlyphShadow> for GlyphShadow {
    fn into_prop(self) -> Prop<GlyphShadow> {
        Prop::Static(self)
    }
}

/// Tuple args, expanded element-wise into the prop's constructor.
impl<A, B, C, D, E, IA, IB, IC, ID, IE> IntoProp<(A, B, C, D, E)> for (IA, IB, IC, ID, IE)
where
    A: Clone + 'static,
    B: Clone + 'static,
    C: Clone + 'static,
    D: Clone + 'static,
    E: Clone + 'static,
    IA: IntoProp<A>,
    IB: IntoProp<B>,
    IC: IntoProp<C>,
    ID: IntoProp<D>,
    IE: IntoProp<E>,
{
    fn into_prop(self) -> Prop<(A, B, C, D, E)> {
        let (a, b, c, d, e) = self;
        let a = a.into_prop();
        let b = b.into_prop();
        let c = c.into_prop();
        let d = d.into_prop();
        let e = e.into_prop();
        match (a, b, c, d, e) {
            (
                Prop::Static(a),
                Prop::Static(b),
                Prop::Static(c),
                Prop::Static(d),
                Prop::Static(e),
            ) => Prop::Static((a, b, c, d, e)),
            (a, b, c, d, e) => Prop::Dynamic(Rc::new(move || {
                (
                    a.evaluate(),
                    b.evaluate(),
                    c.evaluate(),
                    d.evaluate(),
                    e.evaluate(),
                )
            })),
        }
    }
}

// A `Signal<T>` and a `Computed<T>` reach a prop through the blanket `F: Fn() -> T` impl at the
// bottom of this file, not through an entry of their own: they are callable (their `Fn` impls are
// `count()`/`doubled()`), and the blanket already turns a callable into the `Dynamic` arm. A
// dedicated impl would be the same value spelled twice, and the two would have to agree forever.

impl<T: Clone + 'static> IntoProp<T> for Ctx<T> {
    fn into_prop(self) -> Prop<T> {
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

impl<T: Clone + 'static> IntoProp<Option<T>> for Option<T> {
    fn into_prop(self) -> Prop<Option<T>> {
        Prop::Static(self)
    }
}

/// A stroke where the slot is optional, so `<vec stroke=…>` takes the stroke itself rather than
/// making every caller write the `Some` a slot with an absence would need. The live form is
/// `stroke={signal}` over a `Signal<Option<PathStroke>>`, which the identity impl above covers.
impl IntoProp<Option<crate::foundation::path::PathStroke>> for crate::foundation::path::PathStroke {
    fn into_prop(self) -> Prop<Option<crate::foundation::path::PathStroke>> {
        Prop::Static(Some(self))
    }
}

/// The `(width, colour)` pair as a stroke, the spelling the fluent setter took before it accepted a
/// `Prop`: one code shape, one value.
impl IntoProp<Option<crate::foundation::path::PathStroke>> for (f32, Color) {
    fn into_prop(self) -> Prop<Option<crate::foundation::path::PathStroke>> {
        Prop::Static(Some(crate::foundation::path::PathStroke::new(
            self.0, self.1,
        )))
    }
}

/// The `"2 #ff0000"` literal a view writes, through the parser `PathStroke::from` already owns: the
/// attribute grammar and the Rust spelling lower to one value.
impl IntoProp<Option<crate::foundation::path::PathStroke>> for &'static str {
    fn into_prop(self) -> Prop<Option<crate::foundation::path::PathStroke>> {
        Prop::Static(Some(crate::foundation::path::PathStroke::from(self)))
    }
}

impl<A, B, IA, IB> IntoProp<(A, B)> for (IA, IB)
where
    A: Clone + 'static,
    B: Clone + 'static,
    IA: IntoProp<A>,
    IB: IntoProp<B>,
{
    fn into_prop(self) -> Prop<(A, B)> {
        let (a, b) = self;
        let a = a.into_prop();
        let b = b.into_prop();
        match (a, b) {
            (Prop::Static(a), Prop::Static(b)) => Prop::Static((a, b)),
            (a, b) => Prop::Dynamic(Rc::new(move || (a.evaluate(), b.evaluate()))),
        }
    }
}

impl<A, B, C, IA, IB, IC> IntoProp<(A, B, C)> for (IA, IB, IC)
where
    A: Clone + 'static,
    B: Clone + 'static,
    C: Clone + 'static,
    IA: IntoProp<A>,
    IB: IntoProp<B>,
    IC: IntoProp<C>,
{
    fn into_prop(self) -> Prop<(A, B, C)> {
        let (a, b, c) = self;
        let a = a.into_prop();
        let b = b.into_prop();
        let c = c.into_prop();
        match (a, b, c) {
            (Prop::Static(a), Prop::Static(b), Prop::Static(c)) => Prop::Static((a, b, c)),
            (a, b, c) => Prop::Dynamic(Rc::new(move || (a.evaluate(), b.evaluate(), c.evaluate()))),
        }
    }
}

impl<A, B, C, D, IA, IB, IC, ID> IntoProp<(A, B, C, D)> for (IA, IB, IC, ID)
where
    A: Clone + 'static,
    B: Clone + 'static,
    C: Clone + 'static,
    D: Clone + 'static,
    IA: IntoProp<A>,
    IB: IntoProp<B>,
    IC: IntoProp<C>,
    ID: IntoProp<D>,
{
    fn into_prop(self) -> Prop<(A, B, C, D)> {
        let (a, b, c, d) = self;
        let a = a.into_prop();
        let b = b.into_prop();
        let c = c.into_prop();
        let d = d.into_prop();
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

// `Span` and `At` are coordinates a placeholder record gathers (`span=(2, 1)`), where the value is
// already the slot's own type — the identity shape, not a conversion.
// A `Measure` is the same shape: `stroke=(Measure::from(1.0), color)` needs no conversion, and the
// unit is part of the value rather than a second prop beside it.
impl_identity_prop!(
    bool,
    f32,
    crate::foundation::Measure,
    crate::foundation::Span,
    crate::foundation::At
);

/// A computed number as a **points** length.
///
/// This is what keeps every `f32` spelling working now that a length carries its unit: a computed
/// `1.0` was always a point, and a device unit is a *spelling* — `stroke="1px"` — that only a string
/// can state. So `stroke=(1.0, color)` and `stroke=(Measure::from(1.0), color)` are one value.
impl IntoProp<crate::foundation::Measure> for f32 {
    fn into_prop(self) -> Prop<crate::foundation::Measure> {
        Prop::Static(crate::foundation::Measure::from(self))
    }
}

/// Integer literals into integer props (`count=7` on a `Prop<usize>`): an
/// unsuffixed literal defaults to `i32`, and `IntoProp` is a *local* trait
/// so the cast is legal here (unlike `From<i32> for usize`, which the orphan
/// rule forbids). Mirrors `impl_num_prop!`'s i32/u32 sources.
/// A literal whose value already fits the destination: `From` is the proof, so there is no
/// range to check and no cast to misplace.
macro_rules! impl_widening_int_prop_value {
    ($($src:ty => $($dst:ty),*);* $(;)?) => {
        $(
            $(
                impl IntoProp<$dst> for $src {
                    fn into_prop(self) -> Prop<$dst> {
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
                impl IntoProp<$dst> for $src {
                    fn into_prop(self) -> Prop<$dst> {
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
                impl IntoProp<$dst> for $src {
                    fn into_prop(self) -> Prop<$dst> {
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
            impl IntoProp<$number> for $number {
                fn into_prop(self) -> Prop<$number> {
                    Prop::Static(self)
                }
            }
        )*
    };
}

impl_identity_int_prop_value!(u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);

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

impl<T: 'static, F: Fn() -> T + 'static> IntoProp<T> for F {
    fn into_prop(self) -> Prop<T> {
        Prop::Dynamic(Rc::new(self))
    }
}

#[cfg(test)]
mod into_prop_tests {
    use super::{IntoProp, Prop};
    use crate::foundation::{BlendMode, Color};

    #[test]
    fn color_and_blend_constructor_arguments_become_static_props() {
        let from_u32 = <u32 as IntoProp<Color>>::into_prop(0x336699);
        let from_i32 = <i32 as IntoProp<Color>>::into_prop(0x336699);
        let color = Color::from(0x336699);
        let direct = <Color as IntoProp<Color>>::into_prop(color);
        let blend = <BlendMode as IntoProp<BlendMode>>::into_prop(BlendMode::Screen);

        assert!(matches!(from_u32, Prop::Static(value) if value == color));
        assert!(matches!(from_i32, Prop::Static(value) if value == color));
        assert!(matches!(direct, Prop::Static(value) if value == color));
        assert!(matches!(blend, Prop::Static(BlendMode::Screen)));
    }
}
