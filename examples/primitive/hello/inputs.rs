// Responsibility: Converts static values and reactive signals for hello props.

use super::birth_date::{parse_dynamic, BirthDateSpec};
use riode::prelude::Signal;
use std::rc::Rc;

pub(super) type DynamicBirthDate = Rc<dyn Fn() -> Option<BirthDateSpec>>;

#[derive(Clone)]
#[doc(hidden)]
pub enum BirthDateValue {
    Static(BirthDateSpec),
    Dynamic(DynamicBirthDate),
}

pub trait IntoBirthDate {
    fn into_birth_date(self) -> BirthDateValue;
}

impl IntoBirthDate for BirthDateSpec {
    fn into_birth_date(self) -> BirthDateValue {
        BirthDateValue::Static(self)
    }
}

impl IntoBirthDate for u32 {
    fn into_birth_date(self) -> BirthDateValue {
        BirthDateValue::Static(BirthDateSpec::Age(self))
    }
}

impl IntoBirthDate for i32 {
    fn into_birth_date(self) -> BirthDateValue {
        BirthDateValue::Static(
            u32::try_from(self)
                .map(BirthDateSpec::Age)
                .unwrap_or(BirthDateSpec::Unavailable),
        )
    }
}

impl IntoBirthDate for f32 {
    fn into_birth_date(self) -> BirthDateValue {
        BirthDateValue::Static(float_age(self as f64))
    }
}

impl IntoBirthDate for f64 {
    fn into_birth_date(self) -> BirthDateValue {
        BirthDateValue::Static(float_age(self))
    }
}

impl<T> IntoBirthDate for Signal<T>
where
    T: Clone + AsRef<str> + 'static,
{
    fn into_birth_date(self) -> BirthDateValue {
        BirthDateValue::Dynamic(Rc::new(move || parse_dynamic(self.get().as_ref())))
    }
}

fn float_age(age: f64) -> BirthDateSpec {
    // `u32::MAX` is exact in `f64`, so the bound is compared where the input lives.
    const MAX_AGE: f64 = 4_294_967_295.0;
    if !(age.is_finite() && age >= 0.0 && age.fract() == 0.0 && age <= MAX_AGE) {
        return BirthDateSpec::Unavailable;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "the guard above proved 0 <= age <= u32::MAX and age.fract() == 0"
    )]
    let years = age as u32;
    BirthDateSpec::Age(years)
}

#[derive(Clone)]
#[doc(hidden)]
pub enum HelloName {
    Static(String),
    Dynamic(Rc<dyn Fn() -> String>),
}

pub trait IntoHelloName {
    fn into_hello_name(self) -> HelloName;
}

impl IntoHelloName for String {
    fn into_hello_name(self) -> HelloName {
        HelloName::Static(self)
    }
}

impl IntoHelloName for &'static str {
    fn into_hello_name(self) -> HelloName {
        HelloName::Static(self.to_owned())
    }
}

impl<T> IntoHelloName for Signal<T>
where
    T: Clone + AsRef<str> + 'static,
{
    fn into_hello_name(self) -> HelloName {
        HelloName::Dynamic(Rc::new(move || self.get().as_ref().to_owned()))
    }
}

pub(super) fn current_name(name: &HelloName) -> String {
    match name {
        HelloName::Static(name) => name.clone(),
        HelloName::Dynamic(name) => name(),
    }
}
