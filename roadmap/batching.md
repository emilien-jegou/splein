# Batching — how compiled draws become fewer GPU draws

The audit's rendering review is closed: R22's instance lane landed 2026-12-10, R23's cached-chunk
replay was **refuted by measurement 2026-12-10**, and R24's layer-chunk repaint, R25's per-frame shape
hash and R26's quadratic disjoint-run check all landed before it, so none of them are here. What the
file still records is how a compiled draw becomes fewer GPU draws: the planner reorders and merges the
four primitive kinds — base quads, glyphs, paths, images — with the run index
(`command/batch/plan.rs`, `plan/run_index.rs`), and one ordinary **material surface** per programme is
now one draw however many boxes it stamps.

**Observed design:** a material surface enters the sink as `Op::SurfaceDirect` and an overlay as
`Op::Chain` (`command/sink.rs`). The planner's `same_kind` admits neither (`plan/run.rs`) — the
surfaces are grouped by the lane instead, on the proof the run already carries. A surface op therefore
holds a *placement* and, when the planner batched it, the placements it stamps (`command::Placement`),
and the executor stages one geo slot and one payload slot per element — consecutive slots, because the
shader addresses them by `instance_index` — then issues one composed group
(`renderer/material_runner/surface.rs`). A thousand same-programme boxes are one draw.

## p1

**R24 is fixed 2026-12-10.** A chunk holding a layer used to be repainted whole, unclipped, whatever
that layer read, and its damage widened to the chunk's bounds. It is now clipped when every layer in
it is *fragment-local* (`renderer/scene_build/damage.rs::reads_beyond_its_output`): no pass needs its
own content or a capture, no pass samples at a distance, and the layer is not materialised at another
resolution. A chunk holding a layer that reads beyond its output keeps the whole-chunk fallback and
the widening, and that half is a *decision with an argument* rather than a deferral — see
"Decisions that bind" below.

The saving is not a pixel difference (both arms are correct, which is why the differential probe
asserts agreement rather than a win); it is that the frame stops touching what the damage does not
reach. `tests/repaint_layers.rs` now measures it: a narrow damage rect on a two-card chunk culls the
card that cannot reach it, and the frame still matches a full redraw pixel for pixel. The first
draft of the predicate inferred "reads only its own fragment" from "declares no sampling inset", and
`tests/layer_body_complete.rs` — an existing probe — caught it on the first run: a pass can read its
content eight pixels away and declare nothing. The predicate reads `Needs` instead of a declared
distance, because `Needs` is a fact a pass cannot express by omission.

What is left is nothing: the instance lane was the capability the audit called P1 for scalability, and
it is the last rendering item the review opened. R23 was the same class of cost one layer down, and
measuring it is what showed there was nothing there (below).

**R23 is refuted 2026-12-10**, and the counter is what refuted it. The item claimed that a high
chunk-cache hit rate is not evidence of a cheap frame while every hit re-copies its vertices, and that
the copy is the scroll/animate case's cost. `replay_ops`/`replay_vertices` now count what a replay
actually re-emits, and the answer is that the copy is small to absent:

| case | replayed ops | replayed vertices | uploaded |
| :-- | --: | --: | --: |
| 64 material surfaces in one moved chunk | 64 | **0** | 144 B (unchanged) |
| 64 triangles in one moved chunk | 1 | 192 | 4 736 B |
| the baseline workload, per frame | 21 | **56** | — |

Two facts make the item empty. A **material surface carries no vertices at all** — it is stamped from
per-element uniforms, so a replay re-emits its op and copies nothing, and the surface-heavy chunk is
the one that dominates op count. And on the tree's own workload a frame that hit the cache 12 times
re-emitted 56 vertices: under 2 KB of memcpy, in a frame measured in milliseconds. Everything the item
proposed (a stable vertex range plus a per-chunk transform) would drive that to zero, which is why it
was worth asking; the number says there is nothing on the other side of the work.

What would reopen it is a workload the suite does not have: a chunk of thousands of glyphs scrolled
every frame, where the vertices are 92 KB rather than 2 KB. `replay_vertices` is now printed per frame
by `tests/workload/report.rs`, so such a scene says so in one line instead of in an argument.

**R22 is closed 2026-12-10** — the material-surface instance lane, and with it the last item the
rendering review opened. The goal stands as it was written: many boxes, one programme, one draw.

What it cost, in the end, is three things and no pass ever learned about any of them.

- **An op carries its batch.** `SurfaceDirect` is a placement plus the placements the planner folded
  into it (`command::Placement`, `Op::placements`), filled in `flush_run` where the disjointness proof
  already is: a member whose lane key was claimed earlier in the same run joins that op instead of
  being emitted, and the op's own scissor drops to `None` because the key only admits a scissor that
  was its own box. Bounds, the capture write, the ring budget and a translated replay all read the
  batch, so a grouped chunk replays every box where the translation says.
- **A module addresses its boxes by index.** `compose_lane` takes a `Lane`: `One` keeps geometry and
  payload as dynamic-offset uniforms, `Instances` makes both blocks arrays of ring slots and lets
  `@builtin(instance_index)` be the address. Three details carried the weight. `instance_index` is a
  *vertex* builtin, so the fragment stage learns its slot through a flat varying. Every pass call reads
  its parameters through `param(i)` instead of `uniforms.data[i]`, so the two lanes reach the payload
  through one name. And `geo` becomes a private variable both stages fill from their slot, which is
  what kept every pass body and every helper written against the single-element module.
