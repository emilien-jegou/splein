// Responsibility: Declarative flex container element representation and base properties.

pub mod handlers;
pub mod shorthands;
pub mod syntax;

pub use handlers::{Behavior, GroupHandlers};
pub use shorthands::GroupShorthands;

pub use riode_core::dsl::{flatten_segments, index_keyed_list, keyed_list, ChildSegment};

use riode_core::dsl::core_props::CoreProps;
use riode_core::dsl::element::{Element, IntoChildList, IntoElement};
use riode_core::dsl::element_ref::ElementRef;
use riode_core::dsl::group_def::GroupDef;
use riode_core::dsl::{ExposedAttribute, GroupViewProp};
use riode_core::foundation::*;
use riode_core::input::{HandlerSet, HitTest};
use riode_core::reactive::prop::{IntoProp, IntoPropValue, Prop};
use riode_core::tree::binding::{DynamicBindings, DynamicGroupLayout};
use riode_core::tree::pose::PoseBindings;
use std::rc::Rc;

#[derive(Clone)]
struct GroupPropEntry {
    order: u32,
    name: &'static str,
    exclusive: Option<&'static str>,
    sequence: usize,
    dynamic: bool,
    active: Option<Rc<dyn Fn() -> bool>>,
    apply: Rc<dyn Fn(&mut LayerPaint)>,
}

type ConditionalLayoutAction = (Rc<dyn Fn() -> bool>, Rc<dyn Fn(&mut DynamicGroupLayout)>);

fn apply_prop_entries(entries: &[GroupPropEntry], paint: &mut LayerPaint) {
    let active_entries = entries
        .iter()
        .map(|entry| entry.active.as_ref().is_none_or(|active| active()))
        .collect::<Vec<_>>();

    for (index, entry) in entries.iter().enumerate() {
        if !active_entries[index] {
            continue;
        }
        let replaced_later = entries
            .iter()
            .zip(&active_entries)
            .any(|(later, is_active)| {
                let same_identity = later.name == entry.name;
                let same_exclusive_group =
                    entry.exclusive.is_some() && entry.exclusive == later.exclusive;
                (same_identity || same_exclusive_group)
                    && later.sequence > entry.sequence
                    && *is_active
            });
        if !replaced_later {
            (entry.apply)(paint);
        }
    }
}

#[derive(Clone, Default)]
pub struct GroupElement {
    pub key: Option<Key>,
    pub width: Option<Prop<Size>>,
    pub height: Option<Prop<Size>>,
    pub transform: Option<Prop<Transform>>,
    pub shape: Option<Prop<ShapeContainer>>,
    pub material: Option<Prop<Material>>,
    pub overlay: Option<Prop<Overlay>>,
    pub effect: Option<Prop<Effect>>,
    pub layout: LayoutConfig,
    pub margin: Margin,
    pub padding: Padding,
    pub clip: bool,
    pub is_absolute: bool,
    pub is_overlay: bool,
    pub has_layer: bool,
    pub anchor: Option<Anchor>,
    pub aspect_ratio: Option<f32>,
    pub z_index: Option<Prop<i32>>,
    pub presence: Option<Prop<LayoutPresence>>,
    conditional_visibility: Vec<(Rc<dyn Fn() -> bool>, Prop<bool>)>,
    conditional_width: Vec<(Rc<dyn Fn() -> bool>, Prop<Size>)>,
    conditional_height: Vec<(Rc<dyn Fn() -> bool>, Prop<Size>)>,
    conditional_z_index: Vec<(Rc<dyn Fn() -> bool>, Prop<i32>)>,
    conditional_transform: Vec<(Rc<dyn Fn() -> bool>, Prop<Transform>)>,
    pub x: Option<Prop<f32>>,
    pub y: Option<Prop<f32>>,
    conditional_x: Vec<(Rc<dyn Fn() -> bool>, Prop<f32>)>,
    conditional_y: Vec<(Rc<dyn Fn() -> bool>, Prop<f32>)>,
    pub scroll: Option<crate::scroll::ScrollAxis>,
    pub scrollable: bool,
    pub overscroll: f32,
    pub isolate_children: bool,
    pub scroll_offset_x: Option<Prop<f32>>,
    pub scroll_offset_y: Option<Prop<f32>>,
    conditional_scroll_offset_x: Vec<(Rc<dyn Fn() -> bool>, Prop<f32>)>,
    conditional_scroll_offset_y: Vec<(Rc<dyn Fn() -> bool>, Prop<f32>)>,
    conditional_layout: Vec<ConditionalLayoutAction>,
    pub element_ref: Option<ElementRef>,
    pub handlers: HandlerSet,
    pub hit_test: HitTest,
    pub child_segments: Vec<ChildSegment>,
    prop_entries: Vec<GroupPropEntry>,
    exposed_attributes: Vec<ExposedAttribute>,
}

