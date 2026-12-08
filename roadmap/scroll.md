# scroll.md — what is left of the viewport publication

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

The publication itself is in: `ScrollArea` (`riode-elements/src/scroll/area.rs`), `ScrollTrack`
(`scroll/tracks/`), `ScrollWindow` (`scroll/window/`), and two of the three example components
(`examples/scroll_demo/windowed.rs`). Everything below is what they do not finish.

One item left the file unanswered-by-code and settled by a decision (2026-12-10): stage 3's
acceptance named a `window.update` trace event as the witness that "the window lands in the frame
that moved". There is no trace, on purpose — the witness is
`window/range_tests.rs::a_diagonal_pan_reports_both_edges_in_the_same_frame`, and a trace emitted
from inside a `Computed` would report *evaluations*, not landings, because a computed may be
re-evaluated several times in one frame. The window's states are already readable through
`area.visible` and the segment it builds; a line nobody consumes is not a diagnostic.

## The prerequisite the publication rests on

`<scroll>` publishes on the **viewport node itself**, and that node is a `GroupDef`. It cannot
carry a `Provider` *element*: `riode-core::dsl::component::Provider` inserts a **new**
`LayoutNode`, which re-parents the absolutely positioned content group, so `w={Percent(1.0)}`
would resolve against a 0×0 wrapper and the horizontal channel would collapse. So providers are a
fact on the group node, not a child:

- `GroupDef.providers: Vec<Provided>` (`dsl/group_def.rs:29`), set on the node after it exists
  (`publish_providers`, `:337`) and held across `reconcile_children` by
  `context::enter_descent` (`:325`) — the same three lines `ProviderElement::reconcile` performs.
- `GroupElement::provider(Provided)` threads it through `into_def`; every `GroupDef { .. }`
  literal site sets `providers: Vec::new()`.

Any other node that has to publish to its subtree inherits this shape. A child `Provider` element
is not an option for a node with absolutely positioned content.

## Components become examples

Both write ordinary app code against `ScrollArea` + `ScrollWindow` in
`examples/scroll_demo/windowed.rs` (exported from `examples/scroll_demo/lib.rs`), and each sizes
its own box — that stated size *is* the extent. The stage's deletions are done and are the
boundary: `VirtualScrollView`, `RowFn`, `VirtualScrollView_attr`, the `prelude` exports and the
`RIODE_VIRTUAL_*` arms are gone (`riode-elements/src/scroll/` has no `virtual_view.rs`). `Sheet`
and `Tiles` may not come back as a tag, an element, a `_attr` macro or a prelude export.

