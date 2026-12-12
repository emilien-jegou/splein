# architecture.md — structural work left in the frame pipeline, its boundaries, and the module tree

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

What remains of `architectural-research.md` (Parts I–III). Most of that document's roadmap has
landed since it was written and is dropped here: direct `after_children` overlays, root-layer
change tracking, damage-driven bounds commit, region-sized layer targets and composites, the tile
damage mask with a chunk spatial index, one emission per chunk per frame under a scissor stream,
dirty-range uploads, the multi-page glyph atlas, the retained-layer raster cache, one staged write
per frame for material rings, `mod imports` in 36 modules, and the engine's `mod` + curated `pub use`
surface. What is left is the work those wins were blocked on, plus the two leaks that still gate a
second backend. Domain-isolation findings keep their IDs in `audit.md`; defensive gates are in
`audit-defensive.md`.

## Frame pipeline

- [!] **(b) a paint window for a translated node** — the last piece of the chunk-placement item, deferred on a
  measurement. The item asked for "never re-lower a chunk whose content did not change": (a) landed
  (`a0dd5936` — every chunk emits clip-free and `clip_op` narrows layer pairs too), and what was left was giving
  an animated translate-only subtree its own paint window so a viewport-sized root chunk stops re-lowering for a
  20 px marker.
  - Measured 2026-12-14 on `workload_baseline` (idle, 12 cards, 1024×600), mirroring the split in the harness
    (`RIODE_BENCH_MARKER_CHUNK=1` in `tests/workload/chunks.rs`: the marker's stream built once, its move carried
    by `abs_origin`, so both chunks are replays): chunk-cache misses 1.00 → 0.00 and hits 3.00 → 6.00, and
    `scene_build` does not move — 42.6–48.1 µs unsplit against 38.6–43.3 µs split, i.e. noise. The property is
    reachable; it just is not worth anything on this workload, because the root chunk's re-lower is two quads.
  - The first read of this mirror was a **regression**, and that read was a harness artifact: its chunks minted a
    fresh paint chain per frame, which `hash_commands` names by allocation address, so a rebuilt-equal chunk could
    never hit (`cache.rs`, `hash_chain`). Replaying the stream instead is what a chunk boundary actually produces.
  - Its cost is not noise: a node with its own window is a stacking context, so it paints above a *later* flow
    sibling where it paints in tree order today — a visible reorder for a translated element that overlaps one.
    The rule needs one clause (`places_itself()`) in `LayoutNode::owns_paint_window`, which now exists so the four
    walks that read it cannot disagree.
  - Re-open for a chunk whose *command count* is large, not whose area is: that is where a re-lower costs more than
    the selection work the extra chunk adds. `workload_baseline`'s root chunk is two solid quads and cannot show it.

