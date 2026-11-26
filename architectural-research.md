# Architectural performance research — Riode WGPU renderer

Scope: structural/architectural costs, not logic bugs. The question is not
"is this code correct?" but "did we choose the right units, boundaries, order
of operations, and ownership to make the common case cheap?" References are
Skia/Ganesh (deferred op batching, atlas text, resource cache), Flutter +
Impeller (UI/raster/IO threads, layer tree, raster cache, precompiled
shaders), and tile-based renderers (WebRender, Vello) where useful.

All references are to the current tree.

---

## 0. Executive summary

The renderer is a **retained-pixel canvas fed by a per-frame CPU re-record of
a retained display list**. That is a legitimate model, and several parts are
well chosen (content-hashed chunks, analytic AA, scroll blits, oversized
control of uploads). The dominant architectural costs come from four
decisions:

1. **Isolation is used to express paint order.** `after_children` (a border,
   the most common group decoration in the demos) forces an offscreen layer.
   Each such layer is a **full-window texture**, cleared with
   `LoadOp::Clear` over the whole attachment, then composited. A list of N
   cards is N full-screen clears + N render passes per frame.
   `LayerPaint::requires_isolation` + the absence of a direct "draw this above
   my children" command are the root cause.
2. **Every rendered frame repaints every top-level layer.**
   `stale_root_layers` is erased and added to the repaint set unconditionally.
   That deliberately defeats damage for any UI containing layers: a 1-pixel
   cursor blink repaints every card's layer region.
3. **Geometry is baked in device space at emission time.** A transform-only
   move (FLIP/follow/drag) changes `placement`, so the chunk's cache key
   misses and the full command stream is re-lowered into new vertices. The
   GPU never sees a retained, movable chunk. Ganesh/Flutter compose retained
   content through a matrix instead.
4. **The pipeline is strictly single-threaded and re-walks full-tree state per
   animated frame.** `commit_painted_bounds` and `build_stacking_tree` are
   O(N) per non-idle frame even when one leaf changed. Everything (layout,
   damage, record, glyph raster, hashing, uniform packing) runs on the UI
   thread; the only other threads are telemetry and console input.

Highest-leverage changes, in order:

| # | Change | Expected effect | Effort |
|---|--------|-----------------|--------|
| A | Direct `after_children` overlay command (no layer) | Removes most layers in card/list UIs; kills full-screen clears and composite passes | M |
| B | Stop erasing all root layers every frame; track changed/removed regions only | Makes damage actually damage-scoped for layered UIs | M |
| C | Region-sized layer targets (or per-layer origin) + scissored clear | Cuts layer clear/bandwidth from `W·H` to `w·h` per layer | M–L |
| D | GPU-side chunk transform (translate locally, uniform per chunk) instead of baking | Animated chunks reuse vertices/commands; no re-record on move | M–L |
| E | Incremental bounds commit + retained stacking tree | Removes two O(N) passes from every animated frame | M |
| F | Direct-overlay + layer cache (raster cache): retain a layer's texture until its content changes | Turns per-frame layer redraw into a reusable texture blit | L |
| G | One staging buffer / one write for all material uniforms + geometry | Removes hundreds of tiny `write_buffer`s per frame | S–M |
| H | Damage as a tile mask + tile→chunk index | Replaces `MAX_RECTS=4` unions and O(C·D) chunk×damage product | M–L |
| I | Two-phase batching (record device-independent items, then merge by pipeline/atlas/clip) | Fewer draw calls, fewer pipeline switches, cross-chunk merges | L |
| J | Worker pool for chunk record / glyph raster / hashing | Uses idle cores; CPU frame time divided for large frames | L |

---

## 1. The current architecture in one page

Per frame (`runtime/frame.rs`, `runtime/engine.rs`):

1. **React**: tickers advance, reactive mutations drain, post-layout
   callbacks run (`Pass::React`, `Pass::PostLayout`).
2. **Layout**: incremental. Dirty nodes are mapped to independent layout
   boundaries (`runtime/boundary.rs`), and clean subtrees return from a
   constraint-keyed cache (`layout/engine.rs`). This part is structurally
   sound.
3. **Damage**: `DamagePlan::compute` walks dirty subtrees (paint-only) or the
   whole tree (layout path), comparing live `compute_paint_bounds` with
   `last_painted_bounds`/`last_painted_flow`. Output is a rectangle list
   (`DamageRegion`, max 4 rects) plus scroll shifts.
4. **Commit bounds**: `commit_painted_bounds` walks the **entire tree** and
   writes `last_painted_*` (`pipeline/bounds.rs`). Runs whenever there is any
   damage or layout.
5. **Compile**: `compile_scene_instrumented` clears the scene, builds the
   **whole stacking tree** (`Box`es per z-child, `compile/stacking.rs`), then
   for each stacking context either replays a retained `SceneChunk` (content
   hash + placement + clips match) or re-records it from the arena.
6. **Raster** (backend): for each scene chunk that overlaps damage/stale
   regions, lower its `SceneCommand` stream into vertices (`command/sink.rs`),
   or replay a cached vertex block keyed by content+placement+clip+scale.
   Upload, encode render passes/layers, composite, blit to the swapchain.

Units and their boundaries:

- **Node** — layout/paint state; dirty propagation.
- **Stacking context / chunk** — the retention and cache unit; established by
  `z-index`, `overlay`, `clip`, `absolute`, or `isolate_children`.
- **Layer** — the offscreen unit; established by `has_layer`, any `composite`
  effect, any backdrop-reading stage, or `after_children`. Always a
  **full-window `sw × sh` texture** (`renderer/layers.rs`).
- **Op** — a draw unit in a flat list: base quad, glyphs, image, direct
  material, begin/end layer.
- **Damage rect** — the repaint unit, capped at 4.

The model is "display list chunks retained on the CPU; pixels retained on a
GPU canvas; damage selects what to re-lower and re-draw". It resembles a
simplified Flutter/WebRender picture cache, but without the caching of
*rasterized* output and with much coarser isolation.

---

## 2. Reference architectures (the parts that matter here)

### Skia / Ganesh

- **Record, then batch, then flush.** Draws become `GrOps`; a `GrOpsTask`
  collects ops for one render target, then batches them by state and merges
  compatible ops before generating GPU commands. Batching is a *global* pass,
  not "emit in painter order with minimal merging".
- **Deferred render targets and resource cache.** Offscreen targets are
  allocated lazily, sized to need where possible, and pooled; there is an
  explicit GPU resource cache with budgets.
- **Atlas text.** Glyph runs from many text blobs are packed into an atlas and
  drawn as large batched quads; text is not one draw per run by construction.
- **Clip stack + scissor/stencil.** Clips are carried as state, not as a
  per-node offscreen layer.
- **Op merging is state-aware.** Consecutive (and sometimes non-consecutive)
  ops with compatible blend/AA/pipeline are merged; pipeline switches are
  minimized by ordering.

Implication for Riode: the current `Batch` is a *stream of already-finalized
ops*, with merging only between adjacent glyph runs that share a scissor
(`command/batch.rs::push_glyph_run`). There is no global batching/sorting
stage. Postponing the vertex-level decision would allow merging across chunks
and sorting by pipeline/texture.

### Flutter + Impeller (and Flutter's Skia era)

- **Threads:** UI thread (Dart build/layout/paint into a layer tree), raster
  thread (compositing/rasterizing), IO thread (image decode/upload). The UI
  thread does not wait for GPU rasterization; frame pipeline is pipelined.
- **Layer tree:** retained layers with transforms, opacity, clips, filters.
  Transforms compose on the GPU; content behind a transform is not re-recorded.
- **Raster cache:** expensive pictures/layers are rasterized to textures and
  reused across frames, keyed by content + transform/scale. This is how static
  complex content avoids re-rasterization while the layer tree changes.
- **Partial repaint / damage:** Flutter computes damage (dirty regions) and
  repaints only that, but within a repainted region it re-rasters the display
  list; it does not carry a retained pixel canvas across the whole window.
- **Impeller:** precompiled shaders (no runtime pipeline compilation), explicit
  render-pass and entity batching, fewer state changes.

Implication: Riode already has the "retained picture" half of Flutter, but
not the "raster cache" half, and its layers are far more numerous and far
larger than Flutter's typical layers.

### Tile-based renderers (WebRender, Vello, Bevy)

- Screen-space **tiles** are the unit of culling, caching, and parallelism.
  A tile maps to the primitives that touch it; tiles can be rasterized in
  parallel and cached independently. Damage is naturally a tile bitmask.
- WebRender's picture cache is effectively a per-tile raster cache.
- Vello uses a compute-centric pipeline with coarse bins and GPU-side
  rasterization.

Implication: Riode's unit is the stacking context, not the tile. Chunk bounds
are used as a poor-man's spatial index with a linear scan over all chunks.
Tiles would give bounded work per dirty region, cheap unions, and parallel
record/raster.

---

## 3. Layer architecture

### 3.1 `after_children` forcing isolation (largest single win)

`LayerPaint::requires_isolation` returns true when `after_children` is present
(`foundation/layer_paint.rs`). The compiler then emits `BeginLayer`/`EndLayer`
(`pipeline/compile/emit.rs`), and the backend draws the overlay only inside
`EndLayer` (`renderer/scene_pass/mod.rs`), because there is **no command that
draws an overlay after children in the same pass**.

There is no semantic reason a border must be isolated. The overlay needs to
paint *after* the children and *before* later siblings — exactly what a direct
draw emitted at the right position in the command stream provides. The
surface already uses a direct `DrawSurface` for the body; an analogous
`DrawOverlay`/second `DrawSurface` emitted after children would preserve order
with zero offscreen cost.

Consequence today: every card, panel, status chip, item, and row that uses
`stroke=`/`after_children` becomes a layer:
`motion_ui::Panel`, `Arena`, `StatusChip`, accordion `Item`, reorder `Row`.
So the demos that "feel slow" are precisely the ones that isolate everything.

Proposed shape:

- Add `SceneCommand::DrawOverlay { rect, paint }` (or reuse `DrawSurface` with
  the after-children chain as the surface) emitted in `exit_node_frame` before
  `PopOffset`.
- Remove `after_children` from `requires_isolation`.
- Backend: call `draw_after_children` in place, in the parent pass.
- Keep isolation when `composite` (opacity/blend/backdrop) is present, or
  `has_layer` is explicit.

Risk: low. Ordering must be verified with clipping (the overlay is currently
drawn after `PopClip` at `EndLayer`, so emit it after `PopClip` too).

### 3.2 Full-window layer targets and full-attachment clears

`make_filter_slot` always creates `sw × sh`; `LayerPool::ensure_slot` grows
the pool by depth; `BeginLayer` starts a pass with
`LoadOp::Clear(TRANSPARENT)` over the entire attachment. A 120×40 row layer
therefore clears (and, for effects, composites) the whole window.

Cost per layer per frame: one full-attachment clear (`W·H·4` bytes written),
one render pass, one composite pass; ordinary composites are region-sized but
the clear is not.

Options, in increasing ambition:

1. **Scissored clear.** Keep full-size targets but replace `LoadOp::Clear`
   with `LoadOp::Load` plus a scissored transparent quad over the layer
   region. Cheap to implement, removes most of the clear bandwidth.
2. **Region-sized targets with a per-layer origin.** Allocate `ceil(region)`
   textures and translate layer-local coordinates by `-origin` (scissors,
   composite sampling, and material geo). This is what Flutter-style layers
   do. Requires a deliberate coordinate origin per layer.
3. **Pool of reusable region targets** keyed by size bucket, so a list of
   same-sized rows cycles a handful of textures instead of one per depth.

Note that a variant of (2) is especially effective for the demo pattern
(N same-sized rows): the same texture size is reused, and clears/decode cost
is proportional to content.

### 3.3 `stale_root_layers`: damage is defeated by design

`ScenePassExecutor` records the region of every root layer emitted this frame
(`layer_ops.rs`), assigning it to `layers.stale_root_layers`. Next frame,
`render_scene_offscreen_inner` base-fills each region and pushes it into
`repaint` (`renderer/scene.rs`). Result: **every top-level layer is erased and
fully repainted on every rendered frame**, regardless of damage.

This is a correctness workaround for "a layer moved/disappeared and its old
pixels must be cleared". The architectural fix is to track *changes*, not
"all layers":

- Record `(layer_id, region, content_revision)` per root layer.
- On the next frame, erase only regions of layers whose region changed or
  which disappeared.
- If a layer's region is unchanged, leave its pixels alone; damage from the
  tree already covers content changes (and the layer chunk is selected by
  damage when its content moved).
- Alternatively, use the damage plan's old-vs-new bounds for the layer's node
  rather than a blanket region list.

This single change converts the layered demos from "repaint everything every
frame" to genuine partial repaint.

### 3.4 Backdrop layers

Backdrop layers now snapshot the full parent target (correctness-first) and
effects composite the full viewport (`composite_output_bounds`). For glass
UIs this is `W·H·4` copy + full-viewport sample per layer. A region-bounded
copy plus a cleared destination, or a scissor restricted to the copied rect,
would restore locality. Long-term, a backdrop should be an explicit
"copy region of parent" op with a declared sampling radius, not a side effect
of a full-target pass.

### 3.5 Nested layer count

The layer depth is the nesting depth. With after_children removed, only real
effects remain; that alone reduces typical depth from 3–4 to 0–1 in the
demos.

---

## 4. Frame pass structure and ordering

### 4.1 Two unconditional O(N) passes per animated frame

- `commit_painted_bounds` (`pipeline/bounds.rs`) walks every node whenever
  `laid_out || !damage.is_empty()`. The damage walk already computed the same
  screen bounds for dirty subtrees. For paint-only motion, O(dirty) damage is
  followed by O(N) commit.
- `build_stacking_tree` (`compile/stacking.rs`) rebuilds the entire stacking
  tree every compile, allocating `Box<StackingContext>` per z-child and
  `InheritedClips` per context.

Both are avoidable:

- **Commit during damage**: `resolve_spatial_and_damage` already has
  `full_bounds` and `flow_bounds`; write them back for visited nodes. Clean
  nodes are unchanged by definition. This removes the O(N) commit pass for
  paint-only frames.
- **Retain the stacking tree**: it only changes when z-index / isolation /
  tree structure changes. Keep a flat, index-based tree (Vec + child ranges)
  rebuilt lazily on structural dirty, and update `abs_origin` when the
  transform epoch bumps. Even retaining the *order* (not the boxes) removes
  most allocations.

Target: an animated frame with M dirty nodes should touch O(M·K + chunks),
not O(N) three times.

### 4.2 Compile re-records whole chunks for a point change

A single text color change marks the node PAINT; its enclosing chunk is
re-recorded end-to-end: every sibling command is re-pushed, the stream is
re-hashed (`hash_commands`), and if placement changed, re-lowered to vertices.
Chunk boundaries are coarse: any non-z child is inline in the parent's chunk
(`compile/hierarchy.rs`).

Options:

- **Per-node command ranges.** Store `(node → range)` in the chunk; on a
  paint-only change, splice only that node's commands and update the hash
  incrementally (or keep a per-node hash tree).
- **Finer retention keyed by node**, not stacking context: the current chunk
  granularity is chosen for correctness of paint order, but a per-node range
  index inside the chunk preserves order while enabling local edits.
