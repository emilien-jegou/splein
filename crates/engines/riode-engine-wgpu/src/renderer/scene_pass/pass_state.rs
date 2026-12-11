// Responsibility: Converts scene scissor rectangles into WGPU pass state.

use super::imports::*;

pub(super) fn scissor_rect(
    scissor: &Option<ResolvedRect>,
    target: LayerTarget,
) -> Option<(u32, u32, u32, u32)> {
    let (sw, sh) = (target.width, target.height);
    match scissor {
        Some(r) => {
            // A scissor must never be *smaller* than the requested rect:
            // rounding both edges independently insets it by up to one device
            // pixel whenever an edge is fractional (transformed/posed layers
            // and material stamps), leaving thin seams that travel with
            // moving content. Floor the origin and ceil the far edge; the
            // clip stack's integerized rects are unaffected.
            //
            // Rects arrive in device space; subtract the target origin and scale into the
            // target's own texels. A region-sized layer is 1:1 with its region, and a node that
            // declared a resolution (II.7.4) is not: its scissor has to follow the grid its
            // attachment is actually sampled on, or the clip covers the wrong part of it.
            let ratio = target.resolution();
            let x = texel::offset((r.x - target.origin.x) * ratio, Rounding::Floor);
            let y = texel::offset((r.y - target.origin.y) * ratio, Rounding::Floor);
            let xe = texel::offset((r.x + r.width - target.origin.x) * ratio, Rounding::Ceil);
            let ye = texel::offset((r.y + r.height - target.origin.y) * ratio, Rounding::Ceil);
            let w = xe.saturating_sub(x).min(sw.saturating_sub(x.min(sw)));
            let h = ye.saturating_sub(y).min(sh.saturating_sub(y.min(sh)));
            if w == 0 || h == 0 {
                return None;
            }
            Some((x, y, w, h))
        }
        None => Some((0, 0, sw, sh)),
    }
}

pub(super) fn apply_scissor(
    pass: &mut wgpu::RenderPass<'_>,
    scissor: &Option<ResolvedRect>,
    slot: Option<usize>,
    target: LayerTarget,
) -> bool {
    let (sw, sh) = (target.width, target.height);
    let requested = scissor.map(|rect| (rect.x, rect.y, rect.width, rect.height));
    let pixels = scissor_rect(scissor, target);
    match pixels {
        Some((x, y, w, h)) => {
            pass.set_scissor_rect(x, y, w, h);
            riode_core::runtime::frame_trace::event(
                "raster.scissor",
                format_args!(
                    "target={slot:?} requested={requested:?} viewport=({sw}, {sh}) pixels=({x}, {y}, {w}, {h}) emitted=true effective=({x}, {y}, {w}, {h})",
                ),
            );
            true
        }
        None => {
            riode_core::runtime::frame_trace::event(
                "raster.scissor",
                format_args!(
                    "target={slot:?} requested={requested:?} viewport=({sw}, {sh}) pixels=None emitted=false",
                ),
            );
            false
        }
    }
}

pub(super) struct ScissorState<'a> {
    pub target: LayerTarget,
    pub slot: Option<usize>,
    pub previous: &'a mut Option<(u32, u32, u32, u32)>,
}

pub(super) fn apply_scissor_cached(
    pass: &mut wgpu::RenderPass<'_>,
    scissor: &Option<ResolvedRect>,
    state: ScissorState<'_>,
) -> bool {
    let ScissorState {
        target,
        slot,
        previous,
    } = state;
    let (sw, sh) = (target.width, target.height);
    let requested = scissor.map(|rect| (rect.x, rect.y, rect.width, rect.height));
    let pixels = scissor_rect(scissor, target);
    match pixels {
        Some(rect) => {
            let cached_before = *previous;
            let emitted = cached_before != Some(rect);
            if emitted {
                pass.set_scissor_rect(rect.0, rect.1, rect.2, rect.3);
                *previous = Some(rect);
            }
            riode_core::runtime::frame_trace::event(
                "raster.scissor",
                format_args!(
                    "target={slot:?} requested={requested:?} viewport=({sw}, {sh}) pixels={rect:?} cached_before={:?} emitted={emitted} effective={:?}",
                    cached_before,
                    *previous,
                ),
            );
            true
        }
        None => {
            riode_core::runtime::frame_trace::event(
                "raster.scissor",
                format_args!(
                    "target={slot:?} requested={requested:?} viewport=({sw}, {sh}) pixels=None emitted=false effective={:?}",
                    *previous,
                ),
            );
            false
        }
    }
}

pub(super) fn apply_pipeline_cached<'a>(
    pass: &mut wgpu::RenderPass<'a>,
    pipeline: &'a wgpu::RenderPipeline,
    previous: &mut Option<*const wgpu::RenderPipeline>,
) {
    let current = pipeline as *const _;
    if *previous != Some(current) {
        pass.set_pipeline(pipeline);
        *previous = Some(current);
    }
}

pub(super) fn apply_bind_group_cached<'a>(
    pass: &mut wgpu::RenderPass<'a>,
    index: u32,
    bind_group: &'a wgpu::BindGroup,
    offsets: &[u32],
    previous: &mut Option<*const wgpu::BindGroup>,
) {
    let current = bind_group as *const _;
    if *previous != Some(current) {
        pass.set_bind_group(index, bind_group, offsets);
        *previous = Some(current);
    }
}

/// Drops the borrows a pass was opened with, so it can be parked in a field between chunks.
/// wgpu owns this erasure (`forget_lifetime`), which is why it is safe here: the same guarantee
/// the engine relied on through `transmute`, now stated by the crate that can check it.
#[inline(always)]
pub(super) fn erase_pass<'p>(p: wgpu::RenderPass<'p>) -> wgpu::RenderPass<'static> {
    p.forget_lifetime()
}
