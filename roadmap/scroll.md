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
they put a viewport in a page. The key table and its opt-out landed 2026-12-10 — the opt-out is spelled
`no-keybinds` since the flags pass of 2026-12-17 (`keys=false` is gone), `ScrollBindings::key` is still
where the table lives — and so did the bar's opacity and thickness (`bar_hovered`, `thumb_w`). Behaviour and appearance are argued from the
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
  - **Blocker, and the reason this is still open: a component tag has no container surface.** Measured
    on `<ScrollView w="fill" h=120.0 shadow="0 8 24 #00000066" text:color="#FFFFFF" role="button"
    if @hovered { fill=0xFF0000 }>` (a throwaway probe, 2026-12-18), four refusals. One landed — a painted
    slot now arrives on the component's root node (the painted half, below) — and three remain:
    - `` `text:` is not a namespace `ScrollView` serves `` — the `text:` namespace reaches a node's
      inherited run style through the element's own table, and a component tag serves only the
      namespaces its `#[prop(expand)]` records declare.
    - `` `role` is not an attribute of ScrollView `` — accessibility is a node fact, not a declared
      prop, and nothing routes a call site's `role` to the component's root node.
    - `if @hovered { … }` fails on `ScrollViewPropsBuilder` (`no method named `axes``):
      `SurfaceProps` carries the painted arms already, but the builder has no axes store because the
      component declares no `#[axe(…)]` group.
  - **Rejected: `#[prop(expand)] paint: GroupProps`.** The record it needs does not exist and cannot
    be written where the component lives. `GroupProps` is an op vector (`Vec<Rc<dyn Fn(GroupElement)
    -> GroupElement>>`) rather than a `#[derive(Props)]` record, so it publishes no `{Type}_attrs!`
    and no `gather_into`; and the paint vocabulary (`fill`, `rounded`, `shadow`, `blend`, the
    `LayerPaint` stages) lives in `riode-primitives`, *above* `riode-elements` — `ScrollView`'s crate
    cannot name a `Chain`, so it cannot declare a field of that type, and a field list written one
    layer down would state the shader vocabulary the neutral core is required not to name (A12).
  - **The direction instead: the painted slot is delivered, not declared.** `SurfaceProps` already
    carries `paint_when` — the arms a call site wrote under a condition — onto the component's *root
    node*, composed over whatever the body stated; the wrapper is the one box every component tag
    already has. An unconditional `fill=`/`shadow=` is the same arm with `active = || true`, and the
    slot's identity is still the caller's marker type (`PaintArm::of::<P: GroupViewProp>`), so core
    names no vocabulary: `attr_dispatch` gains one arm routing an unmatched `key = value` on a
    component tag to that delivery, and the terminal refusal stays for a name that is not a marker.
    `text:color` and `role` are the same question with a different target (the root node's run style
    and its accessibility record) and are the two remaining halves.
  - **Landed 2026-12-18 — the painted half** (`38bdb80e`). The table gained
    `riode_attribute_schema::painted` (a `LITERAL` row without `BUILTIN`, which is exactly the set —
    the crate was `riode-elements-schema` then and is `riode-attribute-schema` since `55f2871f`)
    `riode-primitives` owns), `view!` sends an unconditional slot as `painted = <marker>`, and the
    component's dispatch turns it into `PaintArm … (|| true, value)` on the wrapper's root node.
    `<Card shadow="…" />` and `<Card fill=…>` compile and paint; an unknown attribute still reaches
    the record's refusal. Gate: `riode-facade/tests/component_paint_probe.rs`. What that leaves is
    `text:` (a run style on the root node, so `SurfaceProps` needs the delivery) and `role` (a node
    fact with no delivery), then `#[axe(group)]` on `ScrollView` for the conditional form, then the
    row flip and the 54-site migration.
  - **`on:scroll` is no longer blocked on the DSL** (2026-12-18). The namespace-claim mechanism landed
    with the props pass (`props.md`): `#[prop(ns = "on", name = "scroll")] on_scroll` declares one member
    of a namespace that a record may also expand, and `props_claim_probe.rs` exercises both routes in one
    tag — `on:click` from the record, `on:scroll` from the claim. What is missing is the annotation:
    `scroll/view.rs:45` declares a plain `on_scroll: Option<OnScroll>`, so today the spelling is the flat
    `on-scroll=` and `on:scroll=` is refused. Keep the flat spelling (the descriptor's name is the one
    thing that survives without a record) and add the claim, so one callback has one attribute and a
    second spelling that says where it belongs. Land it with the row flip.
  - Where: `scroll/view.rs` (the `#[prop(ns = "on", name = "scroll")]` annotation, one line),
    then `props.rs` (`attr_dispatch`: the delivered-slot arm beside the existing `when` arm),
    `dsl/painted_arms.rs` (`PaintArm::of` already takes the condition; an unconditional arm states
    `|| true`), `dsl/surface.rs` (`paint_when` becomes the arms list the wrapper composes, gated or
    not), `scroll/view.rs` (`#[axe(group)]` so the instance publishes `group::AXES`), and then the
    table row — `COMPONENT` with item `scroll::ScrollView`. Nothing else in the lowering changes: the
    macro already resolves a component row's carrier, its props record and its dispatch from the row
    (`component_items` in `macros/src/engine/ast.rs`), and `scroll/view.rs` keeps the body and hands
    every piece to the module that owns it.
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
