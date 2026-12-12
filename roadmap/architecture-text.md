# architecture-text.md — remaining GPU text-rendering capability work

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

The last open items of what was `technical-roadmap.md` (archived under `keep_dont_delete/archive/`).
Two facts from that document's baseline were stale and this file states the current ones instead: the
atlas is **multi-page** (each page 2048² R8Unorm, ~4 MB, lazily allocated, capped at four; a page
fills, a new one is appended, and only when every page is full does the newest repack —
`glyph/atlas.rs`), and `AtlasEntry` carries `u0/v0/u1/v1`, `w`, `h`, `page` **and the placement
bearings** (`left`/`top`, carried through every repack — Phase 2 landed, re-read 2026-12-19),
which is exactly what the resident-glyph fast path needs.

What has landed since the source document is not spread across the phases, because it changes what
several of them still owe: the exact key, phase and quantized scale are already in glyph identity
(`glyph/raster.rs`'s `atlas_key`, `texel::q16`), the atlas slot carries the scale, text-shadow has its
own effect representation and blur stage (`scene/glyph_shadow.rs`, `text_shadow/`), atlas uploads are
already batched into one pre-submit flush, and fallback font identity plus variation coordinates
survive into the raster key. What has not: color glyphs have no representation, the atlas has no plot
eviction, and the scene transform does not reach raster identity.

Where the shapes live: shaping and the shaped-layout cache in `crates/primitives/src/text/`;
scene glyph IR in `crates/core/riode-core/src/scene/glyph.rs` and the shadow's effect record in
`scene/glyph_shadow.rs`; the exact-coverage raster body in
`crates/engines/riode-engine-wgpu/src/glyph/analytic.rs` (behind `raster.rs`), the CPU bitmap cache in
`glyph/glyph_cache.rs`, the atlas in `glyph/atlas/` (`atlas.rs`, `page.rs`, `page/shelf.rs`,
`page/repack.rs`); emission in `command/text.rs`; the shader in `src/shaders/glyph.wgsl`; the shadow's
blur stage in `src/text_shadow/`; chunk reuse in `cache.rs` (engine root) + `cache/translate.rs` +
`renderer/scene_build/`.

## Baseline and requirements (must happen before any mode work)

**Phase 0 landed 2026-12-14.** The baseline is `docs/glyph-baseline.md`, reproducible with
`cargo test -p riode-engine-wgpu --test glyph_baseline -- --nocapture`; the counters behind it are
`RendererCounters::glyph` (`riode::runtime::GlyphCounters`), filled by the bitmap cache and the atlas
and differenced per frame. What it settles, in the words the phases below use:

- **A replayed chunk never touches the glyph stack** — zero bitmap lookups, zero atlas lookups, zero
  glyph-path entries while 2 880 glyph vertices replay. So Phase 2's gate ("material emitted-glyph
  work on frames that miss chunk replay") is **answered yes, and only there**: emitted-glyph work is a
  re-lower cost, and the settled frame it would optimize is already free.
- **Large type is where the raster time is** — 10 glyphs at 48 px cost 19 ms of raster against 32
  small ones for 3.5 ms (1.9 ms per glyph against 0.11, 17×), and 721 B of bitmap each against 93 B.
  A path/DF mode aimed at display type would optimize *few* glyphs, each the most expensive
  rasterization the stack does — which is the one place a new mode has real work to take.
- **Phase 3's eviction policy is not urgent on ordinary text** — nothing was evicted in any arm and a
  repack was never reached; one page holds thousands of 13 px cells. Its condition is a large,
  *changing* set, which the baseline does not have.
- **Colour glyphs have a payload and no page** — the RGBA bitmap is produced and retained (Phase 4,
  below), so what is left to measure is the *cost* of a second atlas, not whether the pixels exist.
- One instrumentation gap is named there and open: no counter says "this frame missed chunk replay",
  the denominator of every claim above. The other — `Marker::GlyphRaster` bracketing the emit callback
  as well as the raster calls — was found by the first run and closed with it.

## Representation and selection

- [?] 🔬 **Phase 1 — a capability-driven selection policy and subrun splitting** — design the rendering decision system before adding isolated glyph modes: an explicit, inspectable policy that partitions shaped text into compatible drawing units and picks a path per unit.
  - Why: every later mode (color, transformed masks, path/DF) needs a place to be selected and a defined fallback; adding them one at a time without it produces the "one underspecified cache" failure the reference renderers avoid.
  - Where: new selection module beside `crates/core/riode-core/src/scene/glyph.rs`; consumed by `glyph/raster.rs` and `command/text.rs`.
  - Must decide: selection granularity (representation, font/strike identity, paint/effects, transform compatibility, scale, GPU support); path candidates and their eligibility, quality/perf tradeoffs, resource needs and fallback; subrun identity and reuse — kept separate from shaped-layout identity, bitmap identity, atlas locator validity and scene-chunk reuse; which paint properties belong in raster keys versus draw time; batching/ordering that preserves compositing order; fallback for unsupported formats/transforms/GPUs/atlas pressure/oversized glyphs; and per-subrun diagnostics naming the chosen mode and fallback reason.
  - Gate: a written decision table and data-flow sketch (shaping → subrun selection → resource preparation → atlas/path resolution → drawing → invalidation) reviewed before any new mode is implemented; the current coverage path stays a valid fallback throughout.
  - **Written 2026-12-14** (`docs/glyph-selection-policy.md`) — the decision table, the data-flow, and
    what it rules out, decided on judgement rather than left as options: the unit is a **subrun** (maximal
    contiguous span agreeing on a five-field key: font identity, quantized size, raster-scale bucket,
    transform class, policy version) — not a glyph, not the run; the transform class is
    `Aligned | UniformScale | Affine`, which is the existing `GlyphRaster` plus one variant and is why a
    uniform scale needs no new mode at all now that the raster-scale policy folds `sqrt|det|` in; the four
    caches keep four keys (shaped layout, subrun selection, atlas locator, chunk reuse) and no mode may
    couple two of them; mode choice is coverage → colour → path/DF, ranked by what coverage *cannot* do
    rather than by preference; the fallback chain always ends at coverage, so no mode is ever required; a
    segment flushes on mode change as it already does on atlas page change; every subrun reports `(mode,
    reason)` so a fallback that fires is visible.
  - **What clears the `[?]`**: the owner's read. And the seam the document describes (a key, a mode, a
    reason) is deliberately **not** to be built before a second mode exists: a split with one possible
    answer is machinery no test can tell from no split, so it lands with Phase 4's colour path, in the
    change that gives it a second answer.

