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

- [ ] 🧭 **`Tiles`** — the canvas: a two-axis tile grid whose coordinates may be negative.
  - Why: `Span` stays `usize`, so a canvas has no negative window; the builder must translate the
    content and place the origin with the `scroll_offset_x`/`scroll_offset_y` paint translation —
    `<scroll>` has no `offset=` prop. Nothing exercises that path today.
  - Where: `examples/scroll_demo/windowed.rs`.
  - Gate: a tile canvas opened at negative coordinates scrolls through 0 with no jump, no re-layout
    and no resize of the content box at the origin.
  - **Reverified 2026-12-15, and the paint translation is not enough.** The translation does half the
    job and cannot do the other half, so a component built on the item as written would draw the
    right pixels and window the wrong cells. What the canvas needs, and what exists:
    - *Placing* the tiles: a group of the canvas's **total** extent (canvas + the dead space that
      makes negative coordinates reachable) carrying `scroll_offset_x={-sky}` on the group whose
      child segment the tiles are placed in. That works — the translation is paint-only, so the
      layout box keeps the size the viewport derives `max` from (`scroll/frame.rs` is the only
      user today, and the schema says any box may state the two props).
    - *Windowing* them: does not. `ScrollWindow` computes its window from `area.visible` alone —
      `axis_extent { offset: visible.y, viewport: visible.height }` — and `segment.rs` places cell
      `n` at `track.start(n)`, i.e. `n * size` from the **content origin**. A canvas whose origin is
      at content `(sky, sky)` therefore windows the wrong cells by `sky` in both axes, and no
      combination of props fixes it.
    - The neat repair is a shifted area (`ScrollArea { visible: area.visible.map(|r| r - sky), ..}`),
      and it is blocked by a type: `ScrollArea.visible` is a concrete `Signal<ResolvedRect>` while
      `Signal::map` yields `Computed<U>`, so a component cannot build one. The other repair is a
      window origin — `ScrollWindow::origin(dx, dy)` subtracted in `axis_extent` — which is ~5 lines
      and one consumer, i.e. exactly the seam this item exists to justify.
  - **The small shape landed, 2026-12-15, and the witness found a second bug under it.**
    `ScrollWindow::origin(dx, dy)` reads the offset in the window's own space (`units::local_at`, one
    door, used by the extent and by both ranges), so a canvas at `sky` windows its own cells while the
    builder keeps doing the paint translation. `index_range` stopped clamping the start and then adding
    the full extent, which mounted a dead space's worth of extra tracks at every offset straddling the
    origin. Writing the test exposed the second bug: `Computed::new` evaluates its closure
    immediately, so *every* fluent builder — `.span(..)`, `.spans(..)`, `.overscan(..)`, `.grow(..)`,
    `.lead(..)` — was settled before it ran and took effect only once the area next moved. The
    derivation moved to `window/derived.rs` and is built on the first read (`ScrollWindow::derived`),
    so a builder is effective by construction and no builder added later has to know the rule. Pinned
    by `origin_tests.rs` ×4 (the canvas at its origin, the band straddling it, the extent a bounded
    axis still states, a builder reaching the first derivation) and
    `range_tests.rs::a_band_left_of_zero_covers_only_the_pixels_it_has`.
  - What is left: the component. `examples/scroll_demo/windowed.rs`, a canvas opened at a negative
    coordinate over `<scroll>`, its group stating `scroll_offset_x={-sky}` / `scroll_offset_y={-sky}`
    and its window told `.origin(sky, sky)`; the pixels are then the owner's to check.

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
  `scroll_offset_x`/`scroll_offset_y` translation.
- The f32 ceiling is recorded, not fixed: `ScrollAxisChannel.offset`/`max` are `Signal<f32>` while
  `ScrollTrack` is `f64`, so the track table resolves exactly but `max` and the landed offset
  quantise at ~2 px around 3 × 10⁷ px. A million rows at 24 px is 2.4 × 10⁷ px — inside it. Cells
  are placed viewport-relative in `f32` regardless, so this is the ceiling of the whole approach
  and is revisited only if a sheet must exceed ~10⁷ px.
