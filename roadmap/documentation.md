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

- [ ] 🧭 **The handler rule is one line and no page states it** (from `clunky.md`, decided 2026-12-16) —
  in handler position the *expression* is the handler, and a method path is called: `on:click={close}`
  hands over the function item, `on:click={count.increment}` becomes `move |_| count.increment()`
  because Rust has no value for a method. The two things a reader needs beside that: the call drops the
  event (a handler that wants it is a closure), and a *stored* handler is forwarded by changing the
  shape — `on:click={(state.on_close)}`, which is the value, or `{move |e| (state.on_close)(e)}`.
  `01ViewMacro.mdx` teaches `on:` and stops at "a closure".
  - Why: this is the only place an attribute's meaning depends on the shape of its value, so it is the
    one that most needs a sentence where the spelling is taught.
  - Where: `documentation/src/components/sections/01ViewMacro.mdx` (the `on:` section), and the
    handler rows in `40PropReference.mdx`.
  - Gate: the page shows all four shapes — function item, method, stored value, closure — and its
    fences compile.

- [ ] 🧭 **The four paint layers are builders now, and a page teaches `stroke={Stroke::new(…)}` as a
  value** (from `clunky.md`, landed 2026-12-16) — `surface`, `underlay`, `after_children`, `composite`
  and `surface-opt` are gone as attributes; each slot keeps the name it already had (`fill`,
  `shadow`, `stroke`/`outline`, `opacity`/`blend`/`blur`) and the four raw setters are builder-only.
  `64Primitives.mdx` taught `<g stroke={Stroke::new(2.0, Color::WHITE)} />`, which no longer compiles —
  the marker takes the constructor's arguments, `stroke={(2.0, Color::WHITE)}` — and `40PropReference`'s
  value table should say so beside `Stroke::new`.
  - Why: this is the third variant of the same drift (a page teaching a spelling the macro now refuses),
    and the probe that caught it is `syntax_table_probe`, not the site.
  - Where: `documentation/src/components/sections/{64Primitives,40PropReference,05FillStrokeRadius}.mdx`,
    `riode-facade/src/paint.rs` (the module doc's example).
  - Gate: the pages' fences compile and no page names a raw layer chain in `view!`.

- [ ] 🐛 **A dozen pages name attributes in the old snake spelling, in prose**
  (from `clunky.md`, the kebab enforcement landed 2026-12-16) — the fences were renamed mechanically,
  so the compiled examples are right; the *tables and sentences* are not. `40PropReference`'s prop
  table (`aspect_ratio`, `hit_test`, `tab_index`), `19TextLayout` (`max_lines`, `max_chars`),
  `22SelectableText` (`selection_fill`, `caret_fill`), `08Scroll` (`scroll_offset_x`/`_y`),
  `26HitTest` (`hit_test`), and `35FontFamily`'s heading — "The attribute is `font_family`" — which is
  now wrong in its own title. Every one of these is a spelling the macro refuses, so a reader who
  copies it gets an error.
  - Why: this is the failure mode the docs audit exists for, one pass later: the page's example
    compiles because the generator rewrote it, and the prose beside it teaches the old name.
  - Where: `documentation/src/components/sections/{08Scroll,19TextLayout,20TextWrap,22SelectableText,`
    `26HitTest,35FontFamily,40PropReference}.mdx` (grep for `[a-z]+_[a-z]+` inside backticks).
  - Gate: `grep -E '\`[a-z]+_[a-z]` over the prop-reference table and the text pages is empty except
    where the underscore is a *setter* being discussed, and `astro build` is green.

- [ ] 🧭 **`text:color=` inside `if` compiles, and no page says a run's props have two spellings**
  (from `clunky.md`, landed 2026-12-16) — the namespaced spelling of a leaf property now lowers to
  the marker (`text_color`) instead of a setter the text builder never had, and it is the only
  spelling a run can write conditionally, while `color=` stays a value-taker. The page that teaches
  `<text>` needs the sentence: the plain attribute is a setter (applied at build), the `text:` one is
  a property (deferred, and the only one `if` accepts).
  - Gate: the `<text>` page shows both spellings and says which is live; its fences compile.

- [ ] 🐛 **`02Group.mdx` quotes an error message the macro no longer emits** (from `clunky.md`, the
  legacy batch landed 2026-12-16) — the page's table of counter-examples says
  `<g col>…</g>  // error: `<g>` has no axis; use <col>`, and `reject_flow` emits
  ``view!: `col` is not an attribute: state the axis with `<col>` or `<row>` ``. A page that quotes a
  diagnostic is quoting an API; quote it or don't, but it cannot be the old one. The rest of the batch
  needs nothing: no page taught `on_click=`, `text_fs=`, `source=` or `graphic=`, so there is no
  removal to announce — a "removed spellings" list would keep the wording alive for no reader.
  - Gate: the page's two counter-example comments match `reject_flow`'s strings character for
    character, and `02Group.mdx`'s fences still compile.

- [?] 🧭 **Child control flow reads as Rust now, and the page still teaches tags** (from
  `dsl-control-flow.md`, `if`, `match` and `for` landed 2026-12-15) — **written 2026-12-15:**
  `36ControlFlow.mdx` leads with the bare chain (a body is a child list, several siblings or none),
  the `match` with guards and `|` alternatives, and `for` as the keyed list with all three key
  spellings and the typed-closure wart; the tag form follows with `presence=` named as its one reason
  to exist. **Re-read 2026-12-15 by the audit:** one bad fence, `<if {*open}>` — the header is one
  Rust expression and `Signal` has no `Deref` — now `<if {open.get()}>`. `astro build` green; awaits
  the owner's read. The page's wart ("a closure key needs its parameter type written") is still
  neither confirmed nor refuted: the bound reads inferable, every compiling probe annotates.
  - Gate: `36ControlFlow.mdx`'s fences compile, `child_control_flow_probe` stays green.

- [?] 🧭 **A component's own arguments are readable now, and no page says where** (from the closed
  `dsl.md` `MANIFEST` item) — **written 2026-12-15:** `63Hooks.mdx` gains *What a component
  publishes*: the `Mixer` signature beside `MixerProps::MANIFEST`, the five entry shapes, the node
  half (`ComponentOwner::manifest`), the inspector's third readout line as its one reader, and the
  warning that parsing a `stringify!` rendering to drive behaviour is reading a debug format.
  `ComponentArg::is_required()` is named as the question a panel asks. `astro build` green.
  - Gate: the page shows `MANIFEST` beside the signature it renders, names `ComponentOwner::manifest`
    as the node half, and states that `riode-devtools`'s hover report is its one reader — pinned by
    `component_manifest_probe`, `a_component_node_carries_its_manifest` and
    `a_sampled_box_carries_its_component_manifest`.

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

