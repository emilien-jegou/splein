// Responsibility: Declares the macro that gives a static prop conversion its live twins, and lists
// the core conversions that have one.

/// The three live doors beside one static one, for every `(source, slot)` pair that already has a
/// static `IntoProp<slot> for source`.
///
/// A blanket over `S: Into<T>` is not available. `Signal<T>` is `Fn() -> T`, so
/// `impl<S: Into<T>> IntoProp<T> for Signal<S>` collides with the `F: Fn() -> T` door whenever the
/// source and the slot are the same type — a `Signal<T>` is both. The twins are therefore generated
/// where the static door is declared, and one list per crate is what keeps a literal and its signal
/// from disagreeing: a pair with no entry here is a spelling that paints once and never follows.
///
/// The conversion reuses the static door rather than repeating its arithmetic, so a pair states its
/// rule once — in the `impl IntoProp<slot> for source` beside it — and the three live forms inherit
/// it by construction.
///
/// A pair that is declared twice is a duplicate `impl` and will not compile, which is the guard
/// this file relies on: the list below and the static doors beside it are read together.
#[macro_export]
macro_rules! impl_live_prop {
    ($($source:ty => $slot:ty),* $(,)?) => {
        $(
            impl $crate::reactive::prop::IntoProp<$slot>
                for $crate::reactive::signal::Signal<$source>
            {
                fn into_prop(self) -> $crate::reactive::prop::Prop<$slot> {
                    $crate::reactive::prop::Prop::dynamic(move || {
                        <$source as $crate::reactive::prop::IntoProp<$slot>>::into_prop(self())
                            .evaluate()
                    })
                }
            }

            impl $crate::reactive::prop::IntoProp<$slot>
                for $crate::reactive::computed::Computed<$source>
            {
                fn into_prop(self) -> $crate::reactive::prop::Prop<$slot> {
                    $crate::reactive::prop::Prop::dynamic(move || {
                        <$source as $crate::reactive::prop::IntoProp<$slot>>::into_prop(self())
                            .evaluate()
                    })
                }
            }

            impl $crate::reactive::prop::IntoProp<$slot>
                for $crate::reactive::prop::Prop<$source>
            {
                fn into_prop(self) -> $crate::reactive::prop::Prop<$slot> {
                    $crate::reactive::prop::Prop::dynamic(move || {
                        <$source as $crate::reactive::prop::IntoProp<$slot>>::into_prop(
                            self.evaluate(),
                        )
                        .evaluate()
                    })
                }
            }
        )*
    };
}

impl_live_prop! {
    // Sizing slots: a live number, a live count, a live track word, a live string.
    f32 => crate::foundation::Size,
    f32 => crate::foundation::Sizing,
    f32 => crate::foundation::Length,
    f32 => crate::foundation::Inset,
    f32 => crate::foundation::Padding,
    f32 => crate::foundation::Margin,
    f32 => crate::foundation::Gap,
    f32 => crate::foundation::Track,
    i32 => crate::foundation::Size,
    i32 => crate::foundation::Sizing,
    i32 => crate::foundation::Padding,
    i32 => crate::foundation::Margin,
    i32 => crate::foundation::Gap,
    i32 => crate::foundation::Track,
    u32 => crate::foundation::Size,
    u32 => crate::foundation::Sizing,
    u32 => crate::foundation::Padding,
    u32 => crate::foundation::Margin,
    u32 => crate::foundation::Gap,
    u32 => crate::foundation::Track,
    crate::foundation::Size => crate::foundation::Sizing,
    &'static str => crate::foundation::Size,
    &'static str => crate::foundation::Sizing,
    &'static str => crate::foundation::Margin,
    &'static str => crate::foundation::Gap,
    String => crate::foundation::Size,
    String => crate::foundation::Sizing,
    String => crate::foundation::Gap,

    // A count or a string where the slot is a length: every integer the static door saturates from.
    i8 => crate::foundation::Length,
    i16 => crate::foundation::Length,
    i32 => crate::foundation::Length,
    i64 => crate::foundation::Length,
    i128 => crate::foundation::Length,
    isize => crate::foundation::Length,
    u8 => crate::foundation::Length,
    u16 => crate::foundation::Length,
    u32 => crate::foundation::Length,
    u64 => crate::foundation::Length,
    u128 => crate::foundation::Length,
    usize => crate::foundation::Length,

    // A live side: the same integers, against the inset slot the spacing shorthands take.
    i8 => crate::foundation::Inset,
    i16 => crate::foundation::Inset,
    i32 => crate::foundation::Inset,
    i64 => crate::foundation::Inset,
    i128 => crate::foundation::Inset,
    isize => crate::foundation::Inset,
    u8 => crate::foundation::Inset,
    u16 => crate::foundation::Inset,
    u32 => crate::foundation::Inset,
    u64 => crate::foundation::Inset,
    u128 => crate::foundation::Inset,
    usize => crate::foundation::Inset,

    // Ink: the integer spellings a colour slot reads, live.
    &'static str => crate::foundation::Color,
    String => crate::foundation::Color,
    // A path, live: `d={...}` is a path that follows a signal, and a string of path data follows one
    // too — the parse happens in the door, once per read, so the two spellings are one slot.
    &'static str => crate::foundation::path::PathData,
    String => crate::foundation::path::PathData,
    // A weight and a line budget are numbers the slot does not spell itself.
    u32 => u16,
    i32 => u16,
    u32 => Option<u32>,
    f32 => Option<f32>,
    f32 => crate::foundation::Measure,
}
