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
| colour glyphs | — | no representation exists: `glyph/raster.rs` requests `Source::ColorOutline`/`ColorBitmap` and throws the non-mask payload away as an empty bitmap, and the atlas page is R8. There is nothing to measure until Phase 4 gives it a shape — but the drop is no longer silent: `GlyphCounters::colour_glyphs` counts it, apart from the miss counters, so the first app to ship a colour face reports how many glyphs it is losing. |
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

## The transform matrix (Phase 5's input)

`roadmap/architecture-text.md` Phase 5 asks for expected behaviour per transform kind, and its gate
is a human review across that matrix. This is the input to that review: which transforms the glyph
stack re-rasterizes and which it stretches. Reproduce with

```bash
direnv exec . cargo test -p riode-engine-wgpu --test glyph_transforms -- --nocapture
```

Each arm warms a renderer with the identity placement and then draws the *same* run under one
transform, so anything the second frame re-does is the transform's doing. 16 px Inter, 15 glyphs,
900×600-equivalent surface, debug build on a software rasterizer.

| placement | raster calls | bitmap entries / bytes | atlas inserts | glyph quads |
|---|---|---|---|---|
| identity | 0 | 15 / 1 815 | 0 | 90 |
| translate 0.5 px | 15 | 30 / 3 627 | 15 | 90 |
| uniform 2× | 12 | 27 / 3 252 | 12 | 90 |
| uniform 0.5× | 12 | 27 / 3 273 | 12 | 90 |
| non-uniform 2×/1× | 12 | 27 / 3 252 | 12 | 90 |
| rotate 15° | 12 | 27 / 3 181 | 12 | 90 |
| shear x 0.5 | 0 | 15 / 1 815 | 0 | 90 |
| integer pens, identity | 0 | 15 / 1 771 | 0 | 90 |
| integer pens, 2× | **0** | **15 / 1 771** | **0** | 90 |
| integer pens, 0.5× | **0** | **15 / 1 771** | **0** | 90 |

**The table above is the pre-policy reading, kept because it is what the policy was decided from.**
It said: the scene transform does not enter raster identity — with pens on integer boundaries, a 2×
and a 0.5× placement performed zero rasterizations and kept exactly the identity arm's fifteen
bitmaps, so a 2× run drew a 16 px raster stretched to 32 px (half the linear resolution it should
have) and a 0.5× run drew it squeezed to 8 px, four times the texels it needed. What a transform did
re-raster was the subpixel phase: a half-pixel translation re-rasterized all fifteen cells, and the
2× / 0.5× / rotate arms re-rasterized twelve only because multiplying the pen positions changed their
fractions.

## The policy Phase 5 decided

Decided on judgement rather than on a benchmark — the numbers say what the code does, not what it
should do — and landed in `command/text.rs`:

**Raster scale = device scale × the placement's uniform scale, clamped.** The uniform part is
`sqrt|det|`, the area-preserving magnitude of the matrix: rotation and shear leave it at 1 (they
stretch coverage without needing more of it), a uniform 2× gives 2, a non-uniform 2×/1× gives `√2` —
the geometric mean, which is the only answer one bitmap can give for two axes. The clamp is
`[0.25, 4]` and it is a memory bound, not a quality one: a run scaled 100× is stretched from a 4×
raster rather than rasterized at 100×.

What changed in the same edit: the subpixel residual the phase does not absorb is a *device*-px
offset while the bitmap's pixels are *raster*-px, so `glyph_quad` now takes both scales and converts
before subtracting — at a 2× placement they differ by 2, and mixing them would misplace every glyph
by up to a logical pixel. At `|det| = 1` the two scales are equal and the arithmetic is byte-identical
to before, which is what keeps the ordinary path untouched.

Measured after the change, same arms:

| placement | raster calls | bitmap entries / bytes |
|---|---|---|
| integer pens, identity | 0 | 15 / 1 771 |
| integer pens, 2× | **15** | 30 / **7 014** |
| integer pens, 0.5× | **15** | 30 / 2 754 |
| rotate 15° | 12 | 27 / 3 181 (unchanged — rotation is not a scale) |
| shear x 0.5 | 0 | 15 / 1 815 (unchanged) |

A 2× run now rasterizes its own 2× coverage — 7 014 B against 1 771 B, four times the area of a
bitmap twice the linear size — and the cases whose uniform magnitude is 1 are bit-for-bit unchanged.

Still open, and deliberately: **the phase grid stays on the device grid**, so a 2× run quantizes its
subpixel phase four times coarser than its raster could resolve. It is a refinement, not a defect —
the bitmap is already denser than the grid it is placed on — and it is the piece to revisit if
scaled text ever looks phase-shifted rather than merely soft. **The visual pass is the owner's**: this
document can prove identity arithmetic and cache identity; it cannot prove the glyphs look right.
