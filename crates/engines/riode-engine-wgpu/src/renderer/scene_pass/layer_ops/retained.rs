// Responsibility: Decides when a backdrop-reading layer may show its retained composite, and keeps
// the one it just built.

use super::*;

/// What a `BeginLayer` needs for the retained-composite decision.
pub(crate) struct RetainedBegin<'a> {
    pub cache: Option<LayerCache>,
    pub region: &'a ResolvedRect,
    pub content: &'a ResolvedRect,
    pub fresh: bool,
    pub region_sized: bool,
    pub paint: &'a LayerPaint,
    pub root_layer_regions: &'a mut Vec<ResolvedRect>,
}

/// A composite whose region is worth keeping, and the identity it is kept under.
#[derive(Clone, Copy)]
pub(crate) struct KeepComposite {
    pub id: riode::scene::command::LayerId,
    pub revision: u64,
    pub scale_q16: u16,
    pub capture: ResolvedRect,
    pub region: ResolvedRect,
}

impl<'a> ScenePassExecutor<'a> {
    /// Whether this paint's landed output can be kept and re-shown.
    ///
    /// Two conditions, both structural. It has to have a composite chain — that is what costs, and
    /// what a retained *content* texture cannot save. And its landing blend has to be `Normal`:
    /// the retained pixels are the target's pixels with the effect composited over them, so
    /// putting them back is a replace. A multiply or a plus landing would mean the output depends
    /// on what is under it in a way a copy cannot reproduce.
    pub(super) fn retains_composite(paint: &LayerPaint) -> bool {
        paint
            .composite
            .as_ref()
            .is_some_and(|chain| !chain.is_empty() && chain.landing() == riode::foundation::BlendMode::Normal)
    }

    /// Shows this layer's retained composite instead of building it again.
    ///
    /// The body is skipped by the caller, so nothing draws; `end_layer` finds
    /// `retained_composite` on the open layer and copies the stored pixels back.
    pub(crate) fn begin_retained_composite(&mut self, begin: RetainedBegin<'_>) -> bool {
        let RetainedBegin {
            cache,
            region,
            content,
            fresh,
            region_sized,
            paint,
            root_layer_regions,
        } = begin;
        let Some(cache) = cache else {
            return false;
        };
        if !Self::retains_composite(paint) {
            return false;
        }
        let capture = Self::backdrop_rect(paint, region, content, self.scale);
        let scale_q16 = (crate::glyph::quantize_raster_scale(self.scale) * 16.0).round() as u16;
        if !self.layers.retained_composite_hit(
            cache.id,
            cache.revision,
            scale_q16,
            crate::renderer::layers::retained_extent(region),
            capture,
            self.damage,
        ) {
            return false;
        }
        if fresh && self.layers.stack.is_empty() {
            root_layer_regions.push(*region);
        }
        let target = Self::layer_target(region, region_sized, self.sw, self.sh);
        let slot = self.layers.stack.len();
        self.trace_begin_layer(slot, false, region, content);
        self.layers.stack.push(OpenLayer {
            slot,
            backdrop: None,
            target,
            cached: None,
            retained_composite: Some(cache.id),
            keep: None,
        });
        true
    }

    /// The composite this layer just built, if it is worth keeping.
    ///
    /// Root layers only: a nested layer composites into its parent's content target, whose pooling
    /// and reuse this cache does not track. The case that pays — a card over the desktop — is a
    /// root layer.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn keep_composite(
        cache: Option<LayerCache>,
        paint: &LayerPaint,
        region: &ResolvedRect,
        content: &ResolvedRect,
        scale: f32,
        root: bool,
    ) -> Option<KeepComposite> {
        let cache = cache?;
        if !root || !Self::retains_composite(paint) {
            return None;
        }
        Some(KeepComposite {
            id: cache.id,
            revision: cache.revision,
            scale_q16: (crate::glyph::quantize_raster_scale(scale) * 16.0).round() as u16,
            capture: Self::backdrop_rect(paint, region, content, scale),
            // The target the composite landed on: the layer's own region.
            region: *region,
        })
    }
}
