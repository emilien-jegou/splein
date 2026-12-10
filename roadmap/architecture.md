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


- [?] ⚡ **Uber-shader / precompiled material pipelines** — a material pipeline is created on the compile thread at first use of a pass combination, and the frame that misses it is not presented. WGSL is still composed per pass, at that moment.
  - Why: first-use pipeline creation is a frame hitch, and string-composed shaders forbid a precompiled variant set.
  - Where: `crates/engines/riode-engine-wgpu/src/material_pipeline.rs`, `pipeline/`.
  - Gate: a steady-state run of every demo creates no pipeline after warmup (`gpu_memory_report` / pipeline counters flat).
  - Needs: one number first — `system.startup_renderer_pipelines_ns` against `system.process_start_to_first_render_ns`
    on the startup scenario. A hitch that is 3 ms of a 40 ms start is worth precompiling; 0.3 ms of 40 ms is not.
    Then the paint-ABI extraction below; do not attempt it first.
  - **Measured 2026-12-14** (`tests/material_cost.rs`): the two halves of "first use is expensive" are three
    orders of magnitude apart, and the item's premise is the expensive one. Composing a chain into WGSL costs
    **15.7 / 38.4 / 82.3 µs** for 1 / 3 / 6 passes (10.1–12.7 KB of WGSL, ~15 µs of prelude plus ~13 µs per
    pass). Compiling the pipeline costs **13.0 / 14.7 ms** per signature — first frame minus second frame of
    `encode+submit` on one drawn surface, with `compose_cpu_ns` inside it at 32 / 55 µs, i.e. composition is a
    rounding error in the 13 ms. So: **pipeline creation ≈ 300–350× the cost of the chain it compiles**, and
    optimising composition buys nothing worth an item while the creation hitch stands. Debug build on a software
    rasterizer, so 13 ms is not a target GPU's number; the *ratio* is structural, one side being a string build
    and the other a shader compile plus driver work.
  - **Scaling, verified** (three runs each, same test): 1 signature 13.7–14.7 ms, 2 signatures 22.4–28.3 ms, 4
    signatures 48.1–52.1 ms — i.e. **~11–13 ms marginal per signature**, linear rather than one-time (an earlier
    single reading of 68 ms at 2 signatures was a cold-build outlier and is not cited). Composition inside those
    arms was 31–40 µs for the first signature and 143–154 µs for four.
  - **What that number is and is not.** It is a debug build on a *software* rasterizer, where each pipeline means
    naga → SPIR-V → lavapipe's LLVM JIT; ~12 ms per pipeline is that toolchain, not the engine and not a GPU
    driver, where a graphics pipeline is typically ~0.1–2 ms. So the shape ("cost is per signature, paid at first
    use") transfers and the absolute does not: 20–30 distinct signatures on screen is 2–60 ms on real hardware,
    once, and nothing on later runs because the disk pipeline cache covers them. A number from
    `system.startup_renderer_pipelines_ns` on the target GPU is what sizes the item; this harness cannot.
  - Both are cached, which sets the shape of the prize: composition is cached per `(phase, signature)`
    in-process, a pipeline in-process *and* across runs by the disk cache. The hitch therefore scales with the
    number of distinct material signatures an app cold-starts with, not with frames or with the number of nodes
    on screen — twenty nodes usually share a handful of signatures.
  - **Asked and answered: can each stage be compiled independently and still chained?** Yes, and it already
    exists — one pipeline per stage, chained by ping-ponging through intermediate targets, is exactly
    `Fusion::OnePerPass`, the reference partition this cache already implements. What it costs is a render pass
    and a target per stage instead of one fused draw, which is the cost the whole composition machinery exists to
    buy back; the reference arm is measurably the slower arm for that reason. So the choice is not "independent
    compilation, or composition" — it is "pay per-pass overhead on every frame, forever, to avoid a compile at
    first use", and for a UI whose steady state is the same handful of chains, that is the wrong side of the
    trade. The middle ground is what the decision below takes: keep fusion, compile the *signatures the app
    actually uses* before they are needed.
  - **The disk cache is a partial mitigation, not the fix** (measured, `tests/material_cost.rs`): with a
    `PipelineCache::At` directory, a cold process's first frame costs 26.3 ms and its second 0.64 ms; a process
    started from the 140 KB seed the first one wrote costs **16.0 ms** on its first frame — ~40 % off, still an
    order of magnitude above a hit. So `wgpu` does replay some of it, and most of the compile is not in the part
    it replays. Note the variance: the same cold arm measured 13.7 ms and 26.3 ms in two runs of one binary, so
    read the ratios here, not the milliseconds.
  - **And the cheap prewarm does not work.** Composing and creating the frame's materials just before its encode,
    rather than during it, moves the cost inside the same frame and saves nothing — the only way to keep it off
    the frame is another thread. Recorded because it is the obvious idea and it is a no-op.
  - **Decision (2026-12-14, revised): warm it on a worker and skip that frame's present. Do not precompile, do not
    double-buffer the scene.** The saving is in moving ~13 ms per signature off the frame, and that is available
    without touching the paint ABI: compose and `create_render_pipeline` on a worker, keyed by the signature the
    cache already computes. Full precompilation (a build-time variant set) would reach the same saving and take the
    chain extension door with it — `Pass::body()` returns WGSL linked at runtime, and a precompiled set cannot
    link arbitrary text, so a third-party primitive would have to register at build time instead of shipping a
    shader. That is a DSL-level loss for a renderer-level win.
  - **The worker's head start is the *present*, not a second scene.** An earlier draft of this item said the worker
    needs the next frame's scene before the current one encodes, i.e. a double-buffered snapshot, and costed that at
    one vsync of input latency on *every* frame. That price is not owed: `app/runner/frame_flow.rs::present_one`
    already skips a present and leaves the last pixels up — it does exactly that for a frame whose passes panicked,
    because the persistent canvas still holds the previous frame. So a frame whose materials are not resident
    presents nothing, the canvas keeps the pixels already on screen, and the compile lands on a worker meanwhile.
    The frame stays cheap instead of growing 13 ms; the changed UI appears one vsync later.
  - Latency is not worse, which is the part worth stating plainly: a 13 ms compile inside a 16.6 ms budget misses the
    vsync anyway, so the stalled frame's pixels also appear at the *next* vsync. The deferral pays the latency the
    stall already pays, and keeps everything else at cadence instead of hitching. Above 60 Hz the stall cannot be
    paid at all (13 ms > an 8.3 ms budget) and the deferral is the only option left.
  - **The miss site is the discovery, so nothing has to walk the scene.** An earlier draft put the discovery behind a
    `Backend` hook that enumerated a scene's paint chunks — but enumerating materials means reproducing the batch
    planner's walk (`batch/plan`) to reach the `(paint, phase, group, fusion)` tuples `draw_surface` needs, which is a
    second implementation of the frame's planning, kept in step by hand. The miss is already known exactly where it
    happens: `MaterialPipelineCache::get_or_create` on a signature it does not hold, with the composed WGSL, the
    uniform size and the capture/accumulated/replace flags in the spec it was handed.
  - What it needs, in order: `get_or_create` (and `get_or_create_effect`) answer `Option<Rc<..>>` — `None` meaning
    "not ready, do not draw this group"; on a miss it composes (µs), hands a job to a compile thread, records the
    signature in an in-flight set so a second frame cannot enqueue it twice, and returns `None`; the draw that gets
    `None` returns early, which already happens on other refusals. The cache drains its result channel at the top of
    each encode: a landed job becomes a `MaterialPipelineEntry` (the renderer builds the bind groups, it has the ring
    buffers) and the next `get_or_create` for that signature is a hit.
  - The frame then has to say it painted nothing, which is the one new vocabulary: `present` answers
    `PresentOutcome::Presented(PresentReport) | Deferred` instead of `PresentReport`. `Deferred` is not an error —
    the encode was dropped before submit, so the canvas texture still holds the frame the display shows — and
    `present_one` handles it beside the panic clause: bank the frame's damage back into `pending_damage` (a full
    window: the aborted encode may have left partial pixels in the canvas texture, so the next frame repaints all of
    it), set the engine's `present_deferred` flag, and let `drive_frame` fold that flag into `wants_redraw` so the
    loop comes straight back. Two impls change: `riode-engine-wgpu` and `riode-platform-wayland`.
  - Why not an error: `BackendError::Gpu` incidents are filed and shown in the console; a deferred frame is the
    system working, and filing it as a GPU fault would make every warmup frame look like a failure. Why not a
    defaulted trait method: a `materials_ready(&Scene)` on `Backend` whose only implementation is `true` would be a
    seam with one answer, and the answer it keeps would be dead code.
  - The `Rc` the cache hands out stays on the renderer's thread: the compile thread returns a `Send + Sync` bundle
    (render pipeline plus the bind group layouts it was built against) through a channel, and the renderer stitches
    the bind groups in — so the cache is still thread-confined and the "jank-free delivery of `Rc`" obstacle the
    first draft named disappears with it.
  - Which frames are exposed: only those using a signature that is neither resident nor already in flight, and only
    once per signature per process (the disk cache covers later runs). A hover that introduces a new material shows
    the old highlight one vsync longer; a steady-state app never enters the path.
  - Gate, restated for this shape: after warmup no frame answers `Deferred`, and the frames that do during warmup cost
    no more than a scene-compile frame instead of 13–50 ms; the pipeline counters stay flat as they do today.
  - **Landed 2026-12-14, in `[?]` for the owner's run.** What the code does now: `MaterialPipelineCache` holds a
    `Prewarm` (one compile thread, started in `renderer/init.rs` with the device) and a `ready` map; each encode
    drains it, and `get_or_create`/`get_or_create_effect` answer `Option` — resident, just-landed (bind groups built
    on this thread, `create/material.rs::material_entry`), in flight (return `None`, set `deferred`), or dispatched
    now. A `None` makes the draw return early; `encode_scene` then drops the encoder **unsubmitted** and answers
    `Encoded::Deferred`, so the swapchain image is acquired and released without a `present`. The backend answers
    `PresentOutcome::Deferred`, `present_one` calls `Engine::defer_present()` (whole viewport re-banked, flag set) and
    `drive_frame` folds the flag into `wants_redraw`. `may_defer` is `present_view.is_some()`: an offscreen render
    has no previous frame to leave up, so it compiles inline and its counters stay exact — which is what keeps every
    engine test meaningful.
  - **The steady-state half is pinned headlessly now (2026-12-16).** `tests/material_steady_state.rs` turns the
    encode census on and counts `RendererCounters::compositions` — the moment a paint shape compiles, which is where
    the hitch was — across five frames: the first build of a 3-pass signature compiles, the next two compile nothing,
    a 6-pass signature compiles once of its own, and going back to the first signature still compiles nothing. So the
    "counters stay flat after warmup" half of the gate is a run, not an eye. It lives beside `material_cost.rs` and
    not in it because the census is a global flag and the tests next door are timings.
  - What still clears the `[?]`: a run of the demos, watching that a first material shows one vsync later and nothing
    else changes — the *presenting* half, which is the deferral itself and which no offscreen render reaches
    (`may_defer` is `present_view.is_some()`).
  - Two things the implementation learned that the plan did not have: the compile thread must be **joined**, not
    detached — a detached one holds a device handle and the process tore the device down under it (SIGSEGV after 109
    green tests), so `Prewarm::drop` closes the channel and waits; and the effect chain needs its `replace` flag in
    the request, not just in the key, because the effect map is keyed by signature alone.

