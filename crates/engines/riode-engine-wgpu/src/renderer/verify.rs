// Responsibility: Render one frame twice — as planned and from scratch — and report where they differ.

use super::imports::*;
use super::WgpuRenderer;

/// Where a partially repainted frame and a from-scratch frame disagree.
///
/// This is the instrument the coverage audit cannot be: the audit is structural and runs every frame,
/// but it can only speak about intermediates it can reason about, and it deliberately says nothing
/// about the frame target — whether an unpainted texel there is still the right one is `DamagePlan`'s
/// claim. Comparing the two arms settles that claim directly, at the price of a second render, so it
/// belongs in probes and in a diagnostic mode rather than in the shipped path.
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameVerify {
    /// Pixels that differ, in device px.
    pub differing_px: usize,
    /// The largest per-channel difference, in 8-bit codes.
    pub worst_delta: i32,
    /// Bounding box of the differing pixels, device px.
    pub region: Option<ResolvedRect>,
    /// What the planned frame's passes read past what it wrote.
    pub partial: SourceCoverage,
    /// The same, for the from-scratch arm. Its `frame_px` is zero by construction: a full repaint
    /// leaves nothing unread.
    pub full: SourceCoverage,
}

impl WgpuRenderer {
    /// Renders `damage` into the target, then the same scene from scratch, and compares the two.
    ///
    /// Expects the target to already hold the previous frame — call it on a frame that follows at
    /// least one full render, which is what a demo's steady state is. It clears the chunk and layer
    /// caches for the second arm so the reference really is from scratch rather than a replay of what
    /// the first arm computed, and it leaves `clear_next` set so the next real frame starts from a
    /// known target rather than from the reference render's output.
    pub fn verify_frame(
        &mut self,
        scene: &Scene,
        base_color: Color,
        damage: &DamageRegion,
    ) -> Result<FrameVerify, BackendError> {
        self.render_scene_offscreen(scene, base_color, damage)?;
        let partial_px = self.readback.readback_rgba8(&self.gpu)?;
        let partial = self.last_coverage;

        self.chunks.clear();
        self.layers.clear();
        self.clear_next = true;
        self.render_scene_offscreen(scene, base_color, &self.target_damage())?;
        let full_px = self.readback.readback_rgba8(&self.gpu)?;
        let full = self.last_coverage;
        // The next real frame must not inherit the reference render's target.
        self.clear_next = true;

        Ok(compare(
            partial_px,
            full_px,
            self.gpu.config.width as usize,
            partial,
            full,
        ))
    }

    /// Damage covering the whole target, in logical px.
    pub(super) fn target_damage(&self) -> DamageRegion {
        let mut damage = DamageRegion::new();
        damage.push(
            ResolvedRect::builder()
                .x(0.0)
                .y(0.0)
                .width(self.gpu.target.0.max(1) as f32 / self.scale)
                .height(self.gpu.target.1.max(1) as f32 / self.scale)
                .build(),
        );
        damage
    }
}

/// Pixel comparison of the two arms.
fn compare(
    planned: Vec<u8>,
    reference: Vec<u8>,
    width: usize,
    partial: SourceCoverage,
    full: SourceCoverage,
) -> FrameVerify {
    let mut verify = FrameVerify {
        partial,
        full,
        ..FrameVerify::default()
    };
    if planned.len() != reference.len() || width == 0 {
        return verify;
    }
    let (mut left, mut top, mut right, mut bottom) = (usize::MAX, usize::MAX, 0usize, 0usize);
    for index in 0..planned.len() / 4 {
        let at = index * 4;
        let (a, b) = (&planned[at..at + 4], &reference[at..at + 4]);
        if a == b {
            continue;
        }
        verify.differing_px += 1;
        let delta = (0..4)
            .map(|channel| (b[channel] as i32 - a[channel] as i32).abs())
            .max()
            .unwrap_or(0);
        verify.worst_delta = verify.worst_delta.max(delta);
        let (x, y) = (index % width, index / width);
        left = left.min(x);
        top = top.min(y);
        right = right.max(x + 1);
        bottom = bottom.max(y + 1);
    }
    verify.region = (verify.differing_px > 0).then(|| {
        ResolvedRect::builder()
            .x(left as f32)
            .y(top as f32)
            .width((right - left) as f32)
            .height((bottom - top) as f32)
            .build()
    });
    verify
}
