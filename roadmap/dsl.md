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

- [!] 🧭 **Holes in the four grammars whose setter takes a value, not a prop** — deferred
  *(2026-12-15)*: `transition`, `drag`, and the `phases`/`timeline` pair (`exit=`/`enter=`/`timeline=`)
  are the only grammars with no `{hole}` support, and the blocker is the channel rather than the
  parser — each already has a `FromStr`, but each *stores the value* (`Option<Transition>`,
  `DragSpec`, a `String` the element re-parses) instead of a `Prop<T>`, so a producer has nowhere to
  land.
  - Why deferred: making a slot a prop is a setter-and-consumer change in four places, and a live
    transition or drag would buy something no author has asked for. The live cases that *do* come up
    are covered today — a conditional transition is `if @flag { transition="spring" }`, and a computed
    one is `transition(Transition::spring(...))` with the parameters as Rust values. Meanwhile a hole
    in these four is refused *by name* at expansion, which is the honest answer until a screen wants
    the fifth case.
  - What it takes, when one does: the slot becomes a prop, the consumer evaluates it where it reads
    (the presence/enter/exit resolution and the drag installer), and the emitter drops to the same
    `Prop::Dynamic(format! → FromStr → identity)` shape the eight landed grammars use. `text_shadow=`
    stays refused regardless — `GlyphShadow` has no runtime parser at all.
  - Where: `riode-elements/src/group/mod.rs` (`transition`, `exit`, `enter`, `timeline`, `drag`),
    `riode-primitives/src/props.rs`, `engine/{transition,drag,phases,timeline}.rs`.

## Tooling surface the DSL has to expose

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
