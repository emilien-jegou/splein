# axes.md — an axis is a component's reactive output

What an app author needs from component state: a caller configures a component from its own state.
The DSL half of that lives here; the other half of the surface is `clunky.md`, and the items below that
change the spelling of an element are the ones it depends on. Every claim about today's tree carries a
locator, checked 2026-12-16.

## The design, in one page

| concept | direction | purpose | spelling |
| --- | --- | --- | --- |
| **prop** | parent → child | configure the component | `w={x}`, `label="hi"` |
| **axis** | child → parent | observe the component's state | `if @open { … }`, `w={@progress * 300.0}` |
| **event** | child → parent | notify of an occurrence | `on:click={…}` |
| **signal** | internal | the state source a component keeps | `use_signal(false)` |

```rust
// declare — the public interface; the type is the type, not always bool
#[component]
fn Dropdown(#[axe] open: bool, #[axe] selected: Option<ItemId>, items: Prop<Vec<Item>>) -> impl IntoElement {
    let is_open = use_signal(false);
    expose!(open = is_open);                      // expose — the interface IS the signal
    view! { <col> <Button on:click={move |_| is_open.toggle()}>"Toggle"</Button> </col> }
}

// consume — nothing declared at the call site, no signal, no callback, no handle
<Dropdown items={rows} if @open { outline="2 blue" } else { fill="blue" } />
```

What it replaces: the `Axes` mask minted at the call site and threaded positionally into the body
(`ast.rs:246`, `props.rs:1181`), the `PropsWhen` bag a conditional on a component tag becomes
(`component_arms.rs:62`), and the dead `ExposedAttribute` publish (`group/mod.rs:448`, no reader).

## Decisions that bind

- **A prop is a reactive input, an axis a reactive output, an event a notification, a signal the source.**
- **An axis projects state; it does not own it.** `hovered` comes from the router, `open` from a signal,
  `empty` from a `computed`. A caller cannot tell them apart, and that is the test the feature must pass.
- **There is no mask.** Five bools are five bools. What a mask buys is one shared handle, one bit index,
  a closed vocabulary and a capacity limit, and all four leak into the DSL.
- **Invalidation follows the reader, not the writer.** The binding's domain decides what a change dirties;
  a node already registers one subscriber per domain (`dsl/group_def.rs:249`) and `router.bind` maps it to
  flags (`tree/router.rs:78`).
- **Four operations, and the write is always the engine's.** Expose: the owner publishes a signal as an
  axis. Forward: an element republishes one. **Override: `@name={value}` sets that instance's axis to
  `value`**, legal only where the tag declares `name` — `<Comp @open={true} />` needs
  `#[axe] open: bool`, and `<g @open={true} />` is refused because `<g>` declares five names and `open`
  is not one. Read: `if @name`, `@name` in value position. Every write lands on the instance's axis
  state through the engine (`Axes::set`, `dsl/axis.rs:140`) — the override is not a second kind of
  value, it is another writer of the same one, which is why the component's own body and the devtools
  readout see it. A mutation of the owner's own state is the owner's signal, never a public setter.
- **An axis is declared where it is owned.** A tag's axes are the axes *that tag* states: `<g>`
  declares the engine's five (`group::AXES`), a component declares its own in its signature. Nothing
  else can be named — `<g @my-thing={true}>` invents a vocabulary that no reader shares, so it is a
  compile error and not a publish. A condition already says this (`declares(…, "@foo")`, the
  `view!: this element does not declare `@foo`` assertion); the assignment `@foo=` is the half that
  still accepts any name, because it reaches `GroupElement::expose` (`group/mod.rs:448`), which no one
  reads. Both halves say no, and the message names the vocabulary the tag does have.
- **`@=group` takes a declared group, never a bare handle.** There is no "axes in scope": an
  interface is a type, written down and published, and the argument that carries it is declared
  (`#[axe(group)] axes: GroupAxes`) exactly as a props group is (`#[props] struct ChipProps { … }` +
  `#[expand] on: ChipProps`). The `Axes`/`AxisBits` handle an element minted at the call site
  (`ast.rs:246`, `props.rs:1203` `with_axes`) is what the type replaces.