- [x] 🧱 **Phase 4 — a color glyph representation** — a distinct color path and storage for non-mask glyph imagery (bitmap strikes, COLR/CPAL paint graphs including newer variants, SVG glyphs — whichever the pinned Swash version can supply), instead of forcing color into the R8 coverage atlas.
  - State today: untouched. `raster.rs:279-280` requests `Source::ColorOutline`/`ColorBitmap` and `:296-307` throws the non-mask payload away as a zeroed `CachedBitmap`; the atlas page is R8 and the shader reads `.r` (`src/shaders/glyph.wgsl:48-49`). No COLR/CPAL code exists anywhere.
  - Why: the coverage path cannot preserve color pixels; both inspected renderers treat color as its own representation.
  - Where: beside `glyph/atlas.rs` (a second atlas type or page format), `glyph/raster.rs:190,214` (current fallback notes for emoji strikes), `src/shaders/glyph.wgsl`.
  - Must specify: supported font color mechanisms and Swash sources; pixel format, color space, alpha and filtering; cache identity for color/raster properties; capacity and fallback when a source is unsupported; whether color glyphs share chunk/generation invalidation.
  - Gate: human review with real color fonts and explicit unsupported-source fallback. Source availability alone does not establish correct color rendering.
  - **The drop is counted since 2026-12-20, so the gap is visible instead of blank.** `raster.rs`
    caches a non-mask payload as an empty entry, which is right for an empty glyph and wrong for a
    colour one — on screen a blank glyph and a missing glyph are identical. `GlyphCounters::colour_glyphs`
    now counts every colour payload the coverage path refused, and it is reported *apart* from the
    miss counters because it is a missing representation, not traffic; a frame whose `colour_glyphs`
    is above zero is a frame with invisible text in it. Probe: `a_colour_glyph_is_not_a_miss`
    (`glyph/glyph_cache_tests.rs`). It does not draw an emoji — it makes the day one arrives
    measurable instead of arguable.
  - **Landed 2026-12-13.** The five steps this item listed were done in one pass, and the path is
    drawn end to end rather than described:
    - `glyph::Ink` (`Mask` | `Colour`) is the vocabulary: `CachedBitmap` and `GlyphBitmap` carry it,
      `AtlasPage` is created with it, and `Ink::page_format` is the one place that knows a colour page
      is `Rgba8UnormSrgb` (the sampler decodes, the shader emits linear, the existing linear-light
      blend is untouched).
    - One atlas, typed pages: `insert` picks a page of the bitmap's kind (`atlas.rs`), so page ids stay
      one `u16` space and the draw path did not change shape. `MAX_PAGES` stays 4 across both kinds.
    - The shelf packer is texel-size aware (`gutter(w, h, data, texel)`, upload stride, repack staging),
      which is the only arithmetic that differed. A colour texel copies as a slice, so RGBA channels
      never interleave.
    - `glyph.wgsl` gained `fs_colour`: `vec4(picture.rgb, picture.a * vertex.a)`. Vertex colour is
      opacity for a picture and a tint for coverage, which is the difference the two entries encode.
    - `PipelineDesc` carries its fragment entry (`fs_main` everywhere, `fs_colour` on the new
      `glyph_colour_pipeline`), and `scene_pass::glyphs` picks by `atlas_page.ink()` — one branch, at
      the place that already held the page.
  - **Probes.** `command/text/colour_tests.rs` (payload is 4 bytes/texel, survives the cache, an
    outline stays `Mask`, the emoji lands in a *colour* page with a real quad) and
    `tests/glyph_colour.rs`, which paints a frame and reads it back: the emoji must change pixels
    **and** the pixels must be chromatic, because "drew nothing" and "drew a grey silhouette" are the
    two ways this path can look right in a counter and wrong on screen. Both pass.
  - **The face, and what is still not automatic.** `primitives::text::EMOJI_FONT` exposes the vendored
    CBDT face; an app registers it and names it per run. Per-cluster fallback does **not** happen:
    `ordinary_text_keeps_an_emoji_as_notdef_because_fallback_is_not_per_cluster` pins that `"a😀b"`
    shapes to one family and the emoji to `.notdef`, so mixing emoji into prose needs a split run.
    That is a shaping item, not a glyph one, and it is the one thing this phase did not close.


