# documentation.md — the site's own backlog, and the queue features feed into it

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`
>
> **This file is the only place a page is written from.** A feature file does not carry a docs item:
> when a feature lands, or when it is planned far enough that its spelling is settled, the page work
> is added to *Queued from features* below and the feature file keeps only its code. One edit here
> then serves every feature at once, instead of every feature scheduling its own sweep of overlapping
> pages. The queue item names the feature file it came from so the reasoning is one hop away. Which
> queue item is written first is not decided here: it follows the feature priority in `status.md`, and
> an item whose feature has landed outranks one whose spelling is still only planned.

The site covers the page map bar two pages, and the reference group is written. Pages are
`documentation/src/components/sections/*.mdx`; a new page exists only once it is registered in
three places: the `.mdx` file, `documentation/src/content-map.ts` (slug → path), and
`documentation/src/sections.ts` (`SECTIONS` entry plus a `TOPICS` row).

## Queued from features

- [ ] 🧭 **One shadow, in layers, and the two things the stage cannot draw.** *(from
  `roadmap/grammars.md`, whose `shadow` divergence closed — the last of the seven)* `shadow=` and
  `Shadow::from_str` now read one grammar, so the layered form is reachable from both:
  `shadow="0 2 4 #00000033, 0 8 24"` is a stack, `inset` may lead a layer or sit anywhere inside it,
  `4` alone is Material's elevation and `none` is the identity. The page owes the reader the two
  limits that are the *stage's* and not CSS's, because a copied CSS snippet is what will hit them: a
  shadow carries **one colour**, so only the first layer may name one, and only the first layer
  carries a spread — the stage layers the falloff, not the box. It should also state the one
  ambiguity CSS itself has, resolved the same way here: a fourth token is a spread when it reads as
  a length and the colour when it does not.
  - Why: `18Shadows.mdx` teaches a single shadow, so an author reproducing a two-layer CSS shadow
    from memory discovers the one-colour rule as a build error with no page to explain it.
  - Where: `18Shadows.mdx`, in the section that already shows the CSS-shaped form.
  - Gate: the page shows the stacked form, both refusals quoted verbatim from the grammar's own
    message, and the elevation/`none` pair; the site builds.

- [ ] 🧭 **A box spacing is one to four numbers, whichever path you come from.** *(from
  `roadmap/grammars.md`, whose box-spacing divergence closed)* `p="10 20"` and `m="10 20 30"` are
  CSS's four-sided shorthand — one value for every side, two for vertical/horizontal, three for
  top/horizontal/bottom, four running clockwise — and `Padding::from`/`Margin::from` now read them
  too, where they used to take one value and silently answer zero. The page also owes the precedence
  rule the arity buys, because it is the only way to predict which wins: `p="12"` is rank `all`,
  `p="10 20"` is rank `axis`, a named side is rank `side`, and the more specific one wins whatever
  the write order — which is why `px={4}` beside `p="10 20"` sets the horizontal inset and leaves the
  vertical alone.
  The same page owes the one rule that covers the whole family: **every spacing number here is
  physical**. `gap="8 16"` is rows first, then columns, in a `<row>` as much as in a `<col>`, exactly
  as `p="10 20"` is vertical then horizontal — while `justify`/`items` stay flow-relative, because
  those are `justify-content`/`align-items` and the mental model transfers.
  - Why: the shorthand is the first thing a CSS-trained author writes and the precedence rule is
    invisible until two of them disagree; a pair that flipped with the container's direction was
    the one place this family contradicted itself.
  - Where: `04MarginPadding.mdx`, which teaches the single value today, plus the `gap` row of
    `40PropReference.mdx`'s spacing table.
  - Gate: the page shows the four arities side by side, the rank order in one line, and the
    `p="10 20"` + `px={4}` pair resolving to `(10, 4)`; the site builds.

- [ ] 🧭 **A colour word means one thing in every paint prop.** *(from `roadmap/grammars.md`, the
  audit's paint row)* `transparent`, `black`, `white`, `red`, `green`, `blue` now work in `stroke=`,
  `outline=` and `shadow=` as they always did in `fill=` — before, the same word in the same box
  was a compile error three props over. The pages owe one table of those six words beside the hex
  and `rgb` forms, stated once and referenced from every prop that takes a colour, so a reader does
  not learn the vocabulary four times.
  - Why: a reader who knows `fill="white"` will write `stroke="1 white"` and needs an answer the
    page already gave.
  - Where: `40PropReference.mdx`'s colour section, with the `stroke`/`outline`/`shadow` rows
    pointing at it; `18Shadows.mdx` links rather than repeats.
  - Gate: the six words appear once on the site, and each paint prop's row links to that table; the
    site builds.

- [ ] 🧭 **`Transition::ease(d)` is linear, and the curve is a chain.** *(from
  `roadmap/signatures.md`, whose constructor-minimum item landed)* Three pages still teach the
  retired two-argument form — `10Transitions.mdx` (`Transition::ease(0.25, Ease::OutCubic)`),
  `13Playback.mdx` twice, and `40PropReference.mdx`'s `Transition` row — and those snippets no longer
  compile. The pages owe the shape: `ease(d)` *is* linear, `.out_cubic()` / `.in_cubic()` /
  `.in_out_cubic()` / `.out_quint()` / `.in_out_quint()` / `.out_expo()` / `.linear()` name a curve,
  `.curve(Ease::curve(0.4, 0.0, 0.2, 1.0))` is a custom bezier, and a curve on a spring is ignored
  because a spring has no curve to bend. `ease_with(d, ease)` is documented as the inner form a macro
  emits, not a spelling an author reaches for.
  - Why: a page whose code does not compile is worse than a missing page, and this sweep removed the
    argument from every call site an author will copy.
  - Where: `10Transitions.mdx`, `13Playback.mdx`, `40PropReference.mdx`.
  - Gate: no page shows `Transition::ease(` with two arguments; `40PropReference`'s row lists the
    chain methods; the site builds.

- [ ] 🧭 **A phase drives four axes, and a scale grows from the centre.** *(from
  `roadmap/grammars.md`, the audit's phase row — where the third axis turned out to be missing)*
  `enter="opacity 0 scale 0.9"` is the entrance an app author writes after a plain fade: the box is
  drawn at 90%, about its own centre, and grows to its own size. `exit=` and `from=` read the same
  four axes (`opacity`, `x`, `y`, `scale`). The page owes three rules that are not guessable:
  the scale is centred, never cornered (a corner origin reads as a bug); a factor of zero or below
  is a compile error, because a box drawn at nothing is not a state anyone means; and the timing
  precedence is one line — a phase with no `ease` rides the element's `transition=`, `ease` overrides
  it, and `from=` refuses the timing words outright because the scroll position is the timing.
  - Why: the page must teach the axis an author will reach for *second*, and the three refusals are
    what a copied CSS snippet hits first.
  - Where: the presence section of the motion pages — beside `52PanicBoundaries.mdx`'s sibling
    section on motion (the item above already claims the slot), plus the `enter`/`exit`/`from` rows
    of `40PropReference.mdx`.
  - Gate: the page shows the scaled entrance, the centred rule stated in one sentence, and the
    `scale 0` refusal quoted from the grammar; the site builds.

- [ ] 🧭 **A card reveals itself as you scroll, with no Rust at the call site.** *(from
  `roadmap/animation-triggers.md`, whose declared scroll-driven timeline landed — the last item of
  the file)* `from=` is the pose the motion starts from and `timeline=` is the band of the reader's
  scrolling that drives it: `from="opacity 0 y 24" timeline="view entry 0% cover 40%"`. The words
  are CSS's view-timeline phases — `cover` (the whole crossing of the viewport), `entry` (until the
  box is fully inside), `contain` (while it is), `exit` (on the way out), each optionally followed
  by the percentage into it — and a phase named alone means its whole extent, so `timeline="view
  entry"` is the reveal with no numbers in sight. The page must state the two invariants a reader
  will otherwise guess wrong: the motion is clamped, so before the band the box holds the declared
  pose and after it the box's own, and it is *paint* only — the slot never moves, which is why the
  box is measured through its layout slot rather than through the box it draws. It should also show
  the Rust twin for a value that only exists at run time (`r.viewport_progress()` with `.once()` for
  a reveal that must not un-reveal), and the two refusals that make the pair safe: a `from=` with no
  `timeline=` is refused at the literal, and a `from=` that names a duration or a stagger is refused
  too — the band *is* the timing, so an `ease` there would read as if it did something.
  - Why: the declarative form needs no Rust at the call site, which makes it the only version a
    designer can read, and the alternative — a `use_effect_post_layout` that writes a signal every
    frame — is both more code and a per-frame reactive churn.
  - Where: `52PanicBoundaries.mdx`'s sibling section on motion, beside the `enter=`/`exit=` phases
    (the same words, read the other way round).
  - Gate: the page shows the attribute pair, the four phase words with their extents, and the
    clamping rule; the site builds.

- [ ] 🧭 **A long row list scrolls while you drag it, and the page that explains why.** *(from
  `roadmap/animation-triggers.md`, whose reorder edge cases landed)* `ReorderAutoscroll::new(handles)`
  built once, then `.frame(&state, pointer, dt)` per frame: it crawls the innermost scroll viewport
  under the pointer and re-asks the reorder with the same window position. The page should also
  teach the rule that keeps a row's control usable — a press belongs to what it landed on, so a
  checkbox or slider inside a row answers `Propagation::Stop` and the row's grab never starts.
  - Why: a reorder list longer than its viewport is the first real use, and the "held row stays
    behind while the list scrolls" bug is invisible in a demo that fits on screen.
  - Where: the drag-reorder page (`16DragReorder.mdx`), in the section that already builds a list.
  - Gate: the page shows the frame tick and the claim-a-press rule in one snippet; the site builds.

- [ ] 🧭 **A pen is not a mouse, and the page teaches the preview.** *(from `roadmap/gestures.md`,
  whose `PointerKind::Pen` item landed — the last of the gesture vocabulary)* `PointerEvent` and
  `HoverInfo` carry `kind: PointerKind` (`Mouse` / `Pen` / `Touch`) and `force: Option<f32>`. The
  claim worth a page is why nothing new was needed for a stylus in proximity: hover is already
  enter/leave, fired from position alone, so a pen 5 mm above the glass takes the same life as a
  cursor — the kind is what a view reads to tell them apart. Its honest half must be stated too:
  no current bridge can report a pen (they all say `Mouse`), so an app can write the preview today
  and see it the day a platform layer says more.
  - Why: a drawing app cannot show a brush preview as the pen approaches without this, and every
    workaround treats `on:pointer-enter` as if a mouse were a pen.
  - Where: the gesture page (queued above), in the pointer section beside `pointer-enter`.
  - Gate: the page shows the enter handler gating on `kind.is_pen()`, states `force: None` means
    "no pressure" rather than zero, and says which platforms can currently answer; the site builds.

- [ ] 🧭 **One click, a finger count, and no smart-zoom prop.** *(from `roadmap/gestures.md`, whose
  `ClickInfo::contacts` item landed)* `on:click` fires once per tap and its payload carries
  `click_count` (how many in the burst) beside `contacts` (how many fingers). The page should show
  the three spellings that fall out of it — a mouse double click is `(2, 1)`, a two-finger tap is
  `(1, 2)`, macOS's smart zoom is `(2, 2)` — and say why the second field exists at all: a prop per
  finger count per platform is what it replaces.
  - Why: every trackpad user expects a two-finger tap to be a secondary click, and before this the
    engine reported no click at all once a second finger landed.
  - Where: the gesture page (queued above), in the pointer section beside `context-menu`.
  - Gate: the page shows one `on:click` handling three `(click_count, contacts)` pairs, and the site
    builds.

- [ ] 🧭 **Focus has an event now, and the page teaches the bit instead.** *(from
  `roadmap/gestures.md`, whose `focus`/`blur` item landed)* `on:focus` / `on:blur` take
  `FocusInfo { focused: bool }`. Three claims worth stating: the handler fires **after** the
  `focused` axis bit is written, so it already sees the new styling; blur runs before focus when
  focus moves between two boxes, so a form commits the field it leaves; and a slot does not bubble,
  while a `FocusInfo` subscription does — that is the focusin shape, without a second spelling.
  - Why: `if @focused { … }` styles focus and cannot react to it, so every "open a picker on
    focus" / "commit when the user clicks away" was a signal kept in step by hand.
  - Where: the gesture page (queued above), in the keyboard section, after `on:key-up`.
  - Gate: the page shows the pair on one box, states the write-then-announce order, and says a
    node removed while focused reports nothing; the site builds.

- [ ] 🧭 **A key has two ends, and the page teaches one `on:` word for each.** *(from
  `roadmap/gestures.md`, whose `key-up` item landed)* `on:key` hears the press (and its repeats),
  `on:key-up` the release; both take the same `KeyEvent`, and `pressed` is the only thing that
  differs. The claim worth a page is *why they are two words*: a view that wants "while the key is
  held" — a peek overlay, a walk that stops on lift — cannot be written from a handler that only
  fires on the way down.
  - Why: before this, `on:key` alone had to close the overlay on whatever arrived next, so a hold
    ended on the following key rather than on the lift.
  - Where: the gesture page (queued above), after `on:key`.
  - Gate: the page shows the `on:key` / `on:key-up` pair in one snippet and states that a release
    never types; the site builds.

- [ ] 🧭 **A hold is a timer the engine owns, and the page should say why.** *(from
  `roadmap/gestures.md`, whose `long-press` item landed)* `on:long-press` takes
  `LongPressInfo { position, duration }`, fires **once**, and is disarmed by anything that ends the
  press or moves it past the drag threshold. The claim worth a page is the *disarm*: a still press
  produces no pointer events, so only the frame clock can notice a hold, and only the engine knows
  the press was released or dragged — which is exactly what a `use_timeout` armed in
  `on:pointer-down` cannot know.
  - Why: "peek at the desktop", "press to select", "hold the card to lift it" are the same gesture,
    and every app writes the timeout by hand today and gets the cancellation wrong.
  - Where: the gesture page (queued above), beside `context-menu` — the two are usually one story.
  - Gate: the page shows `on:long-press` with a duration, and says the disarm is the engine's; the
    site builds.

- [ ] 🧭 **The menu convention is an event now, and the page teaches the hand-rolled version.**
  *(from `roadmap/gestures.md`, whose `context-menu` item landed)* `on:context-menu` takes
  `ContextInfo { position }` and fires on the **secondary press** — not the release, so a menu opens
  where the press landed. Two claims worth stating: it fires while the press is still a press (focus
  and a drag can follow it, as in the DOM), and it cannot fire mid-drag because the tracker drops a
  press that arrives while another button is held.
  - Why: `on:pointer-down` plus `if e.button == Secondary` is the version people write, and it has
    the press/release ordering wrong often enough to be worth naming once.
  - Where: the gesture page (queued above), beside `pinch` / `swipe` / `pointer-cancel`.
  - Gate: the page shows `on:context-menu` and stops teaching the button test; the site builds.

- [ ] 🧭 **A page must say a gesture can be taken away, or nobody writes the recovery.** *(from
  `roadmap/gestures.md`, whose `pointer-cancel` item landed)* `on:pointer-cancel` takes
  `CancelInfo { position }` and fires when the engine gave the gesture up — window focus lost, the
  pointer leaving the surface, a compositor grab. The engine always cleared the state; what changed
  is that the views are told, so the recovery (a row springing home, a drag ghost vanishing, a
  pressed axis clearing) is a handler rather than a guess.
  - Why: this is the one input event whose absence reads as a stuck UI bug, and no existing page
    mentions it because it did not exist.
  - Where: the gesture page (queued above), beside `pinch`/`swipe`; if a page teaches drag release,
    it should say the release is not guaranteed.
  - Gate: the page shows `on:pointer-cancel` and says when it fires; the site builds.

- [ ] 🧭 **A swipe is a decision, and the page has to say so before a reader re-derives it.**
  *(from `roadmap/gestures.md`, whose `swipe` item landed)* `on:swipe` takes
  `SwipeInfo { direction, distance, velocity, contacts }` and fires **once**, when the gesture ends
  past two thresholds — `SWIPE_SPEED` (500 px/s) and `SWIPE_DISTANCE` (12 px) — with
  `direction` the dominant axis of the throw. Three things a page must state, because each is a
  wrong guess waiting to happen: it is a decision, not a stream (`drag-step` and `pinch` are the
  streams); a box that declares `on:swipe` becomes a drag target, because a swipe *is* a drag that
  ended fast; and one handler serves one finger and two, with `contacts` saying which.
  - Why: the whole point of the event is that the threshold lives in one place; a page that shows
    only `on:drag-end` plus a hand-rolled velocity check undoes it.
  - Where: the same interactions/gesture page as `pinch` (queued above), beside it.
  - Gate: the page shows `on:swipe` firing once with a `direction` match, and says the threshold is
    the engine's; the site builds.

- [ ] 🧭 **A pinch is three behaviours, and no page can teach that yet.** *(from
  `roadmap/gestures.md`, whose `pinch` item landed)* `on:pinch` takes `PinchInfo { position, scale,
  rotation, delta, phase, contacts }`. The claim that needs a page is the one the payload makes by
  existing: **a pinch, a two-finger pan and a twist are one event** — `scale` is cumulative since the
  gesture started (`1.0` at start), `rotation` likewise, `delta` is the centroid's movement, and a
  pan is simply `scale == 1.0`. Also worth stating: the gesture belongs to the **common ancestor** of
  the two contacts, so two fingers on two rows pinches the list; and `GesturePhase::Ended` is where
  a handler commits, because `scale` is cumulative and the end is the last reading.
  - Why: a reader who assumes `scale` is per-event writes a zoom that drifts, and a reader who binds
    a row's `on:pinch` will see it fire only when both fingers land inside that row.
  - Where: the interactions page (the one owning `on:click` / `on:drag-*`) or a new gesture section
    beside it; `16DragReorder.mdx` shows the drag family and is the natural neighbour.
  - Gate: the page shows a pinch zoom (`zoom.set(p.scale)`), a two-finger pan (`p.delta`), and says
    plainly that the target is the common ancestor and that `scale` is cumulative; the site builds.

- [ ] 🧭 **The stagger page shows a row, and the grid and the per-item target are new.** *(from
  `roadmap/animation-triggers.md`, whose stagger-grid item landed)* `13Playback.mdx` teaches
  `.stagger(...)` with one target repeated N times. Two spellings joined it: `Stagger::grid(rows,
  cols, delay, StaggerFrom::Center)`, where the offset is the *ring* distance from the anchor cell
  (Chebyshev — the larger axis, so a square ring shares one beat) rather than a running index; and
  `timeline().stagger_each().stagger(s).from(v).to(|index| …)` whose `to` closure is called once per
  item at play time, not at declaration.
  - Why: a wall of cells is the case the 1-D form fakes with an index map, and "computed at play
    time" is the part that cannot be guessed from a signature.
  - Where: `13Playback.mdx`, the stagger section; the grid example should read as a ripple (say
    which cells share a beat), and the per-item example should say *when* the closure runs.
  - Gate: the section shows `Stagger::grid` and `stagger_each` and names the ring metric; the site
    builds.

- [ ] 🧭 **The phase page teaches `stagger` without the `for` it exists for.** *(from
  `roadmap/animation-triggers.md`, whose element-site stagger item was verified and closed)*
  `10Transitions.mdx` lists `stagger <secs>` as "a per-child delay the engine applies by child
  index" and no example shows that. The claim worth showing is that the author never names the
  index: inside a `<for>`, `enter="opacity 0 stagger 0.04"` is five offsets of `index * 0.04`,
  which is exactly `Stagger::new(5, 0.04).offset(index)` — pinned now by
  `dsl/presence_tests.rs::the_element_site_stagger_is_one_offset_per_child_index`.
  - Why: the word is the answer to "how do I stagger a list without a constructor", and a page that
    lists it in a grammar table leaves the reader to guess that it is the whole answer.
  - Where: `10Transitions.mdx`, the phase-grammar section, beside the existing bullet list.
  - Gate: the section shows a `<for>` snippet with `enter="opacity 0 stagger 0.04"` and says the
    index is the engine's, not the author's; the site builds.

- [ ] 🧭 **A reveal can latch and a stopped wheel can land, and no page shows either.** *(from
  `roadmap/animation-triggers.md`, whose scroll-release item landed)* Two verbs joined the motion
  surface: `Computed<bool>::once()` — `r.viewport_progress().map(|v| v >= 0.3).once()` reveals a
  card the first time it is seen and never un-reveals it, because the question is "has this been
  seen", not "is it visible" — and `TimelineHandle::snap_to_nearest_label(seconds)` /
  `snap_to_label("beat", seconds)`, which spend a catch-up spring landing a scrubbed playhead on a
  declared beat. The second is the one that needs a page: it is the *only* consumer of
  `ScrollPhase::Ended`, and the spelling (`label("cover")` on the builder, `handle.labels()` for the
  beats as fractions) is split across two files a reader will not connect on their own.
  - Why: a scroll story that cannot be released is a scroll story a reader drags by hand, and a page
    that documents `seek` without `snap_to_*` teaches the manual half.
  - Where: whichever motion page owns timelines (the one showing `timeline().then(…).play()` and
    `seek`), plus the scroll page: the wheel handler
    `on:wheel={move |w: &WheelInfo| if w.phase == ScrollPhase::Ended { handle.snap_to_nearest_label(0.25) }}`
    is the example to show. If a page shows `r.viewport_progress()` without `.once()`, it shows the
    half that un-reveals.
  - Gate: `grep -rn "snap_to" documentation/src` is non-empty and the page names both doors; the
    reveal example in the viewport section is latched; the site builds.

- [ ] 🧭 **The drag page teaches the box's own spelling, and the tokens page the namespace form.**
  *(from `roadmap/animation-triggers.md`, whose `drag=` item landed)* `16DragReorder.mdx` shows
  `use_drag(spec)` and `attach={drag}`, which is now two statements where one word will do. The page
  states: `drag="x snap=0,110,220 elastic=0.15 momentum"` on the box (parsed while compiling by the
  same grammar `drag!(…)` reads, so a misspelling is a build error naming the vocabulary), and the
  two cases the attribute cannot reach — a spec assembled from live data (`drag={spec}`), and a
  grammar value bound to a variable when the same spec feeds two boxes.
  - Why: the whole point of the item was that the words live on the box; a page that still teaches
    the hook form is the reason someone writes it.
  - Where: `16DragReorder.mdx` (the API table and both code blocks), and `01ViewMacro.mdx` if the
    prop inventory there lists `attach=` without `drag=`.
  - Gate: `grep -rn "use_drag" documentation/src` is empty; the drag page shows the literal form
    first and the value forms after it; the site builds.
  - Also from the same file, for whichever page owns layout motion: `layout::transaction(|| …)` and
    `layout::forget(&r)` replace the `use_instant_layout` sketch that never shipped — if any page
    mentions a begin/end layout hook, it is wrong.

- [ ] 🧭 **A component may own a namespace, and no page says so.** *(from
  `roadmap/namespace-props.md`, whose four items all landed)* The pages teach `on:click` as "the
  engine's event namespace" and stop there. The rule is bigger: an attribute name splits at its colon
  into a namespace and a member, the namespace owns its members, and a component declares one with
  `#[props(default_namespace = "on")]` on a `Props` record plus `#[expand] on: Listener` on the
  argument. Four things to state, once, with the same example:
  - the declaration — `#[derive(Clone, Props)] #[props(default_namespace = "on")] struct Listener {
    click: Option<Handler<ClickInfo>>, … }`, and that `Handler::new` takes the closure a view would
    write (the record's generated setter does too);
  - the component form — `#[component] fn Chip(#[expand] on: Listener, label: &str)`, why the
    argument's name is the namespace it serves, and that the first `#[expand]` argument keeps the
    flat surface (`{..bundle}`, and a bare `key = value`);
  - the rename — `#[expand(ns = "onv2")]` serves one record under another name, so a legacy spelling
    is a call site, not a second record;
  - the errors — an unknown member names the members the record declares, an unknown namespace names
    the ones that exist, and both are build errors (`schema::namespace` for the element vocabulary,
    `bundle_namespace` for a record).
  - Why: this is the one DSL rule a component author cannot discover by reading a page, and the
    probe (`crates/core/riode-elements/tests/namespace_probe.rs`) is the only place it is written
    down today.
  - Where: `40PropReference.mdx` (the `on:` section states the split and links the component form),
    `01ViewMacro.mdx` (the attribute grammar: `namespace:member`, the kebab member, the braces rule),
    and `36Components.mdx` (`#[expand]`, next to the `{..bundle}` spread it shares a slot with).
  - Gate: the site builds; the three pages show the same `Listener` example spelled the same way;
    `grep -rn "default_namespace" documentation/src` finds at least the three pages above.
  - Note for whoever writes it: two members cannot collide, because a member *is* a field name and
    `pointer-down` is not a Rust field — the kebab spelling exists only at a call site.

- [ ] 🧭 **The event pages teach one `on:` prop per event, and the return type as the stop.** *(from
  `roadmap/namespace-props.md`, whose collapse landed)* The `_handled` twins are gone from the schema,
  so every page that shows `on:key_handled={input.key_handler()}` or explains "the twins" is now
  describing a spelling that does not compile. The pages state the rule once — *return nothing and the
  event bubbles, return `Propagation::Stop` and the walk ends there* — and the six places that spell
  the old name switch to `on:key`.
  - Why: a page that teaches a deleted prop is worse than a missing page: it reads as the answer.
  - Where: `26HitTest.mdx` (the twins section, already rewritten — verify it against the probe),
    `49Focus.mdx` (two code blocks), `32ElementRef.mdx` (the payload table), `40PropReference.mdx`,
    and the `Propagation` row wherever it is described as an `_handled` return.
  - Gate: `grep -rn "_handled" documentation/src` finds only the sentence that says there is no such
    twin; the payload tables name one prop per event; the site builds. The claims are pinned by
    `crates/core/riode-elements/tests/handler_propagation_probe.rs` (a `()` handler reaches its
    ancestor, a `Stop` handler does not) and `tests/event_name_probe.rs` (kebab and snake are one
    member).

- [ ] 🧭 **The hooks page teaches one spelling too many, and the motion pages teach a hook that is
  about to move.** *(from `roadmap/hooks.md`)* `63Hooks.mdx` lists all 36 hooks as free functions;
  it needs a **spelling column** (`t.bind(x)`, `r.viewport_progress()`, `use_signal(…)`) and one
  paragraph saying why: a hook whose subject is a value is a method on that value, and `use_` marks
  a hook that claims a slot. `10Transitions.mdx`, `48Effects.mdx` and
  `crates/core/riode-core/docs/transitions.md` still show `use_transition(t, target)`.
  - Why: the roadmap item for the sweep leaves the file when the code lands, and the page is what a
    new author reads — if it still shows the old call, the sweep comes back one file at a time.
  - Where: `63Hooks.mdx` (the table and the paragraph), `10Transitions.mdx`, `48Effects.mdx`,
    `crates/core/riode-core/docs/transitions.md`, the `motion_accordion` example, and the
    `roadmap/*.md` samples that quote a hook form.
  - Gate: `grep -rn "use_transition\|use_animated\|use_spring\|use_velocity\|use_viewport_progress"
    documentation/src docs examples` is empty except where a page teaches the old spelling as
    history; the hooks table has a spelling column with no blank cells; the site builds.
  - Also teaches, from the same sweep: `drag!("…").bind()` (`16DragReorder.mdx` — the drag page and
    its API table still show `use_drag(spec)`, and there is no `use_drag!` any more),
    `ScrollTrack::uniform(24.0).bind()`, `Transition::gates(0.0).gate(cond, value)….bind()` for a gated
    follower (`10Transitions.mdx` shows the `Vec`-of-tuples shape nowhere yet, but names no gate form),
    `Transition::playback(from, to)` with the runtime body spelled `playback_on`, and
    `handle.shared_from("hero")` in place of `use_layout_id("hero", &target, &handle, spring)`. The
    count in `63Hooks.mdx`'s prose drops by five names.

- [ ] 🧭 **A prop value is written bare, and an `on:` event takes its kebab name.** *(from
  `roadmap/props.md`)* `01ViewMacro.mdx` currently says props are "plain Rust expressions — so a
  `{…}` block can hold anything", and 150 sites across the pages copy `={8}`. The page states the
  real rule — *write the value bare; braces only when the value is a block* — and carries the shape
  table (one row per shape, with the two shapes that keep their braces and why: a multi-statement
  block, and a struct literal — which the compiler *refuses* bare, because an eager brace is what
  makes `fill=tone {..paint}` read as the struct literal `tone { ..paint }`). The event pages then write `on:pointer-down`, not `on:pointer_down`.
  - Why: braces that carry nothing bury the one that carries meaning, and the compiler cannot warn
    about a spelling it treats as identical — the page is the only place the rule can live.
  - Where: `01ViewMacro.mdx` (the rule and the table), then every page with `={<literal>}`;
    `09Signals.mdx`, `15PressFeedback.mdx`, `16DragReorder.mdx` for the event names; the shape table
    cites `crates/core/riode-elements/tests/attr_value_probe.rs` as the shapes it may promise, and
    `crates/core/riode-elements/tests/event_name_probe.rs` for the two event spellings.
  - Gate: the pages contain no `={number}` or `={"string"}`; `grep -rn "on:[a-z]*_[a-z]"
    documentation/src` is empty; every shape in the table appears in the probe test, so the page
    cannot promise a spelling the compiler refuses.

- [ ] 🧭 **A component child that is a run keeps the defaults.** *(from `roadmap/seams.md`)* A
  component owns no typography, so `<Card>{label}</Card>` paints at 14 px, and `03Text` says where
  *containers* stop without saying this case. One sentence beside the container rule, with the
  `Focusable` case as the example.
  - Why: it is the one seam where the reader's intuition from `<col>{label}</col>` is wrong, and the
    page is the only place that can say so.
  - Where: `documentation/src/components/sections/03Text.mdx`.
  - Gate: the sentence sits beside the container rule and names `Focusable` as the worked example.

## Pages that do not exist

- [ ] 🧭 **The editable text run** (plan page C4) — `editable` on a text run: the basic form, caret
  appearance via `text_caret_fill` / `text_caret_theme`
  (`riode-elements/src/group/text_props.rs:102–107`, `CaretTheme`/`CaretBlink` in
  `text/caret.rs`), then the gotchas.
  - Why: it is the one authoring surface with no page. `22SelectableText.mdx:59–63` ends on
    "if the run should take input, skip `selectable` and write `editable`; the input element
    itself is the `riode-input` crate" — and there is nowhere to link. `riode-input` is the focus,
    keymap and tab-order crate (`controller.rs`, `keymap.rs`); it holds no text controller.
  - Where: new section in `documentation/src/components/sections/` + `content-map.ts` +
    `sections.ts` (API group, beside `22SelectableText`).
  - Gate: the page's first code block compiles against `crates/core` as it exists, and
    `22SelectableText.mdx` links to it where it currently points nowhere.
  - Needs: only the placeholder rung is still missing — no `placeholder` spelling exists in
    `riode-elements` or `riode-input`. The change handler and IME landed: `text_on_input`
    (`group/text_props.rs:116` → `TextInput` in `text/config.rs:324`), and composition steps are
    applied by `compose` in `text/leaf.rs`, already shown on `38Components.mdx:107–118` through the
    `riode-widgets` `Input`/`TextArea` fields. So the page is writable now: `editable`, caret,
    `on_input`, with the placeholder named as absent rather than promised.

- [ ] 🧭 **The paint model** (plan page D1) — the five slots (`shape`, `underlay`, `surface`,
  `after_children`, `composite`), what paints into each, the stage order, and when a backdrop read
  is legal.
  - Why: the model is named only in passing (`18Shadows.mdx:35` on the underlay slot,
    `62FrameworkComparison.mdx:35,67` on the five slots). No page defines `underlay`, `surface` or
    `composite`, so `18Shadows`, `48Effects` and `64Primitives` each describe a slot nobody has
    named — every paint page links to a definition that does not exist.
  - Where: new `.mdx` + `content-map.ts` + `sections.ts`; link in from `18Shadows`, `48Effects`,
    `64Primitives`, `62FrameworkComparison`.
  - Gate: those four pages link instead of re-describing, and the new page's first example shows
    two slots filled on one box.

## Depth passes

- [ ] 🧭 **The layout ladder is thin** (plan pages B2–B6) — the pages exist as sections; the middle
  rungs and the gotcha notes are missing, which is the part that answers "what do I write instead".
  Missing rungs per the plan: the shorthand spellings and one named failure mode with its fix, plus
  edge notes where a user actually hits them (empty input, zero, retargeting).
  - Why: a page that lists knobs but no shorthand sends the reader to the prop reference for forms
    the tag already accepts, and a page with no failure mode is the one they read after it breaks.
  - Where: `04MarginPadding.mdx` (84 lines), `06Anchors.mdx` (61), `07Alignment.mdx` (63),
    `34Visible.mdx` (58), `18Shadows.mdx` (70), and the sizing/`w`/`h` rungs in `02Group.mdx`.
  - Gate: each named page carries at least the shorthand rung for its own feature and one gotcha
    with symptom and fix; page order still follows showcase → ladder → edge notes.

- [ ] 🧭 **The web-parallel block is missing on 41 pages** — the plan says every page ends with
  "In React terms"; 43 of the 83 `.mdx` files have none, and two of those are the exceptions
  (`61ComingFromReact.mdx` *is* the mapping, `libs-index.mdx` is a directory page). The 29 sections:
  `00Setup`, `01ViewMacro`, `05FillStrokeRadius`, `09Signals`, `11Transform`, `19TextLayout`,
  `20TextWrap`, `23VectorGraphic`, `27LightEnvironment`, `28AppExtension`, `29HeadlessEngine`,
  `35FontFamily`, `37Fonts`, `38Components`, `39Gotchas`, `40PropReference`, `41Testing`,
  `42AppEnv`, `43Toolkits`, `44QueryStore`, `45Router`, `46IntlUtil`, `47SystemToolkits`,
  `51Portal`, `52PanicBoundaries`, `60WhyRioe`, `62FrameworkComparison`, `63Hooks`, `64Primitives`;
  and the twelve `libs/*` pages with none: `color`, `dbus`, `desktop`, `display`, `intl`, `media`,
  `monitor`, `router`, `sound`, `system`, `util`, `xdg`.
  - Why: the block is the translation layer the plan promises on every page; a reader who arrives
    from React gets the mapping on some pages and not others, which is worse than nowhere — it
    reads as an oversight each time.
  - Where: the files listed above, at the end of each `SectionShell`, using the standing mappings
    below verbatim.
  - Gate: every file in the list ends with a table plus the one-sentence "the one that bites" note;
    `grep -L "In React terms" *.mdx libs/*.mdx` returns only the two exceptions.
  - Needs: a decision, if any listed page is to stay exempt — record it, do not leave the list
    half-done.

## Reference integrity

- [ ] 🧱 **The prop reference is hand-maintained** — `40PropReference.mdx` (169 lines) is a
  hand-written table; the plan requires it "generated from the schema, never hand-maintained", and
  no generator exists in `scripts/`.
  - Why: a hand table drifts on the first new prop and then teaches a prop that does not exist —
    the failure the plan calls worse than a missing page.
  - Where: `documentation/src/components/sections/40PropReference.mdx`; generator under
    `scripts/`, run at build time.
  - Gate: regenerating the page from source produces no diff, and a removed prop disappears from it
    without an edit.

- [ ] 🐛 **The `ScrollArea` declaration on the scroll page is stale** — `08Scroll.mdx:98–106` shows
  `reveal: Rc<dyn Fn(ResolvedRect, f32) -> bool>`; `scroll/area.rs` declares
  `reveal: Rc<dyn Fn(ResolvedRect, f32, bool) -> bool>` (the `smooth` argument), and documents that
  the old signature pinned a child's reveal to a jump.
  - Why: the snippet is the page's definition of the type; a reader who copies it writes a closure
    that does not compile.
  - Where: `documentation/src/components/sections/08Scroll.mdx`.
  - Gate: the snippet matches `area.rs` field for field.

  ```rust
  // before — what `08Scroll.mdx:98-106` tells the author to write: two arguments, and no binding
  //            accepts it, because `ScrollArea::reveal` is declared with three
  let reveal: Rc<dyn Fn(ResolvedRect, f32) -> bool> = Rc::new(|rect, margin| true);

  // after — the page matches `area.rs`, and the third argument is the one that stops a jump
  let reveal: Rc<dyn Fn(ResolvedRect, f32, bool) -> bool> = Rc::new(|rect, margin, smooth| true);
  ```

## Decisions that bind

- Page structure, every page: one complete runnable example first (no preamble longer than a
  sentence), then the ladder (basic → shorthand → escape hatches → gotchas, one sentence of prose
  per rung), then only the edge notes a user will hit. A page never teaches a second feature; it
  links.
- One concept, one page: the conditional prop spellings are documented once (prop reference); B/C/D
  pages link rather than repeat.
- Current grammar only: `view!` with lowercase tags, every example compiling against `crates/core`
  as it exists. A stale example is worse than a missing page.
- A feature without a page is a documentation bug — which is why the two missing pages are tasks
  and not ideas.
- **A feature file carries no site item.** Its page work is queued here, in *Queued from features*,
  with the feature's name in the item; the feature file keeps its code and its gate. Deciding the
  spelling and writing the page are different jobs, and the page is written once for every feature
  that touched it.
- Every page carries the web-parallel block, and the standing mappings are used verbatim so the
  reader builds the model once:

  | riode | web |
  | :--- | :--- |
  | `<g>` | `<div>` with the flex vocabulary |
  | `view!` | JSX (a component's render) |
  | `#[component]` | a function component |
  | `use_signal` | `useState` |
  | `Context<T>` + `<Provider>` | React Context + Provider |
  | `*_when` / `if @` | a conditional className / style switch |
  | `<for each key>` | `items.map(...)` + `key` |
  | `visible={false}` | `visibility: hidden` (slot kept) |
  | `layout_presence` removal | unmounting the element |
  | transitions | CSS transitions / framer-motion's `animate` |
  | `on:click` | `onClick` |
  | paint props | CSS (fill/shadow/rounded) |
  | the headless engine | a test renderer |
  | `scrollable` | `overflow: auto` |

- The web term is the hook, not the definition: riode's semantics win, and where they differ
  (margin rank precedence, no cascade, signal identity) the page says so in one sentence. A page
  never teaches React.
