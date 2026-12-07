# The glyph baseline

What a frame of text costs the glyph stack, measured before any glyph mode is designed.
`roadmap/architecture-text.md` Phase 0's deliverable; Phases 2, 3 and 4 are decided by it.

Reproduce with:

```bash
direnv exec . cargo test -p riode-engine-wgpu --test glyph_baseline -- --nocapture
```

The probe is `crates/engines/riode-engine-wgpu/tests/glyph_baseline.rs`. It builds `GlyphRun`s
directly — no shaping, no layout — so what it measures is the renderer's glyph path and nothing
above it. The font is the bundled variable Inter (`crates/core/riode-elements/assets/inter-var.ttf`).

## Required capabilities and the workloads that stand for them

| capability | workload in the probe | covered |
|---|---|---|
| ordinary UI labels | `labels`: 12 lines × 40 glyphs at 13 px | yes |
| large display type | `display`: 3 lines × 10 glyphs at 48 px | yes |
| large / changing glyph set | `churn`: same volume, every pen position a new subpixel phase per frame | yes, to one page |
| transformed text | a chunk with a rotation/skew placement | no — needs a placement arm, not yet written |
| colour glyphs | — | no representation exists: `glyph/raster.rs` requests `Source::ColorOutline`/`ColorBitmap` and throws the non-mask payload away as an empty bitmap, and the atlas page is R8. There is nothing to measure until Phase 4 gives it a shape. |
| text effects / shadow | a `DrawGlyphs` with a `GlyphShadow` | no — the shadow stage owns its targets and its own pool; a separate baseline |
| low-capability GPU | — | not available: the only device reachable headlessly here is a software rasterizer |

## Numbers

Debug build, software rasterizer, 900×600. Frame 0 is a full repaint; "steady" is frame 23, a
damage-only frame over an 8×8 sliver (the chunk is *selected*, its content unchanged). Counts are
per frame — the renderer differences the caches' monotonic totals, so a rate is a rate.

| arm | frame | glyphs | glyph verts | chunk hits/misses | bitmap hits/miss | bitmap entries / bytes | atlas hits/inserts | atlas slots / pages / repacks / bytes | raster calls / ns |
|---|---|---|---|---|---|---|---|---|---|
| labels 13 px | 0 (full) | 480 | 2 880 | 0 / 1 | 480 / 0 | 32 / 2 969 | 448 / 32 | 32 / 1 / 0 / 1 689 | 32 / 3 487 494 |
| labels 13 px | steady (damage) | 480 | 2 880 | 2 / 0 | 0 / 0 | 32 / 2 969 | 0 / 0 | 32 / 1 / 0 / 0 | 0 / 0 |
| display 48 px | 0 (full) | 30 | 180 | 0 / 1 | 30 / 0 | 10 / 7 213 | 20 / 10 | 10 / 1 / 0 / 6 813 | 10 / 18 965 843 |
| display 48 px | steady (damage) | 30 | 180 | 2 / 0 | 0 / 0 | 10 / 7 213 | 0 / 0 | 10 / 1 / 0 / 0 | 0 / 0 |
| churn 13 px | 0 (full) | 480 | 2 880 | 0 / 1 | 480 / 0 | 32 / 2 969 | 448 / 32 | 32 / 1 / 0 / 1 689 | 32 / 3 560 004 |
| churn 13 px | steady (damage) | 480 | 2 880 | 1 / 1 | 480 / 0 | 768 / 70 824 | 448 / 32 | 768 / 1 / 0 / 1 710 | 32 / 3 570 015 |

`raster calls / ns` is `Marker::GlyphRaster`, which brackets the two functions that produce pixels
and nothing else. Read the shape, not the numbers: the device is a software rasterizer in a debug
build, so an absolute microsecond here is not a target device's microsecond.

## What it says

**A replayed chunk never touches the glyph stack.** On the steady frame of both settled arms, the
bitmap cache and the atlas are consulted zero times and no glyph path entry runs, while 2 880 glyph
vertices are still replayed into the frame. Text that is merely repainted is a vertex copy.

**Every glyph cost there is, is a re-lower cost.** The emitted-glyph work the phases care about
happens only on frames that miss chunk replay: 480 bitmap lookups and 32 atlas inserts on a full
frame, 480 lookups again on the churning steady frame. So the gate Phase 2 sets itself — "proceed
only if the baseline shows material emitted-glyph work on frames that miss chunk replay" — is
answered *yes, and only there*. A faster raster path cannot reach the settled frame, because the
settled frame does no raster work at all.

**Replay misses the atlas, not the rasterizer.** On the churning steady frame every one of the 480
bitmap lookups hit, and the chunk still had to re-lower: the glyph stack re-emits the run because
the run's *content* changed (a new subpixel phase is a new key), and the bitmap cache absorbs what
that normally costs. The cost a content change leaves behind is emit, not raster.

**The bitmap cache is roomy; the atlas is not the constraint either.** 12 lines × 40 glyphs hold 32
distinct glyph cells at 13 px (2 969 B) and 768 across 24 phases (70 824 B), against an adaptive cap
in the megabytes. Nothing was evicted in any arm. A repack was never reached: one page holds ~4.2 M
coverage pixels, which is thousands of 13 px cells, so the arm that would reach the repack path
needs an order of magnitude more distinct glyphs than this workload has. Phase 3's eviction policy
is therefore not urgent on ordinary UI text — its condition is a large, *changing* set, and this
baseline does not have one.

**Large type is where the raster time is.** 48 px glyphs hold 721 B of bitmap each against 93 B at
13 px (7.7×), and the raster figures are sharper than that: **10 large glyphs cost 19 ms against 32
small ones for 3.5 ms** — ~1.9 ms per 48 px glyph against ~0.11 ms per 13 px one, 17× each, on the
same device. A path/DF mode aimed at display type would be optimizing *few* glyphs, but each is the
most expensive rasterization the stack does. That is the one place the baseline says a new mode has
real work to take: not the 480 lookups on a small-text frame, which cost nothing measurable, but the
handful of outlines behind display type.

## One gap in the instrumentation, named rather than papered over

**There is no counter for "frames that miss chunk replay"**, which is the denominator of every claim
above. `chunk_cache_misses` is the closest, but a chunk can miss for reasons other than a content
change (scale, clip, eviction), so the two are not the same population.

The gap this document was first written with is closed: `Marker::GlyphRaster` used to bracket
`raster_exact_scaled` from entry to return, which included the caller's emit closure — on the
churning frame it reported 52 ms for glyphs that all hit the bitmap cache, and 60 ms for a full
`labels` frame whose actual raster work was 3.5 ms. The probe now brackets only the two functions
that produce pixels (`integrate_outline`, `render_swash` in `glyph/raster.rs`), so its call count is
a count of rasterizations, not of lookups.
