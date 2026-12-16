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

- [ ] 🧱 **Cut the binding drain's per-evaluation cost [L]** — Measured 2026-12-24, and this is the
  **biggest stage of a frame that changes everything**: `frame.drain_ns` is **2.23 ms at 1 000 bound
  rows, 6.31 at 2 000 and 17.02 at 4 000** — of frames of 4.98, 10.35 and 23.37 ms. Every row of that
  arm reads `use_frame_steps()`, so the count is the document, and the unit was the lever: **2.2 µs
  per binding, then 3.2, then 4.3**.
  - Found, 2026-12-26, and it was the one shared structure the reads contend on: **registering a read
    asked the signal whether this observer was already a reader by scanning the readers it already
    had.** The nth row of a page therefore paid n comparisons to register its own read and the frame
    paid n²/2, which is why the unit grew with the document and why no per-read optimisation could
    explain it. `ReactiveRuntime::subscribers` now holds a `SubscriberList` — the registration order
    the notification walk notifies in, plus a membership index that appears only past the length where
    a scan stops being cheaper than a hash, both behind one type so they cannot describe different
    sets. **The reading this item still owes is the unit**: `frame.drain_ns` per binding on
    `proportion.scenario.colour` has to come down to a number that does not grow with the row count,
    and that number decides whether candidate two below is worth its policy change at all.
  - What is measured, and what that rules out. The style clone left this path already (`apply_sizing`
    diffs in place instead of cloning the whole `NodeStyle` per dimension), and the ordinal walk inside
    `Computed::get` left it in the last pass — 6.5 % of the unit, which is the finding that the drain is
    not allocation-bound. The per-read hash traffic (`track_read` takes a `subscribers` entry per read)
    is O(1) now, since that entry no longer scans its own reader list; what is left is the write half
    (`edit_style` owes the shape watch a `touch` for every value it lands), which is linear and is
    measured against `frame.dirtied_nodes`.
  - Candidate one, landed and **worth 6.5 %, which is the finding**: the ordered walk in `ensure_fresh`
    built a visited set, a stack and an order list per dirty read, and `Computed::get` took four
    `RefCell` borrows where one would do. Both are gone (a one-source derivation has one step, and the
    fresh path is one borrow), and the unit went **2.3 → 2.14 µs per binding**, 500 rows 1.07 → 0.92 ms.
    So the drain is *not* allocation-bound, and the next reader should not re-derive that: what is left
    is the write half, where each binding that lands goes through `edit_style`, which owes the shape
    watch a `note_touch` entry plus the epoch comparison it feeds. Both are proportional to *reads and writes*, not to bytes
    copied, which is why the only lever left that changes the shape of the number is doing fewer of
    them: candidate two.
  - Candidate two, and it is a policy change: value-gated propagation, i.e. an unchanged computed does
    not queue its subscribers. It contradicts a promise this tree makes out loud —
    `reactive/memo.rs:14-21` says "there is no equality filter … that keeps `T: PartialEq` off the
    signature", pinned by `memo_tests.rs:142,169` — so it can only be an opt-in surface
    (`Signal<T> where T: PartialEq`), never a default. It also cannot see a binding whose dependency is
    a *flag* (`DirtyFlags::INTERACTION`, `scheduler.rs:202`) or a compute closure with side effects:
    skipping the recompute drops its writes. Neither limit is a reason not to build it, but both say
    the surface is where the decision lives, not the scheduler.
  - Where: `reactive/{memo,signal,computed}.rs`, `runtime/scheduler.rs`, `tree/binding.rs`,
    `dsl/prop.rs` (`apply_sizing`, for the write half that already landed).
  - Gate: `proportion.scenario.colour`'s `frame.drain_ns` per binding drops under 1 µs with
    `frame.reactive_bindings` unchanged, and `edit_latency`'s 2-binding frame does not regress.
  - Read with `frame.reactive_bindings` beside it: drain ÷ bindings is the unit, and a page that
    evaluates 1 000 bindings to change two is the shape to look at next.
  - Read 2026-12-27, and it moves the item's target: **the drain is not registration and not the mark.**
    The three domain subscribers a group registers — `router.measure_sub/paint_sub/scroll_sub`
    (`tree/router.rs:65-112`) — are memoised per node (three hash lookups, no allocation), and
    `arena.mark_dirty` costs one small-vec push, one ancestor walk that breaks on the first ancestor
    already carrying `SUBTREE_DIRTY`, and one chunk-owner lookup. Neither is µs-scale. What is left, and
    what the unit is actually measuring, is the **rebuild of every child of the changed list**: a keyed
    list re-reconciles all N children per frame, each a full container reconcile (provider publish, the
    three subs, `NodeBindings::from_store`, `apply_style` over ~40 fields, `attach_declarations`, the
    unconditional mark, then the first evaluation of every dynamic prop). So the recoverable work is
    "do not rebuild a child that did not change" — which is the reconcile item below, not a policy
    change in the scheduler — and candidate two's value-gated propagation only pays its part of it.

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
    2.52 to 12.49 ms. So the frontier is **8 000 rows** for a 32-row change, and at that reading
    everything it paid for above the change itself was one term: `frame.compile_ns` 0.12 → 2.54 ms over
    that sweep, i.e. **~0.3 µs per node, per frame, whatever changed**. Content-level invalidation has
    since taken that term apart (2026-12-24: 0.038 → 0.193 ms over 1 000 → 8 000 rows, **24 ns per row**,
    frames 0.54 → 0.80 ms), so what the audit still owed was not the compile walk but the two stages
    with no unit price — both of which have one now, below — and the damage walk's own price, which the
    colour arm reports: **0.42 µs per visited node** — 0.031 ms at 1 000 rows and 0.273 at 8 000 in the control
    arm, 3.36 ms at 4 000 rows in the colour arm.
  - **Shaping has a price now, as a pair** (2026-12-26). `marker.text_cache` already spanned the
    shaping funnel — `TextContext::shape` is the only place a layout is shaped — and the open question
    was a choice the code could not make: cold shapes only (the work, zero on a cached frame) or every
    call (the lookup, never zero on a text page). The answer is both: `marker.text_shape` spans
    `ParleyEngine::shape` alone, so the difference is what asking costs and the second number is what a
    page pays to be right. Demanded by `edit_latency`'s edit profile, the one arm whose text re-flows
    inside the measured window; `scale_ladder`'s text arm deliberately does not demand it, because it
    shapes while mounting its rung and a probe demanded but never fired inside the window is a refused
    run. **The reading is what is owed**: `marker.text_cache` minus `marker.text_shape` on
    `edit_latency.type_tail`, against its `marker.text_cache.calls`.
  - **Layout has a denominator now.** `frame.layout_visits` was never a node count: it sums the
    *regions* the box report keeps — outermost recomputed boxes plus cache hits — so a nested page
    reports one visit for a subtree that evaluated hundreds of nodes, and dividing `frame.layout_ns`
    by it read a price per region. `frame.layout_nodes` (`LayoutDiagnostics::total_nodes`, one per node
    evaluated below the root) is demanded by the four workloads that ask layout questions. Read it
    against `frame.layout_ns` on `stress.scenario.swarm`, the one arm that lays a document out every
    frame: 33 ms there was the largest single stage in the suite and this is the unit it never had.
  - The report that keeps those regions was also quadratic inside the pass it reports on: it asked "is
    this box contained" against every rect kept so far in the frame, so a page of flat recomputed
    siblings paid a scan of the page per row. `LayoutResult::subtree_mark` bounds the eviction to what
    a node placed. One documented difference: a rect recorded before the subtree began and
    geometrically inside it — an absolutely placed sibling overlapping this box — is kept rather than
    evicted, which is the more useful report.
  - What the audit still owes, and it is now only readings: the shaping pair above, the paint side at
    the command level (`frame.scene_ops` / `frame.draw_calls` / `frame.compile_ns` exist and are
    demanded, so paint and shaping are both attributable for the first time), and the per-*change* cost
    for the dirty categories the probe does not move — translation, text, dimensions and handler
    writes, rather than the colour and opacity arms it was built on.
  - Where: `tree/{flags,invalidation,router,cache}.rs`, `runtime/{scheduler,boundary,diagnostics}.rs`,
    layout and compile pipeline. `DirtyFlags` has MEASURE/LAYOUT/PAINT/INTERACTION/SCROLL plus
    SUBTREE_DIRTY; `mark_node_dirty` propagates measurement to ancestors until a boundary or
    non-content-fitting parent. COMPOSITE and STYLE are not currently flags.
  - Gate: reproducible small-change/large-tree workloads compare visited nodes, layout, shaping, paint,
    damage and hit testing; flag avoidable work without weakening correctness. First entry is the
    2 000-row / 32-row-touch workload in `bench/proportion/`, which must report bindings and nodes
    per pass and leave no stage unattributed.

