use riode::foundation::ResolvedRect;

pub fn scissor_rect(
    scissor: &Option<ResolvedRect>,
    sw: u32,
    sh: u32,
) -> Option<(u32, u32, u32, u32)> {
    match scissor {
        Some(r) => {
            let x = r.x.max(0.0).round() as u32;
            let y = r.y.max(0.0).round() as u32;
            let xe = (r.x + r.width).max(0.0).round() as u32;
            let ye = (r.y + r.height).max(0.0).round() as u32;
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

pub fn apply_scissor(
    pass: &mut wgpu::RenderPass<'_>,
    scissor: &Option<ResolvedRect>,
    sw: u32,
    sh: u32,
) -> bool {
    match scissor_rect(scissor, sw, sh) {
        Some((x, y, w, h)) => {
            pass.set_scissor_rect(x, y, w, h);
            true
        }
        None => false,
    }
}

pub(super) fn apply_scissor_cached(
    pass: &mut wgpu::RenderPass<'_>,
    scissor: &Option<ResolvedRect>,
    sw: u32,
    sh: u32,
    previous: &mut Option<(u32, u32, u32, u32)>,
) -> bool {
    match scissor_rect(scissor, sw, sh) {
        Some(rect) => {
            if *previous != Some(rect) {
                pass.set_scissor_rect(rect.0, rect.1, rect.2, rect.3);
                *previous = Some(rect);
            }
            true
        }
        None => false,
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
    std::mem::transmute(p)
}
