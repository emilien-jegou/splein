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

- [ ] ⚡ **Retained stacking tree** — `build_stacking_tree` still walks the whole tree every compiled frame, allocating a `StackingContext` per z-child (`SmallVec<Box<…>>`) and cloning `InheritedClips` per node.
  - Why: O(N) walk plus allocations on every non-idle frame is the largest CPU term that does not scale down with what changed; a 1-pixel cursor blink pays for the whole tree.
  - Where: `crates/core/riode-core/src/pipeline/compile/stacking.rs:67-159` (`build_stacking_tree`),
    driven from `pipeline/compile/mod.rs:98`.
  - Gate: the `stacking` entry in `frame_profile` stops scaling with total node count — a 10k-node animated demo reports the same pass time as a 100-node one.
  - Needs: one number first. `frame.compile_ns` (and the `stacking` span) are recorded by `riode-bench` but by no
    headless path, so the share of a frame this pass owns is unmeasured; measure it before building the retention.
    The 12-card overlay workload puts *all* renderer-side lowering at 200 µs, which is the scale to expect. The
    `Engine` split is done, so the other prerequisite is met.
- [ ] ⚡ **GPU-side chunk placement** — a translate-only move already keeps its chunk (the base translation is
  normalized out of the key, `cache.rs:104-107`, and replay rebases the ops in `cache/translate.rs`), but the
  vertices are still shifted one at a time in `CachedChunk::append` and re-uploaded whole, and any scale or
  rotation misses the key and re-lowers the command stream into new vertices.
  - Measured 2026-12-12 (`workload_baseline`, 12 cards, 1024×600), and the measurement is why this is now the
    first ⚡ item rather than a deferred one: a frame in which **nothing changed** still lowers two chunks and
    uploads 128 bytes — 139 µs + 37 µs of a 882 µs frame, ~20% of it — because the repaint region forces those
    chunks to be drawn again. One element moving adds a further 61 µs of lowering and 41 µs of upload. None of
    that content changed. The prize is "never re-lower a chunk whose content did not change", and it is the
    fixed cost, not the marginal one.
  - Why: the GPU never sees a retained, movable chunk; every animated position change, and every damage-driven
    redraw of unchanged content, pays a full re-lower plus a vertex upload.
  - Where: `crates/engines/riode-engine-wgpu/src/command/sink.rs` (`device_tx` applied per op), `renderer/scene_build/rasterize.rs`, the chunk key in `cache.rs`, the vertex shaders under `src/shaders/`.
  - Gate: on an idle frame of `workload_baseline` (and a translate-only frame of `examples/motion_reorder`), 0 fresh chunks and 0 vertex uploads while the pixels still move.
  - Needs: a decided key contract — content hash + clip + scale stay in the key, placement becomes a per-chunk uniform.
- [ ] ⚡ **Worker pool for chunk lowering, glyph raster, and hashing** — the frame is single-threaded: the threads core spawns serve other work (`reactive/task/pool.rs` for user tasks, `app/telemetry.rs`, the hot-reload builder), and no pass of `runtime/frame.rs` runs off the caller's thread.
  - Measured 2026-12-12: the reachable surface is scene_build 139–200 µs plus upload 37–78 µs per frame against an
    882 µs–3.35 ms frame, so a pool is worth ~100–190 µs there. Real, but it is the *second* order of business
    behind chunk retention above, which removes the re-lowering outright instead of splitting it four ways.
  - Why: idle cores sit unused while large frames lengthen; it also blocks any UI/raster split.
  - Where: `crates/core/riode-core/src/runtime/frame.rs` (the pass sequence), `crates/engines/riode-engine-wgpu/src/glyph/raster.rs`, `renderer/scene_build/rasterize.rs`.
  - Gate: CPU frame time for the `demo3` mixed workload drops with core count, and no shared mutability is introduced into `TreeArena` (see `audit.md` H1/C1 — the arena must be read-only during parallel work).
  - Needs: double-buffered scene snapshot; per-worker caches keyed by content id (see the `ContentId` row), not by pointer.
- [ ] ⚡ **Uber-shader / precompiled material pipelines** — a material pipeline is still created on first use of a pass combination, and WGSL is composed per pass at that moment.
  - Why: first-use pipeline creation is a frame hitch, and string-composed shaders forbid a precompiled variant set.
  - Where: `crates/engines/riode-engine-wgpu/src/material_pipeline.rs`, `pipeline/`.
  - Gate: a steady-state run of every demo creates no pipeline after warmup (`gpu_memory_report` / pipeline counters flat).
  - Needs: one number first — `system.startup_renderer_pipelines_ns` against `system.process_start_to_first_render_ns`
    on the startup scenario. A hitch that is 3 ms of a 40 ms start is worth precompiling; 0.3 ms of 40 ms is not.
    Then the paint-ABI extraction below; do not attempt it first.
