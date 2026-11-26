// Responsibility: Chunk damage selection, repaint clipping, and raster tracing.

use super::super::imports::*;

/// A backdrop-reading layer samples its parent target, which on a partial
/// frame holds only the repaint clip. Such a chunk is rebuilt whole so nested
/// effects see a complete backdrop.
pub(crate) fn needs_full_rebuild(chunk: &riode::scene::SceneChunk) -> bool {
    chunk.commands.iter().any(|command| {
        matches!(
            command,
            SceneCommand::BeginLayer { paint, .. } if paint.reads_backdrop()
        )
    })
}

/// Widens `damage` to the bounds of every chunk this frame replays unclipped.
///
/// A chunk holding a backdrop-reading layer is rebuilt whole, so its entire
/// bounds repaint — and repainting an effect layer composites it over whatever
/// its parent target still holds. Unless the erase covers those bounds too,
/// every such layer blends over its own previous output and the content
/// accumulates: translucent text darkens, glass turns opaque. Expanding the
/// damage keeps the erased set and the repainted set equal.
pub(crate) fn expand_unclipped_rebuilds(scene: &Scene, damage: &mut DamageRegion) {
    loop {
        let mut grew = false;
        for chunk in &scene.chunks {
            if !needs_full_rebuild(chunk) {
                continue;
            }
            let known = damage.rects();
            if known.iter().any(|rect| rect.contains_rect(&chunk.bounds)) {
                continue;
            }
            if known.iter().any(|rect| rect.overlaps(&chunk.bounds)) {
                damage.push(chunk.bounds);
                grew = true;
            }
        }
        if !grew {
            return;
        }
    }
}

/// The clips this chunk should be rasterized under this frame.
pub(super) fn repaint_clips(
    chunk: &riode::scene::SceneChunk,
    repaint: &DamageRegion,
    clear: bool,
) -> Vec<Option<ResolvedRect>> {
    if clear || needs_full_rebuild(chunk) {
        return vec![None];
    }
    repaint
        .rects()
        .iter()
        .filter_map(|rect| {
            let clip = chunk.bounds.intersect(rect);
            (!clip.is_empty()).then_some(Some(clip))
        })
        .collect()
}

pub(super) struct ChunkTrace {
    pub(super) selected: bool,
    pub(super) clear: bool,
    pub(super) hits_damage: bool,
    pub(super) hits_stale: bool,
}

pub(super) fn trace_chunk(index: usize, chunk: &riode::scene::SceneChunk, trace: ChunkTrace) {
    let ChunkTrace {
        selected,
        clear,
        hits_damage,
        hits_stale,
    } = trace;
    if !riode::runtime::frame_trace::enabled() {
        return;
    }
    let (materials, glyphs, images) = chunk.commands.iter().fold(
        (0usize, 0usize, 0usize),
        |(materials, glyphs, images), cmd| match cmd {
            SceneCommand::DrawSurface { .. } => (materials + 1, glyphs, images),
            SceneCommand::DrawGlyphs { .. } => (materials, glyphs + 1, images),
            SceneCommand::DrawImage { .. } => (materials, glyphs, images + 1),
            _ => (materials, glyphs, images),
        },
    );
    riode::runtime::frame_trace::event(
        "raster.chunk",
        format_args!(
            "index={index} owner={:?} selected={selected} clear={clear} damage={hits_damage} stale={hits_stale} fresh={} bounds={:?} clips={:?} draws=(mat:{materials},glyph:{glyphs},image:{images})",
            chunk.trace_owner,
            chunk.fresh,
            chunk.bounds,
            chunk.inherited_clips.iter().map(|c| c.rect).collect::<Vec<_>>(),
        ),
    );
}
