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
  - Needs: nothing for (a), which landed; what is left is (b)'s paint-order clause (`places_itself()`, owner's call)
    and, if placement is ever to leave the vertex data, the per-chunk uniform.
  - Landed the same day, because the measurement pointed somewhere else: the idle frame's cost was not the two
    misses but the **tile index rebuilt per frame** — ~100 µs of that 133 µs `scene_build` for 25 chunks — so the
    index is now retained across frames (`renderer/scene_build/selection.rs`, and as of the follow-up below it is
    patched rather than rebuilt when a chunk moves) and its buckets are a dense grid over the viewport instead of a
    map keyed by tile (`scene/chunk_index.rs`). Idle `scene_build` went 133.1 µs → 37.8 µs and stopped scaling with
    chunk count (1 card: 37.4 µs, 12 cards: 37.8 µs); the hover arm went 182 µs → 145–170 µs. What the item still
    owns is the two misses below, now ~25 µs of an idle `scene_build` rather than the headline.
  - Re-measured 2026-12-14 through the headless `workload_baseline` (12 cards, 1024×600, `RIODE_BENCH_HOVER=idle`):
    2 chunk-cache misses and 1 hit on a frame where nothing changed, `scene_build` 137.7 µs of a 882 µs frame,
    `upload` 38.2 µs, 5 draws. `RIODE_TRACE_FRAME=1` says which two: chunk 0 is the **root chunk** (1024×600) and
    it is `fresh=true` — the moving marker lives inside it, so an 8 px marker re-lowers a full-screen chunk every
    frame; chunk 1 is a card whose content did not change and which is selected by damage only. So the item is two
    things, and the second is cheaper than the first: (a) a damage-selected chunk with unchanged content must
    replay, not re-lower — the clip-free key already exists, and what defeats it is that a layer-bearing chunk bakes
    its clear/composite bounds into the op stream; (b) the root chunk must stop containing everything that moves,
    which is a chunk-boundary decision in the compile pass (an animated translate-only subtree as its own chunk),
    not a placement uniform. (a) alone turns one of the two misses into a hit; (b) is what makes the root chunk
    stop paying for a marker.
  - Measured 2026-12-14 by trying (b) alone, and it was a **regression as things stood**: with the marker in a
    chunk of its own (the harness mirroring what the split would produce), the idle arm's `scene_build` went
    37.8 µs → 103.9 µs. Two reasons: (i) the retained selection index was keyed on the **ordered chunk bounds**, so a
    chunk that moves every frame invalidated it every frame — ~66 µs of rebuild; (ii) the damage-selected chunk's
    `repaint_clip` is part of the chunk key, so a mover missed even when its content was identical — that is (a).
    (i) is now fixed and no longer part of the item: `TileChunkIndex::update` patches the entries whose span moved
    instead of rebuilding, so the same shape costs 48.5 µs instead of 103.9 and a still frame is one comparison per
    chunk. What that leaves is the split's own residue — 48.5 against 37.8 for the unsplit scene, i.e. an extra
    chunk's selection work — and a cache count of 2 hits + 2 misses rather than the 0 misses the split is for.
  - Tried 2026-12-14: taking `repaint_clip` out of the chunk key, which is (a) in its cheapest form. It works on the
    numbers — the idle arm's misses go 2 → 1 and its hits 1 → 2, because the card that nobody edited stops missing
    on a damage rect that moved — and it is **wrong**: the emitted op stream bakes the scissor
    (`Op::BeginLayer::scissor`, `Op::Glyphs::scissor`, …), the layer cull reads that baked rect at replay time, and
    `a_card_outside_the_damaged_clip_is_not_drawn` fails the moment the clip stops being identity. Worse, the
    reversal: a stream cached under a narrow scissor and replayed under a wide one would drop layers that should
    paint. The reading at the time was "so (a) is the scissor leaving the op stream"; the landing below corrected
    it — the scissor has to leave the *key*, not the stream, because replay narrows it and the cull can read the
    replayed rect.
  - **Landed 2026-12-14 (`a0dd5936`): (a) is done, and it was never the scissor leaving the op stream.** The reason
    layer-bearing chunks took a per-clip route did not hold: a layer's `region`, `content`, clear quad and composite
    bounds are device-space facts about the box, not about the damage, and `clip_op` was already narrowing every
    other op kind at replay — layer pairs simply were not in its list. Every chunk now emits clip-free under a
    clip-free key, and `clip_op` narrows `BeginLayer`'s scissor too (that field is the layer *cull*, which the
    executor binds as `scissor: _`; capture stays unscissored, so a retained composite is reusable across clips).
    `clip_op` also became one rule over `&mut op` instead of seven field-by-field restatements.
    Measured on `workload_baseline` (debug + software rasterizer: deltas, not absolutes), three runs per arm:
    idle arm hits 1.00 → 3.00 and misses 2.00 → 1.00, `scene_build` 44.3–46.8 → 38.3–42.5 µs; hover arm hits
    4.80 → 8.85 and misses 4.20 → 3.00, `scene_build` 86.8–87.5 → 82.4–86.2 µs. The gate is
    `repaint_layers::a_damage_only_frame_replays_a_layer_chunk_instead_of_re_lowering_it`, which fails on the
    previous code with "an unchanged chunk was re-lowered under a repaint clip" (misses 1 vs 0). The idle arm's
    remaining miss is the **root chunk**, whose content includes the moving marker — that is (b), and (b) alone.
  - (b) also carries a paint-order consequence that needs the owner's eye before it ships: a node given its own
    window is a stacking context, so it paints after the parent's own stream — i.e. above a *later* flow sibling,
    where today it paints in tree order. Every existing window (clip, absolute) already has that property, and an
    isolating parent is the escape hatch, but a translated element that overlaps a following sibling would visibly
    move in front of it. The rule to add is one clause — a node placed by a pure translation, `places_itself()` —
    and the predicate it belongs in, `LayoutNode::owns_paint_window`, now exists so the four walks that read it
    cannot disagree.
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

- [!] 🧱 **Content ids for shareable payloads** — the address-keyed caches are sound, and there is still no `ContentId` type anywhere in `crates/`; what is missing is the thing a content id would buy, not the thing it fixes.
  - Closed 2026-12-12: the gate's first half is met at every site. `image.rs` keys on `Arc::as_ptr(&image.data)` and holds `_source`; `glyph/raster.rs` keys on the font's bytes and `retain_font`s them; the text motion tracker keys on the run and now holds it (`command/batch.rs::TextMotion`); `batch/plan/key.rs`'s `paint_key` never outlives its paint, and says so. Content hashing already covers chunk keys (`cache.rs:59-62`), material keys (`material_pipeline.rs:30,76`) and glyph keys (`glyph/glyph_cache.rs:139`).
  - Why deferred: every remaining pointer key is a within-session identity *whose payload the key holder retains*, so nothing can be served wrongly today. A `ContentId` is only worth its hashing cost once something wants to share a cache across processes, persist it, or lower chunks on a worker pool — the threading item above is the trigger.
  - Where: `crates/engines/riode-engine-wgpu/src/{image.rs,glyph/raster.rs,command/batch.rs}`, `crates/core/riode-core/src/pipeline/compile/`.
  - Gate, when un-deferred: no cache key contains a raw address; the type exists and every key uses it.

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
