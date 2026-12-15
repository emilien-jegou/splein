// Single responsibility: Declarative image leaf data — source pixels and object-fit policy.

use riode_core::foundation::{
    Bound, Color, Constraints, Direction, ImageCut, ImageFit, IntrinsicSize, Px, ResolvedRect,
};
use riode_core::scene::context::PaintContext;
use riode_core::tree::{
    MeasureCtx, NodeBindings, NodeState, NodeStyle, PaintCall, PrimitiveDirt, PrimitiveShape,
};

/// Declarative image leaf data: source pixels and object-fit policy.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageConfig {
    /// What the box draws: a still, or a handle whose pixels are replaced in place.
    pub image: crate::image::ImageData,
    pub fit: ImageFit,
    /// The colour the image is modulated by. White paints it as it is.
    pub tint: Color,
}

impl ImageConfig {
    pub fn measure(&self, constraints: Constraints) -> IntrinsicSize {
        let (raw_w, raw_h) = self.image.size();
        let (iw, ih) = (Px::from(raw_w as f32), Px::from(raw_h as f32));
        if iw.is_zero() || ih.is_zero() {
            return IntrinsicSize::default();
        }
        let ratio = iw.get() / ih.get();
        // A bounded, non-zero offer fits the image to it; an unbounded or collapsed one leaves the
        // picture at its own size.
        match Bound::at(constraints.max_width) {
            Bound::At(ceiling) if !ceiling.is_zero() => IntrinsicSize::of(ceiling, ceiling / ratio),
            _ => IntrinsicSize::of(iw, ih),
        }
    }

    pub fn min_content(&self, axis: Direction) -> f32 {
        let (raw_w, raw_h) = self.image.size();
        let (iw, ih) = (raw_w as f32, raw_h as f32);
        if axis == Direction::Horizontal {
            iw
        } else {
            ih
        }
    }

    pub fn paint(&self, style: &NodeStyle, ctx: &mut PaintContext, bounds: ResolvedRect) {
        let (raw_w, raw_h) = self.image.size();
        let (iw, ih) = (raw_w as f32, raw_h as f32);
        if iw <= 0.0 || ih <= 0.0 || bounds.width <= 0.0 || bounds.height <= 0.0 {
            return;
        }

        let (draw_rect, needs_clip) = match self.fit {
            ImageFit::Fill => (bounds, false),
            ImageFit::Cover => {
                let scale = (bounds.width / iw).max(bounds.height / ih);
                let (w, h) = (iw * scale, ih * scale);
                (
                    ResolvedRect::builder()
                        .x(bounds.x)
                        .y(bounds.y)
                        .width(w)
                        .height(h)
                        .build(),
                    true,
                )
            }
            ImageFit::CenterCrop => {
                let scale = (bounds.width / iw).max(bounds.height / ih);
                let (w, h) = (iw * scale, ih * scale);
                let x = bounds.x + (bounds.width - w) * 0.5;
                let y = bounds.y + (bounds.height - h) * 0.5;
                (
                    ResolvedRect::builder().x(x).y(y).width(w).height(h).build(),
                    true,
                )
            }
            ImageFit::Contain => {
                let scale = (bounds.width / iw).min(bounds.height / ih);
                let (w, h) = (iw * scale, ih * scale);
                let x = bounds.x + (bounds.width - w) * 0.5;
                let y = bounds.y + (bounds.height - h) * 0.5;
                (
                    ResolvedRect::builder().x(x).y(y).width(w).height(h).build(),
                    false,
                )
            }
            ImageFit::None => (
                ResolvedRect::builder()
                    .x(bounds.x)
                    .y(bounds.y)
                    .width(iw)
                    .height(ih)
                    .build(),
                true,
            ),
        };

        // An image is replaced content: it has no paint of its own to shape, so the quad is cut
        // by the node's shape instead. `bounds`, not `draw_rect`, is what the radii are stated
        // against — a `cover` fit paints past its box, and the corners belong to the box.
        let cut = style.paint.image_cut(bounds);
        if needs_clip {
            ctx.with_clip(bounds, |c| self.draw(c, draw_rect, cut));
        } else {
            self.draw(ctx, draw_rect, cut);
        }
    }

    /// Stamps one quad: a still by its bytes, a handle by its identity.
    ///
    /// The two commands are the two identities. A still is keyed by its pixels, so drawing it again is
    /// free; a handle is keyed by its id, so drawing it again picks up whatever frame it holds now
    /// without the renderer allocating anything.
    fn draw(&self, ctx: &mut PaintContext, rect: ResolvedRect, cut: Option<ImageCut>) {
        match &self.image {
            crate::image::ImageData::Still(source) => {
                ctx.draw_image()
                    .rect(rect)
                    .image(source.clone())
                    .tint(self.tint)
                    .maybe_cut(cut)
                    .call();
            }
            crate::image::ImageData::Live(handle) => {
                ctx.draw_scene_image()
                    .rect(rect)
                    .image(handle.clone())
                    .tint(self.tint)
                    .maybe_cut(cut)
                    .call();
            }
        }
    }
}

pub struct ImageShape;

impl PrimitiveShape for ImageShape {
    type Config = ImageConfig;

    fn measure(
        &self,
        config: &Self::Config,
        _style: &NodeStyle,
        _state: &mut NodeState,
        ctx: &MeasureCtx,
    ) -> IntrinsicSize {
        config.measure(ctx.constraints)
    }

    fn min_content(&self, config: &Self::Config, _style: &NodeStyle, axis: Direction) -> f32 {
        config.min_content(axis)
    }

    fn paint(&self, config: &Self::Config, input: PaintCall<'_, '_, '_, '_>) {
        config.paint(input.style, input.ctx, input.bounds);
    }

    /// The paint drain: a live `tint` or `fit` is restated into the config.
    ///
    /// The twin of [`VectorShape`](crate::vector)'s, and it is what makes a live `tint` a feature
    /// rather than a lie: the setter only says where the value is kept, this is the half that reads
    /// it again. A static image installs no binding, so `update_primitive_paint` returns `None` and
    /// costs the frame nothing.
    fn update_paint_bindings(
        &self,
        config: &mut Self::Config,
        bindings: &NodeBindings,
    ) -> PrimitiveDirt {
        bindings.update_primitive_paint(config)
    }
}