- [!] ⚡ **Worker pool for chunk lowering, glyph raster, and hashing** — the frame is single-threaded: the threads core spawns serve other work (`reactive/task/pool.rs` for user tasks, `app/telemetry.rs`, the hot-reload builder), and no pass of `runtime/frame.rs` runs off the caller's thread.
  - Measured 2026-12-12: the reachable surface is scene_build 139–200 µs plus upload 37–78 µs per frame against an
    882 µs–3.35 ms frame, so a pool is worth ~100–190 µs there. Real, but it is the *second* order of business
    behind chunk retention above, which removes the re-lowering outright instead of splitting it four ways.
  - Why: idle cores sit unused while large frames lengthen; it also blocks any UI/raster split.
  - Where: `crates/core/riode-core/src/runtime/frame.rs` (the pass sequence), `crates/engines/riode-engine-wgpu/src/glyph/raster.rs`, `renderer/scene_build/rasterize.rs`.
  - Gate: CPU frame time for the `demo3` mixed workload drops with core count, and no shared mutability is introduced into `TreeArena` (see `audit.md` H1/C1 — the arena must be read-only during parallel work).
  - Needs: per-worker caches keyed by content id (see the `ContentId` row), not by pointer. Not a scene snapshot: the
    snapshot was only ever the *material worker's* head start, and that item now gets one from the present instead
    (see it below). Lowering that appends chunks parallelises by writing per-worker ranges and splicing them in
    order on the caller's thread, not by compiling a second scene.
  - **Re-measured 2026-12-14**, same harness and same arm names as the 2026-12-12 numbers above: `scene_build`
    38.5 µs idle / 85.6 µs hover, `upload` 43.8 / 90.5, `encode+submit` 668 / 3 164, renderer total
    ~750 / 3 341 µs. So the surface a pool could split is **82 µs idle and 124–176 µs hover**, down from the
    176–278 µs the item was written with — the chunk-placement work that landed since removed most of the idle
    `scene_build` (139 → 38.5) a pool would have divided.
  - What that is as a *share* cannot be settled here, and the direction is the opposite of the absolutes:
    16 of the hover frame's 17 passes are wgpu overhead in a debug build (~170 µs each, the figure
    `status.md` records from the single-empty-pass probe), so 3 164 µs of `encode+submit` is an artifact. Strip
    it and the frame is a few hundred µs, where 124–176 µs is a third to a half of it — the pool's value goes
    **up** in a release build on a workload this harness cannot measure. Its first act is therefore a release
    run of `workload_baseline`, not a snapshot; the double-buffered scene and the content-id caches are the
    price once that number exists.  - **Deferred 2026-12-15, judged without the release number.** Two facts decide it, and neither is
    the missing measurement. First, the surface shrank by 60 % under the item's feet: the
    chunk-placement work landed and took idle `scene_build` from 139 to 38.5 µs, so what a pool
    would divide is 82 µs idle / 124–176 µs hover — of a frame whose release total is a few hundred
    µs, and of a frame whose *largest* cost (`encode+submit`) is wgpu's and not splittable at all.
    Second, it is mutually blocked with `ContentId` above: a per-worker chunk cache cannot be shared
    unless its key is a content id, and the hash is still `Arc::as_ptr` — so the pool's prerequisite
    is an item whose own trigger is the pool. Breaking that circle needs a number that says the pair
    is worth the two of them, and this harness cannot produce it: 16 of the hover frame's 17 passes
    are ~170 µs of debug-profile wgpu overhead each, which buries the CPU split it would measure.
  - The honest split, if it is ever reopened: glyph raster and hashing parallelise behind nothing
    (an atlas staging area per worker, a content hash over a stream already built), while lowering
    needs the per-worker ranges spliced in paint order plus the caches above. Do the two easy ones
    first if a real workload shows the CPU half; do not start from the frame loop.
  - Re-open when `scene_build` + `upload` on a *release* build of `workload_baseline` exceeds ~300 µs,
    which is the threshold at which a third of it is worth two cores and a cache redesign.


## Paint contract, identity, and owners

**A17 is fixed 2026-12-10.** Both retention stores bound bytes rather than object counts.
`ChunkCache`'s `MAX_CHUNKS = 512` became `MAX_CHUNK_BYTES = 16 MiB` with a one-entry floor
(`cache/weight.rs`, `CachedChunk::retained_bytes`), and `LayerPool`'s content cache — the same defect
one storey up, where a cached layer is a texture at the layer's own extent — gained
`MAX_CACHED_LAYER_BYTES = 64 MiB` beside the entry count, which stays as the hard stop for a page of
tiny layers. Its eviction rule lives in `over_budget`, a function over (key, weight, last frame)
rather than over entries that own a `wgpu::Texture`, so the policy is exercised without a device:
sixty-four cards fit both ceilings, forty viewports stop at the bytes with fewer than sixty-four kept
and in least-recently-shown order. `CachedLayer::bytes` is the one weight the budget reads and
`gpu_memory_report` books. The atlas needs nothing — its pages are a fixed 2048² `R8Unorm`, so four
pages *is* a byte budget of 16 MB, and that reasoning leaves with the fixed page size.

This section's floor is the content-id deferral below, which is the trigger the worker-pool item
above is waiting on.

