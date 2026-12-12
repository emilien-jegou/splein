# layout-dsl.md — the flexbox/grid/masonry vocabulary for `row` and `col`

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · `[PENDING]` awaiting the owner's decision — see `.agents/roadmap-process.md`

One feature: what an app author writes on `<row>`/`<col>` to say how children are sized, placed and
distributed. The design and its review are in `docs/research/dsl-grid-vocabulary.md`; the accepted
model is one line — **`row`/`col` set traversal, tracks set structure, sizes set allocation, `pack`
sets placement, `justify`/`content`/`items`/`self-*` distribute what is left.** The allocation
*contracts* are `roadmap/layout-solver.md`; this file is the surface.

**Out of scope, deliberately parked:** type-level exclusivity (`Partition` as an enum, `#[union]`,
the generated registry). Written up in `docs/research/dsl-union-props.md`, not an item here. This
file ships the vocabulary with plain `Option<Prop<…>>` fields and a macro-side check.

Bindings from the review, all landed and pinned by a probe: no `<grid>` tag; implicit tracks are
content-sized and share their boundaries; `"shared"` is not in the vocabulary; `wrap` and main-axis
tracks are mutually exclusive; `fill` has **no** content floor; spans and coordinates are physical
`(cols, rows)` / `(col, row)`; sizing wins over alignment; masonry is one word and a skyline search
with `at` prohibited; fragments are transparent; `wrap="balanced"` is deferred; `fold` is an item size
and **not** a track. `auto` is the unstated size and `fit` is the stated one, which is the one
question the two answer differently (`items="stretch"` fills the first and leaves the second).
`min()`/`max()` bound an item's size by one pixel length, and `@available` is the axis a responsive
condition reads — both landed with probes (`sizing_bound_probe`, `available_probe`).

## p1 — an app author meets this today