- [!] ⚡ **Phase 3 — plot-based atlas with GPU-safe eviction** — replace "fill the newest page, then repack it" with independently allocatable plots/pages, locator invalidation on eviction, and a rule that a plot is never reused while submitted GPU work may still sample it. **Deferred 2026-12-14 on the baseline it names as its evidence**, not on its design.
  - Why it was filed: reclaiming small regions without rewriting a page is what large, changing glyph sets need; the current repack drops entries unused for 120 frames and re-uploads a whole page.
  - Measured (`docs/glyph-baseline.md`): no arm evicted a single bitmap, and none reached a repack. Small text holds 32 distinct cells in 2 969 B, the 24-phase churning arm 768 cells in 70 824 B, and a page is ~4.2 M coverage pixels — thousands of 13 px cells — against a four-page cap that nothing approached. The workload a plot allocator exists for (a large *changing* set, where a page rewrite is the cost) does not exist in this tree yet, so the item would be trading a whole-page upload nobody pays for against locator tracking nobody needs.
  - Its unsoundness half is not on the shelf, and that is the part worth keeping: "a plot is never reused while submitted GPU work may still sample it" is a safety rule, and if a future workload makes repacks frequent, the rule lands **with** the allocator, not after it.
  - Reopens with a workload that repacks — an order of magnitude more distinct glyphs than the baseline's 768, or a scrolling list at several sizes. The counters that would show it are already reported: `RendererCounters::glyph.atlas_repacks` and `atlas_pages`.
  - Where: `glyph/atlas.rs`, `glyph/atlas/page.rs`, `renderer/encode_census`, `renderer/scene_pass` (submit boundaries).
  - Must specify: plot/page partition; locator tracking and invalidation on eviction; defer/retry (or batch end) when safe space is unavailable; batched uploads and draws across pages; explicit memory/page limits and eviction policy; oversized-glyph path; and invalidation limited to geometry whose locators were evicted where practical.
  - Gate: a written wgpu-safe lifetime coordination argument (when queue uploads become visible, what cached geometry may reference) **before** implementation, plus measured churn/uploads/evictions/re-emission on a large changing workload. Human review if invalidation changes visibly.
  - Needs: a Riode equivalent of a GPU-safe reuse signal — the draw-token idea; without it, eviction is unsound.

