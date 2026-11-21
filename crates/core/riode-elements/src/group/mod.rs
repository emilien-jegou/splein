// Responsibility: Declarative flex container element representation and base properties.

pub mod handlers;
pub mod shorthands;

pub use handlers::{Behavior, GroupHandlers};
pub use shorthands::GroupShorthands;

pub use riode_core::dsl::{flatten_segments, index_keyed_list, keyed_list, ChildSegment};

use riode_core::dsl::core_props::CoreProps;
use riode_core::dsl::element::{Element, IntoChildList, IntoElement};
use riode_core::dsl::element_ref::ElementRef;
use riode_core::dsl::group_def::GroupDef;
use riode_core::foundation::*;
use riode_core::input::{HandlerSet, HitTest};
use riode_core::reactive::prop::{IntoProp, Prop};
use riode_core::tree::binding::DynamicBindings;
use riode_core::tree::pose::PoseBindings;
use std::rc::Rc;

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
    pub x: Option<Prop<f32>>,
    pub y: Option<Prop<f32>>,
    pub scroll: Option<crate::scroll::ScrollAxis>,
    pub scrollable: bool,
    pub overscroll: f32,
    pub isolate_children: bool,
    pub scroll_offset_x: Option<Prop<f32>>,
    pub scroll_offset_y: Option<Prop<f32>>,
    pub element_ref: Option<ElementRef>,
    pub handlers: HandlerSet,
    pub hit_test: HitTest,
    pub child_segments: Vec<ChildSegment>,
}

pub fn group() -> GroupElement {
    GroupElement::default()
}

pub fn build() -> GroupElement {
    group()
}

impl GroupElement {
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
    pub fn transform<P: IntoProp<Transform>>(mut self, t: P) -> Self {
        self.transform = Some(t.into_prop());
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
    pub fn margin(mut self, m: impl Into<Margin>) -> Self {
        self.margin = self.margin.merged(m.into());
        self
    }
    pub fn padding(mut self, p: impl Into<Padding>) -> Self {
        self.padding = self.padding.merged(p.into());
        self
    }
    pub fn clip(mut self, c: bool) -> Self {
        self.clip = c;
        self
    }
    pub fn is_overlay(mut self, on: bool) -> Self {
        self.is_overlay = on;
        self
    }
    pub fn absolute(mut self, on: bool) -> Self {
        self.is_absolute = on;
        self
    }
    pub fn anchor(mut self, a: impl Into<Anchor>) -> Self {
        self.anchor = Some(a.into());
        self.is_absolute = true;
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
    pub fn scroll(mut self, axis: crate::scroll::ScrollAxis) -> Self {
        self.scroll = Some(axis);
        self
    }
    pub fn scrollable(mut self, s: bool) -> Self {
        self.scrollable = s;
        self
    }
    pub fn overscroll(mut self, px: f32) -> Self {
        self.overscroll = px.max(0.0);
        self
    }
    pub fn isolate_children(mut self, on: bool) -> Self {
        self.isolate_children = on;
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
    pub fn direction(mut self, d: impl Into<Direction>) -> Self {
        self.layout.direction = d.into();
        self
    }
    pub fn alignment(mut self, a: impl Into<Alignment>) -> Self {
        self.layout.alignment = a.into();
        self
    }
    pub fn distribution(mut self, d: impl Into<Distribution>) -> Self {
        self.layout.distribution = d.into();
        self
    }
    pub fn flow_wrap(mut self, w: impl Into<FlowWrap>) -> Self {
        self.layout.flow_wrap = w.into();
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

        let (z_val, dyn_z) = match &self.z_index {
            Some(Prop::Static(z)) => (*z, None),
            Some(dyn_p) => (0, dyn_p.dynamic_closure()),
            None => (0, None),
        };

        let (w_val, dyn_w) = match &self.width {
            Some(Prop::Static(w)) => (Some(*w), None),
            Some(dyn_p) => (None, dyn_p.dynamic_closure()),
            None => (None, None),
        };

        let (h_val, dyn_h) = match &self.height {
            Some(Prop::Static(h)) => (Some(*h), None),
            Some(dyn_p) => (None, dyn_p.dynamic_closure()),
            None => (None, None),
        };

        let (tf_val, dyn_tf) = match &self.transform {
            Some(Prop::Static(t)) => (*t, None),
            Some(dyn_p) => (Transform::IDENTITY, dyn_p.dynamic_closure()),
            None => (Transform::IDENTITY, None),
        };

        let (presence_val, dyn_presence) = match &self.presence {
            Some(Prop::Static(p)) => (*p, None),
            Some(dyn_p) => (LayoutPresence::Present, dyn_p.dynamic_closure()),
            None => (LayoutPresence::Present, None),
        };

        let has_dyn_paint = self.material.as_ref().is_some_and(|p| p.is_dynamic())
            || self.shape.as_ref().is_some_and(|p| p.is_dynamic())
            || self.overlay.as_ref().is_some_and(|p| p.is_dynamic())
            || self.effect.as_ref().is_some_and(|p| p.is_dynamic());

        let static_paint = LayerPaint {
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

        let dyn_paint: Option<Rc<dyn Fn() -> LayerPaint>> = if has_dyn_paint {
            let shape_p = self.shape.clone();
            let mat_p = self.material.clone();
            let overlay_p = self.overlay.clone();
            let effect_p = self.effect.clone();
            Some(Rc::new(move || LayerPaint {
                shape: shape_p.as_ref().map(|p| p.evaluate()),
                material: mat_p.as_ref().map(|p| p.evaluate()),
                overlay: overlay_p.as_ref().map(|p| p.evaluate()),
                effect: effect_p.as_ref().map(|p| p.evaluate()),
            }))
        } else {
            None
        };

        let dyn_scroll_x = self
            .scroll_offset_x
            .as_ref()
            .and_then(|p| p.dynamic_closure());
        let dyn_scroll_y = self
            .scroll_offset_y
            .as_ref()
            .and_then(|p| p.dynamic_closure());
        // Pose position (x/y) is its own translation family — it lands in
        // `update_transform` behind the declared base, never in layout.
        let pose = PoseBindings {
            x: self.x.as_ref().and_then(|p| p.dynamic_closure()),
            y: self.y.as_ref().and_then(|p| p.dynamic_closure()),
            scale: None,
            rotation: None,
        };
        let pose = if pose.is_bound() { Some(pose) } else { None };

        let bindings = DynamicBindings {
            width: dyn_w,
            height: dyn_h,
            content: None,
            transform: dyn_tf,
            paint: dyn_paint,
            presence: dyn_presence,
            z_index: dyn_z,
            pose,
            scroll_offset_x: dyn_scroll_x,
            scroll_offset_y: dyn_scroll_y,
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
        }
    }
}

impl IntoElement for GroupElement {
    fn into_element(self) -> Element {
        self.into_def().into_element()
    }
}
