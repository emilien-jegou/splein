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

Gaps between what a native scroll view does and what ours does, met by an app author on the day
they put a viewport in a page. The key table and its opt-out landed 2026-12-10 (`keys`,
`ScrollBindings::key`), and so did the bar's opacity and thickness (`bar_hovered`, `thumb_w`). Behaviour and appearance are argued from the
platform's own settings panes and AppKit's scroll views; the numbers are the owner's to confirm on
screen, which is why each gate names what the test asserts and what nobody has looked at.

- [ ] 🧱 **Two public spellings for one box: `<scroll>` the element and `<ScrollView>` the component.**
  `<scroll>` lowers from a row in the tag table (`GROUP | VIEWPORT`, item `group`), so it takes only
  the viewport vocabulary — `axis`, `overscroll`, `scrollable`. Everything that makes it usable (the
  handle, the two channel signal sets, the clamp install, the thumbs, the provider grant,
  `on:wheel`/`on:key`) lives one layer up in the `#[component] ScrollView`, and a tag cannot reach a
  hook. So the author has two names for one box, one of which cannot do the job.
  - Why: the tag is the one that reads like a box (`<g>`, `<col>`, `<row>` all do), and it is the
    one that can never answer a wheel. Two names that differ in what they can say is the shape the
    DSL exists to avoid.
  - Where: the table row becomes `COMPONENT` with item `scroll::ScrollView`, and nothing else in the
    lowering changes — the macro already resolves a component row's carrier, its props record and its
    dispatch from the row (`component_items` in `macros/src/engine/ast.rs`), so the rename is one
    line of data. `scroll/view.rs` keeps the body and hands every piece to the module that owns it.
  - **Blocker, and the reason this is still open:** a component's surface is its declared props, and
    `<scroll>` wears the container surface today — `fill`, `rounded`, `shadow`, `text:color`, a named
    prop, `if @hovered { … }` — which `group_tag_parity_probe.rs` pins for all five boxes. The
    tagged component that keeps that surface is the `#[expand]` bundle (§T6.2): `ScrollView` declares
    `#[expand] paint: GroupProps`, the call site's flat paint keys gather into it, and the body
    spreads it onto the viewport builder. That mechanism exists and has **no user yet** — its bundle
    dispatch (`GroupProps_attrs!`) is not written — so the merge is a small feature, not a rename,
    and it is not something to land at the tail of another change.
  - Gate: `<scroll axis="y" scrollbar=… no-keybinds=… snap=… sticky=… fill=… shadow=…>` compiles and
    answers a wheel, a key and a thumb drag in an example; `group_tag_parity_probe` passes with
    `scroll` in the list; `grep -rn '<ScrollView' crates/ examples/ documentation/` finds nothing;
    `cargo lint` exit 0 with the body still inside the 250-code-line budget.
  - What stays: every internal module keeps its name and its responsibility — `use_scroll`,
    `ChannelSignals::use_signals`, `install_channel_clamps`, `build_thumbs`,
    `scroll_viewport_group`, `build_viewport`, `thumb`, `clamp`, `bindings`, `release`. The merge is
    a row plus one builder call, not a rewrite.
  - Risk: once `scroll` is a component, the viewport vocabulary stops being tag-checked on it and
    becomes declared props, so `<g overscroll=…>` must still be refused — by the `VIEWPORT` flag no
    longer naming `g`, which is what the flag is for.
  ```rust
  // before — the tag that reads like a box cannot scroll, and the component that can is not a box
  <ScrollView axis="y" h="fill" scrollbar=ScrollerStyle::Automatic>…</ScrollView>

  // after — one spelling, and it is the box spelling the rest of the DSL already uses
  <scroll axis="y" h="fill" scrollbar=ScrollerStyle::Automatic>…</scroll>
  ```

