// Responsibility: Dynamic property evaluation closures on a layout node.

use crate::foundation::{
    Anchor, Camera, ClipAxes, LayerPaint, LayoutConfig, LayoutPresence, Margin, Padding, Position,
    Sizing, Transform,
};
use crate::tree::kind::PrimitiveDirt;
use crate::tree::style::NodeStyle;
use std::any::Any;
use std::rc::Rc;

/// Erased leaf-config callback: downcasts the leaf config, re-applies the leaf's own bindings and
/// reports how far the change reaches.
pub type PrimitivePaint = Rc<dyn Fn(&mut dyn Any) -> PrimitiveDirt>;

#[derive(Default, Clone)]
pub struct DynamicBindings {
    pub width: Option<Rc<dyn Fn() -> Sizing>>,
    pub height: Option<Rc<dyn Fn() -> Sizing>>,
    /// The box's margin as one rule, when a part of it is live or an arm writes one. The outer twin of
    /// `width`: a margin a caller writes on a component tag merges over what the body stated, so an arm
    /// that goes off withdraws without a rebuild.
    pub margin: Option<Rc<dyn Fn() -> Margin>>,
    pub content: Option<Rc<dyn Fn() -> String>>,
    /// Leaf-owned reactive bindings. Core passes the erased primitive state
    /// through unchanged; each leaf implementation downcasts its own config.
    pub primitive_paint: Option<PrimitivePaint>,
    pub transform: Option<Rc<dyn Fn() -> Transform>>,
    /// The live half of a plane's camera: read on the paint drain, exactly like the transform.
    ///
    /// A camera moves every child's box without touching a single layout field, which is why it
    /// drains with PAINT and never with LAYOUT: a pan is a re-stamp, not a re-solve.
    pub camera: Option<Rc<dyn Fn() -> Camera>>,
    pub paint: Option<Rc<dyn Fn() -> LayerPaint>>,
    pub presence: Option<Rc<dyn Fn() -> LayoutPresence>>,
    /// Whether the node is drawn, when a view computes that. A paint fact, so it drains with PAINT:
    /// toggling it changes no box and re-lays-out nothing.
    pub visible: Option<Rc<dyn Fn() -> bool>>,
    pub z_index: Option<Rc<dyn Fn() -> i32>>,
    pub pose: Option<crate::tree::pose::PoseBindings>,
    /// The box's placement mode as one rule, when a caller's arm writes it: an inert arm states the
    /// box's own mode back, because a mode has no identity value the way a margin or a size has.
    pub position: Option<Rc<dyn Fn() -> Position>>,
    pub scroll_offset_x: Option<Rc<dyn Fn() -> f32>>,
    pub scroll_offset_y: Option<Rc<dyn Fn() -> f32>>,
    /// Dynamic group-owned layout properties authored by the element layer.
    pub group_layout: Option<Rc<dyn Fn() -> DynamicGroupLayout>>,
    pub children: Option<Vec<crate::dsl::children::ChildSegment>>,
}

/// The group-layout fields, stated once for the three shapes they have to take.
///
/// A snapshot ([`DynamicGroupLayout`]), the borrowed writable view of a style
/// ([`ContainerLayoutTarget`]), and the comparison-and-copy between them are three projections of one
/// list. Written out by hand they drift: a field added to the snapshot and forgotten in the writer is
/// a prop that works on mount and freezes on change, which is exactly what the two drains (reconcile's
/// first evaluation and the scheduler's MEASURE arm) used to risk. Here the field is added once and
/// all three follow, and the style's own field names are checked by `of`.
macro_rules! group_layout_fields {
    ($($field:ident : $ty:ty),* $(,)?) => {
        /// Current dynamic value of group layout properties that share the measure / layout
        /// lifecycle. Core owns the storage and invalidation, elements own how conditional
        /// declarations resolve into this snapshot.
        #[derive(Clone, Debug, PartialEq)]
        pub struct DynamicGroupLayout {
            $(pub $field: $ty,)*
        }

        /// The style fields a group-layout binding may rewrite, borrowed from one style.
        pub struct ContainerLayoutTarget<'a> {
            $(pub $field: &'a mut $ty,)*
        }

        impl<'a> ContainerLayoutTarget<'a> {
            /// Borrows every writable field from one style.
            pub fn of(style: &'a mut NodeStyle) -> Self {
                Self { $($field: &mut style.$field,)* }
            }

            /// Writes the snapshot's fields in, reporting whether anything moved.
            pub fn write(&mut self, fresh: &DynamicGroupLayout) -> bool {
                let mut changed = false;
                $(
                    if *self.$field != fresh.$field {
                        *self.$field = fresh.$field.clone();
                        changed = true;
                    }
                )*
                changed
            }
        }
    };
}

group_layout_fields! {
    margin: Margin,
    padding: Padding,
    self_align: Option<crate::foundation::Alignment>,
    self_justify: Option<crate::foundation::Alignment>,
    layout: LayoutConfig,
    clip: ClipAxes,
    position: Position,
    anchor: Option<Anchor>,
    aspect_ratio: Option<f32>,
    scrollable: bool,
    overscroll: f32,
    isolate_children: bool,
    is_overlay: bool,
}