- [?] 🐛 **Phase 5 — transform-scale policy** — state expected behavior separately for translation, device scale, uniform scale, non-uniform scale, rotation, shear and perspective (where supported), then make the remaining half of raster scale explicit. **Landed 2026-12-14 on judgement, not on a benchmark**, and `[?]` because the visual pass that clears it is the owner's.
  - Landed: the quantized raster scale is in glyph identity and in the atlas slot, and transform compatibility is already in reuse validity — `exact_cache_key(…, q16(s))` (`glyph/raster.rs:533`), `scale_q16` in the slot, and the `Transform::is_translation` gate in chunk reuse (`cache.rs:105-108`, `renderer/scene_build/cache_chunk.rs:32-36`).
  - Why: scene transforms move quad geometry but the raster scale comes from device density × render scale (`renderer/init.rs:194`), so a uniformly scaled run stretches a device-scale raster; every candidate fix changes raster identity and cache pressure.
  - Where: `glyph/raster.rs` (the keys — identity lives here, not in `scene/glyph.rs`), `command/text.rs:110` (`quantize_raster_scale`), `renderer/init.rs:194`.
  - Must specify: bucket quantization, fallback, maximum raster work/size, cache invalidation; do not copy Ganesh SDF thresholds — its selection is conditional on configuration, GPU support, paint and matrix.
  - Gate: human review across an explicit transform matrix at tiny, ordinary and large sizes.
  - **Measured 2026-12-14** (`docs/glyph-baseline.md`, `tests/glyph_transforms.rs`), and the claim above
    is exact: with pens on integer boundaries, a 2× and a 0.5× placement perform **zero**
    rasterizations and keep the identity arm's fifteen bitmaps — the quad is transformed, the coverage
    is not. A 2× run draws a 16 px raster stretched to 32 px; a 0.5× run draws it squeezed to 8 px,
    four times the texels it needs.
  - What *does* re-raster under a transform is the subpixel phase, not the scale: a half-pixel
    translation re-rasterizes all fifteen cells, and the 2×/0.5×/rotate arms re-rasterize twelve only
    because multiplying the pen positions changes their fractions. The transform's cost is phase churn.
  - **The policy, decided and landed** (`command/text.rs`): raster scale = device scale ×
    `sqrt|det|` of the placement, clamped to `[0.25, 4]`. Rotation and shear leave it at 1 — they
    stretch coverage without needing more of it — a uniform 2× gives 2, and a non-uniform 2×/1× gives
    `√2`, the geometric mean being the only answer one bitmap can give for two axes. The clamp is a
    memory bound: a 100× run is stretched from a 4× raster rather than rasterized at 100×. The 0.5×
    case releases the coverage it does not draw for the same reason the 2× case gains it. Pinned by
    `command/text_tests.rs` (rotation, shear, translation and the identity all leave the scale alone;
    a uniform scale reaches it; the mean is axis-symmetric; the clamp holds and a degenerate matrix
    gives `0.25` rather than zero).
  - Fixed with it: the phase residual is a *device*-px offset while the bitmap is *raster*-px, so
    `glyph_quad` now takes both and converts before subtracting. At `|det| = 1` they are equal and the
    arithmetic is byte-identical, which is why the ordinary path is untouched — and the engine's 39
    test binaries confirm it.
  - Deliberately not done: the phase grid stays on the device grid, so a 2× run quantizes its
    subpixel phase four times coarser than its raster resolves. That is a refinement to revisit if
    scaled text ever reads as phase-shifted rather than merely soft, not a defect.
  - What clears the `[?]`: a human pass over the matrix at tiny, ordinary and large sizes — the
    numbers above prove cache identity and that the identity case did not move; they cannot prove the
    glyphs look right.
  - Rotation and shear are still not this item's: no scale bucket corrects a stretched rotation, so
    they remain Phase 1's selection question.

