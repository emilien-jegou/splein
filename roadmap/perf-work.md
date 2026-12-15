# Frame performance and responsiveness

Investigate responsiveness under load before changing the architecture. Priorities are local to this
feature; AppKit parity is not assumed. Preserve meaningful state transitions while allowing obsolete
visual representations to be skipped.

Shared publication, generation, resource-budget and differential-correctness contracts live in
`render-architecture.md`; spatial workload and representation work lives in `canvas.md`.

Complexity estimates include correctness work: **S** bounded subsystem, **M** existing seams across
modules, **L** cross-crate/ownership changes, **XL** new cross-platform architecture.

## p1

- [ ] ⚡ **Spend the GPU's headroom instead of the CPU's [M]** — the suite now measures both halves of
  every frame, and they are not close: at 2 048 boxes covering a full window the GPU takes **0.19 ms**
  (`plain`) to **0.35 ms** (`shader`, a 64-iteration dependent fragment chain) while the frame costs
  **7.94–8.09 ms** of CPU. That is a ratio of roughly **40:1 against the GPU**, and it reframes four
  decisions this file has been carrying one at a time, because in each of them the CPU is spending
  work to economise the resource that is idle.
  - **Damage precision.** `edit_latency.type_tail` at 8 000 rows: the damage walk (`frame.spatial_ns`)
    costs **3.21 ms** and visits **8 004 nodes** to keep the repaint small, while `frame.scene_ops` is
    **77** and the raster it protects is **1.24 ms**. Precise damage buys *pixels*, and pixels are the
    thing there are forty of. Over-damaging is always safe (the unsound direction is pruning), so
    "walk unless the walk would exceed K nodes, then damage the viewport" looks like a cheap policy
    this data supports — and it is a smaller change than the rect epoch the item below carries.
    - **Checked, and it is not cheap: the walk is not only accumulating damage.** `resolve_spatial_
      and_damage` (`pipeline/damage.rs:540`) writes three memos per node it enters —
      `last_painted_bounds`, `last_painted_flow`, `subtree_bounds` (`damage.rs:641-645`) — and the
      first two are what the *paint-only* path diffs on the next frame while the third is the chunk
      bound the scene build culls against. Bailing out mid-walk therefore buys nothing: the memos
      still have to be written or the next frame damages from a stale position and culls with a stale
      bound, which is the unsound direction. Over-damaging is safe; *under-maintaining* is not. The
      cap is only reachable once memo maintenance stops being a full walk — the moved-subtree witness
      (a rect epoch) the item below already asks for, which is what makes the two findings one item
      rather than two.
  - **Isolation for alpha.** An `opacity=` layer is two CPU passes and an effect draw per box at ~0.1 ms
    of raster each (`fading`: raster 1.31 → 9.37 → 20.24 ms at 64 → 128 → 256 boxes), to express a
    multiply the fragment stage does for nothing. Fold 2 is therefore not only a pass saving; it is
    moving arithmetic from the expensive side to the free one.
  - **Replay copies.** A retained chunk replays by copying its vertices into the live buffers
    (`frame.replayed_vertices` is a **constant 36 408 per frame** in `cold_arm.warm` at every rung)
    and rebuilding every op with rebased ranges — CPU work to reproduce geometry the GPU already holds,
    re-drawable from the same buffer with a translated uniform.
  - [x] **Draw submission**, the cause found and fixed: ~**2.6 µs of CPU per draw** (`material_density`,
    1 024 → 2 048 boxes: raster 2.67 → 5.79 ms) for quads the GPU submits in 0.19 ms. This is
    `canvas.md`'s batching audit, and its `frame.instance_blocked` of 0 said the lane was not
    refusing draws — never seeing them. The reason was the lane's key: it hashed the five `Arc`
    addresses of the paint's chains, and `Chain::collect` allocates a fresh chain per element, so a
    page of one `fill=` handed every box its own paint and no two boxes ever shared a key. The key is
    now `material_pipeline::batched_surface_key` — the pipeline cache's own composition signature at
    the batched lane, i.e. the *program*: pass code of both phases of the surface, the mask as code,
    the lane. `op_key` keeps the address key, where being too fine costs nothing and never changes a
    pixel; `command/batch/plan/instance_tests.rs` pins both directions (alike paints merge, a pass
    whose body differs does not).
  - **Measured 2026-12-24, the reading this item owed.** `material_density`, mean over each rung's
    frames, commit `33ea0354`:

    | arm | boxes | `draw_calls` | `raster_ns` | `total_ns` | `gpu_scene_ns` |
    | --- | --- | --- | --- | --- | --- |
    | `shader` | 32 | 35 → **4** | 1.06 → 0.87 | 1.11 → 0.92 | 0.156 → 0.143 |
    | `shader` | 1024 | 1027 → **4** | 2.94 → 2.19 | 3.46 → 2.76 | 0.175 → 0.170 |
    | `shader` | 2048 | 2051 → **4** | 6.04 → 4.49 | 7.32 → **5.86** | 0.353 → 0.310 |
    | `plain` | 2048 | 2051 → **4** | 5.88 → 4.78 | 7.16 → **6.43** | — |

    `frame.triangles` is **identical before and after at every rung** (4 102 at 2 048), which is the
    shape of the win: the same picture, submitted four times instead of two thousand. The GPU charge
    does not go up — it goes slightly *down*, because 2 048 submissions are themselves work in the
    queue. Two corrections to what this file had assumed: `fill=` puts a stage in `surface`, so
    `material_density.plain`'s box is instanceable too and is **not** a rect quad; and the two arms
    are 35 → 4 rather than N+3 → 1 because three draws are the page's own background and glyphs.
  - **The per-draw term is gone; the per-*element* term is what is left, and it is not staging.**
    With four draws, `raster_ns` still climbed 0.64 → 4.78 ms between 32 and 2 048 boxes of `plain`,
    ~2.0 µs per element. Taking it apart with a `plan_ns` probe (measured 2026-12-24, `shader` arm,
    2 048 boxes) says where it was *not*: staging is inside `encode_submit_cpu_ns` (1.23 ms, ~0.6 µs
    an element for geometry, payload and the two ring copies), and the largest single term in
    `frame.raster_ns` was **the plan, at 1.6 ms** — 47 % of the raster stage and 35 % of the frame,
    inside which the per-op loop was 0.88 ms and the run flush 0.44.
    - Fixed, the reservation: `reserve_material_rings` called `compose` — the pipeline cache's whole
      signature hash — once per *placement*, so a batch hashed one 330-byte stage body two thousand
      times to reserve a ring it could compute once. `raster_ns` 4.49 → 3.37 ms, frame 5.86 → 4.57.
    - Fixed, the flush: it sorted the `Item`s (an `Op` each, ~140 bytes) instead of a permutation of
      them. `flush_ns` 0.44 → 0.17 ms.
    - Measured, not fixed: the lane's structural key hashes the pass bodies per op (0.2 ms of the
      1.6), the per-op loop's remaining 0.58 ms is `RunIndex`'s tile map and its per-cell `Vec`, and
      the flush's remaining 0.17 ms is the `(u64) -> placements` map. All three are per *op*, and the
      op count is the thing that is wrong: a frame of one style emits 2 048 ops that the plan then
      spends 1.4 ms proving are four draws. The structural fix is to emit the batch, not to make its
      proof cheaper — see the item below.
  - The op count itself, the one cost the batching left in place, is promoted to its own p1
    item: *Emit the batch instead of one op per element*.
  - What is *not* backwards, and this is why the framing is a decision and not a rule: blur, backdrop
    and glass genuinely cost GPU, and text shaping is amortised outside the frame. The claim is
    bounded — fill scales with resolution and with the number of effect passes, and this was measured
    at one window size on one device. What it says is that for plain UI geometry the CPU is the
    scarce resource by a wide margin, so a trade that spends GPU to save CPU is very likely right and
    one that spends CPU to save GPU is very likely wrong — which is the opposite of what four of the
    current decisions assume.
  - Gate: each of the four measured in counts before and after — `frame.spatial_ns` on `type_tail`,
    `frame.passes`/`frame.raster_ns` on `proportion.opacity`, `frame.replayed_vertices` on
    `cold_arm.warm`, `frame.draw_calls` on `material_density.plain` — with `frame.gpu_scene_ns` staying
    under 1 ms on every rung they touch.
  - **Where the growing CPU actually is, split by whether the GPU could take it.** Two workloads
    answer that cleanly, because one scales the document and the other scales the draw count:
    `edit_latency.type_tail` holds `frame.raster_ns` at **0.90 / 0.94 / 0.95 / 1.00 ms** while its
    document goes 1 000 → 8 000 rows and the frame goes 2.07 → 6.87 ms. The *backend* is already
    proportional — viewport-bound, not document-bound — and every millisecond of growth is the core's
    own tree walks (`compile` 2.60 + damage `spatial` 3.21 at the top rung = **77 % of the frame**).
    `material_density.plain` is the other shape: `frame.raster_ns` 0.60 → 5.79 ms with the draw count,
    i.e. **~2.5 µs per draw**, against a GPU that takes 0.07 → 0.19 ms for the same frames. So only
    *this* term is GPU-shaped work the CPU is doing instead. A reactive tree walk has no GPU analogue:
    no fragment shader can decide which node changed. The honest reading, then, is not "move it to the
    GPU" but three separate statements — the per-draw term should be instanced, the per-node terms
    should walk less, and the four precision trades above are spending the wrong resource.
  - Two things tested rather than assumed. Uploads are not re-uploaded: `frame.uploaded_bytes` is
    **0** at every rung of `material_density`, so the shadow diff in `buffers/dirty.rs` is doing its
    job and per-frame vertex traffic is not an inversion. And the encode census is not the floor: a
    ladder run with `RIODE_CENSUS=0` measured 8.31 ms at 2 048 boxes against 7.94 / 7.07 with it on,
    so copying its 288-byte record per increment costs less than the host's own noise.
  - **Measured 2026-12-25, `stress.scenario.nest` — the shape that puts a floor under all of it.**
    A chain of concentric boxes one point apart, every level its own colour and its own 1px `stroke=`,
    so nothing in the frame is a quad a lane may fold. p50 over each rung's frames, 1 024×760 window:

    | depth | `scene_ops` | `draw_calls` | `passes` | `compile_ns` | `raster_ns` | `gpu_scene_ns` | `total_ns` |
    | --- | --- | --- | --- | --- | --- | --- | --- |
    | 128 | 772 | 772 | 1 | 0.28 | 3.11 | 1.11 | 3.43 |
    | 256 | 1 540 | 1 540 | 1 | 0.63 | 6.44 | 1.82 | 7.09 |
    | 512 | 3 076 | 3 076 | 1 | 1.37 | 9.74 | 4.82 | 11.17 |
    | 1 024 | 4 560 | 4 552 | 1 | 2.40 | 14.66 | 5.03 | 17.23 |

    Three readings, and one of them corrects this file. **Depth itself is free per frame**: `layout_ns`
    is 0.7 µs at 512, because once laid out nothing reflows — the chain costs what its *ops* cost, at a
    flat 3.2-4.8 µs of raster per op, with no quadratic term in depth anywhere in the counters. The
    "deep nesting is expensive to walk" intuition is wrong at this scale; the walks are linear and the
    per-op price is the same one `material_density` charges. **`draw_calls` equals `scene_ops` on every
    rung** — one draw per element — which is what a per-element paint *should* produce and is the
    afternoon's counterexample to the four-draw win: batching is a property of a shared appearance, not
    of the framework. And **this is the one arm where the GPU climbs**, 1.11 → 4.82 ms, because 512
    semi-transparent full-window boxes blend over each other: at 512 the ratio is 2:1 against the CPU
    rather than the 40:1 `material_density` shows, so "the GPU is idle" is a statement about *plain UI
    geometry*, not about a page that actually paints a lot. The 1 024 rung is from a `ulimit -s
    unlimited` run; see the recursion ceiling in p3 for why it does not reach that depth on a default
    stack.