pub fn group() -> GroupElement {
    GroupElement::default()
}

pub fn build() -> GroupElement {
    group()
}

impl GroupElement {
    pub(super) fn push_conditional_layout(
        &mut self,
        condition: impl Fn() -> bool + 'static,
        apply: impl Fn(&mut DynamicGroupLayout) + 'static,
    ) {
        self.conditional_layout
            .push((Rc::new(condition), Rc::new(apply)));
    }

    /// Exposes a user-defined value to inline conditions and inspection.
    pub fn expose<T: Clone + 'static>(
        mut self,
        name: impl Into<String>,
        value: impl IntoPropValue<T>,
    ) -> Self {
        self.exposed_attributes
            .push(ExposedAttribute::new(name, value.into_prop_value()));
        self
    }

    pub fn key<K: Into<Key>>(mut self, k: K) -> Self {
        self.key = Some(k.into());
        self
    }
    pub fn width<P: IntoProp<Size>>(mut self, p: P) -> Self {
        self.width = Some(p.into_prop());
        self
    }
    pub fn height<P: IntoProp<Size>>(mut self, p: P) -> Self {
        self.height = Some(p.into_prop());
        self
    }
    /// Adds a conditional width assignment. Later active assignments win;
    /// when none are active, the ordinary width (or `fit`) is retained.
    pub fn width_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        width: impl IntoProp<Size>,
    ) -> Self {
        self.conditional_width
            .push((Rc::new(condition), width.into_prop()));
        self
    }
    /// Adds a conditional height assignment. Later active assignments win;
    /// when none are active, the ordinary height (or `fit`) is retained.
    pub fn height_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        height: impl IntoProp<Size>,
    ) -> Self {
        self.conditional_height
            .push((Rc::new(condition), height.into_prop()));
        self
    }
    /// Adds a conditional stacking-order assignment. Later active assignments
    /// win; when none are active, the ordinary z-index (or zero) is retained.
    pub fn z_index_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        z_index: impl IntoProp<i32>,
    ) -> Self {
        self.conditional_z_index
            .push((Rc::new(condition), z_index.into_prop()));
        self
    }
    pub fn transform<P: IntoProp<Transform>>(mut self, t: P) -> Self {
        self.transform = Some(t.into_prop());
        self
    }
    /// Adds a conditional transform assignment. Later active assignments win;
    /// when none are active, the ordinary transform (or identity) is retained.
    pub fn transform_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        transform: impl IntoProp<Transform>,
    ) -> Self {
        self.conditional_transform
            .push((Rc::new(condition), transform.into_prop()));
        self
    }
    pub fn shape<P: IntoProp<ShapeContainer>>(mut self, s: P) -> Self {
        self.shape = Some(s.into_prop());
        self
    }
    pub fn material<P: IntoProp<Material>>(mut self, m: P) -> Self {
        self.material = Some(m.into_prop());
        self
    }
    pub fn overlay<P: IntoProp<Overlay>>(mut self, o: P) -> Self {
        self.overlay = Some(o.into_prop());
        self
    }
    pub fn effect<P: IntoProp<Effect>>(mut self, e: P) -> Self {
        self.effect = Some(e.into_prop());
        self
    }
    /// Adds a typed named property to this group.
    ///
    /// Properties are applied in `(ORDER, NAME)` order, independently of the
    /// order of calls in the view source. The marker type is resolved by Rust,
    /// so the macro does not need a registry of imported props.
    pub fn prop<P: GroupViewProp>(self, args: impl IntoPropValue<P::Args>) -> Self {
        self.prop_with::<P>(args.into_prop_value())
    }

    /// Adds a reactive named property. The argument producer is evaluated
    /// under the group's paint subscriber when the runtime refreshes paint.
    pub fn prop_dynamic<P: GroupViewProp>(self, args: Prop<P::Args>) -> Self {
        self.prop_with::<P>(args)
    }

    /// Adds a named prop whose assignment is active while `condition` holds.
    /// Later active assignments to the same prop replace earlier ones.
    pub fn prop_when<P: GroupViewProp>(
        self,
        condition: impl Fn() -> bool + 'static,
        args: impl IntoPropValue<P::Args>,
    ) -> Self {
        self.prop_with_condition::<P>(args.into_prop_value(), Some(Rc::new(condition)))
    }

    fn prop_with<P: GroupViewProp>(self, args: Prop<P::Args>) -> Self {
        self.prop_with_condition::<P>(args, None)
    }

    fn prop_with_condition<P: GroupViewProp>(
        mut self,
        args: Prop<P::Args>,
        active: Option<Rc<dyn Fn() -> bool>>,
    ) -> Self {
        let value = match args {
            Prop::Static(args) => Prop::Static(P::build(args)),
            Prop::Dynamic(f) => Prop::Dynamic(Rc::new(move || P::build(f()))),
            Prop::Context(context) => Prop::Context(context.map(P::build)),
        };
        let dynamic = value.is_dynamic();
        self.prop_entries.push(GroupPropEntry {
            order: P::ORDER,
            name: P::NAME,
            exclusive: P::EXCLUSIVE,
            sequence: self.prop_entries.len(),
            dynamic: dynamic || active.is_some(),
            active,
            apply: Rc::new(move |paint| P::apply(value.evaluate(), paint)),
        });
        self
    }
    pub fn margin(mut self, m: impl Into<Margin>) -> Self {
        self.margin = self.margin.merged(m.into());
        self
    }
    pub fn margin_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        margin: impl Into<Margin>,
    ) -> Self {
        let margin = margin.into();
        self.push_conditional_layout(condition, move |layout| layout.margin = margin);
        self
    }
    pub fn padding(mut self, p: impl Into<Padding>) -> Self {
        self.padding = self.padding.merged(p.into());
        self
    }
    pub fn padding_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        padding: impl Into<Padding>,
    ) -> Self {
        let padding = padding.into();
        self.push_conditional_layout(condition, move |layout| layout.padding = padding);
        self
    }
    pub fn clip(mut self, c: bool) -> Self {
        self.clip = c;
        self
    }
    pub fn clip_when(mut self, condition: impl Fn() -> bool + 'static, clip: bool) -> Self {
        self.push_conditional_layout(condition, move |layout| layout.clip = clip);
        self
    }
    pub fn is_overlay(mut self, on: bool) -> Self {
        self.is_overlay = on;
        self
    }
    pub fn is_overlay_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        is_overlay: bool,
    ) -> Self {
        self.push_conditional_layout(condition, move |layout| layout.is_overlay = is_overlay);
        self
    }
    pub fn absolute(mut self, on: bool) -> Self {
        self.is_absolute = on;
        self
    }
    pub fn absolute_when(mut self, condition: impl Fn() -> bool + 'static, absolute: bool) -> Self {
        self.push_conditional_layout(condition, move |layout| layout.is_absolute = absolute);
        self
    }
    pub fn anchor(mut self, a: impl Into<Anchor>) -> Self {
        self.anchor = Some(a.into());
        self.is_absolute = true;
        self
    }
    pub fn anchor_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        anchor: impl Into<Anchor>,
    ) -> Self {
        let anchor = anchor.into();
        self.push_conditional_layout(condition, move |layout| {
            layout.anchor = Some(anchor);
            layout.is_absolute = true;
        });
        self
    }
    pub fn aspect_ratio(mut self, ratio: impl Into<Option<f32>>) -> Self {
        self.aspect_ratio = ratio.into();
        self
    }
    pub fn aspect_ratio_when(mut self, condition: impl Fn() -> bool + 'static, ratio: f32) -> Self {
        self.push_conditional_layout(condition, move |layout| layout.aspect_ratio = Some(ratio));
        self
    }
    pub fn z_index<P: IntoProp<i32>>(mut self, z: P) -> Self {
        self.z_index = Some(z.into_prop());
        self
    }
    pub fn z<P: IntoProp<i32>>(self, z: P) -> Self {
        self.z_index(z)
    }
    pub fn scroll_offset_x<P: IntoProp<f32>>(mut self, p: P) -> Self {
        self.scroll_offset_x = Some(p.into_prop());
        self
    }
    pub fn scroll_offset_y<P: IntoProp<f32>>(mut self, p: P) -> Self {
        self.scroll_offset_y = Some(p.into_prop());
        self
    }
    /// Adds a conditional horizontal scroll-offset assignment. Later active
    /// assignments win; otherwise the existing offset (or zero) is retained.
    pub fn scroll_offset_x_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        offset: impl IntoProp<f32>,
    ) -> Self {
        self.conditional_scroll_offset_x
            .push((Rc::new(condition), offset.into_prop()));
        self
    }
    /// Adds a conditional vertical scroll-offset assignment. Later active
    /// assignments win; otherwise the existing offset (or zero) is retained.
    pub fn scroll_offset_y_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        offset: impl IntoProp<f32>,
    ) -> Self {
        self.conditional_scroll_offset_y
            .push((Rc::new(condition), offset.into_prop()));
        self
    }
    pub fn scroll(mut self, axis: crate::scroll::ScrollAxis) -> Self {
        self.scroll = Some(axis);
        self
    }
    pub fn scroll_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        axis: crate::scroll::ScrollAxis,
    ) -> Self {
        self.push_conditional_layout(condition, move |layout| {
            layout.clip = true;
            layout.scrollable = true;
            if layout.overscroll == 0.0 {
                layout.overscroll = crate::scroll::DEFAULT_OVERSCROLL;
            }
            match axis {
                crate::scroll::ScrollAxis::Vertical => {
                    layout.layout.direction = Direction::Vertical;
                }
                crate::scroll::ScrollAxis::Horizontal => {
                    layout.layout.direction = Direction::Horizontal;
                }
                crate::scroll::ScrollAxis::Both => {}
            }
        });
        self
    }
    pub fn scrollable(mut self, s: bool) -> Self {
        self.scrollable = s;
        self
    }
    pub fn scrollable_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        scrollable: bool,
    ) -> Self {
        self.push_conditional_layout(condition, move |layout| layout.scrollable = scrollable);
        self
    }
    pub fn overscroll(mut self, px: f32) -> Self {
        self.overscroll = px.max(0.0);
        self
    }
    pub fn overscroll_when(mut self, condition: impl Fn() -> bool + 'static, px: f32) -> Self {
        let px = px.max(0.0);
        self.push_conditional_layout(condition, move |layout| layout.overscroll = px);
        self
    }
    pub fn isolate_children(mut self, on: bool) -> Self {
        self.isolate_children = on;
        self
    }
    pub fn isolate_children_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        isolate: bool,
    ) -> Self {
        self.push_conditional_layout(condition, move |layout| layout.isolate_children = isolate);
        self
    }
    pub fn x<P: IntoProp<f32>>(mut self, v: P) -> Self {
        self.x = Some(v.into_prop());
        self
    }
    pub fn y<P: IntoProp<f32>>(mut self, v: P) -> Self {
        self.y = Some(v.into_prop());
        self
    }
    /// Adds a conditional x-position assignment. Later active assignments win;
    /// when none are active, the ordinary x-position (or zero) is retained.
    pub fn x_when(mut self, condition: impl Fn() -> bool + 'static, x: impl IntoProp<f32>) -> Self {
        self.conditional_x.push((Rc::new(condition), x.into_prop()));
        self
    }
    /// Adds a conditional y-position assignment. Later active assignments win;
    /// when none are active, the ordinary y-position (or zero) is retained.
    pub fn y_when(mut self, condition: impl Fn() -> bool + 'static, y: impl IntoProp<f32>) -> Self {
        self.conditional_y.push((Rc::new(condition), y.into_prop()));
        self
    }
    pub fn direction(mut self, d: impl Into<Direction>) -> Self {
        self.layout.direction = d.into();
        self
    }
    pub fn direction_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        direction: impl Into<Direction>,
    ) -> Self {
        let direction = direction.into();
        self.push_conditional_layout(condition, move |layout| layout.layout.direction = direction);
        self
    }
    pub fn alignment(mut self, a: impl Into<Alignment>) -> Self {
        self.layout.alignment = a.into();
        self
    }
    pub fn alignment_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        alignment: impl Into<Alignment>,
    ) -> Self {
        let alignment = alignment.into();
        self.push_conditional_layout(condition, move |layout| layout.layout.alignment = alignment);
        self
    }
    pub fn distribution(mut self, d: impl Into<Distribution>) -> Self {
        self.layout.distribution = d.into();
        self
    }
    pub fn distribution_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        distribution: impl Into<Distribution>,
    ) -> Self {
        let distribution = distribution.into();
        self.push_conditional_layout(condition, move |layout| {
            layout.layout.distribution = distribution
        });
        self
    }
    pub fn flow_wrap(mut self, w: impl Into<FlowWrap>) -> Self {
        self.layout.flow_wrap = w.into();
        self
    }
    pub fn flow_wrap_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        flow_wrap: impl Into<FlowWrap>,
    ) -> Self {
        let flow_wrap = flow_wrap.into();
        self.push_conditional_layout(condition, move |layout| layout.layout.flow_wrap = flow_wrap);
        self
    }
    pub fn layout_presence<P: IntoProp<LayoutPresence>>(mut self, p: P) -> Self {
        self.presence = Some(p.into_prop());
        self
    }
    pub fn visible<P: IntoProp<bool>>(mut self, v: P) -> Self {
        let to_presence = |on: bool| {
            if on {
                LayoutPresence::Present
            } else {
                LayoutPresence::Absent
            }
        };
        self.presence = Some(match v.into_prop() {
            Prop::Static(on) => Prop::Static(to_presence(on)),
            Prop::Dynamic(f) => Prop::Dynamic(Rc::new(move || to_presence(f()))),
            Prop::Context(m) => Prop::Context(m.map(to_presence)),
        });
        self
    }
    /// Adds a conditional visibility assignment. Later active assignments win;
    /// when none are active, the ordinary presence value is retained.
    pub fn visible_when(
        mut self,
        condition: impl Fn() -> bool + 'static,
        visible: impl IntoPropValue<bool>,
    ) -> Self {
        self.conditional_visibility
            .push((Rc::new(condition), visible.into_prop_value()));
        self
    }
    pub fn material_opt(mut self, e: Option<Material>) -> Self {
        if let Some(m) = e {
            self.material = Some(m.into_prop());
        }
        self
    }
    pub fn bind_ref(mut self, handle: ElementRef) -> Self {
        self.element_ref = Some(handle);
        self
    }
    pub fn hit_test(mut self, policy: HitTest) -> Self {
        self.hit_test = policy;
        self
    }
    pub fn attach<B: Behavior>(self, behavior: B) -> Self {
        behavior.attach(self)
    }
    pub fn child_segments(mut self, segments: Vec<ChildSegment>) -> Self {
        self.child_segments = segments;
        self
    }
    pub fn children<C: IntoChildList>(mut self, c: C) -> Self {
        self.child_segments
            .push(ChildSegment::Static(c.into_child_list()));
        self
    }
    pub fn child<C: IntoChildList>(self, c: C) -> Self {
        self.children(c)
    }
    pub fn children_of(mut self, build: impl Fn() -> Vec<Element> + 'static) -> Self {
        self.child_segments
            .push(ChildSegment::Dynamic(Rc::new(build)));
        self
    }

    pub fn has_dynamic_segments(&self) -> bool {
        self.child_segments
            .iter()
            .any(|s| matches!(s, ChildSegment::Dynamic(_)))
    }

    pub fn into_def(self) -> GroupDef {
        let has_dyn_kids = self.has_dynamic_segments();

        let (mut z_val, mut dyn_z) = match &self.z_index {
            Some(Prop::Static(z)) => (*z, None),
            Some(dyn_p) => (0, dyn_p.dynamic_closure()),
            None => (0, None),
        };
        if !self.conditional_z_index.is_empty() {
            let base = self.z_index.clone();
            let assignments = self.conditional_z_index.clone();
            z_val = 0;
            dyn_z = Some(Rc::new(move || {
                assignments
                    .iter()
                    .rev()
                    .find(|(condition, _)| condition())
                    .map(|(_, z_index)| z_index.evaluate())
                    .unwrap_or_else(|| base.as_ref().map(Prop::evaluate).unwrap_or(0))
            }));
        }

        let (mut w_val, mut dyn_w) = match &self.width {
            Some(Prop::Static(w)) => (Some(*w), None),
            Some(dyn_p) => (None, dyn_p.dynamic_closure()),
            None => (None, None),
        };
        if !self.conditional_width.is_empty() {
            let base = self.width.clone();
            let assignments = self.conditional_width.clone();
            w_val = None;
            dyn_w = Some(Rc::new(move || {
                assignments
                    .iter()
                    .rev()
                    .find(|(condition, _)| condition())
                    .map(|(_, width)| width.evaluate())
                    .unwrap_or_else(|| base.as_ref().map(Prop::evaluate).unwrap_or(Size::Fit))
            }));
        }

        let (mut h_val, mut dyn_h) = match &self.height {
            Some(Prop::Static(h)) => (Some(*h), None),
            Some(dyn_p) => (None, dyn_p.dynamic_closure()),
            None => (None, None),
        };
        if !self.conditional_height.is_empty() {
            let base = self.height.clone();
            let assignments = self.conditional_height.clone();
            h_val = None;
            dyn_h = Some(Rc::new(move || {
                assignments
                    .iter()
                    .rev()
                    .find(|(condition, _)| condition())
                    .map(|(_, height)| height.evaluate())
                    .unwrap_or_else(|| base.as_ref().map(Prop::evaluate).unwrap_or(Size::Fit))
            }));
        }

        let (mut tf_val, mut dyn_tf) = match &self.transform {
            Some(Prop::Static(t)) => (*t, None),
            Some(dyn_p) => (Transform::IDENTITY, dyn_p.dynamic_closure()),
            None => (Transform::IDENTITY, None),
        };
        if !self.conditional_transform.is_empty() {
            let base = self.transform.clone();
            let assignments = self.conditional_transform.clone();
            tf_val = Transform::IDENTITY;
            dyn_tf = Some(Rc::new(move || {
                assignments
                    .iter()
                    .rev()
                    .find(|(condition, _)| condition())
                    .map(|(_, transform)| transform.evaluate())
                    .unwrap_or_else(|| {
                        base.as_ref()
                            .map(Prop::evaluate)
                            .unwrap_or(Transform::IDENTITY)
                    })
            }));
        }

        let (mut presence_val, mut dyn_presence) = match &self.presence {
            Some(Prop::Static(p)) => (*p, None),
            Some(dyn_p) => (LayoutPresence::Present, dyn_p.dynamic_closure()),
            None => (LayoutPresence::Present, None),
        };
        if !self.conditional_visibility.is_empty() {
            let base = self.presence.clone();
            let assignments = self.conditional_visibility.clone();
            dyn_presence = Some(Rc::new(move || {
                assignments
                    .iter()
                    .rev()
                    .find(|(condition, _)| condition())
                    .map(|(_, visible)| {
                        if visible.evaluate() {
                            LayoutPresence::Present
                        } else {
                            LayoutPresence::Absent
                        }
                    })
                    .unwrap_or_else(|| {
                        base.as_ref()
                            .map(Prop::evaluate)
                            .unwrap_or(LayoutPresence::Present)
                    })
            }));
            presence_val = LayoutPresence::Present;
        }

        let mut prop_entries = self.prop_entries.clone();
        prop_entries.sort_by_key(|entry| (entry.order, entry.name));
        let has_dyn_paint = self.material.as_ref().is_some_and(|p| p.is_dynamic())
            || self.shape.as_ref().is_some_and(|p| p.is_dynamic())
            || self.overlay.as_ref().is_some_and(|p| p.is_dynamic())
            || self.effect.as_ref().is_some_and(|p| p.is_dynamic())
            || prop_entries.iter().any(|entry| entry.dynamic);

        let mut static_paint = LayerPaint {
            shape: self.shape.as_ref().and_then(|p| match p {
                Prop::Static(s) => Some(s.clone()),
                _ => None,
            }),
            material: self.material.as_ref().and_then(|p| match p {
                Prop::Static(m) => Some(m.clone()),
                _ => None,
            }),
            overlay: self.overlay.as_ref().and_then(|p| match p {
                Prop::Static(o) => Some(o.clone()),
                _ => None,
            }),
            effect: self.effect.as_ref().and_then(|p| match p {
                Prop::Static(e) => Some(e.clone()),
                _ => None,
            }),
        };
        if !has_dyn_paint {
            apply_prop_entries(&prop_entries, &mut static_paint);
        }

        let dyn_paint: Option<Rc<dyn Fn() -> LayerPaint>> = if has_dyn_paint {
            let shape_p = self.shape.clone();
            let mat_p = self.material.clone();
            let overlay_p = self.overlay.clone();
            let effect_p = self.effect.clone();
            Some(Rc::new(move || {
                let mut paint = LayerPaint {
                    shape: shape_p.as_ref().map(|p| p.evaluate()),
                    material: mat_p.as_ref().map(|p| p.evaluate()),
                    overlay: overlay_p.as_ref().map(|p| p.evaluate()),
                    effect: effect_p.as_ref().map(|p| p.evaluate()),
                };
                apply_prop_entries(&prop_entries, &mut paint);
                paint
            }))
        } else {
            None
        };

        let mut dyn_scroll_x = self
            .scroll_offset_x
            .as_ref()
            .and_then(|p| p.dynamic_closure());
        if !self.conditional_scroll_offset_x.is_empty() {
            let base = self.scroll_offset_x.clone();
            let assignments = self.conditional_scroll_offset_x.clone();
            dyn_scroll_x = Some(Rc::new(move || {
                assignments
                    .iter()
                    .rev()
                    .find(|(condition, _)| condition())
                    .map(|(_, offset)| offset.evaluate())
                    .unwrap_or_else(|| base.as_ref().map(Prop::evaluate).unwrap_or(0.0))
            }));
        }
        let mut dyn_scroll_y = self
            .scroll_offset_y
            .as_ref()
            .and_then(|p| p.dynamic_closure());
        if !self.conditional_scroll_offset_y.is_empty() {
            let base = self.scroll_offset_y.clone();
            let assignments = self.conditional_scroll_offset_y.clone();
            dyn_scroll_y = Some(Rc::new(move || {
                assignments
                    .iter()
                    .rev()
                    .find(|(condition, _)| condition())
                    .map(|(_, offset)| offset.evaluate())
                    .unwrap_or_else(|| base.as_ref().map(Prop::evaluate).unwrap_or(0.0))
            }));
        }
        // Pose position (x/y) is its own translation family — it lands in
        // `update_transform` behind the declared base, never in layout.
        let mut pose_x = self.x.as_ref().and_then(|p| p.dynamic_closure());
        if !self.conditional_x.is_empty() {
            let base = self.x.clone();
            let assignments = self.conditional_x.clone();
            pose_x = Some(Rc::new(move || {
                assignments
                    .iter()
                    .rev()
                    .find(|(condition, _)| condition())
                    .map(|(_, x)| x.evaluate())
                    .unwrap_or_else(|| base.as_ref().map(Prop::evaluate).unwrap_or(0.0))
            }));
        }
        let mut pose_y = self.y.as_ref().and_then(|p| p.dynamic_closure());
        if !self.conditional_y.is_empty() {
            let base = self.y.clone();
            let assignments = self.conditional_y.clone();
            pose_y = Some(Rc::new(move || {
                assignments
                    .iter()
                    .rev()
                    .find(|(condition, _)| condition())
                    .map(|(_, y)| y.evaluate())
                    .unwrap_or_else(|| base.as_ref().map(Prop::evaluate).unwrap_or(0.0))
            }));
        }
        let pose = PoseBindings {
            x: pose_x,
            y: pose_y,
            scale: None,
            rotation: None,
        };
        let pose = if pose.is_bound() { Some(pose) } else { None };

        let has_conditional_group_layout = !self.conditional_layout.is_empty();
        let group_layout = has_conditional_group_layout.then(|| {
            let base = DynamicGroupLayout {
                margin: self.margin,
                padding: self.padding,
                layout: self.layout,
                clip: self.clip,
                is_absolute: self.is_absolute,
                anchor: self.anchor,
                aspect_ratio: self.aspect_ratio,
                scrollable: self.scrollable,
                overscroll: self.overscroll,
                isolate_children: self.isolate_children,
                is_overlay: self.is_overlay,
            };
            let conditional_layout = self.conditional_layout.clone();
            Rc::new(move || {
                let mut current = base.clone();
                for (condition, apply) in &conditional_layout {
                    if condition() {
                        apply(&mut current);
                    }
                }
                current
            }) as Rc<dyn Fn() -> DynamicGroupLayout>
        });

        let bindings = DynamicBindings {
            width: dyn_w,
            height: dyn_h,
            content: None,
            primitive_paint: None,
            transform: dyn_tf,
            paint: dyn_paint,
            presence: dyn_presence,
            z_index: dyn_z,
            pose,
            scroll_offset_x: dyn_scroll_x,
            scroll_offset_y: dyn_scroll_y,
            group_layout,
            children: if has_dyn_kids {
                Some(self.child_segments.clone())
            } else {
                None
            },
        };

        GroupDef {
            key: self.key,
            core: CoreProps {
                z: z_val,
                margin: self.margin,
            },
            width: w_val,
            height: h_val,
            transform: tf_val,
            paint: static_paint,
            layout: self.layout,
            padding: self.padding,
            clip: self.clip,
            is_absolute: self.is_absolute,
            is_overlay: self.is_overlay,
            has_layer: self.has_layer,
            scrollable: self.scrollable,
            isolate_children: self.isolate_children,
            anchor: self.anchor,
            aspect_ratio: self.aspect_ratio,
            presence: presence_val,
            hit_test: self.hit_test,
            handlers: self.handlers,
            element_ref: self.element_ref,
            bindings,
            child_segments: self.child_segments,
            exposed_attributes: self.exposed_attributes,
        }
    }
}

