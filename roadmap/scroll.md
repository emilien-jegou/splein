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

## Publication

- [ ] 🧱 **A window cannot be built at drain time, because `Computed::new` needs a scope** — the
  correction first, because it changes what is left. The item here used to claim
  `examples/scroll_demo/windowed.rs` read the area's *offsets* in a component body, a frame late.
  It does not: `ScrollArea` is four `Signal`s and two `Rc` closures (`scroll/area.rs:33`), so
  `area.unwrap_or_else(scroll_area).evaluate()` resolves a **provider**, not an offset; every
  derived value reads `spec.area.visible.get()` *inside* its `Computed` closure
  (`window/mod.rs:186,206,227`), and `segment()` calls `window.get()` inside the
  `ChildSegment::Dynamic` closure the scheduler drains. Nothing in that path is a frame behind, and
  `a_diagonal_pan_reports_both_edges_in_the_same_frame` is the proof.
  - What *is* left, and is a lifetime question rather than a staleness one: `ScrollWindow::new`
    calls `current_scope()` (`window/mod.rs:175`), so a window exists only where a reactive scope
    does — a component body. A component that wanted to build its window from inside the drain
    closure (where `Cx::current()` is available, as `segment::place` shows) has no spelling today.
  - Why it is not urgent: the segment already reads the window at drain time, so the only thing a
    drain-time *construction* would buy is a component that cannot resolve its provider in a body —
    and today the provider sits on the viewport node the body is descended through.
  - Where: `crates/core/riode-elements/src/scroll/window/mod.rs` (`new`, `segment`),
    `scroll/window/segment.rs`.
  - Gate: `ScrollWindow` buildable from a `Cx` (`Self::in_scope(cx, spec)`), with a test that a
    window built inside a segment closure reports the same range as one built in a body.

- [ ] 🐛 **The extent wire is measurement, so a sized wrapper silently kills `max`** — a virtualiser
  must be the content box the viewport measures. Wrapped in a sized `<g>`, the window's stated
  height never reaches the viewport and `max` is whatever the wrapper said.
  - Why: the failure is silent. Content still scrolls, `max` is short, the tail is unreachable,
    and nothing logs.
  - Where: `riode-elements/src/scroll/window/mod.rs` (module doc states the rule);
    `documentation/src/components/sections/08Scroll.mdx:138` (landed — "the box's stated height
    **is** the extent" reads there).
  - Gate: a demo case with a window inside a sized `<g>` emits one trace line naming the mistake.
    The documentation half is done; the silence is what is left.

  ```rust
  // before — the sized wrapper is what the viewport measures, so the window's stated
  // extent never arrives: `max` is 480, the tail is unreachable, and nothing says so
  <g h=480><VirtualList len={100_000} cell={cell} /></g>

  // after — the same box, now one trace line naming the mistake; the fix is the wrapper
  // going away, not the spelling changing
  <g h=480><VirtualList len={100_000} cell={cell} /></g>
  ```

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