- **Phase 6 — text strokes and mask filters — out of scope** *(decided 2026-12-14; was a scope
  question, now answered "not required")*. Nothing in this project asks for a stroked or mask-filtered
  run: the shadow is the one text effect that exists, and it landed as its own effect record with its
  own blur stage rather than as a general filter mechanism. Deciding "no" is not the same as closing
  the door — the two things a future effect would need are already in place and deliberately general:
  `Primitive::ink_reach` (a leaf says how far past its box it paints, and culling, chunk bounds and
  damage all fold it in without learning a new case) and `GlyphShadow` as the shape to copy for an
  effect that changes stored coverage. So a stroke, if it is ever required, starts from a primitive
  that reports its reach — not from teaching the glyph path a third representation.
  - What was landed for shadows and stays: `GlyphShadowLayer { dx, dy, sigma, spread, opacity }` with
    `outset()` (`scene/glyph_shadow.rs:21-40`), carried on `SceneCommand::DrawGlyphs`
    (`scene/command.rs:92`), executed by a blur stage with its own cache (`src/text_shadow/`).
  - Reopens with a requirement, not with capacity: name the use case, then define effect semantics,
    coordinate space, scope (glyph/run/block), clip and damage bounds, colour and blending — the
    checklist the item carried, unchanged.

- [ ] 🧱 **Phase 7 — capability integration and workload tuning** — integrate the selection policy with
  a capability table (GPU features/limits → preferred paths and fallbacks), keeping the coverage path
  wherever supported, and verify resource creation against actual device limits instead of a fixed
  atlas dimension.
  - Why: the device requests only `PIPELINE_CACHE | TIMESTAMP_QUERY` (`context.rs`), `limits` comes
    from `downlevel_defaults()`, and the atlas format is fixed; a second GPU class must degrade by
    policy, not by panic or by silent wrong pixels.
  - **Landed 2026-12-15: the atlas dimension is checked against the device.** `device_limits.rs` puts
    the two facts in one place — `requested(adapter.limits())` is the limits Riode asks for, and
    `atlas_fits(max_texture_dimension_2d)` is the one requirement it will not start without. The check
    matters because `Limits::using_resolution` copies the adapter's resolution limits *as they are*,
    down as well as up: an adapter whose largest texture is 1024 gets limits `request_device` accepts
    happily, and the 2048 px atlas texture would only be refused later, at the first glyph. It now
    fails the start, naming both numbers and the constant to lower. Pinned by
    `device_limits_tests` — the boundary is `ATLAS_SIZE` itself, not a copy of it, and the small-adapter
    case asserts that the request follows the adapter *and* that the atlas check is what refuses it.
  - Remains: the capability table itself (features/limits → preferred paths and fallbacks), the atlas
    *format* choice against `TextureFormat` support, and the workload tuning. All three want measured
    traces across GPU classes and a visual pass, which is the owner's environment — the limits half
    landed first because it is the half that can be wrong without anyone noticing.
  - Where: `crates/engines/riode-engine-wgpu/src/context.rs` (device request), `device_limits.rs`
    (the policy), `glyph/atlas.rs`, `pipeline/`.
  - Gate: measured large/changing workloads across the target GPU classes; budgets, preparation
    scheduling and fallback thresholds tuned only against those traces, with visual review kept
    separate from benchmarking.

