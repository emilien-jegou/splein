# architecture-text.md — remaining GPU text-rendering capability work

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

What is left of `technical-roadmap.md`. Two facts from that document's baseline are now stale and
this file states the current ones instead: the atlas is **multi-page** (each page 2048² R8, ~4 MB,
lazily allocated; a page fills, a new one is appended, and only when every page is full does the
newest repack — `glyph/atlas.rs`), and `AtlasEntry` carries only `u0/v0/u1/v1`, `w`, `h`, `page` —
**no bearings**, which is exactly what the resident-glyph fast path needs. Nothing else in the
phases below has landed: color glyphs have no representation, the atlas has no plot eviction, and
transform scale does not reach raster identity.

Where the shapes live: shaping and the shaped-layout cache in `crates/core/riode-elements/src/text/`;
scene glyph IR in `crates/core/riode-core/src/scene/glyph.rs`; raster and CPU bitmap cache in
`crates/engines/riode-engine-wgpu/src/glyph/{raster.rs,glyph_cache.rs}`; atlas in `glyph/atlas.rs`;
emission in `command/text.rs`; shader in `shaders/glyph.wgsl`; chunk reuse in
`cache.rs` (engine root) + `cache/translate.rs` + `renderer/scene_build/`.

## Reverify this file before working it

- [ ] 🧱 **Reverify status** — written 2026-11-27 against `technical-roadmap.md`. Since then the text
  layer became `riode::text` (the elements crate's module, one name for builder, shaping stack and
  selection math), the two doors into a run's typography landed, and the engine's glyph pipeline moved
  under `glyph/`. The "where the shapes live" paragraph below is the first thing to check, because every
  phase item is scoped by it.
  - Why: a phase scoped to a path that moved reads as work when it is a rename, and the reverse — a phase
    that has quietly landed — is invisible. Phase 0 is the one that cannot be stale: nothing after it may
    start until a baseline exists.
  - Where: `crates/core/riode-elements/src/text/`, `crates/core/riode-core/src/scene/glyph.rs`,
    `crates/engines/riode-engine-wgpu/src/glyph/` (`atlas.rs`, `raster.rs`, `glyph_cache.rs`),
    `command/text.rs`, `shaders/glyph.wgsl`.
  - Gate: every surviving item names a `file:symbol` that exists today, and Phase 0 is either still open
    or deleted with the measurement that closed it.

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

- [ ] ⚡ **Phase 2 — quality-preserving resident glyph fast path** — store bitmap `left`/`top` bearings in atlas cell metadata alongside dimensions and UVs (preserved through repack), derive the exact key/phase/quantized scale, and probe the atlas *before* the CPU bitmap cache.
  - Why: on a chunk miss, glyph emission currently enters the CPU bitmap path before checking for an existing atlas entry, so resident glyphs re-do work they do not need; bearings are the missing metadata.
  - Where: `glyph/atlas/page.rs` (`AtlasEntry`), `glyph/atlas.rs:128` (`insert`, plus the coverage-insert path `:168`), `command/text.rs`.
  - Gate: identical glyph identity, phase, scale, quad placement equations and coverage; zero CPU bitmap lookups on a repeated-glyph frame. Proceed only if the baseline shows material emitted-glyph work on frames that miss chunk replay.
  - Needs: human inspection of a minimal repeated-glyph demo with fractional positions, multiple sizes and an atlas repack **before** tests are written; if placement or coverage differs, reopen the phase rather than assume the optimization is neutral.

- [ ] 🧱 **Phase 4 — a color glyph representation** — a distinct color path and storage for non-mask glyph imagery (bitmap strikes, COLR/CPAL paint graphs including newer variants, SVG glyphs — whichever the pinned Swash version can supply), instead of forcing color into the R8 coverage atlas.
  - Why: the coverage path cannot preserve color pixels; both inspected renderers treat color as its own representation.
  - Where: beside `glyph/atlas.rs` (a second atlas type or page format), `glyph/raster.rs:189,213` (current fallback notes for emoji strikes), `shaders/glyph.wgsl`.
  - Must specify: supported font color mechanisms and Swash sources; pixel format, color space, alpha and filtering; cache identity for color/raster properties; capacity and fallback when a source is unsupported; whether color glyphs share chunk/generation invalidation.
  - Gate: human review with real color fonts and explicit unsupported-source fallback. Source availability alone does not establish correct color rendering.

