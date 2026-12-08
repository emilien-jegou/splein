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

Pages are `documentation/src/components/sections/*.mdx`; a new page exists only once it is registered
in three places: the `.mdx` file, `documentation/src/content-map.ts` (slug → path), and
`documentation/src/sections.ts` (`SECTIONS` entry plus a `TOPICS` row).

## The third 2026-12-16 pass: is what the page says *reachable*?

The first two passes asked whether the pages name the right things. This one asked whether a reader
could *reach* what they name — a page that teaches `Blur::new(8.0)` is a dead end if no path hands
that type to an app, and no spelling sweep can see it, because the spelling is correct.

The method was to compile the question: 48 types the pages write as `Type::` were put through
`use riode::prelude::*; use riode::paint::*;` and then through qualified guesses. Twelve resolved
nowhere, and ten of those had a real home the pages simply never stated:

| Type | The path a page now names |
| :--- | :--- |
| `Handler` | `riode::input::Handler` |
| `ChildSegment` | `riode::dsl::ChildSegment` |
| `Stagger` | `riode::anim::Stagger` |
| `ReorderState` | `riode::dsl::reorder::ReorderState` |
| `ReorderAutoscroll` | `riode::riode_input::ReorderAutoscroll` |
| `LineHeight`, `LetterSpacing`, `Variations` | `riode::text::…` |
| `FillRule` | `riode::foundation::path::FillRule` |
| `ScrollSnap` | `riode::__elements::scroll::ScrollSnap` (also taught as the `"center"` word it parses) |
| `IncidentKind` | `riode::runtime::incident::IncidentKind` |

Two were not path problems. `Blur` — and by the same measure `Mask` and `Transform` — is a stage
value with no app-facing path at all: `riode::paint` carries `ColorMatrix`, `Fill`, `Stroke`,
`Shadow`, the masks and the shapes, but not these three. `48Effects` taught `composite={Blur::new(8.0)}`
and now teaches `blur=8`, the shorthand that lowers to the same stage; the type itself is queued
below rather than half-fixed. `Extent` is engine surface (`riode_engine_wgpu::Extent`) and the page
already named that path, so it needed nothing.

Also checked and clean in this pass: every `]( /docs/…)` link resolves against the 84 registered
slugs, and every `// error:` comment a page quotes traces to wording that exists in the tree.

## The second 2026-12-16 pass: what the *code* says nobody documented

The first pass read the pages against the macro's rules. This one enumerated the framework's own
surface — every `pub fn use_*`, every grammar macro in the prelude, every property row, every
element tag — and asked which of it no page names. That is the question a page sweep cannot ask,
because a missing page leaves no fingerprint to grep.

What it found, worst first:

- **Axes had no page at all.** `#[axe]`, `#[axes]`, `expose!`, `GroupAxes` and `@=axes` appeared
  nowhere on the site; `@hovered` appeared as an unexplained fragment on six pages. This is the
  largest concept the framework shipped without prose, and it is now a section of `38Components`
  ("Axes: state a child publishes upward") covering declare / publish / consume. Writing it
  corrected me twice, both times against the compiler: there is **no per-argument `#[axe]`** — the
  error says "an axis is declared by its group" — and while a native box declares the engine's axes
  (`<g if @pressed>`), a component declares only its own set through `#[axes]`.
- **21 public hooks** were named on no page, all in the toolkits: `use_counter`, `use_toggle`,
  `use_list`, `use_set`, `use_throttled`, `use_stopwatch`, `use_countdown`, `use_interval_when`,
  `use_idle`, `use_previous`, `use_mounted`, `use_scoped`, `use_cached`, `use_persist`,
  `use_record`, plus the four `*_at` sandbox doors. `43Toolkits` now indexes them in one table.
- **`mask!` and `transform!`** were never written with a bang on any page: `05FillStrokeRadius`
  listed nine grammar macros and stopped at seven. Adding them compiled to two more corrections —
  `filter!`'s vocabulary has no `blur` (`saturate`, `grayscale`, `brightness`, `contrast`, `invert`,
  `hue-rotate`, `none`), and `mask!` takes `box(8)`, not `box 8`.

Still undocumented, and now named rather than implied: **accessibility** (`role=`, `label=`,
`tab-index` exist as props and on no page as a concept), **images** (`<img src>` has no page: the
embed-versus-runtime distinction and its two caps are unstated), **`attach`** (the third entry
point), and the **devtools inspector** (mentioned in passing in four pages, never taught). Each is a
page, not a paragraph, which is why they are queued below rather than written here.

## A paint is nameable, and the fill page says so twice, 2026-12-16

The gate had two halves and both now hold. No `.mdx` fence in the tree names `riode_primitives` (the
hidden crate), and `paint_vocabulary.rs` is green. The second half was the page work: `05FillStrokeRadius`
`## Two ways to write it` now shows one box three ways and names the meeting point — `fill="#336699"`
and `Paint::solid(0x336699)` are one `Paint`, `fill="linear-gradient(…)"` and `Paint::gradient(…)` are
the other — with the import line a reader needs (`riode::paint::props::{fill, stroke}` for the markers,
`riode::paint::Shape` for the shape).

Three facts came out of compiling it rather than reading it. `stroke=` does **not** take a `Stroke`: it
takes the `(width, colour)` pair the grammar lowers to, so the page's rust spelling stays the tuple and a
`Stroke` stays a stage value. `shape=` needs no marker import — a literal there goes through the
framework's own grammar module — while `fill=` and `stroke=` do, because they are primitive-owned. And
`Shape` is deliberately not in the prelude (the six paint *values* are), which is why the import is part
of the example instead of an implicit.

## The canvas is a section on the scroll page, 2026-12-16

`08Scroll.mdx` gained `## A canvas is the same two pieces, on two axes`, between "the window is app
code" and the gesture section — the two mechanisms the tile canvas is built from, not a component. The
fence is `tile_canvas` as `examples/scroll_demo/windowed.rs` writes it: `ScrollTrack::uniform`, a
`ChildSegment::Dynamic` that resolves the marker inside the drain, `ScrollWindow::cells(...).spans(0..rows,
0..cols).origin(pad, pad)`, and a `<col absolute isolate-children>` carrying `scroll-offset-x/y={-pad}`.

