// Responsibility: The typed props value for `<g>` — builder-mirroring ops, applied at spread.

use riode_core::dsl::element::IntoElement;
use riode_core::dsl::prop::{IntoProp, Prop};
use riode_core::dsl::Element;
use riode_core::dsl::ElementRef;
use riode_core::dsl::place::Coord;
use riode_core::foundation::{Alignment, Anchor, Key, Sizing, Transform};
use riode_core::reactive::prop::IntoLength;
use super::imports::ScrollAxis;
use riode_core::input::CursorIcon;
use std::rc::Rc;

use super::GroupElement;

/// A typed bundle of `<g>` props: the value form of the element's setters.
///
/// The type is the contract: only a `GroupElement` can receive it, so a
/// `GroupProps` cannot land on a `<text>` and cannot hold a prop a group
/// does not have. Built through the same fluent names as the element's own
/// attributes, so one error surface covers both.
///
/// Child flow is not here. `gap`, `gap_x`, `gap_y`, `justify`, `items`, `place`, `cols`,
/// `rows`, `content` and `wrap` belong to `<col>`/`<row>`, which is why they live in
/// [`GroupFlowProps`](super::GroupFlowProps): a bundle spread onto a `<g>` cannot re-arrange
/// the inside of the box any more than an attribute can.
///
/// ```ignore
/// let p = g::props().x(100.0).opacity(0.5);          // builder form
/// let p = g::props! { x: 100.0, opacity: 0.5 };      // literal form
/// <g {..p} />                                        // spread; later attrs win
/// ```
///
/// Ops are stored as clones-able closures (`Rc<dyn Fn>`), so one bundle can
/// spread onto many elements — the shared-props animation case — while every
/// element gets its own copy of each prop value.
#[derive(Clone, Default)]
pub struct GroupProps {
    ops: Vec<Rc<dyn Fn(GroupElement) -> GroupElement>>,
}

impl GroupProps {
    pub fn new() -> Self {
        Self::default()
    }

    /// Applies every stored op to a group builder, in the order the props
    /// were written. This is what a `{..p}` spread expands to.
    pub fn apply_to(&self, builder: GroupElement) -> GroupElement {
        self.ops.iter().fold(builder, |builder, op| op(builder))
    }

    /// Builds the element the bundle describes — the `<g {..p} />` with no
    /// further attributes spelling.
    pub fn build(&self) -> Element {
        self.apply_to(super::build()).into_element()
    }

    fn op(&mut self, apply: impl Fn(GroupElement) -> GroupElement + 'static) {
        self.ops.push(Rc::new(apply));
    }

    /// The extension seam for integration-layer prop families: the facade
    /// installs paint setters here, while this element crate stays independent
    /// of primitive value types.
    pub fn push_op(&mut self, apply: impl Fn(GroupElement) -> GroupElement + 'static) {
        self.op(apply);
    }

    /// Registers one prop op whose value converts through `IntoProp` first,
    /// so a signal or computed stays live and a literal lands static — the
    /// same contract the element's own setter applies.
    fn prop_op<T, P>(
        &mut self,
        value: P,
        set: impl Fn(GroupElement, Prop<T>) -> GroupElement + 'static,
    )
    where
        T: Clone + 'static,
        P: IntoProp<T>,
    {
        let prop = value.into_prop();
        self.op(move |builder| set(builder, prop.clone()));
    }
}

