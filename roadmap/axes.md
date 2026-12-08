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
today — the two p1 items below are the halves that are still open:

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

### What has to exist for it

**(a) A tag can name its group type.** `HasAxes` carries a const list, which is the const-assertion
surface but cannot carry a type. A second, tiny trait carries the type:

```rust
pub trait AxesAccess { type Group: AxesGroup; }
```

- `#[component]` generates it beside `HasAxes` when the `#[axe(group)]` argument is present;
- an element implements it, `impl AxesAccess for GroupElement { type Group = GroupAxes; }`.

Kept separate from `HasAxes` rather than merged because associated type defaults are unstable: a
merged trait forces the vacuous `impl HasAxes for Bare {}` (there is one, in `axis_tests.rs:19`) to
name a type it does not have. Two traits, two questions: *which names* (const) and *which type
answers them* (associated type).

**(b) `<g>` needs a real group.** Today `<g>`'s five names are a hand-written list
(`group/mod.rs:295`: `&[HOVERED, PRESSED, FOCUSED, DISABLED, SELECTED]`), which is exactly the
duplication (a) exists to remove:

```rust
#[axes]
pub struct GroupAxes { hovered: bool, pressed: bool, focused: bool, disabled: bool, selected: bool }

impl HasAxes for GroupElement { const AXES: &'static [AxisSpec] = GroupAxes::AXES; }
impl AxesAccess for GroupElement { type Group = GroupAxes; }
pub type AxisGroup = GroupAxes;      // the module-level answer `view!` names, like `group::AXES`
```

An element's axes then go through the same machinery as a component's — which is what "an element is
a component" means here: it declares its interface in the DSL's own syntax.

**(c) `Axis<T>` learns the two write shapes.** `@name={…}` today forces `IntoProp::<bool>` at the
macro (`generic.rs:946`, `ast.rs:302`), so an override can only be a flag and a *forward* cannot be
written at all. One door, type-checked against the declaration:

```rust
impl<T: Clone + 'static> Axis<T> {
    pub fn set(&self, source: impl IntoAxis<T>);   // an override, or another instance's axis
    pub fn get(&self) -> T;                        // typed: nothing published is an error
    pub fn is_set(&self) -> bool;                  // a flag: nothing written reads false
}

pub trait IntoAxis<T> { fn write(self, axis: &Axis<T>); }
impl<T: Clone + 'static> IntoAxis<T> for T { … }          // `@open={true}`
impl<T: Clone + 'static> IntoAxis<T> for Axis<T> { … }    // `@hovered={hovered}` — publish, not copy
```

```rust
<Comp @open={true} … />        // override: writes the instance's value
<g @hovered={hovered} … />     // forward: publishes the axis `hovered` as this box's `hovered`
<y @hovered={2} … />           // ✗ `Axis<bool>` takes a bool: the declaration types the override
```

`2` failing is the win: the override is checked against the declared type, which no spelling could do
while `@name` meant "a bit".

**(d) Value position is live by construction.** A value expression that mentions an axis cannot be a
snapshot, so the macro wraps the whole expression:

```rust
// written
<Download w={@progress * 300.0} />
// lowered
{ let h = handle.clone();
  group().w(Prop::dynamic(move || {
      let g = <DownloadAxes as AxesGroup>::with(h.clone());
      g.progress().get() * 300.0          // f32
  })) }
```

`w` takes `impl IntoProp<Sizing>`, and the closure yields `f32`, so the last piece is a conversion the
matrix already has for signals (`dsl/prop.rs:76`: `impl IntoProp<Sizing> for Signal<f32>`):

```rust
impl IntoProp<Sizing> for Prop<f32>   // and the few pairs a typed prop actually needs
```

One rule covers every prop and every type: **a value that mentions an axis is live**. Without the
wrapper the expression would freeze at build time and look identical at the call site — the failure
mode this rule removes for good.

**(e) Struct axes need nothing extra, and that is the payoff.** `@name` is one axis; everything after
it is Rust:

```rust
#[axes] struct RowAxes { selected: bool, item: RowData }

<Row if @item.kind == Wide { fill="green" } w={@item.width} />
```

No dotted axis names, no reflection, no per-field DSL grammar. `@item` reads `RowData` and `.kind` is
a field. The one cost is a clone per evaluation; where that matters, the read can borrow:

```rust
impl<T: Clone + 'static> Axis<T> {
    pub fn with<U>(&self, f: impl FnOnce(&T) -> U) -> U;   // `@item.width` could lower through this
}
```