impl DynamicBindings {
    #[inline(always)]
    pub fn has_dimension_bindings(&self) -> bool {
        self.width.is_some()
            || self.height.is_some()
            || self.margin.is_some()
            // A mode change re-flows the box's siblings, exactly as a size change does.
            || self.position.is_some()
            || self.group_layout.is_some()
    }

    #[inline(always)]
    pub fn is_empty(&self) -> bool {
        self.width.is_none()
            && self.height.is_none()
            && self.margin.is_none()
            && self.content.is_none()
            && self.primitive_paint.is_none()
            && self.transform.is_none()
            // A plane's camera is a live binding with no other company: a `<plane camera={signal}>`
            // states nothing else that moves. Leaving it out of this test was why such a plane stored
            // no bindings at all and kept the camera it was built with — the projection never ran.
            && self.camera.is_none()
            && self.paint.is_none()
            && self.presence.is_none()
            && self.position.is_none()
            && self.visible.is_none()
            && self.z_index.is_none()
            && self.pose.as_ref().is_none_or(|p| !p.is_bound())
            && self.scroll_offset_x.is_none()
            && self.scroll_offset_y.is_none()
            && self.group_layout.is_none()
            && self.children.is_none()
    }
}

#[derive(Default, Clone)]
pub struct NodeBindings {
    inner: Option<Rc<DynamicBindings>>,
}

impl NodeBindings {
    pub fn from_store(store: DynamicBindings) -> Self {
        Self {
            inner: Some(Rc::new(store)),
        }
    }

    /// The underlying binding store, for callers merging additional closures.
    #[inline(always)]
    pub fn store(&self) -> Option<&DynamicBindings> {
        self.inner.as_deref()
    }

    #[inline(always)]
    pub fn is_static(&self) -> bool {
        self.inner.as_ref().is_none_or(|b| b.is_empty())
    }

    #[inline(always)]
    pub fn has_children_builder(&self) -> bool {
        self.children_builder().is_some()
    }

    /// Whether this node has dynamic dimension evaluators bound.
    #[inline(always)]
    pub fn has_dimension_bindings(&self) -> bool {
        self.inner
            .as_ref()
            .is_some_and(|b| b.has_dimension_bindings())
    }

    #[inline(always)]
    pub fn children_builder(&self) -> Option<&Vec<crate::dsl::children::ChildSegment>> {
        self.inner.as_deref().and_then(|b| b.children.as_ref())
    }

    #[inline]
    pub fn compose_with_scroll(base: Transform, offset_x: f32, offset_y: f32) -> Transform {
        if offset_x == 0.0 && offset_y == 0.0 {
            base
        } else {
            base.multiply(&Transform::from_translation(-offset_x, -offset_y))
        }
    }

    /// Writes the dynamic size bindings into a node's style, bounds included.
    ///
    /// Takes the style rather than two size slots because a `Sizing` carries its bounds: a
    /// `w=sig` bound to a `clamp(...)` has to land its `min_w`/`max_w` too, or a bound would
    /// track the signal while its bounds stayed frozen at whatever the first frame computed.
    /// Applies the size bindings, answering whether either axis moved.
    ///
    /// The verdict comes from `apply_sizing`, which is the one place that knows a `Sizing` reaches
    /// exactly three fields. This used to clone the whole `NodeStyle` **per axis** and diff it back
    /// to learn the same thing: a deep clone per bound dimension, on the drain path of every frame,
    /// to answer a question about three fields.
    pub fn update_layout(&self, style: &mut NodeStyle) -> bool {
        let b = match &self.inner {
            Some(b) => b,
            None => return false,
        };
        let mut changed = false;
        for (binding, target) in [
            (b.width.as_ref(), SizeTarget::Width),
            (b.height.as_ref(), SizeTarget::Height),
        ] {
            let Some(binding) = binding else { continue };
            changed |= crate::dsl::prop::apply_sizing(
                style,
                matches!(target, SizeTarget::Width),
                binding(),
            );
        }
        changed
    }

    pub fn update_group_layout(&self, target: &mut ContainerLayoutTarget<'_>) -> bool {
        let Some(bindings) = self.inner.as_deref() else {
            return false;
        };
        let mut changed = false;
        // The box's own margin: a surface element's rule, which merges the caller's parts over what the
        // body stated. It comes before the group snapshot because that snapshot writes the whole field.
        if let Some(binding) = &bindings.margin {
            let fresh = binding();
            if *target.margin != fresh {
                *target.margin = fresh;
                changed = true;
            }
        }
        if let Some(binding) = bindings.group_layout.as_ref() {
            changed |= target.write(&binding());
        }
        // The caller's own statement speaks last, because the wrapper is the outer statement — and it
        // is here rather than inside the snapshot above because a surface element may state a mode
        // with no group snapshot at all (a component tag whose body root is a leaf).
        if let Some(position) = bindings.position.as_ref().map(|rule| rule()) {
            if *target.position != position {
                *target.position = position;
                changed = true;
            }
        }
        changed
    }

