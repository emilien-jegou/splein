# glass-renderer.md — the engine work the glass/effect model still owes: graph rewrites, memory, pass count

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

What this file is not: a history. The contract (`Pass`, `Chain`, `Needs`, `Reach`, `Space`), the one
composer, the `blur_lod` pyramid, the fusion scheduler and chain runner, linear 16-bit intermediates,
region-sized class-pooled captures, retention of composited layers, shared captures and the five
equivalence probes are in the tree, documented where they live.

A render pass costs ~10 µs in release and ~100 µs in debug whatever its size, so the pass count is what
to spend effort on: a 12-card frame is 17 passes on an elements layout and 65 on a panel, and on the
heavy release scene `encode_submit` is 82 % of a 2.36 ms frame against 24.75 % GPU utilization. What does
not remove passes, copies or layers optimizes a phase already under 3 %.

## The plan is still a description, not a driver

- [ ] 🧱 **Make the frame execute what the plan says.** `plan_chain` now decides a phase's groups and their
  targets and the executor draws `ChainPlan::groups()`/`targets()` from it (`scene_pass/chain.rs:121-139`), but
  `ensure_scratch`/`ensure_layer_slot`, `Batch::plan` and `DamagePlan::compute` still decide first and the plan
  only mirrors what they chose.
  - Why: while those three decide before it, every rewrite below computes a smaller graph and the frame is
    still encoded from the ops. This inversion unblocks them.
  - Where: `renderer/graph/plan.rs` (`plan_chain`, `declare`), `scene_pass/chain.rs`, `layer_ops/end.rs`,
    `renderer/layers/ensure.rs`, `command/batch/plan.rs`.
  - Gate: the rewrite-off and -on arms draw the same pixels (`frame_verify`) and the census' pass count
    drops by what the rewrite predicted.

## The pipeline audit (2026-12-09): what the frame still gets wrong

One read of the whole path — compile → ops → executor → composed WGSL → capture — asking one question
per lane: *which rect, in which space, is this?* Four holes were found and fixed in the same pass
(`2c67f1d4`, `fa0655cb`, `26127d91`: the ping-pong read divided by the frame's extent instead of the
chain target's; the geometry lanes carried one rect under two names, so glassen read a fraction of its
target and then the fix for that flattened every shadow; the landing blend addressed the capture with
the render target's origin; a split chain dropped its ancestor clip). What is left is below, most of it
in the corners those four did not reach.

- [ ] 🐛 **The surface and overlay phases hand passes an *unresolved* `Geo`.** `material_runner/surface.rs:130-139`
  builds `Geo::new(content.w/dpr, content.h/dpr, [0.0; 4], 0.0)` and never calls
  `paint.resolve_shape_geo(..)`; `effect.rs:172` does. `chain.rs:73` passes the resolved geo to the
  *underlay* only, and both `chain.rs:87` and `mod.rs:699` pass `stage_geo: None`. So a corner-reading
  pass authored in `surface`/`after_children` gets radius 0 on all four corners and exponent 0: the
  `baseline` backend clamps `radius * dpr` to 0 (`figma_glass.wgsl:94`) and `glass_distance` — that
  port's *silhouette coverage* — follows a square edge the clip then truncates, so the rim vanishes in
  the four corner arcs; the `verbatim` backend's `geo.corners.fold(INFINITY, min)` is 0 outright.
  - Where: `material_runner/surface.rs::stage_uniforms`, `scene_pass/chain.rs`, `scene_pass/mod.rs:699`.
  - Gate: a probe with `surface=[glass]` on a `rounded=24` box, asserting the rim band in a corner arc.
  - Why it is invisible today: every shipped glass probe puts the chain in `composite`, where the geo is
    resolved. It is a trap for the first author who does not.

- [ ] 🐛 **A retained composite's write test compares logical damage with device rects.**
  `scene/encode.rs:47` collects `damage.rects()` (logical px) as `writes`; `layers/retained.rs:175`
  intersects it with `key.region`/`key.capture`, which are device px (`sink.rs:80-85` builds them
  through the scale transform). At `dpr != 1` the test reports "not written" for writes that did land
  inside the sampled rect, and the pre-change composite is copied back over a backdrop that changed
  underneath it.
  - Why: the two operands are different units, and the retention probes render at
    `RenderOptions::default()` (`render_scale: 1.0`), where they coincide.
  - Where: `renderer/scene/encode.rs`, `renderer/layers/retained.rs`.
  - Gate: `tests/retained_composite.rs` at scale 2, with the damage expressed in logical px.

- [ ] 🐛 **The executor is never told what the frame actually writes.** `scene.rs:137` hands
  `encode_scene` the caller's `damage`, not the `repaint` set `frame_setup.rs:104` derived (damage +
  widened distance-reading chunks) and not `clear`/`stale`. A frame that clears (`resize`,
  `full_clear`, `damage.is_empty()`) rewrites the whole surface while the retain test still sees the
  caller's damage list — often empty — so a retained composite can be pasted back over the freshly
  rebuilt frame.
  - Where: `renderer/scene.rs`, `renderer/scene/frame_setup.rs`, `layer_ops/retained.rs`.
  - Gate: a resize frame followed by a frame whose damage misses a fixed card; the card must rebuild.