### What this does not solve, recorded rather than hidden

- **A call-site arm on a non-live prop is still build-time.** `if @x { tone=… }` on `tone: Option<u32>`
  evaluates once, because a plain prop is a value. That is the `Prop::when` item, not this one.
- **"Declared but never published" is a runtime fact, not a build error.** `Axis::get` names the axis,
  its type and the `expose!` line to add; a flag reads `false` (momentary means "true while it holds",
  so an unwritten `hovered` before the first pointer event is `false`, not unknown). Making it a build
  error needs a publish table that does not exist.
- **Cross-instance reads** (`@username.valid`) need component refs — future, and orthogonal. A *single*
  instance's struct axis works (`@item.kind`), so this is about naming a sibling, not about fields.

### Work list, in the order it can land

1. ✓ **landed** `GroupAxes` in `riode-elements`: `<g>`'s five names are one declaration, the
   hand-written `&[HOVERED, PRESSED, …]` is deleted, and `group::AxisGroup` names the type.
2. ✓ **landed** `AxesAccess` (`type Group: AxesGroup`), generated by `#[component]` beside `HasAxes`
   and implemented by `GroupElement`.
3. ✓ **landed** Condition lowering: `#binding` is the tag's accessor, so `<g if @hovered>` reads
   `Axis<bool>` and `<Comp if @progress >= 0.8>` reads `Axis<f32>` — `typed_condition_probe.rs` pins
   both the threshold arm and that the handle and the arm read one value.
4. ✓ **landed** negation: `if !@hovered` and `if @a && !@b` now parse (`rstml` gains a `negated`
   field on the condition and each joined predicate) and lower to `!(…)` around the read —
   `typed_condition_probe::a_predicate_can_be_negated` pins that a box drops its fill the moment the
   pointer arrives.
5. ✓ **landed** `Axis<bool>::is_set` — a flag reads `false` when nothing wrote it, and the method
   exists only for `Axis<bool>`, so a bare `if @progress` is a "no method" error instead of a
   plausible `false`.
6. ✓ **landed** Value position. `@name` in a value needed a **token pre-pass**, because `@name` is
   only valid in *name* position (`rstml::NodeName::Exposed`) — `w={@progress * 300.0}` does not parse
   as an `Expr` at all. `engine/axis_value.rs` runs ahead of the parser and rewrites each tag's value
   groups, and one rule covers every prop and every type: **a value that mentions an axis is live**.
   The whole expression becomes `axis::__riode_axis_live(move || …)`, the marker the scan looks for to
   know the tag must mint its handle at all (a tag with no condition and no override still binds one
   when a value reads an axis). `@name` inside an `if` arm's body is rewritten too, and a tag that
   declares no axes gets a `compile_error!` at the name instead of a parse error in the middle of an
   expression. Two conversions the live value needed (`Prop<f32>` → `Sizing`/`Size`, the same pairs the
   signal lane has); a `Prop<f32>` reaching a `Sizing` slot is now one impl, and `scroll/thumb.rs`
   spells its two sizes as typed props because `f32` reaching both a `Sizing` and a `Prop<f32>` slot
   stopped being inferrable as one tuple. Two probes, one per lane: a body reading its own axis
   (`w={@progress * 300.0 + 40.0}`, 40 → 340 after the press) and a call site reading the child's
   (`<Frame w={@progress * 300.0 + 40.0} />`).
7. ✓ **half-landed** the override. `@name={value}` no longer coerces to `IntoProp::<bool>`: it goes
   through the declaration's accessor, `axis.set(source)`, which takes the *declared* type — so
   `@progress={0.5}` writes an `f32`, `@hovered={2}` is a type error, and a signal handed to it is
   published rather than snapshotted (`set` writes a value, publishes a `Prop`). Pinned by
   `an_override_takes_the_declared_type` (0.5 widens the box, 0.1 does not). **Forwarding is not
   landed, on purpose**: `@hovered={hovered}` needs the same single door to accept an `Axis<T>` as
   well as a `T`, and the blanket `impl IntoAxis<T> for T` that would allow it collides with
   `impl IntoAxis<T> for Axis<T>` (the same coherence wall `From` hits). Two ways out, neither taken:
   a distinct spelling for a re-publish, or a wrapper type at the macro level. It should not be
   guessed at — `roadmap/clunky.md` shows what a second spelling costs.
   Also landed with it: **a splat answers its own reads**. `<g @=axes if @progress …>` used to read
   through `<g>`'s own five names and refuse `progress`; a splatted group is now read as a value
   (`axes.progress()`), its clone is taken per arm closure (a `move` closure that called
   `axes.progress()` moved the whole group, which demo1 caught), and the compile-time `declares`
   assertion is skipped for a splat because the method call is the stronger check.
