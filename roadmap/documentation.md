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

The site covers the page map bar three pages, and the reference group is written. Pages are
`documentation/src/components/sections/*.mdx`; a new page exists only once it is registered in
three places: the `.mdx` file, `documentation/src/content-map.ts` (slug → path), and
`documentation/src/sections.ts` (`SECTIONS` entry plus a `TOPICS` row).

## Queued from features

- [?] 🧭 **Child control flow reads as Rust now, and the page still teaches tags** (from
  `dsl-control-flow.md`, `if`, `match` and `for` landed 2026-12-15) — **written 2026-12-15:**
  `36ControlFlow.mdx` now leads with the bare chain (a body is a child list, several siblings or
  none), the `match` with guards and `|` alternatives, and `for` as the keyed list with all three key
  spellings and the typed-closure wart; the tag form follows with `presence=` named as its one
  reason to exist, and the React table and the closing paragraph are re-cut around it. Evidence for
  each claim is the probe below. **The site build was broken, and is not any more** —
  `sections/libs/auth.mdx` carried a nested backtick inside its `export const code` template, which
  is an unterminated template literal to MDX and failed all 88 pages; `astro build` is green again,
  so this page is verified by the build and awaits the owner's read. — between children,
  `if cond { …children… } else if cond { … } else { … }`,
  `match scrutinee { PAT [if GUARD] => { …children… }, … }` and
  `for item in items key={|item| item.id} { …children… }` are accepted, each body an ordinary child
  list (several siblings, text beside elements, or nothing).
  Each lowers to the same node its tag form builds (`IfNode`, `MatchNode`), so the two spellings are
  one runtime representation. The condition and the scrutinee are Rust's: `let Some(x) = it.get()` and
  a block work, an unbraced struct literal does not (its braces would be the body's); arms take
  bindings, `|` alternatives, guards and exhaustiveness because Rust checks them; the loop is the
  keyed list, so `key=` is identity, `key={.id}` / `key={|item| …}` / `key=_` mean what they mean on
  the tag, and one wart to teach: a closure key needs its parameter type written
  (`key={|row: &u32| *row}`). The `<if>` tag keeps its `presence=` attribute and has no bare spelling,
  so the page must teach the three bare forms as the default and say when a tag is still the right
  door.
  - Why: `36ControlFlow.mdx` shows a tag pair per branch, a nested `<else>` sibling and a closing tag
    that carries no information Rust's braces do not — an author reading the site writes the retired
    spelling and never learns the new one exists.
  - Where: `documentation/src/components/sections/36ControlFlow.mdx` (the branch section), and the
    React-comparison table on the same page.
  - Gate: the page shows the chain as the primary spelling beside the tag form it replaces, names the
    condition rule (let-chains and blocks, no unbraced struct literal), and says `presence=` is
    tag-only — pinned by `child_control_flow_probe` (compiles, nested chain, branch child counts) and
    `child_if_tests` (the extraction cases).
- [?] 🧭 **A component's own arguments are readable now, and no page says where** (from the closed
  `dsl.md` `MANIFEST` item) — **written 2026-12-15:** `63Hooks.mdx` gains *What a component
  publishes*: the `Mixer` signature beside `MixerProps::MANIFEST`, the five entry shapes (required,
  a stated default, `Default::default()`, a grammar'd string form, the children slot), the node half
  (`ComponentOwner::manifest`), the inspector's third readout line as its one reader, and the warning
  that parsing a `stringify!` rendering to drive behaviour is reading a debug format.
  `ComponentArg::is_required()` is named as the question a panel asks. `astro build` green. — every `#[component]` publishes `PropsType::MANIFEST`, a
  `&'static [ComponentArg]` of name / type / default / `children` / `#[expand]` / grammar, each entry
  the author's own token text. It is a *rendering* of the signature, not a second declaration, so it
  cannot drift from the arguments it names, and nothing interprets a type: `Option<T>`, an enum and a
  bundle read as their own text for a tool to decide. The boundary stows it on the node it owns
  (`ComponentOwner::manifest`), so the inspector answers "what does this box take" from the box: the
  hover reads `volume: f32 = 0.8 · children: Vec<Element> (children)` — no name-to-manifest registry
  and no per-component code in the tool.
  - Why: `@` state and the applied prop list were enumerable and a component's own arguments were
    not, which is the one question a panel exists to answer. The page also has to say the manifest is
    for *tools*: it is `stringify!` text, and an app that parsed it to drive its own behaviour would
    be reading a debug format.
  - Where: `63Hooks.mdx` (the component contract) and whichever page teaches the inspector badge — it
    draws the badge, the applied props and now the argument list, one line each.
  - Gate: the page shows the `MANIFEST` const beside the signature it renders, names
    `ComponentOwner::manifest` as the node half, and states that `riode-devtools`'s hover report is
    its one reader — pinned by `component_manifest_probe` (five argument shapes),
    `a_component_node_carries_its_manifest` (core) and `a_sampled_box_carries_its_component_manifest`
    (devtools).
- [ ] 🧭 **Four toolkit builders gained a runtime-taking door, and no page teaches it** (from the
  closed `audit.md` L6) — `Storage::for_scope(runtime, scope)`, `HttpClient::install(runtime)`,
  `query_client_of(runtime)`, `RouterBuilder::install(runtime)` and `LayoutBuilder::install(runtime)`
  are what their `use_*` heads are ambient shorthand for: each builds one per-runtime resource and the
  hook adds only the ambient read. `use_storage`, `use_http_client()…call()`, `use_query_client` and
  `use_router(..).call()` are unchanged for an app.
  - Why: a `use_*` head is the *only* spelling on the page today, so an author writing anything without
    a component body — a backend thread that reports into the engine, an extension that owns a store, a
    probe — is told the resource exists and given no way to name it. "The hook is the ambient shorthand
    for the door" is the sentence that fixes that, and it is the fact the page is missing.
  - **Recorded honestly:** in this tree the four doors have no non-test caller yet — the only call sites
    outside their own one-line hooks are `tests/`. That is why this is a page item, not a proposal: the
    doors are public surface whose consumer is still hypothetical, and the page must say who that is or
    the doors should go back to `pub(crate)` and take their proof tests in-crate with them.
  - Where: `libs/store.mdx`, `libs/net.mdx`, `libs/query.mdx`, `libs/router.mdx`.
  - Gate: each page names its door beside the hook, and says the hook adds the ambient read and
    nothing else — the fact `crates/toolkit/riode-toolkit-store/tests/storage_door.rs` and
    `crates/toolkit/riode-toolkit-router/tests/layout.rs` now assert by building with no guard at all.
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
  - Where: a new page in the `64Primitives.mdx` / `media.mdx` class — it needs the three
    registrations (`<slug>.mdx`, `documentation/src/content-map.ts`, `documentation/src/sections.ts`).
  - Gate: the page names `ImageLimits` and both decode caps, shows `Fetch`, and states that a remote
    picture and a baked asset are the same `ImageSource` downstream — the fact
    `remote_tests.rs::a_fetched_picture_decodes_to_premultiplied_rgba8` asserts.
- [ ] 🧭 **Three toolkit spellings moved, and no page says so** (from the closed
  `hardening-state.md`) — `QueryClient::find` answers an `EntryRead`, whose accessors are
  `SignalRead` (`get`, never `set`), and `entry` is crate-only; `Cx::enter_keyed` and
  `ChildSegment::keyed` take a key that is `Hash + Eq + Clone + Debug + 'static` rather than
  anything `ToString`, so the key's type is part of a row's identity; `Mutation::reset` is the
  same supersession as `cancel`.
  - Why: a reader who calls `find` expecting a `Signal` has no way to learn it is a view, and a
    keyed list whose key type changed is a behaviour change the page should state in one line.
  - Where: the toolkit query page (the `63Hooks.mdx` class) for the read view, the control-flow
    page for keyed lists.
  - Gate: each page names the new spelling in one line and its example compiles.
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
  `GridCols`, `Place`, `Stroke`, `OutsetStroke`, `ColorMatrix`, `Transform`), an inherent `Shape::parse`
  where the *passes* live elsewhere, and `primitives::parse_mask` for `Mask`. One page needs to say
  which door a theme file uses and why the three spellings exist.
  - Why: a reader who has the string cannot find the function, and the doc comment is on the
    function, not the page.
  - Where: `05FillStrokeRadius.mdx` (stroke/outline), `09Grid.mdx`-class page for `cols` and `place`,
    `18Shadows.mdx` (already has `Shadow::from_str`), `48Effects.mdx` (mask next to filter).
  - Gate: each of those pages names its grammar's run-time door in one line, and the example
    compiles — a doc-test or a probe in `crates/core/riode-facade/tests/`.
  - With it, two spelling facts the pages do not state: a gradient **stop takes either order**
    (`0.2 red`, and CSS's `red 20%`), and `Paint::from_str` is new — a theme file could not spell a
    gradient before it, so `05FillStrokeRadius.mdx`'s "the grammar as a value" section is now
    incomplete in the other direction.

- [ ] 🧭 **A prop outside the framework can own its grammar** (from the closed `grammars.md`) — `riode_grammar!`
  is new surface (`riode-grammar-macros`, `cargo doc -p riode-grammar-macros`): one word table emits
  the build-time dispatch macro a `#[prop]` bundle names, and `parse_<name>` for the `&str` door. No
  page mentions it, and the boundary it draws is the part a reader needs: a keyword table is the
  kit's, a grammar with a *shape* (`"0 2 4 #00000033"`) stays in `riode-grammar` plus a renderer,
  which is `dsl.md`'s `riode-macro-grammar`.
  - Why: an extension author's only copyable example today is the framework's own `enum_prop!`,
    which is `#[doc(hidden)]` and drags the property schema with it.
  - Where: `28AppExtension.mdx` — the page that already teaches what an app may add.
  - Gate: the page shows the declaration, both doors, and the compile error an undeclared word gets;
    the example compiles.
- [ ] 🧭 **A renderer compiles a contract, and the stage library is swappable**
  (from the closed `dsl.md` `riode-render-contract` item) — `riode-render-contract` sits between
  `riode-core` and any rasterizer: it owns `compose_group`/`ComposedGroup`/`GroupPhase`,
  `write_group_uniforms`, `group_count`, the capture chain's constants and the blend library. A pass
  carries its own WGSL (`Pass::body()`), so the contract names no stage and `riode-engine-wgpu`'s
  normal dependency graph carries no `riode-primitives` at all. Two things a reader gets wrong
  without a page: the crate they are told to add for a primitive is *not* what a backend links
  against, and "replace the stage library" is a dependency change rather than a fork — which is the
  point of the seam.
  - Why: `64Primitives.mdx` describes `riode-primitives` as the thing that composes a chain, which
    stops being true now that the composer left; an embedder writing a backend would link the wrong
    crate and conclude the seam does not exist.
  - Where: `64Primitives.mdx` (the "what this crate is" opening, and the pass table it introduces)
    plus `28AppExtension.mdx`, which is where a third-party stage belongs.
  - Gate: the page shows the crate edge as a diagram or a `cargo tree` line, states that a pass is
    the thing that owns its source, and gives the three names an embedder needs
    (`compose_group`, `write_group_uniforms`, `Pass::body`) with the stage library named as the
    application's choice.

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
- Every **section** page carries the web-parallel block, and the standing mappings are used verbatim
  so the reader builds the model once. Three groups are exempt, and the exemption is the decision:
  `61ComingFromReact.mdx` *is* the mapping; `libs-index.mdx` is a directory page; and the twelve
  `libs/*` pages have no React counterpart to map to — a toolkit crate answers to an npm package or
  an OS API, so an "In React terms" table there would be a list of non sequiturs (`use_color_quantizer`
  → "no web equivalent" is not a mapping, it is a shrug). A lib page that later grows a real parallel
  adds its own block; the exemption is per page, not a licence to skip one that fits.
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
  | `scrollable` | `overflow: auto` |

- The web term is the hook, not the definition: riode's semantics win, and where they differ
  (margin rank precedence, no cascade, signal identity) the page says so in one sentence. A page
  never teaches React.