- [ ] 🧭 **`@name={value}` is an override now, and no page says what it writes** (landed 2026-12-16) —
  the write goes into the *instance's* axis handle (`Axes::write`), so the component's body, the router,
  a caller arm and a tool all read one bit; it is legal only because the tag declares the name
  (`<Comp @open={true} />` needs `#[axe] open: bool`, `@bogus={true}` is refused by name), and a `<text>`
  declares no axes at all. The caller-published binding this used to be is gone, so any page that shows
  `@name=` as "a local value the same tag's condition reads" now teaches a program that does not compile.
  - Why: this is the one attribute that writes someone else's state, so it is the one where "what does
    the component see" is the actual question a reader has — and the answer changed.
  - Where: `documentation/src/components/sections/{38Components,63Hooks}.mdx` (grep `@`), and the axes
    pages when they are written.
  - Gate: the page shows the override beside the declaration that permits it, and says the write reaches
    the component, not just the caller's conditions.

- [ ] 🧭 **A dynamic prop is `Prop::dynamic`, and one page still says `computed`** (landed 2026-12-16) —
  the free `computed(f) -> Prop<T>` is gone; the constructor is the `Dynamic` arm's own name,
  `Prop::dynamic(f)`. Three things were called `computed` (the `computed!` macro, the `Computed<T>` read
  handle, and the prop builder) and only one of them is what a prop slot wants.
  - Why: a page that teaches `fill={computed(…)}` for a prop now names a function that does not exist.
  - Where: any page that shows a closure prop — `33DynamicProp.mdx` is migrated, and the grep is
    `grep -rn 'computed(' documentation/src`.
  - Gate: no page passes `computed(…)` where a prop is wanted, and the page's React table says
    `Prop::dynamic`.

