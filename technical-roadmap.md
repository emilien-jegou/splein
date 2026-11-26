# GPU text rendering roadmap

## Goal

Broaden Riode's text-rendering coverage for production workloads while
preserving the current raster path's quality and performance for ordinary text.
The target workload includes tiny and very large text, transformed text, color
glyphs, text effects where required, varied GPU capabilities, and large/changing
glyph sets.

This is a Riode product roadmap informed by source inspection of Skia Ganesh
and Flutter Impeller. It is not a plan to port either renderer wholesale.
Visual quality is decided by human review; source reading and tests can explain
mechanisms or guard regressions but cannot certify appearance.

## Principles

1. **Keep today's coverage path as the reference.** Do not alter its raster
   policy, phase selection, or placement while pursuing unrelated performance
   work.
2. **Measure before optimizing.** Chunk replay may already eliminate most glyph
   emission. Optimize glyph work only when it is material in representative
   workloads.
3. **Add explicit representations and fallbacks.** Coverage masks, color
   bitmaps, and any future distance-field/path modes have different rendering
   and cache requirements. Do not hide them behind one underspecified cache.
4. **Define identity and lifetime before implementation.** Every path must
   specify cache key, invalidation, placement, fallback, memory limits, and
   safety while GPU work is in flight.
5. **Separate product requirements from upstream mechanisms.** Ganesh and
   Impeller solve broad problems in their own renderer architectures. Adopt a
   capability or policy only when Riode needs it.
6. **Human review is the visual gate.** Follow `AGENTS.md`: no visual harness
   or test output as proof; no tests locking in unvalidated visual behavior;
   commit only after explicit human approval.

## Current Riode baseline

### Shaping and scene data

- `riode-elements` uses Parley for shaping and layout, with a bounded shaped
  layout cache.
- Shaped glyph runs carry glyph IDs, positions, font bytes/face index, font
  variations, and line font size through immutable scene data.
- Scene glyph data is intentionally renderer-neutral; rasterization happens
  downstream in the WGPU engine.
- Text configuration includes family, style, weight, variable-font axes,
  wrapping, alignment, decorations, and selection. These are shaping/layout
  capabilities; they do not imply matching GPU raster features.

### WGPU rasterization and reuse

- Eligible outlines use analytic grayscale coverage; other cases fall back to
  Swash phase rasterization.
- Small physical-size outlines use hinting; raster-size identity is quantized
  to 1/64 px, and device scale to 1/16.
- Subpixel phases are represented in the glyph identity. The policy uses
  quarter-pixel X phases and a Y policy that differs for moving and stationary
  text.
- CPU bitmaps are held in a bounded adaptive cache (default 4–64 MiB).
- The GPU path uses one 2048×2048 R8 coverage atlas. Atlas cells retain coverage
  for repacking; repack drops entries unused for 120 frames, uploads a new
  whole-atlas image, and increments a generation.
- Glyph-bearing cached chunks are tied to atlas generation and cannot replay
  stale UVs after repack.
- On a chunk miss, glyph emission currently enters the CPU bitmap path before
  checking for an existing GPU atlas entry. Atlas entries do not retain
  placement bearings, so an atlas-first lookup needs that metadata.
- Glyph quads are transformed by the scene transform, but raster scale is
  derived from renderer/device scale rather than arbitrary scene transform
  scale.
- The glyph shader samples one-channel coverage and applies a flat vertex color
  and alpha.

Primary implementation locations:

- Shaping/cache: `crates/core/riode-elements/src/text/`
- Scene glyph IR: `crates/core/riode-core/src/scene/glyph.rs`
- Rasterization/cache: `crates/engines/riode-engine-wgpu/src/glyph/raster.rs`,
  `glyph/glyph_cache.rs`
- GPU atlas: `crates/engines/riode-engine-wgpu/src/glyph/atlas.rs`
- Emission: `crates/engines/riode-engine-wgpu/src/command.rs`
- Shader: `crates/engines/riode-engine-wgpu/src/shaders/glyph.wgsl`
- Chunk reuse: `crates/engines/riode-engine-wgpu/src/cache.rs`,
  `renderer/mod.rs`
- Device setup: `crates/engines/riode-engine-wgpu/src/context.rs`

## Capability gaps to resolve

These are boundaries found in code, not proof of user-visible defects.