impl IntoElement for GroupElement {
    fn into_element(self) -> Element {
        self.into_def().into_element()
    }
}

#[cfg(test)]
mod conditional_prop_tests {
    use super::*;
    use riode_core::dsl::ApplyGroupProp;
    use std::cell::RefCell;

    #[derive(Clone)]
    struct BlendValue(BlendMode);

    impl ApplyGroupProp for BlendValue {
        fn apply_group(self, paint: &mut LayerPaint) {
            paint.effect = Some(Effect::collect([self.0]));
        }
    }

    #[allow(non_camel_case_types)]
    struct base_shape;

    impl GroupViewProp for base_shape {
        const NAME: &'static str = "base_shape";
        const ORDER: u32 = 10;
        const EXCLUSIVE: Option<&'static str> = Some("shape");
        type Args = BlendMode;
        type Value = BlendValue;

        fn build(mode: Self::Args) -> Self::Value {
            BlendValue(mode)
        }
    }

    #[allow(non_camel_case_types)]
    struct alternate_shape;

    impl GroupViewProp for alternate_shape {
        const NAME: &'static str = "alternate_shape";
        const ORDER: u32 = 10;
        const EXCLUSIVE: Option<&'static str> = Some("shape");
        type Args = BlendMode;
        type Value = BlendValue;

