# dsl.md — remaining work on `view!`, prop syntax and the element grammar

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

Scope: the archived source list lives in `keep_dont_delete/archive/` (`dsl-plan.md`,
`dsl-shorthands.md`, `conditional-api.md`, `better-props-api.md`,
`agent-roadmap/05-prop-value-syntax.md`). Deferred inventory lives in `roadmap/dsl-deferred.md`.
Anything not listed here has landed and is documented in `.agents/dsl.md` (1663 lines) and
`docs/design-tokens.md`. Two path notes: the property table's *package* is `riode-elements-schema`
but its *directory* is `crates/core/riode-elements/schema/`, and lines move — an item's `file:line`
is a hint, the symbol is the claim.

## Prop-owned value syntax

The direction already agreed and half-shipped: a prop owns its literal grammar and its
diagnostics; `view!` lowering emits the property's macro path and knows nothing else.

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
  - Needs: grammar output becomes `Prop<T>`, `Prop::Static` for hole-free literals,
    `Prop::Dynamic(Rc<dyn Fn() -> T>)` for holed ones. The routing this rides on landed
    2026-12-14 (`aa893cd3`): `riode-elements-schema::group_grammar`/`text_grammar` answer with a
    `Grammar` shape (`Group`, `Sized`, `Text`) carrying the arity, and the size vocabulary moved to
    that crate with it — so a grammar change is one edit, in the crate that owns the grammar.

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
  - Needs: the holes task; they are one change. The inventory migration they waited on landed
    2026-12-14, so the `Prop` unification starts here.

## Tooling surface the DSL has to expose

- [ ] 🧭 **`#[component]` emits a `MANIFEST`** — name, type, default, `children`, `#[expand]` and the
  grammar per argument, read only by tools; an enum-typed argument is the variant dimension, so a
  panel gets a variant selector with no new syntax.
  - Why: the resolved paint order and a component's own properties are the other half of an
    inspector; today `@` state is enumerable and a component's props are not.
  - **Landed 2026-12-15: the manifest itself.** `ComponentArg` (`dsl/component_manifest.rs`, exported
    through `__contract`) is name / type / default / `children` / `expand` / grammar, and the
    generated props type carries `pub const MANIFEST: &'static [ComponentArg]`. It is a *rendering* of
    the signature rather than a second declaration — every entry is the author's own token text, so it
    cannot drift from the arguments it names, and nothing interprets a type: `Option<T>`, an enum and
    a bundle all read as their own text for a tool to decide. `token_text` normalises the token
    spacing (`Option < String >` → `Option<String>`) because a panel reads these strings. Pinned by
    `riode-elements/tests/component_manifest_probe.rs` — five argument shapes, their defaults as
    written, and the children/grammar entries — plus `props_tests` for the renderer.
  - Remains: the reader. The manifest hangs off the *props type*, and a node carries only its
    component's name (`arena.component_owner`), so a panel cannot reach the manifest from a selected
    node without a registry from name to `&'static [ComponentArg]` — a process-global table the macro
    would register into, which is the one design this framework keeps refusing unless it is the only
    option. Decide that registration (name → manifest, filled at first mount) before touching
    `riode-devtools/src/model.rs`.
  - Where: `riode-core/macros/src/engine/props.rs` (emission), `riode-core/src/dsl/component_manifest.rs`
    (the type), `riode-devtools/src/model.rs` (the reader that waits).
  - Gate: the inspector lists a component's arguments with defaults from `MANIFEST` and needs no
    per-component code.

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