- [ ] 🐛 **The `Boundary` policy is evaluated at the pooled allocation, not at the rect the paint
  declared.** `prelude.rs:61` turns a device position into a uv of `geo.capture_*`, and those lanes are
  the *allocation* (`mod.rs:66-73`), which is `backdrop_rect` rounded outward to a 64-texel class
  (`spec.rs:229-233`) and copied whole (`backdrop.rs:126-131`). So the band between the declared rect
  and the class edge holds real page pixels, and a read that leaves the declared reach on the way out
  of a `Transparent` paint sees opaque backdrop or a clamped edge depending on where the layer sits
  inside its class cell. It is also why `reach_calibration` went blind: the rounding hands a pass up to
  `CAPTURE_CLASS` texels of reach for free, so under-declaring by less than that is undetectable — see
  `glass.md`'s reach-harness item, which this explains.
  - Where: `renderer/scene_pass/mod.rs:66-73`, `layer_ops/end/sources.rs:40-47`,
    `layer_ops/spec.rs::capture_target`, `composition/prelude.rs`.
  - Gate: the same card, same material, at two positions one class cell apart; the rim must match.

- [ ] 🐛 **`Transparent` means two things, because the EWA path renormalises over the taps the policy
  zeroed.** `composition/sampling.rs:147-157` accumulates `total` over *every* weight and divides by it,
  where the four-tap path (`:107-112`) simply averages, zeros included. Two panels with the same
  declared sigma and boundary differ in rim alpha purely because one footprint is anisotropic.
  - Where: `composition/sampling.rs`.
  - Gate: one scene, the same blur, two footprints; the rim reads the same alpha.

- [ ] 🐛 **A split composite chain cannot paint outward, and a fused one can.** The composite quad is the
  whole viewport (`layer_geometry.rs:10-14`), but every intermediate group draws into the layer's
  region-sized scratch (`composite_chain.rs:62-76`), so a pass in group 0 that paints outside the region
  is clipped there and the last group then spreads the clipped result — while the same passes fused into
  one draw land on the parent directly. The two arms therefore differ for any paint that paints outside
  its box, which is the case `fused_equals_split` now covers for *interior* content only.
  - Where: `layer_ops/composite_chain.rs`, `layer_geometry.rs`.
  - Gate: `fused_equals_split` with an outward-painting pass in the chain.

- [ ] 🐛 **A capture join can serve stale pixels up to a class quantum outside the group's rect.** The
  ledger books `rect` — the declared snapshot rect — and tests the frame's writes against it, while the
  readable area is the allocation, which is that rect rounded outward to `CAPTURE_CLASS`. A pass whose
  kernel reaches past its declared reach (see the boundary item) reads the band a join never guaranteed.
  - Where: `layer_ops/capture_share.rs`, `layer_ops/backdrop.rs::open_capture`, `capture_plan.rs`.
  - Gate: two cards sharing a slot, damage inside the allocation but outside the first card's rect.

- [ ] 🐛 **The capture plan's chain depth is a different derivation from the executor's.**
  `capture_plan.rs:72-76` calls `backdrop_mips(sw, sh, backdrop_sigma(..))` — device px consumed as
  capture texels, capped on the *screen* — while `spec.rs::capture_mips` crosses the parent's ratio
  through `phase_lod` and caps on the *allocation*. A parent at 0.5× makes the plan believe two cards
  share a depth-5 chain when the executor builds depth 5 only for one: the union copy is widened for
  nothing and the ledger declines the join it was bought for. Pixel-safe, cost-wasteful, and it makes
  `spec/level.rs`'s "one derivation, three consumers" false.
  - Where: `layer_ops/capture_plan.rs`, `layer_ops/spec.rs`, `layer_ops/spec/level.rs`.

- [ ] 🐛 **A backdrop blur declares no sampling inset, so its own kernel reads outside its capture.**
  `primitives/blur/mod.rs` overrides `needs` (`backdrop(true)`) and `backdrop_sigma`, and not `reach`,
  so `Pass::reach`'s default ZERO applies (`foundation/pass.rs`) and `sampling_insets` folds nothing.
  The capture is then the paint box, while the body samples `±3σ` of it, and every out-of-capture read
  clamps to the edge — a frosted panel whose outer `3σ` is a stretched smear of its own rim instead of
  the page behind it. `Glass` declares the same reach and gets it; this is the one backdrop pass that
  does not.
  - Where: `primitives/blur/mod.rs` (`reach`, mirroring `Glass::frost_reach`), against
    `foundation/layer_paint.rs`'s fold.
  - Gate: a blur whose declared inset is `3σ`, and a probe reading a band pixel outside the box.

- [?] 🧭 **`chunk_key` shifts clips with the logical translation while the ops it guards carry device
  rects.** `cache.rs::chunk_key` folds `inherited_clips` and `repaint_clip` by `-translation` in
  *logical* px, and `cache/ops.rs` shifts the cached layer regions and scissors — device-space — by the
  same number. A chunk whose `abs_origin` is non-zero is therefore only consistent while the scale is
  1. A probe at scale 2 with a moved chunk and no inherited clips replays correctly
  (`chunk_translation_scale`), which is why this is a question and not a bug: the folding is a *key*
  input, so the worst case is a missed cache hit rather than a wrong pixel.
  - Where: `cache.rs::chunk_key`, `cache/ops.rs::localized`/`rebased`.
  - Gate: extend `chunk_translation_scale` with an inherited clip and assert the hit counter.

