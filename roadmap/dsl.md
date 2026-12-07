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

- [ ] 🧭 **`format!`-style holes in grammar values, and the live value behind them** —
  `shadow="0 8 {blur} 0 #00000040"`, `fill="linear-gradient(90deg, #101014, {tint})"`. One change, not
  two: a hole whose value cannot be live is just a slower literal, and a live value with no hole has
  no string form. **Worked out 2026-12-15 into an ordered four-step job, because the item as written
  ("grammar output becomes `Prop<T>`") hides which end to start from.**
  - *Step 1 was a phantom — the sink exists, and it is now pinned.* `IntoPropValue` carries an
    `Fn() -> T` impl (`reactive/prop.rs`), so `view!`'s attribute lowering accepts a producer today:
    `<g fill={move || Paint::from(tint.get())} />` compiles, reaches the marker by name, and rides
    `bindings.paint` — the dynamic path, re-evaluated under the subscriber — while a literal resolves
    once into `paint.surface` and pays for no binding.
    `riode-elements/tests/live_paint_probe.rs` pins both halves. Nothing has to be widened before the
    emitters: a paint prop's live form is already spellable, which is why the holes' value is the
    *string grammar* and only that.
  - *Step 2 — the emitters.* The lowering is entirely macro-time today:
    `value_parser/shadow.rs` emits `ShadowProp::elevation(…)`/`css(…)`, `paint.rs` the gradient ops,
    `filter.rs` the composed matrix. Each needs a dynamic twin that answers
    `Prop::Dynamic(Rc::new(move || <T as FromStr>::from_str(&rendered_text).unwrap_or_default()))`.
    That is one grammar at a time, each with its own `FromStr` already in `riode-grammar` — the same
    parser the attribute uses, which is why the two cannot disagree about what the string means.
  - *Step 3 — the split.* `view!` hands the literal to the property macro whole; a hole means the
    macro must see `{expr}` segments. The split is at the *macro boundary*, not in `riode-grammar`:
    the fixed segments still parse at expansion (a typo stays a build error), and only the holed ones
    are formatted at read time. `PropsWhen`/`Prop` already carry the closure shape.
  - *Step 4 — the gate the item names.* "Only the holed segment re-evaluates" is then about the
    *rendering*, not the grammar: the static segments are compiled into the closure's format string
    once, and a read costs one format plus one parse of the whole value. If that ever shows in a
    frame, the fix is per-grammar (parse the fixed segments once, splice numbers), and it is a
    grammar's decision to make, not this macro's.
  - Why not started: steps 2–3 are one coherent change and step 2 alone is a dozen emitters. Half of
    it (a holed shadow with nothing else, or a dynamic emitter with no hole to reach it) would be a
    second way of writing one prop, which is the drift `roadmap/animation.md`'s `animate=` row was
    closed for. It wants a whole turn with `value_parser/` open.
  - Where: `riode-elements/macros/src/primitives/value_parser/` (emitters and the split),
    `props_bundle.rs` (`#[grammar]` fields). The sink needs nothing.
  - Gate: the holed shadow compiles; mutating `blur`'s signal re-evaluates the hole and nothing else;
    hole-free literals emit byte-identical uniforms to today.

  ```rust
  // before — a computed stop has no string form, so the whole shadow becomes a constructor
  <g shadow="0 8 24 #00000066" />                      // the literal, no live part
  <g shadow={Shadow::blur(blur.get())} />              // the value, restated by hand

  // after — the literal keeps its grammar and takes the live segment
  <g shadow="0 8 {blur} #00000066" />
  <g fill="linear-gradient(90deg, #101014, {tint})" />
  ```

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
