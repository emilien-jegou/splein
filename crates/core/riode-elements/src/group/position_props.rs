// Responsibility: The positional passthrough bundle a component spreads onto its box —
// w/h, margins, and parent-relative placement, nothing that touches the component's
// own layout.

use riode_core::dsl::prop::{IntoProp, Prop};
use riode_core::foundation::Sizing;
use std::rc::Rc;

use super::GroupElement;

/// A typed bundle of strictly positional `<g>` props.
///
/// This is the explicit form of T5.6's passthrough: a component that wants
/// callers to reach its box takes `props: GroupPositionProps` and spreads it
/// onto its own `<g {..props}>`. The bundle carries only facts about where
/// the box sits in its parent — `w`/`h`, the margins, and absolute
/// placement. It deliberately carries nothing that re-arranges the
/// component's children (`col`/`row`, `gap`, `p`, `justify`, `align`) and no
/// paint or stage props (`fill`, `shadow`, … — T5.7's marker channel), so a
/// caller can place a component but never re-layout or repaint its insides.
///
/// Ops are stored as clones-able closures, the same shape as [`GroupProps`],
/// so one bundle can spread onto many elements.
#[derive(Clone, Default)]
pub struct GroupPositionProps {
    ops: Vec<Rc<dyn Fn(GroupElement) -> GroupElement>>,
}

impl GroupPositionProps {
    pub fn new() -> Self {
        Self::default()
    }

    /// Applies every stored op to a group builder, in the order the props
    /// were written. This is what a `{..props}` spread expands to.
    pub fn apply_to(&self, builder: GroupElement) -> GroupElement {
        self.ops.iter().fold(builder, |builder, op| op(builder))
    }

    fn op(&mut self, apply: impl Fn(GroupElement) -> GroupElement + 'static) {
        self.ops.push(Rc::new(apply));
    }

    fn prop_op<T, P>(&mut self, value: P, set: impl Fn(GroupElement, Prop<T>) -> GroupElement + 'static)
    where
        T: Clone + 'static,
        P: IntoProp<T>,
    {
        let prop = value.into_prop();
        self.op(move |builder| set(builder, prop.clone()));
    }
}

/// One method per positional element setter, mirroring the `<g>` names so one
/// error surface covers both.
macro_rules! group_position_props_methods {
    (prop { $( $name:ident : $bound:ty => $set:ident; )* }
     value { $( $vname:ident : $vty:ty => $vset:expr; )* }) => {
        impl GroupPositionProps {
            $(
                pub fn $name(self, value: $bound) -> Self {
                    let mut out = self;
                    out.prop_op(value, |b, v| b.$set(v));
                    out
                }
            )*
            $(
                pub fn $vname(self, value: $vty) -> Self {
                    let mut out = self;
                    {
                        let value = value.clone();
                        out.op(move |b: GroupElement| { let b = ($vset)(b, value.clone()); b })
                    };
                    out
                }
            )*
        }
    };
}

group_position_props_methods! {
    prop {
        w : impl IntoProp<Sizing> => w;
        h : impl IntoProp<Sizing> => h;
        x : impl IntoProp<f32> => x;
        y : impl IntoProp<f32> => y;
        z : impl IntoProp<i32> => z;
    }
    value {
        m : f32 => |b: GroupElement, v| b.m(v);
        mx : f32 => |b: GroupElement, v| b.mx(v);
        my : f32 => |b: GroupElement, v| b.my(v);
        mt : f32 => |b: GroupElement, v| b.mt(v);
        mr : f32 => |b: GroupElement, v| b.mr(v);
        mb : f32 => |b: GroupElement, v| b.mb(v);
        ml : f32 => |b: GroupElement, v| b.ml(v);
        absolute : bool => |b: GroupElement, v| b.absolute(v);
    }
}