- [ ] 🐛 **The frame after a cleared one keeps content a full redraw does not.** Reproduced, not
  explained. `examples/liquid_glass_lab/tests/real_page.rs::the_first_damaged_frame_after_a_clear_matches_a_full_redraw`
  is `#[ignore]`d and fails: on the transition frame from a clear to a damage plan, the canvas holds
  ink at a point a full redraw of the same scene paints white. Two consecutive full redraws on the
  same renderer are bit-identical, so the draw is idempotent and the difference is the damage plan.
  - Why: it is the same shape as the user-visible report — content the frame should not have, or
    content it should — and it is one frame, so it reads as a flicker.
  - Where: `renderer/scene/frame_setup.rs` (`clear_next` and `stale_root_layers` across a clear),
    `renderer/layers/retained.rs` (a keep recorded by the clear frame).
  - Gate: un-ignore the test.

- [ ] 🐛 **At density 2 a damaged frame keeps content a full redraw does not.**
  `the_real_page_is_stable_at_density_two` is `#[ignore]`d and fails on the same 1435 px, steadily,
  at every step rather than only on the transition frame. The page's draws reach the renderer's
  scissor path in *logical* coordinates while the target is device px (a `kind=glyphs` op reports
  `scissor=(209,89,182,182)` against a `2360x1560` target), so which of the two spaces a rect is in
  is not yet pinned by anything at a ratio other than 1.
  - Where: `renderer/scene_build/rasterize.rs::device_clip`, `renderer/scene_build/cache.rs`
    (`chunk_key` subtracts a device translation from a logical clip), `command/batch.rs::set_scale`.
  - Gate: un-ignore the test; it must pass at both ratios.

