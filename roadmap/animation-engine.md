# animation-engine.md — the engine half of the motion domain: the drag-frame diagnosis and the layout motion planner

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

Split from `animation.md`, which owns the motion API. Source:
`keep_dont_delete/archive/motion-planner-research.md`. Engine cross-references:
`roadmap/glass-renderer.md` owns the frame-governor half this depends on, and
`roadmap/architecture-text.md` is what is left of the archived `technical-roadmap.md`. Nothing here
was measured on a device.

## The diagnosis that decides the rest

`examples/common/stats.rs` prints six per-frame phase means: `raster encode scene compile layout
spatial`. The repo's own bench (release, heavier than demo3's sidebar drag) recorded `frame.total_ns`
2.36 ms, of which encode+submit is 1.91 ms (**82 %**) and layout is 18 µs (**0.7 %**). So "demo3
drag is really slow" is, on the record, *not* a layout problem — and a debug build multiplies a
CPU-bound path by 10–20×, which reads as "really slow" with no defect at all.

- [ ] 🔬 **Take the ten-minute measurement before writing any code.** Drag demo3's sidebar (the
  drawer is gone from `examples/`; the nav column is `demo3/sidebar.rs`) with the stats overlay open,
  in a **release** build, and read the line mid-drag. It decides which of the three
  branches below is the plan and which are the appendix.
  - Why: every fix here is conditional on the reading, and the predicted answer (encode-bound)
    changes what should be built at all.
  - Where: `examples/common/stats.rs`, `examples/demo3/sidebar.rs`.
  - Gate: a recorded mid-drag phase line, with the branch it selects written beside it.
  - Reading: `encode`/`raster` dominate with small `layout` → branch A. `layout`/`scene` dominate →
    branch B. Everything large before dragging starts, or wildly noisy → branch C (build mode or
    pacing, not architecture).

## Branch B — the measure cliff

**Closed 2026-12-15, and the cliff was where the item said it would be.** The answer to its question
is *yes*: a width-only constraint change did re-shape every non-wrapping run inside it. The intrinsic
cache is keyed by `Constraints`, so an animating width misses it, re-enters the primitive's
`measure`, and reached the shaping cache — whose key carried the available width
(`cache.rs::StyleKey::max_width_bits`) for *every* run, including runs that cannot break. A no-break,
start-aligned run has exactly one layout at any width, so the fix is the one the item named: that key
no longer carries the width for those runs (`align` other than `Start`, and every wrapping policy,
still do — `apply_alignment` distributes lines across the box, so their layouts really do differ per
width). Two tests pin both sides, including that the four cases which must miss still miss.

What remains under this heading is *not* shaping: a width change still misses the intrinsic cache, so
each node walks its measure chain once per width bucket. That is a cheaper item than the one closed
here and it is not listed until the mid-drag phase line (the first item) says layout is what
dominates.

## Branch A — the full-frame drag path

A navigation-drag is the worst case the architecture has: every `fill` box moves and/or grows, so the
damage region is the union of everything's sweep — effectively full-frame, sixty times a second. That
turns off every mechanism that makes frames cheap (chunk replay, retained layers, partial present),
and `cache.rs::chunk_key`'s translation-only tag (`0x5A`) cannot rescue cards that *grow*, because
their content hash changes with size.

- [ ] 🔬 **Cost the drag-time culling pass before queueing it.** *Costed 2026-12-15*
  (`tests/drag_replay.rs`, 60 frames, 320×200, µs per frame) — so what is left of this item is the
  scoping decision the costing produced, not the measurement: it stands only for subtrees over ~100
  draws. Content clipped away by the sidebar's
  edge or off-viewport does not need re-encoding, so a culling pass keyed on the animated clip could
  cut the encode slice proportionally to what is visible.
  - Why: it is the only proposal that shrinks the dominant slice rather than making the same frame
    cheaper.
  - Where: `crates/engines/riode-engine-wgpu/src/renderer/scene_build/`, `command/`.
  - Gate: a written estimate against the measured encode slice, after the scene graph is queryable.
  - **Costed 2026-12-15** (`tests/drag_replay.rs`, 60 frames, 320×200, µs per frame):

    | subtree | arm | draws | scene build | encode+submit |
    |---|---|---|---|---|
    | 5 bands | reuse | 3 | 20.6 | 347.8 |
    | 5 bands | reference | 5 | 12.7 | 391.6 |
    | 200 bands | reuse | 81 | 57.9 | 1 276.2 |
    | 200 bands | reference | 200 | 130.8 | 2 711.6 |
    | 200 bands, one paint | reuse | 81 | 59.7 | 1 303.0 |

    The slice is **~15.8 µs per draw**, and `merged` is zero in every arm: an identical paint merges
    nothing, because each band still carries its own geometry uniforms. So the estimate is
    arithmetic, and it cuts both ways. A pass that drops half of what the repaint clip already keeps
    is worth **~640 µs a frame** on the 200-band fixture — but the clip already drops 60 % of it
    (200 draws become 81), which is the part that was not obvious before the measurement, and on a
    5-band subtree the same pass is worth nothing worth building. The item therefore stands only for
    subtrees over ~100 draws — a list or a canvas, not a drawer — and the two folds already in the
    tree (the repaint clip, the chunk replay) are where the wins are. Read the slope, not the
    milliseconds: debug build, software rasterizer.

## The planner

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
