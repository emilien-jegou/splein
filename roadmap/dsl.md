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

## Construction order as a spelling

- [ ] 🧭 [adversarial/A11] **A component cannot declare the context it needs** — the agreed direction is
      **component-side**, not provider-side: `#[component] fn MyComponent(#[context] theme: Theme)`, whose
      body is invoked once the component is mounted beneath its provider and receives the *value*, so the
      body can branch on it and build descendants from it with ordinary Rust. Recorded in
      `adversarial-verification.md:116–157` ("P1 — Component composition"). This file had drifted to
      "children of a provider tag become deferred construction", which is a weaker shape, changes the
      *provider's* spelling, and is not what was agreed — the provider keeps working as it does today.
  - What the annotation means: the requirement belongs to the component's generated interface, but the
    value is **not** a caller-supplied prop — the provider supplies it. A missing provider is diagnosed at
    the component boundary (the placeholder plus console error `reconcile` already gives a missing
    context), never a panic from inside the body.
  - Why `view!` has to change: a tag lowers to a builder chain whose `build()` runs the body while the
    children are being constructed, so the body runs before any provider above it exists. Deferral means
    the lowering retains a **thunk** and the body runs at reconcile, where the ancestor chain is live —
    the same moment `ProviderElement::reconcile` already reconciles children under `enter_descent`.
  - The question the agreed direction leaves open — **how `#[context] theme: Theme` names its identity.**
    A `Context<T>` identity is a `static` (`static THEME: Context<Theme> = initContext!()`), and nothing
    maps a value type back to it. Three answers: spell the identity (`#[context(THEME)] theme: Theme`),
    require a local `impl FromContext for Theme { const CTX: &'static Context<Theme>; }` generated where
    the static is declared, or make the annotation name the static and take the parameter type from it.
    Recommended: `#[context(THEME)]` — one redundant word, no new registry, and a parameter type that
    disagrees with the identity is a type error at the read, not a runtime surprise.
  - Still to settle, as the doc asks: whether the deferred body is built once or rebuilt when the grant
    changes; how its hooks, effects and tickers get the mounted lifetime they have today; and what
    disposes them when it is removed.
  - Where: `crates/core/riode-core/src/reactive/{context,context_scope,service}.rs`,
    `crates/core/riode-core/src/dsl/component.rs`, `crates/core/riode-elements/macros/src/engine/`
    (`ast.rs`, `children.rs`, `component_arms.rs`), and the deferred-invocation element itself on
    `crates/core/riode-core/src/dsl/element.rs`.
  - Gate: `<Provider grant={THEME.provide(theme)}><MyComponent/></Provider>` where `MyComponent` declares
    `#[context] theme: Theme` and branches on `theme.is_dark` with no `scoped` and no marker anywhere in
    the view; every existing children-bearing component builds as today; and a `#[context]` component with
    no provider above it renders its placeholder and logs instead of panicking.
  - Source: `adversarial.md` A11, residual recorded when the scope landed;
    `adversarial-verification.md` P1 — Component composition.

The component's interface changes, the provider's does not:

  ```rust
  // before — the dependency is invisible in the signature; the body can only hold a marker
  #[component]
  fn Editor() -> impl IntoElement {
      let input = INPUT.get();               // Ctx<InputController>, not InputController
      view! { <g on:pointer_down={ move |e| input.map(|i| i.focus(e.id())) }>"type here"</g> }
  }

  // after — the requirement is declared, the body gets the value, and the provider is untouched
  #[component]
  fn Editor(#[context] input: InputController) -> impl IntoElement {
      let seat = input.focus_seat();         // the value, by value
      view! { if seat.is_caret() { <Caret/> } else { <Selection/> } }
  }
  ```

The spelling does not change, the *order* does:

  ```rust
  // before — the body cannot see the grant; a marker in a prop is the only way to reach it
  <Provider grant={INPUT.provide(controller)}>
      <Editor/>   // Editor() runs first, so use_service(&INPUT) panics
  </Provider>

  // after — the same two lines, children constructed once the grant is live
  <Provider grant={INPUT.provide(controller)}>
      <Editor/>   // Editor() runs under the grant
  </Provider>
  ```