- [ ] 🧱 **Chunk at the boundaries a change cannot cross [L]** — A page compiles to **one** scene
  chunk, so a change anywhere re-emits and re-merges every node in it: 8 000 rows cost 2.5 ms of
  `frame.compile_ns` — ~155 ns per node — on a frame that dirtied one node and emitted no new
  command. The remaining cost is not the walk's per-node price, it is that the walk happens at all.
  Split the chunk tree at boundaries the tree already knows (isolated children, a box whose size does
  not read its content, the viewport) and let `resolve_replay` keep the chunks a change cannot reach.
  - Why: this is the largest per-frame CPU term left and it is proportional to the document for a
    change proportional to nothing. `resolve_replay` reuses a chunk only when its root is free of
    `SUBTREE_DIRTY`, a flag every ancestor carries for any mark, so today the reuse cache is one
    chunk deep by construction.
  - Where: `pipeline/compile/{partition,stacking,mod}.rs`, `pipeline/compile/context.rs`
    (`resolve_replay`), `scene/chunk.rs` and the `SUBTREE_DIRTY` write in `tree/invalidation.rs`.
  - **Measured 2026-12-23, and it is the whole item in one number.** `edit_latency.control` — one
    changed node, no layout — reports `frame.scene_ops` **77**, `frame.draw_calls` **4**,
    `frame.passes` **1**, `frame.dirtied_nodes` **1**, `frame.layout_visits` **0** at every rung from
    1 000 to 8 000 rows. Its work is perfectly proportional and flat. Its `frame.compile_ns` goes
    **0.20 → 0.47 → 0.93 → 2.23 ms** over that sweep: **0.29 µs per node per frame whatever changed**,
    and **51 % of the 4.40 ms frame** at the top rung. Two independent workloads agree on the unit:
    `proportion.pinned` 0.12 → 2.54 ms over 500 → 8 000 (0.32 µs/node), `material_density.plain`
    0.02 → 1.05 ms over 32 → 2 048 (0.50 µs/box, and boxes are leaves with a fill). So the price of a
    node that did not change is one walk, every frame, and it is the largest single CPU term left.
  - Gate: `edit_latency.control` at 8 000 rows reports `frame.compile_ns` under 0.5 ms with
    `frame.scene_ops` unchanged, and `edit_latency.type_tail` keeps its frontier.
  - Needs: a decision on the other side of the ledger — more chunks means more per-chunk overhead in
    `frame.passes` and `frame.draw_calls` — and boundaries that provably cannot be crossed by a
    change, which is the same predicate `bounds_content` already provides for layout containment.
  - Verified against the tree, and the reuse gate is the smaller half of the problem.
    `Partition::collect` makes a chunk root of any node that `creates_stacking_context()`
    (`node.rs:229`: `!z_index.is_auto() || is_overlay`) or `owns_paint_window()`
    (`node.rs:246`: `clip.any() || position.is_absolute()`), so the partition *is* already
    sub-tree-grained — a page of plain rows is one chunk because plain rows are neither. Splitting
    therefore means teaching `owns_paint_window` (and `child_layers`, the hit walk that must agree
    with it, `node.rs:241`) a third reason. The invariants that break if they drift are named in
    code: `InheritedClips` are re-pushed per chunk because a chunk replays standalone
    (`chunk.rs:19-24`), `content_complete` forbids replaying a bake the viewport cull truncated
    (`chunk.rs:96-104`), and paint order across chunks is the traversal order of
    `compile_stacking_context` (`context.rs:75-120`), so a chunk boundary that is not also a
    stacking boundary reorders paint and hit testing.
  - **Landed 2026-12-25, as an emission rule rather than a predicate** — and the fourth reason was
    tried first and reverted within the hour, which is why the rule has two conditions. Implemented
    exactly as the gate above describes — `LayoutNode::splits_content_chunk`
    (`!position.is_absolute() && !bounds_content() && contributes_paint()`, and the caller requiring at
    least one child), `Partition::collect` taking it as a fourth root, and the two new facts packed
    into `shape_facts` (`tree/shape_watch.rs`) so the epoch watch and the debug cross-check cover them.
    All 948 `riode-core` tests passed and it was still wrong, for a reason no test covers:
    **`compile_stacking_context` (`compile/context.rs:73-108`) emits a context's own chunk before its
    `positive_z` children**, so a chunk-root child and an inline sibling of the same parent stop
    interleaving. A plain leaf that comes *after* a content-chunk sibling in tree order paints inside
    the parent's chunk — **under** the sibling, where it used to paint over it. Today that reorder
    exists only for clip/absolute/stacking siblings, which is why it is rare; a stated-size box with
    children is every card, every panel, every row container, so it would become the common case.
  - The `stroke=` half is the same shape, one level up. A content-chunk child lands in `positive_z`, so
    a parent's `after_children` band — emitted in-pass, in the parent's own chunk — paints *under* that
    child's content unless `context_child` (`compile/hierarchy.rs:36-41`) forces isolation. Forcing
    isolation for every bordered box that holds one costs a layer pair per box, which is the 55 µs per
    box the composite item exists to remove.
  - What is missing is therefore not a predicate but an **emission order**: a context that holds a
    chunk-root child must emit its own stream as *segments* interleaved with those children's chunks in
    tree order. That is precisely what `isolate_children` already does for every child
    (`compile/stacking.rs:95-104`: same z, stable sort, tree order), so the honest statement of this
    item is **"generalise isolation to the boundaries that can prove themselves, instead of applying it
    to all children"** — a change to `compile_node_hierarchy`'s emit loop and to `partition::place`'s
    per-context assembly, not a fourth `owns_paint_window` reason.
  - `Needs` (revised): the interleaved-segment emission above, and a policy for a parent that carries
    `after_children` paint — segment interleaving has to place the band after the last segment, or the
    boundary must not be taken under such a parent.
  - **What landed.** The rule lives in one file, `compile/chunk_rule.rs`, and every walk that decides
    chunk membership calls it — `Partition::collect`, `compile_node_hierarchy` and the reference
    `build_stacking_tree` — so the four answers cannot drift. A boundary is taken when the box's size
    does not read its content (`LayoutNode::splits_content_chunk`), it holds children, **every sibling
    after it is a chunk root too** (or the later inline sibling paints under it), and **no in-pass
    `after_children` band sits above it** (`chunk_rule::band_in_pass`; where the band opens a layer the
    order is safe again and the boundary is allowed). The two facts the rule reads are packed into
    `shape_facts` (`tree/shape_watch.rs`), so the partition's epoch watch and its debug cross-check
    cover a boundary appearing or disappearing.
  - Landed with eleven tests: nine on the rule itself (each condition in both directions, a leaf, a
    measuring box, a band that opens a layer, an inherited band), one end-to-end
    (`a_page_of_cards_partitions_at_the_cards`: two `w="fill" h="260"` cards are two roots where the
    page used to be one), and the random-tree agreement test now also generates stated sizes and
    bands — without that it would only ever have exercised the window boundaries and the new rule
    would have gone uncovered.
  - **Read 2026-12-25, and the gate is unmet: the rule does not fire on this shape.** `edit_latency`,
    commit `d5a348dd`, one climb per arm, `frame.*` p50:

    | rows | `frame.compile_ns` | `frame.total_ns` | `frame.damage_nodes` | `frame.spatial_ns` |
    | --- | --- | --- | --- | --- |
    | 1 000 | 1.62 | 2.04 | 0 | 0.05 |
    | 2 000 | 4.32 | 4.98 | 0 | 0.14 |
    | 4 000 | 10.90 | 11.92 | 2 | 0.45 |
    | 8 000 | **28.41** | 30.07 | 2 | 0.95 |

    The gate wanted `compile_ns` under 0.5 ms at 8 000 rows; it is **28.41 ms**, 94 % of the frame, and
    it climbs ×2.7 for every doubling of the row count (1.62 → 4.32 → 10.90 → 28.41). That is not the rule failing at what it does — it is
    the rule having nothing to name: this arm is a **flat list of 8 000 rows**, and every reason a
    boundary can be taken (`compile/chunk_rule.rs`) is a property of a node's *own* size not reading
    its content, which a `w="fill"` row inside a column does not state. So the page is one chunk, the
    chunk is whole-tree, and the epoch's two damaged nodes compile a 8 000-node stream. The frontier
    fell 8 000 → 4 000 with it: the walk is no longer what misses the budget, the compile is.

  - The damage side of the same frame is a separate item, below: pruning that walk needs a witness
    the tree does not keep yet, and the two changes must not be conflated — this one keeps a change
    from re-walking a chunk, that one keeps it from re-walking the tree.