- Accept re-record for structural changes, but not for uniform/value changes.

### 4.3 Compile before damage-driven raster

Compile runs for all structurally/paint-dirty chunks, independent of whether
they intersect damage. That is needed to keep `retained_chunk` current, but
the work is wasted for off-damage chunks until they are next painted. A
"lazy re-record on first paint" or "record only the damaged sub-rect" model is
possible, but it complicates the retained-state contract. The cheaper win is
4.1 + 4.2 (avoid the re-record entirely when the content hash is unchanged).

Note: `chunk_key` already detects "content hash + placement + clips + scale"
equality; a fresh chunk with the same key replays from the vertex cache, but
the *command* re-record already happened. Skipping the re-record when the
tree's content revision is unchanged is the missing check.

### 4.4 Per-frame `collect_dirtied_layers`

`Engine::collect_dirtied_layers` walks the ancestor chain of every dirty node
each frame to report dirty layers (`runtime/engine.rs`). It is telemetry, but
it is on the frame path. Gate it behind the diagnostics flag or reuse the
damage walk's ancestor information.

### 4.5 Full-tree idle checks

`unsettled_content_bounds` scans all arena slots on idle frames. It is O(N)
per idle frame. A registered list of unsettled tickers (the ticker registry
already exists) or a dirty flag would make this O(active).

---

## 5. Geometry, transforms, and retention

### 5.1 Placement is baked into vertices

`SceneChunk` already separates content from placement: commands are
chunk-local, `abs_origin` and `placement` carry the transform, and `chunk_key`
includes them (`scene/chunk.rs`, `cache.rs`). But the WGPU sink applies
`device_tx = scale · (translate(abs_origin) · placement · stack)` when pushing
vertices (`command/batch.rs`, `command/draw.rs`, `command/text.rs`), so the
separation ends at the backend.

Therefore any transform-only motion:

- changes `abs_origin`/`placement` → cache key miss,
- re-lowers every command into new device-space vertices,
- re-rasterizes glyph phases at the new subpixel position,
- re-uploads the chunk's vertex range.

The cache key mechanically prevents reuse; the old translated-replay path
(`rebase_for`) was removed because absolute op fields (scissors, layer
regions) were not rebased. A more robust design is **GPU-side placement**:

- Keep chunk vertices in chunk-local space.
- Pass `abs_origin · placement` as a per-chunk uniform (or per-instance data).
- Apply it in the rect/glyph/image vertex shaders.
- Keep scissors in device space (they are clip-derived, not placement-derived)
  and compute them from the same matrix on the CPU once per chunk.
- For glyphs, subpixel phase is the only placement-dependent part. Integer
  device translations are phase-invariant; fractional ones need either a
  small phase LUT or re-raster. Most FLIP motion is fractional, so combine:
  GPU transform for positions + a glyph-phase fallback only when the
  fractional part changes the quantized phase.

Effect: animated rows/images/backgrounds become zero-CPU-vertex-work draws; the
cache key can drop `abs_origin`/`placement` for translation-only streams. This
is exactly how Flutter composes retained layers under a transform.

### 5.2 Cache keys include everything, so nothing moves for free

`chunk_key` hashes content, placement bits, exact scale, inherited clips, and
the repaint clip. The repaint clip is a *rasterization* input, not a content
input; including it fragments the vertex cache by damage pattern. Two frames
with identical content but different damage rectangles produce different
cached vertex sets (different baked scissors). A design where scissor is
applied at draw time (or as a dynamic uniform) rather than baked per vertex
would let one cached block serve many damage clips. Today the cache hit rate
under repeated partial damage is lower than it looks.

Related: the `SurfaceDirect`/`EndLayer` ops carry absolute device regions and
scissors, so the cache cannot translate them; a per-chunk uniform would remove
that constraint too.

### 5.3 One transform-space conversion per frame

