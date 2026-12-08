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

- [ ] 🧱 **Three paint stage values have no app-facing path** — `Blur`, `Mask` and `Transform` are
  stages a `composite`/`filter`/`transform` slot takes, and `riode::paint` exports neither: an app
  can write `blur=8` (the attribute) and `ColorMatrix::saturate(…)` (exported), but not the three
  stage types. Same shape as `PathStroke`, which was the last row of this kind and landed 2026-12-16.
  - Why: a page that shows `composite={Blur::new(8.0)}` is showing code no reader can compile, and
    the only alternative it has today is `riode::__primitives::…`, which is the macros' hidden crate.
  - Where: `crates/core/riode-facade/src/paint.rs`, `riode-primitives/src/primitives/{blur,mask}/`,
    `riode-core/src/foundation/transform.rs`.
  - Gate: `paint_vocabulary.rs` names all three from `riode::paint`, and `48Effects`/`40PropReference`
    can show the builder form again beside the attribute.

- [ ] 🧭 **Accessibility has props and no page** — `role`, `label`, `tab-index`, `selected` and
  `disabled` are in the reference table and taught nowhere as a concept: no page says what a role
  does, how a focus order is decided, or what a screen reader receives. `49Focus` covers focus
  behaviour and stops there.
  - Why: it is the one surface where getting it wrong is invisible to the developer and not to the
    user.
  - Where: a page beside `49Focus.mdx`, plus the `a11y.rs` prop surface in `riode-elements`.
  - Gate: the page's example compiles and names what the engine actually forwards.
- [ ] 🧭 **`<img>` has no page** — the element exists (embed at compile time vs a runtime source, and
  two caps) and appears only as a fragment inside other pages. Queued from the closed
  `paint-assets` work and still true after this pass.
  - Gate: a page whose opening example compiles, naming both spellings the same way the light page
    names its declaration.
- [ ] 🧭 **The devtools inspector is mentioned, never taught** — four pages say "the inspector
  shows…" without a page that opens it, says what a tree row reports, or how axes appear there.
  - Gate: a page whose commands run as written.
- [ ] 🧭 **`attach` is the third entry point, and no page names it** — already queued below for the
  behaviour trait; kept here so the audit's finding and the page work stay one item.

- [ ] 🧭 **The tile canvas landed and has no page** (queued from `scroll.md`, 2026-12-16) — a
  two-axis grid whose coordinates may be negative exists in `examples/scroll_demo/windowed.rs`
  (`TileCanvas`) and no page teaches it, which is how a reader concludes a canvas needs a component
  the framework deliberately does not ship. The lesson is the two mechanisms it is built from: the
  content is translated with the `scroll_offset_x`/`scroll_offset_y` paint props (so the layout box
  keeps the size the viewport derives `max` from), and the *window* reads the same offset through
  `ScrollWindow::origin(dx, dy)`, because a window computed from `visible` alone windows the wrong
  cells by the canvas's own origin.
  - Gate: a page section showing the canvas builder and stating what `canvas_probe` pins headlessly
    — box `pad + rows × tile`, cell `(0,0)` `pad` px inside the box at offset zero, at the box's
    corner when scrolled to `pad`, back after returning — and that the pixels themselves are the
    reader's own check.

- [ ] 🧭 **A vector's stroke is writable in a view, and its page lost the row** (fixed 2026-12-16;
  **`23VectorGraphic.mdx` restored in the working tree** — the row says one value, `stroke="2 #ff0000"` /
  `stroke={(2.0, color)}`, with the dash pattern named as the builder-only part because it is not one
  value. Both view spellings compiled in a probe) —
  `VectorElement::stroke` took `(width, colour)` and an attribute lowers to one value, so a stroke
  existed in builder code and nowhere a view could reach it; the page's row was deleted rather than
  taught. A stroke is one value now — `stroke="2 #ff0000"` in a view, `(2.0, color)` or
  `PathStroke::new(…)` in code, all one `From` — and `vector_stroke_probe.rs` compiles the view form
  and reads the stroke back out of the scene.
  - Gate: `23VectorGraphic.mdx` restores the `stroke=` row and the attribute is in the compile gate.