- [ ] ⚡ **Prune the damage walk with a rect epoch [L]** — `frame.damage_nodes` is 8 004 for a
  two-node change at 8 000 rows: `DamagePlan::compute` takes the laid-out path, which walks from the
  root and rewrites three memos per node it enters (`damage.rs:647-676`), so a frame that laid out at
  all pays for the whole document.
  - **Landed 2026-12-25, as a witness rather than a proof.** `RectEpoch` (`tree/rect_epoch.rs`) keeps
    two counters per node: the largest stamp anywhere in its subtree, and that aggregate as of the
    last paint. Every door that moves a box stamps `TreeArena::tx_frame`'s new value and lifts it to
    the ancestors — which is what makes "did anything under here move?" O(1) at the node it is asked
    about, rather than a fold over the children the prune exists to avoid visiting. The doors are
    `set_resolved_rect` (the one writer of `resolved_rect`, so a rect cannot be written unstamped),
    `set_layout_offset` (an animated box is drawn off its slot, a fact the old list of doors missed),
    `set_children` and `remove` (a structural change is a box's painted union changing).
  - The prune (`damage::prunable`) needs four things, and the two the old `frozen_subtree` did not
    have are the two that matter: the aggregate is settled (nothing moved), and the node's
    `last_painted_clip` is unchanged — clipping bounds what is drawn without moving it, so a subtree
    under a different clip has every pixel the same and every visible extent different. `SUBTREE_DIRTY`
    still answers "did anything under it change its pixels", which no rect witness can see. It refuses
    inside a shifted subtree: a blit owns those pixels, and a `fixed` box written there is the one
    thing a shift carries that nothing else puts back.
  - `StaticProof`, `frozen_subtree` and `invalidate_static_up` are **gone**, as the `Needs` below
    asked: the epoch measures what the proof inferred, and two answers to one question drift. The
    `paint-only` path's `refresh_ancestor_bounds` commits the ancestors it repairs, which is what lets
    a page that repaints often still be pruned.
  - The tripwire is a debug cross-check, `damage::assert_untouched`: when the walk prunes, it re-derives
    the geometry of that whole subtree the expensive way and fails on the node whose memo disagrees.
    `a_rect_written_behind_the_door_fails_the_pruned_walk` pins that it fires; the layout-level doors
    are pinned from both sides by `layout/placement_epoch_tests.rs` (a first pass reports every box, a
    second pass over an unchanged tree reports nothing, a moved box reports its ancestors and not its
    settled siblings) and the prune itself by `pipeline/damage_prune_tests.rs`.
  - **The gate this item used to carry was wrong, and the analysis is the finding.** "`damage_nodes`
    under 100 at 8 000 rows" is not reachable in a flat list: the walk has to look at each of the
    8 000 siblings to know they did not move, and no witness can answer that for a *set* of children
    without reading each one. What the epoch buys is the **interior**: a pruned node is one visit and
    no `compute_paint_bounds`, no clip threading, no memo writes, no child recursion — so a page of
    cards, where each card holds rows, keeps the card count and loses everything under it, and a
    relayout that moved nothing stops at the root. The reading owed is therefore per-shape, not one
    number: `edit_latency.type_tail` at 8 000 rows (a flat list — expect the count to hold and
    `frame.spatial_ns` to fall), `stress.nest` (deep, so interiors dominate) and the control arm.
  - **Read 2026-12-25: the witness works, and it is no longer the cost.** `edit_latency.control` at
    8 000 rows now reports `frame.damage_nodes` **2** (it was 8 004) and `frame.spatial_ns` **0.948 ms**
    (it was 3.21 ms) for a frame of 30.07 ms. At 4 000 rows: 2 nodes, 0.45 ms of 11.92 ms. Two nodes
    visited for one keystroke is the floor — the row that changed and the container that had to grow —
    so this item has no headroom left on its own frame.
  - What it opens, and why it is not in this item: with the witness in place, the laid-out path no
    longer has to start at the root at all — `arena` could keep the list of boxes the doors stamped
    this frame and walk from those, the way the paint-only fast path walks from `dirty_nodes`. That is
    the change that makes `damage_nodes` proportional in a *flat* list, and it needs the stamped list
    coalesced (8 000 touched rows collapse to the page) or it pays a walk per entry. The reading above
    says the case it was for no longer needs it: at 2 nodes and 0.95 ms, the walk is not where an 8 000
    row frame goes. It stays open as a scaling guard, not as a win.

- [ ] ⚡ **Emit the batch instead of one op per element [M]** — a page of one style emits an op
  per element and pays for it in four places at ~0.4-0.8 µs each: scene build 0.79 ms, plan 1.4,
  encode 1.09, at 2 048 boxes. Every one of them is O(ops) for a frame that draws four.
  - **Landed 2026-12-25, as an emission rule.** `command/batch/fold.rs`: `Batch::push_surface` keeps
    the last op open and appends a placement to it when three facts hold — the same lane key
    (`key::surface_lane_key`, the program and its payload, split out of `instance_lane` so the
    emitter and the planner cannot disagree about what "same paint" means), a scissor that says
    nothing the geometry does not, and a box provably disjoint from every member already in the run
    (`plan/bounds::padded` — now the crate's one statement of that one-pixel rule, and
    `plan/run_index::RunIndex`, reused rather than re-grown). A second member drops the op's scissor,
    because a draw that covers a union can no longer clip to the first box.
  - Reach is one op on purpose: an op that something else was emitted after is no longer the tail, so
    the fold never has to reason about what it cannot see. That is what keeps it honest — layer
    barriers, `after_children` bands, path and glyph ops all close the run for free, because they push
    an op. What it costs is that two runs of one program with an op between them still reach the
    planner, which is the case `the_planner_still_folds_across_what_the_emitter_could_not` pins.
  - Two things on the planner's side had to follow. It now registers a folded op's **members**
    individually in its run index — registering the union would claim that nothing sits between two
    members, which is the opposite of what a union means, and would quietly weaken the reorder proof.
    And `flush_run` **continues** the emitter's placement list instead of replacing it, so a run that
    reaches across an op does not lose what was already folded.
  - `frame.instance_blocked` changed meaning with it, which is worth reading twice: it now counts only
    what the *planner* had to reach across an op. Zero on a page of one paint means the emitter had
    them all, not that the lane is dead — the opposite of what that zero said last week.
  - Verified headless: 10 new tests (`command/batch/fold_tests.rs`) — two boxes of one program are one
    draw and the plan keeps it, touching boxes stay two draws, a distant box still joins, a different
    program is its own draw, a clip tighter than the box keeps its scissor, an op between two boxes
    closes the run, a fresh chunk does not join the one before it, a bare surface is untouched, a
    rollback forgets the open run, and the planner still folds what the emitter could not. `riode-core`
    971 and `riode-engine-wgpu` 217 pass; the workspace check is clean.
  - **The one hop no test covers** is `material() → push_surface`: building a `WgpuSink` needs a device
    and a queue, so the call is pinned by inspection, not by an assertion. A frame on screen is the
    check that it is wired, and the demos are the ones that show it.
  - Reading owed: `material_density.plain` and `.shader` at 2 048 boxes — expect `frame.scene_build_ns`,
    `frame.plan_ns` and the encode stage to fall together while `frame.draw_calls`, `frame.triangles`
    and `frame.gpu_scene_ns` hold. Note that `frame.scene_ops` is `batch.ops.len()` *after* planning, so
    it was already the folded count; what this item moves is the cost of getting there, not that number.
  - What it opens, if the numbers still track elements afterwards: the remaining per-element stream is
    core's own `SceneCommand` per box (`pipeline/compile/emit.rs`), which every stage above walks before
    the sink sees it. Folding there is the same rule one layer up, and it needs the disjointness proof
    in a pass that does not have bounds yet.
  - **Two corrections the reverification found, both landed 2026-12-25 in the same item.** The rule
    above says "the program and its payload"; the code hashed the program. That is unsound, and the
    fuzz scene said so: `renderer/material_runner/surface.rs::payload` writes every element's payload
    block from the **op's single paint** and resolves only the *geometry* per placement, so a batch of
    two `fill=`s of different colours paints both in the first one's colour. `key::hash_payload` now
    hashes each pass's lanes through `Pass::params` — the function the renderer stages with, against a
    canonical `Geo` — so two payloads are two draws. It sits in `surface_lane_key`, which means the
    planner's lane is corrected by the same change; the bug predates this item (the lane landed with
    the program-only key) and the `scene_fuzz` self-consistency check could not see it because both
    renders were wrong the same way.
  - The second is a cache bake, and it is this item's own: `scene_build/cache_chunk.rs` copies
    `batch.ops` right after emission, while the fold is still holding the placements it has not yet
    written onto the op — `Batch::plan` writes them, afterwards. So the live frame drew every box and
    **every replay of that bake drew one**: first frame right, all later frames short one or more
    boxes. `Batch::seal_fold` closes the run before the snapshot. This is the shape of bug the item
    invites, and the reason the fold's state has to be materialised at every door out of the batch, not
    only at `plan`.
  - Both are pinned by `tests/batched_surface_payload.rs`: four boxes of one paint are one draw and
    land at their own boxes (the lane's geometry half), a replay of that frame is pixel-identical, and
    four boxes of four colours are four draws with each box its own colour. Each half was checked by
    disabling its fix — the replay one fails with the second box at the base colour, the payload one
    with four colours folded into one draw.
  - **Read 2026-12-25, at the rung the item was priced on** (`material_density`, 2 048 boxes, p50,
    against the post-lane numbers above):

    | arm | `total_ns` | `raster_ns` | `draw_calls` | `triangles` |
    | --- | --- | --- | --- | --- |
    | `plain` | 6.43 → **4.93** (−23 %) | 4.78 → 3.52 | 4 → 4 | 4 102 → 4 102 |
    | `shader` | 5.86 → **4.75** (−19 %) | 4.49 → 3.40 | 4 → 4 | 4 102 → 4 102 |

    The draw count was already 4 — the lane had done that — so what these −20 % buy is the *path to
    those four draws*: 2 048 ops that no longer exist to be built, walked, keyed, sorted and copied.
    That is the item's claim with the picture held still, which is why both counters beside it are
    unchanged.

- [ ] ⚡ **Fold a one-pass composite into its parent [M]** — `opacity=` costs a full offscreen layer
  per node, at any value: `bench/proportion` opacity arm at 100 rows reports `frame.passes` 201
  (1 root + a layer pass and a composite pass per row), `frame.draw_calls` 243, `frame.raster_ns`
  7.98 ms of an 8.6 ms frame. The unit is not the pass: beginning one costs 1.6 µs, and the
  **composite effect draw** costs 48/55/56 µs per box at 64/128/256 boxes — dead linear in the box
  count, 7.6 µs of it bind-group construction that misses on every draw because each layer's capture
  is its own view (`BindGroupKey::pair`, `material_pipeline/bind_groups.rs:33`), so no cache key
  changes it. Only not creating the layer does. The GPU is idle throughout: `frame.gpu_scene_ns` never
  exceeds 0.33 ms on any rung of any arm.
  - [x] **Fold 1 landed.** `Pass::identity` is the door: default `false`, because a pass that stays
    silent costs a pass and a pass that claims it wrongly loses a picture. `Opacity` answers
    `self.0 >= 1.0`, `BlendedPass` answers `mode.is_normal() && inner.identity()`, `Chain::is_identity`
    is the conjunction, and `requires_isolation` reads `!is_empty() && !is_identity()`. So
    `opacity=1.0` opens no layer at all.
  - **Fold 2 landed 2026-12-25, and one layer up from where this item proposed it.**
    `command/batch/composite.rs`, run at the head of `Batch::plan` — not in compile, because the
    disjointness proof needs device-space boxes and a layer is only distinguishable from its content
    once both are ops. `BeginLayer … members … EndLayer` becomes the members, each with the composite
    chain's passes appended to its own `surface` (`Chain { passes }` is the door; the passes are the
    author's own `Arc`s, so the engine still never names a primitive). Same reasoning as the item's
    fold 2, stated as six facts, and each one is a way the fold could otherwise change a pixel:
    - the chain is **pointwise, normal, self-contained**: every pass `Needs::NONE` with zero `Reach`,
      `landing() == Normal`, reading neither content nor backdrop. That is "applying it to a union =
      applying it to each part"; `Reach` is the half that says the stage does not move a pixel;
    - the layer's paint does **nothing else** (`underlay`/`shape`/`mask`/`after_children` absent), or
      the composite was multiplying phases a per-member stage would scale only one of;
    - every op inside is a `SurfaceDirect` — a glyph run, a path or a nested layer has no chain to
      append to, and one such op refuses the whole layer;
    - every member is a **plain surface** (no shape phase, an existing `surface` chain that reads no
      backdrop — a backdrop read only works inside the layer that provides the capture);
    - the members are **pairwise disjoint** under the same `padded` bound the batch lanes use, per
      *placement* rather than per op, since a folded batch is one op and several draws;
    - every member's box is **inside the layer's box**, so its target was never clipping anything.
      Folded members also inherit the layer's scissor, which is the repaint clip they were drawn under.
  - What it does not fold, and why: a nested layer (the outer one is refused and the inner one folds on
    its own — conservative, and the case is a composite inside a composite), a blur or any pass with
    reach, and any group whose boxes overlap. `MAX_CACHED_LAYERS` (64, `renderer/layers/cache.rs:78`)
    stops mattering for a folded arm, because there is no layer to cache; the cliff it caused at 64 →
    128 boxes should therefore move rather than shrink.
  - Verified headless: 10 tests in `command/batch/composite_tests.rs`, the accepted side once (a layer
    that only multiplies is dropped and both boxes gain the stage) and every refusal on its own —
    overlapping boxes, a neighbourhood pass, a content read, a box bigger than its layer, a text run in
    the group, a shaped box, a layer with a second phase, an overlapping placement inside a folded
    batch, and a folded member inheriting the layer's scissor. `riode-core` 971, `riode-engine-wgpu`
    227, `riode` 4, `riode-primitives` 481 pass; the workspace check is clean.
  - **Read 2026-12-25, on `proportion.scenario.opacity`.** `frame.*` p50, commit `d5a348dd`:

    | rows | `frame.passes` | `frame.draw_calls` | `frame.scene_ops` | `frame.raster_ns` | `frame.compile_ns` | `frame.total_ns` |
    | --- | --- | --- | --- | --- | --- | --- |
    | 100 | **21** | 95 | 95 | 2.47 | 0.20 | 3.08 |
    | 200 | **1** | 85 | 85 | — | — | 5.82 |
    | 400 | **1** | 85 | 85 | 1.91 | 0.95 | 7.12 |
    | 800 | **1** | 85 | 85 | 1.74 | 2.09 | 19.67 |

    The frontier is 400, unchanged, and `frame.triangles` is 3 530 at every rung from 400 up, so the
    frame's geometry is the viewport's and not the row count's — the arm is measuring per-box cost, as
    designed. From 200 rows up the whole frame is **one pass**: no layer target, no layer pass, no
    composite draw survives, which is this item's claim taken to the end. Against the number this item
    was opened on (201 passes and 243 draws at 100 rows), that is 201 → 21 at the same rung and → 1
    above it.
  - **One anomaly, and it is why the cheapest rung is worth reading separately.** At 100 rows 21 passes
    survive where 200 rows keeps none, so 20 boxes fail a predicate the next rung satisfies. The two
    candidates are the arm's visibility (a 100-row page may render a different row set than a 200-row
    one) and a fold refusal that the larger rung does not meet (a box whose padded bound touches its
    neighbour at one row height but not two). Until that is separated, `proportion`'s cheapest rung is
    not a clean reading of the fold — the rungs above it are.
  - **Read 2026-12-25, `material_density.scenario.fading` at 128 boxes: it does not fold, and it
    should not.** `frame.passes` **237**, `frame.draw_calls` 239, `frame.raster_ns` 10.35 ms of a
    10.53 ms frame — one layer pass and one composite per box, i.e. the unfolded path, on an arm whose
    boxes each carry a `fill` *and* a fade. That is the seventh fact from above doing its work: the
    layer's own stamp sits under the content, so the group overlaps itself. And the algebra agrees
    rather than merely the geometry: a group multiplies the *composited* result, while per-member
    stages multiply each member before compositing, and source-over with a scaled source is not the
    same expression in that order. So this arm is the composite path's floor, not a fold target — the
    fold's target is an `opacity` node whose content is disjoint boxes, which is `proportion`'s arm.
  - The risk this item always carried is unchanged and is why the gate list above is long: group alpha
    is not per-leaf alpha wherever a subtree overlaps itself, so the fold's failure mode is a wrong
    picture rather than a slow frame.
  - **A seventh fact, added 2026-12-25 by the reverification.** The layer's *own* bundle is content too:
    `begin_layer` stamps `paint`'s phases into the target before the body runs (`scene_pass/mod.rs`,
    `draw_bundle` under `scissor: Some(region)`), so the composite multiplies that stamp as well. The
    fold dropped it, and `region_layer_origin::region_effect_layer_rebases_composite_sampling` failed —
    a layer that both fills and composites lost its fill. It is now one more member, pushed first, with
    the composite appended and its box inserted in the disjointness index; because that box *is* the
    layer's own region, any body at all overlaps it and the fold refuses. That is the right answer, not
    an artefact: a group whose own paint sits under its content overlaps itself, which is the one
    question isolation answers. The remaining case — a layer whose own paint is all it paints — folds to
    one draw carrying both stages, and both halves are pinned in `composite_tests.rs`.