    pub fn update_transform(&self, declared: Transform, transform: &mut Transform) -> bool {
        let b = match &self.inner {
            Some(b) => b,
            None => return false,
        };
        let decl = match &b.transform {
            Some(t) => t(),
            None => declared,
        };
        let pose = b
            .pose
            .as_ref()
            .map(crate::tree::pose::PoseBindings::compose);
        let composed = match pose {
            Some(p) => decl.multiply(&p),
            None => decl,
        };
        let ox = b.scroll_offset_x.as_ref().map_or(0.0, |f| f());
        let oy = b.scroll_offset_y.as_ref().map_or(0.0, |f| f());
        let final_tx = Self::compose_with_scroll(composed, ox, oy);
        if *transform != final_tx {
            *transform = final_tx;
            true
        } else {
            false
        }
    }

    /// Restates a plane's camera from its binding, and reports whether it moved.
    ///
    /// The declared value is the fallback for the same reason `update_transform` takes one: a node
    /// that states a fixed camera and carries no binding is not the same node as one whose camera
    /// went away, and a binding that is withdrawn must put the declaration back.
    pub fn update_camera(&self, declared: Option<Camera>, camera: &mut Option<Camera>) -> bool {
        let Some(bindings) = self.inner.as_deref() else {
            return false;
        };
        let next = match &bindings.camera {
            Some(read) => Some(read()),
            None => declared,
        };
        if *camera != next {
            *camera = next;
            return true;
        }
        false
    }

    pub fn update_paint(&self, paint: &mut LayerPaint) -> bool {
        let b = match &self.inner {
            Some(b) => b,
            None => return false,
        };
        if let Some(e) = &b.paint {
            let f = e();
            if *paint != f {
                *paint = f;
                return true;
            }
        }
        false
    }

    /// Evaluates the dynamic content closure against the retained string.
    pub fn update_content(&self, content: &mut String) -> bool {
        let b = match &self.inner {
            Some(b) => b,
            None => return false,
        };
        if let Some(t) = &b.content {
            let f = t();
            if *content != f {
                *content = f;
                return true;
            }
        }
        false
    }

    /// Evaluates the paint rule under `sub`, the node's own paint subscriber.
    ///
    /// The observer is a *parameter* because a rule is a closure over conditions, and a condition
    /// reads a signal or an axis: that read is what subscribes this node to whatever the rule asked.
    /// Resolved outside an observer, the rule keeps no dependency and the frame that should requeue it
    /// never comes back — so there is no door here that resolves one without naming who is watching.
    /// The guard is pushed here rather than by the caller, so a panic inside the rule releases it.
    pub fn inner_paint(
        &self,
        sub: crate::reactive::SubscriberId,
        runtime: &Rc<std::cell::RefCell<crate::reactive::ReactiveRuntime>>,
    ) -> Option<LayerPaint> {
        let rule = self.inner.as_ref()?.paint.as_ref()?;
        let _observer = crate::reactive::runtime::ObserverGuard::push(
            runtime,
            crate::reactive::Observer::Subscriber(sub),
        );
        Some(rule())
    }

    /// Updates leaf-owned state without teaching core the concrete leaf type.
    pub fn update_primitive_paint(&self, primitive: &mut dyn Any) -> PrimitiveDirt {
        let b = match &self.inner {
            Some(b) => b,
            None => return PrimitiveDirt::None,
        };
        b.primitive_paint
            .as_ref()
            .map(|update| update(primitive))
            .unwrap_or_default()
    }

    pub fn update_visible(&self, visible: &mut bool) -> bool {
        let b = match &self.inner {
            Some(b) => b,
            None => return false,
        };
        if let Some(f) = &b.visible {
            let fresh = f();
            if *visible != fresh {
                *visible = fresh;
                return true;
            }
        }
        false
    }

    pub fn update_presence(&self, presence: &mut LayoutPresence) -> bool {
        let b = match &self.inner {
            Some(b) => b,
            None => return false,
        };
        if let Some(p) = &b.presence {
            let f = p();
            if *presence != f {
                *presence = f;
                return true;
            }
        }
        false
    }

    /// Commits the declared z level. There is no resolution step: the value
    /// the binding produced *is* the level, defaulting to `ZIndex::AUTO`.
    pub fn update_z(&self, z: &mut crate::foundation::ZIndex) -> bool {
        let b = match &self.inner {
            Some(b) => b,
            None => return false,
        };
        if let Some(f) = &b.z_index {
            let fresh = crate::foundation::ZIndex::from(f());
            if *z != fresh {
                *z = fresh;
                return true;
            }
        }
        false
    }
}

/// Which axis a size binding writes, so the width and height arms cannot be swapped by a copy error.
#[derive(Copy, Clone)]
enum SizeTarget {
    Width,
    Height,
}