| Workload | Current boundary | Roadmap question |
|---|---|---|
| Tiny text | Hinted outline rasterization at/below 16 px; other policy is coverage-based | Which device scales, fonts, and UI sizes are required? What is the visual acceptance target? |
| Huge text | Analytic path has a 512 px outline bound; fallback exists, but atlas remains fixed-size | What is the supported size range, and should very large glyphs bypass the atlas or use another representation? |
| Transforms | Scene transforms affect quad geometry, not raster-scale identity | Define behavior for device scale, uniform/non-uniform scale, rotation, shear, and perspective before choosing rerasterization, buckets, masks, or SDF/path paths. |
| Color glyphs | R8 atlas/shader hold coverage only; non-mask Swash results are not retained as color imagery | Which color-font formats and fallback behavior are required? |
| Stroke/mask filters | Glyph draw path has no text-specific stroke or mask-filter representation | Are these product requirements? Define semantics and bounds before implementation. |
| GPU capabilities | Device requests no optional features; glyph atlas uses fixed R8 format and dimensions | Which GPU classes must be supported, and what fallback/resource limits are required? |
| Large/changing sets | Bounded CPU cache; one shelf-packed GPU atlas with full repack and generation invalidation | Is repack cost material? What memory budget and eviction granularity fit real workloads? |

## Roadmap

### Phase 0 — requirements and baseline

Select representative workloads for each required capability: small UI labels,
large display type, transformed text, color glyphs, text effects if in scope,
low-capability GPUs, and large/changing text sets.

Record existing output as the reference and collect separate operational
metrics:

- chunk cache hits/misses and glyph-bearing invalidations by atlas generation;
- emitted glyph counts on chunk misses;
- CPU bitmap cache hits/misses/bytes/evictions;
- GPU atlas hits/inserts/entries/repack count and upload bytes;
- raster time and glyph vertex count where existing instrumentation permits.

First inspect existing counters and diagnostics; add only missing measurements
needed to decide the next step. Do not change raster keys, quantization, or
capacity policy during this baseline.

**Gate:** identify required capabilities, representative workloads, and whether
glyph emission or atlas repacks are material. Metrics establish cost, not visual
correctness.

### Phase 1 — capability-driven text pipeline and subrun selection

Design the rendering decision system before adding isolated glyph modes. The
goal is not to reproduce Ganesh's classes, but to give Riode an explicit,
inspectable policy that partitions shaped text into compatible drawing units
and selects a rendering path based on inputs that affect correctness and cost.

Define:

- **Selection granularity:** when glyphs in one shaped run must split because
  they differ in representation, font/strike identity, paint/effects,
  transform compatibility, scale, or GPU support.
- **Path candidates:** current coverage masks; color glyph imagery;
  transform-compatible cached masks; and, where justified, path or
  distance-field rendering. Each candidate must state eligibility, quality and
  performance tradeoffs, resource needs, and fallback.
- **Subrun identity and reuse:** which data is stable across frames, which
  transform changes remain reusable, and when a subrun must be rebuilt. Keep
  this separate from shaped-layout identity, raster-bitmap identity, atlas
  locator validity, and scene-chunk reuse.
- **Paint/effect handling:** which properties affect stored raster pixels and
  belong in raster keys, versus which can be applied at draw time.
- **Batching and ordering:** how compatible subruns share draw calls, atlas
  pages, and uploads without changing text compositing order or semantics.
- **Fallback behavior:** unsupported glyph formats, transforms, paint, GPU
  limits, atlas pressure, and oversized glyphs must each have a defined path.
- **Diagnostics:** expose selected mode and fallback reason per subrun so
  workload traces can explain decisions.

Use Ganesh's subrun partitioning as strong prior evidence that selection should
account for glyph, paint, matrix, and GPU capability. Use Impeller's separate
alpha/color atlases and frame preparation as evidence for distinct
representations and explicit preparation. Preserve the current coverage path
as the default for ordinary monochrome text.

**Deliverable:** a written decision table and data-flow sketch covering
shaping → subrun selection → resource preparation → atlas/path resolution →
drawing → cache/lifetime invalidation. Distinguish Riode-specific contracts
from upstream-specific machinery.

**Gate:** review the architecture and required cases before implementing new
rendering modes. The current coverage path must remain a valid fallback
throughout the migration.