- [ ] 📊 **Name the backend's fixed per-frame cost [S]** — `frame.raster_ns` is **0.60 ms for a
  35-draw frame** and **0.90 ms for a 77-op one**, and `frame.total_ns` for a 32-box frame is 0.64 ms —
  so on this host the renderer costs **~0.6 ms before it draws anything**, which is 94 % of the smallest
  frame and larger than the entire GPU charge for a 2 048-box one. Of that, `scene_build_ns` is 0.02,
  `acquire_cpu_ns` 0.02 and `encode_submit_cpu_ns` 0.19 at 35 draws, leaving **~0.37 ms per frame with
  no name** — encoder and pass setup, the present call, view creation, `pipeline_cache.flush`, damage
  selection, or the plan. Not a scaling problem: a floor under every UI, and one nobody has measured
  because every workload in the suite grows something.
  - [x] **The split landed 2026-12-25**, three spans, measured unconditionally at two `Instant::now`
    a frame each and reported as `frame.pre_encode_ns`, `frame.view_ns` and `frame.present_call_ns`:
    - `pre_encode_ns` is everything between the render entry point and the first encoded command —
      `timing.begin`, `begin_frame`, the chunk raster, the coverage audit, the batch plan, the damage
      tint, the ring reservation and the upload flush. It is a **ceiling, not a sibling**: it contains
      `scene_build_ns` and `upload_cpu_ns`, so the number this item wants is a subtraction.
    - `view_ns` is the one `create_view` over the acquired image, and `present_call_ns` is
      `queue.present` itself — not `frame.present_ns`, which is the host's own span around
      presentation. Together they are the two candidates for a floor that is neither our work nor the
      GPU's.
    - Deliberately *not* instrumented: `pipeline_cache.flush` and the census/trace tail inside
      `encode_scene`, because they are inside `encode_submit_cpu_ns` already and a fourth `Instant`
      pair per frame would be paying for a number a subtraction gives. If the residual after this
      still has a shape, the flush is the first thing to time.
  - Gate: the residual is either attributed to a stage or shown to be `wgpu` call overhead, by timing
    the backend's own phases on a workload that draws nothing (`material_density` at its cheapest rung
    is already that frame). The instrument exists; **the reading is owed to a ladder run**, which is
    the only thing left in this item.
  - **Blocked 2026-12-25: `material_density` cannot produce a valid run, so this item cannot be read.**
    `riode-bench run material_density.scenario.plain` (and every rung of its climb) exits with
    `run … is recorded but is invalid: run is missing demanded metric "frame.pre_encode_ns"` — the same
    sentence names `frame.view_ns` or `frame.present_call_ns` on a rerun, so the missing set is exactly
    the three spans this item added and validation is picking one of them per attempt. All four climb
    attempts today stopped at the cheapest rung with `frontier none`.
  - What is *not* the cause, each checked: the workload runs and records a **complete** run when
    launched by hand with the same environment (same warmup, window, param, markers, 2 000-frame cap)
    and when launched through `cargo run` under `direnv`, so it neither crashes nor hangs; the binary is
    current (`cargo run` is a 0.3 s no-op); the report's `frame_metrics` is a subset of the capture
    profile's frames, so nothing is demanded that the profile does not collect; and the ids are mapped
    in the recorder (`FRAME_METRIC_ALIASES`, `renderer_pre_encode_cpu_ns` and its siblings in the
    retained column list). `pre_encode_cpu_ns` is set on the windowed path — `render_frame` calls
    `render_scene_offscreen_inner`, which is the only writer — so the remaining place a `Some` can
    become a missing column is the recorder's write, which is where the next hour goes.
  - **Fixed 2026-12-25, and the reading taken with it.** The defect was two hand-kept lists and one
    gap: `FRAME_METRIC_ARMS` (what `frame_metric_value` / `frame_metric_is_optional` read) had no entry
    for the three ids, and `collect_frame_metrics`'s optional table — the only place a `Some` becomes a
    summary column — had no entry for the three *columns*. So the value was in the record and nowhere
    else, which is what the file's own comment at `metric_id_name` warns about. Both lists now carry
    them, and two tests hold the seam: every demandable id has an arm, and every arm a full frame can
    answer is collected (each checked by removing its fix and watching the test name the metric).
  - **The reading, `material_density.plain` at 2 048 boxes, p50 of 298 frames:**

    | span | ms | share of frame |
    | --- | --- | --- |
    | `frame.total_ns` | 4.933 | — |
    | `frame.pre_encode_ns` | 2.283 | 46 % |
    | `frame.view_ns` | 0.005 | 0.1 % |
    | `frame.present_call_ns` | 0.081 | 1.6 % |

    The gate is answered, and not in the direction the item was built to find: the two `wgpu` calls a
    frame cannot avoid — creating the acquired image's view and calling `present` — are **0.086 ms
    together, 1.7 % of the frame**, so the floor is not call overhead. Inside `pre_encode` the two
    named stages account for most of it (`scene_build_ns` 0.86 + `compile_ns` 1.15 = 2.01 of 2.28),
    leaving ~0.27 ms for the plan, the upload flush and the ring reservation — which is where the
    residual this item kept chasing actually lives.
  - Consequence for this file: items 3, 4 (the `shader` arm) and this one all read through
    `material_density`, and all three are now readable. The defect was bench tooling, not engine: the
    run that last recorded `material_density` successfully is 3.1 hours older than the first run this
    item took after the fix, and its demanded list has no `pre_encode_ns` in it — so the spans were
    added to the demand and to the record, and to neither place a summary is read from.