`node_absolute_transform` is memoized per `tx_frame`, but every geometry mark
calls `bump_tx_frame`, invalidating the whole memo. During animations, many
marks per frame mean repeated ancestor walks. A dirty-path memo (invalidate
only the marked node's descendants/ancestors) or computing absolute transforms
once in the layout/commit pass and storing them would remove repeated walks.

---

## 6. Damage model

### 6.1 `MAX_RECTS = 4`

`DamageRegion` merges overlapping rects and, above 4, greedily unions the pair
with the least dead area (`foundation/geometry.rs`). Four rects is very few for
a modern UI: two blinking cursors in opposite corners force a large union (or
merge cycling) and repaint the diagonal. Skia/Flutter keep many damage rects
or a region/tile mask.

### 6.2 Chunk × damage cross product

`rasterize_chunks` iterates **all** chunks, then for each selected chunk
iterates **all repaint rects**, re-emitting/replaying the chunk once per rect
(`renderer/scene_build.rs`). Layer begin/end ops are therefore executed (and
the layer target cleared) once per overlapping rect. For D damage rects and C
chunks this is O(C·D) op emissions and potentially O(D) clears of the same
layer.

Better:

- For a given chunk, intersect its bounds with the union of damage and emit
  **one** scissor stack (a list of rects) rather than one pass per rect. The
  WGSL side can keep one scissor at a time; a single chunk emission with a
  sequence of scissor changes is strictly better than full re-lowering.
- Or invert the loop: for each repaint rect, maintain a chunk interval index
  (see 6.4) and only touch intersecting chunks.
- Layer begin/end should be emitted once per frame per layer, with the damaged
  region drawn inside it, not once per damage rect.

### 6.3 Damage granularity vs. layer granularity

Because a layer is erased and redrawn as a unit, any damage inside a layer
forces the whole layer (via `stale` and/or the chunk's repaint clip) to be
repainted. Damage rectangles and layer regions are different granularities;
the smaller one should drive work. A layer cache keyed by content revision
would make an unchanged layer a texture blit regardless of damage.

### 6.4 No spatial index

Chunk selection is a linear scan of `scene.chunks`. Fine for tens of chunks,
not for thousands. A uniform grid or BVH over chunk bounds, rebuilt only on
structural changes, makes selection and culling O(touched). Combined with
tiles, this is the natural evolution.

### 6.5 Tiled damage / tiled cache

A tile grid (e.g. 32 or 64 px) as the damage representation gives:

- O(1) union/intersection and no 4-rect merging,
- a tile→chunk index (or tile→ops) for bounded repaint work,
- natural parallelism (tiles are independent once the scene is recorded),
- a place to hang a raster cache (cache tile textures by content revision),
- damage-driven culling that is exact rather than bounding-box approximate.

This is the WebRender/Vello shape and would replace most of the current
`DamageRegion` heuristics.

---

## 7. Batching and draw submission

### 7.1 One draw per op; almost no merging

`Batch` produces a flat op list; glyphs merge only when adjacent with the same
scissor and linear flag (`push_glyph_run`). Images never merge (one bind group
per image); materials are one draw per composition; layers add two passes
each. A card list is therefore hundreds of pipeline/scissor/bind-group changes
per frame.

Ganesh's core win is a batching pass over the recorded ops: group by pipeline,
blend, AA, clip; merge compatible quads; use instancing for repeated draws.
Riode could:

- **Record device-independent items**, then in a second phase sort/merge by
  (pipeline, blend, texture/atlas, clip). Painter's order only needs to be
  preserved where state is order-sensitive (layers, opacity, overlap); within
  one blend/clip bucket, order-insensitive quads can be merged.
- **Instance materials**: most draws are the same shader (fill, stroke,
  shadow) with different geo/uniforms. Dynamic offsets already exist; a single
  draw with instance data (rect + uniform index) would collapse them.
- **Instance glyphs across runs**: pack per-run clip rects into vertex data,
  draw all atlas glyphs with one pipeline and one atlas bind. This is Skia's
  atlas-text model. Today scissor is a draw state; putting the clip rectangle
  in the vertex shader (discard or per-vertex scissor) would allow cross-run
  batching.
- **Batch images** in a texture array/atlas instead of one bind group each.

### 7.2 Per-draw uniform writes

`draw_surface_with_geo`, `draw_after_children`, and `draw_effect` each call
`queue.write_buffer` for geometry (256 B) and again for uniforms
(`material_runner.rs`, `material_runner/effect.rs`). A dense frame with
hundreds of material draws issues hundreds of small writes. Structure it as:

- one CPU-side packed uniform+geo buffer per frame,
- a single `write_buffer` of the used prefix,
- dynamic offsets referencing the packed regions (already the model).

This is a small change with a clear win on driver overhead and CPU time.

### 7.3 Three vertex streams and a 4-byte diff loop

`upload_vertex_buffers` diffs each stream against a CPU shadow **4 bytes at a
time** (`renderer/upload.rs`), then issues coalesced writes. The diff is
O(total changed-frame vertices), even when the batch shrinks or is empty. The
emitter already knows which ranges it appended/replayed; a dirty-range list
(per op span) or a per-chunk generation would avoid scanning. Also consider
multi-buffering (2–3 frames) to avoid write-after-read hazards on the same
buffers.

### 7.4 Render-pass proliferation

Each layer is a render pass plus a composite pass; each effect layer adds a
backdrop copy and a full-viewport effect pass. A layered frame can be dozens
of passes. Ganesh/Impeller coalesce draws into as few passes as possible and
avoid offscreen targets unless required. With 3.1 and 3.3, the pass count in
the demos should fall by an order of magnitude.

### 7.5 Composites and full-viewport quads

`composite_output_bounds` returns the whole viewport for any non-empty
`composite` (`layer_geometry.rs`). An opacity group writes the whole viewport
(even though the shader may output transparent outside content) and samples
the whole layer texture. Region-bounded composites (content bounds) plus
scissor would cut fill/bandwidth.

---

## 8. Text and glyphs

- **CPU raster per new (glyph, phase, scale) on the UI thread.** Analytic
  coverage is high quality and memory-efficient, but rasterization and atlas
  insertion happen synchronously inside the frame that first uses a phase.
  Multi-threaded rasterization (or raster-ahead for visible runs next frame)
  would remove hitches.
- **Per-glyph vertex pushes.** `emit_text` pushes 6 vertices and calls
  `push_glyph_run` per glyph (`command/text.rs`), with per-glyph cache/atlas
  lookup. Run-level batching (compute all glyph quads into a small vec, push
  once) reduces function-call and op-merge overhead.
- **Subpixel phase explosion.** Up to 4 X phases (and Y quarters for moving
  text) per glyph/size/scale. A single 2048² R8 page fills quickly with many
  styles; repack re-uploads the whole 4 MiB atlas (`atlas.rs`). Multi-page
  atlases, per-page LRU, or a phase-free scheme (e.g. LCD-free grayscale with
  linear sampling) would avoid full-atlas stalls.
- **Single atlas bind per draw.** Batching across pages would need one bind
  per page; still far fewer than per-run draws.
- **Text is not the bottleneck in the current demos**, but it is the likely
  next one for document/data UIs.

---

## 9. Images

- One texture and one bind group per image (`image.rs`), LRU 64 / 32 MiB.
  Every image op is a separate draw; no array/atlas.
- Mip chains are generated with a **CPU box filter** and uploaded
  synchronously in `get_or_insert` (during the frame). Video/large-image
  demos will hitch. Options: GPU mip generation (`generate_mipmap` compute or
  blit chain), decode/upload on a worker, texture arrays with bindless indices.
- `hash_commands`/texture cache key use `Arc<Vec<u8>>` identity; retaining the
  source is necessary, but it also means the 32 MiB budget is not the real
  ceiling when chunks pin textures. A content-addressed image store with
  explicit chunk references would bound it.

---

## 10. Shaders, pipelines, and materials

- **WGSL is composed at runtime by string concatenation** for every new paint
  chain signature (`riode-primitives/foundation/composition.rs`), and the
  first use of a signature creates a `wgpu::RenderPipeline` synchronously
  (`material_pipeline.rs`, `material_pipeline/create/*`). Pipeline creation is
  a driver shader compile; a new composition (hover color, new shadow
  combination) causes a frame spike. Impeller exists largely to eliminate
  runtime shader compilation.
- The composition cache is bounded (`MAX_COMPOSITIONS_PER_KIND = 256`) with an
  arbitrary-bucket eviction, so a large variety of paints can thrash pipelines
  and recompile.
- **Precompile an uber-shader** (branch on a stage-type bitmask) or a small set
  of fixed pipelines, and make composition a uniform-driven permutation.
  Failing that, warm common compositions at startup and evict by real LRU.
- **Uniform ring is 64 KiB per kind**; the allocator now fails safe, but a
  large frame silently loses material draws. A growable ring (or per-frame
  sized buffer) is the robust shape.
- **Geometry uniform is rewritten per draw** (see 7.2).

---

## 11. Parallelism

Current state: react, layout, damage, commit, compile, glyph raster, hashing,
vertex lowering, upload packing, and command encoding all run on the UI
thread. Only telemetry and console input have workers.

Why it is hard: the tree arena is single-owner mutable state (`Rc<RefCell<…>>`
style), paint stages are `Arc<dyn Stage>` **without** `Send + Sync` bounds
(the crate even allows `arc_with_non_send_sync`), and compile mutates the
arena (retained chunks, dirty flags). So a naive `par_iter` over chunks is
neither legal nor safe today; the data first has to become an immutable,
shareable snapshot.

Realistic staging:

1. **Independent, read-only work off-thread first**: glyph rasterization
   (given an immutable font + phase request), image decode/mip generation,
   command hashing of finalized chunks, chunk-key computation, vertex
   lowering of already-recorded command streams (commands are immutable
   `Arc<Vec<_>>`).
2. **Split the arena**: make the render-facing data (resolved rects,
   transforms, chunk command streams) an immutable snapshot after compile;
   then rasterization/batching can be parallel and the UI thread can proceed
   to the next frame (double-buffered scenes). This is the Flutter UI/raster
   split.
3. **Tiles** (6.5) are the natural parallel unit for record and raster.

Even without threads, reducing the O(N) passes (4.1) and layer work (3) is the
higher-value fix.

---

## 12. Memory and bandwidth

- **Layer textures:** full-window, one content + optionally one backdrop per
  depth. At 1600×1200 RGBA8 that is ~7.7 MiB each; depth 3 with backdrops is
  ~46 MiB before image/glyph/vertex caches. Region-sized targets fix the
  common case.
- **Chunk vertex cache:** up to 512 chunks, each storing rect/glyph/image
  vertex copies plus a command `Arc` clone. This duplicates GPU-visible
  geometry on the CPU. If replay fidelity is needed, a single contiguous
  arena with per-chunk slices would cut allocator overhead and improve
  locality.
- **Persistent canvas blit:** one full-screen read+write per presented frame
  (~2× framebuffer bandwidth). Unavoidable with the persistent-canvas model,
  but worth measuring; for full-repaint frames one could render directly into
  the swapchain (skip the persistent round trip).
- **Uploads:** shadow diffs keep uploads small; good. But the shadow arrays
  themselves duplicate the batch; on large frames the CPU copy cost matters.
- **`DamageRegion` in the ring buffer** stores 4 frames of rects; trivial.

---

## 13. Complexity summary (per animated frame)

Let N = node count, M = dirty nodes, C = chunks, L = layers, V = vertices in
the frame, D = damage rects (≤4), W·H = window size.

| Stage | Current cost | Ideal-ish |
|---|---|---|
| Layout | O(dirty boundary subtrees) | same (already incremental) |
| Damage | O(M·K) paint-only, O(N) on layout | same |
| Commit bounds | **O(N)** always when damage non-empty | O(M) |
| Stacking tree | **O(N) + allocations** | O(changed) or retained |
| Compile | O(dirty chunk commands + hashing) | O(changed nodes) |
| Layer clears | **O(L·W·H)** | O(Σ layer area) |
| Raster selection | O(C) + O(C·D) emission | O(touched tiles/chunks) |
| Vertex lowering | O(V) for dirty/selected chunks | O(changed verts) + GPU transform |
| Upload diff | O(V) CPU | O(changed ranges) |
| Draw calls | O(ops) ≈ O(runs + materials + images + 2L) | O(pipelines + atlas pages + passes) |
| Composite passes | O(L) | O(needed) |

The O(N) commit + stacking tree and the O(L·W·H) clears are the dominant
terms for the motion demos; O(C·D) emission is next.

---

## 14. What is already good (keep it)

- **Retained, content-hashed chunks** with exact placement keys: a sound
  foundation; the missing piece is GPU-side placement (5.1) and skipping
  re-record on unchanged content (4.2).
- **Incremental layout with boundaries and a constraint-keyed cache.**
- **Analytic coverage glyphs in a single R8 atlas** — memory- and quality-wise
  a good trade.
- **Retained-pixel canvas + scroll blit** — cheap scrolling when deltas are
  device-integral; Flutter re-rasters scrolled content (except its cache), so
  this is an advantage if kept on the fast path (snap scroll offsets to device
  pixels).
- **Premultiplied-linear pipeline, direct material stamping**
  (`DrawSurface` when isolation is not needed) — already the right instinct;
  extend it to `after_children`.
- **Damage-driven uploads and vertex caching** — directionally right.

---

## 15. Prioritized roadmap

### Phase 1 — quick, high-confidence wins
1. Direct `after_children` overlay command; drop isolation for it (3.1).
2. Stop blanket `stale_root_layers` repaint; track changed/removed regions
   (3.3).
3. Scissored layer clear (3.2 option 1).
4. Commit painted bounds during the damage walk; remove the full-tree commit
   (4.1).
5. Pack material geo+uniforms into one buffer and one write per frame (7.2).
6. Gate `collect_dirtied_layers` and `unsettled_content_bounds` behind
   diagnostics / active lists (4.4, 4.5).
7. Snap scroll offsets to device pixels so the blit fast path stays valid
   (5.3-ish / damage scale gating).

### Phase 2 — structural, medium
8. Retained/updated stacking tree without per-frame Boxes (4.1).
9. Region-sized layer targets with per-layer origin (3.2 option 2).
10. Region-bounded composites and backdrop copies (3.4, 7.5).
11. Tile-based damage mask + tile→chunk index (6.5, 6.4).
12. One emission per chunk per frame with a scissor list, not per damage rect
    (6.2).
13. Dirty-range uploads instead of 4-byte diffs (7.3).
14. Multi-page glyph atlas + run-level glyph batching (8).
15. Uber-shader/precompiled material pipelines (10).

### Phase 3 — architectural
16. GPU-side chunk placement (per-chunk transform uniform), reinstate
    translated replay for translation-only chunks (5.1, 5.2).
17. Raster cache: retain layer textures keyed by content revision + scale,
    blit unchanged layers (3.3/F).
18. Two-phase batching: record device-independent items, merge/sort by
    pipeline/atlas/clip, instance materials/glyphs/images (7.1).
19. Worker pool + double-buffered scene snapshot; parallel glyph raster,
    chunk lowering, hashing (11).
20. Optional: render full-repaint frames directly to the swapchain to skip the
    persistent round trip (12).

---

## 16. Measurement plan

Before/after, capture per frame:

- CPU: each pass (react/layout/damage/commit/stacking/compile/raster-batch/
  upload/encode) — most probes already exist (`frame_profile`,
  `frame_trace`).
- Counts: chunks, fresh vs replayed, layers opened, **root layer clears**,
  render passes, draw calls, pipeline switches, scissor changes, bytes
  uploaded, atlas repacks, material pipelines created.
- GPU: timestamp queries around the pass encoder; layer clear/composite
  passes; full-screen blit. Even coarse start/end timestamps per pass reveal
  whether clears/passes dominate.
- Damage: rect count, total damaged area / window area, chunks selected per
  rect, emitted vertices per damaged pixel (a good "overdraw of work" metric).

The demos to profile: `motion_reorder` (transform motion + layers),
`motion_accordion` (layout motion + layers), `scroll_demo` (scroll fast path),
`liquid_glass` (backdrop), `demo3` (mixed/text).

---

## 17. Invariants to preserve while changing the architecture

- Painter's order inside a stacking context; explicit layers only when the
  paint chain reads beyond itself or the author requests isolation.
- Content-hash equality implies identical device-space output for a given
  scale/clip (the current cache contract).
- The persistent canvas must never retain pixels that no longer match the
  tree; any "leave it alone" optimization must be driven by a recorded
  change/removal, not by a heuristic.
- Glyph UV validity is tied to atlas generation; any retained raster/layer
  cache must be invalidated on repack (or keyed by generation).
- Scroll blits only when the device delta is integral; otherwise fall back to
  repaint.

---

# Part II — Domain boundaries and leaky abstractions

Definition used here: code **leaks** when its *reason to change* belongs to a
different domain. A function can be correct and still be misplaced: the next
feature then has to edit two domains, or one domain silently dictates another
domain's implementation choices. The cost is not only conceptual; leaks are
where performance decisions get frozen (a cache cannot be moved, a pass cannot
be parallelized, a backend cannot be swapped) and where duplicated ABI or
policy silently drifts.

Method: read the module responsibility headers, follow cross-crate imports,
and flag places where a module names concepts from another layer. Also flag
"residue": APIs and per-frame work retained after the backend that needed them
was removed.

---

## 18. Target boundary map (the map to judge leaks against)

| Layer / crate | Owns | Must not own |
|---|---|---|
| `foundation` | Pure values: geometry, colors, transforms, constraints, basic paint *data* | Frame history, damage policy, GPU ABI, backend strategy |
| `tree` / `layout` | Boxes, constraints, placement, invalidation | Paint material internals, shaping, GPU details |
| `reactive` | Signals, scopes, scheduling of userland updates | Animation controllers as first-class engine policy, tree paint state |
| `scene` | Device-independent display list (commands, chunks, glyph runs, images) | Rasterization policy, settle animation, GPU uniform layout |
| `pipeline` | Damage analysis, compile, retention; **single owner** of paint history | Backend scroll-blit strategy, layer caching, GPU resources |
| `primitives` | CPU paint parameters / stage semantics; optionally backend adapters | WGSL/GLSL/MSL in the base trait, wgpu uniform ABI, `dpr`, bind groups |
| `engine-wgpu` | Shader codegen, uniform packing, resource caches, layer realization, present | Layout, paint semantics, damage strategy decisions |
| `app` / `runner` | Windowing, frame loop, overlays, telemetry, CLI | Per-backend buffer-age or scanline contracts for removed backends |

Two deliberate cross-layer choices are defensible and should be kept:

- `foundation::snap` owns *placement* rounding policy, parameterized by scale,
  because all backends must agree on where a mark lands (its header documents
  this). It is policy, but a shared contract.
- `scene::SceneStack` is the single framing walk shared by backends. Keeping
  it in core prevents per-backend divergence; it is a protocol, not a
  backend.

Everything below is a leak relative to this map.

---

## 19. Backend GPU details in core (deepest leak)

### 19.1 The paint trait is a WGSL trait

`foundation/material.rs` declares:

```rust
pub trait Stage: 'static {
    fn wgsl_source(&self) -> &'static str;
    fn uniform_size(&self) -> usize;
    fn write_uniforms(&self, geo: &Geo, buffer: &mut [u8]);
    ...
}
```

and `foundation/effect.rs` does the same for `EffectStage`. The module header
says "`riode` owns only the *contract*", but the contract is literally
"produce a WGSL fragment block and raw GPU uniform bytes". There are 15
`wgsl_source` implementations and `.wgsl` files inside `riode-primitives`
(`figma_glass.wgsl`, `shadow/shadow.wgsl`, `blend/*.wgsl`, `effect_abi.wgsl`).

Consequences:

- **No non-WGPU backend can implement a primitive.** The removed tiny-skia
  backend could not reuse any material; it had to ignore paint entirely. This
  is why "primitives" is effectively a WGPU shader pack.
- **Runtime WGSL composition is unavoidable**, because the geometry is not
  known until a paint chain exists, and different stages emit code. That
  forces shader compilation at first use (pipeline creation hitch) and
  prevents Impeller-style precompiled pipelines.
- **Performance decisions (stage fusion, uniform packing, SDF AA) live in the
  wrong crate**: optimizing a stage means editing `riode-primitives`, while
  the renderer that must execute it lives in `riode-engine-wgpu`.
- **The CPU uniform layout is duplicated in two crates**: stage
  `write_uniforms` writes bytes according to wgpu's alignment rules, while
  `material_pipeline/create/material.rs` hard-codes `min_binding_size: 48` and
  `effect.rs` hard-codes `32`. The `ElementGeo` struct in the generated WGSL
  is the real ABI; nothing links the two. A field added to `ElementGeo`
  silently mis-binds until both sides are edited by hand.
- **`dpr` is baked into primitives**: shadow, stroke, glass, rounded-rect,
  squircle shaders all multiply by `geo.dpr`. Paint semantics are defined in
  device pixels, so a vector/CPU backend cannot reuse the math.

Correction path:

1. Split the trait: `PaintStage` (CPU semantic parameters: color, radii,
   widths, blend, outsets) and a backend-specific adapter that turns a stage
   into code. `wgsl_source`/`uniform_size`/`write_uniforms` move behind a
   `wgpu` adapter trait implemented in `riode-engine-wgpu` (or a
   `riode-primitives-wgpu` crate).
2. Define the ABI once: a Rust struct for `ElementGeo` in the adapter crate,
   with `bytemuck` layout; generate/validate the WGSL declaration from it or
   share a single source of truth. Remove the 48/32 literals.
3. Keep `dpr` in `Geo` (it is already a resolved snapshot) but make stages
   consume *logical* parameters; the adapter applies `dpr` at codegen.

Performance win: enables precompiled/uber-shaders, avoids runtime codegen for
common stages, and allows a second backend to share primitives.

### 19.2 Shader composition by string substitution and string sniffing

`riode-primitives/src/foundation/composition.rs` composes stages by:
- `src.replace("fn stage_apply", "fn stage_{idx}_apply")` to rename stage
  entry points,
- `src.contains("uniforms: ShadowUniforms")` and `.contains("StrokeUniforms")`
  to discover which uniform struct a stage expects and emit a bespoke
  constructor,
- concatenating raw WGSL fragments and assuming `@group`/`@binding` indices.

This is an abstraction that infers structure from source text. It is fragile
(any stage that mentions the words differently composes wrongly), prevents
tree-shaking/dead-code elimination, and makes generated code impossible to
type-check ahead of time. It also means two stages cannot be fused or
CSE'd without editing text replacement logic.

Correction: describe stages as structured data (stage kind + uniforms) and
generate WGSL from that description in the backend; or have stages return an
AST/`&'static str` snippet plus an explicit declared uniform type. Avoid
`contains`/`replace` as the composition protocol.

### 19.3 `GlyphRaster`, snap/quantization, and raster-cache sizing in `scene`

- `scene/sink.rs::lower_chunk` chooses `GlyphRaster::Aligned` vs
  `Transformed` with `has_scale_or_skew`. That is a backend rasterization
  decision (analytic vs phase path) made in the display-list walker.
- `scene/snap.rs` exports `raster_cache_size`, `snap_rect_to_device`,
  `snap_transform_to_device`, `hairline_adjust`, `quantize_nths`, `settle_round`.
  `raster_cache_size` is a *backend raster-cache* sizing helper with no
  remaining user in the tree (the only caller was the removed tiny-skia
  backend, now in `keep_dont_delete/`).
- The scene module's own doc table advertises "allocation-identity content
  hashing for chunk reuse" next to command definitions — cache policy is part
  of the scene vocabulary.

Correction: keep glyph quantization in the glyph rasterizer/backend, and
remove dead sizing/snapping helpers from `scene`. `has_scale_or_skew` can be a
plain transform predicate; the backend decides which raster path to use.

---

## 20. Backend rendering strategy in core data types

### 20.1 `DamageRegion` is a damage *policy*, not geometry

`foundation/geometry.rs` owns:

- `DamageRegion::MAX_RECTS = 4` and the greedy merge heuristic (policy),
- `push_scroll_shift` and `ScrollShift` (retained-pixel blit protocol),
- `expanded_without_blit` ("for backends without a scroll blit"),
- `DamageRing` (4-frame history used for swapchain buffer age).

A rect list is geometry; a scroll-shift protocol and a frame ring are
rendering strategy. Consequences:

- The damage plan must reason about **how the backend moves pixels**
  (`repair_scroll_overlays`, `expand_nested_shifts`, integral-delta checks in
  `pipeline/damage.rs`). Core now knows overlay z-order repair for a blit it
  does not perform.
- `MAX_RECTS=4` is baked into the geometry type; changing it (a common,
  backend-dependent tradeoff) edits a primitive.
- Threading: a shared primitive carries a `Vec<ScrollShift>` (a backend
  command) plus history; splitting damage computation from backend execution
  is harder.

Correction: keep `RectList` pure. Move `ScrollShift`/`DamageRing`/
`expanded_without_blit` to a rendering-strategy layer (pipeline or a
`DamagePlan` result type in the backend-facing crate), and let the backend
publish its capabilities (blit or not, max rects) to the damage planner.

### 20.2 `LayerPaint::requires_isolation` is a renderer plan on a paint value

`foundation/layer_paint.rs` decides that `after_children` and any backdrop
stage require offscreen isolation. That is the renderer's execution plan (and
Part I shows it is the source of most layer cost). A paint bundle should
describe *what* is painted (surface, overlay, effect), not *how* the renderer
must isolate it. The compiler/renderer should derive isolation from that
description.

Correction: rename/rederive as a `PaintPlan` computed in `pipeline/compile` or
the backend: `PhaseOrder { below, above }` + `reads_backdrop`. This also makes
it obvious that `after_children` needs only ordering, not isolation.

### 20.3 Scene chunk fields encode backend cache policy

`scene/chunk.rs` stores:
- `settled`, `has_glyph_runs` (glyph settle/idle policy),
- `content_complete` (backend replay/cull policy),
- `layer_id` (a layer-cache key no current backend reads).

The compiler sets `content_complete = false` with a comment explaining how
*consumers* replay chunks (backend behavior), and `context.rs` decides replay
eligibility from `settled`/`origin`. A display-list chunk is carrying the
retention and raster-cache protocol.

Correction: move replay/cache metadata into `RetainedChunk` (or a parallel
retention record keyed by layer id), leaving `SceneChunk` as content +
placement + bounds. `LayerId` in `SceneCommand` can then be a diagnostic tag
or removed.

### 20.4 `LayerId` and `FrameReport.layers` are residue

`LayerId` is generated for every node/layer (`compile/emit.rs`) and carried in
`BeginLayer`/`EndLayer`, but the WGPU backend ignores it. `Engine::frame`
computes `dirtied_layers()` every frame by walking each dirty node's ancestor
chain (`runtime/engine.rs`), stores it in `FrameReport.layers`, and no current
consumer reads it. This is per-frame work and state for a backend that no
longer exists.

Correction: gate the collection behind diagnostics, or delete `FrameReport.layers`
and `LayerId` from commands; keep an explicit layer-cache key in the backend if
one is reintroduced.

### 20.5 `Present` carries a swapchain-age resolver no current backend uses

`app/runner/backend.rs` defines `DamageResolver`, `Present.damage_resolver`,
and `present_one` constructs `EngineDamage` every frame. `damage_for_age` and
`DamageRing` exist to support swapchain buffer age. The WGPU backend renders
to a persistent target and ignores the resolver; headless/offscreen likewise.
This is a contract shaped by a removed CPU/swapchain backend, on the hot path.

Correction: move age-based damage to an optional backend capability, or delete
it with the CPU backend. If retained, it belongs in the backend adapter, not
in every `Present`.

### 20.6 `damage.rs` performs scroll-blit repair and overlay reasoning

`pipeline/damage.rs` contains `repair_scroll_overlays`,
`scroll_viewport_node`, `expand_nested_shifts`, and comments about "the backend
moves the covered bulk via the recorded shift" and "the blit's device
rounding". Core damage analysis is implementing a retained-pixel blit contract:
it knows which pixels a backend copy will move and which overlay pixels need
repair. That is a cross-domain coupling with concrete performance consequences
(the fractional-delta fallback, overlay repair damage, MAX_RECTS merging).

Correction: define a `DamagePlan` with two parts: pure rects/shifts as
"proposed moves", and let the backend accept/reject moves based on its own
capabilities (integral deltas, clip bounds). Overlay repair then belongs to the
backend that performs the move (it knows what it copies) or to a strategy flag
declared by the backend. This also removes device-scale knowledge from the
damage pass.

### 20.7 `commit_painted_bounds` vs `resolve_spatial_and_damage`: two owners of paint history

Paint history (`last_painted_bounds`, `last_painted_flow`, `subtree_bounds`,
`subtree_static`) is written by **both** the damage walk (for visited nodes)
and `pipeline/bounds.rs` (full-tree commit); compile reads `subtree_bounds`
as its chunk bounds. Three modules own one invariant, and the passes must be
ordered precisely (`bump_tx_frame` → damage → compile → commit). This is why
Part I found duplicate O(N) work and why our ancestor-refresh fix had to add a
third writer.

Correction: one owner. Either:
- the damage walk computes and commits every needed bound (dirty subtrees) and
  a structural pass handles the rest, or
- bounds commit is a separate deterministic pass whose output the damage pass
  only reads.

The first is cheaper (no O(N) pass) and removes the duplicated geometry math.

### 20.8 Compile mutates an animation state (`rect_settle`)

`pipeline/compile/hierarchy.rs` calls
`node_mut.rect_settle.observe(node_mut.resolved_rect)` and paints the
*displayed* rect. So the display-list compiler advances a presentation-time
settle animation. That means:

- the scene is not a pure function of layout + paint; it depends on a mutable
  glide state and frame history,
- content hashing cannot be computed purely from layout inputs,
- a "compile twice" or "compile for a different target" changes animation
  state,
- idle frames must compile to advance the glide (extra work), and
- any parallel compile would have to own per-node animation mutation.

Correction: move settle into a presentation-overrides pass that computes
`displayed` rects from `desired` rects once per frame, before damage/compile;
compile then reads immutable displayed geometry. This is the same split as
Flutter's "paint produces a layer tree from immutable layout".

### 20.9 `PaintContext` carries layout/shaping inputs into paint

`scene/context.rs` gives primitives `resize_window()` and `abs_origin_y()` "for
baseline settle bookkeeping". Paint then calls text shaping (`TextLeaf::paint`
falls back to `shape_config`) and glyph settle policy. Paint is supposed to
record display commands; it is also a shaping/placement client.