- **An unbound axis is an error, never `false`.** A mask's zero is indistinguishable from "off", and for a
  typed axis `0` is a legal `usize`.
- **A rename is not worth a churn:** the declaration stays `#[axe]`; the doc says "axis".

## What an element's axes are

| where | the vocabulary | who states it |
| --- | --- | --- |
| `<g>`, `<col>`, `<row>`, `<scroll>` | `hovered`, `pressed`, `focused`, `disabled`, `selected` — closed | `group::AXES`, one list, the element's own |
| `<text>` | none today — an editable run takes focus, so `focused` is the first name it would own | it declares its own list or none |
| `<Comp>` | whatever the signature declares | `#[axe] open: bool`, or the group the component takes |

Two spellings read a vocabulary, one splats a group, and there is no fourth. This is the target, not
today — and every one of these spellings is landed:

```rust
<g if @hovered { … } />                      // ✓ declared by <g>
<g @pressed={pressed} if @pressed { … } />   // ✓ declared by <g>, republished from the body's axis
<g @hovered={true} if @hovered { … } />      // ✓ declared by <g>, overridden for this instance
<g @=axes />                                 // ✓ `axes: CompAxes`, a declared group
<g @my-thing={true} if @my-thing { … } />    // ✗ `view!: this element does not declare `@my-thing``
<Comp if @open { … } />                      // ✓ `open` is in Comp's signature
<Comp if @counts { … } />                    // ✗ not declared: the error names what Comp publishes
```

### A group is declared like a props group

The two halves of a component's surface take the same shape, and they should look it. Props groups
exist today (`#[props] struct ChipProps { click: Option<Handler<ClickInfo>>, … }` + `#[expand] on:
ChipProps`); axes get the mirror, and `@=` splats it:

```rust
#[axes]
struct GroupAxes { open: bool, pressed: bool }        // the interface, written down

#[component]
fn Comp(#[axe(group)] axes: GroupAxes, label: Prop<String>) -> impl IntoElement {
    let is_open = use_signal(false);
    expose!(open = is_open);                          // the signal IS the axis
    view! { <g @=axes @pressed={…} if @open { … } /> } // splat, or one publish per axis
}
```

A splat does not forward a handle — it publishes *this* component's implementation of the group's
names, so a body that binds only `pressed` gets a build error naming `open`, where `axes=axes` was
one line that could be forgotten in silence. Today's version is in `component_axes_probe.rs:33`:
the body writes `<row axes={axes} when={props_when} …>`, where `axes` and `props_when` are bindings
the *macro* put in scope — the case this replaces. Nothing checks that the body used them.


## Typed axes in the DSL — the analysis (2026-12-16)

`if @progress >= 0.8` is the question this section answers. The store is typed already
(`Axes::axis::<T>`, `Axis<T>`); what is missing is that the *DSL* keeps spelling an axis as a
boolean flag. Three facts decide the design, so they come first.

**1. The grammar is not the blocker.** The vendored parser (`crates/core/rstml`, our fork) already
parses the whole shape:

```rust
// crates/core/rstml/src/node/attribute.rs:240 — ConditionalAttribute
pub struct ConditionalAttribute {
    pub keyword_if: Ident,
    pub exposed_key: NodeName,              // `@progress`
    pub comparison: Option<ConditionalComparison>,  // `==` `!=` `<` `<=` `>` `>=`
    pub expected: Option<Expr>,             // `0.8`, `Status::Failed`, `@other`
    pub additional: Vec<(ConditionalJoin, ConditionalPredicate)>, // `&&` / `||`
    pub attributes: Vec<NodeAttribute>,
}
```

and the lowering is already comparison-aware (`engine/ast.rs:57`):

```rust
if let (Some(comparison), Some(expected)) = (comparison, expected) {
    quote! { IntoProp::into_prop((#binding).clone()).evaluate() #comparison (#expected) }
} else {
    quote! { IntoProp::<bool>::into_prop((#binding).clone()).evaluate() }
}
```