- [ ] 🧭 **The glyph shadow lost its doubled word** (landed 2026-12-16) — the row is `glyph_shadow`,
  so a run writes `<text glyph-shadow="0 2 4 #00000066">`, a container writes
  `<col text:glyph-shadow=…>`, and the call-site macro is `glyph_shadow!(…)`. The old `text_shadow`
  spelling is refused with a message naming the new one (leaf and `text:` form both).
  - Why: it was the only member of its namespace that repeated the namespace name, and a page that
    still shows `text:text-shadow=` now shows an error.
  - Where: `18Shadows.mdx` and `40PropReference.mdx` are migrated; the axes/typography pages when
    they are written must use the one word.
  - Gate: `grep -rn 'text-shadow=\|text_shadow!' documentation/src` is empty.

- [ ] 🧭 **A call-site arm writes a prop, a painted slot, or nothing** (behaviour change, 2026-12-16) —
  `if @axis { … }` on a component tag now has three outcomes, and pages must say which: a prop the
  component declares is set (`__when_<prop>`), a painted slot rides the bag to the box (`fill`,
  `stroke`, `shadow`, … and no longer needs the marker import), and the box's own geometry
  (`w`, `p`, `gap`, `items`) is refused by name because the box belongs to the component's body.
  - Why: the old behaviour was one outcome for all three — a bag nothing reads for the first, and
    `cannot find type w` for the third.
  - Where: `38Components.mdx` (where a component's props are introduced) and the axes pages.
  - Gate: the page shows all three, and the refused one shows the message it actually prints.

- [ ] 🧭 **A component publishes its axes as one declared type** (landed 2026-12-16) — the interface is
  `#[axes] struct ButtonAxes { hovered: bool, pressed: bool }`, the argument is
  `#[axe(group)] axes: ButtonAxes`, and the body publishes the whole set with `<row @=axes>`. Gone with
  the old spelling: `#[axe] name: bool` per axis, `axes={handle}`, and the bare `axes` binding the macro
  used to inject. The pages that will teach axes have to show the three pieces together, because the
  group is what makes "which names does this component publish" a question with a type for an answer.
  - Why: a page that shows `if @hovered` without the group teaches a read the reader cannot make.
  - Where: the axes pages when they are written (`roadmap/axes.md` owns them), plus `38Components.mdx`
    where a component's props are introduced.
  - Gate: no page shows `axes={…}` or `#[axe] name: bool`, and one page shows the three pieces.
  - Also worth a line where focus is documented: the field wrapper reads `@focused` at the box's bit
    index (it used to read the component's list's index 0, which is the box's `hovered`).

- [ ] 🧭 **A prop carries its own condition, and the replacement spelling is untaught** (2026-12-16) —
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

- [ ] 🧭 **`<text>` takes what the container takes** (2026-12-16) — the leaf's content slot is `IntoText`
  now: a `String`, a `&str`, a scalar, a `char`, an `Option` (`None` is an empty run), a `Signal<T:
  Display>`, a `Computed`, a `Prop<String>` or a closure. The pages that wrote `<text>{count}</text>`
  and got "expected `String`" compile, and the ones that reached for `.to_string()` should drop it. The
  page that teaches the anonymous passthrough is the one to fix: it argues that `<g>"123"</g>` is
  shorter than `<g><text>"123"</text></g>`, and it should now also say that a `<text>` holding a value
  is not a detour either.
  - Gate: no `.mdx` fence writes `.to_string()` into a text child, and `text_child_probe` is cited.

- [ ] 🧭 **A component prop can be live, and the page that teaches components does not say so** (2026-12-16)
  — an argument typed `Prop<T>` is a *binding*: the record stores it and the body reads it where it
  consumes it, so `<Card label={"name"} />` with a signal behind it keeps moving without the caller
  re-running. Any other argument type is a snapshot by construction, which is worth saying plainly
  beside it (`label: String` is read once, when the body runs). The page should also state the one rule
  the macro enforces: `Prop<T>` cannot be `Option<Prop<T>>` — write `Prop<Option<T>>`, or give the
  argument `#[prop(default = …)]`.
  - Gate: the components page shows both signatures side by side and cites `component_prop_live_probe`.

- [ ] 🧭 **A viewport states its extent in `w`/`h`** (2026-12-16) — `ScrollView`'s own arguments are `w`
  and `h` now, like every element, so a page that shows a box beside a scrolling box uses the same two
  letters. `08Scroll.mdx` already reads `w="fill" h="fill"`; any other fence that writes
  `width=`/`height=` on a `ScrollView`, or `ScrollViewProps::builder().width(…)`, is stale.
  - Gate: no `.mdx` fence spells `width`/`height` on a `ScrollView`, and `08Scroll.mdx`'s fence compiles.

- [ ] 🧭 **Two argument names are reserved, and the components page cannot say which** (from `clunky.md`,
  2026-12-17) — `#[component] fn Card(key: …)` and `surface: …` are refused at the argument now, because
  the props builder owns both words: `key=` sets the element's identity on the call site, and `surface`
  is the paint stack the builder merges onto the element the body returns. The error says so; the page
  that teaches component arguments should not leave a reader to find out. Every other word that sounds
  reserved is a prop: `when=` is the group tag's conditional bag and `attach` is a builder method, so a
  component may declare both names (`reserved_names_probe` pins that).
  - Why: an author who hits this reads a sentence about `SurfaceProps` unless the page said it first,
    and the neighbouring trap — assuming `when` is reserved too — costs an unnecessary rename.
  - Where: `documentation/src/components/sections/` (the components page's argument section).
  - Gate: the page names the two reserved words with the reason each is taken, and shows `when`/`attach`
    used as ordinary props.

- [ ] 🧭 **`fw` takes a weight word, and the pages teach only the number** (from `clunky.md`, 2026-12-16) —
  `fw` has a word set now: the nine CSS names (`thin`, `extralight`, `light`, `regular`, `medium`,
  `semibold`, `bold`, `extrabold`, `black`), the two spellings of each (`semi-bold` normalizes), and a
  `wght` number in `1..=1000` (`fw="650"`), all resolved at macro time to the `u16` the shaper takes.
  The spelling is one row, so `<text fw="bold">`, `<g text:fw="bold">` and `<span fw="bold">` all read
  it. Every page that writes `fw=600` should show the word beside the number, and the prop reference's
  `fw` row should carry the word list.
  - Why: a weight is the one run scalar with no unit (`fs` is a `px`), so a page that shows only the
    number leaves a reader guessing whether the number is a range, a percentage or a multiplier.
  - Where: `documentation/src/components/sections/` (the typography page, `40PropReference.mdx`).
  - Gate: the typography page shows `fw="semibold"` and `fw=600` as the same thing, and
    `font_weight_probe` is cited.

- [ ] 🧭 **A context read is a child, and no page says so** (from `clunky.md`, 2026-12-16) — `{title}`
  with a `Ctx<String>` in child position now becomes the container's run, resolved through the nearest
  provider: the read is the marker a prop slot already takes (`map` to a string, `Prop::Context`
  carries it), so it stays lazy and a `get_or_else` fallback is never an incident. The page that
  teaches providers shows the value in a prop; it should show it in a run too, since "put it in
  context and paint it" is the two-line version of what the section demonstrates.
  - Why: the one handle the child slot refused was the one the provider section hands the reader.
  - Where: `documentation/src/components/sections/` (the context/provider page, and the
    interpolation table that lists what a child may be).
  - Gate: the provider page's fence paints a `Ctx<String>` directly, and `context_child_probe` is cited.

## Found by the 2026-12-15 audit

These are holes the pass could not close from the documentation side: each one needs a decision or a
line of code before a page can tell the truth.

- [ ] 🧭 **A live paint has no nameable type, so no page can teach a theme** — `fill` takes
  `IntoPropValue<Paint>`, and the dynamic impls need `T = Paint` (`Computed<Paint>` and friends), but
  **`Paint` is not reachable from any path the site names**: the prelude carries the *markers*
  (`fill`, `rounded`, `stroke`) and not the value types, and `riode_primitives::props` re-exports the
  same set. The only spelling today is `riode_primitives::primitives::fill::Paint`, which is an
  internal path an app has no business writing. `Gradient`, `Shadow` and `PathStroke` have the same
  problem.
  - Why: `33DynamicProp.mdx` is the page about dynamic props, and it had to be reduced to `opacity`
    for its live example, with the live `fill` explained rather than shown. A theme that switches a
    colour at run time is the common case this blocks, and the code is one re-export away.
  - Where: `crates/core/riode-primitives/src/props.rs` (or the façade's `prelude`) plus
    `33DynamicProp.mdx` and `40PropReference.mdx`, which currently states that a live fill is
    `computed(…)` without saying what it must compute.
  - Gate: `33DynamicProp.mdx` shows a `Computed<Paint>` fill using a path the page names, and the
    example is in the compile gate.

- [ ] 🧭 **`<vec stroke=>` cannot be written** — `VectorElement::stroke(width, color)` takes two
  arguments and an attribute lowers to one, so the page's `stroke={PathStroke::new(w, c)}` row was
  removed rather than fixed; `PathStroke` is `riode_core::foundation::path::PathStroke` and is not a
  prelude name either. A one-argument `stroke(PathStroke)` setter or a `"w #rrggbb"` grammar would
  make the attribute expressible.
  - Why: a vector graphic without a stroke in the attribute language teaches that strokes only exist
    in builder code, which is a DSL hole rather than a documentation one.
  - Where: `crates/core/riode-elements/src/vector.rs:112`, `23VectorGraphic.mdx`.
  - Gate: `23VectorGraphic.mdx`'s table row is executable, and the example is in the compile gate.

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

- [ ] 🐛 **`27LightEnvironment` promises a declaration nothing consumes** — the page says "one
  declaration feeds every glass surface in the subtree", but no API takes a declared environment:
  shadows resolve against `LightEnvironment::DEFAULT` inside the engine, and the worked example has
  to build the offset and pass it by hand (`env.offset_for(8.0)` into `Shadow::web_like`). Either the
  page stops promising a declaration, or the declaration becomes a prop.
  - Why: this is the one page whose *subject* is a promise the code does not keep, so it is a decision
    before it is a page.
  - Where: `27LightEnvironment.mdx`, `crates/core/riode-primitives/src/foundation/light.rs`.
  - Gate: the page's sentences and the API agree, whichever way the decision goes.

## Pages that do not exist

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

## Reference integrity

- [ ] 🧱 **The prop reference is hand-maintained, and it has already lost a namespace** —
  `40PropReference.mdx` is a hand-written table; the plan requires it "generated from the schema,
  never hand-maintained", and no generator exists in `scripts/`. The audit is the argument: the pass
  corrected four rows by hand (`ls` offered `"normal"` where the grammar takes `em`/`px`, `lh` said
  "the face's" where the default is `1.2`, `rounded` promised four corners where only `shape` has
  them, and `on:reorder` is not an `on:` member at all) — and counted what the table never had:
  **twenty `text:` props** (`text:align`, `text:blend`, `text:caret_fill`, `text:caret_theme`,
  `text:decoration`, `text:editable`, `text:features`, `text:inline`, `text:italic`, `text:ls`,
  `text:mask`, `text:max_chars`, `text:max_lines`, `text:on_input`, `text:overflow`, `text:selectable`,
  `text:selection_fill`, `text:single_line`, `text:variations`, `text:wrap`) and **three group props**
  (`isolate_children`, `layout_id`, `surface_opt`).
  - Why: a hand table drifts on the first new prop and then teaches a prop that does not exist — the
    failure the plan calls worse than a missing page.
  - Where: `documentation/src/components/sections/40PropReference.mdx`; generator under `scripts/`, run
    at build time beside `doc-snippets.py`.
  - Gate: regenerating the page from source produces no diff, a removed prop disappears from it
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