- [ ] 📊 **Audit work proportionality [M]** — Measure which stages and how many nodes run for opacity,
  color, translation, text, dimensions and handler changes, including fixed-size containment.
  - Re-ranked 2026-12-25: no longer first. The two terms it was opened to find now have their own
    items with unit prices (the compile walk at 0.29 µs per node per frame, the damage walk at
    400 ns per node), and what is left here is the other dirty categories plus the shaping and paint
    counts. It stays in p1 because it is the item that owns "what does this change cost", not
    because the headline number is still unexplained.
  - Why: `tree/flags.rs` already defines dirty categories and `runtime/boundary.rs` finds layout
    boundaries; the remaining question is propagation and actual work, not adding another flags type.
    It was opened on a reading of 42-46 ms of `frame.reactivity_ns` for 32 changed rows in 2 000, and
    the instrument's first job was to say where that time went: 87 ms of it, at 4 000 rows, was the
    notification walk going quadratic, and another 16 ms was a host wake per subscriber. Both are
    fixed below. What the number was never going to be is "21 µs for an integer comparison" — the
    probe reads a per-frame signal from every row, so the tree it dirties every frame is the whole
    tree by construction. What it produced is a set of unit prices, which is what the items below
    are ranked by.
  - [x] The counters the gate names, landed: `frame.reactive_bindings`, `frame.paint_bindings`,
    `frame.dirtied_nodes`, `frame.damage_nodes`, `frame.layout_visits`, and the frame as a partition
    (`frame.input_ns`, `motion_ns`, `drain_ns`, `post_layout_ns`, `overlay_ns`, `unattributed_ns`).
    `frame.reactivity_ns` is now the ticker advance alone and `frame.layout_ns` excludes the drain;
    `runtime/frame_counters_tests.rs` pins every counter in both directions.
  - Measured the same day, and it changed two claims. `frame.unattributed_ns` is 3-12 µs on frames
    from 1.3 ms to 37 ms: the 134 ms hole is closed. But `frame.dirtied_nodes` **equals the row count
    on every rung of every arm** — each row reads `use_frame_steps()`, so a per-frame signal dirties
    the whole tree by construction and `frame.reactive_bindings` is N too. "O(tree) where the change
    is 32 rows" was half the probe's shape; what the framework owes is the unit cost left over:
    1.1-3.6 µs per binding, 468 of which per frame change nothing.
  - [x] Fixed, `invalidate_roots`: the queued-observer dedupe was a linear scan of a `SmallVec`, so
    one write to a signal N rows read cost N²/2 comparisons. 4 000 rows: 120.3 ms frame → 39.1 ms.
  - [x] Fixed, `notify_subscriber`: `on_dirty` (the host waker, a queued event per call) fired per
    subscriber, so 4 000 dirty rows enqueued 4 000 wakes before drawing. One wake per idle→dirty
    transition: tick advance at 4 000 rows 16.7 ms → 0.86 ms, frame 39.1 → 20.0 ms. The requeue path
    wakes too, since it fills a set the transition cannot see — `a_write_wakes_the_host_once_however_
    many_subscribers_it_dirties` pins all three transitions.
  - Neither fix moved `colour` or `opacity`: their frontier is raster-bound. These are walk fixes and
    only the walk-bound arm moved — the honest shape of the win.
  - What is left at the top rung, in order: `frame.drain_ns` 12.1 ms of 20.0 ms (3.0 µs per binding,
    still rising with N), `frame.layout_ns` 3.0 ms, `frame.compile_ns` 1.2 ms. So the next target is
    the binding application itself — a binding whose value did not change should be cheaper than
    3 µs, and 468 of every 500 change nothing. Two leads are already cleared so nobody re-derives
    them: `enter_node`'s ancestor walk allocates only when a node actually has providers (so it is
    not the cost), and `NodeBindings` is one `Rc` (so its per-evaluation clone is a refcount bump).
    What remains is the evaluation chain — `Computed::get` takes three separate `RefCell` borrows and
    a downcast per read, `ensure_fresh` re-borrows by construction — and the cache behaviour of
    walking four thousand scattered nodes. The structural fix is value-gated propagation (an
    unchanged computed does not queue its subscribers), which is the [L] item below and wants the
    eager-recompute price measured first.
  - [x] Fixed, the binding clone: the largest identifiable share of the 3 µs per binding was located
    and it was not the reactive graph. `update_layout` deep-cloned the whole `NodeStyle` **per bound
    dimension** (`tree/binding.rs:204`, `let before = style.clone()`) and then diffed the whole style
    to decide `changed` (`binding.rs:206`) — the same shape the four `NodeStyle` clones in the
    compile path had. `dsl::prop::apply_sizing` now writes the three fields a `Sizing` reaches and
    answers `changed` itself, so the drain path clones nothing. The other half of the finding is a
    policy question, not a defect, and is still open: value-gated propagation contradicts a policy
    this tree states out loud: `reactive/memo.rs:14-21` promises "there is no equality filter … that
    keeps `T: PartialEq` off the signature", and `memo_tests.rs:142,169` pin it, so a derivation over
    a type without `PartialEq` is legal today. Gating on value is therefore an opt-in surface
    (`Signal<T> where T: PartialEq`), not a default, and it also cannot see a binding whose
    dependency is a *flag* (`DirtyFlags::INTERACTION`, `scheduler.rs:202`) or a compute closure with
    side effects — skipping the recompute would drop its writes.
  - [x] Fixed, fixed-size containment: boundary selection demanded *both* axes stated
    (`is_layout_boundary`), so a keystroke inside a `w="fill" h=260` card relaid the whole document.
    Boundary selection now asks the question propagation already asks — does this box's size read its
    content — and `runtime/boundary_tests.rs` pins both directions. `edit_latency.type_tail`, 8 000
    rows: `frame.layout_visits` 8 002 → **1**, `frame.layout_ns` 5.59 → 0.50 ms (now flat in list
    size), frame 12.68 → 7.62 ms.
  - [x] `edit_latency` and `scale_ladder` now demand the traversal counters, which is what made the
    above legible in one run: a keystroke dirties 2 nodes and evaluates 2 bindings at every list size
    (0.03 ms of drain), so the reactive layer is proportional when the change is.
  - [x] `edit_latency`'s `control` arm could not run at all: it demanded the `TextCache` probe while
    its body is a constant string, and a demanded probe that never fires makes a run unavailable — so
    the *baseline* of a three-arm delta was missing. It has its own `baseline` profile now.
  - Next, and it is the biggest per-frame cost left: `frame.compile_ns` is **the whole tree's cost,
    every frame**, whatever changed. The control arm proves it — 1 node dirtied, 3 damage visits, no
    layout, `frame.scene_ops` flat at 77, and `compile_ns` still runs 0.19 → 2.77 ms over 1 000 →
    8 000 rows, 67 % of a 4.14 ms frame. Measured cause, not guessed: 200 plain rows compile to *one*
    stacking context and *one* chunk (so the retained partition's `place` is O(1) and is not it), and
    `resolve_replay` gates a chunk's reuse on `!dirty.contains(SUBTREE_DIRTY)` — a flag
    `mark_node_dirty` sets on **every ancestor up to the root** for any mark. So one changed node
    forces every ancestor chunk to re-walk its whole subtree and compare, which is where the
    ~0.35 µs per node goes. The fix is a design decision, not a patch: that flag carries two
    meanings (damage needs the ancestor chain; this subtree's content changed) and the compile gate
    needs the second. A per-subtree content generation, bumped where a descendant actually re-emits,
    is the cheap version to price first.
  - [x] `NodeStyle` was deep-cloned per node in four hot paths — `emit_node_content` (per leaf per
    compile), `refit_leaf_to_width`, `measure_min_size` and `intrinsic_for` — every time only to dodge
    a borrow the call did not need (`PaintCall` and the refit take the style and the state as separate
    borrows). Disjoint field borrows instead: `compile_ns` 2.77 → 2.48 ms at 8 000 rows, and the
    layout arms unchanged within noise. Small, and that is the finding: the copies were not the cost,
    so what follows is a design question, not a leak to chase.
  - `frame.damage_nodes` is 8 004 for the same two-node change, for the same reason at the other end:
    a frame that laid out at all walks damage from the root.
  - [x] The probe's own shape is now separable from the framework's. `bench/proportion` gained a
    fourth arm, `pinned`: the same 32 changed rows, in a tree where only they read the frame clock —
    every other row is a static box that reads nothing — so `frame.dirtied_nodes` is 32 at every tree
    size instead of the row count, and what grows with the tree is the framework's own walk (compile,
    damage, per-frame passes). Its `probe_shape` report groups by tree size, because a growth *within*
    one arm is now the question and a delta *between* arms was the only one the old three could
    answer. **Measured 2026-12-23:** `frame.dirtied_nodes` is **32 at 500, 1 000, 2 000, 4 000 and
    8 000 rows**, `frame.scene_ops` and `frame.draw_calls` are flat at 66, and the frame grows from
    2.52 to 12.49 ms. So the frontier is **8 000 rows** for a 32-row change, and everything it pays for
    above the change itself is one term: `frame.compile_ns` 0.12 → 2.54 ms over that sweep, i.e.
    **~0.3 µs per node, per frame, whatever changed** — 20 % of the frame at 8 000 rows and structurally
    O(document). That is the chunk item's number, measured apart from the probe's shape for the first
    time, and it says the item is worth its [L].
  - Still owed before the audit can be called answered, and these are the two stages with **no unit
    price anywhere in the suite**. First, the same counts for shaping and paint at the command level
    (a row whose text is re-shaped is not a binding evaluation): no `defs.ron` under `bench/` demands
    a shaping metric at all, so a text-only frame reports its shaping inside `compile_ns`. The funnel
    is single and already probed — `TextContext::shape`
    (`crates/primitives/src/text/context.rs:115`) is the only place a layout is shaped, and it already
    carries the `marker.text_cache` probe — so a duration is a small change: an accumulator in the
    core runtime beside the marker, read into `RendererCounters`. What it needs first is a decision
    the code cannot make: cold shapes only (the work, and zero on a cached frame) or every call (the
    lookup cost, and never zero on a text page). Second, a
    *layout*-bound rung: every workload in the suite that lays out reports `frame.layout_visits` 1 and
    a flat `frame.layout_ns`, so layout has a measured floor and no measured ceiling — the deep-resize
    and reordering arms move poses and sizes, not documents.
  - Where: `tree/{flags,invalidation,router,cache}.rs`, `runtime/{scheduler,boundary,diagnostics}.rs`,
    layout and compile pipeline. `DirtyFlags` has MEASURE/LAYOUT/PAINT/INTERACTION/SCROLL plus
    SUBTREE_DIRTY; `mark_node_dirty` propagates measurement to ancestors until a boundary or
    non-content-fitting parent. COMPOSITE and STYLE are not currently flags.
  - Gate: reproducible small-change/large-tree workloads compare visited nodes, layout, shaping, paint,
    damage and hit testing; flag avoidable work without weakening correctness. First entry is the
    2 000-row / 32-row-touch workload in `bench/proportion/`, which must report bindings and nodes
    per pass and leave no stage unattributed.

- [ ] 📊 **Measure input and presentation latency [L]** — Correlate input, frame generation, submission and
  actual presentation using platform feedback where available.
  - Why: a `present` call is not a displayed frame.
  - Where: `app/runner/{slot,pacing}.rs`, `runtime/frame_trace.rs`, `renderer/presenting.rs`,
    platform surface/event adapters and bench recorder. Platform presentation feedback is the main
    uncertainty, not timestamp arithmetic.
  - Gate: submission-to-display and input-to-display report clock domains and correlation; unsupported
    platforms say unavailable rather than infer display time.
  - Carried from a closed item, because it is the one part of that path nothing can drive
    headless: the wgpu `ensure_swapchain` no-formats branch itself is unproven. Everything
    downstream of its `Deferred` answer is pinned by `deferred_present_tests.rs` (a deferred frame
    is not counted as presented, the retry presents exactly once, and the debt is the whole
    viewport), so a run that reports a frame as displayed while the surface had no formats would be
    the branch's own bug.

## p2

- [ ] 📊 **Instrument CPU frame operations [M]** — Measure swapchain acquisition wait, pipeline compile
  duration and synchronous fallback count/reason, command encoding and CPU queue submission time.
  - Why: total frame time cannot distinguish computation from driver waiting. Repriced by the
    2026-12-15 baseline: in the 2 000-row proportion frame, 134 ms of 191 ms belonged to no stage at
    all, so the suite cannot yet attribute a heavy frame — the instrument is a prerequisite for
    believing any other number on this page, not a refinement of one.
  - Where: `renderer/presenting.rs` (`acquire`), `renderer/scene.rs` (`encode_submit_cpu_ns`),
    `material_pipeline/{lookup,prewarm}.rs` and bench metric registration/reporting. Scene timing
    already combines encode and submit, and the question now needs them apart.
  - [x] Two of the four are measured, unconditionally, at two `Instant::now` pairs a frame:
    `acquire_cpu_ns` — the wait in `get_current_texture`, retries included, which is the one stage that
    is neither our work nor the GPU's — and `submit_cpu_ns`, the `queue.submit` arm on its own, with
    `encode_submit_cpu_ns` kept as the sum so an old report still reads. Both are frame metrics
    (`frame.acquire_cpu_ns`, `frame.submit_cpu_ns`). What that buys is the split the item exists for: a
    frame that is expensive in submit or in acquire is a driver or compositor story, and one that is
    expensive before either is ours.
  - Still owed: the **synchronous pipeline fallback** count and reason. `frame.compositions` and
    `compose_cpu_ns` say a module was built and how long it took, not whether it was built inline
    because deferral was off or because dispatch failed — and that is the difference between a cold
    frame and a frame that stalled on a compile the worker should have done.
  - Gate: controlled probes exercise each operation, with frame/surface attribution and missing samples
    distinguished from zero.

- [ ] 📊 **Measure GPU execution and synchronization [M]** — Extend existing timestamp queries to relevant
  passes and investigate CPU waits and GPU dependency/idle time; report unsupported measurements.
  - Why: CPU submit time does not measure GPU execution or GPU waiting. Demoted behind the CPU
    story by measurement: at the 512-quad frontier the frame is 31.9 ms with 8.55 ms of GPU time and
    3.2 ms of raster, and no rung of any ladder reached a GPU-bound frame — so this buys resolution
    on a cost that is not what fails today.
  - Where: `renderer/gpu_time.rs`, `renderer/scene/encode.rs`, pass encoders and
    `runtime/diagnostics.rs`; `GpuPassTimes` already reports delayed per-phase timestamps.
  - Gate: known GPU workloads yield asynchronous samples without same-frame blocking readback, with
    capability and instrumentation overhead reported.

- [ ] 📊 **Improve benchmark usability and load coverage [M]** — Review configuration ergonomics,
  discoverable metrics and presets; exercise scrolling, resize, costly updates, cold/warm pipelines,
  CPU/GPU saturation, multiple windows and refresh rates.
  - Why: decisions need repeatable tail-latency workloads, not just average FPS.
  - Where: `crates/bench/riode-bench/src/{cli,config,runner,recorder,report,stats}.rs`,
    `bench/` manifests. CLI already has scenario/tag/run commands, percentile configuration and
    scenario validation; prioritize missing workloads and discoverability over replacing the system.
  - Landed: `climb` (a load ladder that doubles one workload knob until a rung misses its declared
    frame budget, storing the frontier and every rung as an ordinary run) and a time-boxed measured
    window (`sample_seconds` closes a window, `sample_frames` caps it, at least twenty frames), and
    every uncapped workload now steps on `use_frame_steps()` rather than the frame clock, because a
    clock-derived step leaves most of an uncapped window's frames unchanged.
  - Measured 2026-12-15 (i7-9750H, Wayland, budget p95 `frame.total_ns` ≤ 16.67 ms). Frontiers:
    overload 512 translucent quads (1 024 fails at 31.9 ms, 145.6 M instructions per frame, 142 k per
    draw); edit_latency 8 000 rows (16 000 hits the 10 s timeout); cold_arm 400 cards (800 fails at
    30.8 ms); `pacing` misses 60 Hz at 250 paragraphs. `proportion` frontiers are per arm and differ
    by an order of magnitude, because the arms buy different work per row: **colour 500**,
    **opacity 100** (a composite on every row), **size 2 000**. All three pass a rung now; before the
    starts were lowered none did.
  - Two operational facts the runs established. A rung's 10 s timeout covers the workload's own
    `cargo run --release`, so the first rung of a cold build reports "could not run" — warm
    `cargo build --release -p <workload>-bench` first, which is now written in `bench/README.md`.
    And a demanded *optional* frame metric that the frame legitimately never produced (no pipeline
    built, so no `frame.compositions`) refused an otherwise valid run; the demand check now consults
    the same optionality table the timeseries path does.
    Each finding sits on the item it drives — proportionality, CPU frame operations, the GPU counter
    decision, frame pacing — and this item keeps only what the suite still owes: a `climb.start`
    under 1 000 rows for proportion and both ladders, so they can produce a frontier instead of
    failing on their cheapest rung; a `pacing` statistic that is not one frame; the rungs above the
    current failures; `frame.present_ns` and `frame.spatial_ns` in `proportion`'s capture profile,
    which today leave ~4.7 ms of the colour arm's 9.56 ms frame with no named stage in a report even
    though `frame.unattributed_ns` says the instrument has it attributed (demanding them failed a
    recorder/validator count race and the edit was reverted, so the demand needs that race fixed
    first); and work counters that are arithmetic about the scene, which `frame.triangles` is not.
    Draw-call cost rising 44 k → 142 k instructions per draw is `canvas.md`'s batching audit with a
    number on it, and belongs there.
  - [x] Every ladder now starts at a rung this build can frame: proportion 500 / 100 / 500 by arm,
    scale_ladder 500. Before that none of them produced a frontier, and the timeout that made the
    first rung report "could not run" is documented rather than mysterious.
  - [x] A demanded optional frame metric that the workload legitimately never produced no longer
    refuses the run (`a_demanded_optional_frame_metric_may_be_absent`).
  - [x] The seventh workload, `bench/material_density`, answers the one question the six could not:
    what a box costs *for carrying a shader*. A grid of boxes at a **fixed covered area**, so boxes
    shrink as they multiply and a cost that rises with the count is per-box overhead while a cost
    that stays flat is fill rate. Three arms, one axis apart each — `plain` (no material), `shader`
    (a 64-iteration dependent fragment stage, still a `SurfaceDirect` with `Needs::NONE`, so the
    instance lane can fold it) and `fading` (the same stage behind `opacity=`, so
    `requires_isolation` opens a layer pair per box and the lane can never see it). Read with
    `frame.merged_draws` beside `frame.draw_calls`, because whether the lane fired is half the
    answer. Verified compiling, clippy-clean and resolvable by `riode-bench audit`, and climbed
    2026-12-23: **plain 2 048, shader 2 048 (both at the ceiling, neither reaches its budget),
    fading 128** (256 boxes fails at 29.0 ms p95). What the three frontiers say is on the composite
    item, where it decided the unit prices; what they say about *this* item is that a ladder with a
    ceiling it never reaches has not answered its own question, so the next run raises the ceiling
    rather than the samples.
  - Gate: reproducible configurations report p50/p95/p99, missed deadlines, backlog, environment,
    sample counts and overhead; compare equivalent AppKit workloads where feasible.
  - Needs: share scenario/report infrastructure with `canvas.md`'s large-scene matrix; avoid a second
    benchmark harness.

- [ ] 📊 **Decide the GPU half of the stable counters [M]** — the suite now counts the CPU half of the
  frame's work with no host dependency (retired instructions, branches, cycles, cache misses, opened
  in-process and divided by frames). Shader invocations and primitives processed — the two the
  roadmap ranks above everything else — still have no instrument: `frame.triangles`, `frame.passes`
  and `frame.draw_calls` are the framework's own accounting, not the device's, and a driver-level
  number needs either a vendor profiler's export or a Vulkan query the renderer does not install.
  - [x] The framework's own geometry counter is re-derived, not deleted, and the old reading is
    explained. `frame.triangles` was `(rect + glyph + image vertices) / 3`, which reported 2 for
    1 024 quads because a batch is one shared unit quad drawn across N instances: six vertices in the
    buffer, 2 048 primitives on the wire. The engine now accumulates `vertices / 3 × instances` at
    each of the eight draw sites (`EncodeCensus::triangles`, via
    `encode_census::drawn(vertices, instances)`), reported as `RendererCounters::triangles` and stored
    as the `renderer_triangles` column; `frame_triangles` prefers it and keeps the vertex projection
    as the fallback for older runs, documented as a floor on any batched frame. So **one of the two
    counters this item is named for now exists**: primitives processed is counted where the draw is
    issued, with the same no-host-dependency claim the CPU counters make, since the draw site already
    knows its range and its instance count. What is still missing is fragments shaded — that one needs
    the device, not the framework, and the options below are unchanged.
  - Why: the GPU numbers are the ones a rendering decision rests on, and today a "before/after"
    can only say what was submitted, never what was shaded. The gap is visible the moment a pass
    count drops and the frame time does not: nothing in the suite can tell a cheaper pass from a
    pass that moved its work to fragments.
  - Where: `crates/engines/riode-engine-wgpu/src/renderer/{gpu_time,scene,encode_census}.rs` for a
    query-based count, `crates/core/riode-core/src/runtime/diagnostics.rs` for the counter slot, and
    `crates/bench/riode-bench/src/{config,recorder,report}.rs` for the metric. The alternative — an
    import path from `ncu`/`RGP` — is a different feature with a different owner, and should be
    rejected or chosen here rather than grown beside this one.
    Device *time* is no longer the gap — the nine `frame.gpu_*_ns` stage timings are registered
    metrics now, declarable in a report, so work that moves to fragments shows up as someone else's
    nanoseconds. What is missing is the count of work done there.
  - Gate: one scenario reports fragments shaded per frame with the same stability claim the CPU
    counters make (two runs on a loaded host agree), or the item closes as rejected with the reason
    the device cannot answer.
  - Needs: a decision — vendor profiler import or a `VK_KHR_performance_query` probe. The third
    option, a framework-side coverage estimate, was ruled out by looking at the encoder: the draw
    sites hold vertex-buffer ranges rather than quad rects, so area × passes would mean walking
    vertex data (and the active scissor) per draw on the hot path — an instrument that perturbs the
    measurement it exists to take. The cheap half of this family is already counted instead:
    `frame.merged_draws`, `frame.culled_draws` and `frame.replayed_vertices` are recorded, so a
    change to batching or replay is attributable without any device counter at all. The one number
    the planner computes and never reported was `PlanStats::instance_blocked`
    (`command/batch/plan/run.rs:11`, pinned by `plan/instance_tests.rs`): how many material draws a
    bindless lane would have merged. [x] Now reported, with its texture twin:
    `frame.instance_blocked` and `frame.texture_blocked` carry the census's two counterfactuals
    through `RendererCounters` into the frame record, so a report can say not only what the batching
    merged but how many draws each missing lane would have taken. That is the difference between "the
    instance lane fired" and "the lane was refused, N times", and it is `canvas.md`'s argument.

