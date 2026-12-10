use super::imports::*;

#[path = "scene_build/damage.rs"]
mod damage;

#[path = "scene_build/rasterize.rs"]
mod rasterize;

#[path = "scene_build/cache_chunk.rs"]
mod cache_chunk;

#[path = "scene_build/selection.rs"]
mod selection;
pub(super) use damage::{dependencies, expand_unclipped_rebuilds, Dependency};
pub(super) use rasterize::RasterOptions;
pub(super) use selection::SelectionIndex;

#[allow(clippy::too_many_arguments)]
fn replay_cached_chunk(
    batch: &mut Batch,
    cached: &CachedChunk,
    atlas: &mut GlyphAtlas,
    images: &mut ImageCache,
    translation: Option<Point>,
    clip: Option<ResolvedRect>,
) {
    let rect_base = counts::fitted(batch.rect_verts.len());
    let glyph_base = counts::fitted(batch.glyph_verts.len());
    let path_base = counts::fitted(batch.path_verts.len());
    let image_base = counts::fitted(batch.image_verts.len());
    let image_bind_base = counts::fitted(batch.image_binds.len());

    // Keep replayed glyph cells and image textures hot in their LRUs.
    for slot in &cached.atlas_slots {
        atlas.touch(*slot);
    }
    for image in &cached.image_binds {
        images.touch(image.key);
    }
    // What this replay is about to copy, counted where the copying happens: R23's question is not
    // how many frames hit the cache but how much each hit re-emits.
    let _ = (
        cached.ops.len(),
        cached.rects.len() + cached.glyphs.len() + cached.paths.len() + cached.images.len(),
    );
    // What this replay is about to copy, counted where the copying happens: R23's question is not
    // how many frames hit the cache but how much each hit re-emits.
    encode_census::replay(
        cached.ops.len(),
        cached.rects.len() + cached.glyphs.len() + cached.paths.len() + cached.images.len(),
    );
    cached.append(
        &mut ChunkVerts {
            rects: &mut batch.rect_verts,
            glyphs: &mut batch.glyph_verts,
            paths: &mut batch.path_verts,
            images: &mut batch.image_verts,
        },
        translation,
    );
    batch.image_binds.extend(cached.image_binds.iter().cloned());
    batch.ops.extend(cached.ops.iter().map(|op| {
        ChunkCache::rebased(
            op,
            ChunkBases {
                rect: rect_base,
                glyph: glyph_base,
                path: path_base,
                image: image_base,
                image_bind: image_bind_base,
            },
            translation,
            clip,
        )
    }));
}
