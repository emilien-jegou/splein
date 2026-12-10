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

- [ ] 🧱 **Twenty-six Clippy warnings are ratcheted rather than fixed** — `cargo lint` exits 0 on
      this branch (2026-12-17), and every warning it counts is now one of three structural classes
      rather than a defect: twelve functions over the 100-line `too_many_lines` threshold, five
      calls with more than five arguments, and the one function that is flagged for both
      `too_many_lines` (171) and `cognitive_complexity` (29/25). The mechanical half of the debt — 100
      of the 129 warnings, unused imports and closures and borrowed paths — is gone, and so is the
      first structural one: `scene::command::hash_commands` (104 lines) is under the threshold again,
      because the paint bundle it hashes is now stated once in `scene/command/hash.rs`.
  - Why it is ratcheted and not split: these are the lowering and reconciliation paths
    (`surface.rs`'s and `group_def.rs`'s `reconcile`, `element_expr`, `scan_attributes`,
    `apply_attributes`, `attr_dispatch`, `encode_scene`, `begin_layer`, `end`), which is the code the
    DSL work is actively rewriting — splitting a function that a queued DSL item is about to restructure
    buys a lower warning count and a merge conflict. The threshold itself is not in doubt: the nine
    under ~115 lines are one seam each, and the two 171/139-line ones are the ones that need a real
    phase boundary rather than an extraction.
  - Where: `scripts/riode-project-lint-clippy-baseline.json` (26 across 3 lints),
    `crates/core/riode-core/src/dsl/{surface,group_def}.rs` (+`scene/command.rs` 104,
    `macros/src/lib.rs` 104), `crates/core/riode-elements/macros/src/engine/{ast,generic}.rs`
    (133/129/115/115 and `predicate`'s six arguments), `crates/core/riode-core/macros/src/engine/props.rs`
    (139), `crates/engines/riode-engine-wgpu/src/renderer/{scene/encode.rs 120,
    scene_pass/mod.rs 101, scene_pass/layer_ops/end.rs 114}` (+`command/draw.rs`,
    `renderer/layers/retained.rs`, `riode-render-contract/src/composition/geo_frame.rs`'s eight
    arguments), `examples/liquid_glass/view.rs` 103.
  - Gate: the baseline returns to zero, one row at a time, each in the commit that splits its function;
    `cargo lint` reports "clippy warnings: 0 (baseline 0)" when the last one lands.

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

- [ ] 🧱 **The gate still cannot *see* a fence it never tried, and the shape list is a heuristic** —
  2026-12-16, closed and reopened in the same pass. Closed: nothing is skipped by shape any more. The
  script used to attempt a fence only when its first line was an item or a tag and `continue`d on
  everything else — 80 fences on this tree were never compiled and never said why. It now wraps what it
  can (`view!` blocks, statements above tags, statements in a `()`, tags nested in Rust control flow,
  rustdoc-hidden `# ` lines un-hidden) and compiles the rest; a fence that still cannot stand alone must
  say so in its first line. The site is at **168 fences compiled by the façade, 23 by the toolkit crate,
  136 carrying `// norun: <reason>`**, and the pass found ten page defects the silent half was hiding:
  `<g layout-motion="none">` lowered to a grammar module that did not exist, two ladders written as
  un-terminated expressions, a `DragValue` read after it moved, a two-colour glyph shadow, a `let`
  between two tags, a `ColorMatrix::from_str` with no `FromStr` in scope, two views with two roots, an
  unclosed `<g>` and an unclosed `<case>`.
  - Reopened for what remains: the wrap is a *heuristic* over text — `TAG`, `code_of`, "the last
    statement ends in `;`" — and a fence whose shape it misreads fails loudly with a message about the
    generated module rather than about the page. And `NORUN` is honoured on trust: a fence annotated
    once is never compiled again, so the reason can go stale while the code below it drifts.
  - Why it matters: the honest half of the gate is only as good as the shapes it recognises, and 136 of
    the site's fences are now outside it by declaration.
  - Where: `scripts/doc-snippets.py` (`wrap_fence`, `TAG`, `code_of`, `unhide`) and the fences.
  - Gate: a fence that stops compiling says which page and which fence — not which generated file — or a
    `norun:` fence is re-read when the code under it changes.

- [ ] 🧱 **Nineteen `libs/` pages have no hero at all, so nothing about them is compiled** — they carry
  only fences. They are hashed (`pages.rs`, hero hash `0`) so an edit is caught, and that is the whole
  check: a page that teaches a spelling the crate refuses fails nothing.
  - Why: `libs/bluetooth`, `libs/color`, `libs/intl`, `libs/system` and fifteen others are the reference
    for their toolkit, and the reference is unverified.
  - Where: those pages; `documentation/snippets-toolkits` is the crate that can compile them.
  - Gate: each gains an opening example — one complete program per page, compiled — or the page stops
    being a reference and becomes a table of signatures that names no code.

- [ ] 🧱 **A refused arm name on a component tag reports an unresolved type, not the reason** —
  `if @axis { … }` on a component tag accepts a declared prop, a painted slot, `w`/`h`, the seven
  margin names, `x`/`y`/`z`, `absolute`, `bind_ref` and the `on:` events. A name that is *none* of
  those (`p`, `gap`, `align`) resolves to the generic painted arm, whose body names the marker — so
  the message is ``cannot find type `p` in this scope``. **2026-12-08: the marker lookup no longer
  names a crate the author never wrote**, and the paint words the table does not carry (`blur`,
  `glass`, `tint`) now resolve the way they do on a `<g>`, through the author's `use`, instead of
  through a `::riode_primitives::props::blur` that does not exist. Pinned by
  `elements/tests/component_paint_word_arm_probe.rs`.
  - Why the *reason* is still not reachable: the lowerer is the only side with the property table, and
    it cannot refuse `p`, because a component may declare a prop of that name — `<Panel p=4>` is legal
    when it does. The dispatcher is the only side that knows the declarations, and the shape it
    matches is the marker; a name no arm claims falls to the last arm, whose body has to name a type.
    The named refusal (`bind_ref`'s) is emitted per *name from the surface list*, which is why it can
    be precise. Making this one precise needs the two sides to share the vocabulary of names a
    component tag can carry — the same table the lowerer reads, read by the record's dispatcher.
  - Where: `crates/core/riode-core/macros/src/engine/props.rs` (the generic painted arm), and
    `crates/core/riode-elements/macros/src/engine/component_arms.rs` (`group_marker`).
  - Gate: `if @axis { p=8 }` on a component tag that does not declare `p` names the arm and the
    reason, in the words `bind_ref` already uses.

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

- [ ] **An image's cut is corner geometry, not an arbitrary mask** — `<img rounded=…>` and
  `<img squircle=…>` clip the picture's own quad with a superellipse SDF evaluated in the leaf's
  `image.wgsl`, from the *resolved* shape (`ImageCut`: box, four radii, exponent). A shape pass that
  publishes no geometry through `Pass::resolve_geo` therefore cuts nothing: corners stay zero and the
  picture is square, silently. The five constructors the DSL exposes (`Shape::rect`, `rounded`,
  `corners`, `squircle`, `superellipse`) are all in that family, so no spelling an app can write hits
  it today — a custom `ShapeContainer` assembled in Rust from a raw `Pass` does.
  - Why: the general mechanism is a clip stack that understands a rounded region — `clip.rs` says so
    itself ("true rounded masking lands with the SDF pipeline") and still approximates every rounded
    clip by its bounding box. Building that for every pipeline is a different piece of work; cutting the
    one quad that *is* replaced content costs a sign distance in a shader that already samples a texture.
  - Where: `crates/core/riode-core/src/foundation/layer_paint.rs` (`LayerPaint::image_cut`),
    `crates/engines/riode-engine-wgpu/src/shaders/image.wgsl` (`cut_distance`).
  - Gate: a rounded clip in the scissor stack, or `image_cut` returning the resolved geometry of a pass
    that states none (which would need the pass to say what its shape is).

- [ ] **A `<vec>`'s declared ink assumes the path is drawn at its own size** — `VectorShape::ink_reach`
  reports `PathStroke::ink_reach`, which is `width / 2 × MITRE_LIMIT` (the SVG mitre default, shared
  with the tessellator). The number is in logical px against the path's own units, and the leaf
  stretches the path onto whatever box it was given, so a box twice the path's intrinsic size draws a
  ribbon twice as wide as the bound — the outer band survives a full redraw and is cut out of a
  partial one. The common case is exact: a `<vec>` with no `w`/`h` sizes itself to the path.
  - Why: `Primitive::ink_reach(&self, style, state)` is asked before layout and is handed no box, so
    the scale is not in scope. Fixing it means either passing the resolved box to the question or
    letting the leaf state a scale-aware reach.
  - Where: `crates/core/riode-elements/src/vector.rs`, `crates/core/riode-core/src/tree/kind.rs`
    (`Primitive::ink_reach`), `crates/core/riode-core/src/foundation/path/mod.rs`.
  - Gate: a `<vec w={2 × path}>` with a stroke, damaged partially, compared to a full redraw.

- [ ] 🧱 **Twenty files are baselined as over the 250-line budget** — `cargo lint` now exits 0 on
      this branch, and the honest part of that is here rather than in the baseline file: nineteen
      modules and one generated test file were already past the budget and had no baseline entry, so
      the gate was red for reasons nobody had recorded. Seven are within a handful of lines of the
      limit (`app/runner/pointer.rs` +3, `dsl/reconcile_children.rs` +2, `riode-elements/src/vector.rs`
      +10, `scene_pass/layer_ops/end.rs` +12, `macros/src/props_bundle.rs` +13, `dsl/presence.rs` +14,
      `riode-elements/tests/component_axes_probe.rs` +1) and are the first splits; the rest need a real
      seam (`dsl/axis.rs` +200, `scroll/motion_tests.rs` +157, `liquid_glass_lab`'s two probes).
  - Why: the baseline is the ratchet that keeps a *new* violation from landing. Putting twenty
    existing ones in it restores the ratchet's meaning; leaving them unreported does not.
  - Where: `scripts/riode-project-lint-baseline.txt` (the twenty `file-length` rows added, six stale
    rows removed), and each file above.
  - Gate: the twentieth entry is deleted, in the same commit as its split. `cargo lint` reports
    "baseline entries now clean" for each one as it goes.
- [ ] 🧱 **`documentation_page_snippets.rs` is generated, and the budget does not apply to it** — the
      doc gate writes one module per page (89 today), so the file grows with the page count and its
      length says nothing about hand-written structure. It is baselined for that reason; the generator
      splitting its own output into a module per page is the alternative, if the file ever gets
      expensive to compile.
  - Where: `scripts/doc-snippets.py`, `crates/core/riode-facade/tests/documentation_page_snippets.rs`.
  - Gate: either the split lands, or the baseline entry stays and this line says why.
