// Responsibility: The `RIODE_SHOW_DAMAGE` overlay: the quads it appends and the pass that draws them.

use super::super::gpu_time::GpuPhase;
use super::*;

impl WgpuRenderer {
    /// Appends the overlay's quads: one tinted rect over every region this frame was told to
    /// repaint, in device pixels, as a vertex range the overlay pass draws.
    ///
    /// The region is the *request* — what the damage plan claims changed — not the union of what
    /// the chunk loop then executed, which is a subset of it. A plan that over-claims shows up as
    /// a tint wider than the change; one that under-claims shows a change with no tint over it.
    ///
    /// Called *after* `Batch::plan`, which rebuilds the vertex arrays from the ops that reference
    /// them and drops everything else. These quads belong to the overlay pass and to no op, so
    /// pushing them before the plan leaves an empty range and an overlay that draws nothing.
    pub(super) fn push_damage_tint(
        batch: &mut Batch,
        rects: &[ResolvedRect],
        scale: f32,
    ) -> Option<(u32, u32)> {
        // Magenta at a third: unmistakable against any UI, and still transparent enough to read
        // the frame underneath it.
        let tint = Color::rgba().r(1.0).g(0.0).b(0.55).a(0.33).call();
        let start = counts::fitted(batch.rect_verts.len());
        for rect in rects {
            let device = ResolvedRect::builder()
                .x(rect.x * scale)
                .y(rect.y * scale)
                .width(rect.width * scale)
                .height(rect.height * scale)
                .build();
            batch.push_rect_dev(&device, tint);
        }
        let count = counts::fitted(batch.rect_verts.len()) - start;
        (count > 0).then_some((start, count))
    }

    /// Draws the damage overlay over the finished frame.
    ///
    /// Its own pass, loaded rather than cleared, and after every scene op: a debug tint that
    /// content or the blit could occlude would be a tint that lies.
    pub(super) fn encode_damage_tint(
        &self,
        enc: &mut wgpu::CommandEncoder,
        start: u32,
        count: u32,
    ) {
        let (width, height) = (self.gpu.target.0.max(1), self.gpu.target.1.max(1));
        let Ok(ortho) = self
            .buffers
            .alloc_ortho(width as f32, height as f32, Point::ZERO)
        else {
            return;
        };
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("damage-overlay-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.gpu.persistent_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            timestamp_writes: self.gpu.timing.marks(GpuPhase::Overlay),
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipes.rect_tint_pipeline);
        pass.set_bind_group(0, &self.buffers.ortho_bg, &[ortho.offset()]);
        pass.set_vertex_buffer(0, self.buffers.vert_buf.slice(..));
        encode_census::drawn(count, 1);
        pass.draw(start..start + count, 0..1);
    }
}
