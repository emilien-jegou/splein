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

### One gesture, one viewport — decided 2026-12-22

Two nested viewports used to negotiate a wheel gesture event by event: each delta was offered inward,
and the first viewport that could not use it bubbled it out. That reads correctly for one notch and
wrongly for a fling, because a fling is many events carrying one velocity — the tail gets handed
outward frame by frame, and the inner viewport is left mid-coast while the outer accelerates from
deltas the interior was still using.

The rule is now a claim on `ScrollGesture`. The first delta goes to the innermost viewport that can
still move the way it pushes; that viewport takes the gesture, and every later delta of it is its —
including the ones that arrive after it reaches an end, where it stops or bands in place. An unclaimed
viewport bubbles, which is what lets a page scroll under a gallery once the gallery is at its last
item. `Started` and a lift both release the claim, so a cancellation that never arrives cannot leave a
stale one behind.

Two deliberate details, both written in `bindings.rs`:

- **A bouncing viewport always claims.** The band that stretches is how a viewport says it has nothing
  left, and scrolling the page out from under a rubber band is worse than doing nothing.
- **A drag needs none of this.** The pointer went down inside the box, so pointer capture already
  decided it.

The axis reading lives in one place (`ScrollBindings::travel`) because the claim decision and the pull
must agree about which channel an event speaks to; a viewport that claimed a gesture it then did
nothing with would swallow the page's scroll on `<scroll axis="x">`.

What is still missing is the carve: a gesture whose dominant axis belongs to the inner viewport does
not hand its *residual* on that axis outward, because propagation carries no modified event. That is
`missing-features.md`'s remaining sentence on the row, and it would need `WheelInfo` to survive a hop.

### One handle, several viewports — decided 2026-12-21

A `ScrollHandle` is `Clone`, and the clone shares the two channels, so several viewports can be given
one handle and move together. This is not a side effect that happened to be useful: it is what a table
is made of (a header over a body, a first column beside it), and `crates/riode/tests/linked_scroll_probe.rs`
pins it — the header follows the body sideways and not down, the column down and not sideways, the
corner not at all. The reason it is safe is that a viewport only writes the channels its `axis` names,
so an `axis="x"` binding cannot move a `y` one.

What cannot be shared is *geometry*. `axes()`, `offset()`, `viewport_rect()` and `reveal()` describe one
box, and that box is the most recent viewport to bind: last-writer rather than first, because a viewport
rebuilt after a hot reload must not leave the handle pointing at the box it replaced. A second live
binder is reported once at debug level from `publish_viewport`, and `ElementRef::same_target` is the
question it asks — a clone shares the handle, a second `use_ref()` does not. The alternative, a union of
the binders' travel ranges, is `roadmap/table.md`'s p2; a table never needs it because its quadrants
describe the same content.
