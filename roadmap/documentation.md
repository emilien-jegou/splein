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

- [ ] 🧭 **The auth and xdg pages spell signatures that no longer exist** (from the closed
  `hardening.md`) — `use_pam`'s row still says `start(config_dir, config, user)` and
  `respond(response, consumed)`, and both are older than the tree: a conversation names an installed
  `PamStack` (`start(PamStack::Polkit, user)`), and a reply is a token — `pam.prompt()` answers
  `None` while nothing is asked, and `Prompt::respond(self, …)` consumes the licence to answer. The
  `Trash` bullet says `restore(&TrashEntry)`; it is `restore(&TrashId)` now, and `TrashEntry::id` is
  the opaque component `list()` issued, because a recorded `original_path` is a display value the
  restore re-reads and checks rather than a destination a caller supplies.
  - Why: a reader copying those lines writes code that does not compile, and the reason the reply is
    a token — an answer written with nothing outstanding becomes the reply to the next prompt — is
    exactly the sentence that page should carry.
  - Where: `libs/auth.mdx` (the signature table), `libs/xdg.mdx` (the `Trash` bullet).
  - Gate: both pages name the new spellings, and their examples compile — a doctest or a probe in
    `crates/toolkit/riode-toolkit-auth/tests/`.
- [ ] 🧭 **The net page never names its parsed types, and the picture loader names no limits** (from
  the closed `hardening.md`) — `Url` is `Scheme` + `Authority` + `RequestTarget`, each reachable only
  through `FromStr`, so `url.host()` and `url.target()` are accessors and a `Host` header cannot be
  built from a string that skipped the grammar; `HttpDate` is the same shape for a date header.
  `fetch_image_with` takes a `Fetch { url, limits, cancel }` whose `ImageLimits` cap the download and
  the decode, and the decode asks the picture's header before allocating — a reader who passes a URL
  straight to the loader does not learn that the caps exist.
  - Why: a reader who builds a `Url` by assignment, or who assumes a remote picture is decoded at
    whatever size it claims, will find out at run time instead of on the page.
  - Where: `libs/net.mdx` (one line: the URL and its parts are parsed types), and the page that
    teaches remote pictures (`libs/media.mdx` if that is where `ImageSource` lands, else a new page
    in the `media.mdx` group) for `ImageLimits`/`Fetch`.
  - Gate: `libs/net.mdx` names `Scheme`/`Authority`/`RequestTarget` as `FromStr`-only in one line;
    the picture page names `ImageLimits` and its two decode caps.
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

- [ ] 🐛 **The pages quote source lines, and the lines move** — the *existence* half is gated
  2026-12-09 by `crates/core/riode-facade/tests/documentation_citations_probe.rs`: every
  `file.rs:NN` (and `NN-MM`) citation in the pages must name a file that exists and a line inside
  it, resolved from the workspace root when the path is spelled out (for a crate-relative
  spelling, by suffix). A bare file name is deliberately not checked: a page printing a sample
  backtrace writes `view.rs:88`, and `examples/demo1/view.rs` is a real file of that name.
  Sample output — a panic backtrace from an app the reader writes, `crates/app/src/view.rs:88:9` —
  is skipped, because a citation is a claim about this tree only when it starts with one of the
  workspace's crate roots; that list is the probe's one assumption. Proven to bite: a citation
  pointed at `component.rs:9999` fails with the file's real length.
  - What it still cannot see: a line that is *in range and wrong*, which is what a refactor that
    reorders a file produces. The remaining gate is editorial — cite a symbol beside the path
    (`component.rs`, `component_scope_named`) wherever the citation is load-bearing, so a reader can
    find the code even when the number is stale.
  - Where: `52PanicBoundaries.mdx`, `49Focus.mdx` and every other `path:line` under
    `documentation/src/components/sections/`.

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
