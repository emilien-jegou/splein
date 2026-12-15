// Responsibility: Computes stable cache identities and translation-only chunk offsets.

use super::imports::*;

fn rect_key<H: Hasher>(rect: &ResolvedRect, hasher: &mut H) {
    rect.x.to_bits().hash(hasher);
    rect.y.to_bits().hash(hasher);
    rect.width.to_bits().hash(hasher);
    rect.height.to_bits().hash(hasher);
}

fn shift_rect(rect: ResolvedRect, dx: f32, dy: f32) -> ResolvedRect {
    ResolvedRect::builder()
        .x(rect.x + dx)
        .y(rect.y + dy)
        .width(rect.width)
        .height(rect.height)
        .build()
}

/// Device-space translation of a chunk when its base is translation-only.
pub(crate) fn chunk_translation(chunk: &SceneChunk) -> Option<Point> {
    let base = chunk_base(chunk);
    base.is_translation().then(|| Point::new(base.tx, base.ty))
}

/// Identity of a chunk's emitted output: content, clips and scale, plus residual placement.
///
/// Translation-only chunks normalize their base translation out of the key and store geometry
/// relative to it; replay adds the live translation back. Other placements remain in the key
/// because cached ops and vertices contain device-space geometry.
pub(crate) fn chunk_key(
    chunk: &SceneChunk,
    scale_q16: u16,
    scale: f32,
    repaint_clip: Option<&ResolvedRect>,
) -> u64 {
    let mut hasher = rustc_hash::FxHasher::default();
    std::mem::discriminant(&chunk.tag).hash(&mut hasher);
    if let ChunkTag::Overlay(producer) = chunk.tag {
        producer.hash(&mut hasher);
    }
    chunk
        .content_hash
        .unwrap_or_else(|| hash_commands(&chunk.commands))
        .hash(&mut hasher);
    let translation = chunk_translation(chunk);
    if translation.is_some() {
        0x5Au8.hash(&mut hasher);
    } else {
        transform_bits(&chunk.placement).hash(&mut hasher);
        chunk.abs_origin.x.to_bits().hash(&mut hasher);
        chunk.abs_origin.y.to_bits().hash(&mut hasher);
    }
    scale_q16.hash(&mut hasher);
    scale.to_bits().hash(&mut hasher);
    chunk.inherited_clips.len().hash(&mut hasher);
    for clip in chunk.inherited_clips.iter() {
        let rect = translation.map_or(clip.rect, |offset| {
            shift_rect(clip.rect, -offset.x, -offset.y)
        });
        rect_key(&rect, &mut hasher);
    }
    repaint_clip.is_some().hash(&mut hasher);
    if let Some(clip) = repaint_clip {
        let rect = translation.map_or(*clip, |offset| {
            shift_rect(*clip, -offset.x, -offset.y)
        });
        rect_key(&rect, &mut hasher);
    }
    hasher.finish()
}
