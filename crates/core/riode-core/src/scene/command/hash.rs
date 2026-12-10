// Responsibility: The identity a display list hashes by — the bit patterns, the pass chains, and a
// paint bundle's landing fields, each stated once so a chunk key and its reader cannot disagree.

use super::*;

/// Bit-stable identity of a placement transform, for fragment cache keys.
pub fn transform_bits(t: &Transform) -> [u32; 6] {
    [
        t.a.to_bits(),
        t.b.to_bits(),
        t.c.to_bits(),
        t.d.to_bits(),
        t.tx.to_bits(),
        t.ty.to_bits(),
    ]
}

pub(super) fn point_bits(p: &Point) -> [u32; 2] {
    [p.x.to_bits(), p.y.to_bits()]
}

pub(super) fn rect_bits(r: &ResolvedRect) -> [u32; 4] {
    [
        r.x.to_bits(),
        r.y.to_bits(),
        r.width.to_bits(),
        r.height.to_bits(),
    ]
}

pub(super) fn color_bits(c: &Color) -> [u32; 4] {
    [c.r.to_bits(), c.g.to_bits(), c.b.to_bits(), c.a.to_bits()]
}

pub(super) fn image_bits(img: &ImageSource) -> [usize; 3] {
    [
        Arc::as_ptr(&img.data) as usize,
        img.width as usize,
        img.height as usize,
    ]
}

/// The three parts of an image cut that change pixels: its box, its corners and its curve.
pub(super) fn cut_bits(cut: ImageCut) -> ([u32; 4], [u32; 4], u32) {
    (
        rect_bits(&cut.box_rect),
        cut.corners.map(f32::to_bits),
        cut.exponent.to_bits(),
    )
}

/// Hashes a paint chain: the allocation that *carries* the payload, plus each pass's revision.
///
/// The first version of this hashed only the program descriptor — body, lane count, needs, blend,
/// space — so that a chain rebuilt from the same programs reused a retained chunk. That was a wrong
/// key, not a better one: `Fill::solid(red)` and `Fill::solid(blue)` share a descriptor and differ
/// only in their uniforms, so the two merged under one key and a retained layer served the old
/// colour. A retained-texture regression test caught it, which is the only reason it is not in a
/// release.
///
/// The address is the payload's identity for every pass that has not declared a better one, and it
/// is sound because a cached chunk holds the stream it was keyed on (see `CachedChunk::retained`).
/// [`Pass::revision`] closes the hole that pure address identity could not: a pass whose uniforms
/// read state behind a `Cell`, a signal or any other handle changes nothing about its address, so
/// before this it could replay stale uniforms forever.
///
/// Fully structural identity needs each pass's *evaluated* uniforms, which means asking every pass
/// for them against the geo the renderer will use — work that belongs with the passes, not with this
/// function. Until a pass can answer that, hashing its descriptor alone is a collision waiting for
/// the first two colours.
///
/// Pointer identity is safe here because every consumer of this hash retains the chain: `SceneChunk`
/// (retained chunks) keeps the command stream, and the material/effect caches keep a `LayerPaint`
/// clone. A live cached entry pins its pointer, so a different chain can never be allocated at that
/// address while the entry exists (no ABA).
pub(super) fn hash_chain<P>(chain: Option<&Arc<Vec<P>>>, h: &mut impl Hasher)
where
    P: std::ops::Deref<Target = dyn Pass>,
{
    match chain {
        None => 0u8.hash(h),
        Some(passes) => {
            1u8.hash(h);
            passes.len().hash(h);
            for pass in passes.iter() {
                let pass: &dyn Pass = &**pass;
                (pass as *const dyn Pass).hash(h);
                pass.revision().hash(h);
                // The descriptor still contributes: a zero-sized pass has no payload and therefore
                // no address of its own, so what distinguishes two of them is what they declare.
                let body = pass.body();
                (body.as_ptr() as usize).hash(h);
                body.len().hash(h);
                pass.param_lanes().hash(h);
                pass.needs().bits().hash(h);
                pass.blend_mode().hash(h);
            }
        }
    }
}

/// One paint bundle's identity, whole.
///
/// The five chains answer *what is painted*; the three scalars answer *how it lands*, and a chunk
/// key that ignored them would replay an encode laid out for a different target size
/// (`resolution`), a different policy for a read outside the capture (`boundary`), or no coverage
/// at all (`mask`). None of the three names an allocation, so unlike a chain they cannot fall back
/// on address identity: they are hashed by value, and `resolution` by its bits because `f32` has no
/// `Hash`.
///
/// `boundary` and a mask stage's `op` are hashed by discriminant rather than by a hand-written id:
/// both are enums of unit variants, and a hand-written id is one more table to keep in step with
/// the variant list.
pub(super) fn hash_paint(paint: &LayerPaint, h: &mut impl Hasher) {
    hash_chain(paint.underlay.as_ref().map(|c| &c.passes), h);
    hash_chain(paint.shape.as_ref().map(|c| &c.passes), h);
    hash_chain(paint.surface.as_ref().map(|c| &c.passes), h);
    hash_chain(paint.after_children.as_ref().map(|c| &c.passes), h);
    hash_chain(paint.composite.as_ref().map(|c| &c.passes), h);
    paint.resolution.to_bits().hash(h);
    std::mem::discriminant(&paint.boundary).hash(h);
    match paint.mask.as_ref() {
        None => 0u8.hash(h),
        Some(mask) => {
            1u8.hash(h);
            mask.stages().len().hash(h);
            for stage in mask.stages() {
                std::mem::discriminant(&stage.op).hash(h);
                let pass: &dyn Pass = &*stage.pass;
                (pass as *const dyn Pass).hash(h);
                pass.revision().hash(h);
            }
        }
    }
}