- [ ] 🧱 **Give a paint a value identity, not an address [M]** — The largest measured term in the
  suite, and it is one line of `PartialEq`. `Chain::eq` and `ShapeContainer::eq`
  (`foundation/{chain,shape}.rs`) are `Arc::ptr_eq`, so a box that restates the *same* `fill=` or border
  builds a new shape on every rebuild and compares **unequal**: the node marks, the column re-solves, the
  chunk re-emits, and every painted box on the page pays for a declaration that did not change.
  - Measured, and it is the whole difference between two runs of one page: `scroll_storm.scenario.restate`
    with `fill=` and a `stroke=` on its rows reads **8 001 dirtied nodes, 12 004 layout nodes, 2.19 ms of
    compile and 680 ms a frame**; the same page with the paint removed reads **0, 0, 22 µs and 40.6 ms**.
    Nothing else differs between those two runs — same rows, same count, same rebuild.
  - Why it is not simply "fix the comparison": the address *is* the identity the pipeline cache and the
    instance lane want (two structurally equal chains are two programs until proven otherwise), so the
    answer is a canonical one — intern a chain at `Chain::collect`/`ShapeContainer::new` and hand back the
    same `Arc`, or give both types a composition signature computed once at construction and compare that.
    The engine already trusts such a signature: the instance lane keys on the pipeline cache's program
    signature, which is why "no two boxes of one `fill=` shared a key" was resolvable at all.
  - Where: `foundation/{chain,shape}.rs` (the two `PartialEq` impls), `foundation/layer_paint.rs` (the
    four slots), `dsl/paint_props.rs` and `primitives/` (the builders that construct one per element),
    `engines/riode-engine-wgpu/src/compose/` (the signature the cache already computes).
  - Budget: `scroll_storm.scenario.restate`'s `frame.dirtied_nodes` with a painted row — 0 when a
    restated paint is equal, 8 001 today — and `frame.compile_ns` at 22 µs rather than 2.19 ms. The
    caution is a *false* equality: a signature collision is a wrong shader, so the gate is the compose
    suite plus `material_density`'s draw counts, not the frame time alone.
  - Gate: a painted, restated page reports the same counts as an unpainted one, the compose and
    reference-optimised-equivalence suites stay green, and `material_density`'s `frame.draw_calls` is
    unchanged.

