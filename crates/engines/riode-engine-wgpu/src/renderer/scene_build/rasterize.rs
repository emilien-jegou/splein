// Responsibility: Chunk selection, one-shot emission, and per-scissor replay.

use std::time::Instant;

#[path = "rasterize/replay.rs"]
mod replay;

use super::super::imports::*;
use super::super::WgpuRenderer;
use super::damage::{reads_beyond_its_output, repaint_clips, trace_chunk, ChunkTrace};

/// Frame-level rasterization intent.
pub(crate) struct RasterOptions<'a> {
    pub clear: bool,
    pub repaint: &'a DamageRegion,
    pub measure_renderer_timing: bool,
}

impl WgpuRenderer {
    pub(crate) fn rasterize_chunks(
        &mut self,
        scene: &Scene,
        stale: &[ResolvedRect],
        options: RasterOptions<'_>,
        coverage: &mut FrameCoverage,
    ) -> Option<u64> {
        let RasterOptions {
            clear,
            repaint,
            measure_renderer_timing,
        } = options;
        // The logical surface, which is `target / scale` at every factor — the same expression
        // `FrameCoverage` is built from, so the rect a chunk is culled against and the rect its
        // damage is clipped to are one rect. `config` is the *window*, and `scale` already carries
        // the supersampling factor, so dividing the window by it shortened this viewport by exactly
        // `render_scale` and culled everything past the halfway point at a factor of two.
        let viewport = ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(self.gpu.target.0 as f32 / self.scale)
            .height(self.gpu.target.1 as f32 / self.scale)
            .build();
        let scene_build_started = measure_renderer_timing.then(Instant::now);

        // Tile index: chunks that survive viewport culling are bucketed by
        // screen tile, so damage selection queries a few tiles instead of
        // testing every chunk against every damage rect. Tile hits are
        // conservative; each candidate is then probed precisely.
        let (hits_damage, hits_stale) = if clear {
            (vec![false; scene.len()], vec![false; scene.len()])
        } else {
            self.chunk_hits(scene, stale, repaint, viewport)
        };

        for (index, chunk) in scene.iter().enumerate() {
            if !chunk.bounds.overlaps(&viewport) {
                riode_core::runtime::frame_trace::event(
                    "raster.chunk",
                    format_args!(
                        "index={index} owner={:?} selected=false reason=viewport bounds={:?}",
                        chunk.trace_owner, chunk.bounds,
                    ),
                );
                continue;
            }
            let hit_damage = hits_damage[index];
            let hit_stale = hits_stale[index];
            let selected = clear || hit_damage || hit_stale;
            trace_chunk(
                index,
                chunk,
                ChunkTrace {
                    selected,
                    clear,
                    hits_damage: hit_damage,
                    hits_stale: hit_stale,
                },
            );
            if !selected {
                continue;
            }
            let clips = repaint_clips(chunk, repaint, clear);
            riode_core::runtime::frame_trace::event(
                "raster.clip",
                format_args!(
                    "index={index} bounds={:?} inherited={:?} repaint={:?} clips={:?} distance={}",
                    chunk.bounds,
                    chunk
                        .inherited_clips
                        .iter()
                        .map(|c| c.rect)
                        .collect::<Vec<_>>(),
                    repaint.rects(),
                    clips,
                    reads_beyond_its_output(chunk),
                ),
            );
            coverage.record_chunk(chunk, &clips);
            self.rasterize_one(chunk, &clips);
        }
        scene_build_started.map(|started| counts::nanos(started.elapsed().as_nanos()))
    }

    /// Which chunks the damage and the stale rects touch, one flag each.
    ///
    /// Tile index: chunks that survive viewport culling are bucketed by screen tile, so damage
    /// selection queries a few tiles instead of testing every chunk against every damage rect.
    /// Tile hits are conservative; each candidate is then probed precisely. A `clear` frame
    /// selects everything, so the caller does not ask.
    fn chunk_hits(
        &mut self,
        scene: &Scene,
        stale: &[ResolvedRect],
        repaint: &DamageRegion,
        viewport: ResolvedRect,
    ) -> (Vec<bool>, Vec<bool>) {
        let mut hits_damage = vec![false; scene.len()];
        let mut hits_stale = vec![false; scene.len()];
        let tile_index = self.selection.resolve(scene, viewport);
        let stale_logical: Vec<ResolvedRect> = stale
            .iter()
            .map(|rect| {
                ResolvedRect::builder()
                    .x(rect.x / self.scale)
                    .y(rect.y / self.scale)
                    .width(rect.width / self.scale)
                    .height(rect.height / self.scale)
                    .build()
            })
            .collect();
        // Clipped to the window: damage outside it cannot be drawn, and feeding a
        // 200 000 px scroll item's rect to the mask is what produced an
        // unenumerable one. The mask's overflow flag is the backstop, not the rule.
        let damage_tiles =
            TileMask::from_rects(repaint.rects().iter().filter_map(|r| clip(*r, viewport)));
        let stale_tiles =
            TileMask::from_rects(stale_logical.iter().filter_map(|r| clip(*r, viewport)));
        let mut candidates = Vec::new();
        tile_index.query_into(&damage_tiles, &mut candidates);
        for &chunk in &candidates {
            let chunk = chunk as usize;
            if !hits_damage[chunk] {
                hits_damage[chunk] = repaint
                    .rects()
                    .iter()
                    .any(|rect| scene[chunk].bounds.overlaps(rect));
            }
        }
        candidates.clear();
        tile_index.query_into(&stale_tiles, &mut candidates);
        for chunk in candidates {
            let chunk = chunk as usize;
            if !hits_stale[chunk] {
                hits_stale[chunk] = stale_logical
                    .iter()
                    .any(|rect| scene[chunk].bounds.overlaps(rect));
            }
        }
        (hits_damage, hits_stale)
    }
}

/// The part of `rect` inside `viewport`, or `None` when it lies entirely outside.
fn clip(rect: ResolvedRect, viewport: ResolvedRect) -> Option<ResolvedRect> {
    let x = rect.x.max(viewport.x);
    let y = rect.y.max(viewport.y);
    let right = (rect.x + rect.width).min(viewport.x + viewport.width);
    let bottom = (rect.y + rect.height).min(viewport.y + viewport.height);
    (right > x && bottom > y).then(|| {
        ResolvedRect::builder()
            .x(x)
            .y(y)
            .width(right - x)
            .height(bottom - y)
            .build()
    })
}
