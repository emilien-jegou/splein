# architecture-text.md — remaining GPU text-rendering capability work

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

The last open items of what was `technical-roadmap.md` (archived under `keep_dont_delete/archive/`).
Two facts from that document's baseline were stale and this file states the current ones instead: the
atlas is **multi-page** (each page 2048² R8Unorm, ~4 MB, lazily allocated, capped at four; a page
fills, a new one is appended, and only when every page is full does the newest repack —
`glyph/atlas.rs`), and `AtlasEntry` carries only `u0/v0/u1/v1`, `w`, `h`, `page` — **no bearings**,
which is exactly what the resident-glyph fast path needs.

What has landed since the source document is not spread across the phases, because it changes what
several of them still owe: the exact key, phase and quantized scale are already in glyph identity
(`glyph/raster.rs`'s `atlas_key`, `texel::q16`), the atlas slot carries the scale, text-shadow has its
own effect representation and blur stage (`scene/glyph_shadow.rs`, `text_shadow/`), atlas uploads are
already batched into one pre-submit flush, and fallback font identity plus variation coordinates
survive into the raster key. What has not: color glyphs have no representation, the atlas has no plot
eviction, and the scene transform does not reach raster identity.

Where the shapes live: shaping and the shaped-layout cache in `crates/core/riode-elements/src/text/`;
scene glyph IR in `crates/core/riode-core/src/scene/glyph.rs` and the shadow's effect record in
`scene/glyph_shadow.rs`; the exact-coverage raster body in
`crates/engines/riode-engine-wgpu/src/glyph/analytic.rs` (behind `raster.rs`), the CPU bitmap cache in
`glyph/glyph_cache.rs`, the atlas in `glyph/atlas/` (`atlas.rs`, `page.rs`, `page/shelf.rs`,
`page/repack.rs`); emission in `command/text.rs`; the shader in `src/shaders/glyph.wgsl`; the shadow's
blur stage in `src/text_shadow/`; chunk reuse in `cache.rs` (engine root) + `cache/translate.rs` +
`renderer/scene_build/`.

## Baseline and requirements (must happen before any mode work)

- [ ] 📊 **Phase 0 — pick the workloads and capture the baseline** — select representative cases per required capability (small UI labels, large display type, transformed text, color glyphs, text effects if in scope, low-capability GPUs, large/changing sets) and record current output as the reference.
  - Why: every phase below is conditional on measured cost, and none of them may change raster output for the ordinary coverage path.
  - Where: `bench/`, `examples/`, `riode-bench`.
  - Gate: a written list of required capabilities + workloads, and per-workload metrics: chunk cache hits/misses and glyph-bearing invalidations by atlas generation, emitted glyph count on chunk misses, CPU bitmap cache hits/misses/bytes/evictions, atlas hits/inserts/entries/repacks and upload bytes, raster time and glyph vertex count where instrumentation exists.
  - Needs: inspect existing counters first; add only the missing measurements. Do not touch raster keys, quantization or capacity policy in this phase.

## Representation and selection

- [ ] 🔬 **Phase 1 — a capability-driven selection policy and subrun splitting** — design the rendering decision system before adding isolated glyph modes: an explicit, inspectable policy that partitions shaped text into compatible drawing units and picks a path per unit.
  - Why: every later mode (color, transformed masks, path/DF) needs a place to be selected and a defined fallback; adding them one at a time without it produces the "one underspecified cache" failure the reference renderers avoid.
  - Where: new selection module beside `crates/core/riode-core/src/scene/glyph.rs`; consumed by `glyph/raster.rs` and `command/text.rs`.
  - Must decide: selection granularity (representation, font/strike identity, paint/effects, transform compatibility, scale, GPU support); path candidates and their eligibility, quality/perf tradeoffs, resource needs and fallback; subrun identity and reuse — kept separate from shaped-layout identity, bitmap identity, atlas locator validity and scene-chunk reuse; which paint properties belong in raster keys versus draw time; batching/ordering that preserves compositing order; fallback for unsupported formats/transforms/GPUs/atlas pressure/oversized glyphs; and per-subrun diagnostics naming the chosen mode and fallback reason.
  - Gate: a written decision table and data-flow sketch (shaping → subrun selection → resource preparation → atlas/path resolution → drawing → invalidation) reviewed before any new mode is implemented; the current coverage path stays a valid fallback throughout.

- [ ] ⚡ **Phase 2 — quality-preserving resident glyph fast path** — store bitmap `left`/`top` bearings in atlas cell metadata alongside dimensions and UVs (preserved through repack), and probe the atlas *before* the CPU bitmap cache.
  - Landed: the exact key, the phase and the quantized scale — `GlyphRasterizer::atlas_key` (`glyph/raster.rs:176`), `sq16 = texel::q16(q)` (`command/text.rs:111`), and the slot `(u16, u64, u8, u16)` (`glyph/atlas.rs:12`).
  - Why: on a chunk miss, glyph emission enters the CPU bitmap path first (`raster.rs:381`, `if let Some(cached) = self.bitmaps.get(&cache_key, 0)`), so resident glyphs re-do work they do not need; bearings are the missing metadata.
  - Where: `glyph/atlas/page.rs:14-24` (`AtlasEntry`), `glyph/atlas.rs:129` (`insert`, plus the coverage-insert path `:169`), `command/text.rs:163,175` (where the atlas probe would move to).
  - Gate: identical glyph identity, phase, scale, quad placement equations and coverage; zero CPU bitmap lookups on a repeated-glyph frame. Proceed only if the baseline shows material emitted-glyph work on frames that miss chunk replay.
  - Needs: human inspection of a minimal repeated-glyph demo with fractional positions, multiple sizes and an atlas repack **before** tests are written; if placement or coverage differs, reopen the phase rather than assume the optimization is neutral.

- [ ] 🧱 **Phase 4 — a color glyph representation** — a distinct color path and storage for non-mask glyph imagery (bitmap strikes, COLR/CPAL paint graphs including newer variants, SVG glyphs — whichever the pinned Swash version can supply), instead of forcing color into the R8 coverage atlas.
  - State today: untouched. `raster.rs:279-280` requests `Source::ColorOutline`/`ColorBitmap` and `:296-307` throws the non-mask payload away as a zeroed `CachedBitmap`; the atlas page is R8 and the shader reads `.r` (`src/shaders/glyph.wgsl:48-49`). No COLR/CPAL code exists anywhere.
  - Why: the coverage path cannot preserve color pixels; both inspected renderers treat color as its own representation.
  - Where: beside `glyph/atlas.rs` (a second atlas type or page format), `glyph/raster.rs:190,214` (current fallback notes for emoji strikes), `src/shaders/glyph.wgsl`.
  - Must specify: supported font color mechanisms and Swash sources; pixel format, color space, alpha and filtering; cache identity for color/raster properties; capacity and fallback when a source is unsupported; whether color glyphs share chunk/generation invalidation.
  - Gate: human review with real color fonts and explicit unsupported-source fallback. Source availability alone does not establish correct color rendering.

- [ ] ⚡ **Phase 3 — plot-based atlas with GPU-safe eviction** — replace "fill the newest page, then repack it" with independently allocatable plots/pages, locator invalidation on eviction, and a rule that a plot is never reused while submitted GPU work may still sample it.
  - Why: reclaiming small regions without rewriting a page is what large, changing glyph sets need; the current repack drops entries unused for 120 frames and re-uploads a whole page.
  - Where: `glyph/atlas.rs`, `glyph/atlas/page.rs`, `renderer/encode_census`, `renderer/scene_pass` (submit boundaries).
  - Must specify: plot/page partition; locator tracking and invalidation on eviction; defer/retry (or batch end) when safe space is unavailable; batched uploads and draws across pages; explicit memory/page limits and eviction policy; oversized-glyph path; and invalidation limited to geometry whose locators were evicted where practical.
  - Gate: a written wgpu-safe lifetime coordination argument (when queue uploads become visible, what cached geometry may reference) **before** implementation, plus measured churn/uploads/evictions/re-emission on a large changing workload. Human review if invalidation changes visibly.
  - Needs: a Riode equivalent of a GPU-safe reuse signal — the draw-token idea; without it, eviction is unsound.

- [ ] 🐛 **Phase 5 — transform-scale policy** — state expected behavior separately for translation, device scale, uniform scale, non-uniform scale, rotation, shear and perspective (where supported), then make the remaining half of raster scale explicit.
  - Landed: the quantized raster scale is in glyph identity and in the atlas slot, and transform compatibility is already in reuse validity — `exact_cache_key(…, q16(s))` (`glyph/raster.rs:533`), `scale_q16` in the slot, and the `Transform::is_translation` gate in chunk reuse (`cache.rs:105-108`, `renderer/scene_build/cache_chunk.rs:32-36`).
  - Why: scene transforms move quad geometry but the raster scale comes from device density × render scale (`renderer/init.rs:194`), so a uniformly scaled run stretches a device-scale raster; every candidate fix changes raster identity and cache pressure.
  - Where: `glyph/raster.rs` (the keys — identity lives here, not in `scene/glyph.rs`), `command/text.rs:110` (`quantize_raster_scale`), `renderer/init.rs:194`.
  - Must specify: bucket quantization, fallback, maximum raster work/size, cache invalidation; do not copy Ganesh SDF thresholds — its selection is conditional on configuration, GPU support, paint and matrix.
  - Gate: human review across an explicit transform matrix at tiny, ordinary and large sizes.

- [ ] 🔬 **Phase 6 — text strokes and mask filters (scope decision first)** — decide whether these are requirements; if so, define effect semantics, coordinate space, scope (glyph/run/block), clip and damage bounds, color/blending and performance expectations.
  - Landed, for shadows only: `GlyphShadowLayer { dx, dy, sigma, spread, opacity }` with `outset()` (`scene/glyph_shadow.rs:21-40`), carried on `SceneCommand::DrawGlyphs` (`scene/command.rs:92`) and executed by a blur stage with its own cache (`src/text_shadow/`).
  - Why: the glyph draw path has a text-shadow representation but no stroke or general mask-filter one, and effects that change stored coverage must enter both CPU and GPU raster identity; ink bounds and damage must be defined or correct pixels get clipped away.
  - Where: `scene/glyph.rs`, `scene/glyph_shadow.rs` (the shape to copy), `glyph/raster.rs`, `src/shaders/glyph.wgsl`, `command/text.rs`.
  - Gate: an approved effect contract and use cases before implementation; human review decides visual correctness. Prefer reusable coverage plus shader-time effects where that meets the requirement.

- [ ] 🧱 **Phase 7 — capability integration and workload tuning** — integrate the selection policy with a capability table (GPU features/limits → preferred paths and fallbacks), keeping the coverage path wherever supported, and verify resource creation against actual device limits instead of a fixed atlas dimension.
  - Why: the device requests only `PIPELINE_CACHE | TIMESTAMP_QUERY` (`context.rs:177-178`), `limits` comes from `downlevel_defaults()` (so `max_texture_dimension_2d` is 2048 while `ATLAS_SIZE` is a bare 2048 constant never compared to it, `glyph/atlas/page/shelf.rs`), and the atlas format is fixed; a second GPU class must degrade by policy, not by panic or by silent wrong pixels.
  - Where: `crates/engines/riode-engine-wgpu/src/context.rs` (device request, limits), `glyph/atlas.rs`, `pipeline/`.
  - Gate: measured large/changing workloads across the target GPU classes; budgets, preparation scheduling and fallback thresholds tuned only against those traces, with visual review kept separate from benchmarking.

## Cross-cutting questions that gate the phases above

- [ ] 🔬 **Font fallback, shaping and script correctness** — verify required fallback behavior across scripts, emoji sequences, bidirectional text, ligatures and complex shaping.
  - Landed: fallback font identity and variation coordinates do survive into the keys — `base_key` hashes the font allocation, face index, glyph id, size quantum and `font.coords` (`glyph/raster.rs:522-531`), and each (font file, axis set) pair, fallback included, is its own `FontRef` (`scene/glyph.rs:66-73`). Parley is the shaping layer (`riode-elements`' `text-runtime` feature); an atlas does not replace it.
  - Remains: the verification itself, which the `text/min_content.rs:10` note (bidi runs "may under- or over-report by one segment") says is not done.
- [ ] 🔬 **Hinting, subpixel positioning and display policy** — define the intended policy across display scales and motion, and validate whether the current stationary-vs-moving Y phase selection and the 16 px hinting threshold are *desired* product policy. Do not change them as a side effect of cache work.
- [ ] 🔬 **Color glyph completeness** — determine which color mechanisms the required fonts actually use and what the pinned Swash supports; selecting a color source in code is not evidence its data reaches the shader.
- [ ] 🔬 **Frame-batched glyph preparation** — Impeller collects text frames and prepares missing atlas entries before the render pass; Riode still rasterizes as glyphs are emitted on a chunk miss. Evaluate only if traces show CPU raster/locking or upload scheduling is a bottleneck.
  - Landed: the *upload* half — a per-page `PendingUpload` queue drained by one `flush_uploads` before anything submits (`glyph/atlas/page.rs:41-47,167-198`, `renderer/scene.rs:185-192`). What remains is the rasterization pass itself, plus missing-glyph handling.
- [ ] 🔬 **Paint/effect identity and cache layering** — audit every future raster-affecting input (stroke, embolden, palette/color settings, hinting mode, transform bucket) against both CPU and GPU cache identity; color-only effects generally stay outside coverage identity.
- [ ] 🔬 **Glyph bounds, clipping and damage** — anything transformed, stroked or filtered extends beyond ordinary glyph bounds; define conservative ink bounds and damage invalidation before implementing those paths.
  - Landed, for shadows: a conservative outset (sigma·3 + spread + max offset, `scene/glyph_shadow.rs:36-40`) computed by `text_shadow/geometry.rs:137` and used to size the offscreen target (`text_shadow.rs:49`). Remains: nothing consumes that outset for pipeline extent, clip or damage (`pipeline/compile/hierarchy.rs` has no shadow hit), and no rule exists for stroked or filtered text.

## Decisions that bind

- Keep the current coverage path as the reference: do not alter its raster policy, phase selection or placement while pursuing unrelated performance work.
- Measure before optimizing; optimize glyph work only when it is material in a representative workload.
- Add explicit representations and fallbacks — coverage masks, color bitmaps, transformed masks, and any future path/distance-field mode have different rendering, cache and lifetime requirements, and are not hidden behind one underspecified cache.
- Define identity and lifetime before implementation: cache key, invalidation, placement, fallback, memory limits, and safety while GPU work is in flight.
- Separate product requirements from upstream mechanisms: adopt a capability or policy when Riode needs it, never because Ganesh or Impeller has one.
- Never conflate shaping/layout caches with GPU glyph atlases.
- No cache optimization that silently changes raster output or text placement.
- MSDF is not the answer by default; a mature GPU text renderer does not require it.
- Human review is the visual gate (per `AGENTS.md`): no harness or capture output counts as proof, no tests lock in unvalidated visual behavior.
- Upstream sources are pinned: Skia `325a247dc329ad7d632ce0c162cf0b0e6d713969`, Flutter engine `ae5c3603d013477d37ae301993fc0967d4ad7ed2` (which pins its own Skia at `f784f78a5669962a23243ff67997239a64ce8c99`). Do not substitute branch-head source, and copy no implementation code without reviewing that file's license.
