# dsl.md — remaining work on `view!`, prop syntax and the element grammar

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

Scope: the source list is `dsl-plan.md`, `dsl-shorthands.md`, `conditional-api.md`,
`better-props-api.md`, `agent-roadmap/05-prop-value-syntax.md`. Deferred inventory lives in
`roadmap/dsl-deferred.md`. Anything not listed here has landed and is documented in
`.agents/dsl.md` (1581 lines) and `docs/design-tokens.md`.

## Reverify this file before working it

- [ ] 🧱 **Reverify status** — written 2026-11-23, before `grammars.md` closed: every attribute grammar
  is now build-time in `riode-grammar` with a `FromStr`/`parse` twin, the property table lives in
  `riode-elements-schema`, `riode_grammar!` exists for a prop outside the framework, and `namespace-props`
  plus the nine gestures landed. Read each item against the code before working one.
  - Why: two items here were written against the pre-split macro crate — the inventory move names
    `macros/src/schema/`, and "delete the dead `material`/`overlay`/`effect` branches in
    `prop_value::lower`" names a file that no longer exists (what it became is under
    `macros/src/engine/`). An item that points at deleted code is a claim nobody can check.
  - Where: `crates/core/riode-elements/macros/src/` (`schema/`, `engine/`, `grammar.rs`),
    `crates/core/riode-elements-schema/src/`, `crates/core/riode-grammar/src/`, `.agents/dsl.md`.
  - Gate: every surviving item names a `file:symbol` that exists today, and what remains is ordered by
    whether it is a defect or a design.

## Prop-owned value syntax

The direction already agreed and half-shipped: a prop owns its literal grammar and its
diagnostics; `view!` lowering emits the property's macro path and knows nothing else.

- [ ] 🧱 **Move the `<g>` literal-property inventory out of the macro crate** — the remaining
  half of `agent-roadmap/05-prop-value-syntax.md`. Parsers are already property-owned
  (`elements/src/group/syntax/{flow,paint,spacing,values}.rs`, each exposing `__prop!`, e.g.
  `__riode_group_fill_prop`), but the *names* that decide whether a string literal reaches a
  parser still sit in `macros/src/schema/`: `GROUP_PROPERTIES` (126 rows of
  name/flags/setter in `group.rs`), `text_literal_prop()` (22 names, same file),
  `color_property()`, `size_property()` (both in `schema/mod.rs`; `sizes.rs` holds
  the `SizeProperty` enum the latter reads), all read by
  `engine/prop_value.rs::lower` via `group_literal_property()`. Migrate so lowering builds the
  macro path from tag + prop the way `<img fit=…>` already does, and delete those lookups.
  - Why: a new grammar today needs an edit in the prop crate *and* a row in a macro-crate
    table, so the two can drift and a user grammar cannot plug in at all. It is also the
    precondition for a user-authored grammar (see the kit below).
  - Where: `crates/core/riode-elements/macros/src/schema/{group,sizes,mod}.rs`,
    `macros/src/engine/prop_value.rs`, `src/group/syntax/*`, `src/text/syntax.rs`.
  - Gate: no `group_literal_property` / `text_literal_prop` / `size_property` symbol in
    `macros/src/schema/`; `examples/demo1/view.rs` probes (enum strings, unit strings, colour
    strings, stage arrays, `<text align=center>` as a typed expression) and the conditional
    group probe still compile, and every string literal in `examples/` and `crates/toolkit/`
    still parses.
  - Needs: a decision on the table's *other* job. `BUILTIN`/`CONDITIONAL`/`FLOW`/`AXIS`/
    `VIEWPORT` flags also drive refusals (`align` on `<g>` points at `place`, `justify` on a
    non-flow box, a static `row`) and the `*_when` setter lookup. Only `LITERAL` routing
    moves; the refusal table stays and should be documented as such.

