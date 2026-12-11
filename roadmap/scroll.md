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

## p1 — macOS scrollbar parity

Three gaps between what a native scroll view does and what `<ScrollView>` does, all met by an app
author on the day they put a viewport in a page. Behaviour and appearance are argued from the
platform's own settings panes and AppKit's scroll views; the numbers are the owner's to confirm on
screen, which is why each gate names what the test asserts and what nobody has looked at.

- [ ] 🧱 **The viewport answers the browser's key table, whether or not the app wants it, and keeps
  the key from the app.** `on:key` is registered unconditionally on the scroll node
  (`gesture.rs`), and `ScrollBindings::key` returns `Propagation::Stop` for everything it knows —
  arrows, PageUp/Down, Space, Shift-Space, Home, End. There is no way to decline, and the table is
  the browser's: Option+arrow and Cmd+Up/Down do nothing, while macOS gives them meaning (Safari and
  Preview page on Option+arrow; Cmd+Up/Cmd+Down go to the ends; Fn+arrow never reaches a client
  because the OS delivers PageUp/PageDown).
  - Why: a list nested in a page cannot decline paging, so an app's own Cmd+Down or Space binding is
    dead under any viewport on the focus path; and the larger-step keys a person expects from every
    native scroll view are missing.
  - Where: `scroll/view.rs` (the prop), `scroll/gesture.rs` (registration), `scroll/bindings.rs::key`
    (the table).
  - Gate: probes over `ScrollBindings::key` — `keys=false` bubbles every code it would otherwise
    take, Option+arrow pages the leading channel, Cmd+Up/Cmd+Down land the ends, and a viewport with
    no measured extent still bubbles the page keys it cannot honour. The *feel* of a larger step is
    the owner's eye.
  - The prop is opt-out, not opt-in: a viewport that scrolls by keyboard is what an author already
    has, and every app written before today keeps it.
  ```rust
  // before — every viewport on the focus path consumes the keys it knows
  <ScrollView axis="y" h="fill">…</ScrollView>

  // after — the same viewport, declining the keyboard unless it holds focus itself
  <ScrollView axis="y" h="fill" keys=false>…</ScrollView>
  ```

- [ ] 🌀 **A click in the track always pages toward the pointer; macOS has two answers, a modifier,
  and a repeat.** System Settings → Appearance → *Click in the scroll bar to* is either "Jump to the
  next page" (AppKit's default) or "Jump to the spot that's clicked"; **Option inverts** whichever is
  chosen for one click; and a **held** click repeats the step until release or until the thumb
  catches up. Ours pages, ignores every modifier, and does not repeat. A two-axis viewport is worse:
  `click` reads only the leading channel, so clicking the bottom bar pages *y*.
  - Why: the track is the one part of the bar a thumb cannot reach, and the only part whose meaning
    the platform lets a person choose. Reading the wrong axis makes the bottom bar a control that
    moves something else.
  - Where: `scroll/bindings.rs::click` (both the preference and the axis), `input/event.rs`
    (`ClickInfo` carries no modifier), and a hold-repeat schedule in the clamp ticker.
  - Gate: probes — a spot click lands the offset the pointer named, an option click inverts the
    configured preference, a held click advances twice as far as a tap, and the edge that was
    clicked decides the channel of a two-axis viewport.
  - Needs: a modifier on `ClickInfo` (public input surface — the same shape as `WheelInfo.precise`:
    the platform knows it and the viewport cannot) and a repeat clock, which `ScrollPump` already
    owns.
  ```rust
  // before — page-toward-the-pointer, always, on the leading channel
  <ScrollView axis="both" h="fill">…</ScrollView>

  // after — the platform's two settings, and the modifier that inverts either
  <ScrollView axis="both" h="fill" track_click=TrackClick::Spot>…</ScrollView>
  ```