- [ ] 🧱 **A scroller style resolved from the last input device — `preferredScrollerStyle` for a
  cross-platform engine.** macOS answers this itself (`+[NSScroller preferredScrollerStyle]`): a
  mouse gets the permanent bar, a trackpad the overlay. We have one `Auto` that always behaves like
  a trackpad, so a person who configured "Always" on a wheel mouse cannot get it. The device half is
  measurable **on Wayland only**: winit prefers the discrete delta for a mouse
  (`wayland/seat/pointer/mod.rs`, "Mice events have both pixel and discrete delta's … prefer the
  discrete values"), so `PixelDelta` is the trackpad and `LineDelta` the wheel — the same fact
  `runner/pointer.rs` already reads into `WheelInfo.precise`. X11 collapses both into a fractional
  `LineDelta` (`x11/event_processor.rs`, the XInput2 smooth-valuator arm), so there the answer is
  *unknown*, and unknown must resolve to overlay: never infer "mouse" from "notched".
  - Why: the bar's *purpose* differs by device. A wheel steps; a bar that has faded is a bar that
    cannot be grabbed, which is why AppKit switches style at all. A trackpad does not need it.
  - Where: `foundation/platform.rs` beside `reduced_motion`/`scale_factor` (the precedent for a
    process-wide platform fact with one writer and many readers); `runner/pointer.rs` writes the
    device; `scroll/clamp.rs` reads the resolved style in the opacity rule; `app/config.rs` for the
    app's own answer, which wins over the platform's.
  - Gate: probes over `resolved()` — mouse ⇒ `Always`, trackpad/touch/pen/unknown ⇒ `Overlay` — and,
    once the runner writes the fact, one showing a live clamp's fade rule follow it without a
    remount. The permanent bar's *look* is the owner's eye.
  - The API is one enum, and the platform's opinion is one of its **values** rather than a function
    named after `+[NSScroller preferredScrollerStyle]`. It replaces `Scrollbar` (elements) with the
    same vocabulary one layer down, so the prop, the default and the app-level door all say the same
    four words — and a style is a *value*, which is what makes it storable, comparable and testable:

    ```rust
    // The fact: what the last scroll came from. `Unknown` until something scrolls, and permanently
    // `Unknown` on a platform that cannot tell a wheel from a trackpad (X11 collapses both).
    pub enum ScrollDevice { Mouse, Trackpad, Touch, Pen, Unknown }

    /// The bar's style. `Default` is `Automatic`, which is what the prop defaults to.
    pub enum ScrollerStyle { Automatic, Overlay, Always, Hidden }

    impl ScrollerStyle {
        /// `Automatic` against the last device; every other value is itself.
        pub fn resolved(self) -> Self;
    }

    /// The measured half. Public to read where the decision is made, written only by the runner
    /// (a setter inside `riode-core`, not app surface: an app says `scroller_style`).
    pub fn scroll_device() -> ScrollDevice;
    ```

    `Scrollbar` is deleted rather than shadowed: `Hidden`/`Visible`/`Auto` become `Hidden`/`Always`/
    `Overlay`, and `Automatic` is new. Two enums with the same three arms — one for the prop, one for
    the platform — is how a rename turns into a translation nobody tests.
  - Needs: a decision on the app-level door. `.scroller_style(ScrollerStyle)` on `AppConfig` takes
    the same enum, so the app sets the *default* the props inherit; an env var would be a second
    spelling of one preference.
  ```rust
  // before — one answer, always the trackpad's overlay; `Visible` is "Always" with no fade
  <scroll axis="y" scrollbar=Scrollbar::Auto>…</scroll>

  // after — one enum, four words, and the platform's opinion is one of them
  <scroll axis="y" scrollbar=ScrollerStyle::Automatic>…</scroll>  // the default
  <scroll axis="y" scrollbar=ScrollerStyle::Overlay>…</scroll>    // "When scrolling"
  <scroll axis="y" scrollbar=ScrollerStyle::Always>…</scroll>     // "Always"
  <scroll axis="y" scrollbar=ScrollerStyle::Hidden>…</scroll>     // "Never"
  ```
  The migration is the rename: `Auto` → `Overlay`, `Visible` → `Always`, `Hidden` unchanged,
  `Automatic` new and default. `Auto` and `Automatic` three letters apart meaning different things
  is the trap this closes, which is why `Auto` is deleted rather than kept as an alias.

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
