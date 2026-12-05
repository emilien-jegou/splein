# animation-engine.md — the engine half of the motion domain: the drag-frame diagnosis and the layout motion planner

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

Split from `animation.md`, which owns the motion API. Source:
`keep_dont_delete/archive/motion-planner-research.md`. Engine cross-references:
`roadmap/glass-renderer.md` owns the frame-governor half this depends on, and
`roadmap/architecture-text.md` is what is left of the archived `technical-roadmap.md`. Nothing here
was measured on a device.

## The diagnosis that decides the rest

`examples/common/stats.rs` prints six per-frame phase means: `raster encode scene compile layout
spatial`. The repo's own bench (release, heavier than demo3's drawer) recorded `frame.total_ns`
2.36 ms, of which encode+submit is 1.91 ms (**82 %**) and layout is 18 µs (**0.7 %**). So "demo3
drag is really slow" is, on the record, *not* a layout problem — and a debug build multiplies a
CPU-bound path by 10–20×, which reads as "really slow" with no defect at all.

- [ ] 🔬 **Take the ten-minute measurement before writing any code.** Drag demo3's drawer with the stats
  overlay open, in a **release** build, and read the line mid-drag. It decides which of the three
  branches below is the plan and which are the appendix.
  - Why: every fix here is conditional on the reading, and the predicted answer (encode-bound)
    changes what should be built at all.
  - Where: `examples/common/stats.rs`, demo3's drawer.
  - Gate: a recorded mid-drag phase line, with the branch it selects written beside it.
  - Reading: `encode`/`raster` dominate with small `layout` → branch A. `layout`/`scene` dominate →
    branch B. Everything large before dragging starts, or wildly noisy → branch C (build mode or
    pacing, not architecture).

## Branch B — the measure cliff

- [ ] 🔬 **Check whether single-line text re-shapes under a width-only constraint change.** A card whose
  width animates changes every `fill` descendant's available width, so the constraint-keyed layout
  cache misses wholesale. If `layout/measure.rs` re-shapes non-wrapping text whose *available* width
  changed, that is the cliff, and a shaping cache keyed on `(text, font, size)` — independent of
  available width for non-wrapping text — is the single highest-value fix in this domain.
  - Why: 0.25–1 µs per node × demo3's ~300 nodes is 75–300 µs per frame, which is the whole budget
    at 120 Hz.
  - Where: `crates/core/riode-core/src/layout/measure.rs`, `layout/engine.rs`.
  - Gate: a width-only change on non-wrapping text makes zero shaping calls (counted), and a card
    re-shapes only when its text or font actually changes.

## Branch A — the full-frame drag path

A drawer drag is the worst case the architecture has: every `fill` box moves and/or grows, so the
damage region is the union of everything's sweep — effectively full-frame, sixty times a second. That
turns off every mechanism that makes frames cheap (chunk replay, retained layers, partial present),
and `cache.rs::chunk_key`'s translation-only tag (`0x5A`) cannot rescue cards that *grow*, because
their content hash changes with size.

- [ ] 📊 **Measure chunk replay during an engaged drag.** Record the replay hit rate and replay-ms vs
  re-render-ms for a translating-only subtree while a drag is engaged. This is the one GPU-half
  mechanism already in the tree, and the numbers decide whether extending it is worth anything.
  - Why: the scroll-blit mechanism applied to animation is the only cheap path a drag frame has, and
    nobody has measured whether it fires during one.
  - Where: `crates/engines/riode-engine-wgpu/src/cache.rs` (`chunk_key`, `chunk_translation`),
    `renderer/encode_census.rs`.
  - Gate: a recorded hit rate and the two timings for one drag.
- [ ] 🔬 **Cost the drag-time culling pass before queueing it.** Content clipped away by the drawer's
  edge or off-viewport does not need re-encoding, so a culling pass keyed on the animated clip could
  cut the encode slice proportionally to what is visible.
  - Why: it is the only proposal that shrinks the dominant slice rather than making the same frame
    cheaper.
  - Where: `crates/engines/riode-engine-wgpu/src/renderer/scene_build/`, `command/`.
  - Gate: a written estimate against the measured encode slice, after the scene graph is queryable.

## The planner

- [ ] 📊 **Land the planner's cheap prerequisites.** Per-subtree layout timing, the dirty-set histogram,
  and a `planner_decisions` counter beside `encode_census`. Worth landing regardless of the verdict:
  they are what any later decision would be made from.
  - Why: without them the planner can only ever be argued for, never judged on measurement.
  - Where: `crates/engines/riode-engine-wgpu/src/renderer/encode_census.rs` (the counter lands beside
    an existing one), `layout/engine.rs`.
  - Gate: a frame's log line carries per-subtree layout time and the decision count.
- [!] ⚡ **A layout motion planner — interpolate displaced geometry instead of relaying out.** The
  invariant is *the tree holds truth, the paint interpolates*: on engagement the live tree adopts the
  target layout and displaced siblings render `lerp(from_rect, to_rect, p)`, so landing is a no-op by
  construction. Two trigger classes (a transition-sourced animated layout value; a permutation
  signature of same keys and equal sizes at permuted positions) with the resize signature as a
  refusal. Four gates in order: safety vetoes (scroll content, text inputs, client-motion nodes,
  structural change mid-flight, reduced motion), economics (measured per-subtree layout time vs
  keyframe cost, engage only on a 2× win), perception, hysteresis. A rotating canary runs true layout
  on a sample of displaced nodes and a divergence drops the subtree within one frame; a per-subtree
  EMA of clean landings sets its leash. The law: never cost more than relayout, never be less correct
  for more than a frame, log every decision (`planner.mode= reason= cost= trust=`).
  - Why it waits: it removes the layout slice and the scaling cliff and *nothing else* — not the
    encode slice, not the pass count, nothing for already-transform-only animations, and nothing for
    GPU saturation. Against an 82 %-encode symptom it is the wrong 0.7 %.
  - Where: `crates/core/riode-core/src/layout/engine.rs` (the solve), `dsl/flip.rs` (the scale
    compensation rule the invariant promotes from hook to engine policy),
    `crates/engines/riode-engine-wgpu/src/cache.rs` (the translation replay half).
  - Gate: on a measured measure-cliff scenario, layout time per frame drops to ~0 with one solve at
    engagement; animated-frame cost stops scaling with displaced-node count (32 KB of keyframes at
    1 000 boxes is the derived estimate); a forced divergence falls back within one frame.
  - Needs: a measured layout share from the diagnosis above, and the prerequisites.
