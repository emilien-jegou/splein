//! Type-level contract for named visual properties.
//!
//! Implementations live with the crate that owns a visual property. The
//! `view!` procedural macro does not discover registrations; it emits ordinary
//! Rust type references and lets Rust resolve the imported marker.

use crate::foundation::LayerPaint;
use crate::reactive::prop::Prop;
use std::{any::Any, rc::Rc};

/// A user-defined value exposed by an element for conditions and tooling.
#[derive(Clone)]
pub struct ExposedAttribute {
    pub name: String,
    value: Rc<dyn Fn() -> Box<dyn Any>>,
}

impl ExposedAttribute {
    pub fn new<T: Clone + 'static>(name: impl Into<String>, value: Prop<T>) -> Self {
        Self {
            name: name.into(),
            value: Rc::new(move || Box::new(value.evaluate())),
        }
    }

    /// Reads this binding when its concrete type is known.
    pub fn read<T: Clone + 'static>(&self) -> Option<T> {
        (self.value)().downcast::<T>().ok().map(|value| *value)
    }
}

/// Applies a typed prop value to a group's resolved paint.
///
/// The value owner implements this trait. It can append to an existing chain,
/// replace one property family, or update another supported part of the paint
/// bundle without teaching core about the concrete value type.
pub trait ApplyGroupProp: Clone + 'static {
    /// Applies this value while preserving unrelated paint contributions.
    fn apply_group(self, paint: &mut LayerPaint);
}

/// Implements [`ApplyGroupProp`] for a wrapper whose whole effect is one pass appended to a
/// chain slot of the paint bundle.
///
/// The take/append/re-seed dance is the same for every such property, and getting it wrong
/// (seeding instead of appending, or appending instead of seeding) silently reorders a group's
/// paint. `$field` names the slot (`composite`, `after_children`) so the property still says
/// where its contribution lands; `Chain::collect` is the one seed, so no impl picks its own.
#[macro_export]
macro_rules! impl_chain_group_prop {
    ($ty:ty, $field:ident) => {
        impl $crate::dsl::ApplyGroupProp for $ty {
            fn apply_group(self, paint: &mut $crate::foundation::LayerPaint) {
                paint.$field = Some(match paint.$field.take() {
                    Some(chain) => chain.with_pass(self.0),
                    None => $crate::foundation::Chain::collect([self.0]),
                });
            }
        }
    };
}

/// Implements [`ApplyGroupProp`] for a stage that *is* the node's clip geometry.
///
/// A shape owns the `shape` slot outright rather than appending to it — a node has one clip,
/// and two shapes are a contradiction the slot makes unexpressible.
#[macro_export]
macro_rules! impl_shape_group_prop {
    ($ty:ty) => {
        impl $crate::dsl::ApplyGroupProp for $ty {
            fn apply_group(self, paint: &mut $crate::foundation::LayerPaint) {
                paint.shape = Some($crate::foundation::ShapeContainer::new(self));
            }
        }
    };
}

/// A named property that can contribute to a group's paint bundle.
///
/// `Args` is the constructor signature exposed to RSX. `Value` is the typed
/// value retained by the element builder. Implementations may map that value
/// into one or more existing paint chains; they are not required to be a
/// shader [`Pass`](crate::foundation::Pass).
///
/// This is the initial group-target contract. Leaf targets and non-paint
/// operations require separate capabilities rather than an implicit blanket
/// implementation.
pub trait GroupViewProp: 'static {
    /// Stable source-level identity used for duplicate checks and diagnostics.
    const NAME: &'static str;
    /// Relative position in the group's composed paint.
    const ORDER: u32;
    /// Optional mutually-exclusive property family.
    const EXCLUSIVE: Option<&'static str> = None;

    /// Constructor arguments accepted by the prop.
    type Args: 'static;
    /// Typed value retained by the builder.
    type Value: ApplyGroupProp;

    /// Constructs the typed value from RSX arguments.
    fn build(args: Self::Args) -> Self::Value;

    /// Applies the value to the current paint bundle.
    ///
    /// Implementations are called in `(ORDER, NAME)` order.
    fn apply(value: Self::Value, paint: &mut LayerPaint) {
        value.apply_group(paint);
    }
}

/// One prop the builder applied to a box, in the order it applied them.
///
/// Provenance, not paint: `ORDER` and `NAME` are what decided the layering, and nothing in a frame
/// reads them. Kept for the inspector, which is why the field holding the list is behind `devtools`
/// and a release build carries none of it.
#[cfg(feature = "devtools")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AppliedProp {
    /// The prop's `ORDER`: the primary key of the sort.
    pub order: u32,
    /// The prop's `NAME`: the tie-break, and what the inspector prints.
    pub name: &'static str,
    /// Whether another applied prop shares this one's `order`, so the name is what decided it.
    pub tied: bool,
}
