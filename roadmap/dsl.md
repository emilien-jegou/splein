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
  - Where: `crates/primitives/src/group/mod.rs` (`transition`, `exit`, `enter`, `timeline`, `drag`),
    `riode-primitives/src/props.rs`, `engine/{transition,drag,phases,timeline}.rs`.

## The value channel

One prop, one channel: a literal, a `Prop<T>`, a `Signal<T>`, a `Computed<T>` and a closure
returning the slot's type all reach every prop, or the author has to remember which props are
special. That is now true of every prop whose value is a value — the container vocabulary, the
viewport's five, a run's `z`, the replacement leaves' `src`/`fit`/`tint` and a `<vec>` path — and
the doors are generated together so a literal cannot ship without the signal that answers it. What
is left is one name, and it is left for a reason rather than by neglect.

- [ ] 🧭 **A live dash pattern** — `dash` takes the prop channel: a literal, a `Prop<T>`, a
  `Signal<T>`, a `Computed<T>` and a closure returning the spans, and gains the DSL row it has never
  had.
  - Why: the DrawSVG reveal is a dash whose on-span grows with progress, and `reveal=` already takes
    a `Prop<f32>` — so the library itself composes a pattern from a live value while the prop it
    composes through stays a `&[f32]` slice. A dashed rule whose gap tracks density has no spelling at
    all, in either language.
  - Where: `crates/primitives/src/vector.rs` (`VectorElement::dash`), the reveal in
    `crates/primitives/src/vector_anim.rs:20` that composes the pattern, and a table row beside
    `stroke` for the dialect half.
  - The blocker, named: `dash` is not a slot, it is a write onto another slot. It mutates the stroke
    the caller already stated, which is why it is documented as a no-op without one. A live pattern
    therefore has to compose with a live stroke — the drain restates `config.stroke` from the base, so
    the dash has to be re-applied *after* that write rather than written into a field the drain
    overwrites. The order-dependent write list is the mechanism; the open question is whether a live
    dash is a second write or a `Stroke` value that carries its own pattern.
  - Gate: a probe with a live stroke and a live dash together — the combination the current code
    cannot honour — plus the static-dash with live-stroke pair, which is broken today for the same
    reason and wants fixing in the same pass.
  - Needs: nothing, but it should follow the `Stroke` value shape rather than precede it.

  ```rust
  // before — a builder-only value, and a live stroke drops the pattern on every drain
  vec::build().d(path).stroke(ink).dash(&[4.0, 2.0]);
  vec::build().d(path).stroke(live_ink).dash(spans);   // error: dash is &[f32]

  // after — the same channel the rest of the leaf takes
  vec::build().d(path).stroke(live_ink).dash(spans);
  ```

- [ ] 🧭 **The property table names its channel** — `crates/primitives/vocabulary/src/props/table.rs`
  gains one flag saying whether a row takes a live value, so the language server can answer "can I
  write a signal here?" and the probe can be driven by data rather than by a hand-written list.
  - Why: the audit that keeps this honest is a Rust file, which the editor and the docs cannot read.
    Every author question this item family exists to answer is one this table already has the row
    for.
  - Where: the `property!` rows and `GroupProperty` — whose `flags` is a `u8` with every bit spoken
    for, so this is the widening `tags.rs` already made to `u16`; plus `schema::inventory`.
  - Gate: the probe walks the flag instead of a literal array, and nothing in the list disagrees
    with it.
  - Needs: nothing. The names are classified now, so the flag has a source to copy.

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
  `riode-primitives`, so a leaf reaches paint through `PrimitiveProps.clip` /
  `PrimitiveProps.paint` plus `PrimitiveBuilder::mask`/`paint`.
- A shorthand is a compile-time grammar, never a runtime `FromStr`; a value that is computed or
  live is a Rust function returning the prop, and no `calc()` exists. A *bounded* value is neither:
  `min(…)`, `max(…)` and `clamp(…)` are words that carry arguments, read by the same grammar the
  bounds land on, so `w="clamp(240, fill, 480)"` is one string and a `view!` calls no function. The
  free `dsl::prop::clamp` is gone for that reason; `Sizing::clamp` stays as the Rust constructor.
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

**A11 is fixed 2026-12-12: a component declares the context it needs.**

A tag is a builder chain: `.build()` runs the body while the children are still being constructed, so
a body naming a context used to run before any provider above it existed. It now runs at reconcile,
holding the *value*:

```rust
#[component]
fn Editor(#[context] input: InputController) -> impl IntoElement {
    let seat = input.focus_seat();
    view! { if seat.is_caret() { <Caret/> } else { <Selection/> } }
}
```

Three decisions carry it. **The channel is its payload type** (`6157c314`): `CtxId` is
`TypeId`, `Ctx::<T>::new()` is a `const fn`, and `Context<T>`, `initContext!` and the `static`s are
gone — one name, `Ctx<T>`, is both the channel and the marker a prop binds. **Absence is a rendering
answer**: a required channel nothing provides renders nothing for that subtree, files one incident and
writes one console line naming the type; `#[context] x: Option<T>` strips to the same key, is `None`,
and says nothing. Neither panics, and neither becomes the panic placeholder, which stays reserved for
a body that unwound. **The provider is untouched**: `<Provider data={Data::held(controller)}>` still
works for an element-tree grant, `Data::live(signal)` for one that follows writes, and `view!` needed
no change — a tag lowers to the same `.build()`.

The deferral is one element, `dsl/contextual.rs`: `build()` hands the tree a thunk, and
`ContextualElement` settles it once at the first reconcile, carrying in the `Cx` of the body that
built the tag so the component scope, the hooks filed under it and the panic boundary behave exactly
as they do for a body that runs inside its parent. `context_declaration_probe` pins the four claims
through a recorder the payload carries.

What is deliberately left: `scoped`/`in_scope`/`use_service` survive as the hand-written door for a
subtree built in a loop or a builder that is not a view, and `#[context]` plus a custom scope is a
compile error, because both answer "when does the value exist". The documentation section that teaches
the old spelling still has to be rewritten (`documentation/src/components/sections/25Context.mdx`);
the pages that used `Context<T>` compile again through `Ctx<T>`, but they do not yet teach `#[context]`.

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