8. ✓ **landed** a struct axis, and it needed one grammar piece rather than machinery: a predicate can
   name a **field path** off the axis's value (`if @item.kind == Flavor::Wide`), which the fork now
   parses as `access: Vec<Ident>` on the condition and each joined predicate and lowers to
   `axis.get().kind`. The read stays one axis; everything after it is Rust — a field, an enum
   comparison, a number in a size (`w={@item.width}`). `typed_condition_probe::a_struct_axis_…` holds
   all three: the width follows `item.width` and the height follows `item.kind == Flavor::Wide`, which
   is a struct axis projected into two domains with no new mechanism.
9. A **forward** (`@hovered={hovered}`) once its spelling is decided — see item 7.

## p1 — an app author meets it now

## p2 — the shape is wrong, the work is larger

- [ ] 🧭 **`Prop<T>` reads, and `@name` becomes a value** — `Prop` has three variants and no `get`, `peek`
  or `when` (`reactive/prop.rs:30`); no untracked read exists anywhere in the tree. This item is what makes
  `w={@progress * 300.0}` possible, and it deletes `PropsWhen`, the 42 hand-written `*_when` setters and the
  `CONDITIONAL` schema flag.
  - Why: a conditional is a composition of reactive values, not a parallel prop system. While the `*_when`
    family exists, every new prop gets two doors and one of them is picked by a schema bit.
  - Where: `reactive/prop.rs`, `dsl/props_when.rs`, `elements/group/{mod,shorthands}.rs`,
    `elements/schema/src/lib.rs`, `macro-support/src/schema/group.rs`.
  - Gate: `rg "fn [a-z0-9_]+_when\b"` finds only `use_interval_when`; `conditional_setters_probe.rs` is
    deleted with the setters it pins; `<Comp label={format!("{}", count)} />` is live without a rebuild.
  - Progress 2026-12-16: `Prop::peek` and `Prop::when` landed with an untracked read
    (`reactive::runtime::untracked`, which the runtime did not have — every read subscribed, so a
    question could not be asked without becoming a dependent). `prop_read_tests` pins that `evaluate`
    subscribes and `peek` does not, that `when` re-reads its condition, and that nesting composes.
    What remains is the lowering: `if @x { p=v }` still emits `*_when`, and `@name` is still not a
    value position.
  - Needs: `clunky.md`'s one-slot `IntoProp` item, so a `Prop<f32>` can reach a `Sizing` slot.

  ```rust
  // before — 42 setters, a bag, and a schema bit choosing between them
  <g w={100} if @hovered { w=320 } />
  <Comp if @x { p=v } />                    // → PropsWhen → applied to the body's box
  // after
  <g w={Prop::from(100.0).when(|| hovered, 320.0)} />   // what `if @hovered { w=320 }` lowers to
  <g w={@progress * 300.0} />                           // an axis read in value position
  ```