Correction: shape and settle during measure/layout (or a sizing pass) and let
paint use the retained `GlyphRun`. The fallback shaping in paint is a hidden
second shaping path.

---

## 21. Storage identity leaking into semantics

Several caches identify content by **allocation address**:

- `scene/command.rs::hash_commands` → `hash_chain` hashes `Arc::as_ptr` of
  stage vectors; `image_bits` hashes `Arc::as_ptr` of image bytes;
  `DrawGlyphs` hashes the `GlyphRun` Arc.
- `engines/.../material_pipeline.rs::paint_signature` hashes stage-vector
  pointers.
- `engines/.../image.rs` keys textures by `Arc::as_ptr(image.data)`.
- `glyph/raster.rs::base_key` hashes `Arc::as_ptr(font.data.bytes)`.
- `command/text.rs` keys moving-text state by `Arc::as_ptr(run)` + origin bits.

This is a deliberate performance choice (pointer hashing is cheap and
currently safe because caches retain the payloads). But architecturally it
means:

- content identity is not serializable, so caches cannot be persisted or
  shared across processes/threads,
- correctness depends on an invisible retention invariant spread across
  several modules (a new cache can silently break it),
- the same logical paint built twice gets two identities, so cache hit rate
  depends on construction reuse rather than content equality,
- moving to a worker thread or a GPU-side cache that needs stable keys
  requires replacing all of these at once.

Correction (performance-relevant, not just purity): give shareable payloads a
stable **content id** (monotonic id assigned at construction, or a 64-bit
content hash computed once) and use that in cache keys. Keep the pointer as a
fast path only when the payload is retained and immutable by construction.
This also enables translated replay / raster caches keyed by content.

---

## 22. God objects and facade leakage

### 22.1 `Engine`

`runtime/engine.rs` exposes ~50 public methods spanning:
- layout size, scale factor, background, resize, full repaint;
- damage ring, pending damage, preserved canvas, overlay base;
- pointer input queue, key queue, wheel queue, gesture cancel;
- selection/content/clipboard, focus, keyboard target;
- clock/time scale/animation stepping;
- root switching/hot reload;
- node queries/geometry;
- scene access and overlay mutation;
- panic recovery.

Every platform, demo, extension, and test touches this one type. It owns
rendering strategy (`set_background` pushes damage, `begin_overlay` truncates
chunks), input, and hot reload in one object. Consequences for performance:
the frame scheduler cannot be moved to another thread without dragging input
and selection; caches and passes have no narrow interface; measuring one
subsystem means going through the monolith.

Correction: split into `Runtime/Scheduler` (tree/reactive/layout), `FramePipeline`
(damage/compile), `Session` (input/selection/clipboard), `PresentationState`
(size, scale, background, damage ring, overlay base), `HotReload`. Keep
`Engine` as a thin facade for app code.

### 22.2 `WgpuContext`, `WgpuRenderer`, `WgpuBackend`

- `WgpuContext` owns instance/device/queue/surface/config/adapter info,
  persistent texture + view, **GPU byte booking**, **startup phase timings**,
  deferred configure state. Startup timing is an app concern; booking is a
  report concern; the persistent target is scene presentation. God object #2.
- `WgpuRenderer` publicly exposes `gpu`, `pipes`, `batch`, `atlas`, `raster`,
  `buffers`, `images`, `chunks`, `layers`, `materials`, `readback`, `scale`,
  `clear_next`, `scroll_scratch`. Modules reach into `self.buffers.*`,
  `self.gpu.*`, `self.pipes.*` freely; there is no enforced boundary, so
  responsibility headers are aspirational. Backend resize/scale code pokes
  `renderer.chunks.clear()`, `renderer.layers.clear()`, `renderer.clear_next`
  directly (`backend.rs`), i.e. the backend is aware of renderer cache
  internals.
- `WgpuBackend` mixes surface/present, startup telemetry, scale-change cache
  invalidation, scroll-shift application (moved to renderer now) and cull
  construction. Present policy, cache policy, and device policy in one type.

Correction: narrow APIs. `Renderer::invalidate_device_space(reason)` instead
of public caches; `Renderer::present(view, damage)`; move startup timings to
`WgpuContext::take_startup_report()`; keep booking tokens private to resource
owners. This is prerequisite for parallel/chunked rendering and for multiple
backends.

### 22.3 `MaterialRunner`

`material_runner.rs` composes a shader (`materials.compose_material`), looks
up/creates a pipeline, allocates uniform ring offsets, writes two
`queue.write_buffer`s, sets pipelines/bind groups, and draws. It is a shader
cache, a uniform allocator, a binder, and a draw caller in one. That is why
per-draw `write_buffer` calls (7.2 in Part I) and runtime pipeline creation are
hard to separate or optimize.

Correction: split `MaterialCompiler` (composition/pipeline cache), `UniformArena`
(packing/upload), and `DrawEmitter`. The second is the place to batch all
uniform writes of a frame.

### 22.4 `scene_build.rs`

This file contains chunk selection, repaint-clip construction, backdrop
rebuild policy, cache key/logup, cached replay, fresh emission, and atlas
generation guarding. Cache policy and raster scheduling are interleaved; that
is why the O(chunks × damage) loop and layer rebuild decisions live next to
upload logic.

Correction: `DamageSelector` (which chunks/regions), `ChunkEmitter` (fresh
record), `ChunkReplayer` (cache), `UploadPlan`. Each independently testable
and parallelizable.

---

## 23. Extension/overlay leak

`OverlayPainter` (`app/painter.rs`) exposes `record(bounds, |chunk| …)`, which
pushes a raw `SceneChunk` straight into the frame's display list, plus
`scene()` to inspect it. Extensions can therefore:

- inject arbitrary commands that bypass content hashing, damage accounting,
  chunk-cache keys, and culling conventions (bounds are caller-supplied),
- append chunks after compile, so idle-frame accounting must be repaired by
  `Engine::begin_overlay` truncation,
- read the scene but not participate in its lifecycle.

This is why overlay lifecycle had to be special-cased in the engine, and why
overlay content is outside the retained-chunk model. It is an intentional
escape hatch, but it is a leak: extensions are in the renderer's domain with
none of the renderer's invariants.

Correction: an `OverlayLayer` API with a declared damage/bounds contract and
a per-frame reset, compiled through the same chunk pipeline (or explicitly
tagged and excluded from caches). At minimum, route overlays through a
`Scene::push_overlay_chunk` that enforces bounds and participates in
`overlay_base`.

---

## 24. Telemetry and policy embedded in resource paths

- `report.rs` keeps process-global atomics and every resource owner
  (`GlyphAtlas`, `ImageCache`, `LayerPool`, `StagingBuffers`, `ReadbackBuffer`,
  `WgpuContext`) updates them on allocation. That makes every allocation path
  touch a shared atomic and couples resource lifetime to measurement. The
  renderer then reports `process_gpu_bytes()` as if it were its own counter
  (`scene.rs`), so a multi-renderer process reports the wrong figure.
- `frame_trace`/`frame_profile`/`semantic_probe` are ambient globals consulted
  inside hot loops (`frame_trace::enabled()` per op, probes per raster/upload)
  and format strings even when disabled paths are guarded. They are convenient
  but make hot functions depend on process-wide state and are another obstacle
  to moving code to worker threads (thread-local traces would be needed).
- `startup_phases` live on `WgpuContext`, producing app-facing timing from the
  device container.

Correction: a `GpuBudget`/`MetricsSink` passed explicitly to resource owners
(or a per-context counter rather than a process global), and a tracing handle
passed into the renderer. This also makes memory accounting per-renderer and
thread-safe by construction.

---

## 25. Dead contracts / residue from removed backends

These are out-of-place because no current code can use them, yet core still
carries their cost and shape:

| Item | Location | Residue |
|---|---|---|
| `raster_cache_size` | `scene/snap.rs` | Only caller is the removed tiny-skia backend in `keep_dont_delete/` |
| `expanded_without_blit` | `foundation/geometry.rs` | For "backends without a scroll blit"; the only current backend has one |
| `DamageResolver` / `damage_for_age` / `DamageRing` | `app/runner/backend.rs`, `runtime/engine.rs`, `foundation/geometry.rs` | Swapchain buffer-age model; WGPU uses a persistent target |
| `FrameReport.layers` / `dirtied_layers` | `runtime/engine.rs`, `runtime/report.rs` | Computed per frame, no consumer |
| `LayerId` on `BeginLayer`/`EndLayer` | `scene/command.rs`, `compile/emit.rs` | Generated per node/layer; backend ignores it |
| `Present.damage_resolver`, scanline `FramePostProcess` | `app/runner/backend.rs`, `frame_flow.rs` | CPU/scanline backend contracts |
| `soft` scroll / settle knobs | `elements/scroll`, `scene/settle` | Usable, but mixed into layout/paint |

Residue has a real cost: it keeps stale concepts in the vocabulary, forces
per-frame work (`dirtied_layers`, `damage_for_age` construction), and makes new
readers implement contracts nobody uses. Deleting it shrinks the surface area
before a larger refactor.

---

## 26. Cross-cutting performance consequences of the leaks

Grouped by Part I theme, to connect boundaries to speed:

1. **Layers cannot be optimized without touching paint semantics.**
   `requires_isolation` (core paint) forces the offscreen strategy; the
   backend cannot decide "this after_children is a direct overlay" because the
   command stream never contains one.
2. **Shaders cannot be precompiled or batched across materials.**
   WGSL lives in the primitive, composition is textual, and the backend creates
   pipelines at first use. An uber-shader or pipeline manifest would be a
   cross-crate rewrite.
3. **Caches cannot be shared or parallelized.**
   Pointer identities and per-renderer ownership mean chunk/glyph/image caches
   cannot move to workers or be made persistent.
4. **Damage cannot be computed independently of backend strategy.**
   Scroll-shift/retained-blit knowledge sits in `pipeline/damage.rs`; a tile
   or multi-backend damage model requires splitting it.
5. **The frame pipeline cannot be split into UI/raster threads.**
   `Engine` owns input, layout, paint history, scene, hot reload; compile
   mutates settle state; caches are `Rc`/`RefCell`-adjacent; tracing is
   ambient. Each is a blocker for the Flutter-style split.
6. **The draw submission cannot be reorganized globally.**
   Ops are finalized during lowering; material/uniform writes and pipeline
   lookups are interleaved with draws in `MaterialRunner`. A two-phase batcher
   needs a recorded item type that does not yet exist.
7. **Memory behavior is entangled with reporting.**
   Global atomics in allocation paths and per-subsystem booking make budgets
   hard to reason about and prevent per-renderer limits.

---

## 27. Recommended boundary refactor sequence

Ordered so each step is independently useful and unlocks a Part I win.

1. **Extract paint ABI from core** (enables precompiled/uber-shaders).
   Introduce `PaintStage` (CPU params) + `WgpuStageCodegen` adapter; move
   `wgsl_source`/`uniform_size`/`write_uniforms` to the adapter. Single source
   of truth for `ElementGeo`/uniform sizes. Effort: M–L; risk: M.