## Cross-cutting questions that gate the phases above

- [!] 🔬 **Font fallback, shaping and script correctness** — what a run does when its face has
  nothing for a codepoint. **Deferred 2026-12-20 on the one thing it needs and the tree does not
  have: a second face.**
  - Landed, and now measured rather than assumed: fallback font identity and variation coordinates
    survive into the keys (`glyph/raster.rs` `base_key` hashes the font allocation, face index, glyph
    id, size quantum and `font.coords`; each (font file, axis set) pair is its own `FontRef`). And
    `crates/primitives/src/text/script_coverage_tests.rs` pins which scripts the shipped Inter face
    actually draws: latin, greek and cyrillic yes; **arabic, hebrew, han, emoji and devanagari all
    `.notdef`**, with an undrawable run still shaping to one line of notdef glyphs and a real line
    height rather than vanishing.
  - Why it is not open: a fallback *path* cannot be exercised with one face. Every probe this item
    wants — does a missing glyph reach the fallback face, does that face's identity land in the atlas
    key, does bidi reorder a mixed run — needs a face the shipped one does not cover, and the
    repository has none.
  - Reopens by itself, and says so: `the_shipped_face_draws_only_the_scripts_it_ships` fails naming
    the script that became drawable the day a second face is registered, which is the signal to build
    the end-to-end probe instead of this table.
  - Still unverified on the same axis, and named so it is not assumed: bidi. `text/min_content.rs`'s
    note that bidi runs "may under- or over-report by one segment" stands, and no right-to-left script
    ships in the face, so nothing here has ever shaped one.

- [PENDING] 🔬 **Hinting, subpixel positioning and display policy** — two numbers in the raster path
  are defaults rather than policy, and both are the owner's call. The work is wanted; the question is
  not the agent's to answer.
  - The **16 px hinting threshold** (`glyph/raster.rs`): under it a raster is hinted, over it unhinted.
    The options are (a) keep it, (b) lower it so more sizes are unhinted — crisper at fractional
    sizes, softer at small ones, (c) drop hinting and keep subpixel positioning only, which is uniform
    and the direction browsers went. What each costs is visible only on a real display at the sizes an
    app actually uses.
  - The **stationary-vs-moving Y phase** (`command/text.rs`): a moving run drops its subpixel Y phase
    so text does not shimmer mid-animation. Keeping that is a product choice; the alternative is a
    steady phase everywhere — simpler, and animated text then shifts by a fraction of a pixel.
  - Do not change either as a side effect of cache work — the "decisions that bind" rule below.
  - Gate: a person's eye on a real display at 100 / 125 / 150 / 200 % scaling, at 12 / 13 / 16 / 48 px,
    stationary and animating.

- [!] ⚡ **Frame-batched glyph preparation** — collect the frame's text and prepare missing atlas
  entries before the render pass, instead of rasterizing as glyphs are emitted on a chunk miss.
  **Deferred 2026-12-20 because the decision it asks for cannot be made in this tree.**
  - Landed: the *upload* half — a per-page `PendingUpload` queue drained by one `flush_uploads`
    before anything submits (`glyph/atlas/page.rs`, `renderer/scene.rs`).
  - What the baseline says, and what it cannot: raster work happens only on a frame that misses chunk
    replay, and there it is expensive — 10 glyphs at 48 px cost 19 ms against 32 small ones for
    3.5 ms (`docs/glyph-baseline.md`). Whether that matters is not answerable here: the only device
    reachable headlessly is a software rasterizer, in a debug build.
  - Reopens with a trace from a real GPU, where the question is whether raster sits inside the frame's
    budget on the machines the app targets. The counters it needs already exist:
    `RendererCounters::glyph`, and `Marker::GlyphRaster` now brackets exactly the two functions that
    produce pixels.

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