The point the section makes twice is that the *same* `pad` appears in three places and each is a
different kind of number: the box's size (`pad + rows × tile`, which the viewport derives `max` from),
the paint translation (so the layout box keeps that size), and the window's origin (so the mounted cells
match the coordinate space the translation draws in). `ScrollWindow::extent`/`height`/`width` are
measured from the origin, which is why the dead space is added back rather than subtracted.

What `canvas_probe` pins is stated as what it prints rather than as a claim: the box, then cell `(0,0)`
parked at `(pad, pad)`, at `(0, 0)` scrolled to `pad`, and back — headless, no GPU, non-zero exit when
they disagree. The pixels are the reader's own check.

## The paint model has a page, 2026-12-16

`69PaintModel.mdx` (slug `paint-model`, Basics group, after `primitives`) is the definition the four
pages were linking to. Its hero is one box with three slots filled — `shadow=`, `fill=`, `stroke=` —
and the ladder is: the five slots in a table with the prop that fills each, the layer's own order, why
the underlay is a separate draw, what forces isolation, and what a stage may read.

Two statements were corrected by reading the code. The underlay is **not** the fill's first stage: the
renderer draws it as its own `GroupPhase::Surface` pass over a `LayerPaint` holding only the shape and
the underlay chain, with its own fusion groups, so it is behind the surface in one accumulation. And a
backdrop read is sized by **every** phase: `sampling_insets` and `Chain::backdrop_sigma` fold all four
chains (plus the mask), which is a fix the engine's own comment records — `composite` alone was a phase
special case that left a surface or underlay pass with no room for its outward taps.

`18Shadows`, `48Effects`, `64Primitives` and `62FrameworkComparison` now link instead of re-describing,
and the page states the one thing a CSS-trained reader gets wrong: slots decide the order, not the
property list, so a `blur=` on a box with a `stroke=` blurs the stroke.

## The stages are not what a backend links, 2026-12-16

`64Primitives` gained `## The stages are not what a backend links`, between the grammar table and the
pipeline diff. It is the one code fence an embedder needs — `group_count`, `compose_group`,
`write_group_uniforms` over `ComposedGroup`, `Fusion`, `GroupPhase` — compiled against
`riode-render-contract` before it was written, and three consequences the page previously left
implicit: the crate a page adds for a stage is not the crate a backend links (`riode-engine-wgpu`'s
ordinary dependencies carry no `riode-primitives`; only its tests do), a pass owns its source so the
contract can name nothing, and replacing the stage library is a dependency change rather than a fork.

The queue put the third-party-stage half of this on `28AppExtension`, which is the wrong page: that
one teaches the `AppExtension` trait, a per-frame runtime hook. A stage is a paint value, and the
stage page now carries both halves — the contract above, `## Writing a pass` below.

## A prop outside the framework owns its grammar, 2026-12-16

`38Components` gained `## A prop can own its grammar`, and it is written against a build rather than
against the kit's doc comment: `riode_grammar!` in one crate, `#[grammar(acme_card::accent)] tint:
Option<Accent>` on a component argument in a second, `<Card tint="coral" />` at the call site, and
`` `accent` has no word `tangerine` — expected one of: `coral`, `teal` `` for a word nobody declared.
The section states the two boundaries a reader needs: a keyword table is what the kit can carry alone
(a grammar with a *shape* needs `riode-grammar` plus a renderer), and the two crates are two crates.

Two app-surface fixes came out of it. `riode::Props` is in the prelude now — `#[derive(Props)]` was
not reachable from `riode` at all, so every page that teaches a record imported
`riode_elements_macros::Props` by name. And the three edges that make the feature narrower than it
looks (same-crate grammar paths, the marker-named record field, the crate-root `X_attr` collision) are
`caveats.md`'s item rather than a page's prose: a page can only teach the shape that compiles.

## Every grammar's run-time door, 2026-12-16

The façade's `grammar` namespace already documented a "run-time twin" per grammar, and every one of
them existed — except `parse_mask`, which lived only in the hidden `__primitives` crate. The mask is
the one grammar whose terms (`MaskBox`, `MaskEllipse`, `MaskBand`) are the primitives' while its type
is core's, so it could neither grow a `FromStr` on `Mask` nor be reached from app surface.
`riode::paint` now re-exports `parse_mask` and `try_parse_mask`, and a probe compiled and asserted
all ten doors: `Paint`, `Stroke`, `OutsetStroke`, `Shadow`, `ColorMatrix`, `Shape::parse`, the two
mask functions, `GridCols::from_str` and `Place::from_str`.

Where each page says so: `05FillStrokeRadius` gained `### The same grammar at run time` (the fence
plus the reason the three door *shapes* differ — a `FromStr` where the type is the crate's own, an
inherent `parse` where a foreign trait could not be implemented, free functions where two crates must
be named); `18Shadows` says `Shadow::from_str` is the theme-file door; `21AutoGrid` says
`cols="repeat(auto-fit, 180)"` and `cols=3` read the same parser, asserted as `Fit { min: 180.0 }` and
`Count(3)`; `64Primitives` states the rule once as a bullet. The gradient-stop fact landed there too:
`0.2 red` and CSS's `red 20%` are both accepted, because a fraction parses as a number and a colour
does not.

## A custom paint is a body and a lane count, 2026-12-16

`64Primitives.mdx` gained `## Writing a pass`, between the paint order and "when a component is not
enough", and `48Effects.mdx` points at it in one sentence.

The section is one `impl Pass` end to end — a `Vignette` whose body is a `&'static str` opening with
`// pass-uniforms: VignetteUniforms`, `param_lanes() = 4` because the composer hands a pass one
`vec4<f32>` per 16 bytes of lanes, `params` writing lane 0 and leaving three at zero, and
`needs = Needs::backdrop(true)` because it reads `(*payload).backdrop`. The second fence is the half
a reader cannot guess: the *name* is a `ViewProps` marker plus `impl_chain_group_prop!(…, surface)`,
and the call site is then `<g vignette=0.4>`. Compiling both, plus that call site, is what the
section was written against — no registry, the pass carries its source.

## A painted arm on a component tag, 2026-12-16