2. **Make isolation a compiler/backend plan** (unlocks Part I A).
   Replace `LayerPaint::requires_isolation` with a `PaintPlan`/`PhaseOrder`
   computed in compile; add direct overlay command. Effort: M.
3. **Single owner for paint history** (unlocks O(M) commit).
   Consolidate `last_painted_*`, `subtree_bounds`, `subtree_static` writes into
   one pass; make compile read-only over geometry. Effort: M; risk: M.
4. **Move damage strategy out of foundation** (unlocks tiles/backends).
   Pure `RectList`; backend capabilities for blits/age; shift proposal +
   accept; delete dead `DamageRing`/resolver if no age backend. Effort: M.
5. **Content ids for shareable payloads** (unlocks stable cache keys,
   translated replay, worker caches). Replace pointer hashing with
   `ContentId`/once-computed hash for stage chains, images, fonts, runs.
   Effort: M; risk: M.
6. **Split `Engine`** into session/pipeline/presentation/hot-reload. Pure
   refactor; unlocks threading and testability. Effort: L; risk: M.
7. **Split `MaterialRunner` into compiler/arena/emitter** (unlocks one write
   per frame, pipeline warmup). Effort: S–M.
8. **Split `scene_build` into selector/emitter/replayer/upload**. Effort: S–M.
9. **Overlay contract**: tagged overlay chunks through a first-class API.
   Effort: S.
10. **Delete residue** (`raster_cache_size`, `FrameReport.layers`, age
    resolver, `LayerId` if unused). Effort: S; immediate cleanup of per-frame
    work.
11. **Explicit metrics sink / tracing handle** instead of process globals.
    Effort: S–M.

Do (1) and (2) first: they gate the largest performance wins (layer removal
and precompiled pipelines) and force the ABI/boundary decisions that the rest
of the refactor depends on.

---

## 28. Leak scorecard

| # | Leak | Severity | Perf coupling |
|---|---|---|---|
| 1 | `Stage`/`EffectStage` = WGSL + uniform bytes in core | Critical | Blocks precompiled/uber-shaders, alternate backends |
| 2 | WGSL composition by string replace/`contains` | Critical | Fragile, blocks fusion/optimization |
| 3 | Primitive `dpr`/device-pixel math | High | Locks AA/geometry to one sampling model |
| 4 | `requires_isolation` in paint data | High | Drives layer count (Part I A) |
| 5 | Paint history written by 3 modules | High | Duplicate O(N), ordering hazards |
| 6 | Compile mutates `rect_settle`; paint shapes text | High | Purity/threading/idle cost |
| 7 | Pointer-identity cache keys everywhere | High | No shared/parallel/persistent caches |
| 8 | `DamageRegion` owns scroll/age strategy; `DamageRing` in geometry | High | Blocks tiles/backends, extra per-frame work |
| 9 | `Engine`/`WgpuRenderer`/`WgpuContext` god objects | High | Blocks UI/raster split, narrow testing |
| 10 | Backend pokes renderer caches; startup/booking in context | Medium | Cache invalidation scattered |
| 11 | `MaterialRunner` compiles+writes+binds+draws | Medium | Per-draw writes, pipeline hitches |
| 12 | `scene_build` mixes selection/cache/emission | Medium | O(C·D) loop hard to replace |
| 13 | Overlay API injects raw chunks | Medium | Bypasses cache/damage/lifecycle |
| 14 | Process-global GPU/trace state in hot paths | Medium | Contention/threading/correct totals |
| 15 | Dead backend contracts (`DamageResolver`, `dirtied_layers`, `LayerId`, `raster_cache_size`) | Low–Medium | Wasted per-frame work, stale vocabulary |

---

## 29. Guardrails for future code

- If a type in `foundation` mentions a GPU concept (`wgsl`, `uniform`,
  `binding`, `dpr`, `swapchain`) it is in the wrong crate unless it is a
  backend adapter type.
- If a pass writes tree state, name it as an owner (`CommitPass`) and make
  every other pass read-only over that state.
- If a cache key uses a pointer, require a comment stating the retention
  invariant *and* the reason a content id is not used. Prefer content ids for
  anything that might be shared.
- If a core function branches on "backend capability", make it a capability
  query on the backend, not a comment.
- If per-frame work exists only for diagnostics or a removed backend, gate it
  or delete it.
- If a backend needs to invalidate another subsystem's cache, expose a named
  event (`invalidate_device_space`) rather than a public cache field.

---

## 30. Conclusion

The renderer's logic is in good shape, but its **vocabulary is GPU-shaped in
the wrong places**: the paint contract is WGSL, the damage primitive is a blit
strategy, the display-list chunk is a cache record, and the engine is a
session+frame+pipeline monolith. Those are the boundaries that prevent the
Part I optimizations (direct overlays, GPU transforms, raster cache, tiles,
batching, UI/raster threads) from being implemented cleanly.

The highest-leverage boundary changes are, in order: a backend-neutral paint
contract with a WGPU adapter, isolation as a compiler plan, a single owner of
paint history, content ids instead of pointers, and splitting the engine. None
of them require a rewrite of the layout or the scene model — they are
extractions, and each one unlocks a specific, measurable Part I win.

---

# Part III — Module boundary, interface, and SLAP audit

> Note on output target: this analysis was requested as `leaky.md`, then
> explicitly as appends to `architectural-research.md`; the latter instruction
> is followed. No source file was modified.

## 31. Scope and method

Three questions, applied to `riode-core`, `riode-elements`,
`riode-primitives`, and `riode-engine-wgpu`:

1. **Domain placement** — does a file/type/function own concepts from another
   layer (types, dependencies, or policy)?
2. **Reach** — does a function depend on details owned by its caller, its
   callee, a sibling module, or the backend?
3. **SLAP** — does a function mix "what" (intent) with "how" (mechanics) at
   several abstraction levels in one body?

Plus the requested import discipline:

- Only `<module>/mod.rs` may import crate-local things from outside
  `<module>/`, gathered in a private `imports` module.
- Other files in `<module>/` use `use super::imports::*;`.
- Outside code may only use `<module>`'s deliberate public surface.
- Report files other than `mod.rs` importing outside, external uses reaching
  into internals, and `pub` items that only siblings need.

The codebase does **not** use the `imports`-module pattern at all (verified:
no `mod imports` anywhere in the four crates). The audit therefore reports
the current topology and where it would violate the proposed rule.

---

## 32. Quantified boundary state

| Crate | `.rs` files | Non-`mod.rs` files importing `crate::…` | External import lines | `pub mod` | restricted `mod` | private `mod` |
|---|---:|---:|---:|---:|---:|---:|
| `riode-core` | 171 | 104 | 390 | 164 | 3 | 2 |
| `riode-elements` | 48 | 22 | 56 | 39 | 1 | 5 |
| `riode-primitives` | 37 | 13 | 21 | 36 | 0 | 0 |
| `riode-engine-wgpu` | 43 | 22 | 52 | 20 | 1 | 14 |

Observations:

- **`riode-core` is effectively a fully open module tree.** 164 of 169
  module declarations are `pub mod`; only `app::runner::adapters`,
  `app::runner::console_input` (private), `app::runner::frame_flow`,
  `runtime::component_metrics`, and `reactive::scope_identity` (restricted)
  are not public. Any file can reach any
  other file through `crate::…`, and external crates can import internals.
- **`riode-primitives` has zero private modules.** Its internal helpers
  (`shadow/math`, `shadow/blur`, `shadow/cpu_full`, …) are all public API.
- **`riode-engine-wgpu` is the only crate with a meaningful private tree**
  (`command::{batch,draw,sink,text}`, `renderer::{init,present,scene,…}`,
  `scene_pass::{layer_ops,pass_state,trace}`, `layer_geometry` are private or
  `pub(crate)`). It is the closest to the requested model, but the public
  subsystems it keeps (`renderer::buffers`, `renderer::layers`,
  `glyph::atlas`, `material_pipeline`) still expose their internals.
- **No module gathers its external dependencies in one `imports` module.**
  Every non-`mod.rs` file names `crate::` dependencies directly. The count is
  ~519 external import lines across 161 files.

This is not per se a bug, but it means the module tree provides **no
encapsulation gradient**: an "internal" helper is as importable as the module
facade. Refactors cannot be local, and the compiler stops enforcing any
architecture. That is the meta-leak behind most findings in Part II.

## 33. Files other than `mod.rs` importing outside their module

Under the requested rule, every line below is a violation: a leaf file names
`crate::…` instead of receiving its dependencies through
`super::imports::*`. Counts are per module folder (non-`mod.rs` files).

### `riode-core` — 390 external import lines in 104 files

| Module | Files w/ external imports | External lines | Representative file |
|---|---:|---:|---|
| `dsl` | 16 / 17 | 61 | `dsl/core_props.rs:4-7` imports `foundation`, `reactive`, `tree`, `anim` |
| `runtime` | 8 / 12 | 33 | `runtime/frame.rs` imports `dsl`, `pipeline`, `scene`, `tree` |
| `layout` | 10 / 10 | 26 | `layout/wrap.rs:3,6,7` imports `foundation`, `tree` |
| `tree` | 11 / 14 | 19 | `tree/cache.rs:3-5` imports `foundation`, `scene`, plus internal `tree::*` |
| `pipeline/compile` | 4 / 5 | 15 | `hierarchy.rs:3-5` imports `foundation`, `scene`, `tree` |
| `input` | 5 / 7 | 14 | `input/tracker.rs:3-6` imports `foundation`, `tree` |
| `app/runner` | 5 / 7 | 14 | `console_input.rs:3-10` imports `app`, `runtime`, `render`, `foundation` |
| `app` | 4 / 4 | 8 | `app/extension.rs` imports `runtime`, `scene`, `hot_reload`, `reactive` |
| `scene` | 7 / 10 | 7 | `scene/stack.rs:5` imports `foundation` |
| `reactive` | 4 / 14 | 7 | `reactive/hooks.rs` imports `anim` |
| `hot_reload` | 5 / 17 | 7 | `dylib.rs` imports `dsl`, `app`, `runtime`, `foundation` |
| `pipeline` | 2 / 2 | 6 | `damage.rs:3-5` imports `foundation`, `tree` |
| `anim` | 1 / 6 | 4 | `spring.rs` imports `reactive` |

`riode-core` also has **172 internal `use crate::<own-module>::…` lines** that
should be `use super::…` (e.g. `scene/stack.rs` imports `crate::scene::chunk`,
`reactive/hooks.rs` imports `crate::reactive::id`, and `text` in elements does
this 42 times). The crate-path form is legal but defeats the module boundary:
renaming or privatizing an internal submodule breaks every sibling file that
reached it through the crate root.

### `riode-engine-wgpu` — 52 external import lines in 22 files

| Module | Files | External lines | Example |
|---|---:|---:|---|
| `renderer` | 5 / 10 | 17 | `renderer/buffers.rs:5-12` imports `cache`, `command`, `context`, `glyph`, `image`, `material_pipeline`, `pipeline` — a "buffers" file that knows every subsystem |
| `command` | 4 / 4 | 12 | `command/batch.rs:5-9` imports `glyph`, `image`, `pipeline` |
| `renderer/scene_pass` | 3 / 4 | 5 | `layer_ops.rs:5-9` imports `renderer::layers`, `renderer::material_runner`, `command`, `pipeline` |

`renderer/buffers.rs` is the clearest "wrong neighbours" case: a low-level
buffer allocator depends on the glyph atlas, image cache, material pipeline,
and command batch *types*. It should be a pure GPU-buffer type; today it is a
hub that cannot be tested or moved without the whole renderer.

### `riode-elements` — 56 external import lines in 22 files

| Module | Files | External lines | Example |
|---|---:|---:|---|
| `scroll` | 4 / 6 | 7 | `clamp.rs:8-9` imports the `g`/`view` macros from the crate root |
| `text` | 0 / 20 | 0 | clean outward, but **42 internal `crate::text::…`** lines (should be `super::`) |

`riode-elements` is the least leaky crate outward, because its modules are
mostly self-contained; its main issue is internal style and public breadth.

### `riode-primitives` — 21 external import lines in 13 files

| Module | Files | External lines | Example |
|---|---:|---:|---|
| `primitives/shadow` | 11 / 18 | 15 | `shadow/math.rs:2-3` imports `crate::foundation::types`, `crate::shadow::cpu_full`, `crate::shadow::blur` |
| `foundation` | 1 / 4 | 1 | `foundation/light.rs:3` imports `crate::primitives::blend::BLEND_LIBRARY_WGSL` |

`riode-primitives` is inverted internally: `shadow/*` reaches its own sibling
modules through **`crate::shadow::…`**, which only exists because `lib.rs`
glob-re-exports the `primitives` tree at the crate root. Internal code is
depending on the public re-export surface — a cycle between "what we export"
and "how we import ourselves". It also has zero private modules, so every
`shadow::*` helper is public API.

## 34. Outside `use` reaching into internals

### 34.1 Sibling files reaching a private submodule through the crate root

- `crates/core/riode-core/src/app/runner/frame_flow.rs:8`
  `use crate::app::runner::adapters::{EngineDamage, ExtensionScanline};`
  `runner/mod.rs` declares `mod adapters;` (private). `frame_flow` is a
  sibling inside `runner`, so `super::adapters` is the intended path; the
  crate-root path is needless indirection and breaks if `adapters` moves.
- `crates/core/riode-core/src/reactive/id.rs:3`
  `use crate::reactive::scope_identity::ScopeIdentity;`
  `reactive/mod.rs` declares `pub(crate) mod scope_identity;`. `id.rs` is a
  sibling; `super::scope_identity` is the local path.

Both compile only because Rust privacy lets a descendant see its parent's
private items. The import style hides the real dependency direction and makes
"is this internal?" undecidable by reading the `use`.

### 34.2 External code bypassing the facade

The core crate re-exports curated names (`scene::PaintContext`,
`scene::SceneCommand`, `foundation::*`, `dsl::*`), yet first-party examples and
tests routinely import the internal module path:

- `examples/primitive/hello/shape.rs:4` → `riode::scene::context::PaintContext`
  (the facade already exports `riode::scene::PaintContext`).
- `examples/primitive/hello/shape.rs:7` → `riode::tree::binding::NodeBindings`
  (tree internals, no facade).
- `examples/primitive/hello.rs:13-16` → `riode::dsl::leaf::LeafProps`,
  `riode::dsl::leaf_def::LeafDef`, `riode::tree::binding::DynamicBindings`.
- `examples/fixture_img_override/lib.rs:7-13` → `dsl::core_props`,
  `scene::image::ImageSource`, `tree::kind::{LeafChange, MeasureCtx}`.
- `examples/scroll_demo/virtual_probe.rs:76` → `riode::runtime::frame_trace`.
- `examples/scroll_demo/virtual_probe.rs:58-63` →
  `riode_engine_wgpu::renderer::WgpuRenderer`,
  `riode_engine_wgpu::context::WgpuContext::init_headless`,
  `riode_engine_wgpu::renderer::readback::ReadbackBuffer` — three levels deep
  into the engine, bypassing `lib.rs`'s `pub use backend::WgpuBackend`.
- `crates/engines/riode-engine-wgpu/examples/memory_probe.rs:51-67` →
  `context::WgpuContext`, `renderer::WgpuRenderer`, `report::process_gpu_bytes`.