- [ ] 🧭 **The component's interface replaces the mask argument** — the mask is minted at the call site
  (`ast.rs:246`) and put in scope for the body beside `props_when` (`props.rs:1181`), so a body can
  neither expose anything nor be read. New: `<Comp>Axes` with one `AxisSlot<T>` per declared axis, an
  `Axis<T>` reader for the caller, and `expose!(open = is_open)` in the body. **Nothing is in scope
  that the signature does not name:** a body that wants to splat an interface takes the group as an
  argument (`#[axe(group)] axes: CompAxes`), and the bare `axes` binding the macro injects today
  (`component_axes_probe.rs:33`) is deleted.
  - Why: the caller builds props before the body runs, so a caller can only capture *where* the value will
    be — the slot is that deferred connection, and it is what turns a write-only handle into an interface.
  - Where: `riode-core/macros/src/component_axes.rs`, `dsl/axis.rs`, `dsl/component.rs`,
    `macros/src/engine/props.rs` (`build`, `component_call`), `reactive/prop.rs`.
  - Gate: a component exposes a signal as `@open`, a caller configures a prop from it, and a test shows the
    prop changing without the calling body re-running.
  - Progress 2026-12-16: the group is a declared type now (`#[axes] struct ButtonAxes { … }`,
    `#[axe(group)] axes: ButtonAxes`, `<row @=axes>`), and the bare `axes` binding, `axes={handle}`,
    `with_axes` and `axes_handle` are gone. What the group did **not** change is the bit order: a splat
    still reads `bit(group::AXES, name)` — the box's list — so a body may write `if @pressed` on a group
    that does not publish `pressed`, and the box is still what names the bits. That conflation is this
    item's, and it is the last thing keeping `AxisBits` alive.
  - Progress 2026-12-16 (latest): **`expose!` landed** — `expose!(open = is_open)` publishes a
    signal as a declared axis, through `Axes::publish`, with the handle `#[component]` now puts in
    scope for a `#[axe(group)]` argument (a body no longer spells `axes.handle()`). `expose_probe.rs`
    pins both halves: the press reaches the published axis, and the caller's `if @open { fill=… }`
    applies without the caller's body running again. The vocabulary is open too —
    `#[axes] struct PanelAxes { open: bool }` compiles, an app name is momentary, and the engine's
    five are the only ones that come from a constant. What that probe also shows is the next
    blocker, unrelated to axes: the caller's arm only reached the box because the body wrote
    `when={props_when}`, so a prop-bearing arm is still build-time (`Prop::when` is the fix).
  - Progress 2026-12-16 (later): **the mask is gone from the store.** `AxisMask`, `AXIS_CAPACITY` and
    `bit()` are deleted; `Axes` is now `{ state: Rc<RefCell<AxesState>> }` over `AxisSlot { name, value,
    source }` and answers by **name** — `declares`, `has`, `set`, `clear`, `write`, `publish`,
    `snapshot`. `AxisBits` survives as a two-field shim (`handle`) exposing only `declares`,
    `is_disabled`, `is_selected`, `set_disabled`, `set_selected`, so the router and the hit test keep one
    type to pass; it no longer names anything by index. The macro half follows: a condition emits
    `has("hovered")` and a write emits `write("hovered", on)`, and a minted handle is
    `Axes::declaring(<Tag as HasAxes>::AXES)` — which also fixed a real bug, an `AxesGroup::default()`
    used to declare nothing at all, so a group's own splat wrote into an empty vocabulary. Two
    consequences worth keeping: the "read the box's list, never the component's" rule that
    `riode-widgets/src/field/mod.rs` had to carry is now unnecessary (a name is a name), and
    `AxisSlot::publish` is the substrate `expose!` needs, so the next item is a macro, not a store.

  ```rust
  // before — the handle is opaque: the body cannot expose, the caller cannot read
  #[component] fn Dropdown(#[axe] open: bool, items: Prop<Vec<Item>>) -> impl IntoElement { … }
  // after
  #[component] fn Dropdown(#[axe] open: bool, items: Prop<Vec<Item>>) -> impl IntoElement {
      let is_open = use_signal(false);
      expose!(open = is_open);
      view! { <col> … </col> }
  }
  ```

- [ ] 🧭 **An unbound axis is an error, never `false`** — a declared axis with no source reads a
  named initialization error, not a default. The initial value is declared as
  `#[axe(default = false)] open: bool` (owner's call, 2026-12-16: keeps the type the only thing after
  the name).
  - Why: a mask's zero is indistinguishable from "off"; for `@count: usize` zero is a legal count, and a
    caller reading it gets a plausible lie.
  - Where: `component_axes.rs` (parse), `dsl/axis.rs` (`AxisSlot::bind`, `Axis::get`).
  - Gate: reading before `bind` is one error naming component, axis and the element that read it.
  - Gate detail: a component that declares `open` with no `default` and binds nothing fails to build,
    naming `open`; `#[axe(default = false)] open: bool` binds it to `false`.

