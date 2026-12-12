# dsl-union-props.md — a union of attribute sets, and what `view!` can make of it

**What this is.** The mechanism research behind one sentence of the grid proposal: that `wrap` and
`cols` should be unrepresentable together, spelled as a union of records —

```rust
type MyType = { wrap: "..." } | { cols: "..." }
```

**What this is not.** Not a decision, not a roadmap item, and not a proposal to build anything yet.
No code was compiled to write it. Tree claims carry a locator and were read on 2026-12-12; a locator
is a hint, the symbol is the claim.

**Companion.** The vocabulary this serves is in `dsl-grid-vocabulary.md` (§4 is the first sketch of
this same question; this document replaces that sketch's mechanics and keeps its conclusion).

---

## 1. The shape, read literally

The sentence describes **row/record polymorphism**: "the accepted attribute set is one of these
records, and each record names a disjoint set of keys". Three facts constrain what that can be.

1. **Rust has no anonymous sum types.** `type MyType = A | B;` is not valid Rust and has never been
   stabilized; "enum variant types" would be the closest feature and is unstable. So the union is
   either *named*, or it is not a type at all.
2. **A record union of two key sets is one enum of two structs.** That is a mechanical rewrite, not a
   design choice:

   ```rust
   #[props] struct WrapKeys   { wrap: Prop<FlowWrap> }
   #[props] struct TrackKeys  { cols: Prop<GridCols> }

   enum Partition { Wrap(WrapKeys), Tracks(TrackKeys) }   // the union, named
   ```

3. **The macro is the only place the written set exists, and the type is the only place it survives.**
   `view!` sees keys, values and spans; Rust sees a value of one type. Neither is sufficient:
   the macro cannot express "not both" as a type, and the type cannot see a `{..bundle}` spread
   assembled elsewhere. So the rule this document argues for is:

   > **The macro names the variant; the type is what makes the naming total.**

   That is the same split `roadmap/axes.md` already uses for axes — `expose!` publishes a signal, the
   declaration types the read — and its argument applies unchanged: two lists that must agree is a
   bug waiting for the person who adds the third case.

---

## 2. Where a set could become a value — the lowering boundary

This is the part that decides everything, and it is a fact about the tree rather than about Rust.

**Today `view!` lowers one attribute at a time into a method chain.** `crates/primitives/macros/src/`
`engine/ast.rs:425` ends with `#chain.build()`, and each attribute contributes one call to `#chain`:
`generic.rs:1080` derives a method ident per key (`name.replace('-', "_")`), `primitives/attr.rs:12`
does the same for ordinary props, and `attr_value_tokens` lowers the value. Conditional arms take a
different door — `engine/component_arms.rs:25` turns `if @x { … }` into a `when =`-carrying attribute
the record's own dispatch answers — but they too produce *per-attribute* writes.

So **a set of attributes is never a value.** No type can therefore be chosen from the set, because
there is no expression whose type is the set. Everything below follows from that.

Three lowerings can create one, and they differ in what they cost:

### A. Set-constructor lowering (recommended)

The macro collects a family's keys, verifies at most one is present, and emits a **single** call whose
payload is the enum:

```rust
// written
<row cols="fit | fill(2) | fill" />

// lowered
GroupElement::default().row()
    .partition(Partition::Tracks(TrackKeys { cols: parse_grid("fit | fill(2) | fill") }))
    .build()
```

Cheap, and all of it is ordinary Rust. The exclusivity lives in the macro's check *and* in the enum's
shape, so a hand-written Rust caller, a spread, or a future DSL surface cannot express both either.

### B. Typestate lowering (the literal "type is the union")

Each variant is a distinct type, so the attribute set picks the *type of the chain*:

```rust
// Partition::Wrap is not a value; it is which methods the builder has
Row::default().wrap(FlowWrap::Auto)          // -> Layout<Wrapped>
Row::default().cols(GridCols::Count(3))      // -> Layout<Tracked>
// Layout<Tracked> has no .wrap(…); Layout<Wrapped> has no .cols(…)
```

This is the only form where a second attribute is a *missing method* rather than a diagnostic. It is
also the form that does not scale: the phase generic has to thread through the rest of the chain, so
either every later setter is duplicated per phase or the chain erases into the enum at `.build()` — in
which case A's enum exists anyway and typestate bought only the surface. With one family the cost is
tolerable; with `partition` × `cross` × `axis-mode` it is `2 × 3 × 3` chain heads.

**Verdict: B is a luxury A already pays for.** Keep it as the shape a future typed-builder refactor
could adopt, not as the way this lands.

### C. Record-of-`Option`s plus an invariant (today)

`FlowOverrides` (`crates/primitives/src/group/flow_overrides.rs:24`) holds one `Option<Prop<T>>` per
field and `fold`s them over `LayoutConfig`. Two exclusive fields are two `Some`s, and `fold` reads
whichever it reads last: **the contradiction is representable and silent.** This is what the union
exists to remove, and note that the tree already has its runtime twin for paint: an exclusive family
(`PaintSlot::EXCLUSIVE`, `dsl/view_prop.rs:70`) is resolved by write order — *a later arm wins over
the same name or the same exclusive family* (`dsl/painted_arms.rs:72`). For paint that is right; for
layout it is not, because two partition mechanisms are not a z-order, they are a different layout.

---

## 3. The counting is the hard part: which attribute is in which family?

The macro has to answer "is `cols` a member of the `partition` family?" and it must answer it from the
declaration, not from a table beside it. The tree's pattern for exactly this is `Axes`:

- the vocabulary is one declaration (`group::AXES`), and `declares(AXES, name)` is a `const` scan over
  it (`generic.rs:1060`), so a name exists in the DSL iff it exists in the declaration;
- the read is generated from the same loop (`generic.rs:1080`), so there is no second projection to
  drift;
- the diagnostic is written by the macro from both names it holds — `component_arms.rs:52` refuses the
  direct loop with a message naming the condition and the write, which is the precedent for a
  two-name exclusivity message.

The union needs one more projection from that same declaration:

| projection | consumed by | today's analogue |
| --- | --- | --- |
| the setter (`fn cols(self, …)`) | the per-attribute lowering | `group/mod.rs:987` |
| the family list (`one_of = "partition"`) | the macro's set check | *none* |
| the variant (`Partition::Tracks`) | the value type | *none* |
| the total conversion (`From<…> for Partition`) | the fold, the inspector | *none* |

Declared as a field attribute on a bundle, which `#[props]` already parses per field
(`macros/src/props_bundle.rs` parses `#[prop(grammar = …)]` and `#[prop(set)]`; `view_props.rs:49`
already parses `exclusive = "…"` and rejects an empty family):

```rust
#[props]
struct LayoutKeys {
    #[prop(one_of = "partition")]
    wrap: Option<Prop<FlowWrap>>,
    #[prop(one_of = "partition")]
    cols: Option<Prop<GridCols>>,
    gap:  Option<Prop<Gap>>,          // ordinary: not in a family
}
```

and the macro generates, from those two markers alone: (a) the call-site error when both are written,
spanning both keys; (b) `enum Partition { Wrap(FlowWrap), Tracks(GridCols) }`; (c) a `From<LayoutKeys>
for Partition` that is **total because the check ran**. (c) is what makes the enum honest: the only
constructor that can see both fields refuses to be written by hand.

Note what does *not* need inventing: `exclusive = "…"` already exists for paint markers
(`crates/primitives/src/props.rs:117`, `primitives/shapes/{rounded_rect,squircle}.rs`), so the family
concept is in the vocabulary already; what is new is that a *bundle field* can carry it and that the
macro acts on it at expansion rather than at paint time.

---

## 4. What the macro can see, and what only the type can

| call-site shape | Macro verdict | Why |
| --- | --- | --- |
| `wrap="auto"` and `cols=3` on one tag | error, both spans | both keys are in the attribute list |
| either key inside `if @available.w < 640 { … }` | error, both spans | an arm's attributes are in the same list (`component_arms.rs:25`) |
| `{..bundle}` spread, or a bundle built in Rust | **not visible** | the fields are set at runtime |
| a component whose body assembles its own record | **not visible** | the body is other code |
| `cols={signal}` | visible | the key is written; only its *value* is dynamic |

So "always a compile error" is not available. The honest formulation is three-tiered, and each tier
has a precedent in this tree:

1. **Both keys written → `syn::Error` at expansion**, naming both, with the alternative stated. Same
   shape as the `@foo=` refusal (`axes.md`) and the direct-loop refusal (`component_arms.rs:52`).
2. **A set the macro cannot see → a `From` impl that cannot be total.** In debug it is a `debug_assert`;
   in release it resolves in a documented order and says so once — the pattern `Size::from` uses for a
   malformed size (`foundation/sizing.rs`: `debug_assert` plus `warn_once`, never a silent zero).
3. **A `const` assert where the names are static tokens.** The `declares(AXES, …)` precedent shows a
   family membership can be asserted at compile time; the same mechanism catches a *bundle declared
   with one name in two families*, which is a declaration error rather than a call-site one. Cheap,
   and it closes the "the table rotted" failure without a test.

---

## 5. The consequence nobody expects: the union changes what is gated

This is the finding worth the document. Today liveness is per field:

```rust
// flow_overrides.rs — one Prop per field, gated independently
pub(crate) struct FlowOverrides {
    pub direction: Option<Prop<Direction>>,
    pub flow_wrap: Option<Prop<FlowWrap>>,
    pub cols: Option<Prop<GridCols>>,     // (when it lands)
    …
}
```

`flow_field(gate, current, base, value)` (`flow_overrides.rs:~80`) wraps *one* field's value in a gate.
With a union, a conditional that selects a **different variant** is not an override of a field:

```rust
<row cols=3 if @available.w < 640 { rows="independent" }>{items}</row>
```

The arm does not set a sibling field; it replaces the partition. So the gated unit becomes
`Prop<Partition>`:

```rust
pub(crate) struct PartitionOverride { inner: Option<Prop<Partition>> }
```

Consequences, in order of how much they bite:

1. `Partition` must be `Clone + 'static` (it is, if its payloads are), because it is what a `Prop`
   carries.
2. Arms written together (`if A { cols=2 } if B { gap=8 }`) still compose — `flow_field`'s nesting of
   gated props is the same shape one level up — but two arms that each select a *different variant* can
   no longer both land, and one of them must win by a rule. Today's paint rule is "later wins"; layout
   should probably refuse it instead, since it is a spelling of "two partitions".
3. `is_live()` (`flow_overrides.rs`, the `Prop::is_dynamic` scan) and the measure-invalidation domain
   key on the partition prop rather than on two field props. One reader instead of two, which is a
   simplification — but it is the drain path, so it is the part that must be measured, not assumed.
4. **The hybrid is unavoidable**: ordinary fields (`gap`, `justify`, `p`) keep `Option<Prop<T>>`,
   family fields collapse into one `Prop<Partition>`. A design that collapses everything into enums is
   worse, because `gap` genuinely is independent.

---

## 6. Error quality is a design constraint here, not a nicety

Today an unknown attribute is caught by **method resolution**: a key with no setter is a Rust "no
method" error naming the key. A family lowered as one constructor moves that check into the family's
own parse, so the message becomes whatever the family chooses to say — and this tree treats that as
regression-grade. `.agents/dsl.md` argues it explicitly (a grammar with two vocabularies is a grammar
with no contract), and `roadmap/dsl.md` records the lesson behind `fill`: silent acceptance is the
bug.

Therefore the per-name setters must survive A's set-constructor lowering, as the *diagnostic* path:
the family enum is built from the same declaration, and a key that is in no family and has no setter
still fails as a missing method. Two projections, one table — which is the `Axes` argument again, and
the reason `one_of` belongs on the field rather than in a macro-side list.

---

## 7. What the house builder already gives you

`roadmap/signatures.md` rule 5: **the house builder is `bon`**, `#[builder]` on a function, and a
`#[component]` already generates `{Component}PropsBuilder`. bon's typestate enforces the *presence* of
each required field ("no `build()` until every required setter ran"); it does not offer exclusion
*between* fields — so the exclusion has to be spelled, in bon's vocabulary, as **one required field
whose type is the enum**:

```rust
#[builder]
fn chart(#[builder(into)] partition: Partition, gap: Gap) -> impl IntoElement { … }
```

That is already legal, already the house style, and already makes "both" unpassable: there is one
argument. For a `#[component]`, `#[props]`'s `one_of` generates `Partition` and the generated builder
carries it as one required field — no new builder machinery.

For the layout tags it is different: `GroupElement` (`crates/primitives/src/group/mod.rs`) is
hand-rolled because it has to absorb props the schema may or may not know (`PrimitiveBuilder`,
`prop::<Field>`). So `partition(...)` is one more hand-written setter beside `flow_wrap(...)` and
`cols(...)`, and the union is enforced by the macro plus the type — not by bon.

---

## 8. Cost of the three credible designs

| | C: two `Option` fields (today) | A: named enum + macro check | B: typestate |
| --- | --- | --- | --- |
| "both written" at a call site | silent, last-reader-wins | compile error, both spans | missing method |
| "both set" from a spread | silent | debug assert + `warn_once` | same as A (erased at build) |
| unrepresentable in Rust | no | yes | yes |
| new machinery | none | `one_of` field rule + generated enum + total `From` | phase generics on every later setter |
| touches `LayoutConfig` (shared with `tree/style.rs`) | — | yes, one field replaces two | yes, plus the chain's type |
| gated by a condition | per field | per partition | per partition |
| inspector reports a contradiction? | yes, silently | no | no |
| scales to a third family | — | linear (one enum each) | exponential heads |

A is the recommendation for `partition` and `cross`; B is deferred with the reason that it erases into
A at `build()` anyway.

---

## 9. Order, if this gets built

1. **`one_of` on a bundle field**, with the call-site check and the two-span message, over the
   *existing* two fields (`flow_wrap`, `cols`). No type change: the check alone closes the silent
   contradiction, and it is the part with a test that can be written today.
2. **The generated enum and the total `From`**, replacing the two fields in `FlowOverrides` — one
   `Prop<Partition>` instead of `Option<Prop<FlowWrap>>` + `Option<Prop<GridCols>>`.
3. **`LayoutConfig` / the style** take the partition as one field. This is the step that touches a core
   type shared with `tree/style.rs`, and the one that every construction site moves for.
4. **`cross`** lands already as an enum, so the second axis never has a two-field phase.

Step 1 is independently useful and independently testable, which is why it goes first: if the enum
never lands, the diagnostic has still removed the silent failure.

---

## 10. Open questions for the owner

1. **Is `one_of` a bundle-field rule or a group rule?** A field rule (`#[prop(one_of = "partition")]`)
   keeps the family name beside the field, which is what makes the `const` assert and the two-span
   message cheap. A group rule (`#[props(partition = [wrap, cols])]`) reads better and moves the
   marker one level up, at the cost of a second place that names fields. `.agents/coding-style.md`'s
   "a prop says what it is in one attribute" argues for the field.
2. **Does a conditional variant switch count as a spelling of two partitions, or as an override?**
   §5(2) — refuse, or later-wins like paint?
3. **Is the release-mode fallback for an unchecked spread worth having?** A `warn_once` needs a
   documented precedence order (write order, or "tracks win over wrap"), and that order is itself a
   rule the DSL would then teach.
