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
- **Four operations, four spellings:** expose (the owner publishes), forward (an element republishes an
  axis), override (a value substituted for a test), mutate (the owner's own signal — never a public setter).
- **An unbound axis is an error, never `false`.** A mask's zero is indistinguishable from "off", and for a
  typed axis `0` is a legal `usize`.
- **A rename is not worth a churn:** the declaration stays `#[axe]`; the doc says "axis".

## p1 — an app author meets it now

- [ ] 🐛 **A write reaches the domains its readers registered** — `write_axis_bit` marks `PAINT` only
  (`input/router.rs:1323`) and `apply_external_paint_bindings` skips any subscriber without `PAINT|SCROLL`
  (`runtime/scheduler.rs:477`), so `if @hovered { w=320 }` compiles and the box never moves.
  - Why: the flagship bug of the whole feature, and the reason the mask cannot be patched forward: the
    writer picks the domain for the reader. Fixing it is not "also mark `MEASURE`" — it is notifying the
    node's registered subscribers and letting each binding's own flags decide, which is the shape every
    later item needs anyway.
  - Where: `input/router.rs` (`write_axis_bit`), `tree/router.rs` (`bind`, the sub→flags table),
    `runtime/scheduler.rs` (`apply_node_binding`, `apply_external_paint_bindings`).
  - Gate: a probe where `if @hovered { w=320 }` changes the resolved rect, and `if @hovered { fill=… }`
    still costs no relayout (the existing paint probe stays green).

  ```rust
  // before — compiles, and the frame is identical at every hover
  <g w=320 if @hovered { w=400 } />
  // after — same spelling; the box moves, and a paint-only condition still does not relayout
  <g w=320 if @hovered { w=400 } />
  ```

- [ ] 🐛 **A component tests the node's bits, not its own list** — the component path emits
  `bit(<Comp as HasAxes>::AXES, name)` (`component_arms.rs:139`) while the node's bits are indexed from
  `GroupElement::AXES` (`generic.rs:817`), so a component declaring a subset reads another axis's bit.
  - Why: a component that declares only `pressed` reacts to `hovered`; the condition typechecks, the
    assertion passes, and the frame is wrong with no message anywhere.
  - Where: `riode-elements/macros/src/engine/component_arms.rs` (the read and the `const` assertion).
  - Gate: a component declaring `pressed` alone does not react to a hover (probe: hover the box, assert
    the condition did not fire).

  ```rust
  // before — `pressed` reads bit 0, which is `hovered`
  #[component] fn Scrub(#[axe] pressed: bool) -> impl IntoElement { … }
  // after — same declaration; the bit is the one the node declared
  #[component] fn Scrub(#[axe] pressed: bool) -> impl IntoElement { … }
  ```

- [ ] 🐛 **`@name` on a component tag is refused instead of dropped** — `ast.rs:219` skips every `@`
  attribute, so `<Comp @open={o} if @open { … } />` compiles and silently means nothing.
  - Why: the spelling reads as the child→parent channel, which is the whole feature; a silent no-op is the
    worst possible answer while the door does not exist.
  - Where: `riode-elements/macros/src/engine/ast.rs` (component attribute loop).
  - Gate: the tag is a compile error naming that a component's axes are not bindable yet, and the error
    goes away with the interface item in p2.

  ```rust
  // before — accepted, no effect, no diagnostic
  <Dropdown @open={true} if @open { outline="2 blue" } />
  // after — refused, naming the door that will replace it
  <Dropdown @open={true} />   // view!: a component's axes are read, not bound
  ```

- [ ] 🐛 **An `@` name takes kebab, like every other attribute** — group and text validate with
  `is_prop_name` (snake only, `generic.rs:133`), so `@my-flag` is refused; the component path validates
  nothing (`ast.rs:150`). Kebab is the attribute spelling everywhere else (`attribute_key`, `plain_method`).
  - Why: one namespace refusing the spelling the rest of the tag accepts is the kind of thing that makes an
    author stop guessing and read the macro.
  - Where: `engine/generic.rs` (`is_prop_name`, `@` name check), `engine/ast.rs` (component path).
  - Gate: `@my-flag={v}` and `@my_flag={v}` are the same name on every tag, and a bad name is one message.

  ```rust
  // before — ✗ "exposed attribute names must be snake_case identifiers after `@`"
  <g @my-flag={on} if @my-flag { fill="#333" } />
  // after
  <g @my-flag={on} if @my-flag { fill="#333" } />
  ```

- [ ] 🐛 **A diagnostic names a spelling that exists** — `component_arms.rs:154` says "declare it with
  `#[component(axes(...))]`", and `tests/component_axes_probe.rs`'s header teaches the same removed form.
  - Why: the message sends the reader to a spelling that cannot compile, in a file whose job is to teach.
  - Where: `engine/component_arms.rs`, `riode-elements/tests/component_axes_probe.rs`.
  - Gate: the message names `#[axe]` arguments, and the probe header matches the tree.

  ```text
  // before — a spelling that was removed, in a message and in a test's header doc
  view!: this component does not declare `@pressed` — declare it with #[component(axes(...))]
  // after — the declaration the tree accepts
  view!: this component does not declare `@pressed` — declare it as an argument, `#[axe] pressed: bool`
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
  (`ast.rs:246`) and passed positionally into the body beside `props_when` (`props.rs:1181`), so a body can
  neither expose anything nor be read. New: `<Comp>Axes` with one `AxisSlot<T>` per declared axis, an
  `Axis<T>` reader for the caller, and `expose!(open = is_open)` in the body.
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

- [PENDING] 🧭 **An unbound axis is an error, never `false`** — a declared axis with no source reads a
  named initialization error, not a default. The spelling of the initial value is the owner's call.
  - Why: a mask's zero is indistinguishable from "off"; for `@count: usize` zero is a legal count, and a
    caller reading it gets a plausible lie.
  - Where: `component_axes.rs` (parse), `dsl/axis.rs` (`AxisSlot::bind`, `Axis::get`).
  - Gate: reading before `bind` is one error naming component, axis and the element that read it.
  - Needs: choose `#[axe] open: bool = false` (the default value is part of the declaration and is visible
    in the signature) versus `#[axe(initial = false)] open: bool` (keeps the type the only thing after the
    name, costs a second attribute form). Either way a declared axis without one is a compile error.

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

- [ ] 🧭 **Forwarding is forwarding** — `@hovered={hovered}` republishes one axis on an inner element;
  `@=axes` forwards a whole interface (`#[axe(extend)] axes: GroupAxes`); a body can compose several
  sources into one interface.
  - Why: `axes=axes` is the same handle as the parameter, so the line says nothing and a body that forgets
    it loses every condition silently. A forward says which element publishes which state.
  - Where: `engine/generic.rs` (`@name=` lowering), `component_arms.rs`, `elements/group/mod.rs` (`axes`).
  - Gate: a `SearchBox` whose `focused` comes from an `Input`, `hovered` from a `row` and `empty` from a
    computed works, and `axes=handle` remains only for a hand-built element.

  ```rust
  // before — plumbing, one line, forgotten silently
  view! { <g axes=axes if @hovered { fill="#2a2a31" } … /> }
  // after — one argument and one splat, or one publish per axis
  view! { <g @=axes if @hovered { fill="#2a2a31" } … /> }
  view! { <g @hovered={hovered} @pressed={pressed} if @hovered { … } /> }
  ```

- [PENDING] 🧭 **`override` is its own door** — today `@name={true}` is one spelling for a header-local
  override, a forward and a dead publish. The override substitutes what a condition reads and leaves
  operational state alone.
  - Why: forcing `@focused` in a storybook must not claim the component has keyboard focus; conflating the
    two makes both untestable.
  - Where: `engine/generic.rs` (`axis_seeded_exposed`), `engine/ast.rs`, `engine/component_arms.rs`.
  - Gate: `<Field override @focused={true} />` renders the focused look while the focus controller reports
    the field unfocused.
  - Needs: choose the prefix keyword `override @focused={true}` (reads as a statement, one new token in the
    attribute position) versus a trailing marker `@focused={true} override` (no new leading token, harder to
    spot when scanning a tag).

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
Page work is queued in `documentation.md` when the two `[PENDING]` decisions land.
