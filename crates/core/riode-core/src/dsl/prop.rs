// Responsibility: Declarative UI conversions from foundation types into dynamic properties.

use crate::foundation::{
    AfterChildren, Alignment, BlendMode, Color, Direction, Distribution, Effect, EffectStage, Gap,
    Geo, GeoFn, LayoutPresence, Margin, Material, ShapeContainer, Size, Stage, Transform,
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
impl<T: Stage, const N: usize> IntoProp<Material> for [T; N] {
    fn into_prop(self) -> Prop<Material> {
        Prop::Static(Material::from(self))
    }
}

impl<F, S> IntoProp<Material> for GeoFn<F>
where
    F: Fn(&Geo) -> S + 'static,
    S: Stage,
{
    fn into_prop(self) -> Prop<Material> {
        Prop::Static(Material::from(self))
    }
}

impl<S: Stage, const N: usize> IntoProp<ShapeContainer> for [S; N] {
    fn into_prop(self) -> Prop<ShapeContainer> {
        Prop::Static(ShapeContainer::from(self))
    }
}

impl IntoProp<ShapeContainer> for Vec<Box<dyn Stage>> {
    fn into_prop(self) -> Prop<ShapeContainer> {
        Prop::Static(ShapeContainer::from_boxes(self))
    }
}

impl<T: Stage, const N: usize> IntoProp<AfterChildren> for [T; N] {
    fn into_prop(self) -> Prop<AfterChildren> {
        Prop::Static(AfterChildren::from(self))
    }
}

impl IntoProp<AfterChildren> for Vec<Box<dyn Stage>> {
    fn into_prop(self) -> Prop<AfterChildren> {
        Prop::Static(AfterChildren::from_boxes(self))
    }
}

impl<T: EffectStage, const N: usize> IntoProp<Effect> for [T; N] {
    fn into_prop(self) -> Prop<Effect> {
        Prop::Static(Effect::from(self))
    }
}

impl IntoProp<Effect> for Vec<Box<dyn EffectStage>> {
    fn into_prop(self) -> Prop<Effect> {
        Prop::Static(Effect::from_boxes(self))
    }
}

impl IntoProp<Effect> for BlendMode {
    fn into_prop(self) -> Prop<Effect> {
        Prop::Static(Effect::from(self))
    }
}

impl IntoProp<ShapeContainer> for ShapeContainer {
    fn into_prop(self) -> Prop<ShapeContainer> {
        Prop::Static(self)
    }
}

impl IntoProp<Material> for Material {
    fn into_prop(self) -> Prop<Material> {
        Prop::Static(self)
    }
}

impl IntoProp<AfterChildren> for AfterChildren {
    fn into_prop(self) -> Prop<AfterChildren> {
        Prop::Static(self)
    }
}

impl IntoProp<Effect> for Effect {
    fn into_prop(self) -> Prop<Effect> {
        Prop::Static(self)
    }
}