**2. The binding is the whole bug.** `#binding` is `__axes.has("name")` — a `bool`. Replace it with a
typed read and every comparison arm above starts working, without touching the parser.

**3. Inference cannot recover the type.** `@progress >= 0.8` leaves the left side's type
unconstrained: `0.8` is `{float}`, so the compiler would default it to `f64` and reject an `f32`
axis, or accept `f64` and be wrong. A typed read must therefore get its type from somewhere the
compiler already knows: **the declaration**. `AxisSpec` (`{ name, kind }`) does not carry it, and it
should not — a `&'static [AxisSpec]` cannot hold a type. The declaration's *accessors* can, because
`#[axes]` generates one per field and each has a concrete return type.

### The rule

> `@name` is not a flag, it is a read of the tag's declared axis. The declaration says the type, so
> the read is typed: `@name` lowers to the group's own accessor.

```rust
#[axes]
struct DownloadAxes { progress: f32, status: Status }

// what `@progress` lowers to on <Download>, at the call site and in the body alike
<DownloadAxes as AxesGroup>::with(handle.clone()).progress()     // Axis<f32>
```

The macro names the **accessor**, never the type. `Axis<f32>` in hand, the rest of the expression is
ordinary Rust, checked by ordinary inference:

```rust
if @progress >= 0.8 { … }          // Axis<f32>.get() >= 0.8        — 0.8 infers as f32
if @status == Status::Failed { … } // Axis<Status>.get() == …       — a struct/enum axis
if @a && !@b { … }                 // two reads, joined
w={@progress * 300.0}              // a live prop, see below
```

### Why this is structural, not a check

There is no second table to keep in sync, which is the whole point. The accessor and the `AxisSpec`
are generated by the same loop over the same fields (`macros/src/axes_group.rs`), so:

- a name exists in the DSL **iff** a typed reader for it exists — one declaration, two projections;
- a field the author adds gets both, with no list to update;
- a name a tag does not declare still fails the existing `const assert!(declares(AXES, name))`,
  which is a `const` scan over the same declaration.

That is the "vacuously true" shape: nothing to audit, because a mismatch cannot be written down.

### What this does not solve, recorded rather than hidden

- **A call-site arm on a non-live prop is still build-time.** `if @x { tone=… }` on `tone: Option<u32>`
  evaluates once, because a plain prop is a value. That is the `Prop::when` item, not this one.
- **"Declared but never published" is a runtime fact, not a build error.** `Axis::get` names the axis,
  its type and the `expose!` line to add; a flag reads `false` (momentary means "true while it holds",
  so an unwritten `hovered` before the first pointer event is `false`, not unknown). Making it a build
  error needs a publish table that does not exist.
- **Cross-instance reads** (`@username.valid`) need component refs — future, and orthogonal. A *single*
  instance's struct axis works (`@item.kind`), so this is about naming a sibling, not about fields.

## p1 — an app author meets it now

## p2 — the shape is wrong, the work is larger

