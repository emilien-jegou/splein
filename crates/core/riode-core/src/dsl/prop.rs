// Responsibility: Declarative UI conversions from foundation types into dynamic properties.

use crate::foundation::{
    Alignment, BlendMode, Chain, Color, Direction, Display, Distribution, Gap, Geo, GeoFn,
    LayoutPresence, Margin, Padding, Pass, ShapeContainer, Size, Sizing, Track, TrackList,
    Transform,
};
use crate::reactive::computed::Computed;
pub use crate::reactive::prop::{IntoProp, Prop};
use crate::reactive::signal::Signal;

impl IntoProp<Size> for Size {
    fn into_prop(self) -> Prop<Size> {
        Prop::Static(self)
    }
}
impl IntoProp<Size> for f32 {
    fn into_prop(self) -> Prop<Size> {
        Prop::Static(Size::Fixed(self))
    }
}

impl IntoProp<Sizing> for Sizing {
    fn into_prop(self) -> Prop<Sizing> {
        Prop::Static(self)
    }
}

impl IntoProp<Sizing> for Size {
    fn into_prop(self) -> Prop<Sizing> {
        Prop::Static(Sizing::of(self))
    }
}

impl IntoProp<Sizing> for f32 {
    fn into_prop(self) -> Prop<Sizing> {
        Prop::Static(Sizing::of(Size::Fixed(self)))
    }
}

/// A world size where the field takes a `Sizing` — `w={shape.w}` on a `<node>`.
///
/// The truncation is the box's, not the placement's: a placement is rebased before it is spent, while
/// an extent is what layout will lay out in `f32` regardless. Stated once here so the call site does
/// not carry an `as f32` that looks like an accident.
#[expect(
    clippy::cast_possible_truncation,
    reason = "an extent is a pixel count the layout works in; a box larger than that does not fit on screen"
)]
impl IntoProp<Sizing> for f64 {
    fn into_prop(self) -> Prop<Sizing> {
        Prop::Static(Sizing::of(Size::Fixed(self as f32)))
    }
}

/// The identity conversions for the flow vocabulary: a value that already has the field's type.
///
/// Each one is the plain write. A *live* flow field is a `Prop<T>` from a signal or a closure, which
/// the identity impl says nothing about — that is the point: `justify={space}` composes, `justify=Center`
/// is static.
macro_rules! impl_flow_prop {
    ($($ty:ty),* $(,)?) => {
        $(impl IntoProp<$ty> for $ty {
            fn into_prop(self) -> Prop<$ty> {
                Prop::Static(self)
            }
        })*
    };
}

impl_flow_prop!(
    Direction,
    Distribution,
    Alignment,
    Gap,
    crate::foundation::Wrap,
    crate::foundation::Place,
    crate::foundation::Anchor,
    crate::foundation::Position,
    crate::foundation::Pack,
    TrackList,
    Track,
);

/// A slot whose value is itself absent (`aspect_ratio`): the number states one, and `None` states none.
///
/// `Into<Option<T>>` used to give both for free; a prop needs them written out, because `IntoProp` is
/// this crate's trait and std's blanket cannot reach it.
impl IntoProp<Option<f32>> for f32 {
    fn into_prop(self) -> Prop<Option<f32>> {
        Prop::Static(Some(self))
    }
}

/// The same for a line budget: `max_lines=3` states one.
impl IntoProp<Option<u32>> for u32 {
    fn into_prop(self) -> Prop<Option<u32>> {
        Prop::Static(Some(self))
    }
}

/// A number where the field takes a constructed value: `gap=8.0` is `Gap::both(8.0)`, the same
/// conversion `Gap::from` does for the integer spellings.
impl IntoProp<Gap> for f32 {
    fn into_prop(self) -> Prop<Gap> {
        Prop::Static(Gap::both(self))
    }
}

impl IntoProp<Transform> for Transform {
    fn into_prop(self) -> Prop<Transform> {
        Prop::Static(self)
    }
}