        fn build(mode: Self::Args) -> Self::Value {
            BlendValue(mode)
        }
    }

    #[allow(non_camel_case_types)]
    struct first_order;

    impl GroupViewProp for first_order {
        const NAME: &'static str = "first_order";
        const ORDER: u32 = 10;
        type Args = BlendMode;
        type Value = BlendValue;

        fn build(mode: Self::Args) -> Self::Value {
            BlendValue(mode)
        }
    }

    #[allow(non_camel_case_types)]
    struct later_order;

    impl GroupViewProp for later_order {
        const NAME: &'static str = "later_order";
        const ORDER: u32 = 20;
        type Args = BlendMode;
        type Value = BlendValue;

        fn build(mode: Self::Args) -> Self::Value {
            BlendValue(mode)
        }
    }

    fn composite_mode(group: &GroupElement) -> BlendMode {
        let def = group.clone().into_def();
        let paint = def
            .bindings
            .paint
            .map(|evaluate| evaluate())
            .unwrap_or(def.paint);
        paint
            .effect
            .expect("test prop installs an effect")
            .composite_blend()
    }

    #[test]
    fn prop_paint_order_is_independent_of_declaration_order() {
        let group = GroupElement::default()
            .prop::<later_order>(Prop::Static(BlendMode::Screen))
            .prop::<first_order>(Prop::Static(BlendMode::Multiply));

        assert_eq!(composite_mode(&group), BlendMode::Screen);
    }