`38Components.mdx` said the reserved-word table and the arm rules, but two of its statements had
drifted from the macro:

- **Two reserved words, not four.** Only `key` and `surface` are taken, and the error names the one
  that took the name; `when` and `attach` are ordinary arguments, and `<g when=…>` does not exist at
  all (`attach=` is a real attribute and takes a `Behavior`). Pinned by a probe: a component declaring
  `Chip(when, attach)` compiles, and one declaring `Surface(surface)` errors with
  "`surface` is reserved — the builder's paint stack".
- **A painted arm on a component tag lands on the root node.** `if @open { fill=0x27272A }` is a
  `PaintArm` on the surface wrapper, so the body neither opts in nor can refuse it — a painted slot is
  a *stage* in a layer, not a value on the props record. An inert arm states nothing, so the box's own
  `fill` survives it: going off restores, it does not freeze.

## A ref is an address, and the panel reads it, 2026-12-16

Two items that were one subject on two pages — the handle's state, and the panel that renders it:

- **`32ElementRef.mdx` — `## An address has state, and that is live`.** The page said geometry is a pull
  and stopped there, which read as "a ref is inert". It also addresses the axes: `handle.axes()` is the
  untyped interface, `handle.axis::<bool>("valid")` a typed read, and `ref=` on a *component* tag names
  the instance, so a parent can ask a child a question the child never prop-drilled. The fence derives
  one box's `fill` from two `Field`s' `valid` axes, compiled in a probe — including the trap that
  `ElementRef` is **not `Copy`**, so a producer takes clones while `bind_ref` keeps the original.
- Two facts the page needed and did not have: an axis read **registers a reader edge** (`Axes::read`
  calls `note_reader` first), which is why this is live while geometry is not; and `disabled=` takes a
  `bool`, not a producer, so a derived condition has to ride a prop that accepts one.
- **`68Devtools.mdx` — `## One declaration, three rows`.** The panel's axes table is the only place a
  declared interface becomes visible, so the page now shows one `#[axes]` struct and the rows it draws,
  with the column that matters: `source` (`Default`, `Published`, `Unbound`). `kind` follows the *name*
  — the engine's five borrow their semantics (`selected` is `Selection`), everything else is
  `Momentary` — which is why a declaration named after an engine axis reports the engine's kind.

## The inspector page, 2026-12-16

`68Devtools.mdx` — four pages said "the inspector shows…" and none said how to open it. Written from
`riode-devtools`' own source, and it turned up more than a page's worth:

- registration is one line (`App::config().extension(Inspector::new())`), the extension starts *enabled*,
  and the chord is `inspector_toggle(key, command)` — F12 or the platform command chord.
- the panel samples the retained tree itself (`sample_boxes(arena, root, viewport)`), so it costs nothing
  unregistered and cannot disagree with the tree.
- the three rows a page can now name exactly: the hover label (`W×H · role · #RRGGBB` or `fill none`,
  flipped inward at an edge, picked back-to-front by `pick_at`), the props line (`(ORDER, name)`, `*` for
  a tie), and the axes panel.
- `InspectedBox` carries `manifest` (`&'static [ComponentArg]`, read off the node — no registry) and
  `axes` (`AxisReport { name, kind, source, flag }`), and the page teaches what each enum means because
  that is the only place it is written down: `AxisSource::Unbound` is how a tool tells "nothing feeds
  this axis" from "the axis is off".

The page is registered in three places and added to the snippet gate's `NOT_COMPILED` list — the facade
does not depend on `riode-devtools` — so its hero is hash-checked rather than compiled, which is the
honest cost of an opt-in crate.

## The accessibility page, 2026-12-16

`67Accessibility.mdx`, registered in the three places, and written against the code rather than the
intent — which changed the page's shape. What the code says:

- The three props are a **plain-data record** (`riode_core::a11y::Accessibility { role, label, tab_index }`)
  on the retained box, and the role vocabulary is eight words that map to AT-SPI names
  (`button` → `"push button"`), with the literal spelling and value form both compiled into the hero.
- `riode_a11y::sample_tree` projects it with absolute rects, `to_atspi` maps it, and `AtspiSocket`
  publishes one `GetItems` walk — **and no crate in the tree depends on `riode-a11y`**, so nothing
  samples and nothing publishes. The page says that outright, because the alternative was a page
  describing a working bridge.
- `disabled`/`selected` are interaction state, not part of the record; `EXPOSED` is `GetItems` alone, so
  relationships are absent rather than empty.

That gap is a `caveats.md` item now — it is a wiring job for whoever owns the engine, not a page.

## The picture page, 2026-12-16

`<img>` had no page and the remote half had no door at all, so both closed in one pass — a page plus two
exports:

- **`riode::image` grew the remote door.** `fetch_image`, `fetch_image_with`, `image::decode_image`,
  `image::ImageLimits` and `image::Fetch` are re-exported beside `load_asset`, so a page can teach the
  caps from an app-facing path instead of `riode_image_assets::…`.
- **`66Images.mdx`** — registered in the three places (the `.mdx`, `content-map.ts`, and a `SECTIONS`
  title plus a `TOPICS` row under *API*). It teaches the two ways to say where the bytes are, and the
  fact the item got wrong is now the page's central correction: a literal `src="a.png"` is read at
  expansion, sized, and **registered with maio under a content id** — the element ends up as
  `load_asset(id, …)`, so the picture is *not* embedded in the binary and a missing file is a warning
  plus a transparent placeholder, not a build error.
- **`src` is a value, not a binding.** `src={move || picture.get()}` does not compile — the prop takes
  an `ImageSource` — so a picture that changes is a changing **branch**: the page shows `use_async` +
  a `match` over `AsyncValue` whose arms are child lists (a `view!` inside an arm is not a child, which
  the compiler said twice before the spelling settled).
- **The caps, verified where the dependencies live.** `ImageLimits { transfer, max_pixels,
  max_dimension }` (8 MiB / 32 MP / 8192 by default) and `Fetch { url, limits, cancel }` were compiled
  in a throwaway test *inside* `riode-image-assets`, because the façade does not depend on
  `riode-toolkit-common` or `-net` and `Cancel` comes from the former. The page names both crates,
  which is the cost of the capped form.