- [ ] 🧭 **A run can blend, and no page says a run has a layer at all** (from `caveats.md`, fixed
  2026-12-16; **written into `03Text.mdx` in the working tree 2026-12-16** — `## A run can have a layer`,
  with `blend="multiply"`, `blend={mode}` on a `Signal<BlendMode>` and `text:blend={mode}` on a `<g>`,
  all three compiled in a probe) — `<text blend="multiply">` and the container's `text:blend=` were accepted and inert;
  both now make the run paint into a layer of its own that lands with that mode, which is the same rule
  `<g blend>` states one node up. Three sentences the `<text>` page is missing:
  - a run's typography is glyph attributes, but `blend` is not: it decides how the run's *layer*
    composites, so it needs one — `normal` is the identity and asks for none;
  - it takes a producer like every other member, so `blend={mode}` follows the signal without a rebuild;
  - it is the run's own layer, not its parent's: blending a run never blends the box around it.
  - Gate: the `<text>` page shows `blend="multiply"` and `blend={mode}`, and both fences compile.

- [ ] 🧭 **A `ref` handle carries an instance's state, and the ref page never says it** (from
  `axes.md`, landed 2026-12-16) — the page teaches `bind_ref` as geometry and events. It now also
  addresses the instance's axes: `handle.axes()` is the interface and `handle.axis::<T>("valid")` is a
  typed read, both usable the moment the body holding the handle runs and live once the element binds.
  Two things to write down:
  - a ref is an *address*: a prop can be derived from two children's axes with no signal at the caller,
    and the derivation follows them (a write fans out to every node whose props read that store);
  - `expose!(hovered = row.axis::<bool>("hovered"))` is legal, which is how one declared interface
    mixes a signal the body owns, a bit the engine writes, and another instance's axis.
  - Gate: the ref page shows one `ref` on a component tag and a sibling prop derived from two
    handles, and the fence compiles.

- [ ] 🧭 **The inspector can name a component's axes, and no page says so** (from `axes.md`, landed
  2026-12-16) — `Axes::report()` gives each declared name its kind, its source (`Published`,
  `Written`, `Default`, `Unbound`) and the live flag, and the inspector hangs it on
  `InspectedBox::axes` beside the argument manifest. The devtools page should show what the panel
  says about state, and one sentence should explain the distinction that matters: an axis that
  nothing feeds reads `false` exactly like one that is off, and `Unbound` is how a tool tells them
  apart.
  - Gate: the devtools page shows one `#[axes]` declaration and the report rows a panel draws for it.

- [ ] 🧭 **A painted attribute under `if` on a component tag lands on its root, and `<g when=…>` is
  gone** (from `axes.md`, landed 2026-12-16) — `if @open { fill=0x27272A }` written on a component tag
  is a `PaintArm` on the surface wrapper: it paints the component's own root node, over whatever the
  body stated, and the body no longer opts in (the reserved `when={props_when}` line and the implicit
  `props_when` argument are deleted). Two sentences for the page that teaches conditional attributes:
  - a painted slot is a *stage* in a layer, not a value on the props record, so its arm is delivered
    to the root node rather than resolved by the body like a declared prop;
  - an inert arm states nothing, so the box's own `fill` survives it — going off restores, it does not
    freeze.
  - Gate: the page's example writes one painted arm on a component tag and its fence compiles.

