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

/// A named property that can contribute to a group's paint bundle.
///
/// `Args` is the constructor signature exposed to RSX. `Value` is the typed
/// value retained by the element builder. Implementations may map that value
/// into one or more existing paint chains; they are not required to be a
/// shader [`Stage`](crate::foundation::Stage).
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