## Paint contract, identity, and owners

- [!] 🧱 **Content ids for shareable payloads** — the address-keyed caches are sound, and there is still no `ContentId` type anywhere in `crates/`; what is missing is the thing a content id would buy, not the thing it fixes.
  - Closed 2026-12-12: the gate's first half is met at every site. `image.rs` keys on `Arc::as_ptr(&image.data)` and holds `_source`; `glyph/raster.rs` keys on the font's bytes and `retain_font`s them; the text motion tracker keys on the run and now holds it (`command/batch.rs::TextMotion`); `batch/plan/key.rs`'s `paint_key` never outlives its paint, and says so. Content hashing already covers chunk keys (`cache.rs:59-62`), material keys (`material_pipeline.rs:30,76`) and glyph keys (`glyph/glyph_cache.rs:139`).
  - Why deferred: every remaining pointer key is a within-session identity *whose payload the key holder retains*, so nothing can be served wrongly today. A `ContentId` is only worth its hashing cost once something wants to share a cache across processes, persist it, or lower chunks on a worker pool — the threading item above is the trigger.
  - Where: `crates/engines/riode-engine-wgpu/src/{image.rs,glyph/raster.rs,command/batch.rs}`, `crates/core/riode-core/src/pipeline/compile/`.
  - Gate, when un-deferred: no cache key contains a raw address; the type exists and every key uses it.

