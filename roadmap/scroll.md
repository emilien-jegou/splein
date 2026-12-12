# scroll.md — what is left of the viewport publication

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

The publication itself is in: `ScrollArea` (`riode-primitives/src/scroll/area.rs`), `ScrollTrack`
(`scroll/tracks/`), `ScrollWindow` (`scroll/window/`), and two of the three example components
(`examples/scroll_demo/windowed.rs`). Everything below is what they do not finish.

One item left the file unanswered-by-code and settled by a decision (2026-12-10): stage 3's
acceptance named a `window.update` trace event as the witness that "the window lands in the frame
that moved". There is no trace, on purpose — the witness is
`window/range_tests.rs::a_diagonal_pan_reports_both_edges_in_the_same_frame`, and a trace emitted
from inside a `Computed` would report *evaluations*, not landings, because a computed may be
re-evaluated several times in one frame. The window's states are already readable through
`area.visible` and the segment it builds; a line nobody consumes is not a diagnostic.

## The viewport is one tag, and it stays an element (settled 2026-12-19)

`<scroll axis=…>` is the whole viewport. `ScrollView` is deleted: the tag's element row was the
right shape all along and the component was the second name. The machinery assembles from the box
itself — `GroupElement::into_element` hands a box that states an axis to `scroll::view`, which runs
inside a scope of its own and comes back with the two channels, the clamps, the thumbs, the keys and
the snap. `scroll/view.rs` is still the body; `group/viewport.rs` is where the words a viewport says
about its machine are stated, and `ViewportOptions` is what carries them.

The rejected alternative is load-bearing, so it is written down: **flipping the row to `COMPONENT`.**
A component tag has no container surface. `w`, `h`, `m`, `x`, `y`, `z`, `position`, `anchor`,
`presence` and the painted slots are *delivered* to a component's root node (`SurfaceProps`), and
`text:` and `role` are the two halves still missing — but `gap`, `justify`, `items`, `place`, `p`,
`px`, `py` and the rest of the box vocabulary are not delivered and have no lane to be. Each one
would have to be re-declared as a prop of the viewport, which is the same surface written twice and
a container that stops being one. The tag is a box; the box vocabulary is the box's.

Two consequences the split forced, both deliberate:

- **The content is one group inside the box.** The pinned row and the thumbs must not travel with the
  scrolled content, so the author's children move one level in. The author's *flow* vocabulary
  (`gap`, `justify`, `items`, `place`) moves with them, because "how the content flows" is what those
  words mean on a viewport; sizing, padding, paint, run style and the accessibility record stay on
  the box, because those are the box's.
- **The viewport's own gestures are refused on the tag** (`on:wheel`, `on:drag-*`, `on:key`,
  `on:click`), because the assembly writes those slots and a call-site handler with the same name
  would be overwritten in silence. A box *inside* the viewport is the door that works — a child's
  handler runs first and its propagation decides whether the viewport still sees the event — and
  `on:scroll` observes the result.

## p1 — macOS scrollbar parity

Gaps between what a native scroll view does and what ours does, met by an app author on the day
they put a viewport in a page. The key table and its opt-out are in — the opt-out is spelled
`no-keybinds`, `ScrollBindings::key` is where the table lives — and so is the bar's opacity and
thickness (`bar_hovered`, `thumb_w`). Behaviour and appearance are argued from the platform's own
settings panes and AppKit's scroll views; the numbers are the owner's to confirm on screen, which is
why each gate names what the test asserts and what nobody has looked at.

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
    owns. The preference itself is a `track-click=` word on the viewport, beside `scrollbar=`.
  ```rust
  // before — page-toward-the-pointer, always, on the leading channel
  <scroll axis="both" h="fill">…</scroll>

  // after — the platform's two settings, and the modifier that inverts either
  <scroll axis="both" h="fill" track-click="spot">…</scroll>
  ```