- [ ] 🧭 **The vocabulary is the component's, and an axis is typed** — the store and the declaration
  are open and typed; the *DSL spelling* is what remains (`if @progress >= 0.8`, `w={@progress * 300.0}`,
  forwarding, struct axes). `Option<ItemId>`, `f32`, an app enum and a struct are the same mechanism.
  - Progress 2026-12-16: **the store is typed and the vocabulary is open.** `AxisSlot` holds
    `Option<Rc<dyn Any>>` for the written value and `Option<Rc<dyn Fn() -> Rc<dyn Any>>>` for the
    published source — `Any` rather than an enum of blessed types, because an enum would put a closed
    list back where one was just deleted. `#[axes] struct MeterAxes { progress: f32 }` compiles; the
    reader is `Axes::axis::<f32>("progress") -> Axis<T>` with `get`/`get_or`/`is_bound`, and an
    unbound `get` panics naming the axis, its type and the `expose!` line to add. `has` stays the
    boolean form (`if @name`): a float reads `false` there, not a coercion. `write_flag` kept the
    changed-answer the router needs, `write` took the generic form the override needs. Pinned by
    `axis_tests` (typed read, wrong-type read is `None`, unbound panic message) and
    `expose_probe::a_typed_axis_carries_a_value_the_dsl_cannot_spell_yet`, where a body publishes an
    `f32` and derives its own stroke condition from it. **What is left is the DSL spelling**:
    `if @progress >= 0.8` and `w={@progress * 300.0}` need `@name` in value position, i.e. the
    comparison parse plus a typed read emitted by the macro — not a store problem any more.
  - Progress 2026-12-16 (later): the group generates **one typed reader per declared field**, so a
    body writes `axes.progress().get()` — the name and the type come from the declaration it already
    wrote, and an `#[axes]` struct is now both the vocabulary and the accessor surface. The DSL value
    position has a design question left, and it is answered in **"Typed axes in the DSL — the
    analysis"** above: the declaration is the only place a type can come from, so `@name` lowers to
    the group's generated accessor (`<G as AxesGroup>::with(handle).name()`), and the macro names the
    accessor rather than the type. The parser already accepts the comparison (`rstml`'s
    `ConditionalComparison`), and the lowering already emits it — only the binding is wrong. The work
    list at the end of that section is the order to land it in.

  - Why: `open`, `checked`, `dragging`, `empty`, `status` are the names an app's components have; a closed
    list means the feature stops at the engine's own five.
  - Where: `component_axes.rs` (vocabulary and spec generation), `dsl/axis.rs` (`AxisSpec`, `HasAxes`).
  - Gate: a component declares `open` and `progress`, a signal drives each, and `if @progress >= 0.8`
    compiles while `@progress == "x"` does not.

  ```rust
  // before — ✗ "unknown axis `open`; the engine vocabulary is hovered, pressed, focused, disabled, selected"
  #[component] fn Panel(#[axe] open: bool) -> impl IntoElement { … }
  // after
  <Download if @progress >= 0.8 { fill="green" } if @status == Failed { fill="red" } />
  ```

- [ ] 🧭 **Forwarding is forwarding, and a splat is a declaration** — `@hovered={hovered}` republishes one
  axis on an inner element; `@=axes` publishes a whole declared group (the p1 item above); a body can
  compose several sources into one interface. Every one of these names something the tag or the group
  already declares — a republish never invents a name, so `@hovered={hovered}` on a `<g>` is legal only
  because `<g>` declares `hovered`.
  - Why: `axes=axes` is a handle that arrives and is never checked, so a body that forgets the line loses
    every condition silently, and a body that binds half the group still looks finished. A splat over a
    declared group makes the missing half a build error.
  - Where: `engine/generic.rs` (`@name=` lowering), `component_arms.rs`, `elements/group/mod.rs`.
  - Needs: the p1 group item, which is the mechanism the splat publishes.
  - Gate: a `SearchBox` whose `focused` comes from an `Input`, `hovered` from a `row` and `empty` from a
    computed works; `axes=handle` no longer exists in the tree; a group with an unbound name fails to
    build, naming it.

  ```rust
  // before — plumbing in scope, one line, forgotten silently
  #[component] fn Button(#[axe] hovered: bool, #[axe] pressed: bool, label: String) -> impl IntoElement {
      view! { <row axes={axes} when={props_when} if @hovered { … } /> }
  }
  // after — the group is a type, and the splat publishes it
  #[axes] struct ButtonAxes { hovered: bool, pressed: bool }
  #[component] fn Button(#[axe(group)] axes: ButtonAxes, label: Prop<String>) -> impl IntoElement {
      view! { <row @=axes @hovered={hovered} if @hovered { … } /> }
  }
  ```

- [ ] 🐛 **A cycle terminates, or is refused** — `<Comp if @disabled { disabled={false} } />` is a value that
  depends on itself; `<g w=200 if @hovered { w=50 } />` oscillates when the pointer sits on the part that
  disappears.
  - Why: axes are the only feature that feeds a component's output back into its input; without a rule the
    first app to write one hangs the frame and there is nothing in the tree to explain it.
  - Where: `dsl/group_def.rs` (binding registration), `runtime/scheduler.rs` (drain passes).
  - Gate: the direct case is a build error naming both sides; the mediated case settles within a bounded
    number of passes and the frame reports the count.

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
Page work is queued in `documentation.md`; no spelling decision is outstanding.
