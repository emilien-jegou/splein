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

## The component reference, and the clipboard's third shape

Two critical rows landed with a page each, because a capability nobody can read about is not shipped.

- **`80ComponentReference.mdx` — the five components, generated.** The site could teach how to *write* a
  component and never said which ones ship. The page is a table per component, and the table is rendered
  from each one's `MANIFEST` rather than written by hand: `components-inventory.json` at the repository
  root is that same walk for a tool, and `crates/riode/tests/components_inventory.rs` fails when the file,
  the source or the page falls behind. Writing it found two API gaps a page flushes out immediately and a
  test does not: `Input`/`TextArea` needed their props types *and* their dispatch macros in the prelude,
  or a reader's first `<Input>` fails with "cannot find macro `Input_attr`". Also corrected a stale
  `riode_widgets::Input` import on `38Components`, a crate that was folded into the vocabulary.
- **`79Clipboard.mdx` — files, and a drag coming in.** The payload is three shapes now, and the page says
  why a file list is a list of *references* rather than bytes, why an empty list is never written, and why
  the read tries files before text (a file manager puts both a `text/uri-list` and a plain-text rendering
  on the clipboard, so a text-first read hands an app `/home/me/a.png` as a string). `use_file_drop()` gets
  its own section and a row in the hooks table: `is_hovering()` is state a view maps, `dropped()` is a
  delivery an effect handles, and a multi-file drop arrives as one list because the runner folds the
  platform's per-file events at the frame boundary.
- **Registered in the three places** for the new page: `.mdx`, `content-map.ts`, `sections.ts` (in
  *Reference*, after the attribute reference). Fences compiled: `99 pages, 0 stale`.

## Two pages the critical list forced out, 2026-12-13

The critical rows in `missing-features.md` are not features a page can precede: a release story and a
clipboard that carries pictures only need writing once the code exists. Both landed, so both pages were
written rather than queued.

- **`78Shipping.mdx` — a release build, and a Flatpak manifest.** Two facts that were nowhere: shipping
  turns the dev-loop features off (`default-features = false` drops `hot-reload`, `tracy` and
  `image-remote`), and `panic = "abort"` in `[profile.embedded]` disables the `catch_unwind` boundaries
  the panic-boundary page promises — so a shipped app keeps `panic = "unwind"`. The manifest is written
  out in full, with the sandbox consequences stated in the same breath: `$XDG_DATA_HOME` moves under
  `~/.var/app/<id>/`, a clipboard becomes a portal, a file watcher stops seeing the host. The size of a
  release binary is stated as **unmeasured** rather than guessed.
- **`79Clipboard.mdx` — one payload, text or a picture.** The whole design is one sentence (a clipboard
  holds one thing), then the two halves an author touches: `clip.write` / `clip.write_image` out, and
  `clip.read()` — a signal, not a getter, because a paste arrives from outside the view — in. It says
  plainly that a picture paste works with nothing focused (a canvas has no caret to require), that the
  alpha conversion rounds so a copied picture does not drift darker, and where the honest limit is
  (eight-bit premultiplied storage cannot keep a colour at alpha 1). The gap list is explicit: files,
  HTML and drag-and-drop across the window edge are absent, with the reason they are absent.
- **Registered in the three places.** `.mdx`, `content-map.ts`, `sections.ts` — the clipboard page sits
  in *Primitives* after selectable text, shipping in *Reference* after testing.
- **Every fence compiled**, `98 pages, 0 stale`, `-p riode --test documentation_page_snippets` green.
  `ClipboardPayload` moved into the prelude while writing the page: the page could not show a reader
  matching on a payload without it, and a name a page must reach belongs where the page says it lives.
- **`40PropReference.mdx` — the fifteen it had never named.** `dsl-inventory.json` (below) made the
  page checkable for the first time, and the check found fifteen properties the table accepts and the
  page never mentioned: the six placement coordinates and `within`, the per-item `self-justify` /
  `self-place`, `span`, `share-rows`/`share-cols`, and nine viewport words (`scrollbar`, `snap`,
  `snap-offset`, `thumb-fill`, `handle`, `offset`/`offsets`, `sticky`, `no-keybinds`, `no-bounce`).
  They are rows now, under the sections they belong to. The page's own paragraph says what changed:
  the tables are complete rather than merely useful.
- **`37Fonts.mdx` gained an emoji section, and it says yes.** Colour glyphs landed the same day, so
  the page a reader would look at had to answer "can I use an emoji": yes, in three lines — register
  `riode::text::EMOJI_FONT`, name the family on the run, keep it out of prose. The two limits are
  stated with the same weight as the capability: 10 MB in the binary that references the face, and no
  per-cluster fallback, so `"hello 🚀"` in Inter still shapes the rocket to `.notdef` and needs a split
  run. Both are pinned by tests (`text::run_tests`), so the page and the code cannot drift apart
  quietly. *(Both limits are gone as of 2026-12-21: the machine's fonts are the default and selection
  is per cluster, so the page was rewritten rather than patched — see the `37Fonts` / `35FontFamily`
  diff.)*