- [ ] ⚡ **(optional) full-repaint frames rendered directly to the swapchain** — skip the persistent-canvas round trip when a frame repaints everything.
  - Why: one full-screen blit per fully-invalidated frame is pure bandwidth.
  - Where: `crates/engines/riode-engine-wgpu/src/renderer/present.rs`, `renderer/scene.rs`.
  - Gate: identical pixels to the persistent path on a forced full repaint, measured as one blit less per frame.
  - Needs: two numbers first — the toggle's start-to-first-pixel (`system.process_start_to_first_render_ns`) and
    the full-frame blit's cost from the GPU timestamp queries. One 1024×600 blit is ~2.5 MB of bandwidth; if that
    is microseconds on the target GPU, this item is the same 3×-on-1 µs shape as the two above and goes too.
    Also: a decision that the persistent canvas is not the only target the damage model serves.

## Paint contract, identity, and owners

- [ ] 🧱 **Extract the paint ABI out of core** — `Pass` still carries `fn wgsl() -> &'static str`, `uniform_size()` and `write_uniforms()` in core, and the engine composes shaders by string substitution. This is the research's one Critical leak and the last thing keeping a second backend honest.
  - Why: core owns a shader dialect and a uniform layout, so "backend-neutral" is a claim about the dependency graph, not about the types; it also gates precompiled pipelines and any non-wgpu rasterizer.
  - Where: `crates/core/riode-core/src/foundation/pass.rs:165-167` (the three declarations, 31 hits tree-wide), impls in `foundation/solid.rs:63-71`, `foundation/chain.rs:189-195`, `dsl/presence.rs:262-274`, and the rest of `foundation/`; substitution lives in `crates/engines/riode-engine-wgpu/src/material_pipeline.rs`.
  - Gate: `grep -rn "wgsl\|uniform_size\|write_uniforms" crates/core/riode-core/src` returns nothing, and a `PaintStage` (CPU params) plus a `WgpuStageCodegen` adapter reproduce every demo's pixels.
  - Needs: single source of truth for `ElementGeo` and uniform sizes *before* the move, or the sizes drift between the two halves.
- [!] 🧱 **Content ids for shareable payloads** — the address-keyed caches are sound, and there is still no `ContentId` type anywhere in `crates/`; what is missing is the thing a content id would buy, not the thing it fixes.
  - Closed 2026-12-12: the gate's first half is met at every site. `image.rs` keys on `Arc::as_ptr(&image.data)` and holds `_source`; `glyph/raster.rs` keys on the font's bytes and `retain_font`s them; the text motion tracker keys on the run and now holds it (`command/batch.rs::TextMotion`); `batch/plan/key.rs`'s `paint_key` never outlives its paint, and says so. Content hashing already covers chunk keys (`cache.rs:59-62`), material keys (`material_pipeline.rs:30,76`) and glyph keys (`glyph/glyph_cache.rs:139`).
  - Why deferred: every remaining pointer key is a within-session identity *whose payload the key holder retains*, so nothing can be served wrongly today. A `ContentId` is only worth its hashing cost once something wants to share a cache across processes, persist it, or lower chunks on a worker pool — the threading item above is the trigger.
  - Where: `crates/engines/riode-engine-wgpu/src/{image.rs,glyph/raster.rs,command/batch.rs}`, `crates/core/riode-core/src/pipeline/compile/`.
  - Gate, when un-deferred: no cache key contains a raw address; the type exists and every key uses it.
- [ ] 🧱 **Damage primitive and its policy out of `foundation`** — `DamageRegion` still lives in `foundation/geometry.rs` with `MAX_RECTS = 4` and the scroll/age reasoning that used to accompany it, while `scene/tiles.rs` + `scene/chunk_index.rs` carry the newer tile path.
  - Why: the repaint unit is a backend policy wearing geometry's clothes; two representations of "what is dirty" invite the union cap back into decisions that should consult the tile mask.
  - Where: `foundation/geometry.rs:282-360`, `crates/core/riode-core/src/pipeline/damage.rs`, `scene/tiles.rs`.
  - Gate: a decided answer — either `DamageRegion` is the swapchain damage hint only (documented as such, no policy fields) or the tile mask replaces it; either way `foundation` holds no repaint strategy.