/// One props method per element setter: the name, the value bound, and the
/// setter call — declared once, so the props surface cannot drift from the
/// element's.
///
/// Three kinds: `prop` converts through `IntoProp` (signals stay live), `length` takes
/// [`IntoLength`] — the same, plus a closure returning a number, which `IntoProp` cannot reach — and
/// `value` captures a plain value (copied per application).
macro_rules! group_props_methods {
    (
        prop { $( $name:ident : $bound:ty => $set:ident; )* }
        length { $( $lname:ident => $lset:ident; )* }
        value { $( $vname:ident : $vty:ty => $vset:expr; )* }
        flag { $( $fname:ident => $fset:ident; )* }
    ) => {
        impl GroupProps {
            $(
                pub fn $name(self, value: $bound) -> Self {
                    let mut out = self;
                    out.prop_op(value, |b, v| b.$set(v));
                    out
                }
            )*
            $(
                pub fn $lname(self, value: impl IntoLength) -> Self {
                    let mut out = self;
                    out.prop_op(value.into_length(), |b, v| b.$lset(v));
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
            $(
                pub fn $fname(self) -> Self {
                    let mut out = self;
                    out.op(|b: GroupElement| b.$fset());
                    out
                }
            )*
        }
    };
}

group_props_methods! {
    prop {
        w : impl IntoProp<Sizing> => w;
        h : impl IntoProp<Sizing> => h;
        z : impl IntoProp<i32> => z;
        transform : impl IntoProp<Transform> => transform;
        visible : impl IntoProp<bool> => visible;
    }
    length {
        x => x;
        y => y;
        scroll_offset_x => scroll_offset_x;
        scroll_offset_y => scroll_offset_y;
    }
    value {
        clip : bool => |b: GroupElement, v| b.clip(v);
        clip_x : bool => |b: GroupElement, v| b.clip_x(v);
        clip_y : bool => |b: GroupElement, v| b.clip_y(v);
        cursor : CursorIcon => |b: GroupElement, v| b.cursor(v);
        role : riode_core::a11y::Role => |b: GroupElement, v| b.role(v);
        label : String => |b: GroupElement, v| b.label(v);
        tab_index : i32 => |b: GroupElement, v| b.tab_index(v);
        absolute : bool => |b: GroupElement, v| b.absolute(v);
        aspect_ratio : Option<f32> => |b: GroupElement, v| b.aspect_ratio(v);
        self_align : Alignment => |b: GroupElement, v| b.self_align(v);
        // The six placement coordinates. `Coord` is not an `f32`: it may carry the handle of the
        // box it follows, which is what lets the layout order the two boxes in one pass.
        left : Coord => |b: GroupElement, v| b.left(v);
        right : Coord => |b: GroupElement, v| b.right(v);
        top : Coord => |b: GroupElement, v| b.top(v);
        bottom : Coord => |b: GroupElement, v| b.bottom(v);
        center_x : Coord => |b: GroupElement, v| b.center_x(v);
        center_y : Coord => |b: GroupElement, v| b.center_y(v);
        self_justify : Alignment => |b: GroupElement, v| b.self_justify(v);
        self_place : Alignment => |b: GroupElement, v| b.self_place(v);
        share_rows : String => |b: GroupElement, v| b.share_rows(v);
        share_cols : String => |b: GroupElement, v| b.share_cols(v);
        span : riode_core::foundation::Span => |b: GroupElement, v| b.span(v);
        at : riode_core::foundation::At => |b: GroupElement, v| b.at(v);
        anchor : Anchor => |b: GroupElement, v| b.anchor(v);
        p : f32 => |b: GroupElement, v| b.p(v);
        m : f32 => |b: GroupElement, v| b.m(v);
        px : f32 => |b: GroupElement, v| b.px(v);
        py : f32 => |b: GroupElement, v| b.py(v);
        min_w : f32 => |b: GroupElement, v| b.min_w(v);
        max_w : f32 => |b: GroupElement, v| b.max_w(v);
        min_h : f32 => |b: GroupElement, v| b.min_h(v);
        max_h : f32 => |b: GroupElement, v| b.max_h(v);
        scroll : ScrollAxis => |b: GroupElement, v| b.scroll(v);
        transition : riode_core::anim::Transition => |b: GroupElement, v| b.transition(v);
        exit : String => |b: GroupElement, v| b.exit(v);
        layout_id : String => |b: GroupElement, v| b.layout_id(v);
        layout_motion : String => |b: GroupElement, v| b.layout_motion(v);
        enter : String => |b: GroupElement, v| b.enter(v);
        key : Key => |b: GroupElement, v| b.key(v);
        bind_ref : ElementRef => |b: GroupElement, v| b.bind_ref(v);
    }
    flag {
        col => col;
        row => row;
    }
}
