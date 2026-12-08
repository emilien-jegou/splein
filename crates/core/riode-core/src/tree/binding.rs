// Responsibility: Dynamic property evaluation closures on a layout node.

use crate::foundation::{
    ClipAxes,
    Anchor, LayerPaint, LayoutConfig, LayoutPresence, Margin, Padding, Position, Sizing, Transform,
};
use crate::tree::style::NodeStyle;
use std::any::Any;
use std::rc::Rc;

/// Erased primitive paint callback: downcasts the leaf config and reports
/// whether the node's paint changed.
pub type PrimitivePaint = Rc<dyn Fn(&mut dyn Any) -> bool>;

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

/// Current dynamic value of group layout properties that share the measure /
/// layout lifecycle. Core owns the storage and invalidation, elements own how
/// conditional declarations resolve into this snapshot.
#[derive(Clone, Debug, PartialEq)]
pub struct DynamicGroupLayout {
    pub margin: Margin,
    pub padding: Padding,
    pub layout: LayoutConfig,
    pub clip: ClipAxes,
    pub position: Position,
    pub anchor: Option<Anchor>,
    pub aspect_ratio: Option<f32>,
    pub scrollable: bool,
    pub overscroll: f32,
    pub isolate_children: bool,
    pub is_overlay: bool,
}

/// Mutable style fields written by a group-layout binding.
impl<'a> GroupLayoutTarget<'a> {
    /// Every style field a group-layout binding may rewrite, borrowed from one style.
    ///
    /// Written once because there are two drains -- reconcile's first evaluation and the scheduler's
    /// MEASURE arm -- and a field added to one of them and forgotten in the other is a prop that
    /// works on mount and freezes on change.
    pub fn of(style: &'a mut NodeStyle) -> Self {
        Self {
            margin: &mut style.margin,
            padding: &mut style.padding,
            layout: &mut style.layout,
            clip: &mut style.clip,
            position: &mut style.position,
            anchor: &mut style.anchor,
            aspect_ratio: &mut style.aspect_ratio,
            scrollable: &mut style.scrollable,
            overscroll: &mut style.overscroll,
            isolate_children: &mut style.isolate_children,
            is_overlay: &mut style.is_overlay,
        }
    }
}

pub struct GroupLayoutTarget<'a> {
    pub margin: &'a mut Margin,
    pub padding: &'a mut Padding,
    pub layout: &'a mut LayoutConfig,
    pub clip: &'a mut ClipAxes,
    pub position: &'a mut Position,
    pub anchor: &'a mut Option<Anchor>,
    pub aspect_ratio: &'a mut Option<f32>,
    pub scrollable: &'a mut bool,
    pub overscroll: &'a mut f32,
    pub isolate_children: &'a mut bool,
    pub is_overlay: &'a mut bool,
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
            let before = style.clone();
            crate::dsl::prop::apply_sizing(style, matches!(target, SizeTarget::Width), binding());
            changed |= before != *style;
        }
        changed
    }

    pub fn update_group_layout(&self, target: &mut GroupLayoutTarget<'_>) -> bool {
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
        let Some(binding) = bindings.group_layout.as_ref() else {
            // No snapshot, but a caller's arm may still state the mode.
            if let Some(rule) = &bindings.position {
                let position = rule();
                if *target.position != position {
                    *target.position = position;
                    changed = true;
                }
            }
            return changed;
        };
        let fresh = binding();
        if *target.margin != fresh.margin {
            *target.margin = fresh.margin;
            changed = true;
        }
        if *target.padding != fresh.padding {
            *target.padding = fresh.padding;
            changed = true;
        }
        if *target.layout != fresh.layout {
            *target.layout = fresh.layout;
            changed = true;
        }
        if *target.clip != fresh.clip {
            *target.clip = fresh.clip;
            changed = true;
        }
        if *target.position != fresh.position {
            *target.position = fresh.position;
            changed = true;
        }
        if *target.anchor != fresh.anchor {
            *target.anchor = fresh.anchor;
            changed = true;
        }
        if *target.aspect_ratio != fresh.aspect_ratio {
            *target.aspect_ratio = fresh.aspect_ratio;
            changed = true;
        }
        if *target.scrollable != fresh.scrollable {
            *target.scrollable = fresh.scrollable;
            changed = true;
        }
        if *target.overscroll != fresh.overscroll {
            *target.overscroll = fresh.overscroll;
            changed = true;
        }
        if *target.isolate_children != fresh.isolate_children {
            *target.isolate_children = fresh.isolate_children;
            changed = true;
        }
        if *target.is_overlay != fresh.is_overlay {
            *target.is_overlay = fresh.is_overlay;
            changed = true;
        }
        // The caller's `if @x { absolute }` speaks last, because the wrapper is the outer statement.
        if let Some(rule) = &bindings.position {
            let position = rule();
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

    /// Updates leaf-owned state without teaching core the concrete leaf type.
    pub fn update_primitive_paint(&self, primitive: &mut dyn Any) -> bool {
        let b = match &self.inner {
            Some(b) => b,
            None => return false,
        };
        b.primitive_paint
            .as_ref()
            .is_some_and(|update| update(primitive))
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
