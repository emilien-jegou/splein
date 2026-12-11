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

## macOS parity

- [ ] 🌀 **A precise delta is damped like a notch, so the content trails the finger.** Every wheel
  event becomes an aim `LAMBDA_WHEEL`'s 100 ms short of it — a rate chosen to make a *notched* wheel
  read as one gesture — and a trackpad uses the same path. A trackpad's deltas already *are* the
  finger's own distance, so macOS applies them as they arrive: the content sits under the finger.
  Ours trails it by the time constant, on every two-finger scroll.
  - Why: the largest remaining difference in feel on the input the platform is mostly used with, and
    it is not a constant to retune — a notch wants amortising and a finger does not, so no single λ
    is right for both.
  - Where: `input/event.rs` (`WheelInfo`), `runner/pointer.rs` (the only place that knows which
    variant arrived), `scroll/bindings.rs::pull` (the λ it passes), `scroll/motion.rs`
    (`LAMBDA_WHEEL` and a second, shorter rate).
  - Gate: a probe over `ScrollMotion` — one precise delta stream lands within a few px of the
    gesture's own distance in the frame it arrives, while a notched stream is still amortised over
    its λ.
  - Needs: a word on `WheelInfo` for "this is already precise". That is public input surface, so it
    is a decision first: `precise: bool`, or a second event kind.

- [ ] 🌀 **A lifted trackpad does not coast.** macOS keeps sending events after the fingers lift, in
  its momentum phase; Wayland's protocol has no such event, and a client sees axis events only while
  the fingers move. So a two-finger flick here stops exactly where the fingers stopped. The fling
  machinery is already in `ScrollMotion` (`release`, `fling`, `LAMBDA_FLING`) but only a *drag*
  reaches it — an ended wheel gesture only springs a band back.
  - Why: a coast is most of what makes a trackpad scroll a long page feel right, and it is the
    difference between a flick and a drag on a wheel-less machine.
  - Where: `scroll/bindings.rs::wheel` (the `is_end` arm), which would need the gesture's release
    velocity; `runner/pointer.rs` already sees both the deltas and their timing.
  - Gate: a gesture whose last events carry a measurable speed lands strictly further than the same
    gesture released from rest, and a gesture that ends against a bound still springs instead of
    flinging.
  - Needs: a velocity on the ended event, or a second event kind — public input surface, and a
    decision before an implementation.

- [?] 🧭 **`LINES_TO_PX = 48` is a judgement, not a measurement.** One notch is three lines of a 16 px
  line, which is what a macOS app with a 16 px font scrolls. The number matches the platform's own
  arithmetic only for that line height; a platform layer that reports the app's real line height
  would be right at any size, and nothing here verifies which value was actually used on screen.
  - Where: `app/runner/pointer.rs` (`LINES_TO_PX`); `wheel_delta_tests` pins the number, not why.
  - Gate: the authoritative line height for the platform, or a recorded gesture whose landed distance
    is compared against the same gesture in a native view.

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
- A wheel notch's *distance* is the platform layer's business and its *timing* is the motion's.
  `runner/wheel_accel.rs` is Apple's curve — a notch is worth up to `MAX_GAIN` (8) times itself, and
  exactly itself below 5.5 notches a second — and it is applied to `LineDelta` only: a precise delta
  is multiplied by nothing, because it already is the finger's own distance. `wheel_px` divides a
  precise delta by the display factor, because winit's `PixelDelta` is a `PhysicalPosition` on both
  backends (macOS and Wayland both build it by scaling a logical value up); treating it as logical
  made a 2× display scroll twice as far as the finger, which is invisible at 1×.
- The f32 ceiling is recorded, not fixed: `ScrollAxisChannel.offset`/`max` are `Signal<f32>` while
  `ScrollTrack` is `f64`, so the track table resolves exactly but `max` and the landed offset
  quantise at ~2 px around 3 × 10⁷ px. A million rows at 24 px is 2.4 × 10⁷ px — inside it. Cells
  are placed viewport-relative in `f32` regardless, so this is the ceiling of the whole approach
  and is revisited only if a sheet must exceed ~10⁷ px.