- **Queued from features:**
  - [!] When drag and drop across the window edge lands, `79Clipboard`'s "what is not supported" list
    loses its third bullet, and the drag page gains the cross-window half — the two pages currently
    split one story.
  - [!] If files ever join the clipboard, the payload section stops saying "text or a picture" in three
    places on that page.
  - [ ] The SVG page, from `svg.md`: the tag has landed, so the page is writable from the tree.
    `<svg src=…>` for a file and an inline body for the small mark (which needs literal `w=`/`h=`, since
    they are the document's `viewBox`), the one rule a reader needs — a document SVG is painted as
    curves, so it is sharp at any size and the pen scales with the box — how `tint` is `currentColor`
    rather than a multiply (and why `<img src="x.svg">` is a compile error naming `<svg>`), and the list
    of what is *not* in it yet (gradients, clip paths, masks, a group's `opacity`, filters, `<text>`,
    in-document animation), each with the one-line reason. It also owes the test that pins the claim:
    `svg_tests::a_bigger_box_draws_the_same_picture_bigger`.
  - [ ] The plane page, from `canvas.md`, and now the first item in this queue because its feature has
    landed: `<plane camera=…>` with `navigation=`, `<node x= y=>` in world units, and the one rule a
    reader needs — everything inside is projected, everything outside is ordinary layout, so
    screen-space chrome is a sibling. `<plane>` and `use_camera` ship today, so the page can be written
    from the tree; the world-unit half of it waits on `<node>`. It also owes the sentence that says
    what a reader should *not* expect to configure (no raster ladder, no settle).
  - [ ] The activation note, from `perf-work.md`: one prop on the attribute reference and one paragraph
    on the events page. What a reader needs is the default and why it is what it is — a `click` fires at
    the press unless something in the press chain can take the press back, and the list of what that
    means is the whole teachable part: a drag or swipe handler, a selectable run, clickable content,
    `on:long-press`, `on:pointer-up`, a touch contact. Never either: the primary button only, an
    unclaimed press only. `activate="up"`/`"down"` are the two words for a box the rule gets wrong, and
    the note owes the sentence that it buys *no* frame — a click is painted by the frame that dispatches
    it, so what the press moment removes is the reader's own hold.
    - Gate: `input::activation_tests` is the set the page names, and its fences compile through
      `documentation_page_snippets`.
  - [ ] The icons page, from `svg.md`: `<Icon i="minus-sign" />` and the shorthand that is checked while
    compiling — the name is a literal the macro resolves during expansion against 4 497 stems vendored
    from `@hugeicons/static` 0.1.5 (MIT, © Hugeicons), so a typo is a build error printing the four
    nearest names (`mniuss` → `minus-sign`, …) instead of a blank box. `size` is the square the mark is
    drawn in and defaults to the set's own 24, so the 1.5 stroke lands where the designer put it; `tint`
    is what the document's `currentColor` resolves to; and a caller needs `IconProps` and `Icon_attr` in
    scope for the tag, which the generated component table cannot say.
    - Gate: `icon_probe::the_tag_resolves_the_name_at_build_and_mounts` is the test the page names, and
      its fences compile through `documentation_page_snippets`.

## The anchors page teaches placement, and the ref page stops lying, 2026-12-19

`spatial-refs.md` left the roadmap, so the page that was waiting on it was written rather than
queued. Two pages, and one of them was teaching a spelling the tree had already deleted.

- **`06Anchors.mdx` — rewritten.** It said "there are no `top`/`left` props" and "margins are the only
  offsets", which stopped being true when the six edge coordinates landed, and it had no answer at all
  for "centre this over that button, but never past the window edge". It now walks one ladder: `anchor`
  for "that corner, roughly", the six coordinates for an exact edge (a **position in the parent's
  frame**, not a CSS inward gap — so `left=10 right=90` is a box 80 wide), a handle's edge as the value
  that makes `left={start.right()} right={end.left()}` one sentence, and `within=` for the region. The
  five things about a reading that a first-timer gets wrong are stated where they are needed: the read
  is converted into the parent's frame for you; it happens in the same pass, and siblings are placed in
  dependency order, so writing order does not matter; two boxes reading each other is a reported loop;
  `bind-ref=r` moves the handle; and a read is not a notification.
- **`32ElementRef.mdx` — one table row corrected.** The read table offered `position()` / `center()` /
  `size()`, which the geometry surface had replaced with six coordinates, two extents and nine points;
  the row was a promise the compiler would refuse. The replacement says what a `Coord` is for — it is
  not a number, it is a number plus the box it came from, which is how a placement prop knows what must
  be placed first — and points at the anchors page for where those props live.
- **Every fence compiled.** `scripts/doc-snippets.py` regenerated three new fences
  (`documentation/snippets/06anchors.f0..f2.rs`) beside the rewritten hero, and
  `cargo test -p riode --test documentation_page_snippets` passes: 96 pages, 180 fences compiled in
  the façade. The site build itself could not run in the agent sandbox (node there dies on
  `GLIBCXX_3.4.3x` before Astro starts), so `pnpm build` is the developer's check.
- **Two claims the writing caught.** `w={handle.width()}` — the shape the `Extent` doc comment itself
  promised — does not compile: `w` takes a `Sizing` and nothing turns a reading into one, deliberately,
  because a size taken from another box's *measurement* feeds a layout result back into the pass that
  produces it. The doc comment and the page now both say so, and the gap is parked in
  `dsl-deferred.md`. The second: `Boundary` was reachable only at `riode::dsl::Boundary` while every
  other prop value an author writes sits in the prelude, so it moved there.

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

## The editable text run, 2026-12-16

`70EditableText.mdx` (slug `editable-text`, API group before `fill-stroke-radius`) is the page
`22SelectableText` was pointing at with nowhere to go. Its hero is one editable run with a live mirror
— `editable`, `single-line`, `max-chars`, `caret-fill`, `caret-theme`, `on:input` — compiled.

What it teaches that only the source knew: `editable` implies `selectable` (a caret needs a span); a
container writes the same facts through `text:` (`<g text:editable=true text:caret-fill={…}>`) while the
*handler* stays `on:input` on the run, because `text:` carries values and a handler is not one; and the
caret's four rules — phase reset on every input, never for a range or a pause, advanced by the observed
clock, one origin per run — with the 530 ms defaults. `CaretTheme` is `riode::text::CaretTheme`, and
`caret-fill` takes a stage list rather than a hex string, the same rule `selection-fill` has.

Two absences are stated rather than implied: there is no `text:on-input` and no `placeholder`. The
closure is that a controlled field is a component — `riode-widgets`' `Input`.

Compiled before writing, and the gate then caught the one fence I had written as a `let`: it is a
`const` now.

## The gate compiles the body too, 2026-12-16

`scripts/doc-snippets.py` no longer stops at `export const code`. It pulls every `rust` fence that is a
*program* — one whose first non-comment line is an item — into its own module, one per fence, and it
hashes the fence texts separately from the template: editing prose changes nothing, editing a fence
requires a re-run, and a stale copy fails with the page's name.

Numbers: 105 compiled modules from 55 (50 fences that no compiler had ever seen), 69 pages, 0 stale. Both
halves were proved by breaking them on purpose: renaming `key=` in `31KeyedFor` fails the hash check
naming the page, and `Paint::solids` in `05FillStrokeRadius` fails the build naming
`documentation/snippets/05fillstrokeradius.f1.rs`.

A fence that cannot stand alone says so in its first line — `// norun: <reason>` — and 38 do, almost all
for one of two reasons: it continues the code above (a `Listener` record, the `px`/`windowed` helpers on
the scroll page) or it is a shape rather than a program (a trait method with `…` in it, a marker whose
`new` is written elsewhere). The reason lives beside the code it is about, not in a table here, so it
cannot silently go stale.

What it caught on the first run is the argument for it: `use riode::Props;` did not resolve (the derive
was in the prelude and not at the crate root), `64Primitives`' passthrough example named
`GroupMarkerProps` with no import and passed `{/* … */}` as a child, and `67Accessibility`'s node outline
named `NodeId`, `Role` and `ResolvedRect` with no way in. Three pages, three spellings a reader would
have copied into a compile error.

Still open, and now the only half left: `NOT_COMPILED` holds thirteen *pages* whose hero names a crate the
façade does not depend on. Their bodies are hashed like everyone else's, so they cannot drift silently,
but a workspace crate that owns those eight dependencies is what would compile them.

## A view that never settles, 2026-12-16

Two pages, because the bug and its report live in different places. `38Components` gained `### What a
loop looks like` in its axes section: an axis reads state the child owns, a prop writes configuration
down, and wiring one into the other (`<Comp if @disabled { disabled=false } />`) flips on every pass.
`52PanicBoundaries` gained `## The frame that never settles` — the `Unstable` kind, the message quoted
as the terminal prints it, the 16-pass budget, the `detail` line per node, and the fact that repeats are
the count.

`52PanicBoundaries`' `kind` row also listed five kinds and the enum has six: `Unstable` was missing from
the table.

## A spacing prop is one field, and an arm restores, 2026-12-16

Two pages, one rule. `04MarginPadding` replaced "the side form" and "which declaration wins" with `## One
field, written in parts` (rank, a live part, and the fact that `p` takes a whole `Padding` while a part
takes a number) and `## An arm on a part states nothing when it is off` (4 at rest, 16 pressed, 4 again —
`padding_part_probe`, including the margin twin). `40PropReference` split the two spacing rows into four
(whole box versus part, per family) and gained `### Arms: a value composes, an arm restores`: the rule,
the write-order surprise that a base must come *before* its arm, the list of families that carry one, and
the three folds — `anchor` implies `absolute`, `axis=` implies clip/scroll/rubber-band, and `scroll` is a
node kind whose arm is refused.

Compiled before it was written, and two claims were corrected by doing so. A live flow field is **typed**
— `justify` takes a `Distribution` and `gap` a `Gap`, so a producer returns those, not a string or an
`f32`. And `overscroll` is not on the layout table at all: it is refused on `<g>` ("belongs to a scroll
viewport"), so it is taught as the viewport's arm rather than among the geometry ones.

## What an arm on a component tag writes, 2026-12-16

`38Components` gained `### What an arm on a component tag can write`, replacing a paragraph that had
gone stale: it listed `fill` among the names refused at the call site, which stopped being true when a
painted slot started riding the bag to the root. The section now states the destinations by name —
declared prop, painted slot, `w`/`h` as a gate, the seven margin parts as one live `Prop<Margin>`,
`x`/`y`/`z` and `absolute` as a re-resolved pose — and the one rule that matters, that an inert arm
states *nothing*, so the body's own `w` comes back rather than being overridden.

Compiled rather than read: a `Panel` with an `#[axes]` group, `expose!`d `open`, and one arm per
destination (`tint`, `fill`, `w`, `m`, `mx`/`mt`, `x`/`y`/`z`). The `bind_ref` refusal is quoted
verbatim, which is the one message the page needs to show. `absolute` also moved: it is a `Gate::Arm`
now, so it is taught as an accepted arm rather than a refusal.

The wart that stays a caveat: a name the geometry table does not list at all (`p`, `gap`, `align`) fails
in the marker lookup — ``cannot find type `p` in module `::riode_primitives::props `` — which names a
crate the author never wrote.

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
`riode-inspector`' own source, and it turned up more than a page's worth:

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
does not depend on `riode-inspector` — so its hero is hash-checked rather than compiled, which is the
honest cost of an opt-in crate.

## The accessibility page, 2026-12-16

`67Accessibility.mdx`, registered in the three places, and written against the code rather than the
intent — which changed the page's shape. What the code says:

- The three props are a **plain-data record** (`riode_core::a11y::Accessibility { role, label, tab_index }`)
  on the retained box, and the role vocabulary is eight words that map to AT-SPI names
  (`button` → `"push button"`), with the literal spelling and value form both compiled into the hero.
- `riode_a11y::sample_tree` projects it with absolute rects, `to_atspi` maps it, and `AtspiSocket`
  publishes one `GetItems` walk — **and no crate in the tree depends on `riode_core::a11y`**, so nothing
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

- `crates/riode/src/paint.rs` now re-exports `Blur` (from the primitives), `Mask` and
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
`primitives/vocabulary/src/lib.rs` (`width`→`w`, `align`→`place`, `text_shadow`→`glyph-shadow`, …) and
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
`crates/riode/tests/documentation_page_snippets.rs`. Sixty-five pages carry an example:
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

## The fence pass, 2026-12-16: every fence is compiled or says why

The gate could see fewer than half of the site's `rust` fences. It attempted one only when its first
non-comment line was an item or a tag, and skipped the rest *silently* — 80 fences on this tree were
never compiled and never said why. It now compiles what a fence is: an item as-is, a `view!` block as a
returned expression, statements above the tags as a body, a `let` chain and its tags as one view, tags
nested in Rust control flow as a view body, and rustdoc-hidden `# ` import lines un-hidden first. A fence
that still cannot stand alone carries `// norun: <reason>` in its own first line, which is where the
reader sees it too.

Ten page defects came out of the half that had never been compiled:

| Page | What the compiler said |
| :--- | :--- |
| `10Transitions` | `<g layout-motion="none">` lowered to `group::syntax::layout_motion::__prop!`, a module that did not exist — the attribute never compiled, and the word was refused only by a debug panic at build time. The grammar is a real one now. |
| `10Transitions`, `14Springs` | two ladders written as un-terminated expressions — `Transition::ease(0.25).linear()` one line after another is not a sequence |
| `16DragReorder` | `drag.value` read after `drag` moved into the tag; a `let` sitting between two sibling tags |
| `18Shadows` | a `glyph_shadow!` layer carrying a second colour, which the grammar refuses: one colour, layers of falloff |
| `32ElementRef` | two sibling tags in one `view!`, twice — a view has one root |
| `48Effects` | `ColorMatrix::from_str` with no `FromStr` in scope; `chain.parse::<ColorMatrix>()` says what the trait does |
| `60WhyRioe`, `63Hooks` | an unclosed `<case>` and an unclosed `<g>` |

## The track vocabulary is on the page, 2026-12-20

Two queued items closed together, because they were one job: `21AutoGrid` now teaches the whole surface
rather than the auto-column trick, and `07Alignment` teaches the two child-side props and the sharing
groups.

- **`21AutoGrid.mdx` — the model, then the words.** New sections: *The whole vocabulary, on two tags*
  (what each prop decides, then a row per track word — count, length, `fill`/`fill(n)`, `fit`,
  `fit(min)`, `fit(max)`, `clamp`, `min`/`max`, `repeat`), *The cells you did not list* (`auto-rows` /
  `auto-cols`, including why it takes one track), *Wrapping without a count* (`wrap="auto"` vs a stated
  count, and that writing both is a compile error), and *Why there is no `<grid>`*. Two facts got their
  own paragraph because a CSS habit misleads on each: **`fill` has no content floor**, and **`fit` names
  one of three readings** with the label-beside-an-input case for each end. The React table gained six
  rows (`fit(max)` → `max-content`, `clamp` → `minmax`, `auto-rows`, the transposed `<col>`, `wrap`).
- **`07Alignment.mdx` — the child side.** New sections: *One child that wants the end*
  (`self-justify`, `self-place`, `self-align`, and the two facts nobody guesses — a claim takes the
  line's leftover so the siblings do not move, and inside a track the share is the cell) and *Making two
  columns agree* (`share-rows`/`share-cols`: the parent resolves the group, a misnamed axis is reported
  rather than transposed, the group is as long as its longest member, and shared extents are not shared
  positions).
- **`40PropReference.mdx` — one row corrected.** The `w`/`h` row listed four size words; it now lists
  all eight and names `"min(…)"/"max(…)"` as the string form of `min-w`/`max-w`. **Superseded
  2026-12-22**: the row used to say the `clamp(…)` spelling was the function an expression calls
  rather than a string a list reads — `clamp` is a word in the string now, so the row, the bounds
  paragraph and `roadmap/dsl.md` all say the same thing.
- **Every fence compiled.** `scripts/doc-snippets.py` regenerated; `-p riode --test
  documentation_page_snippets` passes at 96 pages / 182 fences. Nothing on these pages was confirmed by
  eye — the demos are the developer's check.

## The component page teaches how a prop is declared, 2026-12-20

One queued item closed. `38Components.mdx` already taught `#[component]`, forwarding, the event
namespace and a hand-written grammar; what it never said is how a declaration *states* any of it.

- **One table for `#[prop(...)]`.** `default` (bare or `= expr`), `expand`, `expand` with `ns = "…"`,
  `ns` + `name`, and `grammar = …`, each with the one thing it does. The two routes are then put side
  by side: a record forwards a whole vocabulary and is declared on the record, `ns` + `name` adds one
  member and is declared on the argument — and the light route is named as what it is, so one callback
  no longer costs a record, a derive and a manifest row.
- **Neither route can shadow the other, and both refusals are quoted.** Two `#[prop(expand)]`
  arguments serving one namespace; a member the record declares and an argument claims. The messages
  are the ones the macro emits (`macros/src/engine/props.rs::served_namespaces`, the `twice` assertion
  in the record's dispatcher), not paraphrase.
- **The spelling rule, in all four places it is written** — the call site's attribute, `ns = "…"`,
  `name = "…"`, `default_ns = "…"` — with the fact that matters: each message prints the spelling to
  write, because one table (`riode_grammar::spelling::kebab_spelling`) produces both halves.
- **A painted slot on a component tag lands on the root.** `<Card shadow="…">` is not a prop the
  component declares and does not need to be; a plain prop it does not declare is still refused by
  name, and a conditional arm re-evaluates on the paint lane against the root
  (`primitives/macros/src/engine/component_arms.rs`).
- **Every fence compiled**; `-p riode --test documentation_page_snippets` green at 96 pages. Not
  verified by eye — the demos are the developer's check.

## The viewport page gets its four missing paragraphs, 2026-12-20

Four queued `08Scroll` items closed in one pass, because they were four paragraphs on one page and the
facts were already in the tree.

- **The bar, and why it fades.** The overlay's numbers, in a table: fades in over 0.2 s at 50% opacity,
  waits 2 s of idle *wherever the pointer is*, only a pointer **on the bar** holds it, thickens 8 → 11 px
  over about 60 ms, and the click strip is the hovered width plus the inset (15 px from the edge) so the
  band you can grab is the one you can see. The fact nobody guesses is the negative one: hovering the
  *content* does not keep the bar. Also said: **no style takes layout space** (`reserve_space` is `false`
  for all four, deliberately — AppKit's `legacy` bar reflows the page the moment somebody touches a
  trackpad), `Always` is full opacity with no fade, and `Hidden` still scrolls, which is why a click in
  the invisible strip does nothing.
- **One default for every viewport.** `set_default_scroller_style(style)` — a free function, not an
  `AppConfig` field, because the answer is a widget preference; call it before the first frame; it is a
  global, so a viewport that states `scrollbar` still wins. And where `Automatic` gets its answer: the
  *last scroll's* delta kind, written by the platform and by no app.
- **Correction carried into the page.** The item said X11's all-notched deltas make `Automatic` an
  overlay; the code says the opposite — `Notched → Mouse → Always`, a permanent bar
  (`primitives/src/scroll/style.rs::ScrollDevice::style`). The page states the real rule (continuous and
  unknown are overlays, a stepping device gets the bar that stays) and names `"overlay"` as the answer an
  X11 app states for itself.
- **The keys.** The one prose sentence became the whole table (arrow = one 40 px line, Option+arrow = a
  page, Page Up/Down, Space / Shift+Space, Home/End, ⌘+arrow = the ends) plus the two rules that make it
  liveable: only a key it actually scrolls with is consumed, so the rest bubbles; and a page's distance
  is 90% of a *measured* extent, so a page key bubbles in the first frame rather than travelling a
  fabricated 0.9 × 600. `no-keybinds` is stated as the one-line opt-out.
- **The wheel, and the finger.** New section: `precise=false` is a wheel reporting lines, `precise=true`
  is a touchpad reporting the finger's own distance (placed, not smoothed); a wheel is accelerated
  because one notch says nothing, with the numbers from `runner/wheel_accel.rs` — 5.5 notches a second
  is the flat point, the gain rises to 8×, it is inferred and never declared, it saturates, and it is not
  animation. `WheelInfo::release` is named as where the lift's speed comes from.
- **Every fence compiled**; `-p riode --test documentation_page_snippets` green. The bar's appearance was
  not checked by eye — that is the developer's.

## Queued from features

- [ ] **Document the mask vocabulary** — the paint-props page teaches `mask="…"` whole: corners and
  edges in percent of the box (so an outline follows a resize and a zoom), a bare number read as a
  percentage, `box(30%)` for a radius that follows its box, `polygon(…)` with three to twenty-four
  corners, `stroke(width, …)` as the distance to a pen's segments, `inset(…)` for a body inside its own
  box, and `dots(pitch, radius[, x, y])` — the one term whose numbers are logical px, because a lattice
  spacing is what a camera projects. Plus the three combinators folding left to right, and the one
  sentence on why a masked surface is the cheap shape: a mask is coverage evaluated in the same fragment
  as the paint, so it costs no target and no pass, and its edge is one device pixel wide at any zoom. The
  page has to state **both cuts** too — a node with no children is cut in its own surface stage, a node
  with children isolates and is cut over everything it produced — and that a mask which isolates costs a
  layer, which is why a silhouette is one leaf wherever it can be.
  **Source:** `coverage-shapes.md`, `primitives/grammar/src/mask.rs`.
- [ ] **Document the `riode` CLI workflow** — explain project initialization, linting, benchmarks, dev and release runs, LSP setup, and Flatpak packaging once the command behavior and manifest schema land. **Source:** `cli.md`.

## The last three feature pages, 2026-12-20

The queue is empty for the first time: every item `Queued from features` ever held has been written.
Three landed features got their page, and two of them were stale claims rather than gaps.

- **`50Performance` — boxes that are one draw.** The material-surface instance lane: a group of
  same-programme surfaces is one `pass.draw(0..6, 0..n)` over a slot array addressed by
  `instance_index`, and the planning op carries each member's placement. The page states the width of
  the rule honestly — what groups (a one-pass material surface, the *same programme* compared by
  address, disjoint bounds, a scissor that says nothing the box does not) and what refuses it (a pass
  that reads anything but its own uniforms, an underlay, a clip tighter than the box, a box an earlier
  rank claimed) — plus the two sentences that matter to an author: **styled separately is two draws**,
  and **nothing is ever declared**, because the predicate is inferred from `body`/`param_lanes`/`needs`
  (`command/batch/plan/key.rs::instanceable`). `PlanStats::instance_blocked` is named as the counter to
  measure your own scene with.
- **`67Accessibility` — what publishes the tree, and how focus works.** Two new sections and one stale
  claim removed. The claim was "no crate in the tree publishes it yet" — false since `atspi_host()`
  landed: one line on the app config, a backend thread, a snapshot published only when the tree differs,
  newest-wins so a busy frame cannot queue a backlog, `GetItems` from
  `/org/a11y/atspi/accessible/root` as the whole served surface, and teardown that removes the app from
  the bus. **Correction carried into the page:** the item said the feature is "forwarded by
  `riode-devkit`", but there is no such crate — it is `riode`'s own `a11y` feature, off by default
  because it opens a session bus (`crates/riode/Cargo.toml`). Focus got its own section: it is a
  *publication* the input router makes (`a11y::publish_focus`), read into the tree's `focused` field at
  build time, so a control cannot declare itself focused. The honesty note stays where it was and got
  sharper: the socket and the drain loop are proven headless, the bus only on a desktop that runs one.
- **`66Images` — one row.** `40PropReference`'s `shape` row now names the marker beside `rounded` and
  `squircle`, and says the value can be a `Shape` built in Rust (`shape=Shape::corners(…)>`,
  `Shape::squircle(12.0)`, `Shape` at `riode::paint`), which `05FillStrokeRadius` already taught.
- **Every fence compiled**; `-p riode --test documentation_page_snippets` green at 96 pages.

## The truth check: four audits, and the prose they broke, 2026-12-16

The gate proves a page's code *compiles*; it cannot prove the page *means* what the
compiled code does, and it cannot see a claim about behaviour at all. So the site was
audited against the tree by reading it: four passes over all 89 pages, each checking
every fence's names against the prop table, the handler list, the paint markers, the
element setters and the grammar parsers, then asking whether the prose around a fence
still describes what the code does.

Two mechanical sweeps ran first, because they cost nothing: every `Type::` name on the
site (161, all resolving or page-local) and every attribute spelling on every tag (37
apparent unknowns, of which 21 were prose and 16 were leaf text props the census had
not taught). That is the level the *names* are at — clean. The defects are one level
down, in what the sentences claim.

**What was wrong, worst first.** Two of the three most-used animation pages taught a
frozen box: `transform={Transform::from_rotation_degrees(angle.get())}` reads the
signal once at build, so the spinner on `13Playback`, the "gliding" example on
`09Signals` and the hero of `10Transitions` (a `Prop::when` x, which does not ride the
follower either) never moved. All three are producers or arms now — `move || …`, or
`if @hovered { x=240 }` — which is the shape `33DynamicProp` already warned about, on
three pages that had not read it.

`x_when` and `y_when` were taught as props on two pages; there is no such row, `x-when`
refuses with "cannot find type `x_when`", and the arm is the spelling. `40PropReference`
also claimed the snake event spelling parses (`on_click` is refused by name, `on-click`
with a second message), that `layout-presence` takes `"placeholder"` (it takes
`present`/`absent`, and `hidden` as an alias), and that `variations` is built with
`.weight(…)` (it is a `Variations::parse(…)` list). Its paint table was missing eight
of the fifteen markers — `stroke`, `mask`, `blend`, `glass`, `glass-tint`,
`squircle`, `superellipse`, `filter-chain` — which is why `05` and `48` each taught a
subset and neither taught the set.

Fifteen more one-line corrections, each verified against the source before the edit:
`color` takes `#rgb`/`#rgba` (the page said it did not) and a >24-bit integer is
refused rather than flattened; `italic` selects a face, it does not synthesise one;
`shadow` carries `inset`; `use_layout` takes the ref by value; `LIGHT.provide` takes a
signal; `drops` wants `f32` triples; `LineHeight` is not in the prelude; the wall delta
has no hook, so a timeout is `use_timeout`; `visibility` is a node flag, not a
compile-time decision; `.get()` on a child freezes it (`50Performance` did exactly
that); `m="16px 8px"` is `m="16 8"`, not `m="8 16"`; `--no-hot` is read by `run`, not
`parse_cli`; `Wrap` has three modes and no character mode; the panic ledger prints the
second occurrence and then powers of ten, not every tenth; and a Fluent id with a dot
reads as an attribute, so `t("mail-unread")` is the call the catalogue declared.

One page's claim was checked and *upheld* against a suspicion: `on:click={done.toggle}`
compiles, because a method path is called — it is a stored `Handler` value that is not.

The only code change is one re-export: `riode::image` listed `decode_image`,
`fetch_image`, `ImageLimits`, `ImageProcessor` and `Fetch` but not `fetch_image_with`,
which is the door `66Images` documents for a caller with its own transport. The module
now carries the whole remote surface.

## The gate has a second crate, 2026-12-16

Thirteen pages named a crate `riode` has no business depending on — five toolkits, the devtools
inspector, the wgpu backend — so the gate hashed them and compiled nothing, and those are exactly
the pages that drift.

`documentation/snippets-toolkits` is the crate that answers them. It is a workspace member but not a
default one: it shares the lockfile and the target dir, no `cargo test -p riode` or plain `cargo
build` reaches it, and the one command that does is

```bash
cargo test --manifest-path documentation/snippets-toolkits/Cargo.toml
```

It compiles the hero *and* every fence under it — the crate that answers the hero answers its
children too — so a toolkit page has no silent half left. Being compiled is the assertion, so the
test holds none. The script's table says *which crate* compiles
a page (`TOOLKIT_PAGES`) rather than only that one cannot (`NOT_COMPILED`, now just `00Setup`, whose
example needs an application's own root component).

Compiling them for the first time found four wrong heroes, five structurally wrong ones, and five
wrong fences. `libs-index`
read `power.percentage()`; a battery's percentage is on the device, not on the head. `libs/polkit` took
`unwrap_or_default` on a `String` prompt and put a bool where a text hole goes. `45Router` called `.call()` on a builder whose
route type never implemented `Route`, and its arms used the retired `<match>` tag. `46IntlUtil` never
imported `Locale`, and chained `.default_locale(…).detect()` — the contradiction `detect` exists to
undo. `44QueryStore`, `65Gestures`, `libs/display`, `libs/desktop` and `68Devtools` opened with several
roots, a control node as a root, a `<match>` without `on=`, or a `Page` that was never defined. The
fences taught `KeyCode::Space` (the variant is `KeyCode::Char(' ')`), iterated a `Signal<Vec<TrayItem>>`
with neither `.get()` nor `key`, tested a bool in an `if` arm where only an `@axis` is legal, and named
`AppliedProp`/`AxisReport`/`ComponentArg` with no import.

## Depth passes

## Reference integrity

    without an edit, and the twenty `text:` rows and the three group props are present.

## The handler slot, 2026-12-08

`on:` was the one namespace whose **meaning depended on the shape** of the value: `attr_value`
rewrote an `Expr::Field` into `move |_| (base).member()`. So `on:click={count.increment}` was a call,
`on:click={state.on_close}` was the same rewrite over a field that holds a `Handler` and died with
`E0599 no method on_close` — naming a method the author never meant to call — and `on:click={stored}`
was `E0277 expected Fn, found Handler`.

The rewrite is gone. One rule, and it is Rust's own: **an `on:` slot takes a closure.** No shape is
special; a method path is not a value, so Rust answers `E0615: attempted to take value of method`,
with the suggestion to call it. Two spellings follow from that rule rather than sitting beside it:

- a handler that ignores the event is `move |_| count.increment()`;
- a stored handler is forwarded through `Callback::callback` —
  `on:click={state.on_close.callback()}`, `on:click={on.click.callback()}` for the `Option<Handler>`
  a component received. `callback` borrows and clones, keeps the stored handler's `Propagation`, and
  an absent `Option` becomes `Handler::default()`, whose answer is `Bubble` — so an empty member
  never swallows the event.

An `IntoHandler` trait (accept the closure *or* the stored handler in one parameter) was written and
thrown away: `impl IntoHandler<E>` defeats closure inference, because Rust deduces a closure's
signature from a literal `Fn` bound and not through a blanket impl. `on:click={|_| ...}` stopped
compiling without a parameter type. `impl Into<Handler<T>>` fails the same way, and the `From` impl
it needs collides with core's reflexive `From<T> for T` (`E0119`).

The route that works is closure traits: `Handler<T>` implements `Fn(&T) -> Propagation`, so the slot
keeps the plain `Fn` bound a bare closure needs *and* takes a stored handler as the value it is —
`on:click={state.on_close}`, `on:click={on.click}`, `(h)(e)`. That is `#![feature(fn_traits,
unboxed_closures)]` inside `riode-core`; downstream crates need no gate, because *using* a type that
implements `Fn` is stable. `Callback<T>` is the second half: `Option<Handler<T>>` with the absence
folded in, so a record member the caller never declared is still a closure (empty answers `Bubble`),
which an `Option` can never be — closure traits cannot be implemented for a foreign type.

Three slots followed: the group's `on:` setters (unchanged signature), a component's handler argument
(`generate_setters` now takes `impl Fn(&E) -> R`, so a call site finally writes a closure there — it
could only ever take a `Handler` value before), and the text leaf's `on:input`/`on:click`
(`R: Into<Propagation>`, answer ignored because the edit has landed). Pinned by
`crates/core/crates/primitives/tests/handler_forward_probe.rs` (a forwarded handler fires, an absent
member bubbles, a `Stop` survives the forward) and by the unit tests in `input/handler.rs`.

Pages: `01ViewMacro` (the section is now "In handler position, the expression is a closure"),
`38Components` (the record names `Callback<T>` and forwarding is `on:click={on.click}`; the old
"a `Handler` is not an event value" paragraph is gone), `40PropReference` (the `on:` table says one
closure with one argument, plus the stored-handler sentence). ~60 examples across eight pages moved
to `move |_| …`; `scripts/doc-snippets.py` regenerated and both gates green.

## Two slots that offered a grammar they refused, 2026-12-08

`selection-fill` and `caret-fill` are stage lists (`Chain`), and the schema claimed a string grammar
for both while the lowerer handed the literal to a setter that wants a `Chain`: `<text
selection-fill="#3355FF55">` was `expected an Fn() closure, found str`. The page told the truth and
the table did not.

The grammar now parses the string: `stage_list` gained a `solid = <path>` field, so a colour literal
is one stage built at macro time from the colour grammar `fill=` already reads —
`Chain::collect([Solid::new(Color::…])])` — and everything else still falls through to the list, the
producer closure, or a value. Three spellings, one field:

```rust
<text selection-fill="#2563EB55" />                     // a colour, alpha included
<text selection-fill={[Fill::solid(Color::hex(0x2563EB))]} />   // the list it is
<text selection-fill={|geo: &Geo| Fill::solid(…)} />     // a stage the geometry shapes
```

A word the colour grammar does not know is now a **build** error naming the prop, the value and the
three spellings — instead of an unpainted selection at run time. Two things were needed beyond the
new arm: the parser peels a `None`-delimited `Expr::Group` before matching (a grammar macro's
`$($value:tt)*` arrives grouped), and the `stage_list` grammar carries the property's name so the
message can say which slot refused.

Pages: `22SelectableText` (the "will not compile" paragraph is gone; the colour is taught first), and
the two rows in `40PropReference`. Pinned by
`crates/core/crates/primitives/tests/text_selection_fill_probe.rs` — the string, the list, the producer,
and the container's `text:selection-fill` reaching the same row.

## A prop nobody could reach, 2026-12-08

`filter-chain` was a public row with no openable spelling: its marker type was not in scope at a call
site (the lowerer resolves a marker absolutely only for a name the schema gives a grammar to), and its
value wanted a `FnOnce() -> Vec<ColorMatrix>` rather than the `Vec` — a `Vec` cannot convert, because
`Vec<ColorMatrix>` is not a local type and the `IntoProp` impl would break the orphan rule.

It was deleted rather than repaired. `filter=` is the whole vocabulary: the CSS list
(`filter="grayscale, saturate 0.5"`) is parsed while compiling and **composes** its members into one
matrix (`b.compose(&a)`), and a value (`filter={ColorMatrix::saturate(0.5)}`) is the other spelling.
Two spellings of one door, and the row that had a third is gone from `40PropReference` and
`64Primitives`.

## A leaf paints, like a box, 2026-12-08

`LeafProps` has carried a `paint: LayerPaint` and a `clip` flag since the text work, and the `<img>`
builder exposed `fit`, `tint`, `src`, `bind_ref` and nothing else: `<img rounded=12>` was "no method
named `rounded`", and the answer was "wrap it in a `<g>` and clip it". A picture with rounded corners
is the first thing anyone asks of an image.

A leaf now takes the container's named paint props through `LeafBuilder::prop` — the same marker, the
same `apply_group` — and asking for one asks for the layer it runs on:

```rust
<img src="./avatar.png" w=48 h=48 rounded=12 />
<img src="./avatar.png" w=48 h=48 mask={Mask::new(MaskBox::new(24.0))} />
<img src="./avatar.png" shadow="0 4 8 #00000055" clip=true />
```

Two rules make it total. **The table decides**: a name with a grammar is a paint prop, and the
lowerer emits `::riode::dsl::LeafBuilder::prop::<marker>(…)` — through the trait, absolutely, so an
author imports nothing. **The leaf's own words win**: `schema::leaf_owned(tag, name)` names each
leaf's own setters (`fit`/`tint`/`src` on an image; `d`/`path`/`fill`/`stroke`/`dash` on a `<vec>`),
because `stroke` on a vector is the *path's* stroke and not a ring around the box.

A leaf prop was a value, not a producer, when this page was written: a leaf's paint carried no binding
table, so a closure was read once. **2026-12-08: it is a producer now** — `LeafBuilder::prop` keeps the
`Prop`, and `LeafProps::paint_rule` puts the bundle on the node as a `paint` binding, the rule every box
already had, so a live `rounded`/`mask`/`shadow` on `<img>`/`<svg>`/`<vec>` is one rule and no per-leaf
plumbing. Pinned by `leaf_paint_probe.rs`
(`a_live_paint_prop_is_read_on_the_drain_not_at_the_build`).

Pages: `66Images` gained "A picture is a leaf, and a leaf paints" (compiled), and `39Gotchas`' row
about ignored corners now says why. Pinned by
`crates/core/crates/primitives/tests/leaf_paint_probe.rs`.

## A face answers to the name it was loaded with, 2026-12-08

`App::config().font(name, bytes)` took a name and dropped it: only the bytes reached the shaping stack,
so `font-family` had to spell whatever the face's own `name` table says — a fact the call site cannot
see and the compiler never checks. The name is now declared where the bytes are registered, the way CSS
`@font-face { font-family: … }` declares one:

```rust
App::config().font("Commit Mono", include_bytes!("assets/commit-mono.ttf")).run(App);

<text fs=15 font-family="Commit Mono">"the declared name"</text>
<text fs=15 font-family="CommitMono">"the name table, same face"</text>
```

Two rules. **A declared name wins** where the `name` table spells the same string, because the caller's
word is the one their view writes. **Bytes loaded without a name declare nothing**: `load_font(bytes)`
still means "whatever this face calls itself", so a name nobody declared never silently resolves to a
face it does not belong to. `riode::text::load_font_named(name, bytes)` is the same declaration for a
host that loads at run time rather than through the app builder, and `AppConfig::fonts()` now carries
`(name, bytes)` pairs, so a host that hands bytes to the shaping stack itself hands the name along.

Pages: `35FontFamily` ("Register, then name") and `42AppEnv`'s config listing. Pinned by
`crates/primitives/src/text/mod.rs`'s `run_tests::a_declared_family_name_resolves_to_the_face_it_named`
(resolution reaches the collection through the declared name) and
`run_tests::bytes_loaded_without_a_name_declare_no_family`.

## A paint word's marker is the author's `use`, on a component tag too, 2026-12-08

`if @open { blur=8 }` on a component tag named `::riode_primitives::props::blur` — a path that does
not exist, in a crate the author never wrote — because the lowering hardcoded the absolute marker for
every arm. The table carries rows for `fill`, `stroke`, `shadow`, `rounded`; it carries none for
`blur`, `glass`, `tint`, which is why `<g blur=8>` spells them with a marker the file imports. The arm
now resolves its marker by that same rule, so the tag stops deciding:

```rust
use riode::paint::props::blur;          // `<g blur=8>` needs this import, and now `<Panel …>` does too

view! {
    <g w=200 h=100>
        <Panel if @open { blur=8 } />   // a word the table does not carry
        <Panel if @open { fill=0x27272A } />  // a word the table carries: no import
    </g>
}
```

Pinned by `crates/core/crates/primitives/tests/component_paint_word_arm_probe.rs`: the blur arm reaches
the root node's composite stage, and the control's `fill` arm lands on the surface without one. The
page `38Components` said "no marker import is needed" for `blur`; it now says which words the table
names and which ones the author's `use` names.

## Two decisions, and what they cost the pages, 2026-12-08

**The caller owns the surface; the box owns its inside.** A component tag states `w`, `h`, the margin
parts, `x`/`y`/`z` and `absolute` — and nothing about the inside of the box its body writes. So
`<Panel m=4>` merges over the body's margin and `<Panel p=4>` is refused, with the reason at the arm:

```
view!: `if @axis { p=… }` on a `Panel` tag: `p` is inner spacing, and inner geometry is the box the
body writes — a call site states the surface it owns (`w`, `h`, `m`*, `x`, `y`, `z`, `absolute`), a
declared prop, a painted slot, or an `on:` event. Write the condition where the box is written
```

`p`, `px`/`py`/`pt`/`pr`/`pb`/`pl`, `gap`, `gap_x`/`gap_y`, `anchor`, `aspect_ratio` and `position` are
refused by name, each saying what the box keeps. A component that declares a prop of one of those names
keeps its unconditional setter and loses the arm, which is what the message describes. Page:
`38Components`' "the name decides what the arm does".

**Nightly is the policy.** `Handler<T>`/`Callback<T>` implement `Fn(&T) -> Propagation` behind
`#![feature(fn_traits, unboxed_closures)]` — the only shape that makes `on:click={state.on_close}`
a value without breaking closure inference. `devenv.nix` pins `channel = "nightly"`, so this is stated
rather than implied, and the caveat that asked for the decision is closed.

## A path's colour is a binding, 2026-12-08

`<vec fill={tone} />` was a trait error — `Color: From<Signal<…>>` is not satisfied — while
`<g fill={tone} />` was a binding, so an icon that followed a theme had to be rebuilt through a
`<for>`/`if` arm or a component taking the colour as a prop. `fill` and `stroke` now take
`IntoProp`, and the leaf keeps the writes whose value is not yet known, exactly as a text run does:

```rust
<vec d="M 0 20 C 10 0 30 0 40 20 Z" fill={accent} />         // a Signal<Color>
<vec d="M 0 0 L 40 40 Z" stroke={edge} />                    // a Signal<Option<PathStroke>>
<vec d="M 0 0 L 40 40 Z" stroke="2 #111111" />               // the grammar still works
```

`into_leaf` installs one paint binding only when a write is live, and that binding restates the config
from its base each drain and reports `LeafDirt::Paint` — so the scene re-stamps the path with no
rebuild, and a static `vec` installs nothing. `d` stays a build-time value: a path that changes shape
is a geometry change, not a paint refresh (morphing is `vector_anim`).

Pages: `23VectorGraphic` ("a value or a producer"), which used to say the opposite. Pinned by
`crates/core/crates/primitives/tests/vector_paint_probe.rs`: a colour and a stroke each follow their
signal through the compiled scene, a `None` stroke removes it, and a static leaf carries no binding.

## Decisions that bind

- **An example is checked by building it.** `scripts/doc-snippets.py` generates
  `documentation/snippets/` and the test that compiles it; the page's own template is hashed into that
  test, so a page that changes without the script being re-run fails the build with the page's name.
  Edit the page, run the script, fix what stops compiling. A page whose example needs a crate the
  façade does not depend on is compiled by `documentation/snippets-toolkits` instead, and the script's
  `TOOLKIT_PAGES` table names which crate; there is exactly one page the gate does not compile
  (`00Setup`, which needs an app's own root), and it is in the table with its reason — never silently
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

## The stroke clauses, 2026-12-22

Two pages, because the feature is one sentence with two halves and each half belongs where a reader
meets it.

- **`23VectorGraphic.mdx` §"Dashes, phases and caps"** — the spelling. A table of the three clauses with
  their SVG names (`stroke-dasharray`, `stroke-dashoffset`, `stroke-linecap`), one compiled fence with a
  solid, a dashed, a phased and a dotted run, and the three sentences that are the actual teaching:
  there is no `dotted` keyword (the cap *is* the dot's diameter, and a span of exactly zero is refused
  because it paints nothing), a cap only exists on an open path, and a box cannot dash. The props table's
  `stroke` row said "a dash pattern has no attribute" — that is now the opposite of the truth, so it is
  corrected in place.
- **`05FillStrokeRadius.mdx` §"A dash is a path's, not a border's"** — the *why*, on the page about
  borders, because the question arrives there: a box's stroke is a signed distance field, a distance has
  no length to walk, and the compile error names `<vec>` rather than failing silently. Two React-terms
  rows added (a dashed border, `stroke-dashoffset`).
- Both fences compiled (`python3 scripts/doc-snippets.py`, 102 pages / 194 here) and
  `-p riode --test documentation_page_snippets` passes. Nothing on either page was confirmed by eye.

## The table page, 2026-12-22

The queue's last item, written. `missing-features.md` stopped calling a data grid a gap on 2026-12-21 —
a table is one `<row>` that owns its tracks — and `roadmap/table.md` p3 decided the concept is documented
rather than shipped as a component. What was missing was the page, and it belongs on `21AutoGrid` rather
than on a page of its own: a table *is* the track list, and a second page would have to teach `cols` a
second time.

- **`21AutoGrid.mdx` §"A table is a `<row>`"** — the section a reader who searched for `<table>` lands on,
  placed directly after "Why there is no `<grid>`" because the two questions arrive together. It is one
  compiled fence (the header as the first line of cells, the body in a `for`, `auto-rows=40`) plus a
  table of the HTML tags with no counterpart here: `<tr>` is "nothing, three cells fill a line",
  `<th>` is "the same cell as any other — a header is a *position*, not a tag", `colspan` is
  `span=(2, 1)`, `position: sticky` points at the three-quadrant viewport in `08Scroll`. The two
  sentences that are the actual teaching: why no element per row (a `<tr>` exists so a `<td>` has
  somewhere to sit, and placement is a cursor), and that the only thing a table needs is the *list* —
  the live-`cols` section above, not a component.
- **The owed navigation sentence** is on the same section, which is where it was filed (`table.md` p3):
  focus follows declaration order, which for a table is left-to-right then top-to-bottom, so the keyboard
  walk and the reading order agree without being declared twice — `pack="dense"` is the one thing that
  can move a cell off it, and the run reports the divergence rather than leaving a focus ring to find it.
- **The fence is compiled, not waived.** `python3 scripts/doc-snippets.py` regenerated (102 pages, 192
  compiled here) and `-p riode --test documentation_page_snippets` passes. Writing it caught one thing
  the macro refuses: a `for (a, b, c) in rows` tuple pattern is an "unsupported child node", so the
  example indexes the row instead. Nothing on the page was confirmed by eye — the demo is the
  developer's check.

## The questions.md audit, 2026-12-23

The same pass removed the React framing from the site: the "In React terms" closing section on
every concept and toolkit page, the `coming-from-react` page and its registry entries, the
React-vs-riode scaffolding in the overview's "one idea", and the stray comparisons in hooks,
testing, routing, devtools, lifecycle, scroll and overlay prose. The framework comparison page
keeps gpui and dioxus. riode's own model now leads every paragraph; web-platform comparisons
(CSS, `display: none`, IntersectionObserver) survive only where they carry meaning. One caveat:
`pnpm build` of the site could not run in the agent sandbox (pnpm's build-script approval for
esbuild), so the registry edits (`sections.ts`, `content-map.ts`) are verified by the doc-snippets
gate and by hand, not by a site build.

`questions.md` is a 300-question review plus ~40 per-page additions, written against an older
build. A pass flipped the 17 numbered questions the current pages already answer (emoji, video,
popups, layer shell, drag in and out, frozen quadrants, the compile gate — each tick now names its
page). What the review found that is still genuinely open, in the order a reader would trip on it:

- [x] **A glossary page.** `85Glossary.mdx` — the three identities (element, mount, placement) and
  the words on the tree, state, frame and shell, registered in the Reference group.
- **A feature inventory** — the one page that says what riode does and does not do
  (`missing-features.md` is repo-internal and not a page).
- **Stability labels, and a migration story** — nothing on the site says what is settled versus
  early API, and the breaking changes of the last weeks (units, props, control flow) have no
  migration notes. The `!` commits in the git log are the raw material.
- [x] **A feature inventory.** `86Inventory.mdx` — what riode does and does not do, per area, in
  plain language; sourced from `missing-features.md` but written for a reader, so the two must be
  re-checked against each other when either moves. (Question 5 of the review.)
- **Setup completeness**: `00Setup` gained "What the machine needs" (Vulkan driver, GStreamer for
  `<video>`, both failing with a message). Still missing: binary/install size guidance — that needs
  a measured release build, not a claim.
- **Primary selection** — `79Clipboard` covers text/markup/images/files; the Linux primary
  selection half of question 254 is still undocumented.
- **Window title/size beyond the first frame** — minimum size and the window icon
  (question 281) are not on `82Windows`.
- [x] **The per-page review questions with a known answer** — twenty now live on their pages
  (fragments and comments in `view!`, the one box model, culling, display-scale change, the no-GPU
  message, state near readers, keyed filter/sort, `use_async` cancellation, the global keymap,
  `text:wrap` on owned runs, library-bundled fonts, keyboard selection, the numeric pre-write hook,
  alpha-on-fill, pinning between two edges, portal-anchored tooltips, pinch drift, `@pressed` until
  release, hit-and-clip, scoped shortcuts, a11y role/label, named slots as absent) and their ticks
  in `questions.md` name the page. What remains there are the `?!` questions with no answer yet —
  real gaps (anchor preservation on inserts, keyboard reorder, conditional fetch, image from raw
  pixels, outside-click popup dismissal, route query/fragment, virtualized row state) or real
  absences, and the pages should say so when the framework does.

Not docs work, and deliberately not queued here: the marketing/GEO/blog plan at the end of
`questions.md` is a launch plan, not a documentation pass.