## p1 — findings from the adversarial text review

Filed from `adversarial.md`'s text review (T03–T09; T01's per-glyph raster size and T02's
mid-frame repack refusal landed on this branch, so they are not here). T03 is not here either:
**refuted 2026-12-17** — the glyph batch key hashes the atlas page and not the colour, and a reorder
run is a maximal sequence of pairwise-disjoint draws measured over padded vertex bounds, so an
overlapping run can never join the one being sorted. `plan/order_tests.rs` now pins it with a pair of
runs whose keys sort against their declaration order and which overlap by eight pixels. **T05 is
fixed 2026-12-17**: the "phantom blank line" cleanup was deleting lines the source wrote, and the
phantom it was written for does not exist (measured: Parley emits exactly `breaks + 1` visual lines).
The collapse is gone, `runs.rs::restack_lines` keeps only the geometry, and
`text/blank_line_tests.rs` pins the table both ways — the counts, and that a blank line costs a line
of height. **T07 is fixed 2026-12-17**: the raster scale was `sqrt|det|` (area), which answers 2 for a
4:1 stretch and rasterizes the axis that needs the texels at half its coverage; it is now the largest
singular value (`command/text/magnification.rs`), and `command/text_tests.rs` pins the 4:1 case, the
axis symmetry, shear, and the collapsed-axis case the area measure got wrong in the other direction.
**T08 is fixed 2026-12-10**: the emit path asked the rasterizer first and the atlas second, so a glyph
the atlas already held still cost a bitmap-cache lookup under a lock and — once the 4–64 MiB bitmap
cache had evicted it, a smaller bound than the atlas — a full outline extraction and coverage
integration, to rediscover a placement the atlas had kept all along. The placement bearings now ride
on the slot (`AtlasEntry::left`/`top`, carried through every repack), so
`command/text/residency.rs::glyph_entry` tests residency first and a resident glyph goes from slot to
quad in one lookup, no lock, no pixel work; `command/text_tests.rs` builds the state the cap itself
produces (every slot resident, every bitmap gone) and asserts the second frame draws the same
vertices with zero bitmap hits, zero bitmap entries and zero `GlyphRaster` calls, which the old order
fails with eight hits. The run's faces are now retained once per pass at the emit site, because the
atlas key bakes the font's allocation identity and a resident glyph never reaches the rasterizer to
retain it. **T09 is fixed 2026-12-10**: the 8 MiB budget measured a hand-guessed "shaped output"
(`text_len + 128 + 40 B per shaped glyph`) and never looked at what an entry actually retains — the
projected `Arc<GlyphRun>` and one per painted colour, whose glyph points *outnumber* the shaped ones.
That arithmetic reported 133 B for an entry holding 10 000 B of glyph points. `entry_bytes` is now
`size_of`-measured over the layout, its shaped lines and every retained run (the font blobs are
excluded on purpose: shared with the loader, so charging them would double-count and evict on a cost
no eviction recovers); `ShapedTextCache::footprint()` reports those bytes against the budget that
bounds them, `TextCacheBudget` makes the bound a value, and the budget is now enforced *after* the
insert so it is a bound rather than a check one entry can overshoot. `text/cache_tests.rs` pins both
halves — the 10 000 B entry, and a cache that evicts when filled past 64 KiB where the old numbers
evicted nothing at all. **A19 is fixed 2026-12-10**: the database is mutable and the cache keyed on
the style — family name, size, weight, axis settings — so a face registered under a name that had
already shaped left the old (or empty) layout cached under a key that still looked right.
`TextContext::load_font*` now drops the shaped cache, and `ParleyEngine::forget_resolved_families`
drops the two caches keyed by the same names (family resolution, per-family `opsz` range) on every
register. `text/font_mutation_tests.rs` witnesses it in output, not identity: a name shaped before its
face exists shapes an empty run, and the run must gain glyphs when the face arrives — it does not,
before the fix. **T06 is narrowed 2026-12-10 to the class it can still fail on.** Two of its three
classes are closed. *Oversized* was a real hole, and not the one the finding guessed: the analytic
path stored the coverage and then read it back out of the bitmap cache, and an entry over the cache's
cap is never retained — so the read-back missed and the glyph was dropped, which blanked *every*
glyph on a target that pins the budget small (`GlyphRasterizer::with_budget`). `store` now hands back
what it cannot hold, and both raster paths draw from it. *Atlas-refused* was already defined and
counted; `command/text_tests.rs` now pins it at the emit level (no vertices, and the refusal counter
moving by exactly the run's glyph count) so it cannot regress into a silent blank. What remains is
*colour glyphs*, which is deferred rather than open: no representation exists to fall back to (the
page is R8, the payload RGBA), Phase 4 is the mode that would add one, and no face in this repository
mapped an emoji — so the probe that would cover it could not be written. **Updated 2026-12-13:** the
face is vendored and the payload is retained; what is still missing is the page, and Phase 4 below
carries the exact remaining steps. Each cites the audit's evidence
and has not been re-verified against the tree since that audit — the code paths named are the claim.

**The `text-runtime` kill-switch compiles, and is probed — fixed 2026-12-10.** The flag selects a
stub engine, and no build had ever compiled it: `cargo check -p riode-elements --no-default-features`
failed with twelve errors in three files. Twelve turned out to be eleven ungated items of one class —
`restack_lines`, `Extraction` and `extract_lines` in `text/runs.rs`, plus the three imports that named
them or their gated neighbours (`text/shape.rs` for `extract_lines`/`Extraction`/`SpanPalette` and
`normalize_line_endings`, `text/balance.rs` for `shape_at_width`). `text/engine.rs` already carried the
`#[cfg(not(feature = "text-runtime"))]` block, so the shape to match existed and nothing had to be
invented.

Two things came with it, and neither is bookkeeping:

- **Four shaping probes were asserting against a build with no shaper.** `text/runs/blank_line_tests.rs`
  and `text/selection/caret_anchor_tests.rs` read line breaks and cluster anchors out of Parley, so
  they are `text-runtime` tests now rather than tests of the stub. Under the stub the crate went from
  4 failures to 0, and its default configuration still runs all 292.
- **The stub's behaviour is now a probe rather than a sentence.** "Content measures empty" was a
  comment; `text/stub_tests.rs` holds it: a paragraph shapes to no lines, a default `IntrinsicSize` and
  a zero-glyph run, a font loads and is retained without pretending to shape, and an empty string
  answers the same as a paragraph. The failure a stub invites is answering by panicking, and that is
  what these rule out.

What this closes: `cargo check -p riode-elements --no-default-features` and
`cargo check -p riode --no-default-features` both exit 0, which is the display-less build the facade's
README promises — the acceptance criterion `audit.md` A18 needed and could not reach from the manifest
side.
- [!] 🧱 [adversarial/T06] **The coverage fallback has no colour representation** — narrowed 2026-12-10 to the
      one class that is still undefined: a colour glyph (an emoji, a colour table's layers) reaches the
      rasterizer with an RGBA payload the R8 coverage page cannot hold, and is dropped.
  - Why it is deferred and not open: the fix is a mode, not a repair — Phase 4 in this file is that
    mode, and it is design-first because nothing exists to measure against. Nothing in the tree can
    witness it either: the shipped face maps no emoji, so no probe here can drive the path.
  - What closes it: Phase 4's colour representation, whose key will hang off `FontRef`; the probe is
    `the_colour_class_has_no_face_here_to_witness_it` in `command/text_tests.rs`, which fails the day a
    colour face is added to the repository and says so.
  - Source: `adversarial.md` T06. Its other two classes closed 2026-12-10 — see this section's intro.