- [ ] 🔬 **Evaluate build-time pipeline preparation [M]** — Inventory fixed and dynamically composed WGSL,
  signatures, target formats, devices and cache keys; compare build-time validation and pre-generated
  variants, startup prewarming, persistent caches and background compilation.
  - Why: `material_pipeline/lookup.rs` can compile inline when deferral is disabled or dispatch fails;
    `prewarm.rs` joins its worker on drop. Pre-generating shader source is not generally equivalent to
    creating a driver- and device-specific `wgpu::RenderPipeline` at build time.
  - Where: `material_pipeline/{lookup,prewarm,create,compiled,lru}.rs`, `compose/` and `pipeline/`.
    Background compilation and deferral already exist; include `prewarm.rs`'s join-on-drop behavior
    and inline fallback on dispatch failure in the cold-path inventory.
  - Gate: measured cold/warm variant census and feasibility decision cover dynamic paints, binary size,
    cache invalidation, device loss and target platforms; identify removable fallbacks and safe worker
    failure/compilation-error behavior.

- [ ] 🔬 **Audit frame pacing [M]** — Compare `wake = target - estimated cost - margin`, which riode
  already approximates with an average and 1 ms margin, against display feedback, timer jitter,
  missed deadlines, variable refresh and multiple windows. Determine whether the wake anchor should
  be last attempt or last successful present: `WindowSlot::redraw` currently updates `last_present`
  unconditionally, while `RendererCounters.present_interval` is measured only between successful
  backend calls. Examine the Wayland host's choice not to request frame callbacks.
  - Why: an average and a CPU-side last-present timestamp can mispredict the display deadline. It
    has its first failing workload (250 paragraphs at 60 Hz, p99 present interval 36.8 ms) and that
    number is not usable yet: p99 over a ~90-frame window is one frame. The statistic — p95, or a
    missed-deadline fraction — is part of this item, not of the workload.
  - Where: `app/runner/pacing.rs` (`compute_target_interval`, `compute_jit_wake`),
    `app/runner/slot.rs`, Wayland `handlers.rs` and surface refresh-rate adapters. The JIT policy
    already uses average compute plus 1 ms, capped at 85% of interval.
  - Gate: traces compare wake, work, submission and display where available at 60/120 Hz, deferred
    pipeline frames and surface errors; report tail latency/deadline misses and recommend a policy and
    fallback for missing presentation feedback.

