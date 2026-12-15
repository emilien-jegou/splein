// Responsibility: Pure geometry, keying, and kernel math for the text-shadow
// blur stage — no GPU state, everything unit-testable headlessly.

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use rustc_hash::FxHasher;

use super::super::pipeline::GlyphVertex;
use super::texel::{self, Rounding};
use riode_core::foundation::{Color, Point, ResolvedRect};
use riode_core::scene::glyph_shadow::GlyphShadowLayer;

/// Kernel half-width cap: a Gaussian past 3σ per side is below 8-bit
/// precision, and 63 taps covers a σ of 21 device px (larger sigmas clamp).
pub(crate) const MAX_HALF_WIDTH: usize = 63;
/// The uniform block the shader's `Params` mirrors (bytemuck, same field order).
pub(crate) const PARAMS_LEN: usize = 2 * MAX_HALF_WIDTH + 1;
/// Which stage one shadow layer takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShadowStage {
    /// Nothing paints: `none`, or a zero-offset/zero-blur/zero-spread layer
    /// (the silhouette itself, exactly under the run).
    Skip,
    /// A hard layer (no sigma, no spread): the run's own quads, offset and
    /// tinted — expressible without an offscreen pass.
    OffsetCopy,
    /// A soft layer (sigma > 0 or spread > 0): the run's coverage captured
    /// offscreen, dilated and/or blurred, composited under the sharp run.
    Blur,
}

/// Classifies one layer. The split the plan mandates: per-glyph blur is
/// forbidden (atlas clamping, neighbour bleed, letters never merge), so a
/// soft layer must go through the offscreen stage.
pub(crate) fn stage_of(layer: &GlyphShadowLayer) -> ShadowStage {
    if layer.is_noop() {
        ShadowStage::Skip
    } else if layer.sigma > 0.0 || layer.spread > 0.0 {
        ShadowStage::Blur
    } else {
        ShadowStage::OffsetCopy
    }
}

/// Run identity — the same convention the motion tracker uses: the run's
/// allocation pointer folded with the pen origin. A moved run is a new
/// identity; a stationary one keeps its key (and its cached blur).
pub(crate) fn run_identity(run: &Arc<riode_core::scene::GlyphRun>, origin: &Point) -> u64 {
    (Arc::as_ptr(run) as u64) ^ ((origin.x.to_bits() as u64) << 32) ^ (origin.y.to_bits() as u64)
}

/// The blur cache key: run identity + the layer's own parameters + the shadow
/// colour + the device scale. Any of them changing misses the cache and
/// re-renders — that is the whole invalidation rule (see `TextShadowStage`).
pub(crate) fn cache_key(id: u64, color: &Color, layer: &GlyphShadowLayer, scale: f32) -> u64 {
    let mut h = FxHasher::default();
    id.hash(&mut h);
    for v in [layer.dx, layer.dy, layer.sigma, layer.spread, layer.opacity] {
        v.to_bits().hash(&mut h);
    }
    for v in [color.r, color.g, color.b, color.a] {
        v.to_bits().hash(&mut h);
    }
    scale.to_bits().hash(&mut h);
    h.finish()
}

/// The layer's sigma in device px: the logical-px sigma scaled by the frame's
/// device scale (plan §15.2: sigma in logical px scaled by geo.dpr).
pub(crate) fn sigma_device(sigma: f32, scale: f32) -> f32 {
    sigma * scale
}

/// One separable axis of a Gaussian: the normalised kernel (centre at
/// `half`) and its half-width, capped at [`MAX_HALF_WIDTH`].
pub(crate) fn gaussian_weights(sigma_dev: f32) -> (Vec<f32>, usize) {
    if sigma_dev <= 0.0 {
        // Identity kernel: the pass copies its source through.
        return (vec![1.0], 0);
    }
    let half = usize::try_from(texel::offset(sigma_dev * 3.0, Rounding::Ceil))
        .unwrap_or(MAX_HALF_WIDTH)
        .clamp(1, MAX_HALF_WIDTH);
    let two_sigma_sq = 2.0 * sigma_dev * sigma_dev;
    let mut weights = Vec::with_capacity(2 * half + 1);
    let mut sum = 0.0;
    for i in 0..=2 * half {
        let d = (i as f32 - half as f32).powi(2);
        let w = (-d / two_sigma_sq).exp();
        weights.push(w);
        sum += w;
    }
    for w in &mut weights {
        *w /= sum;
    }
    (weights, half)
}

/// The offscreen target for one soft layer: the sharp run's ink bounds padded
/// by the layer's full reach (3σ + spread + offset, device px), snapped
/// outward to whole texels and intersected with the viewport. `None` when the
/// padded box misses it entirely.
pub(crate) fn target_rect(
    ink: ResolvedRect,
    layer: &GlyphShadowLayer,
    scale: f32,
    viewport: &ResolvedRect,
) -> Option<ResolvedRect> {
    if ink.width <= 0.0 || ink.height <= 0.0 {
        return None;
    }
    let pad = sigma_device(layer.sigma, scale) * 3.0
        + layer.spread * scale
        + layer.dx.abs().max(layer.dy.abs()) * scale;
    let snapped = ResolvedRect::builder()
        .x(ink.x - pad)
        .y(ink.y - pad)
        .width(ink.width + 2.0 * pad)
        .height(ink.height + 2.0 * pad)
        .build()
        .snapped_to_texels();
    let (x0, y0) = (snapped.x.max(viewport.x), snapped.y.max(viewport.y));
    let (x1, y1) = (
        snapped.right().min(viewport.right()),
        snapped.bottom().min(viewport.bottom()),
    );
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    Some(
        ResolvedRect::builder()
            .x(x0)
            .y(y0)
            .width(x1 - x0)
            .height(y1 - y0)
            .build(),
    )
}

/// Device-space ink bounds of a vertex range: the union of the quads' corners.
pub(crate) fn verts_ink_bounds(verts: &[GlyphVertex]) -> ResolvedRect {
    let mut x0 = f32::INFINITY;
    let mut y0 = f32::INFINITY;
    let mut x1 = f32::NEG_INFINITY;
    let mut y1 = f32::NEG_INFINITY;
    for v in verts {
        x0 = x0.min(v.pos[0]);
        y0 = y0.min(v.pos[1]);
        x1 = x1.max(v.pos[0]);
        y1 = y1.max(v.pos[1]);
    }
    ResolvedRect::builder()
        .x(x0)
        .y(y0)
        .width(x1 - x0)
        .height(y1 - y0)
        .build()
}

/// The kernel's vec4 row count (`PARAMS_LEN` weights, 16-byte stride).
pub(crate) const PARAMS_ROWS: usize = PARAMS_LEN.div_ceil(4);

/// The uniform block `text_shadow.wgsl` mirrors. Field order is the layout.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct FilterParams {
    pub ortho: [f32; 4],
    pub tint: [f32; 4],
    pub dir: [f32; 2],
    /// Keeps the kernel array at a 16-aligned offset (uniform layout).
    pub _pad: [u32; 2],
    /// Row-major vec4s: a uniform array's element stride is 16.
    pub weights: [[f32; 4]; PARAMS_ROWS],
    pub half_width: u32,
    pub mode: u32,
    pub premult: u32,
    /// Trailing pad: the uniform struct's size rounds to its 16 alignment.
    pub _pad_end: u32,
}

#[cfg(test)]
#[path = "geometry_tests.rs"]
mod tests;