- [ ] 🧱 **Delete the dead `material` / `overlay` / `effect` branches in `prop_value::lower`** —
  `engine/prop_value.rs:74-84` still special-cases `is_stage_array` for those three keys and
  `is_material_closure` for `material`, but `GROUP_PROPERTIES` in `macros/src/schema/group.rs`
  has no row for any of them (the plan's `riode-property-schema` name table now lives there),
  so nothing can reach the branch.
  - Why: it looks like a supported spelling, and `fill` already absorbs the slot (T5.1). Either
    delete the branches or make `material=` a named compile error that points at `fill=`.
  - Where: `crates/core/riode-elements/macros/src/engine/prop_value.rs`.
  - Gate: no `"material" | "overlay" | "effect"` match arm in the macro crate; `examples/`
    still builds; a probe asserts `material=` errors with a message naming `fill=` (if that
    arm is chosen).

  ```rust
  // before — `material=` reaches a branch nothing can feed; the error, if any, names
  // a key that is not a prop
  <g material="frosted" />

  // after — one name for the painted slot, and the mistake names it
  <g fill="frosted" />                 // error: `material` is not a prop; use `fill`
  <g fill={Paint::glass(12.0)} />      // the slot, spelled as a value
  ```

## Grammars: live values

The grammar kit itself — one parser per grammar and the call-site macros — landed with
`grammars.md` (closed 2026-12-09); a user-authored *shaped* grammar is the item below, and these
two items are the consumer it has to satisfy.

- [ ] 🧭 **`format!`-style holes in grammar values** — `shadow="0 8 {blur} 0 #00000040"`,
  `fill="linear-gradient(90deg, #101014, {tint})"`. The literal splits on `{expr}` *before* the
  grammar parses; fixed segments parse as today; hole contents splice in as Rust expression
  tokens.
  - Why: today a computed stop or radius has no string form, which is the one thing the
    "strings are for statics, expressions stay first-class" rule promised.
  - Where: `value_parser/`, `props_bundle.rs` (`#[grammar]` fields accept `Option<Prop<T>>`),
    the dynamic paint path `prop_dynamic`.
  - Gate: the holed shadow compiles; mutating `blur`'s signal re-evaluates only the holed
    segment; hole-free literals emit byte-identical uniforms to today.
  - Needs: the structural change below — grammar output becomes `Prop<T>`, `Prop::Static` for
    hole-free literals, `Prop::Dynamic(Rc<dyn Fn() -> T>)` for holed ones.

  ```rust
  // before — a computed stop has no string form, so the whole shadow becomes a constructor
  <g shadow="0 8 24 #00000066" />                      // the literal, no live part
  <g shadow={Shadow::blur(blur.get())} />              // the value, restated by hand

  // after — the literal keeps its grammar and takes the live segment
  <g shadow="0 8 {blur} #00000066" />
  <g fill="linear-gradient(90deg, #101014, {tint})" />
  ```

- [ ] 🧭 **Signal support through grammars** — the hole expression may read a `Signal<f32>`; the
  emitted `Prop::Dynamic` closure reads it under the ambient subscriber, so the value is live.
  - Why: `#[grammar]` fields carrying markers preserved liveness; string grammars currently
    throw it away, so the same prop is live in one spelling and frozen in the other.
  - Where: same as above; one rule for all grammars — output is always `Prop<T>`, "static" is
    the hole-free case, so no call site has two paths.
  - Gate: a bundle field driven by `shadow="0 8 {s.blur} 0 #a"` repaints when `s.blur` flips and
    does not repaint when unrelated signals change.

  ```rust
  // before — live in one spelling, frozen in the other, for the same prop
  <g filter={filter_chain} />          // a signal: live
  <g filter="grayscale 1" />           // a literal: static, and a signal cannot enter it

  // after — one rule, whichever spelling
  <g filter="grayscale {amount}" />    // amount: Signal<f32> — live
  ```
  - Needs: the holes task; they are one change and land after the inventory migration so the
    `Prop` unification touches the kit, not the prototype.

## Engine-state gaps behind a prop

- [ ] 🐛 **A `fixed` box must escape its ancestors' clips when painting** — placement is correct
  (`Position::Fixed` resolves against `arena.window` in `layout/engine.rs:474`), but the chunk
  is still clipped by an ancestor `<g clip>`, so a window-anchored bar disappears inside a
  scrolling page.
  - Why: `position="fixed" layer="overlay"` is the only way to anchor a toast/tooltip to the
    window, and it half-works: the box lands right and paints wrong.
  - Where: `riode-core/src/pipeline/compile` (the clip stack), `foundation`/`layout` for the
    position, `ScrollView`'s clamp for the scroll half. The clip exemption is the half nothing
    implements: `pipeline/compile/context.rs` asserts `inherited_clips` unconditionally and no
    pass in `pipeline/compile` looks at `Position::Fixed`.
  - Gate: a probe with `<g clip><g fixed bottom=0 …>` shows the fixed child fully painted and
    hit-testable outside the parent's rect, while a sibling non-fixed child stays clipped.

  ```rust
  // before — the bar lands at the window edge and is then clipped away by the page
  <scroll axis="vertical" clip>
      <g fixed bottom=0 w="fill">"toast"</g>   // painted only while it stays inside the scroll box
  </scroll>

  // after — `fixed` escapes the ancestors' clips, not just their layout
  <scroll axis="vertical" clip>
      <g fixed bottom=0 w="fill">"toast"</g>   // painted at the window edge, hit-testable there
  </scroll>
  ```

- [ ] 🐛 **Read the OS reduced-motion preference** — `riode-input/src/motion.rs` is one atomic
  flag with one writer (`InputController::set_reduced_motion`) and a pull reader
  (`use_reduced_motion()`); nothing derives it from the platform, and no call site sets it
  outside tests.
  - Why: `use_reduced_motion()` answers a config flag, so a gesture or wheel effect still
    animates for a user who asked the desktop for less motion.
  - Where: `crates/ui/riode-input/src/motion.rs`, the app/window bootstrap that owns the
    platform query (`set_prefers_reduced_motion` is the seam; it also forwards to
    `riode_core::foundation::set_reduced_motion`).
  - Gate: with the desktop setting toggled, a fresh window reports the platform value before
    the first frame; the value is a pull, not a subscription.

  ```rust
  // before — the answer is the app's own flag, so a user who asked the desktop for less
  // motion still gets the spring; the hook is right, its source is empty
  let glide = if use_reduced_motion() { x } else { spring.bind(x) };

  // after — the same call site, and the platform's answer is already in place before the
  // first frame
  let glide = if use_reduced_motion() { x } else { spring.bind(x) };
  ```

## Tooling surface the DSL has to expose

- [ ] 🧭 **Pinned, dev-only axis writes** — `engine.axes_mut(key)` behind the `devtools` feature so
  the inspector can *show* `@hovered`/`@pressed` without a pointer.
  - Why: `HasAxes::AXES` and `Axes::get()` are already public, so an editor can read state but
    cannot preview a variant; this is the one missing write.
  - Where: `riode-core/src/dsl/axis*` (the handle), `riode-devtools` (the consumer). Never
    persisted, never in release.
  - Gate: an inspector test pins `hovered` on a node and the next frame's scene carries the
    hover paint; the flag is `#[cfg(feature = "devtools")]`.

- [ ] 🧭 **`#[component]` emits a `MANIFEST`** — name, kind and default per argument, read only by
  tools; an enum-typed argument is the variant dimension, so a panel gets a variant selector
  with no new syntax.
  - Why: the resolved paint order and a component's own properties are the other half of an
    inspector; today `@` state is enumerable and a component's props are not.
  - Where: `riode-core/macros/src` (component codegen), `riode-devtools/src/model.rs`.
  - Gate: the inspector lists a component's arguments with defaults from `MANIFEST` and needs
    no per-component code.

- [ ] 🧭 **Inspector shows resolved paint order** — order ties (two props with the same `order`
  across crates) break by name and nothing displays the result.
  - Why: paint order became a property of the prop, so layering is no longer visible in the
    tag; a tie is invisible and silently reorders a surface.
  - Where: `riode-devtools/src/inspector.rs` (228 lines, samples boxes in paint order but does
    not show prop entries or ties).
  - Gate: the inspector prints each node's applied props in `(ORDER, NAME)` with a tie marked.

- [!] 🧭 **A visual editor over the axes/manifest contract** — deferred: `#[component]`
  `variant = …` syntax should be decided once an editor exists to prove the shape. Do not add
  it speculatively; the staging (S1 engine bits, S2 fixtures, S3 pinned writes, S4 manifest)
  is useful without it.

## Layering this plan depends on

- [ ] 🧱 **`riode-render-contract`: move `foundation/composition` + `capture` out of the stage
  library** — `riode-engine-wgpu` imports `riode-primitives` in 20 files under `src/` for
  `compose_group`, `ComposedGroup`, `GroupPhase`, `capture_group`, `CAPTURE_SIGMA`, `blur_lod`,
  `ELEMENT_GEO_LANES` — the contract, never a stage; `BlendMode`'s
  `BLEND_LIBRARY_WGSL` is core vocabulary too.
  - Why: the engine cannot be built without the fill/glass/shadow library, so "glass is
    replaceable by injection" is not true.
  - Where: new crate between `riode-core` and `riode-engine-wgpu` / `riode-primitives`;
    `primitives/src/lib.rs` stops flattening both namespaces.
  - Gate: `riode-engine-wgpu/Cargo.toml` has no `riode-primitives` dependency; engine tests
    still compose a group.

- [ ] 🧱 **Split `riode-elements-macros` into `riode-prop-macros` and `riode-view-macros`** —
  `riode-primitives` needs only `ViewProps` + `parse_prop!`, but the same crate holds `view!`,
  `LeafElement`, `include_svg!` and therefore `resvg`, `tiny-skia`, `image`,
  `maio-macro-support`.
  - Why: writing a paint stage currently compiles an SVG rasterizer.
  - Where: `crates/core/riode-elements/macros/`, `riode-primitives/Cargo.toml`.
  - Gate: `riode-primitives`'s dependency tree contains no SVG/image crate; primitives' tests
    still expand `parse_prop!`.

- [ ] 🧱 **Delete the dead platform code in `riode-core/src/render/`** — `swizzle.rs` (157 lines
  of `unsafe` AVX2/SSSE3/NEON pixel kernels) and `damage.rs` (130 lines) have no consumer in
  core or the wgpu engine; their last callers are in `keep_dont_delete/`. Only
  `render::BackendError` is used.
  - Why: 287 of `render/`'s 351 lines are code a maintainer feels obliged to understand and
    no build proves.
  - Where: `crates/core/riode-core/src/render/{swizzle,damage}.rs`.
  - Gate: both files gone or moved to a raster-helpers crate; `render::BackendError` still
    resolves; core's line budget drops.

## Decisions that bind

- `fill` is the name for the painted slot; `material` is rejected as a third name for it.
  `surface`/`underlay`/`after_children`/`composite` stay as aliases and builder paths, untaught
  on `<g>`.
- There is no `rounded=`/`shape=` on a leaf: `riode-elements` cannot depend on
  `riode-primitives`, so a leaf reaches paint through `LeafProps.clip` / `LeafProps.paint`
  plus `LeafBuilder::mask`/`paint`.
- A shorthand is a compile-time grammar, never a runtime `FromStr`; a value that is computed,
  bounded or live is a Rust function returning the prop (hence `w=clamp(…)`, and no `calc()`).
  The one exception is `transition=`, whose string is the *data-driven* form parsed at runtime
  by `Transition::from_str` (`riode-core/src/anim/transition.rs:157`) — a typo panics in debug
  and degrades to a snappy spring in release, so the typed builders stay the taught spelling.
- One keyword per kind: no polymorphic parse (`|` stays reserved for flags, `,` for stages).
- Conditional attributes on a component tag apply *named props* only, and conditional surface
  props (`if @hovered { w=… }`) stay unsupported — layout is not a paint concern. Conditioning
  a component's own field prop from a call site is deliberately retired.
- A bundle's dispatch macro travels with the bundle: `use …::{CardPaint, CardPaint_attrs}`.
  Component arguments stay typed expressions; parser metadata is never inferred from a
  signature — it is always an explicit `#[grammar(...)]`.
- `text_shadow` is a glyph subsystem, not a layer-chain prop: glyphs are quads in a vertex
  buffer sampling the atlas, so it cannot ride `after_children`.
- No inheritance, no cascade, no style file, no second styling macro.
- The dead `material`/`overlay`/`effect` keys are unreachable by schema, so removing them is
  cleanup, not a break.