- [ ] 🧭 **A prop's condition is a composition, and the `*_when` family still exists** — `Prop::when`
  and `Prop::peek` landed, `@name` reads in value position, so what is left is the *deletion*: 44
  `*_when` setters, the `PropsWhen` bag and the `CONDITIONAL` schema flag (47 references) are a second
  door for a concept that is now one `Prop`.
  - Why: while the family exists, every new prop gets two doors and one of them is picked by a schema
    bit, and `if @x { p=v }` keeps two lowerings depending on whether the target is a painted slot.
  - Where: `elements/group/{mod,shorthands}.rs`, `dsl/props_when.rs`, `elements/schema/src/lib.rs`,
    `macro-support/src/schema/group.rs`.
  - Gate: `rg "fn [a-z0-9_]+_when\b"` finds only `use_interval_when`; `conditional_setters_probe.rs` is
    deleted with the setters it pins; `<g w={100} if @hovered { w=320 } />` still compiles and its arm
    resolves through `Prop::when`.
  - **Both shapes landed 2026-12-16: 24 names, 24 twins gone, and two helpers that cover the rest.**
    `arm_part` (a part merges, its identity when off) and `arm_or` (a value composes, the base when
    off, the type's default when no base) are the whole of a conditional layout write — every remaining
    name is one field made a `Prop` plus one of those two calls.**
  - **The merged families: padding and margin (14 names).** `GroupElement::gated(condition, |g| g.p(8))`
    runs the *ordinary* setter with the condition in force, so there is no `p_when` twin left to drift:
    the schema marks `p`/`px`/`py`/`pt`/`pb`/`pl`/`pr` `GATED`, the lowering calls them plainly inside
    `gated`, and the field is one `Prop<Padding>` the parts merge into (`Prop::combine`), with an
    inactive arm contributing the merge's *identity* rather than a zero. That last part is the whole
    trick: `if @pressed { p=16 }` over `p=4` reads 4 while the arm is off, because `Padding::ZERO` states
    nothing about any side (probe: `padding_part_probe.rs`, both halves). Seven names and their twins
    gone; margin is the same field and the same seven twins (`Border`-style precedence lives in
    `Margin::merged`, so nothing new was needed).
  - **The replacing family: `is_overlay`, `overscroll`, `isolate_children`, `w`, `h`, `z`, `transform`,
    `visible`, `scroll_offset_x`, `scroll_offset_y`.** These are one-value props, so an arm is the
    base's `when` and an inactive arm leaves the base standing (probes: `gated_value_probe.rs` —
    a size arm flips 100 → 320 → 100 through the engine, and a plain slot stays static where a gated
    one becomes a binding). The three layout ones were also *static* before (`is_overlay(on: bool)`),
    so `overscroll={producer}` is new. **18 twins and two `prop_when` remain** (18 + 24 migrated + 2 =
    the 44 the item counted), and none of them is unblocked: `col`/`row`/`justify`/`items`/`place`/
    `flow_wrap` write `LayoutConfig`, which is a core type shared with the style, so they need that
    field refactor first; `clip` (with `clip_x`/`clip_y`) and `gap` (with `gap_x`/`gap_y`) are
    part/whole cases whose sibling parts cannot express "unstated" in the current types (`ClipAxes`
    and `Gap` have no absent axis); `scrollable` implies `clip`, so a gated one has to gate a side
    effect; `position`/`anchor`/`aspect_ratio` have no `IntoProp` impl for their value types; and the
    `x`/`y` pair is blocked by the transition finding below.
  - **Two findings block the rest, both checked in the tree 2026-12-16, neither a guess.**
    First, the family is not one mechanism: seven names are already `Prop`-shaped
    (`conditional_{width,height,z_index,transform,x,y,visibility}` are `Vec<(condition, Prop<T>)>`),
    ~30 are plain values resolved through `DynamicGroupLayout`, and the painted slots are
    `GroupPropEntry.active`. So "delete the setters" is really "make every layout slot a `Prop`" — the
    shape the padding slice above now demonstrates —
    which is the same refactor `clunky.md`'s five-length-types item is gated on. Second, the gated
    `x`/`y` *transition* path consumes the arm list **as data** — `transition.gates(fallback).gate_all(gates)`
    in `into_def`, because interpolation needs each gate separately to animate an arm activating or
    deactivating. A composed `Prop` cannot hand that structure back, so a naive deletion costs
    animated gated motion. The honest order is: layout slots become `Prop` (one field first), the
    transition layer learns to read a composed prop's gates or the property is decided away, then the
    setters go. Nothing here should be started by deleting a setter.

  ```rust
  // today — two doors for one concept: a setter, and a conditional twin per prop
  <g w={100} if @hovered { w=320 } />      // through `w_when`, one of 44
  <g w={@progress * 300.0} />              // already `Prop::dynamic`, no twin needed
  // after — one door: the arm composes the prop, and no `_when` setter exists
  <g w={Prop::from(100.0).when(|| hovered, 320.0)} />
  ```