- [ ] ⚡ **Phase 3 — plot-based atlas with GPU-safe eviction** — replace "fill the newest page, then repack it" with independently allocatable plots/pages, locator invalidation on eviction, and a rule that a plot is never reused while submitted GPU work may still sample it.
  - Why: reclaiming small regions without rewriting a page is what large, changing glyph sets need; the current repack drops entries unused for 120 frames and re-uploads a whole page.
  - Where: `glyph/atlas.rs`, `glyph/atlas/page.rs`, `renderer/encode_census`, `renderer/scene_pass` (submit boundaries).
  - Must specify: plot/page partition; locator tracking and invalidation on eviction; defer/retry (or batch end) when safe space is unavailable; batched uploads and draws across pages; explicit memory/page limits and eviction policy; oversized-glyph path; and invalidation limited to geometry whose locators were evicted where practical.
  - Gate: a written wgpu-safe lifetime coordination argument (when queue uploads become visible, what cached geometry may reference) **before** implementation, plus measured churn/uploads/evictions/re-emission on a large changing workload. Human review if invalidation changes visibly.
  - Needs: a Riode equivalent of a GPU-safe reuse signal — the draw-token idea; without it, eviction is unsound.

- [ ] 🐛 **Phase 5 — transform-scale policy** — state expected behavior separately for translation, device scale, uniform scale, non-uniform scale, rotation, shear and perspective (where supported), then make raster scale and transform compatibility explicit in glyph identity and reuse validity.
  - Why: scene transforms move quad geometry but raster scale comes from device scale, so scaled text reuses the wrong rasterization today; every candidate fix changes raster identity and cache pressure.
  - Where: `crates/core/riode-core/src/scene/glyph.rs` (identity), `glyph/raster.rs` (keys), `command/text.rs` (placement).
  - Must specify: bucket quantization, fallback, maximum raster work/size, cache invalidation; do not copy Ganesh SDF thresholds — its selection is conditional on configuration, GPU support, paint and matrix.
  - Gate: human review across an explicit transform matrix at tiny, ordinary and large sizes.

- [ ] 🔬 **Phase 6 — text strokes and mask filters (scope decision first)** — decide whether these are requirements; if so, define effect semantics, coordinate space, scope (glyph/run/block), clip and damage bounds, color/blending and performance expectations.
  - Why: the glyph draw path has no text-specific stroke or mask-filter representation, and effects that change stored coverage must enter both CPU and GPU raster identity; ink bounds and damage must be defined or correct pixels get clipped away.
  - Where: `scene/glyph.rs`, `glyph/raster.rs`, `shaders/glyph.wgsl`, `command/text.rs`.
  - Gate: an approved effect contract and use cases before implementation; human review decides visual correctness. Prefer reusable coverage plus shader-time effects where that meets the requirement.

- [ ] 🧱 **Phase 7 — capability integration and workload tuning** — integrate the selection policy with a capability table (GPU features/limits → preferred paths and fallbacks), keeping the coverage path wherever supported, and verify resource creation against actual device limits instead of a fixed atlas dimension.
  - Why: the device requests only `PIPELINE_CACHE | TIMESTAMP_QUERY` (`context.rs:171-172`) and the atlas format/dimensions are fixed; a second GPU class must degrade by policy, not by panic or by silent wrong pixels.
  - Where: `crates/engines/riode-engine-wgpu/src/context.rs` (device request, limits), `glyph/atlas.rs`, `pipeline/`.
  - Gate: measured large/changing workloads across the target GPU classes; budgets, preparation scheduling and fallback thresholds tuned only against those traces, with visual review kept separate from benchmarking.

## Cross-cutting questions that gate the phases above

- [ ] 🔬 **Font fallback, shaping and script correctness** — verify required fallback behavior across scripts, emoji sequences, bidirectional text, ligatures and complex shaping, and that fallback font identity and variation coordinates survive into raster keys and scene reuse. Parley is the shaping layer; an atlas does not replace it.
- [ ] 🔬 **Hinting, subpixel positioning and display policy** — define the intended policy across display scales and motion, and validate whether the current stationary-vs-moving Y phase selection and the 16 px hinting threshold are *desired* product policy. Do not change them as a side effect of cache work.
- [ ] 🔬 **Color glyph completeness** — determine which color mechanisms the required fonts actually use and what the pinned Swash supports; selecting a color source in code is not evidence its data reaches the shader.
- [ ] 🔬 **Frame-batched glyph preparation** — Impeller collects text frames and prepares missing atlas entries before the render pass; Riode rasterizes as glyphs are emitted on a chunk miss. Evaluate only if traces show CPU raster/locking or upload scheduling is a bottleneck — it adds scheduling, temporary-frame identity and missing-glyph handling, and is not inherently faster.
- [ ] 🔬 **Paint/effect identity and cache layering** — audit every future raster-affecting input (stroke, embolden, palette/color settings, hinting mode, transform bucket) against both CPU and GPU cache identity; color-only effects generally stay outside coverage identity.
- [ ] 🔬 **Glyph bounds, clipping and damage** — anything transformed, stroked or filtered extends beyond ordinary glyph bounds; define conservative ink bounds and damage invalidation before implementing those paths.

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