/// A camera where the field takes one: `camera={Camera::IDENTITY}` is a fixed plane, while a signal
/// arrives through the `Fn() -> T` door (`Signal<Camera>` is one), which is what makes it live.
impl IntoProp<crate::foundation::Camera> for crate::foundation::Camera {
    fn into_prop(self) -> Prop<crate::foundation::Camera> {
        Prop::Static(self)
    }
}
impl IntoProp<LayoutPresence> for LayoutPresence {
    fn into_prop(self) -> Prop<LayoutPresence> {
        Prop::Static(self)
    }
}

// T5.4: `display` is the prop-boundary word for the flow question; the engine
// keeps answering it with `LayoutPresence`.
impl IntoProp<LayoutPresence> for Display {
    fn into_prop(self) -> Prop<LayoutPresence> {
        Prop::Static(self.into())
    }
}
impl IntoProp<Display> for Display {
    fn into_prop(self) -> Prop<Display> {
        Prop::Static(self)
    }
}

// The live doors for `Size` and `Sizing` — a `Signal<f32>`, a `Computed<f32>` and a `Prop<f32>` all
// reaching a sizing slot, so `w={@progress * 300.0}` converts where the prop is evaluated rather
// than at the call site — are generated from the static doors above by `crate::dsl::live_props`.

macro_rules! impl_str_prop {
    ($ty:ty) => {
        impl IntoProp<$ty> for &'static str {
            fn into_prop(self) -> Prop<$ty> {
                Prop::Static(<$ty>::from(self))
            }
        }
        impl IntoProp<$ty> for String {
            fn into_prop(self) -> Prop<$ty> {
                Prop::Static(<$ty>::from(self))
            }
        }
    };
}

impl_str_prop!(Color);
impl_str_prop!(Size);
impl_str_prop!(Sizing);
impl_str_prop!(Gap);
impl_str_prop!(Margin);
impl_str_prop!(Direction);
impl_str_prop!(Alignment);
impl_str_prop!(Distribution);
impl_str_prop!(TrackList);

impl IntoProp<crate::foundation::path::PathData> for crate::foundation::path::PathData {
    fn into_prop(self) -> Prop<crate::foundation::path::PathData> {
        Prop::Static(self)
    }
}

/// A path spelled as a string, parsed where the prop is converted: `d="M0 0 L10 10"`.
///
/// The door rather than the setter, so one setter takes the literal, a `PathData`, a signal of either
/// and a closure returning one. A malformed string **panics in debug** and degrades to the empty path
/// in release — the contract `TrackClick::parse` keeps, because a typo in path data must be seen and
/// must not kill a build. The release fallback paints nothing rather than something wrong, which is
/// the same choice the rest of the path vocabulary makes.
///
/// `String` is the owned spelling, for a path assembled at run time; `&'static str` is the literal one
/// and covers every call site in the tree.
fn parsed_path(d: &str) -> Prop<crate::foundation::path::PathData> {
    match crate::foundation::path::PathData::parse(d) {
        Ok(path) => Prop::Static(path),
        Err(error) => {
            let message = format!("riode: malformed path data `{d}`: {error}");
            #[cfg(debug_assertions)]
            panic!("{message}");
            #[cfg(not(debug_assertions))]
            {
                tracing::error!("{message}; painting an empty path");
                Prop::Static(crate::foundation::path::PathData::default())
            }
        }
    }
}

impl IntoProp<crate::foundation::path::PathData> for &'static str {
    fn into_prop(self) -> Prop<crate::foundation::path::PathData> {
        parsed_path(self)
    }
}

impl IntoProp<crate::foundation::path::PathData> for String {
    fn into_prop(self) -> Prop<crate::foundation::path::PathData> {
        parsed_path(&self)
    }
}

macro_rules! impl_num_prop {
    ($ty:ty) => {
        impl IntoProp<$ty> for u32 {
            fn into_prop(self) -> Prop<$ty> {
                Prop::Static(<$ty>::from(self))
            }
        }
        impl IntoProp<$ty> for i32 {
            fn into_prop(self) -> Prop<$ty> {
                Prop::Static(<$ty>::from(self))
            }
        }
    };
}

impl_num_prop!(Size);
impl_num_prop!(Sizing);
impl_num_prop!(Gap);
impl_num_prop!(Margin);
impl_num_prop!(Padding);