- [ ] 🐛 **A cached *non-draw* op is translated twice, the way the draw scissors were.**
  `ChunkCache::localized` shifts every op by the chunk's translation, but `CachedChunk::rebased` only
  re-translates draws: `BeginLayer`/`EndLayer`/`SurfaceDirect`/`Chain` keep the rect they were baked
  with. So their `region`/`content` replay at `absolute + t` for a chunk that has moved — a layer
  whose composite lands a chunk-translation away from its box. The draw half is fixed
  (`14a5a13a`'s follower); this half is the same defect, and it needs the ops to say which space
  they are in rather than for the caller to know.
  - Where: `cache/ops.rs::localized`, `cache/ops.rs::rebased`, `cache/translate.rs`.
  - Gate: a moving chunk that owns a layer; its composite must land on its own box, at both the bake
    position and one translation later.

### The orchestration audit (2026-12-17): what decides *whether* an op draws

The first audit followed the rects. This one followed the decisions: the erase set, the reuse set, the
ring budgets, the pass stack, and the glyph path. Six holes were found and closed in the same pass
(`14a5a13a`, `d445e2b2`, `0c5921b1`: the erase set was a strict subset of the reuse set; a composite
that was skipped was still retained; a layer whose pass never opened was still composited; a failed
`EndLayer` left the frame with no pass at all; a deferred frame left every cache it touched stamped;
the ring reservation never counted a layer's own bundle or its composite chain). What follows is what
that pass did not reach.

- [ ] 🐛 **The text-shadow blur samples the glyph atlas before the frame's only upload, and caches the
  empty result under a key that never changes.** `text_shadow/gpu/render.rs:121` submits its own encoder
  mid-emission; the frame's cells are still `PendingUpload` (`glyph/atlas/page.rs:242-248`) until
  `renderer/scene.rs:203`'s one `atlas.flush`, which runs *after* `rasterize_chunks`. So the coverage
  pass reads the page as it was before this frame, and on a fresh cell that is zero. The blurred texture
  is then stored under `run_identity(run, origin)` (`text_shadow/geometry.rs:49-53`) — and the only
  producer of `DrawGlyphs` passes `Point::ZERO` (`riode-elements/src/text/paint.rs:136`), so the key is
  constant for the life of the shaped run and the empty shadow replays forever. The cache's own doc
  comment ("a moving run changes its pen origin, so its key changes every frame") is false in this tree,
  which is what hid it; `text_shadow/gpu/tests.rs:91-94` flushes by hand before calling `render`, which
  is the same fact stated as a precondition.
  - Why: a text-shadow that never appears is indistinguishable from a shadow property that does nothing.
  - Where: `text_shadow/gpu/render.rs`, `renderer/scene.rs::flush_uploads` ordering, `text_shadow/cache.rs`.
  - Gate: a probe that emits a shadowed run onto a fresh atlas page and asserts a non-zero silhouette
    band, with no manual flush anywhere in the test.

- [ ] 🐛 **A glyph whose atlas cell cannot be placed is silently dropped from the run.** `command/text.rs:211`
  is `let Some((e, bl, bt)) = rastered else { continue; };`, so an `insert_from_coverage` that returns
  `None` removes one glyph from the op stream for that frame while its neighbours stay. `None` comes from
  `atlas.rs:198` when the newest page's shelf probe fails *after* a repack that freed nothing (every cell
  younger than `STALE_FRAMES`), i.e. a full 2048² re-upload per glyph and then a drop. The loss is
  glyph-shaped, not run-shaped, so it reads as flickering letters.
  - Why: the atlas's pressure behaviour and the frame's output are decided separately, and the only
    signal is a counter.
  - Where: `command/text.rs`, `glyph/atlas.rs`, `glyph/atlas/page/shelf.rs`.
  - Gate: a probe that fills all four pages with live cells and asserts every glyph of the run is emitted
    (a widened `phase` budget or a fifth page is a valid answer; a silent `continue` is not).

- [ ] 🐛 **A repack triggered by a later chunk invalidates the UVs already appended for an earlier one.**
  `scene_build/cache_chunk.rs:20-24` concedes it in a comment: a mid-emission `insert` can repack the
  newest page, which re-`entry_for`s every survivor onto a fresh shelf, and nothing rewrites the vertices
  baked before it. The chunk is not retained under the post-repack generation, so the *next* frame is
  right; this frame samples other glyphs' coverage.
  - Why: the batch is append-only and a page's coordinates are treated as stable within a frame.
  - Where: `renderer/scene_build/cache_chunk.rs`, `glyph/atlas/page/repack.rs`, `renderer/scene_build/rasterize.rs`.
  - Gate: two chunks on one page in one frame, the second's insert forced to repack; the first chunk's
    pixels must not change.

- [ ] 🐛 **A glyph-bearing chunk replayed at a translation keeps the sub-pixel phase it was baked at.**
  `cache.rs:70-79` drops the translation from the chunk key and `cache.rs:218-222` shifts the stored
  vertices by the live delta, while `command/text.rs:177-186` baked `qx/qy` and a residual `fx/fy` from
  the position at emit time. Coverage is only correct at the phase it was rasterised at, so a moved chunk
  is resampled at a fractional offset: soft while it moves, crisp again on the first frame something
  invalidates it. Bounded by the quantization (≤0.5 device px vertically, ≤0.125 horizontally), so it
  reads as shimmer rather than as a defect.
  - Where: `renderer/scene_build/cache.rs`, `command/text.rs`.
  - Gate: a label moved by a whole number of device pixels and by a half one must render the same.

- [ ] 🐛 **A uniform-ring miss draws the group with the previous draw's uniform block.** `surface.rs:125`'s
  `alloc_uniform_offset` returning `None` only means the `uniforms` field is `None`; the draw at `:200`
  still issues, with group 1 either left at whatever the last draw bound or never bound in this pass.
  `uniforms.rs:80-86` states the contract as "skip the draw", and the geo ring's miss does skip.
  - Why: the two rings have the same failure and two different recoveries.
  - Where: `material_runner/surface.rs`, `material_runner/effect.rs`.
  - Gate: a frame whose uniform blocks cross the ring; either every group is drawn with its own block or
    none is drawn, and the trace says which.

- [ ] 🐛 **`start_pass` silently retargets a split phase onto the frame target when a layer view is
  missing.** `chain_pass.rs:39-48` falls back to `&gpu.persistent_view` for `PassTarget::Real` when
  `layers.layer_view(..)` answers `None` — which the LRU can produce for a layer that is *open*, since
  `MAX_CACHED_LAYERS` evicts by `last_frame` without asking the stack (`layers/cache.rs:308-318`). The
  phase then draws the layer's ortho into the frame, and the layer's own composite lands a target that
  was never written.
  - Where: `scene_pass/chain_pass.rs`, `layers/cache.rs`.
  - Gate: a scene with more cached layers than the LRU holds, asserting the open stack is never evicted.

- [ ] 🐛 **`copy_backdrop` can skip the copy while the ledger books the capture as taken.**
  `layer_ops/backdrop.rs:132-133` returns early when `capture_window` clamps the extent to zero, and
  `:152-153` records `capture.captured(..)` regardless. A card dragged off the surface edge then samples
  a recycled snapshot slot or the boundary texels until it is far enough on screen for the copy to happen.
  - Where: `layer_ops/backdrop.rs`, `layer_ops/backdrop/window.rs`, `layer_ops/capture_share.rs`.
  - Gate: a card whose region rounds outside its parent for one frame; the next frame's pixels must not
    depend on it.

- [ ] 🐛 **The culling viewport is `config / scale`, and the damage masks are clipped to it.**
  `scene_build/rasterize.rs:30-35` divides the *surface* size by `density * render_scale`; the intended
  logical viewport is `target / scale` (`scene.rs:93-98` computes exactly that, with the comment "the
  frame target, in logical px"). At `render_scale = 2` the culling viewport is half the real one in each
  axis, so a chunk in the right half is skipped with `selected=false reason=viewport`, and `chunk_hits`
  clips both damage masks to the same short rect. Every probe runs at `RenderOptions::default()`, where
  `config == target` and the two expressions coincide, which is why it has never shown.
  - Where: `renderer/scene_build/rasterize.rs`, `renderer/scene/tiles.rs`.
  - Gate: a probe at `render_scale = 2` asserting a chunk in the far quadrant is selected.

- [ ] 🐛 **The base fill is unconditional while the replay is clipped, and the scale the two use is
  clamped in one place only.** `emit_damage_base` (`command/draw.rs:97-130`) fills each `repaint` rect
  whole, while a non-distance chunk is repainted only inside `chunk.bounds ∩ repaint_rect`
  (`scene_build/damage.rs:151-158`); a gap between two chunks' bounds is erased and never redrawn.
  Separately, `batch.set_scale` clamps to `[0.5, 4.0]` (`command/batch.rs:132-134`) while
  `emit_damage_base` and `device_clip` use the unclamped `self.scale`, so a `density 4 × render_scale 2`
  configuration fills and scissors in different units.
  - Where: `renderer/scene/frame_setup.rs`, `command/draw.rs`, `command/batch.rs`.
  - Gate: `FrameCoverage` extended to compare the fill set against the union of the replay clips, over
    the `scene_fuzz` corpus; plus one probe at a clamped scale.

- [ ] 🐛 **The ring budgets still cannot be exceeded safely, only noticed.** `alloc_ortho`,
  `alloc_src_rect`, `alloc_uniform_offset` and `alloc_geo_offset` all answer
  `None`/`RingFull` and the callers skip the draw — now without breaking the frame (`reopen_parent`,
  `OpenLayer::opened`), but still with a lost card. The ortho ring is 1023 slots and one glass card
  spends two to four, so this needs a large scene; the fix is to grow the ring between frames instead of
  skipping inside one.
  - Where: `renderer/buffers/uniforms.rs`, `renderer/buffers/grow.rs`, `renderer/scene/ring_capacity.rs`.
  - Gate: a probe that renders a frame long past every ring's capacity and compares it with the same
    scene rendered clear.

- [?] 🧭 **Latent traps in the same path, each real in code and unreachable by today's corpus.** A shape
  pass that declares `Needs::backdrop` grows the capture rect but not its chain depth
  (`spec.rs::backdrop_sigma` never asks `paint.shape`, while `sampling_insets` does). `LayerPaint::invalidation()`
  (`layer_paint.rs:219`) leaves the mask out, where `reads_backdrop()` and `sampling_insets()` include it.
  `partition.rs:67`'s `content_splits` closes a group for a `Needs::content` pass in the surface phase,
  whose module never declares `content_tex`. `assembly.rs:50-61` declares the accumulated binding at
  group 2 for every composite group, while group 0's layout has two groups. And the capture's device
  extent is `Ceil`-ed before it becomes the uv divisor (`mod.rs:68`), a sub-pixel skew at a declared
  parent resolution.

- [?] 🧭 **`payload.local`, `dist` and `normal` mean different things per phase.** In `surface`,
  `local` is element-relative and `dist` is the box SDF (`prelude.rs:194-202`); in `composite`,
  `local` is *target*-relative and `dist` is 0 (`:313-318`). No shipped pass reads any of them, so
  nothing is wrong today — but a body moved from one phase to the other silently changes what its
  distances mean, which is the class of bug this audit is about.

## What the new source changes about the shape of the work

- [?] 🧭 **One parameterised stage, or four ports?** Reverified 2026-12-16 with `liquid/glassen` in hand:
  the four glass sources here are four *shaders* ported one-to-one, each with its own WGSL in
  `synthesis/wgpu/`, and `riode-primitives`' own glass is a fifth. glassen shows the shape that scales —
  Rust owns geometry, motion and appearance; the host supplies a scene tap, a base tap and a clock; one
  shader takes 7 geometry `float4`s and 4 appearance `float4`s (`PORTING.md` is the contract). The
  question this item asks is whether the glass stage becomes that: one family, parameterised by a
  documented slot block, with the platform differences expressed as slot values rather than as
  separate stages.
  - Why: the pass budget is the argument (a pass is ~10 µs and the frame is pass-bound), and so is
    correctness — five stages means five copies of the capture addressing, and the same one had to be
    fixed twice (glass.md N4, `capture_uv` in the two RN ports). One stage fixes it once.
  - Where: `riode-primitives`' glass stage and its props (the slot block), the composite's `tap` /
    `baseTap` / capture metadata; `synthesis/comparison.md` is the input, and every port in
    `synthesis/wgpu/` is a fixture for the equivalence probe until the ports are retired.
  - Gate: the parameterised stage reproduces each port's lab frame within a stated tolerance before any
    port is deleted, and the census' pass count for a glass card does not grow.
  - Unverified on purpose: this is a design call, and the four ports are the specification it must match.
  - **Reverified 2026-12-17:** the hypothesis has an existence proof on disk. `liquid/glassen` is one
    shader behind five optics, with Rust owning geometry, motion and appearance and the host supplying
    a scene tap, a base tap and a clock; its `PORTING.md` *is* the slot contract this item proposes
    (7 geometry and 4 appearance `vec4`s, `tap`/`baseTap`). The lab now renders it beside the four
    ports (`labs/glassen.rs`), so the equivalence probe this item asks for has both arms available.
    What is still unanswered is the retirement question, not the feasibility one.
## The rewrites the graph unblocks

- [ ] ⚡ **`dead` — a capture nothing samples should not pay for its copy.** The chain depth is now the deepest
  per-phase read (`capture_mips`, `layer_ops/spec.rs:260`, pinned by `the_level_a_read_names_is_the_one_the_chain_is_sized_with`
  and `the_chain_reaches_the_level_an_underlay_read_names`), so no level is built below a read; what is left is the snapshot itself, copied and given level 0 even when `levels_live` reports `read: None`.
  - Why: a capture whose every phase states a sigma of zero still costs a copy plus one level, and the census
    can already name it — the executor never asks.
  - Where: `renderer/graph/{liveness,plan}.rs`, `layer_ops/snapshot.rs`, `layers/ensure.rs`,
    `layer_ops/spec/{level,lod_tests}.rs`.
  - Gate: no capture whose `LevelLive.read` is `None` is declared or copied on the workload fixture, frame pixel-identical.

- [ ] ⚡ **`region` — required input region per node, and the damage that follows.** The one rewrite with a
  number that moves a frame: `required_input(output_region)` / `affected_output(input_region)`, and the
  repaint unit. The footprint rule is stated and already applied as a *widening* rule inside the chunk-level
  rebuild; the narrowing half is missing.
  - Why: it is the last lever on executing fewer things. Panel-idle costs 5461 µs where elements-idle
    costs 641 for the same nothing, and reference mode ("damage narrowed nothing") is 8732 µs there.
  - Where: `renderer/scene_build/damage.rs`, `pipeline/damage.rs` (`DamagePlan::compute`),
    `renderer/graph/node.rs` (`Read`/`Write` regions). Gate: R1's checker (`FrameCoverage`) green in debug,
    `a_complete_damage_region_matches_a_full_redraw` (`tests/frame_verify.rs`), `reference_optimized_equivalence` green, `draw_count` unchanged.
  - Needs: the unmeasured question this has been gated on since the reversal — does avoiding a repaint
    buy anything measurable at 1024x760 on this GPU? Answer it before narrowing.

## Memory

- [ ] ⚡ **II.4.1 — the packing allocator.** `Census::packed_bytes` walks each transient's live span, hands
  each allocation the first free bin of its `CAPTURE_CLASS` size class and sums the bins, so
  `bytes − packed_bytes` is the number an allocator must beat. Nothing aliases: the pools are one per role,
  each keyed on an exact extent (16 content slots, 8 capture shapes, a scratch pair per depth). The
  size-class table is the prerequisite, and it exists.
  - Why: the last unspent memory claim, and genuinely small — after the region-sized capture fix the
    whole transient budget is a few MB, a 300x200 card's snapshot 0.78 MiB rather than 6.2 — which is
    exactly why it is last.
  - Where: `renderer/graph/{alias,resource}.rs` (`Role`, `ResourceSpec::bytes`), `layers/ensure.rs`.
  - Gate: the allocator's peak equals `peak_bytes` on the workload fixture, `capture_probe` still holds
    its radius, and a steady frame rebuilds zero slots.

## Passes are the cost

- [ ] ⚡ **A restored layer should not need a render pass.** `restore_retained_composite` opens one per
  restored layer to put back a copy that draws nothing.
  - Why: panel-idle spends 12 restore passes and 12 layer opens restoring unchanged pixels; layer open plus
    composite was 6.9 ms of a 10.7 ms panel frame while the chain and the copy are 0.43 ms and 0.04 ms.
  - Where: `scene_pass/layer_ops/end.rs`; the census already counts the pass (`encode_census`).
  - Gate: passes/frame on the panel-idle arm drop one per restored layer, `retained_composite` and
    `retained_nested` green.

- [ ] ⚡ **II.24.1 — parallel command encoding of independent layer islands.** One `CommandEncoder` per
  independent island, recorded concurrently, all submitted in one `queue.submit` in dependency order —
  wgpu has no secondary buffers, so this is the supported equivalent.
  - Why: the only item here that attacks the measured 2.5 ms. A card's capture plus chain is a closed island
    once its inputs are ready, but the op stream interleaves content and composite passes, so "independent
    island" is not yet a query the code can ask.
  - Where: `renderer/scene.rs` (`encode_scene`), `scene_pass/mod.rs` (`ScenePassExecutor`), the graph's
    edges as the constraint set.
  - Gate: `workload_baseline`'s encode+submit at N threads against one, `frame_verify` green throughout.

- [ ] ⚡ **The chunk is still the selection unit.** `repaint_clips` replays a chunk under `chunk ∩ damage`,
  and the executor skips a leaf draw whose padded `op_bounds` miss their scissor (`culled_draws`) and a
  whole layer pair whose box misses its clip (`culled_layers`) — but the chunk is replayed whole, and
  once per clip, even when one of its layers is skipped.
  - Why: it bounds how far both skip rules reach; a panel is one chunk, so damage can select all of it.
  - Where: `command/batch/plan.rs` (`op_bounds`, merging), `scene_pass/mod.rs` (`culled`), the compile
    pass's chunk selection.
  - Gate: a partial frame that skips a layer also stops replaying the ops that layer owned —
    `repaint_layers` plus a draw count on a chunk holding two cards.

- [ ] ⚡ **Two cheap non-pass wins in the vertex path.** (a) *Indexed quads*: six full vertices per
  rect/glyph/image quad (`RectVertex` 24 B, `GlyphVertex` 32 B) and no index buffer anywhere; four
  vertices plus six `u16` indices is a third of the vertex traffic at the same draw and pass counts, and
  because `write_dirty_bytes` diffs and re-uploads changed spans, both the upload and its scan shrink
  proportionally. (b) *A downsampled text-shadow blur*: `shaders/text_shadow.wgsl`'s `fs_filter` is an
  O(radius) separable loop (up to 64 taps per axis at `half_width` 32) and the spread dilate is the same
  O(r) with `max`.
  - Why: the frame-time win is modest, since the encode is pass-dominated — but paired taps are free and
    the dirty-region saving is proportional, and the shadow loop is the one remaining O(radius) work in
    the tree.
  - Where: `pipeline/vertex.rs`, `renderer/upload.rs`, `shaders/text_shadow.wgsl`, `text_shadow/`. Gate:
    vertex tests green with `write_dirty_bytes`' counts down by the expected ratio; paired taps
    pixel-identical; the downsample threshold set by an equality probe (quality is the developer's call).

- [ ] 🐛⚡ **wgpu 30, the three rows still open.** The upgrade is in. Left: (a)
  `Device::generate_allocator_report`, the driver's own per-heap counts — the second source that makes the alias peak provable; (b) the naga gates still
  validate against `naga::valid::Capabilities::all()` (`composition/test_support.rs:133`,
  `primitives/downsample/mod.rs:59`), so a shader can pass tests and fail pipeline creation on the
  device — derive capabilities from the granted features; (c) `Features::CLEAR_TEXTURE`, which clears a
  subresource with no pass at all, against one pass per opened layer today.
  - Why: (b) is a hole in the gate every item here trusts; (a) and (c) are a second opinion on memory and on
    a pass count.
  - Where: `context.rs` (device request, granted-feature log), `pipeline/create.rs`, the test-support
    sites. Gate: a feature-dependent module must now fail validation; the allocator report totals at least
    our own layer-slot bytes for a known scene; (c) lands with a pass delta and an equality probe, or not.

- [ ] 🐛⚡ **wgpu 31, the bump.** 31.0.0 shipped 2026-12-04; the engine pins `wgpu = "30"`, and this is
  a major bump, not a lockfile edit. Read both changelogs whole, then work the rows that touch this tree:
  `Queue::submit` returns `Option<SubmissionIndex>` (four shipped sites drop it, plus a test),
  `wgpu::Rect` is public and its rect lists must be non-empty and inside the surface, `BufferUsages`
  splits into WebGPU and WGPU halves where one round-trips through a `u32`, and the `parking_lot` feature
  is gone (never named here — the row is only that it cannot come back). `VertexState::buffers` is
  already `&[Option<…>]` here, so unbinding costs nothing.
  - Why: a day now, a rewrite of the pass code after the next two findings land.
  - Where: `Cargo.toml`, `context.rs`, `pipeline/create.rs`, `renderer/`.
  - Gate: `cargo build -p riode-engine-wgpu --all-targets`; the engine's probes green at 31.

## Sampling and node shapes still missing

- [ ] ⚡ **A coarse capture cannot be rendered small.** `LayerPaint::resolution` is honoured for a node's own
  layer (up to 8×, refused with the reason in the trace for a composite chain, a backdrop reader and a
  layer holding another layer), but the *capture* space is still one texel per device pixel, so a broad
  frost cannot render its backdrop small.
  - Why: the one remaining resolution asymmetry — the node that wants the saving reads a capture.
  - Where: `layer_ops/spec.rs` (`layer_target`, `capture_target`), `layer_ops/backdrop/window.rs`,
    `composition/sampling.rs`.
  - Gate: a half-resolution frost whose radius and seam position match the 1:1 arm, with
    `a_coarse_capture_reaches_the_same_radius_in_fewer_levels` extended to the composite path.

- [ ] 🧱 **A filter should be a node.** The level kernel belongs to `primitives/downsample` (its WGSL and its
  tap spacing; the engine keeps the schedule), but a node that materialises and declares a resolution, a
  footprint and a boundary behaviour cannot yet *be* a blur, a box, a Kawase chain or a dilation —
  `NodeKind` is only `Raster`, `Copy`, `Downsample`.
  - Why: a second kernel is a change to the engine's schedule rather than a new implementation of a contract.
  - Where / Gate: `renderer/graph/node.rs`, `primitives/downsample`; a box kernel added as a primitive
    alone, no engine diff, with an equality probe against the Gaussian at one level.

- [ ] 🧱 **A mask that reads a sibling's rendered output.** `Mask` is an ordered list of `MaskStage`s
  multiplied into the node's alpha, placed in one phase, `hash_mask` in the composition signature.
  Missing is the one notion the section named — a node reading another node's *version*.
  - Why: a mask reads geometry today, so there is nothing to version; a sibling's pixels need the
    accumulated-slot machinery and a version edge in the IR, not inferred from a lifetime.
  - Where / Gate: `foundation/mask.rs`, `composition.rs` (`hash_mask`), the scene pass's accumulated slots.
    Two tiles whose masks read each other's output share no composition, and the edge shows in the dump.

## Under load

- [ ] ⚡ **The governor has no controller.** Everything it needs exists — damage-driven redraw, `Mailbox`
  preferred, `compute_jit_wake` leading the deadline by an EMA, `render_scale` plumbed end to end, an
  area-weighted box resample at fractional ratio, `avg_compute` fed every frame — and every knob is static:
  `render_scale` comes from `RIODE_RENDER_SCALE` once, at startup.
  - Why: a scene that overruns has no reaction. The rungs, in order: (1) effect LOD — a large blur, shadow
    chain or the pyramid updating at half rate or reduced chain depth while interactive layers keep full
    rate; (2) render scale, stepping 1.0 → 0.85 → 0.7 after N overrunning frames and recovering after M
    clean ones; (3) predicted present-time animation sampling, feeding `last_present + interval` into
    `animation_steps` instead of wall clock; (4) the policy ordering all three with a minimum dwell per
    rung, so a boundary scene does not oscillate.
  - Where / Gate: `app/runner/pacing.rs`, `app/runner/mod.rs` (`avg_compute`), `context.rs`
    (`render_scale`), `scheduler.clock.animation_steps`. `workload_baseline` with an artificially low budget
    pins frame time by stepping with the dwell respected; a scale-1.0 frame is pixel-identical to today's;
    the amortized effect's pass count halves while its region reads unchanged (the developer judges); each
    change appears in the trace; the animation clock advances one interval per frame, never into the past.

## The Hyprland stage stack

## Entry points a view cannot reach

- [ ] 🧭 **`input.reveal(&ref)`.** `InputController::reveal(&ElementRef, &[ScrollHandle])` exists and is
  documented — policy is the controller's (8 px band, one scroller per frame, instant under reduced
  motion, cancelled by the next wheel) — but nothing calls it, nothing gates it, and a view holds
  neither the `ElementRef` nor the scrollers enclosing its row.
  - Why: an entry point without a caller is a feature nobody can use; the closure where a click target and
    an enclosing viewport meet is the remaining work.
  - Where: `crates/ui/riode-input/src/{controller,reveal}.rs`.
  - Gate: a probe revealing a row from a synthetic click lands it at the offset a Tab reveal reaches,
    with the reduced-motion arm instant.

  ```rust
  // before — nothing: a click handler holds the row's `use_ref()` or the viewport's handle,
  // never both, so it reveals through the nearest one and owns band, pacing and cancel
  let row = use_ref();
  if let Some(rect) = row.rect() { list.reveal(rect, 8.0, true); }

  // after — the row and the views that enclose it reach the controller (`use_input()`) together
  input.reveal(&row, &[list, outer]);
  ```

## Instruments

- [ ] 📊 **`capture_probe` fails at the widest sigma.** `the_pyramid_blurs_by_a_gaussian_width` holds a 5 %
  tolerance and delivers 8.33 / 16.46 / 33.83 for 8 / 16 / 32 — re-measured 2026-12-17, when sigma 32
  read 86.7 px against an expected 82.0, i.e. **5.7 % high against a 5 % tolerance**. The level mapping
  is honest at 8 and 16 and over-blurs by ~1.8 px at 32, which is what the item is for: it is the probe
  standing between the effect model and "a pass states a radius and gets it".
  - Where / Gate: `examples/liquid_glass_lab/tests/capture_probe.rs` and the derived `CAPTURE_SIGMA` in
    `primitives/foundation/composition/capture.rs`; all four sigmas inside tolerance, with the derivation
    and the probe agreeing at 32 rather than the tolerance loosened.

- [ ] 📊 **A whole run can report no GPU spans at all.** The per-phase timestamps are a two-slot ping-pong of
  mapped buffers read opportunistically, so `gpu marked passes / frame  -` is a real observation — and an
  absent span must never be read as "the GPU was free". Every number in the last measured table is
  CPU-side for that reason, which makes this a condition on the load-adaptation rows.
  - Where / Gate: `renderer/gpu_time.rs`, `RendererCounters::gpu_ns`, `riode-bench`'s `frame.gpu_*_ns`; a
    run reports spans for every phase or reports why it did not, and the bench row says which.

## Deferred, with the reason they are not items

- [!] ⚡ **Instancing**: a card frame is 17 draws against 17 passes, a 24-card frame 13.55 against 13.12, so
  one draw per pass leaves it nothing to merge; the ceiling is also the uniform ABI, since `ElementGeo` is
  a dynamic-offset bind referenced by name in every primitive's WGSL.
- [!] ⚡ **Bindless page lanes**: eight distinct images collapse 8 draws to 1 and a glass frame reports zero;
  seven draws against ~29-50 µs of effect draws is under a percent, for two features, a raised limit and a
  fallback that contradict `Limits::downlevel_defaults()`. `texture_blocked` stays wired.
- [!] ⚡ **The backdrop chain as one compute pass**: refused by wgpu, not by taste — `blur_lod` needs the
  chain in one texture, and a compute pass may not read and write one texture, tracked whole rather than
  per mip, so the only validating shape trades render passes for copies.
- [!] 🧱 **`Node::Compute` and precompiled shaders**: no kernel here has a reason, and precompiled modules are
  incompatible with a composer that generates each module per composition at run time.
- [!] ⚡ **A persistent mapped uniform ring**: the gate was a per-draw cost worth a ring, and the counter
  reads zero (`bind groups created / frame 0`, `texture_blocked 0`) on a frame whose effect draws are
  ~29 µs.

## Decisions that bind

- No item lands without its probe in `cargo test`, and none is "landed" because it compiles: a number
  without an equality test is how an optimizer becomes a rendering bug.
- R2: no optimization before an instrument that fails when it is wrong — the damage reversal is the
  instance (right rule, wrong unit, on by default, saving never measured).
- R4: damage is coarse work avoidance, never a correctness precondition; the capture box comes from the
  passes' declared reach, not from the damage rect.
- A lower layer may not assume the upper layer's approximation is exact. The classes are stale source, torn
  sampling, accumulation, footprint/grid mismatch and wrong-level sampling; only footprint has a checker
  (`FrameCoverage`).
- Fusion and retention are orthogonal: fusion changes what a rebuild costs, retention decides whether there
  is one, and retention is keyed on the layer, not on its group count.
- Sharing is keyed on pixels and on the slot that holds them, never on depth or parameters: `depth` is a
  place in the stack, the slot is the thing that holds pixels.
- `cse` is a guard, not a saving: the healthy `Census.cse` is zero, and a pair means the sharing rules did
  not converge before the node was recorded.
- Diagnostics never answer `0` for "unknown" — absent features and unsupported adapters answer
  `None`/`Unsupported`, because a zero is indistinguishable from "fast".
- A declaration is data (reach, sigma, parameters) and is load-bearing once R1 is checkable, which is why
  the ports' declarations are a correctness item rather than hygiene.
- Reference mode must disable retention, the chunk cache, pool reuse and non-native resolution, or a probe
  compares two optimized paths and calls it equality.