- [!] 🧱 **Content ids for shareable payloads** — the address-keyed caches are sound, and there is still no `ContentId` type anywhere in `crates/`; what is missing is the thing a content id would buy, not the thing it fixes.
  - Closed 2026-12-12: the gate's first half is met at every site. `image.rs` keys on `Arc::as_ptr(&image.data)` and holds `_source`; `glyph/raster.rs` keys on the font's bytes and `retain_font`s them; the text motion tracker keys on the run and now holds it (`command/batch.rs::TextMotion`); `batch/plan/key.rs`'s `paint_key` never outlives its paint, and says so. Content hashing already covers chunk keys (`cache.rs:59-62`), material keys (`material_pipeline.rs:30,76`) and glyph keys (`glyph/glyph_cache.rs:139`).
  - Why deferred: every remaining pointer key is a within-session identity *whose payload the key holder retains*, so nothing can be served wrongly today. A `ContentId` is only worth its hashing cost once something wants to share a cache across processes, persist it, or lower chunks on a worker pool — the threading item above is the trigger.
  - Where: `crates/engines/riode-engine-wgpu/src/{image.rs,glyph/raster.rs,command/batch.rs}`, `crates/core/riode-core/src/pipeline/compile/`.
  - Gate, when un-deferred: no cache key contains a raw address; the type exists and every key uses it.

## Module tree and function structure

- [!] 🧱 **Finish the boundary guardrails in CI** — (a) and (c) landed as `riode-lint` rules, (d) is gone with the module-tree decision, and (b) waits on a tool the workspace does not vendor.
  - (a) landed before this pass: the module-import rule (`crates/lint/riode-lint/src/policy.rs:145,201`, documented `docs/riode-lint.md`, run by `cargo lint` from `.githooks/pre-commit`), with `module-import`, `mod-imports` and `internal-path` as its three findings.
  - (c) landed 2026-12-07 as the `backend-vocabulary` rule (`crates/lint/riode-lint/src/neutrals.rs`): the policy file names the neutral modules (`foundation`, `scene`, `layout`) and a code line there naming `wgpu`, `swapchain`, `bind_group`, `pipeline_layout` or `shader` is a policy finding. The word list is the deliberate part — `uniform`, `binding`, `device` and `dpr` have honest second lives and a rule that named them would be muted; `wgsl` joins the list when the paint-ABI item below takes `Pass::wgsl` out of core, because until then the rule would report that leak. Comments are not code. It reports nothing today: the contract holds, which is the state the check exists to keep.
  - (d) is moot: the module tree stays open (see the dropped item above), so there is no `pub mod` → `mod` review to gate.
  - Why (b) is deferred: a public-API snapshot needs `cargo public-api` or a rustdoc JSON diff, and neither is vendored here. The gate would be a tool dependency this tree does not have, for a surface that `riode-lint`'s re-export rules and `audit.md` H4 already enumerate by hand. Reopen when a published crate makes a silent widening an external break.
- [!] 🧱 **`shadow`'s remaining `crate::` paths** — `primitives/shadow/types.rs` still reaches `crate::foundation::{uniform, FalloffCurve, LightEnvironment}`, and the `imports` sweep stopped there on purpose: none of the three is in the façade's `foundation` surface, so there is no non-`crate::` spelling to move to.
  - Why deferred: rewriting those three lines is only possible after deciding whether a shadow's uniform staging belongs in the public `foundation` at all — a public-API decision, not a tidy-up.
  - Where: `crates/primitives/src/primitives/shadow/types.rs:4-6`, `crates/core/riode-core/src/foundation/uniform.rs`.

## Measurement (the gate for everything above)

- **An optimisation is weighed against the frame it actually runs in, in µs, and the wins are summed.** Two
  corrections the 2026-12-12 pass had to make on itself: the 60 Hz cap (16.6 ms) is not the budget — an overlay
  animates continuously while it is drawn, and a responsive engine aims well under the cap, so a 100 µs win is
  11% of an 882 µs frame, not 0.6% of the cap; and *fixed* per-frame cost outranks marginal cost, which is how
  the same measurement that first deferred two items promoted one of them (an idle frame that lowers unchanged
  content). A large multiplier on a small quantity is only dismissible when the quantity is small *and* the
  change is invasive; cheap local wins are taken on their µs.