- [ ] 🌀 **The bar never thickens, and anything hovering the viewport holds it open.** The opacity
  target is pinned to full while the *viewport's* own enter/leave says the pointer is inside it, so
  the bar stays lit while a pointer rests anywhere over the content; the thumb's width is the
  constant `THUMB_WIDTH`, so hovering the bar itself changes nothing. macOS fades the overlay a
  couple of seconds after the scroll stops wherever the pointer is, keeps it while the pointer is
  over the *bar*, and thickens it while there (the hover also widens the area that grabs).
  - Why: a permanent bar over content is the classic overlay-scrollbar bug — it reads as a permanent
    ("Always") bar, and the feedback that the bar is grabbable never arrives.
  - Where: `scroll/clamp.rs` (the opacity target and a width signal), `scroll/thumb.rs` (a bar-strip
    hover zone rather than the pill's own box), `scroll/mod.rs` (the consts: `THUMB_WIDTH`,
    `FADE_DELAY`), `scroll/gesture.rs` (stop wiring the viewport's hover to the bar).
  - Gate: probes over the fade rule at three pointer states — nothing hovered (fades after
    `FADE_DELAY`), the viewport hovered (still fades), the bar hovered (holds and thickens) — plus
    the owner's eye for the thickness and the timing.
  - The width has to animate through the clamp ticker, not be two constants: macOS eases it, and a
    bar that jumps between two widths reads as a glitch on a 120 Hz display.

## p2 — the shape is wrong, and the fix is larger

- [ ] 🧱 **`Scrollbar::Auto` cannot tell a mouse from a trackpad.** macOS's default setting is
  *Automatically based on mouse or trackpad*: permanent bars when the last input was a wheel,
  overlays when it was a trackpad. Ours has one `Auto`, and it always behaves like the trackpad.
  - Why: a person with a wheel mouse has no way to get the always-visible bar they configured the
    system for, and an author cannot offer the choice without a second prop that lies.
  - Where: `scroll/handle.rs` (`Scrollbar`), `runner/pointer.rs` (the only place that knows which
    device delivered the last event), `scroll/clamp.rs` (the fade rule).
  - Gate: a probe that a wheel event flips the resolved bar to permanent and a precise delta flips it
    back, and the owner's eye on the transition.
  - Needs: a platform preference (the system setting) as well as the last-device fact — the first
    without the second is a guess about the machine, and the second without the first overrides an
    explicit "Always".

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

- A precise delta is **placed**, a wheel notch is **amortised**. They are different questions: a
  notch asks for a place (`pull` + `LAMBDA_WHEEL`'s 100 ms), and a finger *is* the distance, so
  `ScrollMotion::track` sets `x` and `target` on arrival — the same thing `scroll/drag.rs` does for
  a drag. `WheelInfo.precise` is the word the platform layer says, and `bindings::pull` is the one
  place that chooses between the two.
- A coast is measured **in the platform layer, on the lift**. The fling machinery was already in
  `ScrollMotion`; what was missing was a speed, and only `runner/pointer.rs` sees both the deltas
  and their timing. `WheelInfo.release` carries px/s on the `Ended` event only — a wheel has no
  lift, which is why a notched roll still ends on `WHEEL_QUIET`. Below `COAST_FLOOR` (250 px/s)
  nothing coasts: a finger that stopped before letting go ended at rest. An axis pulled past its
  bound springs instead of coasting — the band has something to return and a coast would send it
  further out.
- A coast is **not** a throw. `ScrollMotion::coast` is the same speed rule as `fling` at
  `LAMBDA_COAST` (2.0, τ = 500 ms), which is AppKit's own momentum (`decelerationRate` 0.998 per
  ms) and lands five times as far from the same speed as a drag's thrown fling does. A thrown drag
  is something let go of deliberately; a trackpad flick is a hand letting go of something already
  moving, and half a second of travel is what a flick is worth.
- A precise delta gains **up to `GAIN_MAX` (1.35) with speed**, and only with speed. Below
  `GAIN_FLOOR` (700 px/s) it is passed through untouched — bit-for-bit the finger's distance, which
  is what the slow case established as correct. It reaches `GAIN_MAX` at `GAIN_CEIL` (2400 px/s),
  through a smoothstep so value *and* slope are continuous at both ends: no rate step for a hand to
  feel as it crosses either. The curve lives in `runner/pointer.rs` beside the wheel's, not in the
  viewport, because it is a property of the input device and the viewport is handed a delta with no
  clock. The coast leaves at the gained speed — the content never moved at the raw one.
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
