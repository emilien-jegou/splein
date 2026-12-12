# layout-solver.md — the allocation contracts the track vocabulary rests on

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · `[PENDING]` awaiting the owner's decision — see `.agents/roadmap-process.md`

The vocabulary is `roadmap/layout-dsl.md`; this file is what the solver owes it. None of these adds
DSL syntax, and each one is a decision that has to exist *before* the pass that needs it, which is
why they are not folded into the surface items. `roadmap/layout.md` stays the separate question of
whether layout is a walk or a snapshot function.

The contracts the surface now *rests* on are landed and pinned (`allocate_main_tests`,
`tracks_tests`, `span_at_probe`): one bounded allocator for items and tracks, a spanning item
offering each content-reading track its equal share, **indefinite available space** and **one
rounding rule**. Those last two left this file on 2026-12-19:

- *Indefinite space* is `Size::resolves_from_content`: a `fill` offered an unbounded axis reads its
  **content**, because a weighted size divides free space and an unbounded axis has none. The two
  alternatives were both wrong — zero loses the box, and the bound is infinity, which a parent that
  measured it adopted (which is why a `fill` child used to drag a `fit` parent out to the window). It
  is the same answer the track side already gave, so item and track now agree about "fill with
  nothing to fill". The engine has no window-less root, so the evidence is the predicate's unit test
  plus the track arm that already existed, not an engine probe.
- *Rounding* is `tracks::close_remainder`: the division's own dust (under a hundredth of a pixel) goes
  to the last weighted track, so six shares of 190.166̅ in a 1141 box sum to exactly 1141 and a stack
  cannot grow a seam at its last edge. The rule is deliberately narrow — a *wider* shortfall is space
  the bounds refused (a `clamp` ceiling, a `fit` track's content) and closing it would break the
  ceiling the author stated. Nothing in layout rounds to whole pixels; the only integerization is the
  renderer's conservative outward pass (`scene::snap::integerize_damage`), which is what settles the
  question this item left open ("whether a resolved edge lands on the same pixel twice" — it does,
  because the edges are floats and the snap is a function of them).

What is below is what no pass implements yet. The nearest neighbours are `clip` (paint bounds, not layout), `<scroll>` (a viewport, not
overflow), `narrow::len`'s floor rounding (per call, not per distribution), and `scene`'s baseline
fields (raster bookkeeping, not layout alignment).

## p2 — the shapes a track layout can take

- [ ] 🧭 **More items than cells: implicit tracks, then overflow** — excess items create implicit
  tracks along the continuation axis; when both axes are explicitly bounded the excess is overflow
  rather than silently new tracks.
  - Why: `cols=3 rows=3` with ten items must not invent a fourth row and pretend the container grew.
  - Where: `layout/grid.rs`; `layout/allocate_main.rs`.
  - Gate: ten items in a `cols=3 rows=3` grid report two layout-overflow items; the same ten with no
    `rows` create a fourth implicit row sized by `auto-rows`.

- [ ] 🧭 **An unoccupied implicit track stays allocated** — a hole left by a span keeps its track, so
  `justify`/`content` distribute around it and a second item cannot slide into it unless `pack` says
  so.
  - Why: a grid's shape is a property of the container, not of which cells happened to fill; collapsing
    holes makes `at=(0,3)` meaningless.
  - Where: `layout/grid.rs`; `layout/allocate_main.rs`.
  - Gate: a probe with a hole reading back the container's track count and the distribution offsets.

- [ ] 🧭 **Overflow is four separate facts** — layout overflow (a unit wants more than it got),
  painting overflow (paint outside the box), clipping (`clip` bounds the paint), and scrolling
  (`<scroll>` turns the excess into a viewport). The pass records the first; the other three stay
  independent decisions.
  - Why: today `clip` silently does the first two jobs, so a grid that overflows loses pixels with no
    report, and the inspector cannot say which fact it saw.
  - Where: `layout/report.rs`, `tree/style.rs` (clip), `scroll/`.
  - Gate: an overflowing grid paints outside its bounds under no clip, is cropped under `clip`, and
    scrolls under `<scroll>`; `layout/report.rs` names the overflow.

- [ ] 🧭 **Visual order does not silently become logical order** — `pack="masonry"` and `pack="dense"`
  reorder items visually. The a11y tree keeps declaration order, and the two are compared so a
  divergence is either reported or refused at the packing that caused it.
  - Why: keyboard navigation and screen readers follow the tree; a dense grid that moves a card up,
    left of its focus order is a defect no pixel probe sees.
  - Where: `crates/core/riode-core/src/a11y`; `layout/grid.rs`; the inspector's node report.
  - Gate: a dense grid whose visual order differs from the tree order reports the divergence; an
    a11y probe reads focus order through the packed grid.

## p3 — worth doing, nothing blocks on it

- [ ] 🧭 **Baseline alignment** — `items="baseline"` aligns the first text run's typographic baseline
  instead of the item's top or centre, so a row of mixed font sizes sits on one line.
  - Why: it is the one alignment a typographic layout cannot fake with `items="center"`, and the
    metrics already exist in the text engine (`primitives/src/text/engine.rs`).
  - Where: `foundation/alignment.rs` (`Alignment::Baseline`); `layout/allocate_cross.rs` asks the text
    measure for a baseline rather than a box.
  - Gate: two runs at 14 px and 24 px in one row share a baseline; an item with no text falls back to
    its top edge.
  - Note: the same pass should carry the two spellings that make it useful on a whole row rather than
    one child — `items="baseline(last)"` (the *last* run's baseline, for a title that wraps beside a
    caption) and `self-align="baseline"` as the per-item override, which already parses because
    `self-align` takes the `items` vocabulary. A box that publishes no baseline is aligned by its
    trailing cross edge, so the fallback is a rule and not an accident.