- **A debug-profile census is not a budget for the submit path.** Measured 2026-12-14 with a scratch probe on the
  headless GPU: one command buffer holding *one empty render pass* costs 97.6 µs to `finish` and 72.9 µs to
  `submit` in the debug profile, before any content exists. `workload_baseline`'s 351 µs of `encoder finish` is
  three passes at ~127 µs each, i.e. the same per-pass cost — so a census that reads "the submit path is 64 % of an
  idle frame" is measuring wgpu's debug build and the software rasterizer, not the engine. Our own CPU on an idle
  frame is `scene_build` 37 µs + `upload` 35 µs + layer/composite passes 23 µs ≈ 95 µs. Read the submit-path
  lines as *shares between one engine and another*, never as absolute headroom, and profile a release build on a
  real GPU before designing anything around them.
- Counters before/after, per frame: chunks (fresh vs replayed), layers opened, root-layer clears, render passes, draw calls, pipeline switches, scissor changes, bytes uploaded, atlas repacks, material pipelines created, damage rects and damaged area / window area, emitted vertices per damaged pixel.
- Probes already in the tree: `frame_profile`, `frame_trace`, `RIODE_VERIFY_FRAMES`, `PlanCensus`, `gpu_memory_report`, GPU timestamp queries. Add only what a decision needs.
- Demos to profile: `motion_reorder` (transform motion + layers), `motion_accordion` (layout motion + layers), `scroll_demo` (scroll blit fast path), `liquid_glass` (backdrop), `demo3` (mixed/text).
- Visual correctness is a human verdict, never a test or a capture: no harness output counts as proof, and no test may lock in unvalidated visuals.

## Decisions that bind

- Zero-GPU contract: core depends on no rasterizer; backends arrive through `AppConfig::backend_factory` and consume only the `scene` display list. Enforced by Cargo — do not weaken it for a convenience accessor.
- Painter's order inside a stacking context; explicit layers only when the paint chain reads beyond itself or the author asks for isolation. `after_children` now stays in-pass when no child isolates (`pipeline/compile/hierarchy.rs::layer_decision`) — keep that rule when adding GPU placement.
- Content-hash equality implies identical device-space output for a given scale and clip. This is the cache contract; nothing may be added to a key that does not change pixels, and nothing removed that does.
- The persistent canvas never retains pixels that no longer match the tree: any "leave it alone" must be driven by a recorded change or removal, never by a heuristic.
- Glyph UV validity is tied to atlas generation; every retained raster or layer cache is keyed by generation so a repack invalidates it.
- Scroll blits only when the device delta is integral (`renderer/scroll.rs` rounds the delta) — otherwise repaint.
- No wholesale Ganesh/Impeller port: adopt a mechanism when Riode needs it, as a policy computed in compile or in a backend, never as a value on a paint type.
- Rejected: SDF/MSDF as a default text representation — both inspected upstream renderers keep mature raster masks for ordinary text, and Riode's analytic coverage path is the reference (see `architecture-text.md`).
- Rejected: `SceneStack`/`snap` moved to the backend for purity's sake — they are documented shared protocols.
- The module tree stays open (see the dropped item above): `pub mod` at core's root is the boundary of last resort, so a new module is reachable without a policy edit. What guards the boundary instead is `riode-lint`'s import rules — a pass reaches its crate-level imports through `mod imports`, never through `crate::` from inside a folder.

## Decisions that bind

- **The persistent canvas stays the only target** *(owner's call on the item that asked for a
  direct-to-swapchain path, 2026-12-14)*. A fully-repainted frame could skip the round trip and save
  one full-screen blit — ~2.5 MB at 1024×600 — at the price of a second presentation path with its
  own pixel-equality burden, on exactly the frames that are already the expensive ones. The damage
  model is built on a persistent canvas (shifts, retained layers, incremental repair); a second
  target is a second correctness surface for a bandwidth win nobody has measured. Reopens only with
  a number showing the blit is a material share of a repaint frame.