### Phase 2 — quality-preserving resident glyph fast path

Proceed only if baseline data shows meaningful emitted-glyph work on frames
that miss chunk replay and a useful share of those glyphs are already resident
in the GPU atlas.

Candidate change:

1. Store bitmap `left`/`top` bearings in atlas cell metadata with dimensions
   and UVs; preserve them through repack.
2. Derive the exact existing key, phase, and quantized scale.
3. Probe the atlas before the CPU bitmap cache.
4. On a hit, use stored bearings and current placement equations, skipping CPU
   lookup/raster work.
5. On a miss, keep current rasterization and insert coverage plus bearings.
6. Preserve zero-area glyph behavior, oversized bypass, raster fallback, and
   atlas-generation invalidation.

**Quality invariants:** identical glyph identity; identical phase and scale;
identical quad placement equations; coverage and metrics move together during
repack. This is intended to change lookup work only, not raster output.

**Human handoff:** inspect a minimal repeated-glyph demo with fractional
positions, multiple sizes, and atlas repack before adding tests. If placement or
coverage differs, reopen this phase; do not proceed on the assumption that the
optimization is visually neutral.

### Phase 3 — plot-based atlas with GPU-safe eviction

Adopt Ganesh's plot/page atlas with GPU-safe eviction as the target capacity
architecture. Its ability to reclaim small regions without rewriting one
whole atlas is a strong design precedent for Riode's large, changing glyph
workloads. Recreate the mechanism against Riode/wgpu's queue and resource
lifetime model rather than importing Ganesh-specific classes.

Design requirements:

- partition atlas storage into independently allocatable plots/pages;
- track glyph locators and invalidate them when their plot is evicted;
- prevent reuse of a plot while submitted GPU work may still sample it;
- end/retry or defer a batch when safe space is unavailable;
- batch uploads and draws while supporting multiple pages/textures;
- set explicit memory/page limits, eviction policy, and oversized-glyph path;
- invalidate only cached geometry whose glyph locators were evicted, where
  practical, rather than making every surviving glyph stale.

Keep grow/copy as a fallback or capacity strategy only if the target design
needs it; do not retain it as a second permanent allocator without a concrete
requirement.

**Gate:** specify wgpu-safe lifetime coordination and memory bounds before
implementation. Measure allocation churn, uploads, evictions, and re-emission
on large/changing workloads. Human review if output or invalidation changes.

### Phase 4 — color glyph representation

The current coverage path cannot preserve color pixels. Add a distinct color
representation and rendering path rather than forcing color into the R8
coverage atlas. This is a capability supported by both inspected upstream
systems, so treat it as a target capability, then determine the font formats
and fallback behavior Riode must support.

Specify:

- supported font color mechanisms and Swash sources;
- pixel format, color-space, alpha, and filtering behavior;
- cache identity for color/raster properties;
- atlas or texture capacity and fallback when a source is unsupported;
- whether color glyphs participate in the same chunk/generation invalidation.

Keep ordinary monochrome glyphs on the existing coverage path.

**Gate:** human review with actual fonts and color glyph examples, including
unsupported-source fallback. Source availability alone does not establish
correct color rendering.

### Phase 5 — transform-scale policy

Define expected behavior independently for translation, device scale, uniform
scale, non-uniform scale, rotation, shear, and perspective (where supported).
Make raster scale and transform compatibility explicit in glyph identity and
reuse validity, following the scale-aware policies used by both inspected
upstream systems. Then choose a bounded policy for each relevant class, such
as raster-scale buckets, source-mask scaling, or an eligible distance-field/path
mode.

Any scale-specific representation changes raster identity and cache pressure.
Specify bucket quantization, fallback, maximum raster work/size, and cache
invalidation before coding. Do not copy Ganesh SDF thresholds as defaults:
its selection is conditional on configuration, GPU support, paint, and matrix.

**Gate:** human review across an explicit transform matrix at tiny, ordinary,
and large sizes. A passing test or code-derived prediction cannot close the
visual question.

### Phase 6 — text strokes and mask filters (scope decision)

Decide whether text stroke and mask filters are requirements. If so, define
effect semantics, coordinate space, scope (glyph/run/block), clipping and
damage bounds, color/blending, and performance expectations.