/// A number where the slot wants one *implicit track*: `auto-rows=160` is a length.
///
/// `size` and `sizing` get this from `From<u32>`, which `Track` cannot have — it is the grammar
/// crate's type, and a conversion into it is a layout decision rather than a parse. So the three
/// numeric spellings are written here, beside the slot that reads them.
macro_rules! impl_track_number {
    ($($ty:ty => $convert:expr),* $(,)?) => {
        $(
            impl IntoProp<Track> for $ty {
                fn into_prop(self) -> Prop<Track> {
                    let convert: fn($ty) -> f32 = $convert;
                    Prop::Static(Track::Fixed(convert(self)))
                }
            }
        )*
    };
}

// One entry per spelling, each with its own conversion: a single `as f32` would be a trivial cast on
// `f32` itself, which the lint refuses.
impl_track_number!(i32 => |value| value as f32, u32 => |value| value as f32, f32 => |value| value);

pub trait Px {
    fn px(self) -> f32;
}

macro_rules! impl_px {
    ($($t:ty),*) => {
        $(impl Px for $t { fn px(self) -> f32 { self as f32 } })*
    };
}

impl Px for f32 {
    fn px(self) -> f32 {
        self
    }
}

impl_px!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize);

/// Writes one declared value over the node's copy of it, and says whether the copy moved.
///
/// The comparison is the point, not the write: a container rebuilds itself from a fresh `Element`
/// every frame, and most frames of a windowed page hand it exactly the values it already holds. A
/// write that cannot tell "the same thing again" from "a change" makes the node re-solve its box,
/// its rect and its chunk for nothing, so every declaration a rebuild owes lands through here.
///
/// `clone_from` after the comparison rather than a clone before it: the equal case, which is the
/// common one, copies no `Vec`, no `Arc` and no `String`, and the unequal case reuses the allocation
/// the slot already owns.
pub fn settle<T: Clone + PartialEq>(slot: &mut T, declared: &T) -> bool {
    if *slot == *declared {
        return false;
    }
    slot.clone_from(declared);
    true
}

/// Writes a size and the bounds it declares onto one axis's three style fields.
///
/// One home, because four call sites fold this value (a group's style, a leaf's, a surface element's,
/// and the per-frame dynamic binding) and a bound written in one of them but not the others is a
/// `max_w` that works in a builder and disappears in RSX. A bound that was *not* declared is left
/// alone, so `min_w` written as its own prop still wins over a size that declares none.
///
/// Answers whether any of the three fields moved, which is the verdict the layout drain needs: the
/// fields a `Sizing` can reach are exactly these, so this is the only place that knows what a
/// "did this binding change anything" comparison has to cover. Written here rather than by copying
/// the whole style and diffing it back — `NodeBindings::update_layout` used to do that **per bound
/// axis**, a deep clone of `NodeStyle` per dimension to answer a three-field question — and it is
/// also the honest comparison, since a bound the sizing does not declare is not written at all.
pub fn apply_sizing(
    style: &mut crate::tree::style::NodeStyle,
    is_width: bool,
    sizing: Sizing,
) -> bool {
    let (size, min, max) = sizing.fold();
    let (size_slot, min_slot, max_slot) = if is_width {
        (&mut style.width, &mut style.min_width, &mut style.max_width)
    } else {
        (
            &mut style.height,
            &mut style.min_height,
            &mut style.max_height,
        )
    };
    let mut changed = *size_slot != size;
    *size_slot = size;
    for (slot, declared) in [(min_slot, min), (max_slot, max)] {
        if let Some(declared) = declared {
            changed |= *slot != Some(declared);
            *slot = Some(declared);
        }
    }
    changed
}

pub trait Count {
    fn count(self) -> u32;
}

/// Counts whose own type already fits a `u32`, widened by `From` so no range is involved.
macro_rules! impl_count_widening {
    ($($t:ty),*) => {
        $(impl Count for $t {
            fn count(self) -> u32 {
                u32::from(self)
            }
        })*
    };
}