- [PENDING] 🧭 **A stated pixel size is a guarantee, or it is a suggestion** — the one open behaviour
  question in the vocabulary. Today a `w=200` box shrinks under pressure toward its min-content, so
  the number is a starting point; tracks already do the opposite ("a track overflows rather than
  shrinks"), which makes items the only place where a stated size yields. Two answers, and the owner
  picks:
  - **A. Nothing shrinks.** A line that does not fit overflows, in full, and `clip`/`<scroll>` are
    the only answers. Simplest to state, deletes the shrink pass and the min-content floors with it,
    and makes every label-beside-a-fixed-box layout overflow in a narrow window.
  - **B. A stated `px` size does not shrink; content still yields.** `auto`/`fit` keep their
    min-content floor, so text still wraps instead of being crushed, and items then agree with tracks
    about what a stated size means. One line in the floor ladder.
  - Why: whichever answer, it decides `min-w` semantics (`min-w` below a stated `w` becomes
    meaningless), the meaning of overflow, and every existing layout.
  - Where: `layout/min_size.rs` (the floor ladder), `layout/allocate_main.rs` (`distribute_shrink`).
  - Gate: a probe per answer — the 300/200/200 case, a text run beside a fixed box, and
    `layout/purity_tests` unchanged.
  - Needs: the owner's decision; nothing else blocks on it.

  ```rust
  // before — 200 gives way, so the box that asked for 200 is 150
  <row w=300>
      <g w=200 />
      <g w=200 />
  </row>

  // after (B) — the same spelling, 200 + 200 and 100px of overflow;
  //              a `auto`/`fit` sibling would still shrink
  <row w=300>
      <g w=200 />
      <g w=200 />
  </row>
  ```

- [ ] 🧭 **A number is a count, a string is an expression** — the track list applies its count sugar
  to the *whole* string, so `cols="200"` is two hundred tracks. The literal already carries the
  distinction the grammar is missing: an integer literal is a count, a string is a track expression
  in which every bare number is a dimension.
  - Why: this is a trap an author meets on their first grid, and the error it produces is a layout
    that looks like a bug in the engine.
  - Where: `grammar::track::parse` (the `count` branch moves to the macro-side reading of the
    literal), `macros::value_parser::track`.
  - Gate: `riode-grammar` unit tests per form, plus `-p riode` compile of the four surface cases.

  ```rust
  // before — the string form applies the count sugar too
  <row cols="200 | fill" />   // a 200px track beside a weighted one
  <row cols="200" />          // two hundred tracks

  // after — the literal is the count, the string is a track expression
  <row cols=3 />              // three tracks
  <row cols="200" />          // one 200px track
  ```

- [PENDING] 🧭 **Named regions on a tracked container** — `regions={ header: (0, 0, 2, 1), … }` on the
  container, `region="header"` on the child, resolved to the `at`/`span` pair it names. Regions
  create no boxes and allocate nothing.
  - Why: `at=`/`span=` live on the child, where the macro cannot see the parent's list, so an
    oversized span is trimmed at runtime (`Refusal::WiderThanTracks`). Regions put both halves in
    one place, so a typo and an out-of-range region become **compile errors** — the first statically
    checkable placement. It also survives a responsive structure change without touching a child.
  - Where: `@props` record on `row`/`col` (`group`), `engine::generic` (the region list is read with
    the track list), `layout::grid::plan` (a region is an `at`/`span` pair by another name).
  - Gate: `region_probe` — a four-region layout places four children by name; an unknown region and
    a region past the stated list fail the build; a `if @available` arm that redefines the regions
    re-places the same children with no remount.
  - Needs: `region=` is a placement prop, so a component receives it only through the
    `SlotProps`-style opt-in, beside `span`/`at`. **The owner is not convinced the feature earns
    its keep** (2026-12-19): the two answers are (a) take it, and a child names a destination the
    parent validates at compile time, or (b) drop it, and `at=`/`span=` stay on the child with a
    runtime refusal — at the cost that an oversized span is discovered when the box is laid out
    rather than when it is written. Nothing else depends on the answer.

  ```rust
  // before — the child holds the parent's coordinates, and only the parent can check them
  <row cols="220 | fill" rows="64 | fill | 48" gap=12>
      <Header at=(0, 0) span=(2, 1) />
      <Sidebar at=(0, 1) />
  </row>

  // after — the parent owns the names, the child owns its destination
  <row cols="220 | fill" rows="64 | fill | 48" gap=12
       regions={ header: (0, 0, 2, 1), sidebar: (0, 1, 1, 1) }>
      <Header region="header" />
      <Sidebar region="sidebar" />
  </row>
  ```

- [ ] 🧭 **`fit(min)` and `fit(max)`** — the two intrinsic measurements as size words, on an item and
  in a track list. `fit` keeps meaning the preferred size; `fit(min)` is the minimum intrinsic size
  (for a run of text, its longest unbreakable stretch) and `fit(max)` the maximum (the whole run,
  unwrapped).
  - Why: `fit` is one number, so an author who wants "as wide as the longest word" or "as wide as the
    whole line" has to write `nowrap` or a magic pixel. The measurement already exists —
    `layout::min_size` computes exactly `fit(min)` for the shrink floor.
  - Where: `grammar::sizing`, `grammar::track`, `layout::tracks::describe`, `layout::min_size`.
  - Gate: `intrinsic_fit_probe` — three tracks over the same run, one per word, giving three widths
    in the order min ≤ fit ≤ max, and the same three on an item.

  ```rust
  // before — a stated size that depends on the label's length
  <row cols="fit | fill">
      <g text:fs=14 text:wrap="nowrap">"A long label"</g>
      <Input w="fill" />
  </row>

  // after — name the measurement
  <row cols="fit(max) | fill">…</row>   // as wide as the whole line
  <row cols="fit(min) | fill">…</row>   // as wide as the longest word
  ```

## p2 — the shape is wrong; the work is the solver

What p1 held until 2026-12-19 — the surface an author meets today — is built: `fill(n)`, `rows`,
`wrap`, the
gated track props, `span`/`at`, `pack="masonry"` on both tags, `auto-rows`/`auto-cols`,
`self-align`, `min()`/`max()`, `auto` and `@available`. `shrink=` left the file on 2026-12-19: it is
refused with the floor named, and the overflow a line takes off a box is proportional to its size.

`self-justify` and `self-place` left the file on 2026-12-19, and they closed a hole in the *model*
rather than only adding a prop: a box that states `self-justify` claims its line's leftover (the
allocator hands the free space to whoever asked for it, so the siblings do not move), and inside a
track the share is the cell — which is what makes `w=200` in a `fill` column 200 wide instead of the
whole track. That last part was the *bug* the pair exposed: the band pass handed every child a tight
box, so a stated main size was silently the cell's. `layout/allocate_cross.rs::own_main_size` is the
repair, `probe::a_stated_width_in_a_track_cell_is_placed_inside_the_cell` is its evidence.

