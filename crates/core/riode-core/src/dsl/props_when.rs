//! Responsibility: the call-site conditional bag a component's props carry
//! into its body (T5.9).
//!
//! A call site writes `if @hovered { fill=0x27272A }` on a component tag. The
//! view macro cannot apply that condition at the call site — the component's
//! axes mask does not exist yet — so the arm is packed into a `PropsWhen` bag:
//! one entry per attribute, each holding the prop's order/name/exclusive
//! identity, the condition closure, and an apply closure. The component's
//! body passes the bag to its box with `<g when={props_when}>`, and the box
//! applies the entries in `(ORDER, NAME)` order exactly like its own
//! conditional props.

use super::imports::{IntoPropValue, LayerPaint};
use super::prop::Prop;
use super::view_prop::GroupViewProp;
use std::rc::Rc;

/// One call-site conditional assignment: the prop's identity, the condition,
/// and the apply step.
#[derive(Clone)]
pub struct WhenEntry {
    /// Relative position in the group's composed paint (`GroupViewProp::ORDER`).
    pub order: u32,
    /// Stable prop identity (`GroupViewProp::NAME`).
    pub name: &'static str,
    /// Mutually-exclusive family (`GroupViewProp::EXCLUSIVE`).
    pub exclusive: Option<&'static str>,
    /// The condition, re-evaluated on every paint refresh.
    pub active: Rc<dyn Fn() -> bool>,
    /// Applies the prop's value to the resolved paint.
    pub apply: Rc<dyn Fn(&mut LayerPaint)>,
}

/// The bag of call-site conditional assignments a component's props carry
/// into its body. Cloning shares the entries.
#[derive(Default, Clone)]
pub struct PropsWhen {
    entries: Vec<WhenEntry>,
}

impl PropsWhen {
    pub fn new() -> Self {
        Self::default()
    }

    /// Builds one entry from the prop marker, the condition, and the RSX
    /// argument value. A static value is constructed (and its grammar
    /// parsed) once, at builder-build time, and shared through an `Rc`;
    /// a dynamic or context value re-builds on every application, under the
    /// paint refresh that evaluates it.
    pub fn of<P: GroupViewProp>(
        active: impl Fn() -> bool + 'static,
        args: impl IntoPropValue<P::Args>,
    ) -> WhenEntry {
        let apply: Rc<dyn Fn(&mut LayerPaint)> = match args.into_prop_value() {
            Prop::Static(args) => {
                let value = Rc::new(P::build(args));
                Rc::new(move |paint| P::apply((*value).clone(), paint))
            }
            Prop::Dynamic(build) => {
                Rc::new(move |paint| P::apply(P::build(build()), paint))
            }
            Prop::Context(context) => {
                let context = context.map(P::build);
                Rc::new(move |paint| P::apply(context.resolve(), paint))
            }
        };
        WhenEntry {
            order: P::ORDER,
            name: P::NAME,
            exclusive: P::EXCLUSIVE,
            active: Rc::new(active),
            apply,
        }
    }

    /// Adds one entry, in the order the call site wrote the arms.
    pub fn push(&mut self, entry: WhenEntry) {
        self.entries.push(entry);
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entries(&self) -> &[WhenEntry] {
        &self.entries
    }
}
