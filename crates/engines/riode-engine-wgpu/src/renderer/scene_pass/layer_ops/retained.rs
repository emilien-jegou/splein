// Responsibility: Decides when a layer's landed composite may be shown instead of built, and
// keys the one it just built.

use super::*;
use riode_core::foundation::LayerPaint;

/// What a `BeginLayer` needs for the retained-composite decision.
pub(crate) struct RetainedBegin<'a> {
    pub cache: Option<LayerCache>,
    pub region: &'a ResolvedRect,
    pub content: &'a ResolvedRect,
    pub fresh: bool,
    pub region_sized: bool,
    pub paint: &'a LayerPaint,
    pub mask_cut: riode_core::scene::command::MaskCut,
    pub root_layer_regions: &'a mut Vec<ResolvedRect>,
}

/// The inputs a retained key is built from: the layer's identity, its box, and the paint that
/// decides which classes of input have to be re-checked.
pub(crate) struct LayerKeyInputs<'a> {
    pub(crate) cache: Option<LayerCache>,
    pub(crate) paint: &'a LayerPaint,
    pub(crate) region: &'a ResolvedRect,
    pub(crate) content: &'a ResolvedRect,
    pub(crate) scale: f32,
}

impl<'a> ScenePassExecutor<'a> {
    /// Whether this paint's landed output can be kept and re-shown.
    ///
    /// Two conditions, both structural. It has to have a composite chain — that is what costs, and
    /// what a retained *content* texture cannot save. And its landing blend has to be `Normal`:
    /// the retained pixels are the host's pixels with the effect composited over them, so
    /// putting them back is a replace. A multiply or a plus landing would mean the output depends
    /// on what is under it in a way a copy cannot reproduce.
    pub(super) fn retains_composite(paint: &LayerPaint) -> bool {
        paint.composite.as_ref().is_some_and(|chain| {
            !chain.is_empty() && chain.landing() == riode_core::foundation::BlendMode::Normal
        })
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
            mask_cut,
            root_layer_regions,
        } = begin;
        let Some(key) = Self::keep_composite(LayerKeyInputs {
            cache,
            paint,
            region,
            content,
            scale: self.scale,
        }) else {
            return false;
        };
        if !self.layers.retained_composite_hit(
            &key,
            self.gpu,
            self.writes,
            &self.rebuilt,
            self.reference,
        ) {
            return false;
        }
        if fresh && self.layers.stack.is_empty() {
            root_layer_regions.push(*region);
        }
        // A layer that declares a resolution is never retained (its cache key does not carry the
        // ratio), so this path only ever sees device resolution.
        let target = Self::layer_target(region, region_sized, self.sw, self.sh, 1.0);
        let slot = self.layers.stack.len();
        self.trace_begin_layer(slot, false, region, content);
        self.layers.stack.push(OpenLayer {
            slot,
            backdrop: None,
            target,
            mask_cut,
            cached: None,
            retained_composite: Some(key.key),
            keep: None,
            // The stored pixels are what lands, so the layer is not empty.
            opened: true,
        });
        true
    }

    /// The composite this layer is about to build, keyed so `EndLayer` can keep it.
    ///
    /// Nesting is not a condition any more: the retained copy goes through whatever target the
    /// composite lands on, so a card inside a card is the same code path as a card on the desktop.
    /// What the entry re-checks is decided by the paint's own invalidation set — see
    /// `RetainedComposite` for how the classes map onto comparisons.
    pub(crate) fn keep_composite(inputs: LayerKeyInputs<'_>) -> Option<RetainedKey> {
        let LayerKeyInputs {
            cache,
            paint,
            region,
            content,
            scale,
        } = inputs;
        let cache = cache?;
        if !Self::retains_composite(paint) {
            return None;
        }
        Some(RetainedKey {
            key: cache.key,
            revision: cache.revision,
            paint: paint.clone(),
            invalidation: paint.invalidation(),
            scale_q16: texel::q16(crate::glyph::quantize_raster_scale(scale)),
            extent: retained_extent(region),
            capture: Self::backdrop_rect(paint, region, content, scale),
            // The target the composite lands on is the layer's own rect.
            region: *region,
        })
    }
}