Prefer reusable coverage plus shader-time effects when that meets the
requirement. If an effect changes stored coverage, include all such properties
in CPU and GPU raster identity. Define fallback for unsupported filters and
GPUs.

**Gate:** implement only after the effect contract and required use cases are
approved; human review determines visual correctness.

### Phase 7 — capability integration and final workload tuning

Once representations are defined, integrate the selection policy with a
capability table mapping GPU
features/limits to preferred paths and fallbacks. Keep the baseline coverage
path available wherever it is supported. Verify resource creation against
actual device limits instead of assuming a fixed atlas dimension is universal.

Measure large and changing workloads across target GPU classes. Tune budgets,
preparation scheduling, and fallback thresholds only against those traces.
Keep visual review separate from performance benchmarking.

## Further questions from Ganesh and Flutter

These capabilities/policies complement the target capabilities above and
should be assessed in Phases 0 and 1.

### Font fallback, shaping, and script correctness

Verify Riode's required fallback behavior across scripts, emoji sequences,
bidirectional text, ligatures, and complex shaping. Parley is the shaping
layer; Ganesh's glyph atlas does not replace shaping. Confirm that fallback
font identity and variation coordinates survive into raster keys and scene
reuse. This is likely more important to correctness than copying atlas
internals.

### Hinting, subpixel positioning, and display policy

Ganesh/Impeller behavior depends on raster mode, matrix, and surface
properties. Define Riode's intended hinting and subpixel policy across display
scales and motion. In particular, validate whether current stationary-vs-moving
Y phase selection and the 16 px hinting threshold are desired product policy.
Do not change them as a side effect of cache work.

### Color glyph completeness

“Color glyphs” is not one format. Determine whether required fonts use bitmap
strikes, COLR/CPAL paint graphs (including newer variants), SVG glyphs, or
other sources, and what Swash supports in the dependency version in use.
Selecting a color source in code is not evidence that its data reaches the
current shader.

### Frame-batched glyph preparation

Impeller collects text frames and prepares missing atlas entries before the
render pass. Riode currently rasterizes as glyphs are emitted on a chunk miss.
If traces show CPU raster/locking or upload scheduling is a bottleneck, evaluate
frame-level collection and batched preparation. This adds scheduling,
temporary-frame identity, and missing-glyph handling; it is not inherently
faster for Riode.

### Paint/effect identity and cache layering

Ganesh keys strikes/subruns on more than glyph ID; Impeller distinguishes
alpha/color atlases and can encode glyph properties. Riode should audit every
future raster-affecting input—stroke, embolden, palette/color glyph settings,
hinting mode, transform bucket—against both CPU and GPU cache identity.
Color-only effects should generally remain outside coverage identity.

### Glyph bounds, clipping, and damage

Any transformed, stroked, or filtered path can extend beyond ordinary glyph
bounds. Define conservative ink bounds and damage invalidation for those paths
before implementing them; text effects are not correct if rendering is right
but clipping or partial repaint omits their pixels.

### Preparation and GPU lifetime

Ganesh's atlas reuse is coordinated with draw tokens; Impeller's frame pass
prepares glyphs and tracks atlas generation/object identity. Riode should
explicitly document when queue uploads become visible, how atlas updates relate
to submitted draws, and what cached geometry can safely reference. This becomes
essential for the planned plot-based eviction: implement a Riode-equivalent
GPU-safe reuse signal before reclaiming atlas memory.

### Raster modes: do not assume MSDF is the answer

Ganesh uses several modes, including masks, optional SDFT, transformed masks,
paths, and drawables. Impeller's inspected backend uses alpha/color bitmap
atlases. A mature GPU text renderer does not require MSDF. Choose a mode by
workload and quality requirements, and retain a direct coverage fallback.

## Upstream comparison: observed mechanisms and adopted defaults

The detailed source comparison below records mechanisms and their source
evidence. When Ganesh and Impeller independently provide the same capability
for the same problem, treat that convergence as strong prior evidence and use
it as Riode's preferred starting point. Port or adapt the mechanism to Riode's
architecture; do not mistake upstream-specific implementation details or
thresholds for universal requirements.

### Source revisions

| Project | Pinned revision | Local checkout |
|---|---|---|
| Skia | `325a247dc329ad7d632ce0c162cf0b0e6d713969` | `/tmp/opencode/skia-text-research` |
| Flutter engine | `ae5c3603d013477d37ae301993fc0967d4ad7ed2` | `/tmp/opencode/flutter-engine-text-research` |