/// Counts that are signed: a negative count is nothing to repeat, and a huge one is the largest
/// repeat worth asking for. The `as` this replaces wrapped, so `-1` became 4 294 967 295 repeats.
macro_rules! impl_count_signed {
    ($($t:ty),*) => {
        $(impl Count for $t {
            fn count(self) -> u32 {
                u32::try_from(self).unwrap_or_else(|_| if self < 0 { 0 } else { u32::MAX })
            }
        })*
    };
}

/// Counts wider than a `u32`: saturating at the top, never wrapping into a small count.
macro_rules! impl_count_narrowing {
    ($($t:ty),*) => {
        $(impl Count for $t {
            fn count(self) -> u32 {
                u32::try_from(self).unwrap_or(u32::MAX)
            }
        })*
    };
}

impl Count for u32 {
    fn count(self) -> u32 {
        self
    }
}

impl Count for f32 {
    fn count(self) -> u32 {
        // Truncating toward zero is what the DSL means by `count=2.7`, and `narrow` says so
        // instead of leaving it to `as`.
        crate::foundation::narrow::whole(self, crate::foundation::narrow::Rounding::Floor)
    }
}

impl_count_widening!(u8, u16);
impl_count_signed!(i8, i16, i32, i64, isize);
impl_count_narrowing!(u64, usize);
impl<P: Pass, const N: usize> IntoProp<Chain> for [P; N] {
    fn into_prop(self) -> Prop<Chain> {
        Prop::Static(Chain::collect(self))
    }
}

impl<F, P> IntoProp<Chain> for GeoFn<F>
where
    F: Fn(&Geo) -> P + 'static,
    P: Pass,
{
    fn into_prop(self) -> Prop<Chain> {
        Prop::Static(Chain::from(self))
    }
}

impl IntoProp<Chain> for Vec<Box<dyn Pass>> {
    fn into_prop(self) -> Prop<Chain> {
        Prop::Static(Chain::from_boxes(self))
    }
}

impl IntoProp<Chain> for BlendMode {
    fn into_prop(self) -> Prop<Chain> {
        Prop::Static(Chain::from(self))
    }
}

impl<P: Pass, const N: usize> IntoProp<ShapeContainer> for [P; N] {
    fn into_prop(self) -> Prop<ShapeContainer> {
        Prop::Static(ShapeContainer::from(self))
    }
}

impl IntoProp<ShapeContainer> for Vec<Box<dyn Pass>> {
    fn into_prop(self) -> Prop<ShapeContainer> {
        Prop::Static(ShapeContainer::from_boxes(self))
    }
}

impl IntoProp<ShapeContainer> for ShapeContainer {
    fn into_prop(self) -> Prop<ShapeContainer> {
        Prop::Static(self)
    }
}

impl IntoProp<Chain> for Chain {
    fn into_prop(self) -> Prop<Chain> {
        Prop::Static(self)
    }
}

/// A bare count is that many equal tracks — `cols=3`, and `cols="200pt | fill"` arrives through
/// `impl_str_prop!`. Only `u32` is accepted for the count, on purpose: the grammar has no negative or
/// fractional count, and a second impl would leave the untyped literal in a view with two candidate
/// types.
impl IntoProp<TrackList> for u32 {
    fn into_prop(self) -> Prop<TrackList> {
        Prop::Static(TrackList::from(self))
    }
}

// A live *count*: `cols={n}`. The list itself already arrives live through the blanket `Signal<T>` and
// `Computed<T>` lanes, but a count is a `u32` and the slot wants a `TrackList`, so the conversion is
// the one thing that needs saying — one impl pair, in the same place `cols=3` states it statically.
//
// A count is the only live spelling that gets a door of its own, because it cannot be malformed. A
// live *string* would have to answer what an unparseable partition means at run time, and the answer
// an author gets at the literal — a debug panic naming the spelling — is not one a data-driven list
// can give. A caller with a string parses it once, where it can still refuse.
impl IntoProp<TrackList> for Signal<u32> {
    fn into_prop(self) -> Prop<TrackList> {
        Prop::Dynamic(std::rc::Rc::new(move || TrackList::from(self())))
    }
}

impl IntoProp<TrackList> for Computed<u32> {
    fn into_prop(self) -> Prop<TrackList> {
        Prop::Dynamic(std::rc::Rc::new(move || TrackList::from(self())))
    }
}
