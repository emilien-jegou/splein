# caveats.md — what was accepted rather than solved

Every item here is a shortcut, a claim that is weaker than it sounds, or a defect found while doing
something else. They are recorded because the alternative is rediscovering them: each one names the
tree, why it is that way, and what would retire it. Nothing here is a plan for a feature — the feature
files own those — and an item leaves this file when the code makes it untrue, not when it is re-read.

The flags, the tags and the item shape are `roadmap/status.md`'s. One extra convention: an item may
carry a **Claim** line, which is the sentence a commit message or a report said, so a later reader can
see where the overstatement came from.

## What stands verified (2026-12-16, this branch)

`cargo check --workspace --all-targets` is clean; `cargo test` over `riode-core`, `riode-elements`,
`riode`, `riode-input`, `riode-widgets` is **1116 passed, 0 failed**. The five spellings this turn
added are each pinned by a named probe: `component_box_gate_probe.rs` (a component-tag size arm),
`axis_default_probe.rs` (`#[axe(default = …)]`), `padding_part_probe.rs` (a live spacing part and an
arm on it), `gated_value_probe.rs` (a one-value prop's arm, and a size arm crossing the whole pipeline), `unstable_frame_probe.rs` (a frame that
cannot settle reports once), `composed_context_probe.rs` (a `Prop::when` over a `Ctx<T>` answers the
nearer of two providers, so composing does not snap a context read to the wrong node),
`viewport_probe.rs` (a stated band reaches the style through `GroupDef` and the box carries no
group-layout binding at all), `axis_tests::a_reader_edge_dies_with_its_reader` (the reader edge is
weak, so an unmounted consumer leaves nothing behind) and `conditional_setters_probe.rs` (every one of
the forty-one `GATED` names — plus the two sizes — is called under `always()`, the count is asserted
against the table, and an arm that returns without reading the gate panics). Two flake-shaped items
left by being attributed rather than re-run: the boundary tests read *their own* run's incidents
(`with_run`, so a neighbouring `#[should_panic]` test can no longer decide the answer), and an axis
default's capture error carries a generated `#[doc]` naming the axis and the remedy. The last bug in
this file left by being *fixed* rather than reframed: `<text blend>` wrote a field nothing read — the
mode now lives in `TextConfig` and is translated onto the leaf's paint bundle, so the run paints into a
layer that lands with it (`text_blend_probe.rs`: `normal` asks for no layer, `multiply` lands one, and a
producer follows the signal, and a container's `text:blend` reaches the runs it builds). That bug was
the one member of a class — a prop accepted and never read — so the class got swept: every field of
`TextElement`, `LeafProps`, `GroupElement` and `GroupDef` was grepped for a read outside its own setter,
and the three that looked suspicious (`font_id`, `fit`, `timeline`) each resolve on a path the count does
not show (`base_config`, `ImageConfig`, `scroll_timeline`). Two rules that were documented rather than
enforced became impossible instead: a paint rule has no door that resolves it without naming the
subscriber that watches it (`NodeBindings::inner_paint` takes one and pushes the guard itself), and
`Prop<T>: Default` is opt-in through `PropIdentity`, so a slot whose default is not its identity fails
to compile rather than inheriting the lie. The failures below are ones the probes do **not** cover, and none of them
is a regression from this turn's work.

Two sweeps back that up, and they are cheap enough to repeat. Every `*_probe.rs` and `*_tests.rs` named
in `roadmap/*.md` was checked to exist (one stale name found: `dsl-deferred.md`'s row credited
`exposed_condition_probe.rs`, which is gone — corrected to the file that pins the same behaviour today),
and every symbol the files lean on (`expose!`, `AxesGroup`, `Axis::is_set`, `Prop::{when,peek,combine}`,
`GroupElement::{gated,arm_or,arm_part}`, `SurfaceGate`, `report_unsettled`, the `GATED` flag) was
grepped. **Existence is not behaviour**: a probe file that contains the right test name can still assert
the wrong thing, so the sweeps say "nobody renamed a file out from under the ledger", not "the claim is
true".

## p1 — wrong today

- [ ] 🧱 **Two unstable language features are now in the public type surface** — `Handler<T>` and
  `Callback<T>` implement `Fn(&T) -> Propagation` behind `#![feature(fn_traits, unboxed_closures)]` in
  `riode-core`, because that is the only shape that makes `on:click={state.on_close}` a value without
  breaking bare-closure inference (the `Into` route was measured and cannot). The consequence is that
  the workspace builds on nightly by policy, not by accident: a stable toolchain now fails on the
  `riode-core` root, and `Handler` cannot be moved out of core without moving the impls with it.
  - Why: the alternative — `impl Into<Handler<E>>` parameters — cost `|_| …` closures their inference
    and needed a bridge call at every forward, which is the shape the DSL was being cleaned up to
    remove.
  - Where: `crates/core/riode-core/src/lib.rs` (the gate and its reason), `input/handler.rs`,
    `roadmap/documentation.md` ("The handler slot").
  - Gate: either the project states nightly as its toolchain (README / `docs/`) and this item leaves,
    or `rust-toolchain.toml` pins stable and the impls go.

- [ ] 🧱 **`cargo lint` has not run on this branch** — every commit this session used `--no-verify` on
  the owner's instruction ("we will fix lint after all tasks are complete"), so module boundaries, the
  250-code-line budget, responsibility headers and Clippy regressions on ~2000 changed lines are
  unmeasured. The tree already carries 70 `unnecessary qualification` warnings, two of which this
  session fixed in passing.
  - Why: the lint gate is the only thing that notices a module growing past its budget, and by the
    rule's own counting (blank and comment lines excluded) four files this branch edited are over 250
    code lines: `group/mod.rs` 1216, `reactive/prop.rs` 406, `runtime/scheduler.rs` 479,
    `dsl/surface.rs` 330, and `dsl/axis.rs` 300. Whether they are baselined is exactly the question
    nobody has asked since the gate stopped running.
  - Where: `docs/riode-lint.md` (R2), `.agents/skills/riode-lint.md`.
  - Gate: `cargo lint` exits 0 on the branch, and the two warnings this session introduced are gone.

- [ ] 🧱 **`selection-fill` and `caret-fill` are marked `LITERAL` and refuse a literal** — the schema
  table says both carry a string grammar (`text_literal` names `selection_fill` and `caret_fill`), and
  the lowerer does not: `<text selection-fill="#3355ff55" />` and `<g text:selection-fill="#3355ff55">`
  both fail with "expected an `Fn()` closure, found `str`", because the setters take
  `impl IntoProp<Chain>` and a `&str` is not a `Chain`.
  - Why: two halves of one promise disagree, and the page that tells the truth (`22SelectableText`
    says the literal "will not compile") contradicts the table a future page would be written from.
  - Where: `riode-elements/schema/src/lib.rs` (`text_literal`), `riode-elements/src/text/setters.rs`
    (`selection_fill`, `caret_fill`), and the value parser's "parse these two slots even when not a
    literal" branch.
  - Gate: either a `&str` converts to a `Chain` at those two setters, or the two rows lose `LITERAL`
    and the schema stops offering a grammar the compiler refuses.

- [ ] 🧱 **`filter-chain` is a row only a producer reaches** — `<g filter-chain={vec![…]} />` fails
  (`Vec<ColorMatrix>: IntoProp<Vec<ColorMatrix>>` is not satisfied); the prop wants a
  `FnOnce() -> Vec<ColorMatrix>`. `filter="grayscale, saturate 0.5"` is the spelling that works, and it
  lowers to this row.
  - Why: a public prop whose obvious spelling is a trait error is a trap, and the reference page now
    has to apologise for it instead of describing it.
  - Where: `riode-primitives/src/props.rs` (`FilterChainProp`), `IntoProp` impls in
    `riode-core/src/reactive/prop.rs`.
  - Gate: a plain `Vec<ColorMatrix>` converts, so `filter-chain={vec![…]}` compiles, or the row is
    `#[doc(hidden)]` because `filter=` is the only door.

- [ ] 🧭 **A leaf carries a paint bundle its tag cannot reach** — `LeafProps` holds `paint: LayerPaint`
    plus `clip`, and its own doc comment says a leaf's `rounded`, `shape`, `clip` and `opacity` are
    "this one field plus the flag beside it". The `<img>` builder exposes `fit`, `tint`, `src`,
    `bind_ref` and nothing else: `<img rounded=12>` is "no method named `rounded`", while `<img clip>`
    compiles.
  - Why: rounding a picture is the first thing anyone asks of an image and the answer today is "use a
    `<g>` and clip it", which the gotchas page states as a rule rather than as a gap.
  - Where: `riode-elements/src/image/mod.rs`, `riode-core/src/dsl/leaf.rs`.
  - Gate: `<img rounded=12>` compiles and crops its corners, the same way `<g rounded=12>` does.

- [ ] 🧱 **`layout-presence`'s error text promises a word that does not parse** — the enum grammar
    reads `present`, `absent` and `hidden`, and its `enum_prop!` message lists `present`, `absent`,
    `placeholder`. `LayoutPresence` has two variants, so `placeholder` was retired from the type and
    left in the message.
  - Why: an error message is documentation that arrives at the worst moment, and this one tells the
    reader to write something the same parser will refuse.
  - Where: `riode-elements/src/group/syntax/flow.rs` (the `layout_presence` message).
  - Gate: the message names exactly the words the arm above it accepts.

- [ ] 🧭 **`App::config().font(name, bytes)` ignores its name** — the parameter is `_name` and only the
    bytes are kept, so the family a `<text font-family="…">` must spell is the one inside the face's
    own `name` table, not the string at the call site. `35FontFamily` taught it as "loaded as bytes at
    startup and selected by family name", which reads as if the argument registered the name.
  - Why: a wrong family name renders with the fallback face and no error, so the one place the mistake
    is decidable is the API — and it discards the fact.
  - Where: `riode-core/src/app/config.rs` (`font`), `riode-elements/src/text/shape.rs`
    (`FontFamily::named`).
  - Gate: either `font` registers the alias it is handed (and `font-family` may use it), or the page
    says the face's own name is the only spelling and the parameter is documentation-only.

## p2 — the shape is knowingly unfinished

- [ ] 🧱 **Two conditional-layout mechanisms still exist** — `Conditional<T>` lists (`x`/`y` only) and
  `GroupPropEntry.active` for painted slots. The third — the `conditional_layout` action list that carried
  ~19 names — is deleted (2026-12-16), with 41 `_when` twins gone and every layout name composing its arm
  in the setter instead.
  - Why the two that remain are not laziness: `x`/`y` keep the list on purpose, because `transition=`
    reads each gate separately to animate it opening and closing — a composed prop cannot hand that
    structure back. Painted slots compose through `prop_when`, which is the only mechanism that never
    merges a part.
  - Where: `elements/src/group/mod.rs` (`type Conditional`, `conditional_x`/`conditional_y`),
    `elements/src/group/mod.rs` (`prop_with_condition`), `core/src/dsl/props_when.rs`.
  - Gate: `rg "conditional_layout|push_conditional_layout"` finds nothing (**met 2026-12-16**); the pose
    pair either learns to read a composed prop's gates or the animated-gated-motion property is decided
    away, and the painted slots join `gated`.

- [ ] ⚡ **An arm makes the whole field dynamic, including the parts around it** — `arm_part` and
  `arm_or` return `Prop::dynamic` whenever a gate is in force, so `p=4 if @pressed { p=16 }` evaluates
  a closure per group-layout drain and forces the binding to exist. The condition *is* live, so some
  closure is unavoidable; what is avoidable is the static base travelling through it.
  - Why: it turns every gated box into a per-frame evaluation, on a path (`update_group_layout`) that
    already compares eleven fields for change.
  - Where: `elements/src/group/mod.rs` (`arm_part`, `arm_or`, `resolve_aux`).
  - Gate: a measurement — build time and per-frame cost of a `g` with one gated spacing prop against
    one with the same value unconditional. Only worth doing if the difference shows.

- [ ] 🧭 **A component tag accepts seven geometry names and refuses four** — the wrapper's surface
  setters cover `w`, `h`, `m`/`mx`/`my`/`mt`/`mb`/`ml`/`mr`, `x`, `y`, `z` and `absolute`, each with
  its arm. It has no `p`, `gap`, `anchor`, `aspect_ratio` or `position`, so `<Comp p=4>` is a setter the
  component does not have while `<Comp m=4>` is one it does — a margin the call site owns and an inner
  spacing it does not.
  - Why it is filed rather than closed: `p`/`gap` are *inside* the box the body states, so letting the
    call site write them is a semantics decision (does a caller own a component's inner spacing?), not a
    missing line. Until it is answered, the asymmetry should be visible rather than discovered.
  - The `SurfaceGate`-as-one-field-per-dimension part of this item is **answered and closed**: a box has
    exactly two sizes, so two `Option<SurfaceGate<Sizing>>` *is* the whole set rather than a shape that
    would grow a third field; everything else composes its arm through `SurfaceProps::gated` and needs
    no stored gate.
  - Where: `core/src/dsl/surface.rs` (`SurfaceProps`), `macros/src/engine/props.rs`
    (`surface_setters`, `geometry_setter_defs`).
  - Gate: the owner answers whether a call site may state a component's inner spacing; whichever way,
    the setter list and the answer say the same thing.

- [ ] 🧭 **An accessibility declaration is recorded and published by nobody** — found 2026-12-16 writing
  `67Accessibility.mdx`. `role`, `label` and `tab-index` land in `riode_core::a11y::Accessibility` on the
  retained box, and `riode-a11y` can do the rest of the job — `sample_tree(arena, root)` projects the
  declarations with absolute rects, `to_atspi` maps them onto AT-SPI's shape, and behind the `atspi`
  feature `AtspiSocket::register` + `AccessibilityExtension::on_change` publish them. **No crate in the
  tree depends on `riode-a11y`**, so nothing samples the arena and no client is told anything.
  - Why it matters: this is the one surface where doing nothing looks exactly like working, and the
    declaration compiles, so a developer has no signal at all.
  - Two smaller gaps in the same record: `disabled` and `selected` are interaction state (`@disabled`/
    `@selected`), not part of `Accessibility`, so no client hears "unavailable" or "checked"; and the
    socket exposes exactly `GetItems` (`EXPOSED`), so relationships — labelled-by, member-of — are absent
    rather than empty.
  - What would retire it: an engine (or app-shell) owner calling `sample_tree` after each build and
    re-publishing from `on_change`, with `disabled`/`selected` added to the declared record beside the
    other three.

- [ ] 🧭 **A `<vec>`'s colour is a value, not a live prop** — found 2026-12-16 while compiling the
  `23VectorGraphic` example. `VectorElement` holds `fill: Color` and `path: Option<Arc<PathData>>` as
  plain fields, with `d(&str)` and `fill(impl Into<Color>)` as build-time setters, so
  `<vec fill={signal} />` is a trait error (`Color: From<Signal<…>>` is not satisfied) while
  `<g fill={signal} />` is a binding. A caller who wants a themed icon therefore rebuilds the leaf —
  a `<for>`/`if` arm, or a component taking the colour as a prop — which works, but it is the one
  painted leaf whose colour cannot follow a signal the way every other surface can.
  - Claim: "`fill` and `stroke` are live props you can recolour or animate" (`23VectorGraphic`), which
    is true of the *element tree* (a rebuilt leaf recolours) and not of one node.
  - What would retire it: `fill`/`stroke` becoming `IntoPropValue` at the leaf's setter, the same way
    paint props are — then the sentence and the code agree without a rebuild.

- [ ] 🧱 **The gate compiles *programs*, and half the site's fences are not one** — measured
  2026-12-16, across both crates. The site carries **281 `rust` fences**: 102 are heroes, **63 more
  compile** as modules (54 in the façade crate, 9 in the toolkit crate), **88 say why they do not** in a
  `// norun: <reason>` first line, and **130 are skipped by shape, silently** — the first non-comment
  line is a `let`, an expression, or a mix of statement and tag that cannot be wrapped without deciding
  which half is what.
  - What the compiled half caught, and what it says: five page defects from the JSX wrapping (a colour on
    the second shadow layer, `@wide` which is not an engine axis, a `Shape` imported from the wrong path,
    two unclosed `<text>` tags), plus `KeyCode::Space` — which does not exist, the variant is
    `KeyCode::Char(' ')` — a `<for>` over a `Signal` with no `.get()` and no `key`, and an `if` arm tested
    with a bool where only an `@axis` is legal. The silent 130 are where the next one lives.
  - Why the rest is skipped: a `let` sequence continues the code above it, and inventing the values it
    names is writing a program the page did not. Where that is what a fence means — a ladder rung whose
    subject is the handler, not the signal it writes — the fence says so in its first line.
  - Where: `scripts/doc-snippets.py` (`ITEM`, `NORUN`, `body_fences`) and the fences.
  - Gate: the silently-skipped count falls toward zero — every remaining fence either compiles or carries
    a `norun:` reason of its own.

- [ ] 🧱 **Nineteen `libs/` pages have no hero at all, so nothing about them is compiled** — they carry
  only fences. They are hashed (`pages.rs`, hero hash `0`) so an edit is caught, and that is the whole
  check: a page that teaches a spelling the crate refuses fails nothing.
  - Why: `libs/bluetooth`, `libs/color`, `libs/intl`, `libs/system` and fifteen others are the reference
    for their toolkit, and the reference is unverified.
  - Where: those pages; `documentation/snippets-toolkits` is the crate that can compile them.
  - Gate: each gains an opening example — one complete program per page, compiled — or the page stops
    being a reference and becomes a table of signatures that names no code.

- [ ] 🧱 **A refused arm name on a component tag fails in the marker lookup** — found 2026-12-16
  documenting the arm's outcomes. `if @axis { … }` on a component tag accepts a declared prop, a marker
  (a painted slot), `w`/`h`, the seven margin names, `x`/`y`/`z`, `absolute`, `bind_ref` and the `on:`
  events; every *other* name — `p`, `gap`, `align` — falls through to the marker lookup and reports
  ``cannot find type `p` in module `::riode_primitives::props` ``, which names a crate the author never
  wrote and says nothing about arms. The named refusal already exists and is already good
  (`` `bind_ref` is an identity rather than a value ``), it just is not reached for names the geometry
  table does not list at all.
  - Why: the message is the whole of what a user gets, and it points at the wrong layer. `p` is a real
    attribute of a `<g>`; only *the arm* is refused.
  - Where: `crates/core/riode-core/macros/src/engine/props.rs` (`attr_dispatch`'s terminal arm, reached
    only for `Gate::None` names in `geometry_setter_defs`).
  - Gate: `if @axis { p=8 }` names the arm and the reason, in the words `bind_ref` already uses.

- [ ] 🧱 **`riode_grammar!` works, but only in one crate shape** — found 2026-12-16 writing
  `38Components`' grammar section, by building it. The kit itself is sound (its own `kit_probe`
  asserts both doors), and the wiring a page can teach compiles: a grammar in crate A, a
  `#[component]` argument `#[grammar(a::accent)] tint: Option<Accent>` in crate B, `<Card tint="coral" />`
  at the call site, and `` `accent` has no word `tangerine` — expected one of: `coral`, `teal` `` for a
  word nobody declared. Three edges are not documented anywhere a reader would survive:
  - **The grammar and the consumer must be different crates.** `#[grammar(crate::accent)]` and
    `#[grammar(super::accent)]` both fail with rustc's "macro-expanded `macro_export` macros from the
    current crate cannot be referred to by absolute paths": the derive emits `path!($v)` and any path
    with a `::` is absolute. A grammar declared beside the component that uses it is unspellable, and
    a single-ident path is *reserved* — it means a framework grammar, resolved through
    `$syntax::<name>::__prop!`.
  - **A `#[props]` record field's name doubles as a marker type.** `apply_to` emits
    `builder.prop::<#field>(value)`, so a field called `tint` fails with "cannot find type `tint`", and
    a `#[set]` field is the only escape — which is `IntoProp`-shaped, so it does not accept a grammar
    literal. An ordinary grammar-carrying argument therefore belongs on the component, whose generated
    setter takes the value directly.
  - **A component or record at a crate root module fails to compile.** `#[component]` emits
    `#[macro_export] macro_rules! X_attr` plus `pub use X_attr;` and the derive does the same for
    `XArgs_attrs`; at the root module the two land in one scope and collide ("defined multiple
    times"). Every framework component lives in a submodule, so nothing in-tree ever hit it.
  - Why: each edge is a message a user meets and cannot act on, and the page can only teach the one
    shape that works.
  - Where: `crates/core/riode-grammar/macros/src/render.rs` (the absolute path), the `#[props]`
    derive's `bundle_apply.rs` (the marker name), `props_bundle.rs` and the `#[component]` macro (the
    root-module collision).
  - Gate: a grammar declared in the same crate as its consumer resolves, or the page says why not.

- [!] 🧱 **The unsettled report tells you which drain, and nothing more** — a frame that cannot settle
  is stopped at its budget and filed once, but the requeue keeps the loop alive: the frame pays 16 drain
  passes before layout (8 after) forever, and the incident's count grows each frame without limit.
  **The diagnosis half landed 2026-12-16**: the row now names the drain that stopped ("before layout" /
  "after layout"), so two different loops no longer collapse into one line. What is left is damping,
  which is a decision rather than work: either the engine denies a known-unstable signature its passes
  for the frame after the first report, or it keeps paying them and the report stays a diagnosis.
  - Why deferred: "one row instead of silence" was the goal and it is met; a view that spins still
    spins, and which of the two remedies is right depends on whether the owner wants the engine to spend
    a bounded budget forever or to stop re-trying a loop it has already named.
  - Where: `core/src/runtime/scheduler.rs` (`report_unsettled`, both call sites).
  - Gate: the owner picks damped or undamped; the diagnosis half needs nothing more.

- [ ] 👁️ **No page was written for any spelling this branch added** — the five DSL changes are queued
  in `documentation.md` (component-tag size arms, `#[axe(default)]`, spacing parts and their arms, the
  live `overscroll`/`is_overlay`/`isolate_children`, and the unsettled report). Sixteen pages' worth of
  queue, none of it written.
  - Why: a spelling nobody documented is a spelling apps copy from the source, and the queue is the one
    place that says so.
  - Where: `roadmap/documentation.md`.
  - Gate: the queued items land.

- [ ] 👁️ **Nothing visual was checked** — no frame was rendered, captured or inspected for any of this
  branch's work, per the owner's standing rule that visual confirmation is theirs. Everything claimed
  here is an assertion over the tree, the compiled scene or the layout rects.
  - Gate: the owner's eye, on an app, for the spacing and gated-layout changes in particular — a
    precedence bug between `p` and `px` would look like a design choice.
