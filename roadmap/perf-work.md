# Frame performance and responsiveness

Investigate responsiveness under load before changing the architecture. Priorities are local to this
feature; AppKit parity is not assumed. Preserve meaningful state transitions while allowing obsolete
visual representations to be skipped.

Shared publication, generation, resource-budget and differential-correctness contracts live in
`render-architecture.md`; spatial workload and representation work lives in `canvas.md`.

Complexity estimates include correctness work: **S** bounded subsystem, **M** existing seams across
modules, **L** cross-crate/ownership changes, **XL** new cross-platform architecture.

## p1

The frame is CPU-bound by a wide margin, and that is the constraint every item below is written
against: at 2 048 boxes covering the window the GPU takes 0.19-0.35 ms against a 4.9-5.4 ms frame, and
the two calls `wgpu` cannot avoid (`create_view` + `present`) are 0.086 ms — 1.7 % of it. Work moved
off the CPU half is cheaper *here* than work saved on the GPU side, and a per-node or per-op cost is
the shape to suspect before a fill-rate one.

- [ ] 🧱 **Chunk at the boundaries a change cannot cross [L]** — A page compiles to **one** scene
  chunk, so a change anywhere re-emits and re-merges every node in it, on a frame that dirtied one
  node and emitted no new command. The remaining cost is not the walk's per-node price, it is that the
  walk happens at all — and at 8 000 rows it is **28.41 ms**, 94 % of the frame (measured below).
  Split the chunk tree at boundaries the tree already knows (isolated children, a box whose size does
  not read its content, the viewport) and let `resolve_replay` keep the chunks a change cannot reach.
  - Why: this is the largest per-frame CPU term left and it is proportional to the document for a
    change proportional to nothing. `resolve_replay` reuses a chunk only when its root is free of
    `SUBTREE_DIRTY`, a flag every ancestor carries for any mark, so today the reuse cache is one
    chunk deep by construction.
  - Where: `pipeline/compile/{partition,stacking,mod}.rs`, `pipeline/compile/context.rs`
    (`resolve_replay`), `scene/chunk.rs` and the `SUBTREE_DIRTY` write in `tree/invalidation.rs`.
  - **The unit this item was written against, measured 2026-12-23.** `edit_latency.control` — one
    changed node, no layout — reported `frame.scene_ops` **77**, `frame.damage_nodes` **1**,
    `frame.layout_visits` **0** at every rung, with `frame.compile_ns` going **0.20 → 0.47 → 0.93 →
    2.23 ms** over 1 000 → 8 000 rows: **0.29 µs per node per frame whatever changed**. Two other
    workloads agreed on the unit (`proportion.pinned` 0.32 µs/node, `material_density.plain`
    0.50 µs/box). So the price of a node that did not change is one walk, every frame — which is why
    the answer was to stop walking.
  - **The two sweeps disagree by 8-12×, and that is the item's first task, not a footnote.** The
    reading below, same arm and same rungs, two days later: 1.62 → 28.41 ms, i.e. 1.6 → 3.6 µs/node.
    Three explanations and one of them is already decided: the arm's own counters differ between the
    sweeps (`frame.scene_ops` **77 → 5**), so this is **not the same scene** — the workloads were
    reworked between them — and the 0.29 µs/node unit cannot be carried forward onto the new rows.
    What remains open is whether the *new* rows cost 3.6 µs each because they are heavier (a row that
    reads its content cannot take a boundary) or because compile regressed while the arm changed.
    Separating those is worth more than the fold: it decides whether this item is "add a boundary
    reason", "revert a regression" or "the arm got heavier and the gate must be restated". Measure one
    rung of the old shape against one of the new before touching `chunk_rule.rs` again.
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
    chunk is whole-tree, and the two nodes a keystroke damages (`frame.damage_nodes` 2, `0.95 ms`)
    compile an 8 000-node stream. The frontier fell 8 000 → 4 000 with it: the walk is no longer what
    misses the budget, the compile is.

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
  - `[ ]` **A run recorded by hand cannot be read back.** Pointing `RIODE_BENCH_STORE` at a fresh
    directory and starting a workload directly writes a complete run that `runs` lists and `show`
    refuses with `unsupported or missing run schema_version; expected 3` — the CLI's `StoreSession`
    writes the version keyspace and the recorder's `BenchStore::ensure_run` does not, so only runs the
    wrapper launched are readable. That is what makes a stuck ladder un-diagnosable without a probe
    patch, and it cost exactly that today. Gate: a hand-recorded run into a fresh store opens with
    `show` and validates.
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
