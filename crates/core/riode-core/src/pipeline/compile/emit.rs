// Single responsibility: Node coordinate framing, transformation, and display list command emission.

use crate::foundation::{LayerPaint, Point, ResolvedRect, Transform};
use crate::scene::{LayerId, PaintContext, SceneChunk, SceneCommand};
use crate::tree::LayoutNode;

#[derive(Clone, Debug)]
pub(crate) struct NodeLayer {
    pub(crate) needs_layer: bool,
    /// The node carries paint but needs no isolation: its bundle stamps as
    /// one `DrawSurface` op (children keep painting above it in the same
    /// pass). Mutually exclusive with `needs_layer` at construction.
    pub(crate) direct_paint: bool,
    /// Direct overlay stamped after inline children (`after_children`).
    pub(crate) overlay: Option<LayerPaint>,
    /// The node's own box: shape geometry is resolved against it.
    pub(crate) rect: ResolvedRect,
    /// The box the node's paint must cover: `rect` grown by the paint
    /// outsets. Every coverage consumer (layer region, clip, draw quad,
    /// overlay) reads this one value.
    pub(crate) extent: ResolvedRect,
    pub(crate) paint: LayerPaint,
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn enter_node_frame(
    node: &LayoutNode,
    chunk: &mut SceneChunk,
    x: f32,
    y: f32,
    layer_id: LayerId,
    hoist_root_transform: bool,
    layer: &NodeLayer,
) {
    chunk.push(SceneCommand::PushOffset(Point::new(x, y)));
    // The node's own transform goes in BEFORE its paint: a pose/scroll
    // transform must carry the node's surface (thumb background, layer
    // region) as well as its children. Painting first stranded the surface
    // at the untransformed position forever (the scrollbar thumb was a
    // static bar: its y pose landed after its own stamp).
    let transform = node.effective_transform();
    if transform != Transform::IDENTITY {
        if hoist_root_transform {
            chunk.placement = transform;
        } else {
            chunk.push(SceneCommand::PushTransform(transform));
        }
    }
    if layer.needs_layer {
        chunk.push(SceneCommand::BeginLayer {
            id: layer_id,
            rect: layer.rect,
            extent: layer.extent,
            paint: layer.paint.clone(),
        });
    } else if layer.direct_paint {
        // After the offset and the pose: the stamp box is the node's own
        // surface; children follow in the same destination — identical
        // paint order, no offscreen.
        let mut paint = layer.paint.clone();
        paint.after_children = None;
        chunk.push(SceneCommand::DrawSurface {
            rect: layer.rect,
            extent: layer.extent,
            paint,
        });
    }
    if node.style.clip.any() {
        chunk.push(SceneCommand::PushClip {
            rect: layer.extent,
            axes: node.style.clip,
        });
    }
}

#[inline(always)]
pub(crate) fn exit_node_frame(
    node: &LayoutNode,
    chunk: &mut SceneChunk,
    layer_id: LayerId,
    hoist_root_transform: bool,
    layer: &NodeLayer,
) {
    if let Some(overlay) = &layer.overlay {
        chunk.push(SceneCommand::DrawAfterChildren {
            rect: layer.extent,
            paint: overlay.clone(),
        });
    }
    if node.style.clip.any() {
        chunk.push(SceneCommand::PopClip);
    }
    if layer.needs_layer {
        chunk.push(SceneCommand::EndLayer { id: layer_id });
    }
    // Mirror of enter: transform unwound after the paint it now precedes.
    if node.effective_transform() != Transform::IDENTITY && !hoist_root_transform {
        chunk.push(SceneCommand::PopTransform);
    }
    chunk.push(SceneCommand::PopOffset);
}

pub(crate) fn emit_node_content(
    node: &mut LayoutNode,
    chunk: &mut SceneChunk,
    resize_window: bool,
    abs_origin_y: f32,
) {
    if !node.kind.is_leaf() {
        return;
    }
    let bounds = ResolvedRect::new(
        0.0,
        0.0,
        node.resolved_rect.width,
        node.resolved_rect.height,
    );
    let mut ctx = PaintContext::for_frame(chunk, resize_window, abs_origin_y);
    let kind = &node.kind;
    let style = node.style.clone();
    let state = &mut node.state;
    if let Some(primitive) = kind.primitive() {
        primitive.paint(&style, state, &mut ctx, bounds);
    }
}