- `crates/engines/riode-engine-wgpu/tests/virtual_raster_probe.rs:19-21`,
  `effect_resize_regression.rs:6-7`, `gpu_memory.rs:7-9` do the same.

This is the direct consequence of `pub mod` everywhere: there is no facade to
bypass, so examples are coupled to three-level implementation paths. Renaming
`renderer/readback.rs` or moving `WgpuContext` is a breaking change for test
fixtures.

### 34.3 Deep cross-subsystem paths inside the engine

Even where submodules are private, sibling modules import each other's
implementation paths:

- `renderer/scene_pass/mod.rs:8-11` imports `renderer::buffers`,
  `renderer::layers`, `renderer::material_runner` (siblings) by crate path.
- `renderer/scene_build.rs:6-8` imports `cache`, `command`, `glyph`, `image`.
- `renderer/material_runner/effect.rs:1-4` reaches
  `crate::material_pipeline::MaterialPipelineCache`.
- `renderer/buffers.rs:5-12` (already cited) imports six subsystems.

Within `riode-engine-wgpu` these are all `pub`/`pub(crate)` today, so they
compile; but the import graph is a star, not a tree: `buffers` depends on
`glyph`/`image`/`material_pipeline`/`command`, while `glyph` and `image`
depend on nothing from `buffers`. A low-level module is coupled *upward*.

---

## 35. Over-exposed `pub` items (should be private or `pub(super)`/`pub(crate)`)

Because `pub mod` opens the tree, the following `pub` items are de facto public
API of the crates even though only siblings use them. This is the "only
siblings need it" case from the brief.

### `riode-engine-wgpu`

| Item | Location | Used by |
|---|---|---|
| `fn make_filter_slot` | `renderer/layers.rs:17` | only `ensure_slot`/`ensure_backdrop` in the same file → **private** |
| `struct LayerSlot` + pub fields | `renderer/layers.rs` | `scene_pass/layer_ops`, `layer_trace` → `pub(crate)` or `pub(super)` |
| `struct OpenLayer` + pub fields | `renderer/layers.rs` | `scene_pass/layer_ops` → `pub(crate)` |
| `struct WgpuRenderer` + 14 `pub` fields | `renderer/mod.rs` | backend + renderer submodules + tests → fields `pub(crate)`, accessors for tests |
| `struct WgpuContext` + `pub` device/queue/surface/config/persistent/… | `context.rs` | renderer submodules + examples/tests → fields `pub(crate)`; expose `init_headless` + a readback helper |
| `struct ScenePassExecutor` + `pub` fields | `renderer/scene_pass/mod.rs` | constructed only in `renderer/scene.rs` → `pub(crate)`, fields private |
| `pub use pass_state::{apply_scissor, scissor_rect}` | `renderer/scene_pass/mod.rs:19` | used by `layer_ops`, `layer_trace`, `trace` → `pub(super)` |
| `enum Op` (all variants/fields public) | `command/mod.rs` | renderer only → `pub(crate)` |
| `struct Batch` + `pub` fields | `command/batch.rs` | renderer/scene_build only → `pub(crate)` |
| `struct CachedChunk`, `ChunkCache` + pub fields | `cache.rs` | renderer/scene_build only → `pub(crate)` |
| `struct MaterialPipelineEntry`, `EffectPipelineEntry` + pub fields | `material_pipeline.rs` | renderer/material_runner + create submodules → `pub(crate)` |
| `struct GlyphAtlas`, `GlyphRasterizer`, `GlyphKey`, … | `glyph/mod.rs` re-exports | command/text + renderer/scene_build + atlas → `pub(crate)` at crate root; keep `glyph` module private |
| `struct ImageCache`, `ImageGpu` | `image.rs` (module `pub mod image`) | command/sink + renderer/scene_build → `pub(crate)` |
| `struct Pipelines`, `RectVertex`, `GlyphVertex`, `ImageVertex` | `pipeline.rs` | renderer + command → `pub(crate)` |
| `GpuAllocation`, `GpuMemoryReport` | `report.rs` | all resource owners + test → `GpuAllocation` `pub(crate)`, keep `process_gpu_bytes`/report public |
| `pub mod cache/command/context/image/material_pipeline/pipeline/renderer` | `lib.rs` | only `create_backend`/`WgpuBackend` are needed by apps → make modules private and re-export the backend/present surface |

`layer_geometry` (`pub(crate) mod`) is the one correct example in this crate:
it is internal because it is implementation, and `renderer/mod.rs` uses it
directly.

### `riode-core`

| Item | Location | Used by |
|---|---|---|
| `Engine::scene_mut`, `Engine::begin_overlay` | `runtime/engine.rs:164,199` | extensions/frame_flow → intended for extension API, but exposes the whole `Scene`; keep the overlay API, make `scene_mut` `pub(crate)` and add `overlay_mut` |
| `OverlayPainter::scene` | `app/painter.rs:22` | extensions read the scene; provides no invariant → remove or return a read-only view |
| `PaintContext::command` raw push | `scene/context.rs:46` | primitives with custom command sequences → `pub(crate)`; primitive authors should use typed methods |
| `scene::snap::*` exports (`raster_cache_size`, `snap_rect_to_device`, `quantize_nths`, `settle_round`, `hairline_adjust`) | `scene/mod.rs:85-88` | mostly unused in-tree; `raster_cache_size` only the removed tiny-skia backend → delete or `pub(crate)` |
| `LayerId` on `SceneCommand` | `scene/command.rs:13-21` | no current backend consumer → remove or `pub(crate)` |
| `tree::{arena, binding, kind, node, state, router, invalidation, flags, cache}` | `tree/mod.rs` | macros + examples use them directly → move macro-only surface under `internal` (`#[doc(hidden)]`) and keep `NodeId`/`LayoutNode` public |
| `dsl::{core_props, leaf, leaf_def, reconciler, flip, …}` | `dsl/mod.rs` | macros + examples → `#[doc(hidden)] pub mod` or `internal` |
| `foundation::{layer_paint, material, effect, geometry}` all pub | `foundation/mod.rs` | types are needed; but `requires_isolation`, `underlay_outsets`, `DamageRing` are policy → keep data public, make policy `pub(crate)` at most |

### `riode-elements` / `riode-primitives`

| Item | Location | Used by |
|---|---|---|
| `riode-primitives::primitives::shadow::*` (18 public submodules) | `primitives/shadow/mod.rs` | internal CPU/GPU helpers + a few public types → keep `Shadow`, props, geometry public; make `math`, `blur`, `gauss`, `cpu`, `compute`, `atlas`, `rasterizer`, `ext_bridge`, `shadow_ext`, `api` private or `pub(crate)` |
| `compose_*_shader`, `Composed*Shader` | `primitives/foundation/composition.rs` | engine + primitives → move to a backend shader crate or `pub(crate)` behind a `wgpu` feature |
| `scroll::{clamp, gesture}` helpers | `riode-elements/src/scroll/` | `scroll/mod.rs` + sibling modules → `pub(super)`; `clamp.rs` imports `crate::g`/`crate::view` macros by crate root → use `super`/macro import |
| `text::glyph/layout/overflow/...` | `riode-elements/src/text/mod.rs` | internal to `text` + `config` → private submodules + re-export only `text()`/props |

A useful smell test: if the only consumer of a `pub` name is another file in
the same module folder, the item is private. If the only external consumer is
a test/example inside the workspace, `pub(crate)` plus a test-only accessor
is usually the right level.

## 36. Code in the wrong domain (module-level)

These are placement problems, not missing features. Each entry says what the
module currently knows and where the knowledge belongs.

### 36.1 `foundation` carries rendering strategy

- `foundation/geometry.rs`
  - `DamageRegion::MAX_RECTS`, the greedy merge heuristic, `ScrollShift`,
    `push_scroll_shift`, `expanded_without_blit`, `DamageRing`: damage and
    retained-pixel strategy in a geometry primitive.
  - Header says "2D spatial primitives, boundary tests, and damage tracking
    models" — two domains in one file.
- `foundation/layer_paint.rs`
  - `requires_isolation()` decides offscreen execution from paint data.
  - `underlay_outsets()` asks paint stages about pixels outside the box; that
    is a paint/bounds concern leaking into the paint value.
- `foundation/material.rs` / `foundation/effect.rs`
  - The `Stage`/`EffectStage` traits are WGSL + uniform-byte contracts. The
    header claims the contract is backend-neutral; it is not.
- `foundation/snapshot.rs`
  - A per-frame geometry table used by layout/runtime lives in `foundation`
    (the doc explains why handles need it, but it is runtime state, not a
    primitive).

### 36.2 `scene` carries presentation and raster policy

- `scene/snap.rs`: device snapping/quantization, `raster_cache_size`,
  `settle_round`. `raster_cache_size` has no in-tree consumer except the
  archived tiny-skia backend.
- `scene/settle.rs`: a per-node animation (`RectSettle`) that glides a
  desired rect into a displayed rect.
- `scene/context.rs`: `PaintContext` carries `resize_window` and
  `abs_origin_y` so paint can shape/settle text — layout inputs in paint.
- `scene/chunk.rs`: `settled`, `has_glyph_runs`, `content_complete`,
  `layer_id` encode backend replay/cache policy in the chunk type.
- `scene/command.rs`: `LayerId` is a cache key; `hash_commands` is a cache
  concern inside the command enum's module.
- `scene/sink.rs`: `lower_chunk` chooses `GlyphRaster::Aligned` vs
  `Transformed` (a rasterizer decision) while lowering display commands.
- `scene/stack.rs`: framing protocol; this one is a defensible shared
  contract (see §39).

### 36.3 `pipeline` carries backend strategy and presentation state

- `pipeline/damage.rs`:
  - `repair_scroll_overlays`, `scroll_viewport_node`, `expand_nested_shifts`
    reason about a retained-pixel blit (destination/source overlays, nested
    shifts) that the backend performs.
  - `resolve_spatial_and_damage` writes `last_painted_*`, `subtree_bounds`,
    `subtree_static` (state commit), while `pipeline/bounds.rs` also writes
    the same fields on a full-tree pass.
  - `DamagePlan::compute` takes `scale_factor` to decide whether a device
    blit is integral — a backend capability leaking into core geometry.
- `pipeline/compile/hierarchy.rs`:
  - Sets `content_complete = false` with a comment about how consumers replay
    chunks; the compiler bakes backend replay semantics into content flags.
  - Calls `node.rect_settle.observe(...)` during display-list recording (an
    animation step inside compile).
- `pipeline/compile/context.rs`:
  - Reads `retained_chunk`, `settled`, `has_glyph_runs`, `content_complete`,
    and `paint.subtree_bounds` (produced by the damage pass) to decide replay.
    Compile depends on damage-pass side effects; the passes are not
    independently orderable.

### 36.4 `runtime` and `app` carry rendering/presentation/input

- `runtime/engine.rs`: one type owns layout size, scale factor, background,
  damage ring, pending damage, preserved canvas, overlay base, pointer input,
  key/wheel queues, selection/clipboard, focus, clock/time scale, hot reload,
  node queries, scene access, background-change damage, and panic recovery.
- `app/painter.rs`: extensions inject raw `SceneChunk`s into the compiled
  scene; bounds are caller-supplied; overlay lifecycle is repaired later by
  `Engine::begin_overlay`.
- `app/runner/frame_flow.rs`: constructs a backend-specific `EngineDamage`
  resolver every frame (`DamageResolver`/`damage_for_age`) that the WGPU
  backend ignores; builds `Present`; injects overlays; bad-frame skip.
- `app/runner/backend.rs`: the `Backend`/`Present` contract still contains a
  swapchain buffer-age model and a scanline post-process hook for backends
  that no longer exist in the workspace.

### 36.5 `riode-engine-wgpu` carries paint semantics

- `renderer/scene.rs`: chooses `clear` from "damage empty", emits damage base
  quads with the background color, and decides how stale layer regions are
  erased. That is presentation policy expressed as renderer control flow.
- `renderer/scene_build.rs`: chunk selection, repaint-clip construction,
  backdrop full-replay policy, atlas-generation validation, cache lookup,
  replay, fresh emission, and upload interaction in one module.
- `renderer/init.rs::resize`: device resize, scratch recreation, GPU booking,
  ortho shadow invalidation, blit bind-group rebuild, `clear_next`, chunk
  cache clear, layer pool clear. Resource lifecycle and cache invalidation
  policy in one function.
- `context.rs`: instance/adapter/device/surface/config/persistent target **and**
  startup-phase timing **and** GPU byte booking **and** deferred-configure
  policy.
- `backend.rs`: present policy + scale-change cache invalidation +
  culling-set construction + renderer internals (`renderer.chunks.clear()`,
  `renderer.layers.clear()`).

### 36.6 Duplicated ABI/policy across crates

| Knowledge | In core/primitives | In engine | Risk |
|---|---|---|---|
| `ElementGeo` / uniform layout | WGSL struct + `write_uniforms` byte offsets | `min_binding_size: 48`, `size: 48` | silent field reorder breaks rendering |
| Effect geo | WGSL struct | `min_binding_size: 32`, `size: 32` | same |
| Bind group indices | generated `@group/@binding` | set in `pipeline/create`, `material_runner`, `effect.rs` | index change requires 3 edits |
| Dynamic uniform alignment | `write_uniforms` sizes | `alloc_uniform_offset` 256 stride | mismatch wastes or overruns |
| `dpr` semantics | primitives multiply by `geo.dpr` | backend computes `region/dpr` | two coordinate contracts |
| Layer isolation | `requires_isolation` | `begin/end_layer` execution | policy spans paint and renderer |

---

## 37. Functions that reach beyond their responsibility

Definition: the function's name/intent describes one job, but its body touches
state or rules owned by another module. These are "interface leaks"; the
boundary audit above found them by following imports and fields.

