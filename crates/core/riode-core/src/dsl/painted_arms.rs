//! Responsibility: the painted arm a component tag carries on its own root node.
//!
//! A call site writes `if @hovered { fill=0x27272A }` on a component tag. A painted slot (`fill`,
//! `stroke`, `outline`, `shadow`, `mask`) is not a value on the component's props record — it is a
//! *stage* in a `LayerPaint`, ordered by `(ORDER, NAME)` with exclusive families — so it cannot be
//! carried the way a declared prop is (`Prop`, resolved by the body). It becomes a [`PaintArm`]: the
//! slot's identity, the condition, and the write that lands it.
//!
//! The delivery is what matters, and it is not the body's business: the arms ride
//! [`SurfaceProps`](crate::dsl::SurfaceProps) — the one wrapper every component tag already gets —
//! and the wrapper composes them into the root node's paint rule, over whatever the body stated. A
//! component therefore cannot accept a painted arm and silently drop it, which was the shape of the
//! bug this replaced: the arm used to need the body to write `<g when={props_when}>`, and a body that
//! did not wrote nothing and said nothing.

use super::imports::{IntoProp, LayerPaint};
use super::prop::Prop;
use super::view_prop::GroupViewProp;
use std::rc::Rc;

/// One painted arm: the slot's identity, the condition, and the write.
#[derive(Clone)]
pub struct PaintArm {
    /// Relative position in the composed paint (`GroupViewProp::ORDER`).
    pub order: u32,
    /// Stable prop identity (`GroupViewProp::NAME`).
    pub name: &'static str,
    /// Mutually-exclusive family (`GroupViewProp::EXCLUSIVE`).
    pub exclusive: Option<&'static str>,
    /// The condition, re-evaluated on every paint refresh.
    pub active: Rc<dyn Fn() -> bool>,
    /// Applies the slot's value to the resolved paint.
    pub apply: Rc<dyn Fn(&mut LayerPaint)>,
}

impl PaintArm {
    /// Builds one arm from the slot's marker, the condition and the value the caller wrote.
    ///
    /// A static value is constructed (and its grammar parsed) once, at build time, and shared; a
    /// dynamic or context value re-builds on every application, under the paint refresh that
    /// evaluates it. That is the same rule a `<g fill={sig}>` follows, so an arm and a plain
    /// attribute cannot differ in liveness.
    pub fn of<P: GroupViewProp>(
        active: impl Fn() -> bool + 'static,
        args: impl IntoProp<P::Args>,
    ) -> Self {
        let apply: Rc<dyn Fn(&mut LayerPaint)> = match args.into_prop() {
            Prop::Static(args) => {
                let value = Rc::new(P::build(args));
                Rc::new(move |paint| P::apply((*value).clone(), paint))
            }
            Prop::Dynamic(build) => Rc::new(move |paint| P::apply(P::build(build()), paint)),
            Prop::Context(context) => {
                let context = context.map(P::build);
                Rc::new(move |paint| P::apply(context.resolve(), paint))
            }
        };
        Self {
            order: P::ORDER,
            name: P::NAME,
            exclusive: P::EXCLUSIVE,
            active: Rc::new(active),
            apply,
        }
    }
}

/// Applies the arms in force to a paint bundle, in `(ORDER, NAME)` order.
///
/// The one precedence rule, used by both deliveries — a box's own paint refresh and a component's
/// root node — so a call site and a body cannot disagree about which arm wins: an arm loses to a
/// later one of the same name, or a later one in the same exclusive family. An arm that is off
/// states nothing, which is why the body's own paint survives it.
pub fn apply_arms(arms: &[&PaintArm], paint: &mut LayerPaint) {
    let active: Vec<bool> = arms.iter().map(|arm| (arm.active)()).collect();
    let mut ordered: Vec<usize> = (0..arms.len()).collect();
    ordered.sort_by_key(|&index| (arms[index].order, arms[index].name));
    for &index in &ordered {
        if !active[index] {
            continue;
        }
        let arm = arms[index];
        // Write order, not application order: the arm a caller wrote *after* an exclusive sibling is
        // the one that wins, whatever `ORDER` says about where it lands.
        let replaced_later = arms.iter().enumerate().zip(&active).any(
            |((later_index, later), is_active)| {
                later_index > index
                    && *is_active
                    && (later.name == arm.name
                        || (arm.exclusive.is_some() && arm.exclusive == later.exclusive))
            },
        );
        if !replaced_later {
            (arm.apply)(paint);
        }
    }
}
