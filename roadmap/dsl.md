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

## Attribute value delimiters

The `redundant-braces` practice (`docs/riode-lint.md` R17) exists and is too shy: it fires only when
the body is one literal or one path, so the four shapes an author actually writes keep their braces
and teach the longer spelling.

- [ ] 🧭 **`redundant-braces` misses a call, a method chain, an index and a field** — `is_lone_value`
  accepts a literal or a `::` path and nothing else, so `fill={Solid::new(0x1C1C22)}` and
  `w={count.get()}` are silent while `fill={Solid::RED}` is a site. The braces are the same tokens in
  every one of those cases — a value reparsed as an expression reaches the setter identically — so the
  wide rule is as safe as the narrow one and is the one an author reads.
  - Why: the site itself uses the long form 78 times out of 117 braced values, so the documentation is
    teaching a spelling the framework does not prefer. A rule that only catches paths cannot correct
    the pages that show calls.
  - The predicate: a site when the trimmed body has **no top-level whitespace**, no top-level `;`, no
    top-level `{`, and does not start with `&` or `*`. Everything else keeps its braces, and each
    exclusion is a fact rather than a taste: a top-level space is what a struct literal, an `if`, a
    `match` and a closure need; `;` is a block; a top-level `{` is the `{{ … }}` field shorthand
    (`glass={{ frost: 20.0 }}`) and the eager-brace struct literal the existing
    `followed_by_a_block` guard already protects; `&`/`*` are the two prefixes whose bare form has
    never been proved to parse as an attribute value. Proving one of them is a one-line test and a
    line off the predicate — nothing else changes.
  - Where: `crates/riode-lint/src/elements.rs` (`is_lone_value`, `attribute_braces`),
    `crates/riode-lint/src/practices_table.rs` (the row's `finds`/`preferred` text),
    `crates/riode-lint/src/elements_tests.rs` (`a_block_a_struct_literal_and_a_call_are_not_sites`
    asserts today's narrow rule: `fill={red()}` and `fill={count.get()}` must move to the site list),
    and the R17 table in `docs/riode-lint.md`.
  - Gate: the four shapes are sites in `elements_tests.rs`, the four exclusions are not, and
    `cargo run -p riode-lint -- --report` names every remaining long spelling in the workspace.

  ```rust
  // before — every one of these compiles and is reported by nothing
  <g fill={Solid::new(0x1C1C22)} w={count.get()} />
  <g w={[320.0, 180.0][wide as usize]} />
  <v on:click={state.on_close} />

  // after — the same tokens, without the block that is not a block
  <g fill=Solid::new(0x1C1C22) w=count.get() />
  <g w=[320.0, 180.0][wide as usize] />
  <v on:click=state.on_close />

  // and what keeps its braces: whitespace at the top level, a block, the field shorthand
  <g x={Point { a: 1.0 }} ratio={ let half = 0.375; half } glass={{ frost: 20.0 }} />
  ```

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