## The three unnameable stages, 2026-12-16

`Blur`, `Mask` and `Transform` were the last stage values with no app-facing path, and the pass kept
tripping over them: a dynamic `transform` could not be written at all, so two examples in the
code-forward pass drove `x` instead and the note said so. It was a four-line export, not a project:

- `crates/core/riode-facade/src/paint.rs` now re-exports `Blur` (from the primitives), `Mask` and
  `Transform` (from core's foundation) beside the rest of the vocabulary.
- `tests/paint_vocabulary.rs` names all three from `riode::paint` alone, so the gate the item asked for
  exists: `Blur::new(8.0)`, a `Mask` value and `Transform::from_scale`, plus the assertion that
  `IDENTITY` is a translation by zero.
- `11Transform.mdx` gained `## A live transform` — `transform={move || Transform::from_scale(s.get(),
  s.get())}`, compiled in a probe. That is the spelling the pass could not write a day earlier.

What the export does **not** buy, because of how the attributes are built: `blur=` takes a number
(`impl IntoProp<f32>`), so the `Blur` type is reachable but not what the attribute consumes; and there
is no `composite=` attribute at all, so a `Blur` value has no call site in a view. The export is
correct and worth having — the type is named by the slot it feeds — but a page should not teach
`composite={Blur::new(8.0)}`, which was the item's own example and is not a spelling that exists.

## The remaining "a page should say so" items, 2026-12-16

Five more, each a paragraph on a page that already existed:

- **`36ControlFlow.mdx` — a switch costs what the prop it writes costs.** `if @hovered { fill=… }`
  repaints; `if @hovered { w=… }` re-measures; the axis names the state and the binding decides its own
  domain. One node with both arms shows it.
- **`09Signals.mdx` — a scalar is a child, not a string.** No scalar converts into a typed `String`
  slot, so a `Prop<String>` argument wants `format!` at the call site. The writing corrected the
  queue's own example: `label={format!("{n}")}` only compiles when `n` is already a plain value; with a
  signal it is `label={count.map(|c| format!("{c}"))}` (or the hole form, `label="{count}"`).
- **`22SelectableText.mdx` + `38Components.mdx` — a run's edit is `on:input`.** The payload is the whole
  content after the edit, the event is written on the run (there is no `text:on-input`), a refusal is
  `max-chars`/`single-line`/`on:key` rather than a veto, and `38Components` notes the one member a box
  does not own.
- **`33DynamicProp.mdx` + `05FillStrokeRadius.mdx` + `40PropReference.mdx` — a live paint.** A
  `Computed<Paint>` goes in bare and a producer must hand over a `Paint` (`Paint::from(color)`); the
  reference row says as much instead of "colour string/`Color`/gradient".
- **`libs/util.mdx` — the rest of the family.** Twelve hooks with signatures in one table, plus a fence
  using five of them, and the two shapes that surprise a reader: `use_previous` is a build-time fact
  (`Option<T>`, not a signal) and `use_interval_when` is a condition plus a period. The `_at` trio went
  to `libs/desktop.mdx` (two doors) and `libs/display.mdx` (one).

## The flow arm and the behavior door, 2026-12-16

Two more queued items, on two pages, plus one item that turned out to need nothing:

- **`02Group.mdx` — an axis can switch.** The conditional-axis paragraph already said a `<g>` may state
  an axis under `if`; it now says a container may *switch* its own, with
  `<col gap=8 if @hovered { row gap=40 }>` as the example, both refusals quoted verbatim from the
  compiler (`<col row>` and `<g gap=8>`), and write order named as precedence. The same paragraph was
  also teaching `col_when`/`row_when` as builder methods — names that exist nowhere in the tree — so
  that sentence went.
- **`01ViewMacro.mdx` — three doors.** Props, children, and a **behavior**: `attach=drag` with
  `DragSpec::default().axis(…).bounds(…).bind()`, and `g::build().attach(drag)` for the builder form.
  The writing turned up something a reader would otherwise hit: `DragValue` is not `Clone`, so the
  component reads `drag.value` into a local *before* the behavior moves into the tag.
- **The viewport item needed no edit.** `08Scroll.mdx` already reads `w="fill" h="fill"`, and a `grep`
  over the site finds no `width=`/`height=` on a `ScrollView` and no `ScrollViewProps::builder()`
  anywhere — the queue item was written against a page that had already been fixed.

## The component page, 2026-12-16

Five queued items pointed at `38Components.mdx`, and the page had already grown the axes section they
refer to, so they were written in one pass — each fence compiled in a throwaway probe:

- **`### State a fallback`** — `#[axe(default = false)]` beside a field without one, the precedence
  (*source, then a write, then the default*), and the refusal an axis with neither gives. Two mechanics
  the queue did not have: the default is a **field** attribute, not an argument one, and the `#[axes]`
  struct must be `pub` when the component is — the generated props type names it, which is a real
  compiler error a reader would otherwise meet alone.
- **`## A live argument is Prop<T>, and everything else is a snapshot`** — the two signatures side by
  side, the fact that the call site looks identical either way, and the `Option<Prop<T>>` refusal.
- **The forwarding `Chip`** — `on:click={state.on_click}` does not compile (a closure trait cannot be
  implemented for a handler, and the blanket conversion collides with the identity impl), so forwarding
  is calling `handler.invoke(info)`, which answers `Propagation`: "nobody listened" is `Bubble`.
- **`absolute` takes an arm** on a component tag, with `bind_ref` as the one name that refuses it,
  because a handle is an identity rather than a value.

Two adjacent pages were wrong and got fixed in the same pass:

- **`64Primitives.mdx` was teaching a deleted spelling** — "the slot prop (`surface={[…]}`) sets the
  base chain" survived the slot deletion, and the page now shows the `{..paint}` bundle rule instead
  (`paint: GroupMarkerProps` on the component, `{..paint}` on its box).
- **`40PropReference.mdx` listed `composite` as a paint prop**, which no attribute reaches — the row is
  `blur` now, and the table says out loud what the snippet harness hides: every name in it is an
  **imported marker** (`use riode::paint::props::{fill, rounded, blur, …}`), with `transform=` named as
  the one built-in on that row. That asymmetry was found by writing the `use` line and having the
  compiler refuse `transform` in it.

`09Signals.mdx` also gained the `Prop::when` spelling, since the queue's item pointed there: the three
ways a prop gets a live value, in the order to reach for them.

## The text page, 2026-12-16

`03Text.mdx` was carrying five queued items at once — the typography bindings, the two colour spellings,
the run's blend, the scalar child, and the `IntoText` content slot — so they were written in one pass
rather than five. Three sections came out of it, every fence compiled in a throwaway probe:

- **`## Every value is a binding`** — `text:fs={size}` on a container and `fs={size}` on a run, a derived
  `fs={move || size.get() * 0.6}`, and one arm. Writing it turned up two facts the queue did not have:
  a `Signal<T>` satisfies a prop's bound **only when `T` is that prop's type** (`fs` is `f32`, so a
  `Signal<i32>` is a type error, which is the good outcome), and an arm is an **attribute of the node**,
  never a child — putting `if @hovered { text:fs=30 }` in the child list is a parse error, and the page
  now says so instead of letting it be discovered.
- **`## One lane, two spellings`** — this one contradicted the file. The older item proposed "the plain
  attribute is a setter, the `text:` one is the property `if` accepts"; the newer item says both write
  one deferred entry. The code settles it: `TextElement::color(impl IntoProp<Color>)` sets
  `text_color`, the very marker the `text:` spelling lowers to. So the section says one lane, and the
  consequence the newer item asked for: `TextElement` has no `color` field, ask `resolved_config()`.
- **`## A run can have a layer`** — `blend="multiply"`, `blend={mode}`, `text:blend={mode}`, and the three
  properties: `normal` asks for no layer, the producer re-reads, and the layer is the run's own.

Two smaller things came out of the same reading:

- **`use_signal` takes a value, not a closure.** `use_signal(|| Vec::new())` is a `Signal<closure>`, and it
  fails far from the call site as a type error on whatever the signal was handed to. Nothing on the site
  made the mistake, but nothing warned against it either; `09Signals.mdx` warns now.
- **Four heroes wrote `.get().to_string()` for no reason** — `{volume}`, `{n}`, `{power.percentage()}` and
  `{scratch.borrow().len()}` are all displayable children as they stand, so the `to_string()` went
  (`store`, `query`, `common`, `libs-index`). The one place it stays is a **borrowed** `&str` out of a
  struct: a child must be `'static`, so `{entry.name().to_string()}` is the spelling, and `03Text.mdx`
  says which of the two a reader has.

## The toolkit pages, 2026-12-16

The same pass over `documentation/src/components/sections/libs/`. These pages were not prose-only —
each one had a headline example — but four had **no second fence**, so the page made its claim in
paragraphs after the hero and never showed the call it was arguing for:

- **`polkit`** — the dialog end to end: `response_required()` as the gate, the request's own message,
  and `submit`/`cancel` answering the *current* prompt. Three properties a reader cannot guess from the
  hero: the prompt is empty when nothing asks, the answers have no prompt id, and the four
  `is_*`/`failed` signals are what make a dialog survive a failed attempt.
- **`display`** — reading and writing the same fraction (`level()` out, `set_brightness` in), and the
  fact that the setter does **not** echo: the signal moves when the poll answers, so a bar drawn
  optimistically would lie.
- **`desktop`** — an entry as a launcher row needs it: name, `argv(&[])` expanded, and the icon *name*
  resolved through the theme, which is the step the hero skipped.
- **`auth`** — the greeter path, which the page described but never showed: `auth_greetd` on a backend
  thread, `answers` asked once per prompt with `secret: bool`, `None` to cancel.

Five more had a section that promised code and showed none, or a fence that repeated the hero:

- **`tray`** — its body fence was the hero verbatim. Replaced with a bar's worth: the icon, the
  `TrayStatus::Passive` skip, and `activate(x, y)` carrying the click's window coordinates (a bar that
  always sends `(0, 0)` gets its item menus in the screen's corner).
- **`media`** — per-player transport: `metadata()` as one `Computed` over `TrackMeta`, the `toggle`/
  `next`/`previous` verbs, and the `can_*` guards that let a button be omitted rather than shown dead.
- **`monitor`** — three gauges: why `cpu_usage()` is an `Option`, `mem_usage_fraction(&monitor,
  runtime)` as a supplied derivation, and `load()` as one `(1, 5, 15)` tuple.
- **`notifications`** — the hero collected hand-built `view!`s into a `Vec`; it is a `<for>` now.
- **`util`** — a paragraph was split in half by its own `## The degrade rule` heading.

**Two pages carried code that does not compile**, which is the finding worth keeping: `auth`'s hero
and `util`'s example both wrote `use_signal(String::new)` without the call parentheses, so `T` was
inferred as the *function item* `fn() -> String` and `set(...)` could not take a `String`. Neither
could be caught, and for two different reasons that together cover the whole surface: `auth.mdx` is on
`scripts/doc-snippets.py`'s `NOT_COMPILED` list (six of the toolkit pages are, for build cost), and
`util.mdx`'s fence is in the page *body* — the gate compiles the `export const code` hero only, so a
body fence is unverified on every page, toolkit or not. The seven fences this pass added or rewrote are all
body fences; their DSL shapes were compiled by hand in a throwaway probe, which is discipline, not a
gate — and the toolkit calls in them were read out of the crates, not compiled.

## The code-forward pass, 2026-12-16

The site explained the API more often than it showed it: eight pages had **no code in their body at
all** — 21 AutoGrid, 24 Overlay, 06 Anchors, 17 FrameClock, 25 Context, 50 Performance, 39 Gotchas,
40 Prop Reference — and five more had a single fence for forty-odd lines of prose. A reader who
scans for the example had nothing to scan.

Eleven pages now lead with one, and every one of them was compiled before it was written down
(concatenated into a throwaway probe and checked against the real macro):

- **06 Anchors** — one box carrying a corner badge, a centre bias, and a window anchor, so the
  three anchoring modes are visible in one screen.
- **17 FrameClock** — a clock-driven box, plus the wall-clock line a timeout needs.
- **21 AutoGrid** — a fixed three-column row and an `auto-fit` row, with the keyed `<for>` inside it.
- **24 Overlay** — a badge over a card and a window-anchored toast, which is the pair the page is
  about.
- **25 Context** — a provider, a read bound into a prop, a nearer provider that wins, and `get_or`.
- **39 Gotchas** — the "my children sit side by side" trap, side by side with the fix.
- **40 Prop Reference** — one `<g>` with every slot stated, as the page's own example.
- **50 Performance** — the layout-versus-paint pair, so the advice has a diff to look at.
- **11 Transform**, **20 TextWrap**, **34 Visible** — the vocabulary each page names, in one fence.

Two of these were corrected by the compiler rather than by taste, which is the argument for
compiling them: `<for each={…}>` is not the spelling (it is `<for item in items key={…}>`), and a
dynamic transform cannot be written at all right now — the prop takes a `Transform`, `Transform` has
no app-facing path, and so the FrameClock and Performance examples drive `x` instead, which is
paint-only and exists on every box. The unnameable stage values are already queued above; this pass
made their cost concrete.

No page on the site is prose-only any more, and the six that were left with a single short fence were
given one that *is* the page's claim: `07Alignment` a toolbar with a nested cluster, `15PressFeedback`
a press as three values in one frame (`y=1`, which is paint, so nothing reflows), `62FrameworkComparison`
the counter whose write reaches exactly two places, `30HotReload` the signal that survives the swap, and
`23VectorGraphic` one `d` at three sizes. All five compiled, and two of them only compiled after a
correction: a closure is not a child (`{count.map(|n| format!(…))}`, not `{move || …}`), and a `<vec>`'s
`fill` takes a `Color`, so it cannot be handed a signal at all — that is `caveats.md`'s item now.
`64Primitives` was the last one and got the pipeline as a diff — the same box gaining `shape`,
`stroke`, `shadow`, `mask` one line at a time, so the stage order is read off the code instead of a
sentence; it also taught that `mask=` is an imported marker.

## The 2026-12-16 pass, in one paragraph

Every page was swept against the macro's own rules rather than against memory: the retire table in
`macro-support/src/schema/mod.rs` (`width`→`w`, `align`→`place`, `text_shadow`→`glyph-shadow`, …) and
the flow rule (spacing, distribution and wrapping belong to `<col>`/`<row>`, and `<g>` refuses them).
What that found and fixed: 12 spellings of the hidden implementation crate (`riode_primitives::…`) on
ten pages, all now `riode::paint::…`; two snake_case text props; `27LightEnvironment`'s headline
example, which taught the by-hand offset under a type an app could not name and now declares `LIGHT`
once; `<group>`/`<image>` stated as spellings of `<g>`/`<img>`; and the two props named on no page at
all — `isolate-children` and `layout-id`. The prop reference regained its missing rows: the stacking
and motion props (`blend`, `layer`/`is-overlay`, `isolate-children`, `layout-id`, `layout-presence`)
and nine text rows (`blend`, `single-line`, `max-lines`, `max-chars`, `overflow`, `selection-fill`,
`caret-fill`, `caret-theme`, `inline`), every one of them compiled before it was written down —
`caret-theme` takes a `CaretTheme` value and `layout-presence` takes `present`/`absent`/`placeholder`,
both of which the first draft got wrong. The snippet gate regenerated: 65 pages, 52 compiled, 0 stale.

What the sweep did *not* settle, and why: the `text:` namespace mirrors only 21 rows on containers
while the leaf spells the rest, and no page says so (queued below); `<if>` still exists as a tag with
`presence=`, so the pages that use it are correct rather than stale; and the two whole pages that are
missing (the paint model, the editable run) are page-writing, not drift.

## What the 2026-12-15 pass established

The site had never been checked against the tree as a whole. Every page was written from the code by
hand, then the code moved: a prop was renamed, a tag arrived, a type went crate-private, a page kept
teaching the old spelling and the site kept building, because MDX is prose to a compiler.

`scripts/doc-snippets.py` closes that. It reads each page's opening example — the `export const code`
template the page hands its `<SectionShell>`, which is the page's promise to a reader — and writes it
into `documentation/snippets/`, compiled by
`crates/core/riode-facade/tests/documentation_page_snippets.rs`. Sixty-five pages carry an example:
**fifty-two compile**, thirteen are hash-only (below), and the compiled copy cannot drift from the
page because each page's template hash is recomputed from the `.mdx` on every run.

What the first run found, and what it says about how the site fails:

- **A page taught a component that does not exist.** `08Scroll` showed `<VirtualList len=100_000>`;
  there is no `VirtualList` anywhere in this repository, and the page's own next section says
  windowing is app code. The same page named `use_scroll_info`, which is `pub(crate)`.
- **A spelling moved and the page kept the old one.** `<g align="center">` after `align` became
  `place`; `<g scrollable>` after the viewport became a tag; `on:reorder` after the API became
  `ReorderState::on_reorder`; `format_relative`/`format_number` after they became methods on `I18n`;
  `use_scroll_info(offset, max)` after it became `offset.scroll_info(max)`.
- **Two DSL rules the pages wrote against.** A component argument cannot be `impl Trait` (it is a
  props field — the callback prop is `Handler<T>`); `@name` is an exposed *attribute* on an element,
  not a component parameter.
- **Values a page assumed and never declared.** `runtime`, `root`, `cx`, `open`, `do_thing`, `log`,
  `Row`, `Theme`, `QueryStatus`, `HookResult`, `Rc`, `Locator` — the hero of a page has to stand on
  its own, and about twenty did not.
- **Structural rules nobody applied.** A `view!` body takes exactly one root and a `if`/`match`/`for`
  node is not a layout root: sixteen pages opened with several roots or with a control node.
- **Options that reached a text run.** `<text>{…get().map(…)}</text>` is a `String` prop, so an
  `Option<String>` hole does not compile. Five pages, and `libs/` four more.

Two lessons are decisions now, and they are the "Decisions that bind" bullets at the bottom: an
example must be *self-contained* (declare the helper, or use the real door), and a fragment may be a
fragment but an opening example may not.

## Queued from features

- [ ] 🧭 **A call-site arm writes a prop, a painted slot, or the box's own size** (behaviour change,
  2026-12-16) — `if @axis { … }` on a component tag now has three outcomes, and pages must say which: a
  prop the component declares is set (`__when_<prop>`), a painted slot rides the bag to the box
  (`fill`, `stroke`, `shadow`, … and no longer needs the marker import), and `w`/`h` become a *gate*
  the box applies to its own layout — the arm speaks while it holds and says nothing when it does not,
  so the body's own `w` comes back. Every other geometry name (`m`, `absolute`, `x`, …) is still
  refused by name.
  - Why: the old behaviour was one outcome for all three — a bag nothing reads for the first, and
    `cannot find type w` for the third. Now the third is a real spelling with a rule of its own ("an
    inert arm states nothing"), which is the sentence a page has to teach, because the alternative a
    reader assumes — "the else branch wins" — is exactly what would silently override the body.
  - Where: `38Components.mdx` (where a component's props are introduced) and the axes pages.
  - Gate: the page shows all three, says the size arm is a per-frame gate rather than a value, and the
    still-refused names show the message they actually print.
  - Fourth (2026-12-16): the component tag's own table is one rule now — `w`/`h` (a gate the box applies
    to its layout), `m`/`mx`/`my`/`mt`/`mb`/`ml`/`mr` (parts of one live `Prop<Margin>`, so
    `if @open { m=16 }` merges over the body's `m` and `if @open { mt=20 }` beside it wins on top), and
    `x`/`y`/`z` (the pose the box already re-resolves). `absolute` and `bind_ref` still refuse with "is
    not a value the component's box can hold while a condition holds", which is the sentence the page
    quotes for the two names that remain.

- [ ] 🧭 **A spacing prop is one field written in parts, and the pages teach a setter per name**
  (landed 2026-12-16) — `p=8 px=4` is one `Prop<Padding>` the parts merge into, so a part may be a
  signal (`px={gutter}`) and the parts keep `Padding`'s precedence (the more specific declaration wins,
  an equal one by write order). An arm on a part is the plain setter under a gate, and an arm that is
  *off* states nothing: `p=4 if @pressed { p=16 }` reads 4 when the arm is off, not zero.
  - Why: the reference lists `p`/`px`/`pt`/… as independent setters, which reads as "last wins" and as
    "static only"; both are wrong, and a reader who believed either would write a padding that
    silently collapses.
  - Where: the spacing reference and `01ViewMacro.mdx` (where attributes as values are introduced).
  - Gate: the page says parts merge with precedence rather than overriding, shows a live part, and
    shows the arm reading the base when it is off.
  - Also: `p` takes a whole `Padding` (so `p="10 20"` and `p={Padding::symmetric(…) }` both read) and a
    side takes a number — the page should not imply `p={4}` and `px={4}` are interchangeable. Margin is
    the same story one word over (`m`/`mx`/…), so the reference should present the two families
    together rather than as fourteen independent setters.
  - Second half (2026-12-16): `overscroll`, `is_overlay` and `isolate_children` are live now too — they
    take a value *or* a producer (`overscroll={producer}`), which the reference lists as plain values.
    The rule a page can state in one line: a part merges, a value composes, and an arm that is off
    leaves whatever the box already said.
  - Scroll half (2026-12-16): `scrollable` takes an arm, and what being a viewport *implies* — it clips,
    it scrolls, it gets a rubber band — is one rule rather than three writes, so the page says it once:
    `axis=` makes the box a viewport and implies the rest; an arm may withdraw the hint but not the clip.
    `scroll` (the axis itself) is a *node kind*, not a value: an arm there is refused, and the page says
    why — a viewport is registered at build, so a conditional one would be a lie.
  - Clip half (2026-12-16): `clip`, `clip-x` and `clip-y` compose an arm, and the reference must say the
    precedence is *write order* — `clip=true clip-x=false` cuts the vertical axis only, and an inert arm
    states nothing about its axis rather than `false`. A page that lists the three as independent
    setters leaves a reader to guess, which is the one thing this trio cannot afford.
  - Placement half (2026-12-16): `position`, `absolute`, `anchor` and `aspect_ratio` compose an arm too,
    and `anchor` implies `absolute` — the fold states that once, so `if @pinned { anchor=Center }` places
    the box and takes it out of the flow without a second `absolute` in the arm. A page says the rule
    beside the reference's `position` row rather than leaving it to be discovered.
  - Flow half (2026-12-16): `col`, `row`, `justify`, `items`, `place`, `gap`, `gap_x`, `gap_y` and
    `flow_wrap` compose an arm too, so `if @pressed { gap=16 }` on a `<col>` states the spacing while the
    arm holds and gives the tag's own `gap` back when it does not, and `justify`/`items`/`place` take a
    live value (`justify={space}`) where the reference lists enumerated words only. A page states the
    rule once: a flow field is a value, so an arm replaces it and an inert arm restores it.
  - Third half (2026-12-16): the geometry values join them — `w`, `h`, `z`, `transform`, `visible`,
    `scroll_offset_x`, `scroll_offset_y` all read a base *and* accept an arm, so `w=100 if @wide { w=320 }`
    needs no `_when` spelling and the reference's "arms" column is one rule for every value now, not a
    short list. A page can stop saying "these three take an arm"; it says a value composes.
  - **A composed arm reads the base written before it, in write order.** `w=100 if @wide { w=320 }` is
    "320 while wide, else 100", but `if @wide { w=320 } w=100` ends at 100 — the plain write *after*
    the arm replaces the composed prop rather than becoming its fallback. This is the one place a
    reader can be surprised, so the page puts the base first in every example and says why.

- [ ] 🧭 **A view that never settles reports one row, and no page says the engine has a budget**
  (behaviour change, 2026-12-16) — an axis that drives a prop whose evaluation writes it back (through
  layout, the pointer, or the prop itself) used to spin the frame in silence. Both drains now stop at
  their budget and file one `unstable` incident naming the stuck nodes, with repeats as a count.
  - Why: "the window is at 100% CPU and the UI shivers" is the shape of this bug, and the page that
    teaches `<Comp if @disabled { … } />` is exactly where a reader can write it.
  - Where: the axes pages (a "what a loop looks like" note) and the incident/overlay page.
  - Gate: the page shows the cycle, says the frame is bounded, and shows how the report reads.

## Found by the 2026-12-15 audit

These are holes the pass could not close from the documentation side: each one needs a decision or a
line of code before a page can tell the truth.

- [ ] 🧱 **Thirteen pages are hash-only, and three of them had real defects** — the compile gate covers
  fifty-two of the sixty-five pages with an example. The rest name a crate `riode` does not depend on
  (`00Setup` instantiates the wgpu backend and the app's own `my_app_ui`; `43`–`47`, `65`,
  `libs-index` and five `libs/` pages run on toolkits). They keep the drift hash but nothing type-checks
  them, and the audit found three broken examples there by hand: `libs/auth` mapped an
  `Option<String>` into a text run, `libs/polkit` read the private `Polkit::flow` field, `libs/tray`
  rendered a `Vec<String>` as a child.
  - Why: the pages the gate cannot see are exactly the ones that drifted, and `riode` dev-depending on
    eight toolkits and a rasterizer to compile them would charge every `cargo test -p riode` their
    build.
  - Where: a `documentation/snippets` crate (not a workspace member by default) that depends on the
    toolkits and compiles the same generated files, run where the developer asks for it.
  - Gate: the thirteen pages move from hash-only to compiled, and the script's `NOT_COMPILED` table
    is empty.

- [ ] 🧭 **The editable text run** (plan page C4) — `editable` on a text run: the basic form, caret
  appearance via `text:caret_fill` / `text:caret_theme`
  (`riode-elements/src/group/text_props.rs`, `CaretTheme`/`CaretBlink` in `text/caret.rs`), then the
  gotchas.
  - Why: it is the one authoring surface with no page. `22SelectableText.mdx` ends on "if the run
    should take input, skip `selectable` and write `editable`" — and there is nowhere to link.
  - Where: new section beside `22SelectableText.mdx` + `content-map.ts` + `sections.ts`.
  - Gate: the page's first code block compiles (it joins the snippet gate), and `22SelectableText.mdx`
    links to it where it currently points nowhere.
  - Needs: the change handler and IME landed (`text:on_input` → `TextInput`, composition applied by
    `compose` in `text/leaf.rs`, already shown on `38Components.mdx` through the `riode-widgets`
    `Input`/`TextArea` fields). No `placeholder` spelling exists — the page names it as absent rather
    than promised.

## Depth passes

- [ ] 🧭 **The gate compiles the hero and nothing else, and six pages compile nothing at all**
  (2026-12-16) — `scripts/doc-snippets.py` extracts `export const code` and ignores every other fence, so
  the body of a page has no arbiter; separately, its `NOT_COMPILED` list holds thirteen pages whose
  example names a crate the façade does not depend on (six of them `libs/*`, plus `00Setup` and the six
  `4x`/`65` toolkit pages). Two pages were wrong when this pass read them —
  `use_signal(String::new)`, the function item rather than a value, in `auth`'s hero (not compiled) and
  `util`'s body fence (never compiled) — which is one instance of each half of the hole. Everything the
  code-forward pass added was compiled by hand in a throwaway probe; that is discipline, and it should
  be the gate. The cheap candidates: have the generator pull *every* fenced `rust` block into a
  `#[doc = include_str!]`-style probe file per page, and give the toolkit examples one workspace crate
  that owns those eight dependencies (a `dev`-only member, so the façade never pays for them).
  - Gate: an edit that breaks any fence on any page fails a command the repo runs, the `NOT_COMPILED`
    list shrinks to `00Setup`'s backend instantiation, and the two examples that drifted are pinned.

## Reference integrity

    without an edit, and the twenty `text:` rows and the three group props are present.

## Decisions that bind

- **An example is checked by building it.** `scripts/doc-snippets.py` generates
  `documentation/snippets/` and the test that compiles it; the page's own template is hashed into that
  test, so a page that changes without the script being re-run fails the build with the page's name.
  Edit the page, run the script, fix what stops compiling. A page whose example needs a crate the
  façade does not depend on is hash-only, and its reason is in the script's table — never silently
  dropped.
- **An opening example is self-contained.** It may be a fragment further down, but the first example a
  reader copies declares its own helper, names every type it uses (an import line is part of the
  example), and pays for its own values. "The page explains it two sections later" is a defect.
- **A page never teaches a spelling a compile would refuse.** The bare `view!` rules apply: one root
  per body, no control node as a root, a child that is a `String` prop takes `&str`/`String`, an
  `Option` is unwrapped at the call site.
- Page structure, every page: one complete runnable example first (no preamble longer than a
  sentence), then the ladder (basic → shorthand → escape hatches → gotchas, one sentence of prose per
  rung), then only the edge notes a user will hit. A page never teaches a second feature; it links.
- One concept, one page: the conditional prop spellings are documented once (prop reference); B/C/D
  pages link rather than repeat. A page carries **one** `## In React terms` section — the audit found
  two pages with the section twice, which is the shape a bad merge takes.
- Current grammar only: `view!` with lowercase tags, every example compiling against `crates/core` as
  it exists. A stale example is worse than a missing page.
- A feature without a page is a documentation bug — which is why the two missing pages are tasks and
  not ideas.
- **A feature file carries no site item.** Its page work is queued here, in *Queued from features*,
  with the feature's name in the item; the feature file keeps its code and its gate.
- Every **section** page carries the web-parallel block, and the standing mappings are used verbatim
  so the reader builds the model once. Three groups are exempt, and the exemption is the decision:
  `61ComingFromReact.mdx` *is* the mapping; `libs-index.mdx` is a directory page; and the twelve
  `libs/*` pages have no React counterpart to map to — a toolkit crate answers to an npm package or an
  OS API, so an "In React terms" table there would be a list of non sequiturs. A lib page that later
  grows a real parallel adds its own block; the exemption is per page, not a licence to skip one that
  fits.
- The standing mappings:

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
  | `<scroll axis=…>` | `overflow: auto` |

- The web term is the hook, not the definition: riode's semantics win, and where they differ
  (margin rank precedence, no cascade, signal identity) the page says so in one sentence. A page never
  teaches React.
