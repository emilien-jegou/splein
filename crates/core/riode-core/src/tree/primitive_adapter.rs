// Responsibility: Adapts small shape/config leaf implementations to Primitive.

use crate::foundation::{Baseline, Direction, IntrinsicSize, ResolvedRect};
use crate::scene::context::PaintContext;
use crate::tree::binding::NodeBindings;
use crate::tree::kind::{LeafChange, PrimitiveDirt, MeasureCtx, Primitive};
use crate::tree::{DirtyFlags, NodeState, NodeStyle};
use std::any::Any;
use std::cell::RefCell;

/// Paint-phase inputs shared by every leaf shape.
pub struct PaintCall<'a, 'b, 'c, 'd> {
    pub style: &'a NodeStyle,
    pub state: &'b mut NodeState,
    pub ctx: &'c mut PaintContext<'d>,
    pub bounds: ResolvedRect,
}

/// Width-refit inputs for leaves whose content reflows.
pub struct PrimitiveRefit<'a> {
    pub style: &'a NodeStyle,
    pub state: &'a mut NodeState,
    pub width: f32,
    pub resize_window: bool,
}

/// User-facing rendering behavior separated from the leaf's retained config.
pub trait PrimitiveShape: 'static {
    type Config: Clone + PartialEq + 'static;

    fn measure(
        &self,
        config: &Self::Config,
        style: &NodeStyle,
        state: &mut NodeState,
        ctx: &MeasureCtx,
    ) -> IntrinsicSize;

    fn paint(&self, config: &Self::Config, input: PaintCall<'_, '_, '_, '_>);

    fn min_content(&self, config: &Self::Config, style: &NodeStyle, axis: Direction) -> f32 {
        let size = self.measure(
            config,
            style,
            &mut NodeState::default(),
            &MeasureCtx {
                constraints: crate::foundation::Constraints::UNCONSTRAINED,
                for_height: axis == Direction::Vertical,
                resize_window: false,
            },
        );
        if axis == Direction::Horizontal {
            size.width.get()
        } else {
            size.height.get()
        }
    }

    /// Measure phase: the typographic baselines of this leaf's content, from its content-box top.
    ///
    /// A capability of its own rather than a field on the measure, because the answer is only useful
    /// to a container that asked for it: `items="baseline"` is one word in one row, and every other
    /// layout should not pay for the query. A leaf whose content has no type answers `None` and is
    /// aligned by its trailing edge instead.
    fn baseline(&self, _config: &Self::Config, _style: &NodeStyle, _state: &NodeState) -> Option<Baseline> {
        None
    }

    fn refit_to_width(&self, _config: &Self::Config, _input: PrimitiveRefit<'_>) {}

    /// How far past its box this leaf paints ink, in logical px.
    ///
    /// A leaf that draws outside its box has to say so: the number becomes the node's bounds, and
    /// the bounds are the chunk's cull rect, the damage rect and the clip a partial repaint is
    /// scissored to. A stroke ribbon is drawn centred on its path, so half of it is always outside,
    /// and a declaration that stops at the box loses that half on every partial frame.
    fn ink_reach(&self, _config: &Self::Config, _style: &NodeStyle, _state: &NodeState) -> f32 {
        0.0
    }

    /// Updates config from measure/layout-domain bindings.
    fn update_bindings(&self, _config: &mut Self::Config, _bindings: &NodeBindings) -> bool {
        false
    }

    /// Updates config from paint-only bindings.
    fn update_paint_bindings(
        &self,
        _config: &mut Self::Config,
        _bindings: &NodeBindings,
    ) -> PrimitiveDirt {
        PrimitiveDirt::None
    }

    fn reconcile(&self, old: &Self::Config, new: &Self::Config) -> LeafChange {
        if old == new {
            LeafChange::default()
        } else {
            LeafChange {
                dirty: DirtyFlags::MEASURE | DirtyFlags::LAYOUT | DirtyFlags::PAINT,
                ..LeafChange::default()
            }
        }
    }
}

/// Concrete engine primitive generated around a `PrimitiveShape` and its config.
pub struct PrimitiveAdapter<S: PrimitiveShape> {
    shape: S,
    config: RefCell<S::Config>,
}

impl<S: PrimitiveShape> PrimitiveAdapter<S> {
    pub fn new(shape: S, config: S::Config) -> Self {
        Self {
            shape,
            config: RefCell::new(config),
        }
    }
}

impl<S: PrimitiveShape> Primitive for PrimitiveAdapter<S> {
    fn measure(&self, style: &NodeStyle, state: &mut NodeState, ctx: &MeasureCtx) -> IntrinsicSize {
        self.shape.measure(&self.config.borrow(), style, state, ctx)
    }

    fn min_content(&self, style: &NodeStyle, axis: Direction) -> f32 {
        self.shape.min_content(&self.config.borrow(), style, axis)
    }

    fn baseline(&self, style: &NodeStyle, state: &NodeState) -> Option<Baseline> {
        self.shape
            .baseline(&self.config.borrow(), style, state)
    }

    fn refit_to_width(
        &self,
        style: &NodeStyle,
        state: &mut NodeState,
        width: f32,
        resize_window: bool,
    ) {
        self.shape.refit_to_width(
            &self.config.borrow(),
            PrimitiveRefit {
                style,
                state,
                width,
                resize_window,
            },
        );
    }

    fn paint(
        &self,
        style: &NodeStyle,
        state: &mut NodeState,
        ctx: &mut PaintContext,
        bounds: ResolvedRect,
    ) {
        self.shape.paint(
            &self.config.borrow(),
            PaintCall {
                style,
                state,
                ctx,
                bounds,
            },
        );
    }

    fn ink_reach(&self, style: &NodeStyle, state: &NodeState) -> f32 {
        self.shape
            .ink_reach(&self.config.borrow(), style, state)
    }

    fn update_bindings(&self, bindings: &NodeBindings) -> bool {
        self.shape
            .update_bindings(&mut self.config.borrow_mut(), bindings)
    }

    fn update_paint_bindings(&self, bindings: &NodeBindings) -> PrimitiveDirt {
        self.shape
            .update_paint_bindings(&mut self.config.borrow_mut(), bindings)
    }

    fn reconcile(&self, next: &dyn Primitive) -> Option<LeafChange> {
        let next = next.as_any().downcast_ref::<Self>()?;
        Some(
            self.shape
                .reconcile(&self.config.borrow(), &next.config.borrow()),
        )
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