- [ ] 🧱 **Explicit metrics sink instead of process globals** — the dials are a value now; the counters are still process-global.
  - Landed: the nine `RIODE_*` `OnceLock`s are one `RenderOptions` value read once by the host (`options.rs:1,18,127-136`, constructed at `riode-platform-wayland/src/runner.rs:194`).
  - Why: process-global totals cannot be attributed to one renderer, are wrong under multiple windows or tests, and are contention points once raster work is threaded.
  - Where: `crates/engines/riode-engine-wgpu/src/report.rs:93,96,99` (`PROCESS_GPU_BYTES`/`PROCESS_TEXTURES`/`PROCESS_BUFFERS`), `context.rs:85` (`static INSTANCE_LOCK`), plus two unattributed counters at `glyph/analytic.rs:682` and `renderer/encode_census.rs:139`.
  - Gate: two renderers in one process report independent totals; a probe can install a sink.
- [ ] 🧱 **Overlay contract: tagged overlay chunks** — overlays still arrive as appended raw chunks truncated by `overlay_base` at the start of the next frame, so an extension's overlay bypasses chunk cache, damage and lifecycle.
  - Producers, verified: `riode-devtools/src/inspector.rs:175` and the two example HUDs (`examples/common/stats.rs:157`, `examples/common/fps.rs:177`), all through `app/extension.rs:72` and `app/painter.rs:26` (`OverlayPainter::record`). `riode-facade` contains no overlay producer.
  - Where: `runtime/engine.rs:47-50` (`overlay_base`, set at `:869`; `begin_overlay` truncates at `:293-296`).
  - Gate: an overlay is a first-class chunk with a cache key and a damage contribution, authored through one API — one API already exists, so the gate is the tagging, not the entry point.

## Module tree and function structure

- [ ] 🧱 **Close core's module tree** — `riode-core/src/lib.rs` still declares 18 `pub mod` at the crate root while the engine already sits at `mod` + a curated `pub use` list.
  - Why: the mechanical half of the boundary work; compile-enforced, behavior-free, and it is what makes the enumerated re-exports in `audit.md` H4 possible.
  - Where: `crates/core/riode-core/src/lib.rs:3-22`, then `crates/core/riode-elements/src/lib.rs` (13 `pub mod`), `crates/core/riode-primitives/src/lib.rs:13-17` (4).
  - Gate: `unreachable_pub` clean for the three crates; examples and bench compile against the facades only.
  - Needs: narrow visibility *before* closing the tree — re-export what external code actually uses, then flip `pub mod` → `mod`.
- [ ] 🧱 **SLAP: a size signal on the pass functions** — the eleven functions named across the earlier sweeps are decomposed (`compile_stacking_context`, `rasterize_chunks`, `emit_text`, `WgpuContext::init_target` among them); what was never built is the thing that would have caught them.
  - Why: clippy's `too-many-lines` sits at 100 and nobody reads it, so the population regrows silently — a sweep of `runtime`, `app`, `renderer`, `pipeline` and `command` measures 26 bodies over 80 lines today (`scheduler::apply_node_binding` 143, `compile_node_hierarchy` 159, `pipeline::damage::compute` 122, `layer_ops::execute_begin_layer` 120, `frame::run_frame_passes` 174 — the pass sequence itself, and the reason to measure *before* splitting it).
  - Where: the gate wants to live in `riode-project-lint` beside the responsibility and arity rules (`crates/riode-lint/src/`), not in clippy: the allowlist has to name parsers, dispatchers and generated arms, which a threshold cannot.
  - Gate: a soft finding listing bodies over ~80 lines in those folders, allowlist-driven and warning-only, so a new 120-line pass shows up in the `cargo lint` summary rather than in a bisect six months later.
- [ ] 🧱 **Finish the boundary guardrails in CI** — guardrail (a) landed as `riode-lint`'s import rules; three are missing.
  - Landed: the module-import rule (`crates/riode-lint/src/policy.rs:145,201`, documented `docs/riode-lint.md` and run by `cargo lint` from `.githooks/pre-commit`), with `module-import`, `mod-imports` and `internal-path` as its three findings.
  - Why: without the rest the tree re-leaks as soon as the next convenience accessor lands.
  - Where: `Cargo.toml:126-132` (lints), `riode-project-lint.ron`, `.githooks/`, `scripts/`, `crates/riode-lint/src/`.
  - Gate: (a) an import-rule check failing on a non-`mod.rs` file whose `use crate::` path leaves its own module; (b) a public-API snapshot (`cargo public-api` or rustdoc JSON diff); (c) a grep review of `wgsl|uniform|binding|dpr|swapchain|device` in `foundation`/`scene`/`layout`; (d) a modules-tree review when a new `pub mod` appears.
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
- Do not introduce `imports` modules before closing the module tree, and do not make everything `pub(crate)` before adding the facade re-exports that external integrations need.