| Function | Location | Reaches into | Why it leaks |
|---|---|---|---|
| `Engine::set_background` | `runtime/engine.rs:156` | `pending_damage`, viewport | a setter for a color decides full-repaint damage (renderer policy). A caller changing theme pays for a full repaint whether or not it wants one. |
| `Engine::begin_overlay` | `runtime/engine.rs:199` | `scene.chunks`, `overlay_base` | overlay lifecycle is encoded in the engine; extensions can append chunks with no contract. |
| `Engine::collect_dirtied_layers` | `runtime/engine.rs:1085` | `LayerId`, ancestor walk, `FrameReport` | per-frame work for a backend layer cache that no longer consumes it. |
| `Scene::push_chunk` | `scene/scene.rs:41` | `hash_commands`, cache policy | a container computes the content hash used by backends. |
| `Scene::clear` | `scene/scene.rs:68` | `cmd_pool`, `Arc::get_mut`, capacity cap | memory management policy inside a display-list container. |
| `SceneChunk::rebase_to_local` | `scene/chunk.rs:146` | command mutation + content hash | a value type rewrites its own command stream and memoizes a cache key. |
| `DamageRegion` methods | `foundation/geometry.rs:244-390` | blend of geometry + retained-blit + frame-age strategy | a primitive with two owners. |
| `LayerPaint::requires_isolation` | `foundation/layer_paint.rs:71` | renderer execution plan | paint data dictates offscreen use. |
| `Atlas::insert` | `glyph/atlas.rs:309` | atlas map, shelf cursor, full repack (`flush` + `write_texture`), pending uploads | a lookup/insert issues GPU work and mutates the entire atlas. |
| `ImageCache::get_or_insert` | `image.rs:91` | eviction loop, byte budget, upload, mip generation, LRU | a getter is a memory manager, uploader, and LRU. |
| `GlyphRasterizer::raster_exact_scaled` | `glyph/raster.rs:126` | rasterization + bitmap cache + font retention (`retain_font`) | read-only-sounding raster method mutates caches and pins foreign lifetimes. |
| `emit_text` | `command/text.rs:15` | motion heuristic (`text_motion`), per-glyph raster, atlas insert, subpixel math, vertex emit, op merge | text emission owns animation inference and atlas allocation. |
| `rasterize_chunks` | `renderer/scene_build.rs:46` | chunk selection, cache key, atlas generation, image cache, repaint clip, replay/emit | selection, caching, and raster scheduling are one function. |
| `render_scene_offscreen_inner` | `renderer/scene.rs:48` | clear decision, stale layers, base quads, repaint list, atlas flush, uploads, encoder, passes, blit, counters | a top-level orchestrator that also encodes every low-level step inline. |
| `MaterialRunner::draw_surface_with_geo` | `material_runner.rs:64` | shader composition, pipeline cache, uniform ring allocation, `write_buffer`, bind groups, draw | compiler + allocator + binder + emitter. |
| `MaterialRunner::draw_effect` | `material_runner/effect.rs:11` | same + creates a fresh bind group per call | also creates GPU objects per draw (should be cached). |
| `execute_begin_layer` / `execute_end_layer` | `scene_pass/layer_ops.rs:13,126` | layer pool, texture copy, render pass creation, material/effect dispatch, tracing | layer geometry, resource pooling, and draw recording are interleaved. |
| `ScenePassExecutor::execute` | `scene_pass/mod.rs:39` | op dispatch + per-arm wgpu pass setup + cache resets + layer stack | a dispatcher that also implements each arm's low-level mechanics. |
| `WgpuBackend::present` | `backend.rs:105` | surface acquire (via renderer), scale-change cache clears, culling set, scroll shifts, present stats | backend pokes renderer caches and builds core damage input. |
| `WgpuRenderer::resize` | `renderer/init.rs:206` | device, scratch, booking, ortho shadow, blit bind group, cache invalidation | resource lifecycle + cache policy. |
| `WgpuContext::init` | `context.rs:217` | instance, surface, adapter, device, caps, format, config, persistent texture, booking, startup phases | a god-init. |
| `compile_stacking_context` | `pipeline/compile/context.rs:13` | cache validity, replay, scene push, command emit, hash, retention, recursion | a recursive compiler that also owns cache policy and retention. |
| `resolve_spatial_and_damage` | `pipeline/damage.rs:319` | geometry, scroll strategy, damage, static proof, tree writes, recursion | 276 lines spanning four layers. |
| `OverlayPainter::record` | `app/painter.rs:26` | raw `SceneChunk` push, caller-supplied bounds | extensions bypass culling/hash/damage invariants. |
| `frame_flow::present_one` | `app/runner/frame_flow.rs:17` | resize/scale, engine frame, overlays, damage, backend present | frame orchestration reads/drives every subsystem inline. |

A useful diagnostic for "reaches beyond": if changing a private field in
`WgpuRenderer` breaks `backend.rs`, or changing a paint value changes whether
the renderer opens a layer, the abstraction is inverted.

## 38. SLAP violations (single level of abstraction per function)