`share-rows`/`share-cols` left the file on 2026-12-19 too, and the shape it took is worth recording
because it is the only layout prop whose answer comes from *outside* the box that states it: the
group is a fact about the siblings, so the parent resolves it (`layout/share.rs`), hands each member
the agreed extents as if it had written `rows="40 | 60 | 24"`, and everything downstream — band
placement, `items`, `content`, `span` — runs unchanged. The spelling stayed physical: a `<col>`
shares rows, a `<row>` shares columns, and naming the axis a box does not stack on is an incident
rather than a transposition. `share_rows_probe` pins the equal-buttons case, the group of one, the
transposed pair, and the refusal.

The component half left the file on 2026-12-19 as `group::SlotProps`: the opt-in is the door a paint
record already had — `#[prop(expand)] placement: SlotProps` and `<g {..placement} />` in the body —
so nothing is forwarded automatically and a `<Text>` still refuses `span=(3, 1)` by name. Two things
were needed to make that door serve *positional* props: `span`/`at` are pair attributes whose meaning
is in their parentheses, so the component-tag lowering now reads them through the pair grammar
(`engine::ast`, the branch beside `value_by_name`); and a gathered `Prop<Span>` has to reach
`GroupElement::span`, which now takes `impl IntoProp<Span>` and writes the slot. `slot_props_probe`
drives the record onto a component root — a header spanning three tracks, a pinned cell, and a chip
the cell's end decides.


## p3 — worth doing, nothing blocks on it

`<AutoGrid>` left the file on 2026-12-19: there is no such tag any more, `columns_for` is gone, and
the only `AutoGrid` left in a crate is the *page demo's* component name in
`riode/tests/group_page_snippets.rs`, whose body already writes `cols="repeat(auto, 180)"`. What
remains is the page title, which is `roadmap/documentation.md`'s queued `21AutoGrid` item, not this
file's.

- [!] 🔬 **`wrap="balanced"`** — deferred: `auto` covers the case with a stated answer, and
  `balanced` is the only non-greedy algorithm here, so it needs its own measurement (variance of line
  widths? fewest lines?) and it forces full measurement of every child before the first placement,
  which is what the band path avoids. Not in the grammar until then.

## Refused, and why — no work left, kept so nobody re-proposes them

Verified against the tree on 2026-12-19: each of these is enforced, not merely decided, so the flag
came off rather than the reasoning. The check that made them `[!]` is the code itself.

- **`clamp()` on an item.** `w="fill" min-w=180 max-w=320` states the fact, and each bound can be
  conditioned *independently* (`if @hovered { max-w=400 }`), which one string cannot do. A track's
  `clamp(floor, fill, ceiling)` exists only because a track list is one value, so a second spelling
  for a bounded weighted *item* would give one fact two names. Enforced: `grammar::sizing` refuses a
  bounded weighted size by name, and `min_w`/`max_w` are the alternative it points at
  (`group/shorthands.rs`).
- **`clip` as a painting property only.** The zero floor a clipped axis gets is the viewport
  contract: without it a `<scroll>` box can never be smaller than its content and can never scroll.
  Enforced: a clipped axis floors at padding, not min-content (`layout/min_size.rs`).
- **`LayoutConfig.partition`: one field, two arms.** `flow_wrap` and the main-axis track list *were*
  two answers to one question, and the fix that landed is the stronger one: a tag that states both
  is a compile error (`reject_two_partitions`), so no value can hold two partition mechanisms. A
  union field would also have to hold the *cross*-axis list — `cols` and `rows` are two axes, not two
  arms — so it would either lie about what it models or be a three-variant enum wearing a union's
  clothes. Enforced: `LayoutConfig` has no `partition` field, and the refusal exists.

## Gates for the file

- `cargo test -p riode-grammar` for the grammars, `-p riode-core` for the solver probes, `-p riode`
  for the `view!` surface and the compile-fail cases, `-p riode-primitives` for the layout probes.
- `layout/purity_tests` (idempotent, history-independent) after every solver item.
- Page work is queued in `roadmap/documentation.md`, not carried here.