- [ ] 🧭 **Every typography attribute is a binding, and a page still teaches them as constants** (from
  `clunky.md`, landed 2026-12-16; **written into `03Text.mdx` in the working tree 2026-12-16** — `##
  Every value is a binding`: `text:fs={size}` on a container, `fs={size}` on a run, a derived
  `fs={move || size.get() * 0.6}`, and one arm `if @hovered { text:fs=30 }` with the restores-not-freezes
  rule. Two facts the writing turned up: a `Signal<T>` satisfies the bound **only when `T` is the prop's
  own type** (`fs={size}` needs `Signal<f32>`, a `Signal<i32>` is a type error), and an arm is an
  *attribute* of the node, never a child — `if @hovered { text:fs=30 }` inside the child list is a parse
  error, which the page now says outright) — `fs`, `fw`, `lh`, `ls`, `align`, `wrap`, `overflow`, `decoration`,
  `max-lines`, `variations`, `features`, `font-family`, `split`, `mask`, `max-chars`, `italic`,
  `selectable`, `editable`, `single-line`, `inline` now take a producer exactly as `color` does, so
  `<text fs={size}>` re-shapes the run and `<g text:fs={size}>` re-shapes the runs it owns. There is no
  second, still-valued spelling to warn about — that is the point — but two sentences are missing from
  the `<text>` page:
  - a run's attributes are *values*, and a value that comes from a signal re-shapes (size, weight,
    tracking) or re-paints (ink, shadow) without a rebuild;
  - a condition on one is written on the container, `if @hovered { text:fs=30 }`, because a run holds no
    axes of its own. The same page should say what an arm *is*: the arm's value while the bit is set,
    the base value otherwise — going off restores, it does not freeze.
  - Gate: the `<text>` page shows `fs={size}` and one `if @… { text:fs=… }` arm, and both fences compile.

- [ ] 🧭 **`text:color=` inside `if` compiles, and no page says a run's props have two spellings**
  (from `clunky.md`, landed 2026-12-16; **superseded by the "one lane" item below, which is the framing
  `03Text.mdx` now uses** — the page's `## One lane, two spellings` says both spellings write the same
  deferred entry, so the "one is live, one is not" contrast this item proposed would have been wrong) — the namespaced spelling of a leaf property now lowers to
  the marker (`text_color`) instead of a setter the text builder never had, and it is the only
  spelling a run can write conditionally, while `color=` stays a value-taker. The page that teaches
  `<text>` needs the sentence: the plain attribute is a setter (applied at build), the `text:` one is
  a property (deferred, and the only one `if` accepts).
  - Gate: the `<text>` page shows both spellings and says which is live; its fences compile.

- [ ] 🧭 **A remote picture has no page, so its two caps are invisible** (from the closed
  `hardening.md`) — `libs/net.mdx` now names `Scheme`/`Authority`/`RequestTarget` and `HttpDate`, but
  nothing in the site teaches `riode-image-assets`: `fetch_image(url)` and
  `fetch_image_with(transport, Fetch { url, limits, cancel })`, where `ImageLimits` bounds the
  download (`transfer`) and the decode (`max_pixels`, `max_dimension`), and the decode reads the
  picture's header before allocating — so a picture claiming 40000² is refused instead of becoming
  6.4 GB of RGBA. `decode_image(bytes, limits)` is the in-memory door with the same caps, and the
  result is the premultiplied RGBA8 `ImageSource` the scene and the baked-asset pipeline share.
  - Why: an author who reaches for the loader assumes it decodes at whatever size the file claims;
    the caps are the reason it does not, and no page says they exist.
  - Where: a new page in the `64Primitives.mdx` / `media.mdx` class — three registrations.
  - Gate: the page names `ImageLimits` and both decode caps, shows `Fetch`, and states that a remote
    picture and a baked asset are the same `ImageSource` downstream — the fact
    `remote_tests.rs::a_fetched_picture_decodes_to_premultiplied_rgba8` asserts.

- [ ] 🧭 **A custom paint is a body and a lane count, and no page says so** (from the
  closed `architecture.md` paint ABI) — `Pass` is the whole contract for writing a primitive:
  `body()` returns the WGSL in full, `param_lanes()` says how many `f32` lanes it fills and
  `params(geo, lanes)` fills them. The compositor owns the packing: a pass never sees a byte buffer,
  and there is no registry to add a stage to — the pass carries the source, which is what makes a
  third-party stage a `&'static str` of its own rather than an entry in a table it cannot edit.
  - Why: the trait's three former shader/byte hooks are the ones a reader copies from a primitive
    that ships today (blur is the smallest: one stage name, one lane). Nothing on the site shows the
    shape, so a custom pass is only learnable by reading `riode-primitives`.
  - Where: the primitives page beside the paint/shape grammar, and wherever `filter`/`effects` teach
    what a stage is.
  - Gate: the page shows one `impl Pass` end to end — a stage name, a lane count, a `params` body —
    and states that the composer writes the block, not the pass.

