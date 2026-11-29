// Responsibility: Declarative UI conversions from foundation types into dynamic properties.

use crate::foundation::{
    Alignment, BlendMode, Chain, Color, Direction, Distribution, Gap, Geo, GeoFn, LayoutPresence,
    Margin, Pass, ShapeContainer, Size, Transform,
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
impl IntoProp<Transform> for Transform {
    fn into_prop(self) -> Prop<Transform> {
        Prop::Static(self)
    }
}
impl IntoProp<LayoutPresence> for LayoutPresence {
    fn into_prop(self) -> Prop<LayoutPresence> {
        Prop::Static(self)
    }
}

impl IntoProp<Size> for Signal<f32> {
    fn into_prop(self) -> Prop<Size> {
        Prop::Dynamic(std::rc::Rc::new(move || Size::Fixed(self.get())))
    }
}

impl IntoProp<Size> for Computed<f32> {
    fn into_prop(self) -> Prop<Size> {
        Prop::Dynamic(std::rc::Rc::new(move || Size::Fixed(self.get())))
    }
}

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
impl_str_prop!(Gap);
impl_str_prop!(Margin);
impl_str_prop!(Direction);
impl_str_prop!(Alignment);
impl_str_prop!(Distribution);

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

impl_num_prop!(Color);
impl_num_prop!(Size);
impl_num_prop!(Gap);
impl_num_prop!(Margin);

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

pub trait Count {
    fn count(self) -> u32;
}

macro_rules! impl_count {
    ($($t:ty),*) => {
        $(impl Count for $t { fn count(self) -> u32 { self as u32 } })*
    };
}

impl Count for u32 {
    fn count(self) -> u32 {
        self
    }
}

impl_count!(f32, i8, i16, i32, i64, isize, u8, u16, u64, usize);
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
