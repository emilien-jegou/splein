# The glyph selection policy

`roadmap/architecture-text.md` Phase 1's deliverable. Every later glyph mode — colour, transformed
masks, path/DF — needs a place to be selected and a fallback that is always valid; without one, they
get added one at a time and the result is the "one underspecified cache" the reference renderers
avoid. These are decisions, not options.

Decided 2026-12-14 on judgement: the baseline (`glyph-baseline.md`) says where the cost is, but only
a policy can say what a run *should* be drawn with.

## The unit: a subrun

A **subrun** is a maximal contiguous span of one run's glyphs, in paint order, that agree on the
selection key. Not a glyph (a mode change per glyph would flush the batch per glyph); not the run (a
mixed run would take the worst mode for all of it); not a block (a block is a layout idea and the
engine never sees one).

The key is exactly what changes the *representation*:

| in the key | why | out of the key | why |
|---|---|---|---|
| font identity (the `Arc<FontData>` the run carries) | one bitmap serves one face, and a colour glyph is a face-level fact | colour, opacity, shadow, blend | paint-time; a subrun drawn twice in two colours is one preparation |
| size, quantized (existing `raster_size_bits`) | one bitmap per size bucket | pen positions | placement, and the phase already keys the bitmap |
| raster scale bucket (`quantize_raster_scale`, 1/16 px) | the resolution the coverage is made at | clip | a clip changes what is drawn, not how it was made |
| transform class — `Aligned` \| `UniformScale` \| `Affine` | decides whether an axis-aligned raster can serve the glyph at all | chunk identity | chunk reuse is a different cache with its own key |
| the selection policy's own version | a policy change must invalidate | | |

`Aligned` is pure translation, `UniformScale` is `b == c == 0` with `a == d`, `Affine` is everything
else. This is the classification `GlyphRaster` already carries from core to the engine, extended by
one variant — and it is the reason a uniform scale needs no new mode: since the raster-scale policy
folds `sqrt|det|` in, `UniformScale` is coverage at the right resolution. Only `Affine` is
stretched.

## The four caches are four keys, and none of them is another

| cache | answers | keyed on |
|---|---|---|
| shaped layout | "what are the glyphs of this text" | text, font request, attributes |
| subrun selection | "how is this span drawn" | the table above |
| glyph bitmap/atlas locator | "where is this coverage" | font, glyph id, size, phase, scale (existing `atlas_key`) |
| chunk reuse | "can this display list replay" | chunk content hash, clips, placement class |

A subrun key changing must not invalidate the shaped run, and an atlas repack must not change a
subrun key — it invalidates locators, which is one level down. Writing this down is the point: three
of the four already exist and the failure mode being prevented is a future mode quietly coupling two
of them.

## Mode choice, in order

1. **Coverage** — always available, always valid, and the fallback chain's end.
2. **Colour** (Phase 4) — when the font's source for this glyph is a non-mask payload. It is not a
   preference: coverage cannot represent it at all, which is why it ranks above any quality
   argument.
3. **Path / distance-field** — only when coverage would have to be rasterized above the scale clamp
   (a run scaled past 4× device) *and* the size is large enough that tessellating the outline is
   cheaper than drawing a stretched raster. Below the clamp, coverage at the right resolution wins:
   the baseline measures a stretched raster as cheap and only the large-type case as expensive.

Each row is a *rule the engine branches on*, not a heuristic that samples a counter — the policy must
be able to answer for a run without having drawn it.

## Fallback, and what never happens

| case | answer |
|---|---|
| font supplies no colour payload for a glyph it claimed | coverage (the payload is discarded today; that stays the total fallback) |
| atlas is full | coverage at the clamp, and a repack — **never** a mid-frame mode switch, which would prepare twice for one frame |
| glyph exceeds the raster cap | swash phase path at the matching scale (exists) |
| GPU lacks a feature a mode needs | coverage |
| a run is `Affine` | coverage stretched (today), path mode if rule 3 fires |
| the policy version changes | every subrun key changes; one frame of re-preparation, no other cache disturbed |

The current coverage path is therefore a valid fallback for every case: no mode is ever *required*,
which is what makes adding them incremental.

## Ordering and batching

Subruns are emitted in paint order and never reordered across a mode boundary. The emit loop already
flushes a segment when the atlas page changes; it now flushes on **mode change** too, so a segment is
"contiguous, same mode, same resource page". That is one extra comparison per glyph and it is the
whole batching story: no cross-mode merging, no reordering.

## Diagnostics

Every subrun reports `(mode, reason)` where reason is one of `default`, `colour-source`,
`scale-exceeds-clamp`, `unsupported`. Counted per frame beside the existing glyph counters, so
`docs/glyph-baseline.md` can grow a "subruns by mode" row when the first non-coverage mode lands, and
so a fallback that fires in the field is visible rather than inferred from pixels.

## What this rules out

- **Per-glyph mode switching.** It would flush the batch per glyph; a run with one emoji draws its
  text and its emoji as two subruns, not N.
- **The engine choosing.** Core classifies the transform and the run; the engine branches to a mode's
  implementation. The existing `GlyphRaster` comment says this and the policy keeps it.
- **A runtime-parsed policy.** Same rule as the DSL's shorthands: a decision is compile-time
  structure, and anything tunable is a typed builder or an engine dial.
- **Mode choice by sampling.** No "try coverage and see if it looks bad". A rule that cannot answer
  without drawing is not a policy.

## Where it lands, and in what order

Two of the three pieces already exist: `GlyphRaster` (`scene/sink.rs`) carries the transform class
from core to the engine, and the emit loop's per-page segment flush (`command/text.rs`) is the
batching boundary a mode boundary will reuse (one comparison, same shape).

The third — the subrun split with its key, mode and reason — is **not** to be built first. A split
with exactly one possible answer is machinery no test can distinguish from no split at all: every
subrun would answer `Coverage`, every reason `default`, and the flush would never fire on a mode
change. It lands **with the first real mode** (Phase 4's colour path), in the same change that gives
it a second answer, which is the only way it can be tested and the only way its shape is known to be
right.

Until then this document is the constraint on where that mode plugs in, not a standing invitation to
add abstraction.
