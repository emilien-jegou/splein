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

## p1 — an app author meets it now

- [ ] 🐛 **An undeclared axis is refused, on every tag** — `@foo=` reaches `GroupElement::expose`
  (`group/mod.rs:448`) for any name at all, and no one reads the list: `<g @my-thing={true}>` compiles,
  does nothing, and reads exactly like the `@pressed=` one line above it that works. The *condition* half
  is already refused (`declares(…, "@foo")` → `view!: this element does not declare `@foo``); the
  assignment half has no check at all, and `<text>`/`ref`-style elements carry the same `expose`.
  - Measured 2026-12-16: `<g @my-thing={true} if @my-thing { w=20.0 } />` **compiles and never fires** —
    the assignment puts `my_thing` in `exposed_values`, and `collect_axis_conditions` skips a name that is
    already exposed, so the `declares` assertion is never planted. The condition *without* the assignment
    is refused (`evaluation panicked: view!: this element does not declare `@my_thing``). Two paths, two
    answers, and the one that compiles is the one the owner wrote.
  - Why: this is the failure the whole feature exists to end — "the axis did nothing" — and the tree can
    produce it in one line without a component in sight.
  - Where: `engine/generic.rs` (`exposed_name` branch of the builder loop, `axis_seeded_exposed`),
    `elements/group/mod.rs:448` (`expose`), `elements/text/mod.rs` (`expose`), `dsl/axis.rs` (`declares`).
  - Gate: `<g @my-thing={true} />` fails to build naming the element's vocabulary, while
    `<g @hovered={true} />` is the override of a name `<g>` does declare; the check is the same one the
    condition already has (`declares`), so an assignment and a read of the same name cannot disagree.
  - Found 2026-12-16 in the owner's review: "no more `<g @myundefinedaxe={true} if @myundefinedaxe { … }>`".

  ```rust
  // today — the assignment claims the name, and claiming it is what silences the check
  <g @my-thing={true} if @my-thing { w=20.0 } />   // compiles, never fires
  <g if @my-thing { w=20.0 } />                    // ✗ `view!: this element does not declare `@my-thing``
  // after — one answer: the assignment is refused, naming what <g> actually has
  <g @hovered={true} />                            // ✓ declared by <g>
  <g @my-thing={true} />                           // ✗ `view!: this element does not declare `@my-thing``
  ```

- [ ] 🧭 **An axes group is a declared type** — the mirror of a props group. `#[axes] struct ButtonAxes {
  hovered: bool, pressed: bool }` states the interface; `#[axe(group)] axes: ButtonAxes` declares the
  argument that carries it; `@=axes` publishes it on an element. What it replaces is everything an author
  can name today without declaring anything: the `axes` and `props_when` bindings the macro injects into
  the body (`component_axes_probe.rs:33`), the `axes={handle}` attribute (`engine/generic.rs`,
  `axes_binding`), and the builder's `with_axes`/`axes_handle` (`props.rs:1203`).
  - Why: props already have this shape and axes do not, so a component's two halves read as two different
    mechanisms. A group also makes "which names does this component publish" a *type*, which is what the
    call site, the devtools panel and the missing-half error all need to read.
  - Where: new `#[axes]` attribute macro beside `#[props]` (`riode-core/macros/src/lib.rs`),
    `engine/props.rs` (`axe_names`, the `#[axe]` skip at `:62`), `component_axes.rs` (specs, bit order),
    `engine/generic.rs` (`@=`, `axes_binding` deletion), `props.rs:1203` (`axes_support`).
  - Gate: a component declaring a group exposes exactly its names; `@=axes` on a tag publishes them; a
    body that binds half the group fails to build naming the other half; `grep 'axes_handle\|with_axes'`
    is empty.
  - **Decided 2026-12-16: the struct attribute is `#[axes]`**, the argument's is `#[axe(group)]`. No
    open question left on the spelling; what the item owes is the mechanism.

  ```rust
  // before — nothing declared, two names in scope, a handle passed by hand
  #[component] fn Button(#[axe] hovered: bool, #[axe] pressed: bool, label: String) -> impl IntoElement {
      view! { <row axes={axes} when={props_when} if @hovered { fill="#2a2a31" } /> }
  }
  // after — the interface is a type, the splat publishes it, the missing half is an error
  #[axes] struct ButtonAxes { hovered: bool, pressed: bool }

  #[component] fn Button(#[axe(group)] axes: ButtonAxes, label: Prop<String>) -> impl IntoElement {
      view! { <row @=axes if @hovered { fill="#2a2a31" } /> }
  }
  ```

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

- [ ] 🧭 **The vocabulary is the component's, and an axis is typed** — `component_axes.rs:24` refuses
  anything but the five engine names, and every axis is a `bool`. `Option<ItemId>`, `f32` and an app enum
  are the same mechanism.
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

- [ ] 🧭 **An override writes the instance's axis, and only a declared one** — `@name={value}` is the
  override spelling, and it is legal exactly when the tag declares `name`: `<Comp @open={true} />` with
  `#[axe] open: bool` sets that instance's `open`, and `<Comp @bogus={true} />` is refused by name. What
  changes is not the spelling but the write. Today it seeds the caller's own condition map
  (`scan.exposed_values`), so `if @open` on that tag reads the literal while the component, its body's
  arms and the devtools readout all still see the real state. The override becomes a writer of the same
  axis state the router writes (`Axes::set`), so every reader sees one value.
  - Why: an override the caller's arms see and the component does not is a lie in the one place a
    diagnostic looks — and it is also why `@bogus={true}` compiles today: the assignment claims the name,
    which is what suppresses the `declares` assertion the condition would otherwise hit.
  - Where: `engine/generic.rs` (`exposed_name` branch of the builder loop, `scan.exposed_values`,
    `axis_seeded_exposed`), `engine/component_arms.rs` (`cond_exposed`), `dsl/axis.rs:121`
    (`Axes::set`, `get`).
  - Gate: `<Comp @open={true} />` makes the component body's own `if @open` true and the devtools readout
    report `open = true (overridden)`; `<Comp @bogus={true} />` is a compile error naming the
    declaration; `Axes::set` is the single writer for all four acts.

  ```rust
  // today — the literal is seeded into the caller's conditions and reaches nothing else
  <Comp @open={true} if @open { fill="red" } />   // the arm fires, the component is untouched
  <Comp @bogus={true} if @bogus { fill="red" } /> // compiles: nothing declares `bogus`
  // after — same spelling, one write, and the declaration is the gate
  <Comp @open={true} if @open { fill="red" } />   // ✓ Comp declares `#[axe] open: bool`
  <Comp @bogus={true} if @bogus { fill="red" } /> // ✗ `Comp` does not declare `bogus`
  <g @open={true} />                              // ✗ `<g>` declares hovered/pressed/focused/…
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