- **The ring was already the right shape.** Slots are consecutive and 256-byte aligned, so a batch is
  one reservation per ring and one write per element into it — `alloc_geo_slots`,
  `alloc_uniform_slots` — and the array's element stride is the ring's own
  (`riode_render_contract::param_slot_bytes` is the one place that number is written). The draw is
  `pass.draw(0..SURFACE_VERTICES, 0..n)`.

Gates, all three met without a device: `plan/instance_tests.rs` plans four boxes of one programme to
**one op carrying four** (and refuses an overlapping pair, a tighter ancestor clip, a content-reading
pass and an underlay); `composition/lane_naga_tests.rs` **parses and validates** the batched module
with naga for the tree's card paint, and for a payload-less group; and the A09 source digest covers
the crate that emits the module, so a stale dylib that disagrees about the instance layout is refused
rather than drawn. The signature names the lane, and every key in the pipeline cache is a signature —
which is why a batched module is a different pipeline without the cache learning a new axis.

What it does not do, and would have said so in a fourth bullet if it were a gap: a batch stamps one
phase's group, so an underlay — the one phase with its own staged geometry — is refused by the
predicate rather than mishandled. Nothing else in the tree draws one.


## Decisions that bind

**A layer may be clipped only if it is fragment-local.** Written before the code, then corrected by
the code's first test run. A clipped repaint has to answer three questions for every fragment the
composite writes: it writes the same fragments (true by construction — same clip as a full redraw);
each sampled texel holds what a full redraw would have put there (true iff the composite never
samples outside the clip); and the frame's erase covers every fragment the replay blends into (true
iff the repainted set is inside `damage`, which is what the scissor gives and the whole-chunk arm
buys with its expansion). Only the second question depends on the paint, and it fails four ways: a
content read (`Needs::content`), a capture read (`reads_backdrop`), a declared inward reach, or a
resolution other than the frame's (whose reconstruction tap reads neighbouring texels with no pass
declaring anything). All four are read off the bundle (`LayerPaint::reads_content`,
`reads_backdrop`, `sampling_insets`, `declares_resolution`).

The rejected alternative was the obvious one: widen the repaint to the layer's box, or to the box
grown by its declared sampling reach, and clip that. It is exactly what an earlier attempt did, and
it broke every demo, because the box being repainted is not the box being *read* — a kernel taps
past it, and the band that reads across the new edge gets a partial intermediate. Nothing in this
item narrows a read; it only narrows a read that never left. A *reading* effect therefore keeps the
whole-chunk fallback and the damage widening for good, and that is the answer rather than a
compromise: an effect's cost per change is whole-chunk because its read is.

**Instanceability is inferred, not declared.** A `Pass` gains no method for it. The facts the planner
needs are already on the trait and already structural: the compiled body (`body()`, a `&'static str`,
so identical text is identical program), the payload size (`param_lanes()`, which is what an instance
record's parameter block is), `blend_mode()`, `space()`, and `needs()` — and `Needs` is the *whole*
vocabulary a pass has for sampling, because everything else it reads is numbers. So the predicate is:
same structural program key, a single-pass chain (no intra-element fusion to undo), `needs() ==
Needs::NONE` (nothing shared, so nothing per-element needs its own target), and bounds disjoint by the
run proof the planner already carries.

The two alternatives were rejected on the tree's own grounds rather than on taste:

- `fn instanceable(&self) -> bool` on `Pass` — a second source of truth for something derivable, and a
  lie an author can tell by mistake, whose failure mode is wrong pixels. This codebase already refuses
  that shape elsewhere (`disabled()`/`selected()` are folded into the accessibility record rather than
  declared twice, `revision()` is a door a pass populates only when it has state).
- `fn instance_layout(&self) -> Option<InstanceLayout>` — the block layout is `param_lanes()` and the
  lane order `params()` already fixes; a separate value would restate both.

If a shipped pass turns out to defeat the predicate, the fix is a flag on `Needs` — the existing "what
I read" vocabulary — not a new method. Nothing gets declared speculatively: the trait today has no
instancing word, and it keeps none until a pass proves it must.

The spelling does not change, and the frame does. Two blocks, identical on purpose:

  ```rust
  // before — every material surface is one draw, and a pass says only what it paints
  impl Pass for Tint {
      fn body(&self) -> &'static str { TINT_WGSL }
      fn param_lanes(&self) -> usize { 4 }
      fn params(&self, geo: &Geo, lanes: &mut [f32]) { /* … */ }
  }

  // after — the same four answers; the planner derives "these N elements are one instanced draw"
  // from them, so the author writes nothing new and cannot get it wrong
  impl Pass for Tint {
      fn body(&self) -> &'static str { TINT_WGSL }
      fn param_lanes(&self) -> usize { 4 }
      fn params(&self, geo: &Geo, lanes: &mut [f32]) { /* … */ }
  }
  ```

**Instance records ride the existing uniform ring.** One write of the planned batch's records per
frame, into a slice of the ring `renderer/buffers/uniforms.rs` already owns, rather than a storage
buffer per draw range. The ring was measured on this tree (2026-12-14: one write per ring beat one
call per slot 230 µs → 65 µs a frame), and a planned batch is exactly one contiguous write; a per-range
buffer would add an allocator and a fragmentation question to buy nothing the ring does not already do.