    #[test]
    fn conditional_props_restore_base_and_replace_same_or_exclusive_prop() {
        let runtime = Rc::new(RefCell::new(riode_core::reactive::ReactiveRuntime::new()));
        let _ambient = riode_core::reactive::ambient_guard(&runtime);
        let active = riode_core::reactive::Signal::new(Rc::clone(&runtime), false);
        let alternate = riode_core::reactive::Signal::new(runtime, false);
        let active_for_prop = active.clone();
        let alternate_for_prop = alternate.clone();

        let group = GroupElement::default()
            .prop::<base_shape>(Prop::Static(BlendMode::Multiply))
            .prop_when::<base_shape>(
                move || active_for_prop.get(),
                Prop::Static(BlendMode::Lighten),
            )
            .prop_when::<alternate_shape>(
                move || alternate_for_prop.get(),
                Prop::Static(BlendMode::Screen),
            );

        assert_eq!(composite_mode(&group), BlendMode::Multiply);
        active.set(true);
        assert_eq!(composite_mode(&group), BlendMode::Lighten);
        alternate.set(true);
        assert_eq!(composite_mode(&group), BlendMode::Screen);
        alternate.set(false);
        assert_eq!(composite_mode(&group), BlendMode::Lighten);
        active.set(false);
        assert_eq!(composite_mode(&group), BlendMode::Multiply);
    }
}