- [ ] 🔬 **Map input-to-render ownership [L]** — Trace input dispatch, reactive updates, layout, scene
  creation, encoding, acquisition, submission and platform thread restrictions; inventory `Rc`,
  mutable resources and extension callbacks that cannot cross threads as-is.
  - Why: separating GPU work alone does not eliminate application or layout stalls.
  - Where: `app/runner/`, `runtime/engine/{input,frame,presentation}.rs`,
    `runtime/scheduler.rs`, `scene/`, wgpu `backend.rs` and `renderer/`. `FrameScheduler` owns
    `Rc<RefCell<ReactiveRuntime>>`; this is a concrete constraint on moving application work.
  - Gate: an ownership/thread-affinity diagram identifies feasible boundaries, costs and platform
    constraints; qualify any AppKit comparison by configuration and measurements.
  - Needs: `render-architecture.md`'s renderer publication contract; keep the reactive runtime
    single-owner unless measurements demonstrate a separate need.

- [ ] 📊 **Audit diagnostics and an inspector [M]** — Inventory existing `FrameDiagnostics`,
  `RendererCounters`, cache counters and GPU timings; expose missing correlation and overload metrics
  through the appropriate bench/devtools surfaces after investigating audience and overhead.
  - Why: existing telemetry includes invalidation, layout, cache hits, combined encode/submit and
    delayed GPU timestamps; a new profiler must complement rather than duplicate it.
  - Where: `runtime/{diagnostics,frame_trace,report,frame_profile}.rs`, wgpu
    `renderer/{scene,gpu_time,encode_census}.rs`, bench recorder/report, runtime devtools.
    Existing payload includes CPU phases, cache/upload/draw counters, delayed GPU phases and
    present interval; physical display latency is explicitly not measured.
  - Gate: a metric inventory specifies availability and overhead; correlate input, snapshot, frame and
    presentation IDs where supported, with skipped snapshots, queue depth, retained hit rate, dirty area
    and pipeline-cache/fallback counts where measurable. Do not add overlapping CPU/GPU times together.

- [ ] 🔬 **Design latest-state rendering and bounded queues [L]** — Evaluate immutable snapshots and a
  one-slot latest-wins mailbox against ownership and allocation costs; bound GPU frames in flight
  separately. A mailbox alone does not bound compositor queues or display latency.
  - Why: a slow renderer must not accumulate obsolete visual states.
  - Where: `app/runner/`, `runtime/engine/presentation.rs`, `scene/{scene,chunk}.rs`,
    wgpu `backend.rs` and `renderer/scene/encode.rs`; `Rc` runtime ownership currently limits direct
    transfer of complete engine snapshots.
  - Gate: overload simulation and prototype show bounded pending work, reliable wake/shutdown, no lost
    final update, and measured latency versus current behavior.
  - Needs: ownership audit and baseline.