- [ ] 🧭 **An axis can be republished on an inner element** — `@=axes` publishes a whole declared group
  and is landed; `@hovered={hovered}` does not exist, because `Axis::set` takes the declared type and
  the blanket that would also accept an `Axis<T>` collides with the identity impl (the wall `From`
  hits). A body can therefore republish an interface wholesale but not one name selectively, which is
  what a `SearchBox` needs: `focused` from an `Input`, `hovered` from a `row`, `empty` from a computed.
  - Why: a composition of three sources into one interface is the case the whole feature exists for,
    and today it can only be spelled by giving each inner element its own group.
  - Where: `dsl/axis.rs` (`Axis::set`'s bound), `engine/generic.rs` (`@name=` lowering).
  - Needs: a decision between two doors, neither free. A wrapper type at the macro level
    (`AxisSource::of(axis)`) keeps one spelling and costs a new name at every republish; a distinct
    spelling (`@hovered=*hovered`) is unambiguous for free and puts the cost on the reader.
  - Gate: one tag publishes three axes of three different origins into one declared group, and no
    inner element needs a group of its own.

- [ ] 🐛 **A direct cycle is reported, not refused** — the *mediated* half landed 2026-12-16: a frame
  that cannot settle is stopped at its budget and filed as one `unstable` incident with the stuck nodes
  as its detail, so `<g w={…writes what it reads…} />` costs one row and one count instead of a silently
  spinning frame (probe: `unstable_frame_probe.rs` — three frames, one row, `count >= 2`). What is still
  open is the *direct* case the item asked to be refused at build: `<Comp if @disabled { disabled={false} } />`
  compiles and oscillates, and a build error naming both sides is the only answer that helps an author
  before they run it.
  - Why: a report tells you a view spins after the fact; a refusal tells you which two lines made the
    loop. The mediated case cannot be a compile error (the loop closes through layout or the pointer),
    which is why the two halves are answered differently and this item keeps only the second.
  - Where: `macros/src/engine/generic.rs` (`@name=` lowering — the write that closes the loop is the
    override), `macros/src/engine/props.rs` (`__when_<prop>` — the read that closes it).
  - Gate: `<Comp if @disabled { disabled={false} } />` is a build error naming the prop and the axis it
    feeds; the mediated case keeps its `unstable` row.
  - Where it is filed: `runtime/scheduler.rs` (`report_unsettled`, called by both bounded drains — 16
    passes before layout, 8 after it), `runtime/incident/value.rs` (`IncidentKind::Unstable`).

## p3 — worth doing, nothing blocks on it

- [ ] 🔬 **Registration cost, measured** — the one number the invalidation design still rests on: a hover
  over 200 paint bindings and no measure binding, the same with 20 measure bindings, and allocations per
  node per domain, against today's polled closures.
  - Why: the previous draft rejected reactive axes on estimated overhead and designed around the estimate;
    the DSL does not change either way, but whether a subscriber is affordable decides the implementation.
  - Where: `crates/riode-bench` (the frame harness), `runtime/scheduler.rs`.
  - Gate: three numbers in the bench output, quoted in this file's successor before the work is written.
  - Needs: p2's `Prop` item, since the comparison is between the two evaluations.

- [ ] 🧭 **An instance is addressable from outside its header** — `ref={username}` reusing `ElementRef`
  (which today pulls geometry and events but never state, `dsl/element_ref.rs:33`) or a `@username.valid`
  namespace.
  - Why: two `Input`s in one body have two `focused` axes and no way for a sibling to read either; a form
    that cannot ask "are both valid" cannot be built.
  - Where: `dsl/element_ref.rs`, `engine/ast.rs` (`ref` attribute), `dsl/axis.rs`.
  - Gate: a `Button` is configured from two children's axes with no signal of its own.

- [ ] 🧭 **A devtools panel can read an interface** — names, types, sources and current values per
  component instance.
  - Why: an axis that "does nothing" is the current failure mode, and the panel is how an author tells a
    broken invitation from a broken condition.
  - Where: `crates/core/riode-devtools`.
  - Gate: the panel lists a component's declared axes with their bound source and live value.

## Where the design is written down

The reasoning behind the shape is in the git log (`docs(axe): an axis is a component's reactive output`).
Page work is queued in `documentation.md`. One spelling decision is still
outstanding — how an axis is republished on an inner element (p2, above).
