// Responsibility: Converts scene scissor rectangles into WGPU pass state.

use super::imports::*;

pub(super) fn scissor_rect(
    scissor: &Option<ResolvedRect>,
    sw: u32,
    sh: u32,
) -> Option<(u32, u32, u32, u32)> {
    match scissor {
        Some(r) => {
            // A scissor must never be *smaller* than the requested rect:
            // rounding both edges independently insets it by up to one device
            // pixel whenever an edge is fractional (transformed/posed layers
            // and material stamps), leaving thin seams that travel with
            // moving content. Floor the origin and ceil the far edge; the
            // clip stack's integerized rects are unaffected.
            let x = r.x.max(0.0).floor() as u32;
            let y = r.y.max(0.0).floor() as u32;
            let xe = (r.x + r.width).max(0.0).ceil() as u32;
            let ye = (r.y + r.height).max(0.0).ceil() as u32;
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
    target: Option<usize>,
    sw: u32,
    sh: u32,
) -> bool {
    let requested = scissor.map(|rect| (rect.x, rect.y, rect.width, rect.height));
    let pixels = scissor_rect(scissor, sw, sh);
    match pixels {
        Some((x, y, w, h)) => {
            pass.set_scissor_rect(x, y, w, h);
            riode::runtime::frame_trace::event(
                "raster.scissor",
                format_args!(
                    "target={target:?} requested={requested:?} viewport=({sw}, {sh}) pixels=({x}, {y}, {w}, {h}) emitted=true effective=({x}, {y}, {w}, {h})",
                ),
            );
            true
        }
        None => {
            riode::runtime::frame_trace::event(
                "raster.scissor",
                format_args!(
                    "target={target:?} requested={requested:?} viewport=({sw}, {sh}) pixels=None emitted=false",
                ),
            );
            false
        }
    }
}

pub(super) struct ScissorState<'a> {
    pub sw: u32,
    pub sh: u32,
    pub previous: &'a mut Option<(u32, u32, u32, u32)>,
}

pub(super) fn apply_scissor_cached(
    pass: &mut wgpu::RenderPass<'_>,
    scissor: &Option<ResolvedRect>,
    target: Option<usize>,
    state: ScissorState<'_>,
) -> bool {
    let ScissorState { sw, sh, previous } = state;
    let requested = scissor.map(|rect| (rect.x, rect.y, rect.width, rect.height));
    let pixels = scissor_rect(scissor, sw, sh);
    match pixels {
        Some(rect) => {
            let cached_before = *previous;
            let emitted = cached_before != Some(rect);
            if emitted {
                pass.set_scissor_rect(rect.0, rect.1, rect.2, rect.3);
                *previous = Some(rect);
            }
            riode::runtime::frame_trace::event(
                "raster.scissor",
                format_args!(
                    "target={target:?} requested={requested:?} viewport=({sw}, {sh}) pixels={rect:?} cached_before={:?} emitted={emitted} effective={:?}",
                    cached_before,
                    *previous,
                ),
            );
            true
        }
        None => {
            riode::runtime::frame_trace::event(
                "raster.scissor",
                format_args!(
                    "target={target:?} requested={requested:?} viewport=({sw}, {sh}) pixels=None emitted=false effective={:?}",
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
    previous: &mut Option<*const wgpu::BindGroup>,
) {
    let current = bind_group as *const _;
    if *previous != Some(current) {
        pass.set_bind_group(index, bind_group, &[]);
        *previous = Some(current);
    }
}

#[inline(always)]
pub(super) unsafe fn erase_pass<'p, 'q>(p: wgpu::RenderPass<'p>) -> wgpu::RenderPass<'q> {
    // SAFETY: render-pass lifetimes are erased by design; the caller guarantees
    // the pass does not outlive the resources it borrows.
    unsafe { std::mem::transmute(p) }
}