- [ ] 🧱 [adversarial/A17] **Retention limits are memory budgets, not object counts** — *the chunk
      cache is done 2026-12-10; the layer pool is the same defect one storey up and stays open.*
  - Why: bytes are what the device runs out of. Ten thousand tiny chunks and one 4K layer are the same
    number to a count and nothing like the same number to a GPU.
  - What landed: `ChunkCache`'s `MAX_CHUNKS = 512` is now `MAX_CHUNK_BYTES = 16 MiB` with a
    one-entry floor, evicting least-recently-used by bytes. Each entry knows its own weight
    (`CachedChunk::retained_bytes`, stack bytes of the vertex arrays and ops it uniquely owns) and the
    cache keeps a running total, so eviction reads one number. Measured on the fixture
    (`cache/tests.rs`): a chunk of 4 800 glyph vertices is 153 600 B and a small card's is 192 B, so
    the old cap was anywhere from 98 KB to **78 MB** depending on the scene. The probe inserts the
    same 2 000 chunks in both arms — under the count cap both stopped at 512; now all 2 000 small
    ones fit and the large ones stop at 109 — and it was proved by restoring the count cap and
    watching it read 512 instead of 2 000.
  - What is left, and why it is not the same edit: `renderer/layers/cache.rs` still caps
    `MAX_CACHED_LAYERS = 64` **entries**, and a cached layer is a texture whose size is the layer's
    extent at its declared resolution — 64 viewport-sized layers is hundreds of megabytes. The pool
    already *reports* bytes (`layers/retained.rs::retained_bytes`, summed into `GpuMemoryReport`), so
    the numbers exist; what it lacks is an eviction that consults them, which means the cache has to
    ask the slab what a slot weighs before choosing a victim. That is a change to booking order, not
    a constant, and it is the half this item still owes.
  - The atlas needs nothing: its pages are a fixed 2048² R8Unorm (4 MB) so a cap of four pages *is* a
    byte budget of 16 MB — the count is exact only because the objects are uniform. If a page size
    ever becomes variable, that reasoning goes with it.
  - Gate: each pool reports and bounds bytes; a probe fills one with large objects and one with small
    ones and asserts the budget, not the count, is what stops it. Met for the chunk cache; the layer
    pool needs the same probe once its eviction can see a size.
  - Source: `adversarial.md` A17. Priority 1.

