// Responsibility: Assembles the hello leaf builder and its reactive content.

mod birth_date;
mod inputs;
mod shape;

pub use birth_date::BirthDateSpec;
use birth_date::{age_at, parse_birth_date};
use inputs::{current_name, DynamicBirthDate};
#[doc(hidden)]
pub use inputs::{BirthDateValue, HelloName};
pub use inputs::{IntoBirthDate, IntoHelloName};
use riode::dsl::primitive::PrimitiveProps;
use riode::dsl::primitive_def::PrimitiveDef;
use riode::prelude::*;
use riode::tree::binding::DynamicBindings;
use std::rc::Rc;

fn greeting(name: &str, birth_date: Option<BirthDateSpec>) -> String {
    match birth_date.and_then(age_at) {
        Some(age) => format!("Hello {name}, you are {age} years old, correct?"),
        None => format!("Hello {name}, your age is unavailable, correct?"),
    }
}

// `tag`: this leaf is reached as `<hello>` — an unknown lowercase tag is an element module in scope,
// so the lowering calls this module's free `build()`. The associated `Element::build()` is the other
// door, and the one two leaves in one module can share.
#[derive(Clone, LeafElement)]
#[leaf_element(core = riode, tag)]
pub struct Element {
    props: PrimitiveProps,
    #[prop(default = HelloName::Static("World".to_owned()))]
    name: HelloName,
    #[prop(default = BirthDateSpec::Age(0), const_parser = parse_birth_date)]
    birth_date: BirthDateSpec,
    #[prop(default = None)]
    birth_date_dynamic: Option<DynamicBirthDate>,
}

impl Element {
    pub fn name(mut self, name: impl IntoHelloName) -> Self {
        self.name = name.into_hello_name();
        self
    }

    pub fn birth_date(mut self, value: impl IntoBirthDate) -> Self {
        match value.into_birth_date() {
            BirthDateValue::Static(value) => {
                self.birth_date = value;
                self.birth_date_dynamic = None;
            }
            BirthDateValue::Dynamic(value) => {
                self.birth_date_dynamic = Some(value);
            }
        }
        self
    }

    pub fn into_leaf(self) -> PrimitiveDef {
        let initial_birth_date = match &self.birth_date_dynamic {
            Some(value) => value(),
            None => Some(self.birth_date),
        };
        let config = shape::default_config(greeting(&current_name(&self.name), initial_birth_date));
        let mut leaf = PrimitiveDef::new(PrimitiveAdapter::new(
            shape::HelloShape {
                shaping: text::context::TextContext::new(),
            },
            config,
        ));
        leaf.props = self.props;

        if matches!(&self.name, HelloName::Dynamic(_)) || self.birth_date_dynamic.is_some() {
            let name = self.name;
            let static_birth_date = self.birth_date;
            let dynamic_birth_date = self.birth_date_dynamic;
            leaf.bindings = DynamicBindings {
                content: Some(Rc::new(move || {
                    let birth_date = match &dynamic_birth_date {
                        Some(value) => value(),
                        None => Some(static_birth_date),
                    };
                    greeting(&current_name(&name), birth_date)
                })),
                ..DynamicBindings::default()
            };
            leaf.dynamic = true;
        }
        leaf
    }
}