- [ ] 🧱 **Spend less on a rebuild that changes nothing [L]** — With the mark and the paint identity
  answered, the floor of a restated page is the rebuild walk itself: **`frame.drain_ns` 40.10 ms of a
  40.60 ms frame** for 2 000 rows — 12 004 nodes reconciled, **3.3 µs per node**, every frame, for
  elements whose every field equals the one already in the tree.
  - The walk, in order: the segment re-flattens (2 000 `Element`s allocated), `reconcile_children` diffs
    2 000 keys, each child runs a full `ContainerDef::reconcile` (provider publish, three router lookups,
    `NodeBindings::from_store`, ~40 `settle` comparisons, `attach_declarations`, `eval_first`), and the
    same happens once more for each nested box. All of it now ends in "nothing changed", which is the
    point: the answer is cheap and the question is not.
  - The shape that would fix it is identity at the element level — an `Element` that knows it is the same
    build as last frame (a memoised row body keyed by its props, or an `Arc` the list reuses) so the whole
    subtree is skipped without being walked. That is also what `snapshot structural sharing` wants, and it
    is why this is [L] rather than [M]: it changes what an element *is*.
  - Where: `dsl/{children,reconcile_children,container_def}.rs`, `dsl/element.rs` (the erased node), and
    every list builder that allocates a subtree per frame (`primitives/src/scroll/window/segment.rs`,
    `dsl/children.rs::keyed`).
  - Budget: `scroll_storm.scenario.restate`'s `frame.drain_ns` per rebuilt row (20 µs today) and
    `frame.total_ns` (40.6 ms for 2 000 restated rows). `proportion.scenario.pinned` is the control: 32
    rows change, 4 000 are rebuilt-and-identical, so the same unit is read on a page that is not a scroll.
  - Gate: a restated page's drain falls without its `frame.dirtied_nodes` moving off zero and without a
    changed row going stale — `flood` (every row changes) must keep laying out, and the remount,
    presence and keyed-list suites must stay green.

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
  - **Recorded 2026-12-16, from the canvas, as the report this item exists for.** The owner reports
    that `examples/draw` "takes more than 1 second to register the click sometimes" while dragging
    one rectangle and zooming, and that the lag feels wrong *because* the work should be on the GPU.
    What was measured, with a throwaway headless probe driving the real `draw::Page` (debug build,
    1200 × 800, exactly one rectangle placed; not a harness arm, so nothing here is a bench number):

    | gesture | frame p50 | p95 | max | drain | repaint | commands / surfaces |
    | :-- | --: | --: | --: | --: | --: | :-- |
    | idle | 0.07 ms | — | 0.2 ms | 0 | 0 % | 0 / 0 |
    | pan, one pointer move a frame | 0.50 ms | 1.3 ms | 2.2 ms | 0.10 | 98 % | 1 / 1 |
    | drag the rectangle | 3.74 ms | 8.2 ms | 10.1 ms | 2.52 | 6 % | 11 / 6 |
    | wheel zoom | 4.22 ms | 12.5 ms | 25.2 ms | 1.93 (17.9 in the spike) | 49 % | 18 / 11 |
    | 8 pointer events a frame | — | — | — | input alone 0.7–2.9 ms | | |

    Two facts follow and neither is a guess. **The CPU frame is not a second:** nothing in the table
    produces a one-second click, and the GPU cannot be the leak either — this page opens **zero
    layers** and 1–18 draws, and the file's own baseline (`:16`) puts the GPU at 0.19–0.35 ms of a
    4.9–5.4 ms frame. So the second is spent **between** the platform callback and the frame, or
    after the present, and neither interval had a counter before this pass.
  - **The counter this pass added:** `FrameDiagnostics::input_wait` — the age, at dispatch, of the
    *oldest* queued input. `timings.input` cannot see it: that span starts when the queue is already
    full, so an event that waited for a frame to exist costs zero inside it. Four tests pin it
    (`runtime/engine/input_wait_tests.rs`): a queued press reports its wait, a burst reports its
    oldest arrival rather than its newest, a settled frame reports `None` rather than zero, and the
    stamp is spent by the dispatch so one late click cannot become a permanent claim. `stats.rs`
    prints it as `input wait X ms` (the window's maximum), and `examples/draw/main.rs` now installs
    `fps::Fps` + `stats::Stats` — the demo that reported the lag had **no readout at all** before
    this, while `mask_lab` and `demo_liquid_glass` had both.
  - **Two candidates, each a measurement away — do not treat either as the cause.** (a) A click that
    leaves a frame owed while `redraw_pending` stays false waits for the loop's idle poll
    (`app/runner/slot.rs:26`, 500 ms) and the idle branch only asks for a redraw when an extension's
    `on_idle` answers yes (`app/runner/lifecycle.rs:199`), which a demo with no extensions never
    does. Note the trap in testing this: installing `fps` (as this pass did) gives the loop an
    extension that wants idle frames, so the demo may get *faster* for a reason unrelated to the fix.
    (b) The first interaction after an idle stretch compiles materials inline; `:289`'s synchronous
    fallback count is still owed, and the zoom row above has a 17.9 ms drain inside a 25.2 ms max
    frame that nothing yet attributes.
  - **The owner's first readout, same day, one click.** `RIODE_STATS=1` on `examples/draw`:

    ```
    stats | 287/s presented · 0/s rebuilding | frame 1033.17 ms · budget 29612% · ceiling 1/s |
            p50 1033.17 p95 1033.17 max 1033.17 ms · late 1/183 |
            raster 1032.85 encode 0.00 scene 0.00 compile 0.12 layout 0.01 spatial 0.00 ms |
            repaint 100% (1 rects) · input wait 2.9 ms · chunks 10 (10 cached, 0 layers, 0 draws)
    ```

    Read against the table above, this narrows the second to one place and clears three: the input
    queue waited **2.9 ms** (candidate (a) is not what the owner saw), `compile` and `layout` are
    0.01 ms, and the frame drew nothing new — `0 layers`, `0 draws`, 10 cached chunks — while
    repainting a single rect. **All 1032.85 ms are inside `raster`**, and of the parts of `raster`
    that were *printed*, `encode` and `scene` are 0.00. So the second is in a stage that had no
    column: `acquire` (`get_current_texture`, i.e. the compositor or a swapchain with every image in
    flight), `pre_encode` (a synchronous pipeline/material build), `plan`, `submit` or the driver's
    `present` call — all five exist as counters and none were on the line.
    - **Landed with this record:** `examples/common/stats.rs` prints them —
      `raster X [acquire · view · pre · plan · submit · present] · encode · scene · compile · layout ·
      spatial`. One more click decides it, and no new engine counter is needed to read the answer.
    - **Resolved, 21:51 run, one click on the bottom button** (`Vulkan / Mailbox`, RTX 2070 Max-Q):

      ```
      frame 1029.90 ms | raster 1029.63 [acquire 1011.96 view 0.04 pre 12.49 plan 0.61
                                          submit 0.23 present 0.18]
                      | encode 0.00 scene 0.00 compile 0.10 layout 0.01 spatial 0.00 |
      repaint 100% (1 rects) · input wait 3.1 ms · chunks 10 (10 cached, 0 layers, 0 draws)
      ```

      **`acquire` is the second** — and the first reading of it was wrong. It is not purely the
      compositor's: `wgpu-hal`'s Vulkan `acquire` (30.0.2, `vulkan/swapchain/native.rs:418`) opens
      with `wait_for_fence(fence, previously_used_submission_index, timeout_ns)` — a wait for **the
      previous submission that drew on this image to finish on the GPU** — and only then calls
      `vkAcquireNextImageKHR`. So a second in this column is either a second of *our* GPU work, or a
      second of a presentation engine sitting on the image; the column alone cannot tell them apart.
      What follows is still exact about the mechanism: our `acquire` (`renderer/presenting.rs:135`)
      calls `Surface::get_current_texture`, which calls
      `acquire_texture(Some(Duration::from_millis(1000)), …)` — `wgpu-core-30.0.2/src/present.rs:32`
      (`FRAME_TIMEOUT_MS = 1000`) and `:178` — so a starved Vulkan swapchain blocks for **exactly one
      second** and answers `Status::Timeout` (`present.rs:264`), surfaced to us as
      `CurrentSurfaceTexture::Timeout`. Measured 1011.96 ms = the 1000 ms timeout plus the ~12 ms of
      what our recovery arm then does (`pre 12.49` in the same frame): that arm lumps `Timeout` in
      with `Outdated | Lost` and **reconfigures the whole swapchain before retrying**
      (`presenting.rs:140-153`). The retry succeeds — which is exactly why "the click ends up going
      through at some point", one second late, instead of failing.
      - Why no image was free: nothing releases a swapchain image but the compositor, and this app
        hands it **~292 frames a second** (`present_mode` prefers Mailbox, `context.rs:270-278`, with
        `desired_maximum_frame_latency: 2`, `:320`). The pacer's target is
        `surface.refresh_rate_millihertz()` **or a constant 240** (`pacing.rs:44-48`), and the
        late-latch wake starts each frame `avg_compute + 1 ms` *before* the deadline
        (`pacing.rs:51-59`), so the steady-state period is `interval − ~1 ms`: 292/s against a 240/s
        target is 1/292 = 3.42 ms against 4.17 − 0.75, which is the measurement, not a guess. Any
        delay in the compositor's frame callbacks is then a freeze of *our* thread, because we are the
        ones blocking in acquire.
      - **`--fps 60` does not remove it.** The owner ran it and the freeze remained, which kills
        the rate theory above as the *cause*: a session that asks for 60 frames a second still hit a
        one-second acquire stall. So the stall is the presentation engine refusing to lend an image on
        its own schedule, and the two things left to separate are the **present mode** (`Mailbox` is
        requested, `context.rs:270`) and the compositor/driver itself.
        - **Landed for that:** `RIODE_PRESENT=fifo|mailbox|immediate` — a `PresentChoice` dial in
          `options.rs` that `pick_present_mode` honours when the surface offers the mode and falls
          back to the default order when it does not, on both the boot path and every reconfigure
          (`context.rs:270`, `:467`, `:697`). `Mailbox` is the low-latency arm and the one a
          compositor can starve; `Fifo` lets the presentation engine pace the loop. One run of each
          answers the question without a rebuild.
      - **Two fixes, and the second is a decision rather than a patch.** (A) Recovery: a `Timeout` is
        back-pressure, not a stale configuration — rebuilding the swapchain inside the frame is what
        puts the stall on the click, and reconfiguring also throws away the images the compositor
        might have released. Splitting the arms is the change; the shape it should take is *skip this
        present, re-arm the debt, try at the next interval*, because returning an error would spin:
        the loop would immediately ask again and pay another second. (B) Exposure: never present more
        often than the target interval, and do not invent 240 Hz when the platform reports no rate
        (`FpsLimit::Auto`'s doc claims it "locks presentation to display refresh rate"; it does not).
        With (B) alone a compositor hiccup costs one dropped frame; with neither, it costs the whole
        second.
      - **`RIODE_PRESENT=fifo` does not remove it either.** The owner ran it and the freeze
        remained, so the present mode is not the cause either: the presentation engine withholds an
        image under both arms. That closes the three theories that were ours to test from the inside
        — *we ask too often* (refuted by `--fps 60`), *we ask for the wrong arm* (refuted by `fifo`),
        *our frame is slow* (refuted by the headless probe: the same `draw::Page` idles at 0.07 ms
        and pans in 0.50 ms p50). What the two runs leave is a token the compositor stopped returning
        for ~1 s.
      - **Revision of fix (A) in light of that.** Skipping a timed-out present and retrying at the
        next interval would, on this evidence, spin: every retry on the *same* swapchain times out
        again, so the loop would pay a second per frame until the compositor released. The
        reconfigure is not what costs the second, it is what *recovers* from it (the retry after
        `pre 12.49` succeeded immediately). So (A) stays as-is, and what is worth changing is
        *duration*: one second is `wgpu`'s own constant, not a dial we own
        (`wgpu-core/src/present.rs:32`), and the public `Surface::get_current_texture` takes no
        timeout (`wgpu-30.0.2/src/api/surface.rs:148`).
      - **What the platform on this machine actually does with a new window** (read, not guessed):
        Hyprland with `animations.enabled` on, `windows` (open) at `speed = 3` with a custom bezier,
        `fade` at `speed = 3`, `blur` on, `allow_tearing = false`
        (`~/.config/hypr/general.lua:15,44,66-69`). A window-open animation plus blur is the one
        window in the run where a compositor legitimately holds the client's buffers while it
        composites its own snapshot — and the stall lands there in every run: **once per session,
        starting ~1.0 s after boot**, in the same window as the devkit's `Hot-reload ready` line
        (`1.09 s` in the `--fps 60` run, `1 reloads`), never again afterwards. Labelled a candidate,
        not a finding: nothing inside this process can observe a compositor's buffer bookkeeping.
        - **Two discriminating runs, no rebuild needed.** (1) `hyprctl keyword animations:enabled
          false` before launching — if the stall goes, it is window-open compositing. (2) Any other
          Vulkan client for five seconds under the same compositor (a plain `vkcube`, if installed)
          — if it stalls at ~1 s too, the process under test is the compositor and not `riode`.
        - **Landed for the depth half of it:** `RIODE_FRAME_LATENCY=1..=8` (`options.rs`) sets
          `desired_maximum_frame_latency`, i.e. how many images the swapchain is deep
          (`context.rs:335`, threaded through `surface_configuration` and `surface_startup`, `wgpu`
          clamping to what the adapter reports). Depth 2 is the default and unchanged; depth 4
          survives a compositor sitting on three images, which is the mechanism the candidate above
          predicts. It costs one image and one frame of input latency, so it is a dial and not a new
          default: `RIODE_FRAME_LATENCY=4` is the run that tells us whether the mechanism is real.
      - **Three of those candidates are now refuted by running them.** `RIODE_FRAME_LATENCY=4` with
        the app left idle **5 s before the click** still froze, which kills the depth theory and the
        window-open-animation theory together: five seconds in, Hyprland's open animation is long
        over and the swapchain has all the images it will ever have. The `hyprctl keyword
        animations:enabled false` run could not be made on this setup (the keyword is refused), so
        the compositor side is not *excluded* — but it no longer has a mechanism that survives the
        idle-then-click shape. Hot reload is excluded too, by the owner: the bug appears before and
        after a reload, not with one.
      - **The shape of the repro is now the owner's, and it is sharper than any of the above: the
        stall is on *first mount of the picker card*, and a zoom or recentre click is clean.** The
        card is fifteen `Cell`s, each a rounded box with a hover wash, a `<svg>` mark and a label,
        inside one floating `col` with `stroke`, `shadow` and `clip` (`examples/draw/picker.rs`) —
        i.e. on first mount the frame sees material compositions that nothing on the page has drawn
        before. That is the difference between the click that stutters and the clicks that do not.
      - **What is still missing is the one number that splits our GPU work from the display's**, and
        it is now in the readout: `stats` prints `passes max X.XX ms` (largest `GpuPassTimes`
        total in the window, sampled on frames that never present too) and `compiled N` (material
        compositions built in the window). A frozen window reading `passes max ~1000 ms` is our
        submission; a frozen window reading `compiled 1` with `passes max` in the micro/millisecond
        range is a pipeline created at first mount; a frozen window with neither is the presentation
        engine holding the image after all. One `RIODE_STATS=1` run with a picker click decides
        between the three, and the answer picks the fix rather than the other way round.
        - Owed with it: `RendererCounters::compositions` counts a composition *built mid-frame*, not
          a compile that was deferred to the prewarm thread (`material_pipeline/lookup.rs:96`), so
          the number names the inline arm only. If the click shows `compiled 0` and still stalls, the
          next instrument is the deferral itself: how long the compile thread held the driver lock,
          and whether the frame that draws the new pipeline is the one that stalls.
      - **Reproduced in `riode-bench`, and the cause is ours** (2026-12-16, RTX 2070 Max-Q, Vulkan /
        Mailbox, 1500×940). A workload for it now exists: `bench/draw_canvas/` — the demo's own page,
        copied, driven by a scripted pointer — with three arms over one page (`idle` sends nothing,
        `open` presses the shape button, `place` then presses the card's first cell). Two things had
        to be instrumented first, and both are recorded metrics now:
        - `frame.input_wait_ns` and `frame.input_latency_ns` — the engine's `input_wait` was never
          plumbed into the store, and the click-to-pixels number is that wait *plus* the frame:
          the two halves a person's click is spent in. The recorder's existing `action_to_present`
          (a handle action paired with the next present) is the third and the end-to-end one.
        - `canvas_outcome`, read back from the tree after the frames settle (`open` / `placed` /
          `missed` / `none`), because a scripted click that misses its target and one that lands are
          the *same events* and only the node the page grew says which happened. Measured 10 runs out
          of 10: `open`, i.e. the card does mount — the workload is not measuring a hover wash.
        - **The click, before the fix:** `action_to_present` **1 016 141 702 ns**, one press on the
          shape button. Per-frame: frame 30 dispatches the move and the press, frame 31 the release,
          frames 31 and 32 `present.dropped reason=deferred`, frame 33 `acquire 1 009 256 203 ns`
          with everything else in that frame at ~2 ms.
        - **The mechanism, from `RIODE_TRACE_FRAME=1`:**
          ```
          frame=31 stage=encode.deferred reason=material
          frame=31 stage=present.dropped reason=deferred
          frame=31 stage=present.deferred reason=material-compiling
          frame=32 … the same two lines …
          frame=33 stage=present.acquire recovering waited_ns=1000010486 reason=Timeout
          frame=33 stage=present.end elapsed_ms=1021.80
          ```
          A frame that defers **had already taken a swapchain image and dropped it**. Nothing returns
          a taken image but `vkQueuePresentKHR` or a reconfigure — the presentation engine still
          counts it as ours — so two dropped frames exhausted a depth-2 chain, and the next frame that
          needed to present blocked out wgpu's `FRAME_TIMEOUT_MS`: 1 000 010 486 ns measured against
          the 1 000 000 000 constant, back as `Timeout`. **No GPU work was pending** — the deferred
          frames had submitted nothing, so the `wait_for_fence` that opens acquire returned at once
          and the second was inside `vkAcquireNextImageKHR`. Not the compositor, not the GPU, and not
          the depth dial: `RIODE_FRAME_LATENCY=1|2|4|8` reproduce it at every depth (more images, more
          drops, same timeout), which is why the owner's depth-4 run froze too. The reconfigure in our
          recovery arm is what *ends* the stall, so it was never the cost.
        - **Fixed by acquiring where the decision to present is made.** `Presenting::render_frame` no
          longer acquires; `render_scene_offscreen_inner` takes the `Surface`, and `encode_scene`
          acquires after `materials.take_deferred()` has answered, immediately before the blit.
          `Encoded::Submitted` carries the image out (`PaintedFrame { counters, target }`) so the
          caller presents exactly what it took, and a deferred frame takes nothing. `apply_scroll_
          shifts` moves with it: it was already running on frames that never presented, which moved
          retained pixels twice. After the fix, 10 runs of the same arm: **0 acquire timeouts,
          0 dropped images**, and `action_to_present` **151–187 ms** (median 165 ms) where it was
          1 016 ms. The owner's read on the real app, same build: "still not instant but it's opening
          way faster now".
        - **The remaining 165 ms measured, and it was the compile, not the deferral.** Timestamped
          trace of the same arm, cold pipeline cache, split from the press dispatch to the frame that
          presented: input wait **0.03 ms**, tree rebuild and layout of the card's 40 nodes **2 ms**,
          chunk compile **0.15 ms**, six compositions **0.18 ms**, the six pipeline compiles
          **149 ms** (27.8 / 40.6 / 26.5 / 11.6 / 11.3 / 31.5, one thread, one after another, across
          eleven dropped frames), the frame that finally presented **13.1 ms** (532 draws, 12 passes,
          blit). Inside a compile, `create_shader_module` — our own naga front-end — is 1.0-1.7 ms and
          everything else is `create_render_pipeline`: 2-5 ms on a pipeline-cache hit and **10-40 ms
          on a miss**. So the driver's JIT is the whole of it, and the frame is not slow at all.
        - **Landed: the compile threads became a pool** (`material_pipeline/prewarm.rs`,
          `RIODE_COMPILE_THREADS`, `RenderOptions::compile_threads`). The one-thread rule was written
          for the *cache*, whose results are keyed, not for the compiles, which are independent
          signatures. Click to pixels, trace-derived, three runs an arm: one thread 163.3 / 166.4 /
          173.9 ms, four 70.6 / 78.5 / 73.1, eight 79.9 / 69.9 / 70.7 — so four is the knee, and the
          shipped default is that knee bounded by the machine's own core count. The pooled wall time
          is the longest single compile (41 ms) plus the presenting frame, i.e. the residual is now
          structural rather than owed to serialisation.
        - **Landed: the pipelines a click compiles are now persisted**, and they never were. The
          write-back sat behind two gates that both fail for this burst — it was only reached on a
          frame that *submits* (a deferred frame returns before it, an idle page never gets there) and
          it was throttled to one write per 2 s after the previous write. Evidence: three consecutive
          runs on one cache directory left the blob at **218 385 bytes, byte-identical**, while the
          page's own five pipelines went 10-33 ms on the first run and 2.6-6 ms on the others, and
          the card's six stayed **11-51 ms in all three**. With the cache off the page's five degrade
          to 10-36 ms and the card's six do not move — they were never hits to lose. Now debounced on
          the last compile *landing* and written from the backend's `Drop`, where the device is still
          alive: the blob grows to 315 945 bytes, those six cost 3-9 ms, and `pipeline_cache.data` is
          a trace event so a backend that refuses to hand the cache over says so instead of being
          silently unpersistable.
        - **Measured, both arms, `action_to_present`, no trace, 1500×940, RTX 2070 Max-Q:**

          | state | before | after |
          | :-- | --: | --: |
          | first click of a process, cold cache | 151-187 (median 165) | **54-59** |
          | click with the cache warm | 151-187 | **14-16** |

        - **The inline arm was measured too and it does not win.** `RIODE_DEFER=0` (a dial added for
          this): 140-157 ms with one thread and 138-152 with four, against 151-164 deferred — a wash,
          and the pool buys nothing there because the frame thread still compiles the six one at a
          time. Deferral plus a pool is the combination; neither half alone moves it.
        - **What is left is the first mount measured against a repeat, and it is the build and
          nothing else.** `bench/draw_canvas` gained `scenario.reopen`: the same button pressed
          twice, thirty frames apart, the second recorded as `reopen-picker`. The subtraction
          `open - reopen` is therefore the pipeline build with the page, the damage, the encoder and
          the swapchain held constant. Warm disk cache, three runs an arm: **first open 21-24 ms,
          reopen 1-2 ms.**
        - **The frame that draws it, with those materials resident, is 2.2 ms** — trace-free, from the
          engine's own spans on the presenting frame: `total 2.20 · pre_encode 1.50` (of which
          `scene_build 1.43`) `· encode 0.56 · acquire 0.03 · submit 0.09 · present_call 0.13`, with
          51 ops, 9 passes and 396 draws. Everything a person waits for on a click is a material
          this process has not built before.
        - **Not the masks, and this card has none.** Neither `bench/draw_canvas/picker.rs` nor
          `examples/draw/picker.rs` uses `mask=`. The frame *declares* 47 nodes, 76 passes, 44
          groups and 22.5 MB of transients, and *executes* 9 passes and 0.56 ms of encoding, because
          the plan's groups fuse. A masked card would add capture passes and read as
          `raster.capture`/`composite_passes`; this one has zero, and the frames that draw it are the
          cheap ones. The six compositions it does need are six distinct paint chains (background,
          stroke, shadow, wash, mark, label), not six masks.
        - **More threads do not help past four, and the ceiling is inside the driver.** Warm cache,
          first open by pool size, three runs each: one thread **31/31/32 ms**, two 23/24/30, four
          **18/18/28**, eight 19/27/31. Wall time stops tracking the pool and starts tracking the
          compile call itself — the same thing that made the single longest pipeline the cold arm's
          floor.
        - **A hit is still 3-6 ms a pipeline**, and it splits two ways: `prewarm.split` puts 1.0-1.7 ms
          in `create_shader_module` (our own naga front-end, once per process, which no cache can
          remove) and 2-6 ms in `create_render_pipeline` against a warm cache (10-40 ms cold).
        - **A burst of clicks does not make the page slow, but it makes every click late.**
          `scenario.burst` presses a hundred times at a one-millisecond cadence. Frames stay 1-4 ms
          (worst 12.5), while `action_to_present` goes to p50 18-38 ms and p95 **78 ms**, and
          `frame.input_wait_ns` — the queue's own age — peaks at **7-9 ms**. Two structural facts fell
          out of driving it, and both are about the engine rather than the load: a press **and its
          release queued into the same drain never become a click** (the card does not mount at all;
          `canvas_outcome` reads `missed` on every run), so a page cannot see more than one click per
          frame; and once the card is open it covers the button's own centre, so a burst aimed there
          stops toggling and the arm measures a soak rather than a fixed load. It needs a target that
          does not move before its tail is quotable. The `missed` outcome itself is unexplained: the
          queue is a plain `Vec` drained in order (`runtime/pointer_input.rs:17`), so nothing coalesces
          a press with its release, and the cause must be in the arm's own driver. Unread; not quoted.
        - **When the click fires is worth no frame at all — the first read of that measurement said
          otherwise, and it was reading the driver.** Everything about a click is settled at the
          release (`input/router.rs:798-846`), which looks like a frame: a press on one frame does
          nothing until its release is drained. It is not. Queued input is dispatched **before** the
          passes (`runtime/engine/frame.rs:181`) and `runner/frame_flow.rs::present_one` presents the
          frame that dispatched it, so a click is painted by the frame that learned about it whatever
          settles it; `input_latency_ns` is `input_wait_ns` plus the frame for exactly that reason
          (`crates/bench/riode-bench/src/config.rs:136-145`). The swap that measured uncapped **12-16
          against 14-17 ms** and paced 60 Hz **21-22 against 37** was the scripted pointer's own hold:
          it lifts one frame after it presses (`bench/draw_canvas/main.rs`, `RELEASE_AFTER = 1`). What
          press activation saves a person is that hold — 50-120 ms of it — and it is saved as
          *responsiveness*: the answer starts while the finger is still down. Nothing below one frame
          boundary is reachable from the click path, and `input_wait_ns` is that boundary.
        - **Settled and landed, and the moment is derived rather than declared.** `Activation::Auto`
          is the default (`input/activation.rs`): a click fires at the press unless something in the
          press chain can still take the press back, in which case it waits for the release
          (`input/router.rs::press_cancellable`). The terms are every way a press becomes something
          else — a drag or swipe handler, a selectable run, clickable content (whose span is hit-tested
          at the click's position, so it must be the release's), `on:long-press`, `on:pointer-up`, and
          a contact that can be joined by a second one, since a two-finger tap must stay one tap. One
          test per term in `input/activation_tests.rs`, because a missing term is a click that fires
          when the user meant to drag. `activate="up"`/`"down"` are the escape hatches for the boxes
          the general rule gets wrong. What does not move, whichever moment wins: the primary button
          only, an unclaimed press only, the same `ClickInfo` carrying the count the press will land
          as, and the same delivery walk innermost-first. The page is queued in `documentation.md`.
        - **Not landed, and deliberately:** an `on:press` family (`on:press` / `on:press:down` /
          `on:press:up`) in place of `click` and `pointer-*`. It buys no behaviour — naming and the
          moment are separate axes, so the derivation above is what removes the wait — while it costs
          341 `on:click`, 88 `on:pointer-down` spellings and a grammar change: `namespace::split` keeps
          one colon and `flatten` would have to map `:` like it maps `-` (`core/grammar/src/namespace.rs`).
          It also splits the pointer family rather than unifying it — a move is not a press, and
          `pointer-enter`/`leave`/`cancel` are not either — and pairs two payload types (`ClickInfo`
          and `PointerEvent`) under one name. Revisit only if the pointer vocabulary is rewritten.
        - **What that leaves, in order.** (1) Nothing on the click path costs more than the builds, so
          the only structural win left is *not building them on the click*: hover prewarmed on the
          button — where a real press trails the pointer by a hundred milliseconds — or a mount that
          composes its subtree's materials into the compile pool without drawing it. Neither is
          measurable in this workload yet: the scripted pointer moves and presses on the same frame,
          and the `burst`/`reopen` arms both press without hovering. (2) Fewer or smaller composed
          modules for one card — six is what one popover needs today, and each is 13-17.5 KB of
          WGSL. (3) The 2 ms frame, once the builds are gone, is already at the floor this engine
          offers a 316x416 card.
    - **Also visible, and independently wrong:** the app presents **287 frames a second** while
      settled (`0/s rebuilding`, `budget 29612 %`). `FpsLimit::Auto` is documented as "locks
      presentation to display refresh rate" but resolves to `surface.refresh_rate_millihertz()` **or
      a constant 240** (`app/runner/pacing.rs:44-48`), so either the platform reported 240 Hz or the
      fallback did; either way a Wayland client committing ~287 surfaces a second is a compositor
      flood, and back-pressure from it is exactly the shape of an `acquire` that blocks. Not changed
      here on purpose: the next measurement must not be confounded by a pacing change made in the
      same breath.

## p2

- [ ] ⚡ **Warm a subtree's materials before the frame that draws it [M]** — A node that is mounted
  but not painted has its paints composed and its pipelines handed to the compile pool, so a
  popover's first frame does not pay for six pipeline builds.
  - Why: measured — a first open costs **21-24 ms** and the same open with those materials resident
    costs **1-2 ms** (`bench/draw_canvas`'s `scenario.reopen`, warm cache; both arms in
    `perf-work.md`'s latency item). The frame that draws the card is 2.2 ms, so the whole remaining
    click is the builds. Today they cannot be paid earlier: composition happens inside the compile
    walk, and that walk culls any subtree that does not contribute paint
    (`pipeline/compile/hierarchy.rs:98`, `Node::contributes_paint` at `tree/node.rs:239`), so a
    material's first build cannot precede the frame that draws it. Hover — where a real press trails
    the pointer by a hundred milliseconds — is unusable as lead time until this exists.
  - Where: the opt-in on `Style` (`foundation/style.rs`, `tree/node.rs`); the walk
    (`pipeline/compile/hierarchy.rs`) collects a hidden node's paints instead of skipping them; the
    list travels on `Scene` (`scene/scene.rs`); the engine composes and dispatches it
    (`renderer/scene/encode.rs`, `material_pipeline/lookup.rs`) **without** drawing, damaging or
    deferring on it.
  - Rejected alternative: a `Warm` variant in the engine's op stream. The op list is the structure
    the planner, the folder, the damage walk and the partial-frame contract all read
    (`command/mod.rs:95`), and an op that draws nothing has to be excluded from every one of them.
    The paints are all this needs, so they travel beside the ops rather than inside them.
  - Gate: `bench/draw_canvas` gains an arm whose card is mounted warm from boot; its `open` reports
    the `reopen` number (1-2 ms) while `idle` does not regress, and a frame that warms but never
    shows the card emits no op for it (`frame.scene_ops` and `frame.draw_calls` unchanged).
  - Needs: the word an author writes — `warm` on an element, or `visible` gaining a third state.
    That is a DSL decision, and the spelling has to be settled before the code, because the page
    work is queued from it.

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

- [ ] 📊 **Improve benchmark usability and load coverage [M]** — Review configuration ergonomics,
  discoverable metrics and presets; exercise scrolling, resize, costly updates, cold/warm pipelines,
  CPU/GPU saturation, multiple windows and refresh rates.
  - `[x]` A run recorded by hand is readable, and the three defects behind that are fixed. The
    metadata slot stayed `{}` because only the runner ever wrote it, so a workload started directly
    recorded a complete summary nothing would read: every read path validates first. `build.rs` now
    stamps the revision, tree state, target and compiler *into the binary*, and `provenance.rs`
    composes the run's metadata from that plus the `RIODE_BENCH_*` variables the runner exports — so a
    hand run reports the build that measured it rather than the checkout that happens to be open when
    it exits, which is the case hand runs exist for. Two more, both found by making one work: the
    validator kept its own copy of the frame-metric exhaust and the copy had lost **eighteen** columns
    (`frame.dirtied_nodes`, `frame.drain_ns`, `frame.merged_draws` and the three fixed-floor spans
    among them), so a summary holding them could not be recomputed, and it never applied the column →
    metric-id rename, so every aliased work counter read as missing from the summary that held it.
    Both are one shared table and one rename now, called by both sides. Gate met:
    `riode-bench show run hand-1` prints the run and `validate` says `Valid run`.
  - Why: decisions need repeatable tail-latency workloads, not just average FPS.
  - Where: `crates/bench/riode-bench/src/{cli,config,runner,recorder,report,stats}.rs`,
    `bench/` manifests. CLI already has scenario/tag/run commands, percentile configuration and
    scenario validation; prioritize missing workloads and discoverability over replacing the system.
  - Landed: `climb` (a load ladder that doubles one workload knob until a rung misses its declared
    frame budget, storing the frontier and every rung as an ordinary run) and a time-boxed measured
    window (`sample_seconds` closes a window, `sample_frames` caps it, at least twenty frames), and
    every uncapped workload now steps on `use_frame_steps()` rather than the frame clock, because a
    clock-derived step leaves most of an uncapped window's frames unchanged.
  - `[x]` **The suite can price a rebuild that changes nothing.** `scroll_storm.scenario.restate` is
    `flood`'s page with the driver moved from the rows to the list: the same mounted set, rebuilt on
    every frame from a read of nothing (`use_frame_clock` in the segment builder), so `flood` and
    `restate` are one page differing only in whether the rows it rebuilds say anything new. It needed
    three things the suite did not have: the same segment in `bindings.children` as in `child_segments`
    (the first is what the scheduler rebuilds from, the second is what a mount flattens — one without
    the other renders once and never again), `Element::with_key` rather than `key=` on a component tag (a
    component's key is its body root's), and a capture profile that demands no marker, because a frame
    that changed nothing has no pass to time.
  - `[ ]` **There is no per-frame driver, and three readings were wrong because of it.** `use_frame_steps`
    is per *animation quantum* (`runtime/frame.rs::advance_clock` runs `steps` × `tick`, `steps` being
    whole 1/120 s quanta, and `reactive/hooks.rs::Timer::advance` fires a timer **once per call**), so a
    ticker fires once per quantum and not once per frame — the frame trace measured **3 to 12 fires on a
    400 ms frame and zero on a cheap one**. Two consequences, both measured: a counter-driven sawtooth
    advances by the quantum count, so an even count cancels a modulo-two parity and most frames change
    nothing; and a clock-derived offset leaves an uncapped window's idle frames idle, which is how the
    `tide` arm reported `frame.total_ns` p50 **0.01 ms** while written that way. The doc comment on
    `use_frame_steps` still says "one step each", so the README's blanket "every workload steps on
    `use_frame_steps`" rationale does not hold. What a workload needs is a step that is monotone in the
    clock and spread per row (`scroll_storm::view::flood_page`), or a discrete step with the quantum
    semantics written beside it (tide, pingpong, grid) — not a counter.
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
    current failures; and work counters that are arithmetic about the scene, which `frame.triangles` is
    not.
    `[x]` **The unnamed-stage hole in `proportion` is closed, and it was neither the recorder nor the
    compositor.** The profile demands `frame.spatial_ns`, the demand validates, and the 21.1 ms of a
    25.7 ms colour-arm frame at 1 000 rows that belonged to no named stage was **the damage pass** — a
    quadratic ancestor refresh (`pipeline/damage.rs`, `refresh_ancestor_bounds`: one 1 000-child union
    per dirty row). Fixed and re-measured at 0.686 ms on the same rung; that arm's frontier went
    **500 → 2 000 rows** and its 1 000-row p95 26.24 → 5.41 ms. `frame.present_ns` is deliberately
    **not** demanded: the wgpu backend answers `Duration::ZERO` and bills its whole GPU path to `raster`
    (`riode-engine-wgpu/src/backend.rs:244`), so it is a column that cannot be anything but zero and the
    23 ms that read as presentation was never presentation.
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

- [ ] 🔬 **Evaluate build-time pipeline preparation [M]** — Inventory fixed and dynamically composed WGSL,
  signatures, target formats, devices and cache keys; compare build-time validation and pre-generated
  variants, startup prewarming, persistent caches and background compilation.
  - Why: `material_pipeline/lookup.rs` can compile inline when deferral is disabled or dispatch fails;
    `prewarm.rs` joins its worker on drop. Pre-generating shader source is not generally equivalent to
    creating a driver- and device-specific `wgpu::RenderPipeline` at build time.
  - Where: `material_pipeline/{lookup,prewarm,create,compiled,lru}.rs`, `compose/` and `pipeline/`.
    Background compilation and deferral already exist; include `prewarm.rs`'s join-on-drop behavior
    and inline fallback on dispatch failure in the cold-path inventory.
  - Budget: `frame.compositions` and `frame.compose_cpu_ns` on `cold_arm/`'s `churn` arm, where a frame
    builds a variant it has never built; the delta to `warm` is the price of one unprepared paint. The
    second reading is owed by a *scroll* page: a window mounting new content is where a pipeline that
    could have been prepared shows up, so `scroll_storm.scenario.tide`'s `frame.compositions` must be
    flat while `scroll_rows` grows, and a rung where it is not names the variant that was missed.
  - First reading: tide's `frame.compositions` is flat while it mounts nine rows a frame, so the `churn`
    arm's delta remains the only unprepared-pipeline price on record.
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
  - Budget: `frame.missed_deadline` — the mean over a window is the *fraction* of presents that landed
    past the run's own budget, which is the statistic this item says it owes. Demanded by `pacing/` at
    60 and 120 Hz and by `churn_storm.scenario.pulse` (an unpaced page whose frames are 30-70 ms), the
    two shapes a wake policy can be wrong about. `frame.present_overrun_ns` beside it says how late.
  - First reading, 2026-12-27: `frame.missed_deadline` reads 0.36 on tide (36 % of an uncapped
    window's frames are later than the display interval), 1.00 on pingpong and pulse, 0.02 on layers —
    the fraction separates a frame that cannot keep up from one that is dawdling, which the p99 could
    not.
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
  - Budget: none of its own — it is an audit, and a diagram is its artefact. What it reads is the stage
    partition it would be splitting: `frame.input_ns`, `drain_ns`, `layout_ns`, `compile_ns` and
    `raster_ns` on `churn_storm.scenario.burst` (where input and rendering alternate) and on
    `stress.scenario.storm` (where they do not). A boundary that would move nothing on both is not worth
    the ownership change.
  - Gate: an ownership/thread-affinity diagram identifies feasible boundaries, costs and platform
    constraints; qualify any AppKit comparison by configuration and measurements.
  - Needs: `render-architecture.md`'s renderer publication contract; keep the reactive runtime
    single-owner unless measurements demonstrate a separate need.

- [ ] 🔬 **Design latest-state rendering and bounded queues [L]** — Evaluate immutable snapshots and a
  one-slot latest-wins mailbox against ownership and allocation costs; bound GPU frames in flight
  separately. A mailbox alone does not bound compositor queues or display latency.
  - Why: a slow renderer must not accumulate obsolete visual states.
  - Where: `app/runner/`, `runtime/engine/presentation.rs`, `scene/{scene,chunk}.rs`,
    wgpu `backend.rs` and `renderer/scene/encode.rs`; `Rc` runtime ownership currently limits direct
    transfer of complete engine snapshots.
  - Budget: `churn_storm.scenario.pulse` under a 60 Hz pace, where a frame takes longer than the interval
    it was woken for. The mailbox has to lower `frame.missed_deadline` without raising `frame.total_ns`
    per presented state — a policy that skips frames and costs the same per frame has moved the problem
    into the queue.
  - First reading: pulse misses every deadline (mean 1.00) at 28.80 ms a frame, so there is a queue to
    bound; nothing yet produces a second state per interval.
  - Gate: overload simulation and prototype show bounded pending work, reliable wake/shutdown, no lost
    final update, and measured latency versus current behavior.
  - Needs: ownership audit and baseline.

- [ ] 🔬 **Specify semantic input coalescing [M]** — Audit which pointer moves, scroll deltas, resizes and
  reactive updates may be combined; preserve ordered keys, buttons, gesture boundaries and intermediate
  state needed by handlers. Processing transitions and reducing redraws are separate decisions.
  - Why: skipping a picture is safe only when required application semantics survive.
  - Where: `runtime/engine/{input,selection}.rs`, `runtime/pointer_input.rs`,
    `tree/router.rs` and platform `input.rs`/event handlers. Separate event delivery semantics from
    frame invalidation coalescing.
  - Budget: `churn_storm.scenario.burst` — `frame.input_events` against `frame.input_ns` is the price of
    one event, and the ladder takes the burst from 8 samples a frame to 1 024. Coalescing has to move the
    first number without moving `frame.dirtied_nodes` further than the motion justifies; a policy that
    lowers both simply dropped input.
  - First reading: 32 events a frame cost 4.84 ms (151 µs each) and touch 19 nodes — almost all of it
    delivery, so coalescing the 24 pointer samples into one is worth ~3.6 ms a frame on this arm before
    it changes a pixel.
  - Gate: replay tests prove ordering, accumulated scroll and gesture boundaries, and document semantics
    of deliberately coalesced events.

- [ ] ⚡ **Prototype decoupled execution [XL]** — If the audit and baseline support it, separate input and
  application processing from the expensive rendering boundary, publish complete snapshots and
  schedule latest-state frames without an unbounded queue.
  - Why: rendering backlog and blocking presentation should not unnecessarily delay fresh input.
  - Where: runner/host lifecycle, `FrameScheduler`, tree/reactive runtime, scene publication and
    backend ownership. This crosses core and platform threading models; choose a prototype seam only
    after the ownership map.
  - Budget: bounded by the two frames it separates — `frame.input_ns` on `churn_storm.scenario.burst`
    (what input costs while rendering is busy) and `frame.total_ns` on `stress.scenario.storm` (what
    rendering costs while input is busy). A prototype that cannot keep both inside one interval has not
    decoupled them, it has reordered them.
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
  - Budget: `frame.allocations` and `frame.allocated_bytes` per frame, from the allocator counter the
    harness installs, on `churn_storm.scenario.pulse` (a whole new state every frame) and
    `proportion.scenario.colour` (a drained document). Resident bytes cannot see this question: a frame
    that allocates and frees the same working set leaves RSS flat, and a snapshot design is judged on
    whether it moves this rate.
  - First reading: pulse, a whole new state every frame, spends 19.57 ms of 28.80 ms (68 %) in
    `frame.drain_ns` for 1 001 dirty nodes — **19.6 µs per changed row**, six times the 2.2-4.3 µs per
    *prop* binding the drain item measured, because a structural change is not a prop write. That unit
    is the number a snapshot design has to move.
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
  - Budget: the ratio of `frame.input_ns` to `frame.total_ns` on `stress.scenario.storm` and
    `churn_storm.scenario.burst`, read against `frame.missed_deadline`. What a deadline policy buys is
    the input section staying small while the frame that contains it runs late — a policy that shrinks
    both has done nothing, and the pair says which happened.
  - First reading: burst spends 4.84 ms of a 12.96 ms frame (33 %) delivering 32 events, 151 µs each,
    and touches 19 nodes — so the cost is dispatch and hit-testing, not the tree.
  - Gate: overload scenarios demonstrate bounded input latency, eventual low-priority progress and
    atomic required-frame completion; report deadline misses and cost-estimation errors.

- [ ] 🔬 **Audit first-class virtualization coverage [M]** — Build on `ScrollWindow`'s existing row,
  column and cell windows, overscan and reach notifications rather than introduce a duplicate primitive.
  Investigate lists, trees, tables, grids, editors and canvases, including variable-sized content.
  - Why: large logical datasets need bounded mounted work without breaking focus or accessibility.
  - Where: `primitives/src/scroll/window/{mod,range,reach,tracks}/`, scroll area and
    `examples/scroll_demo/`. Existing API windows rows, columns or cells with overscan/reach; audit
    variable-size tracks and focus/accessibility before broadening public surface.
  - Budget, and it is a ratio rather than a duration: `scroll_storm` walks `scroll_rows` from 20 000 to
    5 000 000 over `scenario.tide`, `scenario.pingpong` and `scenario.grid`, and `frame.layout_nodes` and
    `frame.scene_ops` must stay flat in it. `scenario.flood` mounts every row instead, so the same two
    counts are linear there when it changes — that arm is what makes the flatness of the others a
    measurement rather than an assumption, and the first reading below corrected what "linear" means for
    it. The frontier is the row count at which a windowed arm bends.
  - First reading, 20 000 logical rows, after the driver defect was fixed (see benchmark usability, and
    the numbers it superseded are in that item): tide 326 layout nodes, 89 ops, 12.18 ms of which layout
    8.72 ms (63 %); pingpong the same 326 nodes but 18.65 ms (layout 15.18 ms, 76 %); grid 1 157 nodes,
    386 ops, 24.28 ms (layout 10.80 ms, 39 %). A *cell* window therefore costs 3.5× the nodes of a row
    window, so coverage is per-axis rather than one number. The ladder still owes flatness in
    `scroll_rows`. Two corrections the runs taught `scenario.flood`: at rest 2 000 mounted rows are
    **cheap** — 92 ops, 6.80 ms, a resting reading the driver fix does not touch — because the compile
    culls to the viewport, so mounting everything is not what the compile walks; and when those rows
    change the whole column re-solves at **10 449 layout nodes, 372.87 ms of a 388.60 ms frame (96 %),
    every frame** — not the "12 001 nodes, 556 ms, one frame in four" the pre-fix driver reported. That
    bimodality was the defect: the phase counter advanced by the frame's quantum count, so an even count
    cancelled the parity. Virtualization's paint argument is weak in this engine and its
    layout-and-drain argument is the whole case.
  - What those three arms are actually paying, read 2026-12-27 and it is not restatement: `frame.dirtied_nodes`
    is **232 of the 326 nodes pingpong and tide lay out**, because a 240-point step per animation quantum,
    paid three to twelve times a frame, moves the window further than the nine rows it holds — so the
    window is largely *remounted* every frame, and its layout cost is the mount. The arm that separates
    mounting from restating is `scenario.restate` below.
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
  - Budget, and it is a depth rather than a time: `stress.scenario.nest`'s ladder now reports
    `frame.reconcile_depth`, so the frontier is the deepest rung that came back and the one above it is
    the abort. A limit is written against a number the rung below the failure produced, not against a
    guess.
  - Gate: either a depth-anchored bound with a diagnostic instead of an abort, or a reason on record
    for why the recursion is the shape worth keeping. Check it with the ladder, not by hand:
    `cargo run --release -p riode-bench -- climb stress.scenario.nest`.

- [ ] 🔬 **Evaluate cancellation of obsolete CPU work [M]** — Identify safe checkpoints, estimate
  remaining versus restart cost, and design anti-starvation before cancellation.
  - Why: aborting on every new generation can prevent presentation; submitted GPU work generally
    cannot be cheaply cancelled.
  - Where: compile/scene-build loops and `renderer/scene/encode.rs`. Cancellation is only practical
    before GPU submission; don't conflate it with cancelling queued GPU work.
  - Budget: wasted work, priced on `churn_storm.scenario.pulse` at a pace it cannot meet: `frame.compile_ns`
    on frames whose state was already superseded when they finished, i.e. the compile that cancellation
    would have dropped. `frame.cached_chunks` beside it says how much of that could have been reused
    instead, which is the cheaper answer whenever it is available.
  - First reading: pulse compiles 0.51 ms of 28.80 ms — 1.9 % — so cancelling compile on this arm
    would save almost nothing, and the item's weight belongs on the drain instead.
  - Gate: sustained input still presents frames, preserves resources and damage, and improves latency
    after accounting for wasted work.

- [ ] 🔬 **Evaluate late-latched composition [L]** — Identify scroll translations, cursor positions, drag
  previews, opacity or transforms that can update late without invalidating layout or prepared content.
  - Why: safe late updates may reduce apparent latency without rebuilding content.
  - Where: `scene/chunk.rs`, wgpu `renderer/scroll.rs`, retained layers and final composite passes;
    verify hit-test/layout transforms stay consistent with any visual-only late transform.
  - Budget: `churn_storm.scenario.layers` — static card content under a moving transform and `opacity=`,
    one isolation layer each. `frame.compile_ns` divisible by `frame.layers` is what a moving layer costs
    that it should not: the win is that content which did not change stops paying compile at all, while
    `frame.raster_ns` and `frame.gpu_composite_ns` stay the price of the composite it still owes.
  - First reading: 96 isolated cards of static content cost an 11.62 ms frame — `raster_batch` 7.89 ms
    (82 µs per layer) and compile 2.19 ms (23 µs) — with `frame.drain_ns` at 0.29 ms because nothing in
    the content changed. A moving layer therefore pays ~120 µs a frame for content it did not touch,
    and that is the ceiling on what late latching can return.
  - Gate: consistency contract and measurements cover clips, hit testing, effects, damage, accessibility,
    exposed edges and stale content; reject arbitrary layout-affecting updates.

- [ ] 🔬 **Evaluate independent composition [XL]** — Study cached content and composition running at
  different rates, including memory, synchronization, invalidation and exposed-region costs.
  - Why: composition may stay responsive during slow content regeneration only while retained content
    covers the visible area.
  - Where: `scene/`, wgpu `renderer/layers/`, retained targets, scroll and host presentation. Existing
    retained layers/chunks are not evidence of an independently scheduled compositor.
  - Budget: `churn_storm.scenario.layers` is as close to a compositor-only frame as the suite gets:
    content static, transform moving. What a layer costs to recomposite on its own is `frame.raster_ns`
    plus `frame.gpu_composite_ns`; what it costs today is that plus `frame.compile_ns` and the whole
    frame's `frame.total_ns`. The ratio between the two is the ceiling on what independence can buy.
  - First reading: at 96 layers the ratio is 7.89 ms of raster against an 11.62 ms frame — but the
    7.89 ms is one pass in this engine, so the ceiling is a fifth of the frame, not the two thirds the
    item hoped for.
  - Gate: measured feasibility report states achievable rates and failure modes under load and compares
    the approach against simpler decoupling.

- [ ] 🔬 **Evaluate predictive resource preparation [M]** — Examine velocity-based lookahead
  `position + velocity × horizon` for windowing, glyphs, images, shaping and pipeline prewarming;
  existing `ScrollWindow` reach and overscan provide a starting point.
  - Why: speculative preparation can hide latency but must not mutate application state or take
    resources needed by active interaction.
  - Where: `primitives/src/scroll/window/{reach,range}.rs`, image loaders, glyph atlas/cache and
    material `prewarm.rs`; current reach notifications are edge-crossing signals, not velocity
    prediction.
  - Budget: `scroll_storm.scenario.pingpong` against `scenario.tide` at the same `scroll_rows`. The jump
    is two viewports and reverses every frame, so preparation for the direction just left is wasted every
    other frame: the gap between the two arms' `frame.layout_nodes` is what lookahead is currently paying
    for nothing, and a prediction that works has to close it while `tide`'s stays put.
  - First reading: the gap between the two arms is not in nodes — both report 326 — but in time:
    20.54 ms against 13.99 ms, 77 % of it layout. A jump to a region the window has not just visited
    costs 6.5 ms more than a stride over the same row count, and that difference is what preparation
    ahead of the viewport would have to erase.
  - Gate: compare hit rate, wasted work, memory and input latency for direction changes and incorrect
    predictions; enforce cancellation and CPU/GPU budgets.

- [ ] 🔬 **Evaluate opt-in adaptive quality [L]** — Study deferring prefetch or reducing selected blur,
  shadow or offscreen-layer costs under sustained overload, with explicit policy and recovery.
  - Why: optional degradation may preserve responsiveness, but visual correctness, text, active controls,
    accessibility and application requirements must take precedence.
  - Where: material/effect composition, layer/backdrop passes, scheduling and engine options.
    Keep policy opt-in and avoid changing application-authored content or text/control quality.
  - Budget: `stress.scenario.overdraw` and `material_density.scenario.fading` — the two arms whose cost is
    a fragment stage, so the only work a quality policy may remove is visible in `frame.gpu_scene_ns` and
    `frame.raster_ns` while `frame.draw_calls` and `frame.scene_ops` hold. Anything a policy does that also
    lowers the counts is dropping content rather than degrading it.
  - Gate: measured overload/recovery behavior, hysteresis and opt-in controls; identify effects that
    cannot safely degrade and ensure required work and final state are not silently dropped.