- [!] 🧭 **`Sheet`** — two axes with a header band driven by `area.offset`, plus a frozen column
  prefix, over `ScrollWindow::cells(area, rows, cols).spans(..)`.
  - Why it would be written: `VirtualTable` windows both axes but has no band and no frozen prefix;
    a `<for>` per row cannot keep a header aligned to a column track at sheet scale. Merges,
    cross-cell selection and cell-level keyboard navigation are component features and belong here
    too.
  - Why deferred (owner's call, 2026-12-07): it is a demo component, not a seam. Nothing in the
    framework is blocked on it, `Tiles` covers the two-axis canvas case that exercises the same
    `ScrollWindow` path, and the band/frozen-prefix rules are unproven guesses until a real sheet
    asks for them. Reopen when an app needs one, and bring its column track with it.
  - Where: `examples/scroll_demo/windowed.rs`; demo site wired in `examples/scroll_demo/rows.rs`
    and `view.rs`.
  - Gate, when reopened: a 10⁶-row × 16 384-column sheet scrolls on both axes; the header band
    follows `offset` in the same frame as the body; the frozen prefix does not move horizontally; a
    diagonal pan lands whole.

- [?] 🧭 **`Tiles`** — the canvas: a two-axis tile grid whose coordinates may be negative.
  - Why: `Span` stays `usize`, so a canvas has no negative window; the builder translates the
    content and places the origin with the `scroll_offset_x`/`scroll_offset_y` paint translation —
    `<scroll>` has no `offset=` prop. Nothing exercised that path until now.
  - Where: `examples/scroll_demo/windowed.rs` (`TileCanvas`), the row in
    `examples/scroll_demo/tiles.rs`, and `canvas_probe.rs` beside them.
  - Gate: a tile canvas opened at negative coordinates scrolls through 0 with no jump, no re-layout
    and no resize of the content box at the origin. **The pixels are the owner's**; what is pinned
    headlessly is every number they would be checking by eye.
  - **Landed 2026-12-15, and the work was three repairs under the component.**
    - *The window origin* — `ScrollWindow::origin(dx, dy)` reads the area's offset in the window's own
      space (`units::local_at`, one door, used by the extent and by both ranges), so a canvas at `sky`
      windows its own cells while the builder keeps doing the paint translation. `index_range` also
      stopped clamping the start and then adding the full extent, which mounted a dead space's worth
      of extra tracks at every offset straddling the origin.
    - *The derivation* — `Computed::new` evaluates its closure immediately, so every fluent builder
      (`.span`, `.spans`, `.overscan`, `.grow`, `.lead`, `.origin`) was settled before it ran and took
      effect only once the area next moved. `window/derived.rs` builds the five derivations on the
      first read, so a builder is effective by construction.
    - *The static offset* — `resolve_prop` splits a prop into its static half and its dynamic half,
      and layout reads the static one directly. Nothing read the static half of a scroll offset, so
      `scroll_offset_x={-pad}` was stated on a box and moved nothing; only the signal spelling `<scroll>`
      uses worked. `group::scroll_binding` turns a static offset into a constant binding, so the prop
      means the same thing in both spellings.
  - **The example layer was broken, not just missing.** `VirtualList` and `VirtualTable` read
    `scroll_area()` in their component *bodies*, which is the one place a context prop cannot resolve:
    the panic boundary turned both into placeholders, so `VIRTUAL LIST` and `VIRTUAL TABLE` had been
    rendering nothing in the demo (`virtual_probe` printed three build-time incidents; it now prints
    none). The fix is the contract: a marker resolves where a segment builder runs, so
    `windowed.rs` builds the window *inside* the segment (`windowed()`, and `ScrollWindow::mounted`
    for the cells) and states the box's extent from the track table instead of from the viewport.
    `tests/scroll_area_context_probe.rs` pins where the read is legal.
  - What it cost, and what it left: an **open** axis cannot state its extent this way — the ratchet
    comes from a read of the area, and the body has no node to read it from. That is the item below.
  - Verified headlessly by `examples/scroll_demo`'s `canvas_probe` (no GPU): the box measures
    `pad + rows × tile` (2368 × 2568 of `max`), cell `(0,0)` sits `pad` px inside the box at offset
    zero, at the box's corner once the viewport is scrolled to `pad`, and back at `pad` after
    returning — the three numbers agreeing at every step.

- [?] ⚡ **An open axis has no body-readable extent** — a feed cannot state the height it does not
  have yet, because the ratchet is a read of the viewport. **Closed 2026-12-15: it never needed a
  body read.**
  - Why it looked blocked: the box's height is a prop, props are built in a body, and the only value
    that knows an open axis' extent is one derived from an area a body cannot resolve.
  - What it actually was: a *prop* resolves later, at the node's own evaluation, which is precisely
    where a context prop is legal. `scroll::open_extent(area, track, ExtentAxis, origin)` returns
    that prop — it resolves the marker, reads the visible band, ratchets through a claim it owns, and
    the box that states it re-measures as the viewport moves. Separately, `ScrollWindow::mounted`
    now reads the area *directly* instead of through its derivations, which is what a segment needs:
    a segment re-runs because of the reads it makes, and a derivation created inside a drain is
    disposed with it, taking the subscription along — the cells froze on the window they were born
    with. Both are pinned (`tests/open_extent_probe.rs` for the prop, and `canvas_probe` scrolls).
  - So `VirtualList`, `VirtualTable` and `TileCanvas` take an optional `len` again: `Some` states the
    extent from the track table, `None` states the ratcheting prop and an open span.
  - Gate left for the eye: an open feed's thumb should extend as the user approaches the tail and
    never grow back. The headless half is `an_open_axis_states_an_extent_that_only_grows` — two
    viewports parked, larger after one page of scroll, and unchanged after scrolling back.

## Deferred

- [!] ⚡ **Slot enforcement** — nothing forces a cell to size itself; a wrapper costs one node per
  mounted cell (~544 on a 1080p pane at 120×32). Deferred on purpose: measure that cost in a frame
  profile before the engine learns about slots.

## The `/tmp/riode-check` throwaway tree

The plan records it as still on disk. It is not: `/tmp/riode-check` does not exist. Nothing to
delete. Any run that sets `CARGO_TARGET_DIR=/tmp/riode-check` recreates one — it carries unit
metadata only, and `rm -rf /tmp/riode-check` is safe.

## Gates

```bash
direnv exec . env CARGO_HOME=$HOME/.cargo cargo test -p riode-elements
direnv exec . env CARGO_HOME=$HOME/.cargo cargo lint        # blocking, before every commit
```

Never mutate `LD_LIBRARY_PATH`/`CARGO_HOME` to make a command run, and never build a second target
tree.

## Decisions that bind

- Virtualisation gets no primitive. The up channel is measurement (`clamp.rs::resolve` derives
  `max` from `content.rect()`, so a box that states its extent hands the viewport its `max` with
  no wiring) and the down channel is `Context<T>` plus `Prop::Context`; the concept is "the
  viewport publishes where it is looking, and the content states how big it is".
- `scroll_area() -> Prop<ScrollArea>` is a prop marker, not a hook: `Ctx::resolve` is
  `pub(crate)`, so a body-readable `use_scroll_area()` is not expressible. Consumers
  `.evaluate()`, inside a segment builder.
- `ScrollTrack` and `ScrollWindow` ship in `riode-elements` as non-element helper modules beside
  `drag_value.rs`, not as example code: the inverse over sparse overrides is precision-critical
  and the workspace's examples are `cdylib` UI modules with no test harness.
- The epoch bumps only when a write changed something, so a no-op `set` cannot re-place a window
  that did not move.
- `Span` stays `usize`; negative-coordinate canvases translate in the builder and open with the
  `scroll_offset_x`/`scroll_offset_y` translation. A static offset is the same translation as a
  signal one (`group::scroll_binding`), so the two spellings cannot disagree.
- A context prop resolves **where a segment builder (or a handler) runs**, never in a component body.
  A body read is not a compile error — it becomes a panic placeholder — so `scroll_area()` consumers
  build their window inside the segment and ask for `ScrollWindow::mounted`, and the box states its
  extent from the track table. `tests/scroll_area_context_probe.rs` is the witness. The class has
  three more sites, all fixed 2026-12-15: `examples/scroll_demo`'s `VirtualList`/`VirtualTable`, the
  `scroll-demo-bench` virtual-list workload (which was benchmarking an empty placeholder), and
  `examples/portal_demo`'s `DangerCard`, where the marker is now resolved in the click handler — the
  router enters the node it dispatches to (`input/router.rs`), which is what makes a handler a legal
  place for the read.
- The f32 ceiling is recorded, not fixed: `ScrollAxisChannel.offset`/`max` are `Signal<f32>` while
  `ScrollTrack` is `f64`, so the track table resolves exactly but `max` and the landed offset
  quantise at ~2 px around 3 × 10⁷ px. A million rows at 24 px is 2.4 × 10⁷ px — inside it. Cells
  are placed viewport-relative in `f32` regardless, so this is the ceiling of the whole approach
  and is revisited only if a sheet must exceed ~10⁷ px.