- [ ] 🔬 **Measure explicit GPU backpressure [M]** — Examine actual frames in flight, outstanding submits,
  upload bytes and pending raster jobs under sustained overload. `context.rs` requests
  `desired_maximum_frame_latency: 2`, but that setting alone is not proof every queue is bounded.
  - Why: a bounded snapshot mailbox can still feed a long GPU or compositor queue.
  - Where: wgpu `context.rs`, `renderer/scene/encode.rs`, `renderer/upload.rs`,
    `renderer/presenting.rs` and layer pools. The surface requests latency 2; separately measure
    submissions, uploads, acquired textures and resource-pool retention.
  - Gate: report actual supported limits and latency/utilization tradeoffs across backends; propose
    separate bounds and latest-pending behavior without blocking input or starving GPU work.

- [ ] 🔬 **Specify semantic input coalescing [M]** — Audit which pointer moves, scroll deltas, resizes and
  reactive updates may be combined; preserve ordered keys, buttons, gesture boundaries and intermediate
  state needed by handlers. Processing transitions and reducing redraws are separate decisions.
  - Why: skipping a picture is safe only when required application semantics survive.
  - Where: `runtime/engine/{input,selection}.rs`, `runtime/pointer_input.rs`,
    `tree/router.rs` and platform `input.rs`/event handlers. Separate event delivery semantics from
    frame invalidation coalescing.
  - Gate: replay tests prove ordering, accumulated scroll and gesture boundaries, and document semantics
    of deliberately coalesced events.

- [ ] ⚡ **Prototype decoupled execution [XL]** — If the audit and baseline support it, separate input and
  application processing from the expensive rendering boundary, publish complete snapshots and
  schedule latest-state frames without an unbounded queue.
  - Why: rendering backlog and blocking presentation should not unnecessarily delay fresh input.
  - Where: runner/host lifecycle, `FrameScheduler`, tree/reactive runtime, scene publication and
    backend ownership. This crosses core and platform threading models; choose a prototype seam only
    after the ownership map.
  - Gate: deterministic slow-render tests retain required events, bound work, present the latest final
    state and preserve damage; compare latency, CPU, memory and throughput against baseline.
  - Needs: ownership, mailbox, `render-architecture.md` generation/damage contracts and input semantics.

- [ ] 🔬 **Evaluate snapshot structural sharing and hot-path storage [L]** — Compare existing generational
  `TreeArena`, scene chunks and renderer batches with immutable shared subtrees, arena-backed
  generations, flattened lists and selective structure-of-arrays storage.
  - Why: full-tree snapshot copies may be costly, but per-node `Arc` can add allocation, atomic and
    locality costs; there is no requirement to turn the framework into an ECS.
  - Where: `tree/{arena,node}.rs`, `scene/{scene,chunk,command}.rs`, compile partition and wgpu
    `renderer/scene_build/`. Existing storage already uses a generational arena and pooled flat
    `Vec<SceneChunk>`; commands and selected resources are shared with `Arc`.
  - Gate: benchmark allocations, copying, cache behavior, traversal and memory on sparse and broad
    updates; establish generation lifetime and resource safety before choosing a representation.
  - Needs: ownership audit and work-proportionality baseline.

- [ ] 🔬 **Investigate priority and deadline-aware scheduling [L]** — Inventory current frame budgets
  and deferred work; evaluate critical input/focus/gestures, visible work, normal updates, offscreen
  preparation and idle maintenance with aging, deadlines and cooperative budgets.
  - Why: optional work should not delay interaction, but required work must not be partially presented
    or starved. The scheduler already bounds repeated reactive drain passes.
  - Where: `runtime/scheduler.rs`, `runtime/callback_budget.rs`, `app/runner/pacing.rs`,
    material `prewarm.rs` and resource loaders. Existing scheduler bounds reactive drain passes and
    damps unstable subscribers; task-priority queues and per-stage deadlines are not implied by that.
  - Gate: overload scenarios demonstrate bounded input latency, eventual low-priority progress and
    atomic required-frame completion; report deadline misses and cost-estimation errors.

- [ ] 🔬 **Audit first-class virtualization coverage [M]** — Build on `ScrollWindow`'s existing row,
  column and cell windows, overscan and reach notifications rather than introduce a duplicate primitive.
  Investigate lists, trees, tables, grids, editors and canvases, including variable-sized content.
  - Why: large logical datasets need bounded mounted work without breaking focus or accessibility.
  - Where: `primitives/src/scroll/window/{mod,range,reach,tracks}/`, scroll area and
    `examples/scroll_demo/`. Existing API windows rows, columns or cells with overscan/reach; audit
    variable-size tracks and focus/accessibility before broadening public surface.
  - Gate: measure mounted/layout/paint work as logical counts grow; identify gaps in variable sizes,
    accessibility, keyboard focus, anchoring and scroll-position stability, with tests for each.

## p3

- [ ] 🔬 **Give the reconciler a depth it can survive [S]** — `ContainerDef::reconcile` and
  `reconcile_children` are mutually recursive, four frames per nesting level (`reconcile` →
  `panic::boundary` → `reconcile_guarded` → `reconcile_children` → `reconcile`), and a subtree
  **1 024** levels deep aborts the process with a stack overflow on the default 8 MB main-thread
  stack; 512 levels is fine and costs 11 ms a frame.
  - Why: measured with `stress.scenario.nest`, and the failure is the one that reads as a crash rather
    than as a slow frame. Real pages sit under 100 levels, so this is headroom, not a bug to chase —
    it is recorded because "deeply nested trees are not supported past ~600 levels" is a limit nobody
    knew the framework had, and because a `panic::boundary` per child in a recursive walk is a payload
    on every level of every frame, not only on the deepest one.
  - Where: `crates/core/riode-core/src/dsl/{container_def,reconcile_children}.rs`. The policy question
    an abort raises — a stack overflow is not a degradation, it takes the process — belongs to
    `never-crash.md`; this item owns the measurement and the depth the tree may have.
  - Gate: either a depth-anchored bound with a diagnostic instead of an abort, or a reason on record
    for why the recursion is the shape worth keeping. Check it with the ladder, not by hand:
    `cargo run --release -p riode-bench -- climb stress.scenario.nest`.

- [ ] 🔬 **Evaluate cancellation of obsolete CPU work [M]** — Identify safe checkpoints, estimate
  remaining versus restart cost, and design anti-starvation before cancellation.
  - Why: aborting on every new generation can prevent presentation; submitted GPU work generally
    cannot be cheaply cancelled.
  - Where: compile/scene-build loops and `renderer/scene/encode.rs`. Cancellation is only practical
    before GPU submission; don't conflate it with cancelling queued GPU work.
  - Gate: sustained input still presents frames, preserves resources and damage, and improves latency
    after accounting for wasted work.

- [ ] 🔬 **Evaluate late-latched composition [L]** — Identify scroll translations, cursor positions, drag
  previews, opacity or transforms that can update late without invalidating layout or prepared content.
  - Why: safe late updates may reduce apparent latency without rebuilding content.
  - Where: `scene/chunk.rs`, wgpu `renderer/scroll.rs`, retained layers and final composite passes;
    verify hit-test/layout transforms stay consistent with any visual-only late transform.
  - Gate: consistency contract and measurements cover clips, hit testing, effects, damage, accessibility,
    exposed edges and stale content; reject arbitrary layout-affecting updates.

- [ ] 🔬 **Evaluate independent composition [XL]** — Study cached content and composition running at
  different rates, including memory, synchronization, invalidation and exposed-region costs.
  - Why: composition may stay responsive during slow content regeneration only while retained content
    covers the visible area.
  - Where: `scene/`, wgpu `renderer/layers/`, retained targets, scroll and host presentation. Existing
    retained layers/chunks are not evidence of an independently scheduled compositor.
  - Gate: measured feasibility report states achievable rates and failure modes under load and compares
    the approach against simpler decoupling.

- [ ] 🔬 **Evaluate retained raster tiles [L]** — Compare independently managed content tiles with the
  existing retained chunks, damage and screen-tile chunk-selection index; an index is not itself a
  raster tile cache.
  - Why: large scrolling surfaces may benefit from partial raster reuse, prefetch and eviction, at the
    cost of texture memory, seams, synchronization and effect dependencies.
  - Where: wgpu `renderer/scene_build/{damage,selection,cache_chunk}.rs`, `renderer/scroll.rs`,
    `renderer/layers/`. Existing screen-tile index selects scene chunks for damage; it is not a
    per-tile texture cache.
  - Gate: compare memory, raster time and latency on large documents; verify seams, effects, damage,
    eviction and optional parallel rasterization against full redraw.

- [ ] 🔬 **Evaluate predictive resource preparation [M]** — Examine velocity-based lookahead
  `position + velocity × horizon` for windowing, glyphs, images, shaping and pipeline prewarming;
  existing `ScrollWindow` reach and overscan provide a starting point.
  - Why: speculative preparation can hide latency but must not mutate application state or take
    resources needed by active interaction.
  - Where: `primitives/src/scroll/window/{reach,range}.rs`, image loaders, glyph atlas/cache and
    material `prewarm.rs`; current reach notifications are edge-crossing signals, not velocity
    prediction.
  - Gate: compare hit rate, wasted work, memory and input latency for direction changes and incorrect
    predictions; enforce cancellation and CPU/GPU budgets.

- [ ] 🔬 **Evaluate opt-in adaptive quality [L]** — Study deferring prefetch or reducing selected blur,
  shadow or offscreen-layer costs under sustained overload, with explicit policy and recovery.
  - Why: optional degradation may preserve responsiveness, but visual correctness, text, active controls,
    accessibility and application requirements must take precedence.
  - Where: material/effect composition, layer/backdrop passes, scheduling and engine options.
    Keep policy opt-in and avoid changing application-authored content or text/control quality.
  - Gate: measured overload/recovery behavior, hysteresis and opt-in controls; identify effects that
    cannot safely degrade and ensure required work and final state are not silently dropped.