Flutter pins its own Skia separately in `DEPS` at
`f784f78a5669962a23243ff67997239a64ce8c99`. The independent Skia checkout's
SkParagraph details must not be assumed byte-for-byte identical to Flutter's
vendored dependency. Do not silently substitute branch-head source.

Pinned source roots:

- [Skia](https://github.com/google/skia/tree/325a247dc329ad7d632ce0c162cf0b0e6d713969)
- [Flutter engine](https://github.com/flutter/engine/tree/ae5c3603d013477d37ae301993fc0967d4ad7ed2)
- [Skia revision pinned by Flutter](https://github.com/google/skia/tree/f784f78a5669962a23243ff67997239a64ce8c99)

### Skia Ganesh

- `SubRunContainer` partitions glyphs into specialized subruns: optional SDFT,
  direct masks, drawables, paths, and transformed-mask fallback. Selection
  depends on configuration, GPU capability, paint, filters, and matrix.
- Strike identity derives from font, paint, surface properties, scaler flags,
  and device matrix; glyph ID alone is insufficient. Packed GPU glyph identity
  also distinguishes mask format and coverage/SDF assumptions.
- Cached subruns have mode-specific transform reuse rules. Direct masks impose
  strict matrix constraints; SDFT has a matrix range; transformed masks use a
  scale-oriented path. There is no single “transforms always reuse” rule.
- `GrDrawOpAtlas` allocates plots/pages, uses draw tokens to avoid unsafe reuse,
  and can defer/retry work when atlas space is not safely available. Capacity
  and multiple-texture policies are configurable.
- Ganesh also has strike and text-blob/subrun reuse layers. These are distinct
  from Riode scene chunks.

Sources:

- [`SubRunContainer.cpp` selection](https://github.com/google/skia/blob/325a247dc329ad7d632ce0c162cf0b0e6d713969/src/text/gpu/SubRunContainer.cpp#L1510-L1814)
- [`SubRunControl.cpp`](https://github.com/google/skia/blob/325a247dc329ad7d632ce0c162cf0b0e6d713969/src/text/gpu/SubRunControl.cpp#L26-L145)
- [`SkStrikeSpec.cpp`](https://github.com/google/skia/blob/325a247dc329ad7d632ce0c162cf0b0e6d713969/src/core/SkStrikeSpec.cpp#L31-L67)
- [`PackedGPUGlyphID.h`](https://github.com/google/skia/blob/325a247dc329ad7d632ce0c162cf0b0e6d713969/src/text/gpu/PackedGPUGlyphID.h#L16-L88)
- [`GlyphData.cpp`](https://github.com/google/skia/blob/325a247dc329ad7d632ce0c162cf0b0e6d713969/src/gpu/ganesh/text/GlyphData.cpp#L183-L259)
- [`GrDrawOpAtlas.cpp` insertion and compaction](https://github.com/google/skia/blob/325a247dc329ad7d632ce0c162cf0b0e6d713969/src/gpu/ganesh/GrDrawOpAtlas.cpp)

### Flutter Impeller (inspected Skia-backed typographer)

- Paragraph shaping/layout is separate from Impeller glyph atlas preparation.
  The display-list first pass collects text frames; later glyph rendering uses
  prepared atlas bounds.
- Atlas types distinguish alpha and color bitmaps. Glyph keys include scaled
  font, glyph ID, subpixel position, and optional glyph properties.
- Font scale is rounded to 0.01 and clamped to `[0, 48]` in the inspected path.
  Text frames record atlas generation/object identity and reuse bounds only
  while those identities and glyph properties remain compatible.
- The inspected backend appends to a retained rectangle packer, grows/copies
  storage in normal growth paths, and creates a fresh atlas/recollects frames
  at capacity or on particular backend paths. It does not use Ganesh plot
  eviction.
- This is one inspected backend, not a universal description of all Impeller
  typographers.

Sources:

- [`ParagraphSkia::Layout/Paint`](https://github.com/flutter/engine/blob/ae5c3603d013477d37ae301993fc0967d4ad7ed2/third_party/txt/src/skia/paragraph_skia.cc#L299-L309)
- [`FirstPassDispatcher::drawTextFrame`](https://github.com/flutter/engine/blob/ae5c3603d013477d37ae301993fc0967d4ad7ed2/impeller/display_list/dl_dispatcher.cc#L1091-L1119)
- [`glyph_atlas.h`](https://github.com/flutter/engine/blob/ae5c3603d013477d37ae301993fc0967d4ad7ed2/impeller/typographer/glyph_atlas.h#L55-L88)
- [`text_frame.cc`](https://github.com/flutter/engine/blob/ae5c3603d013477d37ae301993fc0967d4ad7ed2/impeller/typographer/text_frame.cc#L54-L153)
- [`LazyGlyphAtlas`](https://github.com/flutter/engine/blob/ae5c3603d013477d37ae301993fc0967d4ad7ed2/impeller/typographer/lazy_glyph_atlas.cc)
- [`CreateGlyphAtlas`](https://github.com/flutter/engine/blob/ae5c3603d013477d37ae301993fc0967d4ad7ed2/impeller/typographer/backends/skia/typographer_context_skia.cc#L484-L672)

### Summary

| Concern | Riode baseline | Ganesh | Impeller inspected backend |
|---|---|---|---|
| Representation | Analytic/Swash grayscale coverage | Masks, optional SDFT, transformed masks, paths, drawables | Alpha/color bitmap atlases |
| Reuse hierarchy | Shaped layout → CPU bitmap → GPU atlas → scene chunk vertices | Strike → glyph → atlas locator → subrun/blob | Text-frame bounds → scaled-font atlas map → glyph/subpixel |
| Transform policy | Device-scale raster; scene transform changes quad geometry | Mode-specific matrix compatibility and fallback | Scale-specific raster and inverse-scale geometry |
| Capacity | Single R8 2048² atlas; repack and generation bump | Plot/page allocation with draw-token-safe reuse | Append, grow/copy, then rebuild in bounded paths |
| Preparation | Raster on emitted glyph path after chunk miss | Deferred/cached strike and atlas machinery | Frame collection and missing-glyph preparation |

This table is not a performance ranking. Workloads, scheduling, GPU APIs,
quality policies, and cache layers differ.

### Practices shared by both upstream systems

These are common architectural practices, not merely candidate ideas:

- **Raster glyph atlases and residency reuse.** Both cache rasterized glyph
  imagery in GPU atlases rather than rasterizing every draw.
- **Raster-specific identity.** Both distinguish glyph entries by properties
  that affect raster output, including font/scale and subpixel placement (plus
  additional mode/paint properties where applicable). Riode should keep its
  existing detailed keys and extend them for color/effect/transform paths.
- **Cached placement/residency metadata.** Both retain GPU-side glyph bounds or
  locators and validate them before reuse. Riode's chunk generation check is a
  start, but storing bearings with atlas entries is needed for a fully
  atlas-resident hit that avoids the CPU bitmap lookup.
- **Prepare missing glyphs, reuse resident glyphs.** Both avoid regenerating
  already prepared glyph imagery and have explicit machinery for missing
  entries. Their scheduling differs; Riode should first implement the
  low-risk resident lookup, then consider frame-batched preparation if
  profiling shows a benefit.
- **More than one glyph representation.** Both support color glyph rendering
  distinct from ordinary alpha coverage. Ganesh also has several specialized
  mask/path/drawable subruns; Impeller's inspected backend has separate alpha
  and color bitmap atlases.

These convergences are the default direction for Riode. Atlas layout,
preparation scheduling, exact key contents, and numeric limits still need to
fit Riode's API and target devices.

## Non-goals and cautions

- No wholesale Ganesh or Impeller port.
- Treat shared upstream mechanisms as strong prior evidence; adapt their
  principles to Riode instead of rejecting them because they are upstream.
- Do not assume SDF/MSDF is inherently better than the mature raster-mask
  paths both engines use for ordinary text.
- Adopt upstream thresholds and budgets as informed starting points, then
  adjust only when Riode's supported devices or workloads require it.
- No conflation of shaping/layout caches with GPU glyph atlases.
- No cache optimization that silently changes raster output or text placement.
- No tests or captures as visual proof; follow `AGENTS.md`.

## Licensing

The inspected Skia and Flutter engine files carry BSD-style license headers.
This document copies no implementation code. If implementation code is later
ported, review the exact source file's license and preserve required notices.
