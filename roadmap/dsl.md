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
  `filter="grayscale, saturate {amount}"`. **Landed for the eight grammars whose value has a runtime
  parser (2026-12-15); the four that remain need a prop channel, not a parser.**
  - How it works now: the literal is scanned by `crate::holes` — the *same* brace scanner `view!`'s text
    interpolation uses, so `{{` means one thing in this crate — and split at expansion
    (`value_parser/holes.rs`). Fixed text stays a compile-time grammar parse, so a typo is still a build
    error; each hole is parsed as a Rust **expression** at expansion and re-spanned onto the attribute,
    because `syn::parse_str` answers tokens belonging to the proc macro and the name the hole reads
    (`blur`) lives in the author's context — without the re-span it is a hygiene error, not a
    resolution. The lowered value is `Prop::Dynamic(move || { let rendered = format!(…); T::from_str(…)
    .unwrap_or(identity) })`, which the marker channel already carries: a live paint prop was spellable
    all along (`IntoPropValue` has the `Fn() -> T` impl), pinned by
    `riode-elements/tests/live_paint_probe.rs`.
  - Done: `shadow` (`Shadow::elevation(0.0)` as the identity), `filter` (`ColorMatrix::identity`),
    `fill` (`Paint::List(vec![])`, which paints nothing), `outline` and `stroke` (a zero-width ring and
    a zero-width edge, from `OutsetStroke::from_str` / `Stroke::from_str`), `shape`
    (`Shape::rect()`, the box unclipped), `mask` (`empty_mask()`, the same covers-nothing box
    `parse_mask` falls back to) and `transform` (`Transform::IDENTITY`, the box where it sits). A hole
    formats with `{}`, so the value has to be `Display` — which is why `Color` grew the grammar's own
    spelling (`#RRGGBB`, `#RRGGBBAA` when it is not opaque):
    `fill="linear-gradient(90deg, #101014, {tint.get()})"` needs the colour to print as the string the
    grammar reads back, and printing it that way is worth having for a theme file or a panel too.
    Pinned by `holes_tests` (split, order, escapes, three refusals), `shadow_tests::
    a_hole_lowers_to_a_dynamic_prop`, `filter_hole_tests`, `paint_hole_tests`, `geometry_tests::
    a_holed_geometry_value_lowers_to_a_dynamic_prop` and `mask_tests::a_holed_mask_lowers_to_a_dynamic_cut`
    (holed lowers dynamic, hole-free stays compile-time, and the identity is the one the checked door
    uses), `color_display_tests` (the print round-trips through the parser), and
    `live_paint_probe::holed_geometry`, a `view!` that compiles with every holed grammar in one box.
  - **The quiet twin.** Three of these grammars had a *checked* runtime door that asserts on a bad
    string (`Shape::parse`, `parse_mask`, and `Color`'s `FromStr` family before it). A hole re-reads its
    text on every signal change, so asserting in the middle of a frame is the one outcome a live value
    must not have: `Shape::try_parse` and `try_parse_mask` are the same parser answering `Err`, the
    checked doors are now thin wrappers that assert *once* around them, and the attribute path keeps its
    loudness. One parser, two dispositions, and the disposition is chosen by who is reading.
  - **Remains: four grammars whose setter takes a value, not a prop** — `transition`
    (`impl Into<Transition>`), `drag` (`DragSpec`), `phases` (`exit=`/`enter=`, an `impl Into<String>` the
    element re-parses) and `timeline` (same shape as `phases`). Each has a `FromStr` already; what is
    missing is the *channel*: a `{hole}` lowers to a producer, a producer needs a prop slot, and these
    four store the value itself. That is a change to the setter and to where the value is consumed, not
    to the grammar, so it is a row of its own and not a hole row. Until then a hole there is refused by
    name, like `text_shadow=`'s.
  - `text_shadow=` (`GlyphShadow`) is refused *by name* rather than lowered: it has no runtime parser,
    and a hole that silently did nothing would be worse than an error. That is the rule for every
    grammar until its row lands.
  - Gate: `blur`'s signal re-evaluates the hole and nothing else; hole-free literals emit byte-identical
    uniforms to today.

  ```rust
  // before — a computed stop has no string form, so the whole shadow becomes a constructor
  <g shadow="0 8 24 #00000066" />                      // the literal, no live part
  <g shadow={Shadow::blur(blur.get())} />              // the value, restated by hand

  // after — the literal keeps its grammar and takes the live segment
  <g shadow="0 8 {blur.get()} #00000066" />
  <g filter="grayscale, saturate {amount}" />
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