A SLAP violation is recognizable by lines that read like a summary ("run the
frame passes", "present the frame") sitting directly next to lines that read
like plumbing ("advance the damage ring", `enc.begin_render_pass`,
`format_args!`). The fix is always the same: name the low-level step, move it
to a helper, and keep the orchestrator at one verb level. The functions below
are ranked by size × cross-domain reach.

### 38.1 `Engine::frame` — `runtime/engine.rs:572-713` (142 lines)

**High-level lines:** `run_frame_passes(...)`, `FrameReport { … }`.
**Low-level lines:** `self.scheduler.clock.tick()`,
`self.dispatch_queued_events()`, `self.damage_ring.advance()`,
`pending_damage` merge loop, `pending_preserved_canvas_rect.take()`,
`catch_unwind` setup, panic-message formatting, `staged_reload_error`,
`overlay_base` update, hot-reload report completion, multiple
`frame_trace::event` format blocks.

It reads as "do a frame", but also implements tick ordering, damage-ring
plumbing, panic containment, overlay bookkeeping, and hot-reload reporting.
Split into `begin_frame()` (age resize window, drain hot reload, tick clock,
dispatch input, advance damage, merge pending), `run_passes()`,
`finish_frame()` (overlay base, report, errors), with `frame()` as ~15 lines of
sequence.

### 38.2 `run_frame_passes` — `runtime/frame.rs:17-297` (281 lines)

**High-level:** the pass sequence react → layout → damage → compile → commit.
**Low-level:** `begin_geometry_frame`, publishing the watched-geometry
snapshot into `GeometrySnapshot`, `drain_paint_after_layout`,
`arena.bump_tx_frame`, inline `DamagePlan::compute` + scrolling shift copy,
idle `unsettled_content_bounds` scan, `CompileResult::compile`, inline
`commit_painted_bounds`, and a large `tracing::debug!`/`frame_trace` block.

The pass *order* is the interesting part; the body also implements geometry
publication, the idle-settle backstop, damage→frame-damage copying, and
diagnostics. Decompose into `pass_react`, `pass_layout`, `pass_publish`,
`pass_post_layout`, `pass_damage`, `pass_compile`, `pass_commit`, and
`pass_report`, then a sequence list. This also makes the passes individually
profileable and reorderable.

### 38.3 `AppConfig::run` — `app/mod.rs:45-207` (163 lines)

**High-level:** build the window, engine, backend, extensions, run the loop.
**Low-level:** `EventLoopBuilder::with_user_event`, winit window builder,
startup-phase timing, `std::process::Command::new("blaze")` detection, dev
console wiring, hot-reload runner selection, the entire event-loop closure
(pointer dispatch, cursor icon, extension hooks, resize/scale, redraw,
clipboard sync, console keys, idle pacing), and logging setup.

Two levels of abstraction are intertwined: application composition and
platform event plumbing. Split into `build_window()`, `build_engine()`,
`build_backend()`, `install_extensions()`, `handle_window_event()`,
`handle_redraw()`, and `run_loop()`. The event closure becomes a small
dispatcher; hot-reload detection becomes an extension factory concern.

### 38.4 `present_one` — `app/runner/frame_flow.rs:17-121` (105 lines)

**High-level:** "tick the engine, inject overlays, present".
**Low-level:** physical→logical rounding and `set_scale_factor`,
`backend.resize`/`engine.resize`, panic-frame skip, overlay-base truncation,
`OverlayCaps` construction, per-extension `render_overlay`, extra-damage
collection, `EngineDamage` construction, scanline adapter creation,
`Present { … }`, report matching, timing update.

Split `sync_viewport_and_scale`, `engine_frame`, `inject_overlays`,
`collect_damage`, `present`, and keep the function as a visible four-step
pipeline. It will also make the "skip present after panic" rule a named step
rather than a mid-function early return.

### 38.5 `WgpuRenderer::render_scene_offscreen_inner` — `renderer/scene.rs:48-201` (154 lines)

**High-level:** "render the scene offscreen".
**Low-level:** deciding `clear` from damage, taking `stale_root_layers`,
converting device stale rects back to logical, building `repaint` and
`repaint_clips`, `emit_damage_base`, `atlas.flush`, `upload_vertex_buffers`,
creating an encoder, constructing `ScenePassExecutor` with nine fields,
beginning the blit pass, `queue.submit`, and filling `RendererCounters`.

The policy ("clear if nothing to preserve", "erase stale layers") is in the
middle of GPU plumbing. Split `decide_clear_and_repaint`, `rasterize_and_upload`,
`encode_scene`, `blit_to_swapchain`, `build_counters`. This function is also
where a future render graph would attach.

### 38.6 `rasterize_chunks` — `renderer/scene_build.rs:46-227` (182 lines)

**High-level:** "rasterize the chunks that intersect damage".
**Low-level:** per-chunk viewport cull, `chunk_key` construction
(scale_q16, exact scale, clips, repaint clip), `Chunks::get/insert`,
`atlas.generation` checks, backdrop `rebuild_all` scan, repaint-clip
construction, clip-stack pushes/pops, cached replay vs fresh `emit_chunk`,
`CachedChunk::new` with four slice offsets, and per-frame trace formatting.

This mixes selection (which chunks), identity (cache key), cache IO
(hit/insert), and emission (record). Split `select_chunks`, `chunk_key`,
`replay_or_emit`, `cache_chunk`, and a `RepaintPlan` type. It will also remove
the manual push/pop symmetry that currently must be repeated for every exit.

### 38.7 `ScenePassExecutor::execute` — `renderer/scene_pass/mod.rs:39-301` (263 lines)

**High-level:** "execute the ordered ops".
**Low-level (per arm):** beginning the persistent pass, `apply_scissor_cached`,
`apply_pipeline_cached`, `apply_bind_group_cached`, `set_vertex_buffer`,
`draw`, layer pass creation, stack manipulation, cache resets, tracing.

A dispatcher should dispatch. Move each op family into `exec_base`,
`exec_glyphs`, `exec_images`, `exec_surface`, `exec_begin_layer`,
`exec_end_layer`, each with a small struct of the state it touches (a
`PassState` owning `last_scissor/last_pipeline/group0/group1`). Today the
state is four locals threaded through every arm, which is why each arm repeats
the cache-reset ritual.

### 38.8 `resolve_spatial_and_damage` — `pipeline/damage.rs:319-594` (276 lines)

**High-level:** "resolve this node's geometry and add its damage".
**Low-level:** transform composition (`parent_tx × translate × local_tx`),
projection via `compute_paint_bounds`, static-subtree proof (`subtree_static`,
dirty masks, last-painted equality), scroll fast-path (strips, overlay repair,
nested shifts), `next_clip`/`next_viewport` threading, recursion, old/new
comparisons, and writes back into `state.paint.*`.

At least four abstraction levels share one body. Split:
`project_node_bounds`, `is_frozen_static`, `try_scroll_shift`,
`emit_node_damage`, `commit_visit_bounds`, and `walk_children`. The scroll
strategy block alone (≈50 lines) is a separate policy object.

### 38.9 `compile_stacking_context` — `pipeline/compile/context.rs:13-186` (174 lines)

**High-level:** "compile one stacking context in painter's order".
**Low-level:** replay-validity checks (`is_clean`, `clips_match`, `stale`,
`replay_complete`), constructing `SceneChunk`, setting `trace_owner`/clips,
calling `compile_node_hierarchy`, `rebase_to_local`, counting drawing
commands, storing `retained_chunk`, and recursing into negative/positive z.

The ordering recursion is the intent; cache validity, chunk construction,
retention, and counting are details. Split `replayable_chunk` (a predicate),
`fresh_chunk`, `retain_chunk`, `recurse_z`, and keep the function as the
painter's-order skeleton.

### 38.10 `MaterialRunner::draw_surface_with_geo` / `draw_effect` — 88 and 134 lines

**High-level:** "draw a composed material/effect".
**Low-level:** compose WGSL, look up/create a pipeline, allocate a dynamic
geometry offset (256 B), `queue.write_buffer` of an 11-float array, allocate a
uniform offset, write uniform bytes, create/select bind groups, transmute
pass/pipeline references, set pipeline/bind groups/vertex buffer, draw. In
`draw_effect`, it also creates a fresh texture bind group every call.

Split `MaterialCompiler::get(paint)` (composition + pipeline), `UniformArena`
(offsets + one write), `MaterialBinder` (groups), and `DrawCall`. This is both
SLAP and the fix for per-draw uniform writes/pipeline creation in Part I
§7.2/§10.

### 38.11 `emit_text` — `command/text.rs:15-129` (115 lines)

**High-level:** "emit one placed glyph run".
**Low-level:** hashing run identity (`Arc::as_ptr ^ origin bits`) to detect
vertical motion across frames, per-line/per-glyph loops, per-glyph
`raster_exact_scaled`, atlas `get`/`insert_from_coverage`, subpixel phase
math (`quantize_quarter`/`quantize_y`), atlas UV→vertex mapping, six vertex
pushes per glyph, and `push_glyph_run(6, true)` per glyph.

Split `motion_state(run)`, `for_each_glyph_quad(run, |quad| …)`,
`GlyphAtlas::entry_for(glyph, phase, scale)`, and `push_quads`. The motion
heuristic is also a frame-history policy that belongs in a placement/animation
layer, not in the text emitter.

### 38.12 `execute_begin_layer` / `execute_end_layer` — 111 / 87 lines

**High-level:** "open/close a layer".
**Low-level:** slot allocation (`ensure_slot`/`ensure_backdrop`), backdrop
copy bounds, trace snapshots, starting a render pass with `LoadOp::Clear`,
drawing underlay/surface, reading `stack.last()` for parent textures, beginning
a composite pass, choosing composite vs effect, creating effect bind groups.

Split `LayerTarget::open` (pool + copy), `LayerPass::draw_content`,
`LayerComposite::encode`. This also makes the backdrop-slot and region-bounds
decisions testable without a `wgpu::Device`.

### 38.13 `WgpuContext::init` — `context.rs:217-317` (101 lines)

**High-level:** "create the GPU context".
**Low-level:** instance flags, surface creation, adapter enumeration/scoring,
device request, capability query, format/present/alpha selection, surface
configuration, persistent texture creation, GPU booking, startup-phase timing.

Split `create_instance_surface`, `select_adapter`, `request_device`,
`configure_surface`, `create_targets`, `record_startup`. The startup timing
is an app diagnostics concern and should be returned, not accumulated on the
device container.

### 38.14 `GlyphAtlas::insert` + `repack` — 42 + 67 lines

**High-level:** "get or insert this coverage bitmap".
**Low-level:** map probe, shelf cursor update, full repack (iterate live
cells, rebuild a 4 MiB staging image, `queue.write_texture` the whole atlas),
pending-upload queue, map insert, generation bump.

A read-ish `insert` can trigger a **whole-atlas GPU upload**. Split
`reserve_cell`, `enqueue_upload`, and an explicit `repack_if_needed(queue)`
called at a frame boundary by the renderer. This is also the Part I §8
correction (no repack mid-frame).

### 38.15 `ImageCache::get_or_insert` — `image.rs:91-119` (29 lines)

**High-level:** "get or upload this image".
**Low-level:** key by `Arc::as_ptr`, LRU touch, eviction loop
(`MAX_CACHED_IMAGES`, `MAX_IMAGE_BYTES`), upload with CPU mip generation,
byte accounting.

Shorter, but same pattern: a lookup owns eviction and allocation. Split
`ImageCache::evict_to_fit`, `ImageUploader::upload_with_mips`, and keep the
lookup at "hit else upload" level.

### 38.16 The event-loop closure — `app/runner/mod.rs:81-196`

The `event_loop.run(move |event, elwt| …)` closure handles: pointer dispatch,
cursor icon, extension event hooks, resize/scale, close/escape, redraw
(extension update + window + `present_one` + exit check + timing + redraw
policy + clipboard), user events (console commands), idle pacing, resume.
It is a closure, so it escapes the function-length heuristics, but it is a
multi-level function: a `match` whose arms contain application policy.

Extract `on_window_event`, `on_redraw`, `on_user_event`, `on_about_to_wait`.
Each becomes a named function with one level of abstraction; the closure
becomes a 10-line router.

---

## 39. SLAP-clean exemplars already in the tree (copy these patterns)

Good boundaries exist; naming them helps avoid a "rewrite everything" reading.

1. **`command/mod.rs`**: private `mod batch/draw/sink/text;` with only
   `pub use batch::Batch; pub(crate) use sink::ChunkResources;` and `pub enum
   Op`. The op type is the facade; the emitters are hidden. This is exactly
   the module pattern the brief asks for, minus the `imports` gatherer.
2. **`material_pipeline/create.rs`**: `mod effect; mod material;` +
   `pub(super) use …` — implementation detail correctly scoped to the parent.
3. **`layer_geometry`** (`pub(crate) mod`): internal by construction; a model
   for engine internals.
4. **`scene_pass/pass_state.rs`**: three small, single-purpose cached setters
   (`apply_scissor_cached`, `apply_pipeline_cached`, `apply_bind_group_cached`)
   + pure `scissor_rect`. The problem is that `execute` does not use them as a
   `PassState` object; the helpers themselves are well factored.
5. **`scene/sink.rs::lower_chunk`**: a clean dispatcher over `SceneCommand`;
   it computes a transform and delegates to `SceneSink` methods. (Its one
   leak is choosing `GlyphRaster`.)
6. **`LayerPool::ensure_slot` / `ensure_backdrop`**: 26 lines, one job, uses
   `make_filter_slot` as a helper. The only issue is `make_filter_slot` being
   public.
7. **`DamageRegion::push`**: long-ish but one level (merge rects); the leak is
   the policy it encodes, not its internal structure.
8. **`snap.rs` helpers**: pure functions with a documented policy. Keeping the
   policy in core is defensible (see Part II §18); they are not SLAP
   violations because they do one thing at one level.

The practical rule: **orchestrators should read like a table of contents; leaf
helpers should read like a formula.** Today several orchestrators contain
formulas.

## 40. The three requested reports, consolidated

### Report A — files other than `mod.rs` importing outside their module

**Status: pervasive.** 161 non-`mod.rs` files contain 519 `use crate::…` lines
that point outside their own module folder. The worst modules are:

| Crate | Module | Offending files / total | Lines |
|---|---|---:|---:|
| core | `dsl` | 16 / 17 | 61 |
| core | `runtime` | 8 / 12 | 33 |
| core | `layout` | 10 / 10 | 26 |
| core | `tree` | 11 / 14 | 19 |
| core | `pipeline/compile` | 4 / 5 | 15 |
| engine | `renderer` | 5 / 10 | 17 |
| engine | `command` | 4 / 4 | 12 |
| primitives | `primitives/shadow` | 11 / 18 | 15 |
| elements | `scroll` | 4 / 6 | 7 |

There is **no `imports` module** to gather dependencies, and `mod.rs` files
mostly do not import on behalf of their children either. The files that are
clean are typically tiny leaf modules (`render`, `foundation/light`, `text`’s
outward imports) or modules whose children are already private and
re-exported (`command`, `material_pipeline/create`).

### Report B — external uses reaching into another module's internals

Two classes:

**B1. Private/restricted submodule reached by crate path (sibling leak):**
- `app/runner/frame_flow.rs` → `crate::app::runner::adapters` (private module)
- `reactive/id.rs` → `crate::reactive::scope_identity` (`pub(crate)` module)

**B2. De-facto internals used through the public path because everything is
`pub mod`:**
- `examples/*` → `riode::scene::context::PaintContext`,
  `riode::tree::binding::{NodeBindings, DynamicBindings}`,
  `riode::dsl::leaf::{LeafProps, LeafDef}`,
  `riode::tree::kind::{LeafChange, MeasureCtx}`,
  `riode::runtime::frame_trace`.
- engine examples/tests → `riode_engine_wgpu::context::WgpuContext`,
  `…::renderer::{WgpuRenderer, readback::ReadbackBuffer}`,
  `…::report::process_gpu_bytes` (three levels deep).
- `riode-primitives` internal code → `crate::shadow::…` (its own sibling
  tree, reachable only via the root glob re-export).
- engine siblings → `crate::renderer::buffers|layers|material_runner`,
  `crate::glyph::atlas|raster`, `crate::material_pipeline::create::…`.

The facade is not curated, so "internal" is only a convention. Renaming a
three-level implementation file breaks first-party examples and tests.

### Report C — `pub` items that only siblings need

Already tabulated in §35; the highest-count groups:

- `riode-engine-wgpu`: `Op`, `Batch`, `CachedChunk`/`ChunkCache`,
  `MaterialPipelineEntry`/`EffectPipelineEntry`, `GlyphAtlas`,
  `GlyphRasterizer`, `ImageCache`, `Pipelines`, `StagingBuffers`,
  `LayerSlot`/`OpenLayer`, `ScenePassExecutor` fields, `WgpuRenderer`/
  `WgpuContext` fields, `make_filter_slot`, `apply_scissor`/`scissor_rect`.
- `riode-core`: `Engine::scene_mut`, `PaintContext::command`,
  `OverlayPainter::scene`, unused `scene::snap` exports, `tree`/`dsl`
  macro-internals, `LayerPaint` policy methods.
- `riode-primitives`: 36 public modules with zero private modules
  (`shadow::{math,blur,gauss,cpu,compute,atlas,rasterizer,…}`).
- `riode-elements`: `scroll::{clamp,gesture}` and `text` internals.

The correct visibility is usually:
- `pub(super)` when the consumer is a sibling under the same parent
  (e.g. `renderer::layers` → `renderer::scene_pass`),
- `pub(crate)` when the consumer crosses module parents inside the crate
  (e.g. `backend` → `renderer` fields),
- `pub` only for the crate facade (`WgpuBackend`, `create_backend`,
  `process_gpu_bytes`, engine `Backend`/`Present` contract).

---

## 41. Target import architecture and migration mechanics

### 41.1 The module template

For a module folder `widget/`:

```rust
// widget/mod.rs — the only file allowed to know the outside world.
mod imports {
    pub(super) use crate::foundation::{Point, ResolvedRect};
    pub(super) use crate::scene::SceneCommand;
    pub(super) use crate::reactive::Signal;
}

mod data;
mod layout;
mod paint;

pub use data::WidgetData;      // deliberate public surface
pub(crate) use layout::WidgetLayout; // crate-internal surface
```

```rust
// widget/data.rs
use super::imports::*;         // no crate:: paths that leave `widget`
```

Outside code uses `crate::widget::WidgetData`, never
`crate::widget::data::WidgetData`. If an outside module needs
`WidgetLayout`, that is a signal that either the type should move up or the
facade should re-export it.

### 41.2 Three visibility tiers per module

1. **Public facade** (`pub use`) — what other crates (and `prelude`) use.
   Engine: `create_backend`, `WgpuBackend`, `report::process_gpu_bytes`.
   Core: `foundation`, `scene` types, `Engine` methods used by integrations.
2. **Crate surface** (`pub(crate)`) — cross-parent collaborators inside the
   crate (e.g. `WgpuRenderer` accessors used by `backend.rs`, `GlyphAtlas`
   used by `scene_build`).
3. **Sibling surface** (`pub(super)`) — one parent below the module facade
   (e.g. `LayerSlot`, `OpenLayer`, `scissor_rect`, `MaterialPipelineEntry`).

### 41.3 Mechanical migration (safe order)

1. **Narrow visibility without moving files.**
   Change `pub` → `pub(crate)` on engine internals (start with the table in
   §35), then `pub` → `pub(super)` for same-parent siblings. Add re-exports
   in the relevant `mod.rs` for anything external actually uses, and update
   examples/tests to the facade. This is compiler-checked and behavior-free.
2. **Close the module tree.**
   Change `pub mod` → `mod` in `lib.rs`/`mod.rs`, re-exporting the intended
   surface from `mod.rs`. Do it per crate, engine first. Keep macro-facing
   modules under `#[doc(hidden)] pub mod internal` (core) instead of exposing
   `tree`/`dsl` internals.
3. **Introduce `imports` modules, one folder at a time**, starting with the
   five worst: `renderer`, `dsl`, `runtime`, `layout`, `primitives/shadow`.
   Rewrite leaf imports mechanically (`use crate::X` → `use super::imports::*`
   where `X` is outside the folder), then compile. A script can do the first
   pass; manual review handles name collisions.
4. **Delete/move residue** (`scene::snap` dead exports, `LayerId`,
   `FrameReport.layers`, `DamageResolver` if unused) so the new surface is
   smaller.
5. **Then do the behavioral refactors** (Part I/II): direct overlay,
   single paint-history owner, damage strategy split, paint ABI extraction.

### 41.4 What not to do

- Do not introduce `imports` modules for every leaf path *before* closing the
  module tree: `use super::imports::*` over a fully public tree hides the same
  coupling behind one level of indirection.
- Do not make everything `pub(crate)` blindly: external integrations
  (`examples`, `bench`, custom primitives) need a real facade; add explicit
  re-exports first.
- Do not move `SceneStack`/`snap` to the backend just to satisfy purity; they
  are shared protocols with a documented rationale (Part II §18).

---

## 42. Prioritized boundary cleanup backlog

Ordered by safety × payoff. None of these is a behavior change until item 8.

| # | Action | Files | Risk | Payoff |
|---|---|---|---|---|
| 1 | `make_filter_slot` → private; `LayerSlot`/`OpenLayer` fields → `pub(super)`; `apply_scissor`/`scissor_rect` → `pub(super)` | `renderer/layers.rs`, `scene_pass/mod.rs` | Tiny | Demonstrates the rule; shrinks engine API |
| 2 | `WgpuRenderer`/`WgpuContext` fields → `pub(crate)`; add accessors for tests; re-export a test/readback facade | `renderer/mod.rs`, `context.rs` | Small | Stops backend from poking caches; test surface explicit |
| 3 | `Op`, `Batch`, `CachedChunk`, `ChunkCache`, `Pipelines`, `MaterialPipelineEntry`, `GlyphAtlas`, `ImageCache` → `pub(crate)` | engine crate | Small | Engine public API becomes `create_backend`/`WgpuBackend`/report |
| 4 | `lib.rs` engine modules → `mod` + curated `pub use`; keep `layer_geometry` pattern | engine `lib.rs` | Small | Compile-enforced engine boundary |
| 5 | Core `tree`/`dsl` macro surface → `#[doc(hidden)] pub mod internal` re-exports; examples use the facade | core `lib.rs`, examples | Medium | External users stop depending on internals |
| 6 | `riode-primitives` shadow submodules → private + re-exports of `Shadow`, props, geometry | primitives | Small | 18-module surface down to the real types |
| 7 | Delete residue (`raster_cache_size`, dead snap exports, `FrameReport.layers`, `LayerId` if unused, unused `DamageResolver` path) | core/engine | Small | Less per-frame work, less vocabulary |
| 8 | Split the SLAP offenders in §38 (`Engine::frame`, `run_frame_passes`, `present_one`, `render_scene_offscreen_inner`, `rasterize_chunks`, `execute`, `resolve_spatial_and_damage`, `compile_stacking_context`, `draw_*`, `emit_text`, layer ops, `WgpuContext::init`) | core/engine | Medium | Makes Part I/II refactors local; profiling per pass |
| 9 | Introduce `imports` modules in the five worst folders | core/engine | Medium | Dependency direction visible in one file per module |
| 10 | Move paint ABI/plan and damage/scroll strategy out of core (Part II) | multiple | Large | Unlocks precompiled pipelines, direct overlays, tiles, threads |

Items 1–4 are mechanical and can land immediately; 5–7 are mostly mechanical
but touch examples/tests; 8 is a read-only decomposition that should precede
any behavioral change; 9–10 are the architectural extraction.

---

## 43. Guardrails to keep the boundary from re-leaking

- **Lints:** enable `unreachable_pub`, `private_interfaces`,
  `private_bounds`, and `missing_docs` for the crate facades. These do not
  enforce the `imports` pattern, but they catch `pub` items that cannot be
  named from outside and public functions exposing private types.
- **Custom CI check (cheap):** for every directory with a `mod.rs`, fail if a
  non-`mod.rs` file contains a `use crate::` path whose first segment is not
  the directory's own module path (the exact rule in the brief). The analyzer
  used for §33 is ~50 lines of Python and can run in CI.
- **Public API snapshot:** `cargo public-api` (or a rustdoc JSON diff) in CI to
  make accidental exports visible. Starting now, the engine's diff would be
  dominated by internals; after items 1–4 it becomes meaningful.
- **Module tree review:** `cargo modules generate tree --with-types` on
  `riode-engine-wgpu` and `riode-core`; review when a new `pub mod` appears.
- **SLAP heuristic:** flag functions over ~80 lines in `runtime`, `app`,
  `renderer`, `pipeline` (allowlist parser/dispatchers). A soft CI warning is
  enough; the risky metric is "wgpu::/queue::/format! appears in a function
  that also calls a pass-level helper".
- **Domain words in imports:** a grep for `wgsl`, `uniform`, `binding`,
  `dpr`, `swapchain`, `device` in `foundation`/`scene`/`layout` should be
  reviewed; each hit is either an adapter type or a leak.
- **Field access rule:** no `pub` fields on resource owners. Mutating a cache
  goes through a named method (`invalidate_device_space`, `clear_glyphs`), so
  the reason is recorded and the invariant is in one place.

---

## 44. Appendix — inventory and limits

**Raw counts (non-`mod.rs` files only):**

| Crate | external `use crate::` lines | files |
|---|---:|---:|
| riode-core | 390 | 104 |
| riode-elements | 56 | 22 |
| riode-primitives | 21 | 13 |
| riode-engine-wgpu | 52 | 22 |

**Module declarations:** core 164 pub / 3 restricted / 2 private; elements 39
/ 1 / 5; primitives 36 / 0 / 0; engine 20 / 1 / 14.

**SLAP sizes measured** (start line → closing brace): `Engine::frame` 142,
`run_frame_passes` 281, `AppConfig::run` 163, `present_one` 105,
`render_scene_offscreen_inner` 154, `rasterize_chunks` 182,
`ScenePassExecutor::execute` 263, `resolve_spatial_and_damage` 276,
`compile_stacking_context` 174, `draw_surface_with_geo` 88,
`draw_after_children` 85, `draw_effect` 134, `emit_text` 115,
`execute_begin_layer` 111, `execute_end_layer` 87,
`WgpuContext::init` 101, `Atlas::repack` 67.

**Limits of this pass:** the import analyzer classifies a path as "internal"
by walking private module declarations in `mod.rs`; it does not resolve
`pub use` through aliases or type-level re-exports perfectly, and it does not
attribute macro-generated code to its generator. The per-function SLAP
assessment is manual on the largest/most cross-domain functions, not an
exhaustive scan of every body. The counts are stable enough to prioritize the
work; treat exact numbers as approximate.