- [ ] 🧭 **Every grammar has a run-time door, and only three pages say so** (from the
  closed `grammars.md`) — the migration gave `filter`, `shape`, `transform`, `stroke`, `outline`,
  `cols`, `place` and `mask` a parser Rust can call for a string that only exists at run time.
  Three pages were updated as the work landed (`48Effects.mdx` for `filter`, `11Transform.mdx`,
  `05FillStrokeRadius.mdx` for `Shape::parse`); the rest of the surface is silent, and the naming
  differs by design — `FromStr` where the value is the crate's own type (`Shadow`, `Transition`,
  `GridCols`, `Place`, `Stroke`, `OutsetStroke`, `ColorMatrix`, `Transform`), an inherent
  `Shape::parse` where the *passes* live elsewhere, and `primitives::parse_mask` for `Mask`. One page
  needs to say which door a theme file uses and why the three spellings exist.
  - Why: a reader who has the string cannot find the function, and the doc comment is on the
    function, not the page.
  - Where: `05FillStrokeRadius.mdx` (stroke/outline), the grid page for `cols` and `place`,
    `18Shadows.mdx` (has `Shadow::from_str`), `48Effects.mdx` (mask next to filter).
  - Gate: each of those pages names its grammar's run-time door in one line.
  - With it, two spelling facts the pages do not state: a gradient **stop takes either order**
    (`0.2 red`, and CSS's `red 20%`), and `Paint::from_str` is new — a theme file could not spell a
    gradient before it.

- [ ] 🧭 **A prop outside the framework can own its grammar** (from the closed `grammars.md`) —
  `riode_grammar!` is new surface (`riode-grammar-macros`, `cargo doc -p riode-grammar-macros`): one
  word table emits the build-time dispatch macro a `#[prop]` bundle names, and `parse_<name>` for the
  `&str` door. No page mentions it, and the boundary it draws is the part a reader needs: a keyword
  table is the kit's, a grammar with a *shape* (`"0 2 4 #00000033"`) stays in `riode-grammar` plus a
  renderer.
  - Why: an extension author's only copyable example today is the framework's own `enum_prop!`, which
    is `#[doc(hidden)]` and drags the property schema with it.
  - Where: `28AppExtension.mdx` — the page that already teaches what an app may add.
  - Gate: the page shows the declaration, both doors, and the compile error an undeclared word gets.

- [ ] 🧭 **A renderer compiles a contract, and the stage library is swappable** (from the closed
  `dsl.md` `riode-render-contract` item) — `riode-render-contract` sits between `riode-core` and any
  rasterizer: it owns `compose_group`/`ComposedGroup`/`GroupPhase`, `write_group_uniforms`,
  `group_count`, the capture chain's constants and the blend library. A pass carries its own WGSL
  (`Pass::body()`), so the contract names no stage and `riode-engine-wgpu`'s normal dependency graph
  carries no `riode-primitives` at all. Two things a reader gets wrong without a page: the crate they
  are told to add for a primitive is *not* what a backend links against, and "replace the stage
  library" is a dependency change rather than a fork — which is the point of the seam.
  - Why: `64Primitives.mdx` describes `riode-primitives` as the thing that composes a chain, which
    stops being true now that the composer left.
  - Where: `64Primitives.mdx` (the "what this crate is" opening, and the pass table it introduces)
    plus `28AppExtension.mdx`, which is where a third-party stage belongs.
  - Gate: the page shows the crate edge, states that a pass owns its source, and gives the three
    names an embedder needs (`compose_group`, `write_group_uniforms`, `Pass::body`).

- [ ] 🧭 **A paint is nameable now, and the pages teach the unnameable path** (from `clunky.md`, the
  `riode::paint` namespace and `Paint::solid`/`Paint::gradient` landed 2026-12-16) — `fill={Paint::solid(0x…)}`,
  `stroke={Stroke::new(…)}`, `underlay={Shadow::…}`, `mask={MaskBox::new(…)}` and
  `filter={ColorMatrix::…}` now compile from app surface: `riode::paint` exports the painted-slot
  vocabulary, the prelude exports the six values an attribute takes (`Paint`, `Fill`, `Gradient`,
  `Stroke`, `Shadow`, `ColorMatrix`) plus the three mask terms, `Paint` gained `solid`/`gradient`, and
  `IntoPropValue<Paint>` now accepts a `&str`/`String` grammar string as well as a literal. `Solid` left
  the prelude — it is the engine's fallback `Pass`, still at `riode::foundation::Solid`, and the paint an
  app builds is `Paint`. Every page that shows an attribute should show its Rust value beside the grammar
  string, and no page may spell `riode_primitives::…`; the prop markers stay an import
  (`riode::paint::props::{fill, rounded}`) until the expander resolves them absolutely, so pages that
  write a bare `fill=` in a snippet need that line.
  - Gate: no `.mdx` fence names `riode_primitives`, `paint_vocabulary.rs` stays green, and the page that
    teaches `fill` shows both spellings lowering to the same `Paint`.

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

- [ ] 🧭 **An axis can state its own initial value, and no page says a declaration can** (landed
  2026-12-16; **written into `38Components.mdx` in the working tree** — `### State a fallback`, with the
  `#[axe(default = false)]` field beside one without, the precedence *source, then a write, then the
  default*, and the two mechanical notes the queue did not have: the default is a **field** attribute and
  the `#[axes]` struct must be `pub` when the component is, because the generated props type names it) — `#[axe(default = …)]` on an `#[axes]` field is the value the axis reads before anything
  publishes one, so a component whose state only exists in one path can still answer `get()` honestly.
  Precedence is source, then a write, then the default, and an axis with neither a default nor a source
  still refuses by name, its type and the `expose!` line to add.
  - Why: the pages that teach `#[axes]` teach the declaration as vocabulary only, and a reader who needs
    a fallback will otherwise reach for `get_or` at the read site — which is the place the design moved
    it out of.
  - Where: the axes pages (`63Hooks.mdx` and the component section that introduces a group).
  - Gate: the page shows the declaration with a default beside one without, and says what each reads
    before the body publishes.
  - Also: the `#[axe(default = …)]` spelling is on the *group field*, not the component argument — the
    argument is `#[axe(group)] axes: PanelAxes`, so the default belongs where the axis is named.

- [ ] 🧭 **A prop carries its own condition, and the replacement spelling is untaught** (2026-12-16;
  **`09Signals.mdx` now teaches it** in `## A value that is only sometimes this one`, with the three
  spellings in the order to reach for them — a signal of the prop's own type, a closure for a derived
  value, `Prop::Static(…).when(cond, …)` for two constants — and `64Primitives.mdx`'s stale
  `surface={[…]}` sentence is rewritten as the `{..paint}` bundle rule) —
  with the caller-published attributes deleted, "this value while that signal holds" is
  `Prop::Static(base).when(move || sig.get(), other)` (or a `Signal` handed straight to the prop). Two
  pages were migrated to it (`10Transitions.mdx`, `demo1`), and `62FrameworkComparison.mdx`'s paint
  table still lists the five deleted slots (`shape`, `underlay`, `surface`, `after_children`,
  `composite`) while its snippet now writes `shadow={Shadow::drop(…)}`; `18Shadows.mdx` calls the
  underlay slot by name in prose, which stays true, but nothing should imply an `underlay=` attribute.
  - Why: this is the documented answer to "how do I make a prop follow a signal", and it is the one
    spelling an author coming from CSS `:hover` rules will look for.
  - Where: `documentation/src/components/sections/{09Signals,10Transitions,38Components}.mdx` and the
    paint-model item above.
  - Gate: `grep -r 'underlay=' documentation` is empty, the comparison page's slot table matches
    `LayerPaint`, and the `Prop::when` spelling appears on the signals page.

- [ ] 🧭 **A condition costs what it reads** (behaviour change, 2026-12-16) — `if @hovered { fill=… }` and
  `if @hovered { w=320 }` now differ where it matters: the axis write no longer picks a domain, it names
  the node's interaction state and each binding's own domain decides, so a condition on a paint prop
  repaints and one on a measure prop relayouts. The page that teaches `if @` should say that in one
  paragraph — the same line costs a relayout or a repaint depending on the prop it writes — because the
  common assumption (a hover is always cheap) is what made the old behaviour look correct.
  - Gate: the page's paragraph names both costs, and `axes_condition_probe` is cited as what pins them.

- [ ] 🧭 **A scalar is a child, not a string prop** (behaviour change, 2026-12-16) — `{count}` and
  `{label}` in child position still splice anything `Display`, but a scalar no longer converts into a
  *typed* string slot at all: no scalar converts into a `String` slot for `f32`/`i32`/`u32`/`usize`/`isize`/`bool` — the child slot formats them and `<text>` takes them through `IntoText` — so
  a `Prop<String>` argument or an `@` binding takes `label={format!("{n}")}`. The reason is worth one
  line on the page that teaches interpolation: a type that answers two questions (`bool` and `String`)
  makes `@hovered={true}` unanswerable, and that was a real compile error until it was removed.
  - Gate: the interpolation page keeps `{count}` working and shows `format!` for a string slot.

- [ ] 🧭 **`<text>` takes what the container takes** (2026-12-16; **written into `03Text.mdx` in the
  working tree** — the passthrough section names the `IntoText` set and shows `{n}` / `{unit}` /
  `{n.map(|v| format!(...))}` with no `to_string()`) — the leaf's content slot is `IntoText`
  now: a `String`, a `&str`, a scalar, a `char`, an `Option` (`None` is an empty run), a `Signal<T:
  Display>`, a `Computed`, a `Prop<String>` or a closure. The pages that wrote `<text>{count}</text>`
  and got "expected `String`" compile, and the ones that reached for `.to_string()` should drop it. The
  page that teaches the anonymous passthrough is the one to fix: it argues that `<g>"123"</g>` is
  shorter than `<g><text>"123"</text></g>`, and it should now also say that a `<text>` holding a value
  is not a detour either.
  - Gate: no `.mdx` fence writes `.to_string()` into a text child, and `text_child_probe` is cited.

- [ ] 🧭 **A component prop can be live, and the page that teaches components does not say so** (2026-12-16;
  **written into `38Components.mdx`** as a `## A live argument is Prop<T>, and everything else is a
  snapshot` section, with the two signatures side by side, the call-site invisibility called out, and the
  `Option<Prop<T>>` refusal with both ways out)
  — an argument typed `Prop<T>` is a *binding*: the record stores it and the body reads it where it
  consumes it, so `<Card label={"name"} />` with a signal behind it keeps moving without the caller
  re-running. Any other argument type is a snapshot by construction, which is worth saying plainly
  beside it (`label: String` is read once, when the body runs). The page should also state the one rule
  the macro enforces: `Prop<T>` cannot be `Option<Prop<T>>` — write `Prop<Option<T>>`, or give the
  argument `#[prop(default = …)]`.
  - Gate: the components page shows both signatures side by side and cites `component_prop_live_probe`.

- [ ] 🧭 **A viewport states its extent in `w`/`h`** (2026-12-16; **checked 2026-12-16, no edit needed** —
  `grep` finds one `ScrollView` fence in the whole site (`08Scroll.mdx:79`) and it already reads
  `w="fill" h="fill"`; no page spells `width=`/`height=` on one, and no page shows
  `ScrollViewProps::builder().width(…)`) — `ScrollView`'s own arguments are `w`
  and `h` now, like every element, so a page that shows a box beside a scrolling box uses the same two
  letters. `08Scroll.mdx` already reads `w="fill" h="fill"`; any other fence that writes
  `width=`/`height=` on a `ScrollView`, or `ScrollViewProps::builder().width(…)`, is stale.
  - Gate: no `.mdx` fence spells `width`/`height` on a `ScrollView`, and `08Scroll.mdx`'s fence compiles.

- [ ] 🧭 **A container can switch its own axis, and the page that teaches flow does not say so**
  (from `clunky.md`, landed 2026-12-16; **`02Group.mdx` written in the working tree** — the conditional-
  axis paragraph now carries a `<col gap=8 if @hovered { row gap=40 }>` component, quotes both refusals
  verbatim (`<col row>` → "already states its main axis; drop `row`"; `<g gap=8>` → "`gap` states how a
  container's children flow…"), and states write order as precedence. The same paragraph was also
  teaching a spelling that does not exist — "a hand-written builder can also use `col_when`/`row_when`"
  — and those two names appear nowhere in the tree; the sentence is gone) — an axis written under a condition is legal on any container
  now, and the tag's own axis is the base:
  ```rust
  <col gap=8 if @wide { row gap=40 }>"…"</col>   // the arm replaces the axis, the gap follows
  ```
  The page has to say that a plain `<col row>` is still refused (one axis, stated once), that
  `gap` belongs to the tag that states the axis (`<g gap=…>` is still an error), and that write order
  is the precedence — a plain `gap=` written *after* the arm replaces it.
  - Gate: the flow page shows the arm and its withdrawal, and cites `flow_arm_probe`.

- [ ] 🧭 **`if @open { absolute }` on a component tag** (from `clunky.md`, landed 2026-12-16;
  **written into `38Components.mdx`** beside the flat-attribute list, with `bind_ref` as the one name
  that refuses an arm and the reason: a handle is an identity, not a value) — a
  placement *mode* takes an arm, and an inert arm gives the box's own mode back:
  ```rust
  <Panel if @open { absolute } />                 // the body's own mode while `open` is off
  ```
  The components page's surface table should carry it beside `w`/`m`/`x`, with the reason `bind_ref`
  is the one name that refuses: a handle is an identity, written unconditionally.
  - Gate: the page lists `absolute` among the names a component tag takes conditionally, and cites
    `component_box_gate_probe`.

- [ ] 🧭 **`attach` is the third entry point, and no page names it** (from `clunky.md`, 2026-12-16;
  **`01ViewMacro.mdx` written in the working tree** as `## Three doors, not two`: props, children, a
  behavior, with `attach=drag` on a box and the builder form `g::build().attach(drag)`. Two facts the
  writing turned up: `DragValue` is **not `Clone`**, so a component reads `drag.value` into a local
  before the behavior moves into the tag; and the doors divide by lifetime — a prop configures the node,
  a child is contained by it, a behavior keeps running after it is built) — an
  element takes props, children and a `Behavior`, and only the first two are described anywhere. The
  view-macro page should show one of each, with `attach` as the one that keeps working after the
  element is built (`riode-elements/src/group/mod.rs`).
  - Gate: `01ViewMacro.mdx` names the three doors and its fences compile.

- [ ] 🧭 **A run's `color=` and `text:color=` are one lane** (from `clunky.md`, landed 2026-12-16) —
  both write the same deferred entry, so a literal, a grammar word and a binding all satisfy one bound
  and re-paint either way:
  ```rust
  <text color="red">"a"</text>            // a grammar word
  <text color={move || tint.get()}>"b"</text>   // a producer: the same slot, re-read
  <col text:color={move || tint.get()}>…</col>  // the container's spelling of the same entry
  ```
  The `<text>` page should stop contrasting the two spellings as "one is live, one is not" — they are
  the same entry, and the container's `text:` names are the ones that reach its own runs. A
  consequence worth the sentence: `TextElement` has no `color` field, so code that asked a builder for
  its ink asks `resolved_config()` instead (`base_config()` is the same run before the entries).
  - Gate: the `<text>` page says one lane, and cites `live_paint_probe`.

- [ ] 🧭 **A handler prop is forwarded by calling it** (from `clunky.md`, decided 2026-12-16;
  **written into `38Components.mdx`** — the namespace section now says `on:click={state.on_click}` does
  not compile and shows the forwarding `Chip` with `handler.invoke(info)`, plus that `invoke` answers
  `Propagation` so "nobody listened" is `Bubble`) — a
  `Handler<T>` cannot be handed to `on:click=` directly; `Handler` cannot implement `Fn` (closure
  traits are unstable) and the blanket conversion collides with the identity impl, so the spelling is
  a closure that calls it:
  ```rust
  #[props(default_namespace = "on")]
  struct Listener { click: Option<Handler<ClickInfo>> }

  <g on:click={move |e| (state.on_close)(e)} />   // not `on:click={state.on_close}`
  ```
  The page that shows a handler inside a props record needs this line, or the first thing a reader
  tries is the one that does not compile.
  - Gate: the components page shows the closure form beside `Handler`-typed arguments.

- [ ] 🧭 **A run's edit callback is `on:input`, with a payload** (from `clunky.md`, landed 2026-12-16)
  — the editable-run page teaches `on_input` as a `Rc<dyn Fn(&str)>` handed to a widget prop, which is
  now two hops away from the truth:
  ```rust
  <text editable=true on:input={move |edit: &InputInfo| seen.set(edit.text.clone())}>"ab"</text>
  ```
  It should say four things: the attribute is a member of `on` like every event, written on the run
  that owns the edit (there is no `text:on-input` — `text:` carries values, not handlers, and a
  container that wants the event is a component with a prop, `riode-widgets`' `Input`); the payload is
  the whole content after the edit (owned, so a `'static` handler can hold it); it is a notification —
  a refusal is `max-chars`/`single-line` or an `on:key` handler, which runs before the run writes; and
  the flat `on-input` is refused.
  - Gate: `22SelectableText.mdx` and `38Components.mdx` show `on:input` with the payload, and the
    snippets compile.

## Found by the 2026-12-15 audit

These are holes the pass could not close from the documentation side: each one needs a decision or a
line of code before a page can tell the truth.

- [ ] 🧭 **A live paint has a name now, and no page shows a live `fill`** — the value types were
  unreachable: `Paint` lived in `riode-primitives`, the macros' hidden crate, so `fill=` accepted a
  `Computed<Paint>` an app could not spell. `riode::paint` is that promise and it already carried
  `Paint`, `Fill`, `Gradient`, `Stroke`, `Shadow` and the masks; **`PathStroke` and `PathData` were the
  last two missing** and landed 2026-12-16, with `paint_vocabulary.rs` compiling a `Computed<Paint>`
  fill and `"2 #ff0000"` as a stroke from `riode` alone.
  - What is left is the page: `33DynamicProp.mdx` reduces its live example to `opacity` and explains
    the live `fill` rather than showing it, and `40PropReference.mdx` says a live fill is
    `computed(…)` without saying what it must compute.
  - Gate: `33DynamicProp.mdx` shows a `Computed<Paint>` fill using the path the page names, and the
    example is in the compile gate.

- [ ] 🧭 **Fourteen hooks are documented nowhere** — `use_countdown`, `use_counter`,
  `use_desktop_entries_at`, `use_display_at`, `use_icon_theme_at`, `use_idle`, `use_interval_when`,
  `use_list`, `use_mounted`, `use_previous`, `use_set`, `use_stopwatch`, `use_throttled`,
  `use_toggle` appear on no page in the site (checked against every `pub fn use_*` in `crates/`).
  `libs/util.mdx` is where the first ten belong; the `_at` trio belongs beside the page that teaches
  the plain hook.
  - Why: the toolkit's own value is that a view reads state, and a hook a reader cannot discover is
    a hook nobody uses. `use_mounted` and `use_previous` in particular are the answer to questions
    every UI has.
  - Where: `libs/util.mdx` (one row each in the surface table plus a sentence), and `libs/desktop.mdx`
    / `libs/display.mdx` for the `_at` doors.
  - Gate: each hook name appears on a page with its signature, and `rg` over the site finds all of
    them.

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

- [ ] 🧭 **The paint model** (plan page D1) — the five slots (`shape`, `underlay`, `surface`,
  `after_children`, `composite`), what paints into each, the stage order, and when a backdrop read is
  legal.
  - Why: the model is named only in passing (`18Shadows.mdx` on the underlay slot,
    `62FrameworkComparison.mdx` on the five slots). No page defines `underlay`, `surface` or
    `composite`, so `18Shadows`, `48Effects` and `64Primitives` each describe a slot nobody has named,
    and every paint page links to a definition that does not exist.
  - Where: new `.mdx` + `content-map.ts` + `sections.ts`; link in from `18Shadows`, `48Effects`,
    `64Primitives`, `62FrameworkComparison`.
  - Gate: those four pages link instead of re-describing, and the new page's first example shows two
    slots filled on one box — and it joins the snippet gate.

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