## Module tree and function structure

- [!] 🧱 **Close core's module tree — dropped (owner's call, 2026-12-07).** `riode-core/src/lib.rs` keeps its `pub mod` root (16 today; `riode-elements` 13, `riode-primitives` 4).
  - Why dropped: the sweep is 33 modules and 285 importing files, and it buys nothing while nothing outside the workspace depends on this tree — a `pub mod` nobody consumes costs no bug, and the enumerated re-export surface (`audit.md` H4) can arrive when a second consumer exists to check the list against. The two changes that *were* worth making landed: `event` and `pipeline` are already crate-private, and the `imports` sweep covers `layout` and `pipeline` (38 blocks).
  - Kept as a decision record, not as work: do not start the `pub mod` → `mod` flip on its own, and do not make the tree crate-private to satisfy `unreachable_pub` before there is a consumer whose imports would prove the curated list right.
- [!] 🧱 **Finish the boundary guardrails in CI** — (a) and (c) landed as `riode-lint` rules, (d) is gone with the module-tree decision, and (b) waits on a tool the workspace does not vendor.
  - (a) landed before this pass: the module-import rule (`crates/riode-lint/src/policy.rs:145,201`, documented `docs/riode-lint.md`, run by `cargo lint` from `.githooks/pre-commit`), with `module-import`, `mod-imports` and `internal-path` as its three findings.
  - (c) landed 2026-12-07 as the `backend-vocabulary` rule (`crates/riode-lint/src/neutrals.rs`): the policy file names the neutral modules (`foundation`, `scene`, `layout`) and a code line there naming `wgpu`, `swapchain`, `bind_group`, `pipeline_layout` or `shader` is a policy finding. The word list is the deliberate part — `uniform`, `binding`, `device` and `dpr` have honest second lives and a rule that named them would be muted; `wgsl` joins the list when the paint-ABI item below takes `Pass::wgsl` out of core, because until then the rule would report that leak. Comments are not code. It reports nothing today: the contract holds, which is the state the check exists to keep.
  - (d) is moot: the module tree stays open (see the dropped item above), so there is no `pub mod` → `mod` review to gate.
  - Why (b) is deferred: a public-API snapshot needs `cargo public-api` or a rustdoc JSON diff, and neither is vendored here. The gate would be a tool dependency this tree does not have, for a surface that `riode-lint`'s re-export rules and `audit.md` H4 already enumerate by hand. Reopen when a published crate makes a silent widening an external break.
- [!] 🧱 **`shadow`'s remaining `crate::` paths** — `primitives/shadow/types.rs` still reaches `crate::foundation::{uniform, FalloffCurve, LightEnvironment}`, and the `imports` sweep stopped there on purpose: none of the three is in the façade's `foundation` surface, so there is no non-`crate::` spelling to move to.
  - Why deferred: rewriting those three lines is only possible after deciding whether a shadow's uniform staging belongs in the public `foundation` at all — a public-API decision, not a tidy-up.
  - Where: `crates/core/riode-primitives/src/primitives/shadow/types.rs:4-6`, `crates/core/riode-core/src/foundation/uniform.rs`.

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
