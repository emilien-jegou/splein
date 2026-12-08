# axe.md — an axis is a component's reactive output

The first draft of this file opened with "an axis is a bit on a small shared mask". That sentence is a
storage description, and every decision after it inherited the constraint: a closed vocabulary, a
capacity limit, a handle the parent had to hand down, a per-axis publish that existed to work around a
mask, and a rejection of the child-to-parent channel that axes exist to provide. This version inverts
it.

**An axis is a named, typed, reactive projection of a component's local state, exposed as part of its
public interface.**

Storage plays no part in it. The five engine-owned interaction states are five sources like any other,
and whether the input router keeps five bools or one bitfield is a detail of one module — not a shape
the DSL, the vocabulary or the invalidation model is built around.

Nothing in this file is implemented. The owner is reviewing the design; §13 is the plan and §14 is the
list of calls still owed.

## 1. The four directions

Axes are the counterpart to props, and the table is the whole of the design:

| concept | direction | purpose | spelling |
| --- | --- | --- | --- |
| **prop** | parent → child | configure the component | `w={x}`, `label="hi"` |
| **axis** | child → parent | observe the component's state | `if @open { … }`, `w={@progress * 300.0}` |
| **event** | child → parent | notify of an occurrence | `on:click={…}` |
| **signal** | internal | the state source a component keeps | `use_signal(false)` |

Five rules follow, and they are what the rest of this file applies:

- **A prop is a reactive input to a component.**
- **An axis is a reactive output from a component.**
- **A signal is a reactive state source.** An axis does not own state; it projects state that already
  exists — the input router's `hovered`, a body's `is_open`, a `computed`'s `empty`, a state machine's
  `status`.
- **A conditional is a composition of reactive values**, not a second prop system.
- **There is no mask.** Five bools are five bools. Storing them together saves nothing observable and
  buys a limit, a closed vocabulary and a shared-handle model that the DSL cannot use.

The three consequences worth stating up front, because the previous draft spent its length on them:

- **the vocabulary is open.** `open`, `checked`, `dragging`, `invalid`, `empty`, `loading` are component
  authors' names, not engine names. There is no list for the engine to maintain and no capacity to
  widen.
- **there is no handle to pass down.** A parent does not give a child a place to write. The child owns
  its state and publishes a projection; the caller reads it.
- **an axis is typed.** `bool` is the common case, not the type. `@progress >= 0.8` and `@status ==
  Failed` are the same mechanism.

## 2. What changed from the previous draft

| previous draft | this draft |
| --- | --- |
| an axis is a bit in a mask | an axis is a reactive value, `Axis<T>` |
| closed engine vocabulary (5 names) | open, component-defined interface |
| boolean axes | arbitrarily typed axes |
| `Momentary` / `Toggle` / `Selection` in the core | gone from the abstraction; the router and the owner simply write different sources |
| the parent provides the mask | the child owns the state and exposes it |
| `@=axes` transfers ownership of a mask | `@=axes` forwards an interface |
| conditions are polled closures, a write marks the owner node dirty | conditions are reactive dependencies; a read registers in the domain it would change |
| `ExposedAttribute` deleted | replaced with typed exposure (`AxisSlot<T>`) |
| widen the mask to `u16`, keep it packed | no mask exists; every axis is a source, so there is no capacity to widen and nothing to pack |
| `axes=axes` replaced by a whole-mask splat | selective, wholesale and composed forwarding all work, because a projection is not a bit |

The one item the previous draft got right and this one keeps: **a prop is a binding, and braces are the
getter** (§6.1, §6.6). Axes are one more source a binding can read; they do not need a system of their
own.

## 3. Three operations: declare, expose, consume

### 3.1 Declare — the component's public interface

`#[axe]` arguments are kept, and their type now carries meaning:

```rust
#[component]
fn Dropdown(
    #[axe] open: bool,
    #[axe] selected: Option<ItemId>,
    #[axe] count: usize,
    items: Prop<Vec<Item>>,
) -> impl IntoElement { … }
```

The declaration says three things, and nothing else:

- the component exposes `open`, `selected`, `count` to its callers;
- their types, so `if @open` typechecks as a condition and `if @selected == Some(id)` as a comparison;
- that a caller may not pass them as props. `#[axe]` is still "an argument that is not an argument" —
  but now it is one because the *interface* is the point, not because a bit index needed a name.

What it no longer says: no bit index, no order, no kind, no capacity, and no statement about where the
value comes from. `hovered` from the router, `open` from a signal, `empty` from a `computed`, `status`
from a machine — identical from the caller's side.

### 3.2 Expose — the body binds its state to the slot

A component with internal state projects it:

```rust
#[component]
fn Dropdown(#[axe] open: bool, items: Prop<Vec<Item>>) -> impl IntoElement {
    let is_open = use_signal(false);

    expose!(open = is_open);          // the interface's `open` IS `is_open`

    view! {
        <col>
            <Button on:click={move |_| is_open.toggle()}>"Toggle"</Button>
            if is_open.get() { <ItemList items={items} /> }
        </col>
    }
}
```

`expose!` is a body macro over the declaration; the same thing spelled as a method is
`axes.open.bind(is_open)`. Two properties matter:

- **it exposes an existing source.** The previous draft's `#[axe] open: bool` in combination with a
  local `is_open` produced two booleans that an author had to keep in sync, and in the tree today
  nothing keeps them in sync at all. Here there is one value.
- **the projection may be an expression.** `expose!(empty = move || query.get().is_empty())` is a
  `computed`-shaped source; `expose!(count = move || items.get().len())` is a derived one. The macro
  takes anything that converts into a `Prop<T>` — the same trait a prop takes, for the same reason.

An element's own exposure is the same operation against a native source:

```rust
// inside GroupElement's build: the five engine states, projected onto the same kind of slot
axes.hovered.bind(router.hovered(self.id));
axes.focused.bind(focus.focused(self.id));
```

### 3.3 Consume — the caller reads without declaring anything

```rust
<Dropdown
    items={items}
    if @open { fill="white" outline="2 blue" } else { fill="blue" }
/>
```

No signal created at the call site, no callback, no state to synchronise, no mask to pass. The caller
names the child's interface and the engine wires the rest.

### 3.4 What the generated interface is

For the declaration in §3.1, the macro generates the interface beside the component:

```rust
// generated — never written by an author, named here so the rest of the file can refer to it
pub struct DropdownAxes {
    pub open: AxisSlot<bool>,
    pub selected: AxisSlot<Option<ItemId>>,
    pub count: AxisSlot<usize>,
}

impl DropdownAxes {
    pub fn new() -> Self { /* three unbound slots */ }
    pub fn open(&self) -> Axis<bool> { self.open.reader() }   // the read-only handle a caller holds
}
```

`#[axe(extend)] axes: GroupAxes` (§5.2) is the interface of a *native group element*, which is why the
type stays a named, statically known struct: an untyped bag of names makes the caller's `if @open`
uncheckable.

### 3.5 The initialization problem, and why a slot exists

The caller constructs a component's props **before** the body runs, so before any local state exists:

```rust
<Dropdown if @open { fill="white" } />     // the caller builds this prop first
```

The caller's conditional therefore cannot read a value — it can only capture *where the value will be*.
That is the slot: a stable indirection created by `DropdownAxes::new()`, handed to the caller's prop
closures and to the body, and bound by the body when it derives its state. `AxisSlot<T>::bind` is the
single write, `AxisSlot<T>::reader` is what a caller captures.

§7 has the ordering rules that fall out of this, and they are the part of this design that must be
prototyped before the syntax is fixed.

## 4. Typed axes

### 4.1 Comparisons

```rust
<Download
    if @progress >= 0.8 { fill="green" }
    if @status == DownloadStatus::Failed { fill="red" }
/>

<Input
    if @focused && !@valid { outline="2 red" }
    if @length > 100 { fill="#ffdddd" }
/>
```

An `Axis<T>` compares where `T` does: `@name == expr` lowers to a comparison against `IntoPropValue<T>`,
so a literal, a `const` and a signal are all legal on the right, and the operands decide whether it
typechecks. `@progress` is `f32`, so `@progress >= 0.8` needs a float literal, not a string.

### 4.2 `@name` is a reactive expression, not a conditional feature

```rust
<ProgressBar
    w={@progress * 300.0}
    opacity={if @complete { 0.5 } else { 1.0 }}
/>
```

In value position `@progress` is an `Axis<f32>` read inside a `Prop::Dynamic` closure, so the binding
subscribes where it is evaluated. This removes the "conditional attribute" special case entirely: there
is no `CONDITIONAL` schema flag and no `_when` setter family, because a conditional is a `Prop`
composed from a condition.

### 4.3 Inside child segments

`@name` also reads in a child position, which is what makes a component able to configure its own
children from its own state without a second prop:

```rust
<col if @empty { gap=0 } if @empty { <text>"nothing to show"</text> } />
```

The condition is a reactive value like any other; the child segment is the one place it must be a
branch rather than a value, because a branch chooses a tree.

### 4.4 Where the value comes from

| axis | type | source | exposed by |
| --- | --- | --- | --- |
| `@hovered` | `bool` | the input router's hit test | a group element |
| `@focused` | `bool` | the focus controller | a focus scope |
| `@open` | `bool` | `use_signal(false)` in the body | the component |
| `@progress` | `f32` | a task's `AsyncValue` | the component |
| `@empty` | `bool` | a `computed` over the rows | the component |
| `@status` | `Status` | a state machine | the component |
| `@selected` | `Option<Id>` | local selection | the component |
| `@count` | `usize` | derived collection state | the component |

The caller cannot tell the rows apart, which is the test this design has to pass.

## 5. Forwarding

Forwarding is "this element publishes an axis whose source is another interface's axis". It is not a
transfer of ownership, and it is one concept in three shapes.

### 5.1 Selective

```rust
#[component]
fn Button(#[axe] hovered: bool, #[axe] pressed: bool, label: Prop<String>) -> impl IntoElement {
    view! {
        <g @hovered={hovered} @pressed={pressed}
           if @hovered { fill="#2a2a31" }
           if @pressed { fill="#3a3a44" }>
            {label}
        </g>
    }
}
```

`hovered` and `pressed` are `Axis<bool>` handles (the interface's readers), not `bool` values, so
`@hovered={hovered}` is a forward: the box's `hovered` slot gets its source. The component chooses which
of its states come from which of its own elements, which is the composed case in §5.3.

### 5.2 Wholesale

```rust
#[component]
fn FancyButton(#[axe(extend)] axes: GroupAxes, label: Prop<String>) -> impl IntoElement {
    view! { <g @=axes> {label} </g> }
}
```

`@=axes` forwards every slot of the group's interface to this box. It keeps a named `GroupAxes` rather
than an anonymous `Axes` mask for one reason: a component has to expose a statically known set of names
and types, or the caller's `if @open` cannot be checked at the call site.

### 5.3 Composed

The case the mask model could not express: one interface, several sources, several elements.

```rust
#[component]
fn SearchBox(
    #[axe] focused: bool,
    #[axe] hovered: bool,
    #[axe] empty: bool,
) -> impl IntoElement {
    let query = use_signal(String::new);

    expose!(empty = move || query.get().is_empty());

    view! {
        <row @hovered={hovered}>
            <Input @focused={focused} value={query} />
            <Button>"Search"</Button>
        </row>
    }
}
```

`focused` comes from the `Input`, `hovered` from the `row`, `empty` from a computed over the signal.
Three sources, one public interface, no node owning a mask.

### 5.4 What forwarding is not

- **not an override.** `@hovered={true}` substitutes the value a condition reads; it does not declare
  where the axis comes from. §9 separates the four operations.
- **not a transfer of ownership.** A forwarded axis has one source; two elements cannot forward the
  same slot, because a slot has one binding (§7.2).
- **not required.** An element with no `@name` binding still exposes its own native axes to whoever
  reads them.

## 6. The Rust shape

### 6.1 `Prop<T>` — a reactive input

```rust
pub enum Prop<T> {
    Static(T),
    Dynamic(Rc<dyn Fn() -> T>),
}

impl<T: Clone + 'static> Prop<T> {
    pub fn get(&self) -> T;                                    // evaluate, registering the read
    pub fn peek(&self) -> T;                                   // evaluate without registering
    pub fn when(self, condition: impl Fn() -> bool + 'static, then: impl IntoProp<T>) -> Self;
}
```

`when` is the whole of the conditional system: this value while the condition holds, the previous one
otherwise. It is what `if @x { p=v }` lowers to, and what `PropsWhen` and the 43 `*_when` setters become.

### 6.2 `Axis<T>` — a read-only reactive handle

```rust
pub struct Axis<T> { /* a deferred source */ }

impl<T: Clone + 'static> Axis<T> {
    pub fn get(&self) -> T;      // read, registering a dependency on the source
    pub fn peek(&self) -> T;     // read without registering
}
```

Read-only on purpose: a caller observes, and only the owner writes. There is no `set` on the public
axis, which is the property that makes "an axis cannot be mutated by its consumer" checkable rather than
a convention.

### 6.3 `AxisSlot<T>` — the deferred connection

```rust
pub struct AxisSlot<T> { /* stable indirection, one source */ }

impl<T: Clone + 'static> AxisSlot<T> {
    /// Attach or replace the source. Called by the owner — the body, or the element's build.
    pub fn bind(&self, source: impl IntoProp<T>);
    /// The handle a caller captures. Valid before `bind`, readable after it.
    pub fn reader(&self) -> Axis<T>;
}
```

The slot exists because of the ordering in §3.5, and its type is what lets the generated interface be a
plain struct with no allocation scheme of its own.

### 6.4 Lowering, end to end

```rust
<Dropdown items={rows}
          if @open { fill="white" } else { fill="blue" } />
```

```rust
// what the macro emits, conceptually
let axes = DropdownAxes::new();                       // the interface, unbound
let open = axes.open.reader();                        // the caller's handle

let fill = Prop::Dynamic(Rc::new(move || {
    if open.get() { Paint::solid(Color::WHITE) } else { Paint::solid(Color::BLUE) }
}));

Dropdown::build(DropdownProps { items, fill }, axes)   // the interface is passed in, empty
```

```rust
// inside the body: the owner binds the source it already has
let is_open = use_signal(false);
axes.open.bind(is_open);
```

A handle is still passed into the component, as the previous draft insisted — but it is a **deferred
connection to child-owned state**, not parent-owned storage, and the direction of the data is the
opposite one. That is the difference between the two designs in one line.

### 6.5 Why `into_prop` and not a second trait

`Prop<T>`, a signal, an `Axis<T>` and a plain value all convert through the one `IntoProp<T>` slot
trait, which is `clunky.md`'s first item. An axis is therefore not a special case anywhere a prop is
accepted: `w={@progress * 300.0}` works because the expression produces a `Prop<Sizing>` like any other.

### 6.6 Required, optional and conditional — decided once

The previous draft described this three ways. One rule:

- **a required prop is never conditional.** `<Comp if @x { required=1 } />` is a compile error: a
  required prop has no absent state, so a value that may not exist cannot produce it. The error names
  the prop and suggests either a default or `Option`.
- **an optional prop is bound to a composed value.** `if @x { p=v }` on an `Option<T>` prop yields
  `Some(binding)` where the binding is `Prop::Dynamic`, not `None`, and not a bag applied later. The
  value is `None` only when the author says so.
- **a conditional on a tag with no such prop is a compile error**, as today.

## 7. Lifecycle and initialization

### 7.1 Identity, and what a rebuild is

Component bodies are `FnOnce` run once per run of their caller; hook slots are keyed by instance
identity (`file!()::Name` plus a keyed position), so `use_signal` returns the same signal across
rebuilds. **A rebuild is not a state reset.** It re-runs the body's `use_*` heads, re-derives the
element subtree, and reconciles it.

Axis slots follow the same identity: a slot created on the first build is the same slot on the
hundredth, so a caller's captured `Axis<T>` never goes stale across a rebuild of the component.

### 7.2 An unbound axis never reads `false`

The failure the previous draft could not express: a condition that reads a mask reads zero, which is
indistinguishable from "the state is off". For a typed axis that is worse — `0` is a legal `usize`.

So a slot has three states and the third is an error:

| state | read behaviour |
| --- | --- |
| declared with an initial value | reads that value until bound |
| declared without one, bound before first read | reads the source |
| declared without one, read before `bind` | **initialization error**, naming component, axis and the element that read it |

An author gets the first state by writing `#[axe] open: bool = false`, and the macro requires one of the
two for every declared axis.

### 7.3 Ordering

The parent's prop closure may be polled before the child's body binds. Three rules, and they are what
must be prototyped:

- a `Prop::Dynamic` that reads an unbound axis must not be evaluated during the caller's build — the
  build only stores the closure;
- the first evaluation happens after the child's first build, when the source exists;
- a conditional that would change a **layout** input is evaluated once at first build with the initial
  value, then reacts.

## 8. Invalidation

### 8.1 Why the node-dirty model cannot carry composition

The tree today writes a bit and marks the owning node `PAINT` (`write_axis_bit`). That is coherent only
while the write and the read are the same node. Composition breaks that immediately:

```rust
#[component]
fn Card(#[axe] hovered: bool, fill: Prop<Color>) -> impl IntoElement {
    view! {
        <col @hovered={hovered}>
            <g fill={fill} />
            <text fill={fill}>"Content"</text>
        </col>
    }
}
```

```rust
<Card if @hovered { fill="white" } else { fill="blue" } />
```

The state originates on the `col`; the bindings that depend on it are on its descendants, and the caller's
prop closure is on the parent. Marking the `col` dirty says nothing about either.

**The domain follows the reader, not the writer.** That is the sentence the previous draft got backwards
when it proposed "a write dirties what a read would change" and then implemented it as a query over the
writer's node.

### 8.2 Reads register, in the domain they would change

A read of an axis (in a prop closure, a conditional, a computed) registers a dependency on the source,
tagged with the domain the *reading binding* would invalidate: paint, measure, text, or the tree.

```rust
// a paint binding: a hover never relayouts
if @hovered { fill="#18181b" }        // registers in `PAINT`
// a measure binding: a hover relayouts, which is what the author asked for
if @open { h=240 }                    // registers in `MEASURE`
```

A write notifies the dependencies of that source. A hover that only feeds paint bindings dirties paint;
the same hover feeding a measure binding dirties measure, because the binding said so, not because the
router guessed.

### 8.3 One subscriber per node per domain

Not one observer per conditional: a node holds one subscription per domain, and every axis read from that
node's bindings in that domain joins it. The §8.1 `Card` costs two nodes × one domain each, not one
allocation per condition, which is the compromise between fine-grained reactivity and allocation
overhead.

### 8.4 Storage is not a design layer

An earlier draft kept the five engine states in a `Cell<u8>` and treated that as an optimization worth
protecting. It is not: five bools in a struct cost 5 bytes, and packing them into one bitfield saves
four and changes nothing observable. What the mask did buy was a *shape* — one shared handle, one bit
index, a closed vocabulary, a capacity limit — and every one of those leaks into the DSL. So the design
does not have one.

The five states are sources:

```rust
// the group element's own projection — one source per state, nothing shared
axes.hovered.bind(router.hovered(self.id));
axes.focused.bind(focus.focused(self.id));
```

How `router.hovered` stores the flag is the router's business, and if it happens to be a bitfield set
in response to pointer moves that is a local detail in one module, not an architectural choice the rest
of the tree is built around.

### 8.5 What must be measured

One question, not the one the previous draft asked: **what does dependency registration cost**, per node
per domain, against today's polled closures? Measure it before step 3 lands:

- a hover over a subtree with 200 paint bindings and no measure binding;
- the same subtree with 20 measure bindings;
- allocations per node per domain.

If registration is prohibitive, the answer is a cheaper subscriber, not a mask — the DSL cannot tell the
difference either way, which is the point of separating the interface from the source.

## 9. Four operations, four spellings

`@name={…}` currently means all of these at once, which is why it is ambiguous in the tree:

| operation | meaning | spelling |
| --- | --- | --- |
| **expose** | the owner publishes its own state | `expose!(open = is_open)` in a body |
| **forward** | an element publishes another interface's axis | `@hovered={hovered}` |
| **override** | force a value for a test, a story, a snapshot | `override @hovered={true}` |
| **mutate** | change the underlying state | the owner's own signal; never a public setter |

An override substitutes what a condition reads; it does not change operational state:

```rust
// the storybook renders the focused look; it does not take keyboard focus
<Field override @focused={true} />

// and the two are visibly different in the code that reads them
<Field if @focused { outline="2 blue" } />       // forced: true
```

This is the direct answer to the previous draft's §2c: `@hovered={true}` was called "an override" while
also being the forwarding spelling, and those are two operations.

## 10. Axes across children

### 10.1 Every instance has its own interface

Because the interface is instance state (`DropdownAxes::new()` per instance), the "one mask, one node"
limitation disappears at the implementation level. Two `Input`s have two `focused` axes; nothing
aliases.

### 10.2 Reaching an instance from outside its header

What is missing is a *name* for an instance:

```rust
<col>
    <Input ref={username} />
    <Input ref={password} />
    <Button disabled={!username.valid || !password.valid}>"Submit"</Button>
</col>
```

`ref={…}` binds the instance's interface to a binding the enclosing body can read, which is the same
`ElementRef` mechanism geometry already uses.

### 10.3 The `@name.axis` namespace

The alternative spelling, for a body that would rather not hold handles:

```rust
<Button if !@username.valid || !@password.valid { disabled } />
```

Either way the requirement is one rule: an instance's interface is addressable, and there is no global
registry of named state. Both are step 6 and neither is a prerequisite for the original feature.

## 11. Cycles

Axes are the only feature that lets a component's output feed its own input, so the design has to state
what happens.

### 11.1 Direct

```rust
<Comp if @disabled { disabled={false} } else { disabled={true} } />
```

`@disabled` projects the state produced by the `disabled` prop: the value depends on itself. This is
detectable at build — the source of a slot and a binding of the same slot in the same build — and it
must be a diagnostic, not a hang.

### 11.2 Mediated by layout or input

```rust
<g w=200 if @hovered { w=50 } />
```

If the pointer sits over the part that disappears when the box shrinks, the box oscillates. This one is
not statically detectable and must not become an unbounded update loop: the policy is a bounded
stabilisation pass per frame with a diagnostic naming the axis, and the frame reports the round count so
a devtools panel can show it.

### 11.3 What the engine owes

- a direct cycle is a build-time error where the binding can see the projection;
- a mediated cycle terminates within a bounded number of passes per frame;
- neither is silent.

The current tree has the same exposure and no story for either, so this is new work rather than a
regression, but it becomes load-bearing as soon as an axis can drive an arbitrary prop.

## 12. What the tree does today

The evidence from the first draft is kept, compressed, because it is the argument for replacing the
mechanism rather than patching it. All of this is verified in the source, not inferred from the docs.

| # | finding | what it breaks |
| --- | --- | --- |
| A | a bit index is declaration order, while a node's bits always come from `GroupElement::AXES` | a component declaring a subset reads another axis's bit |
| B | `@name=` pushes an `ExposedAttribute` that nothing reads (`read::<T>()` has no caller) | the child→parent channel is written and dead |
| C | a conditional prop on a component tag becomes a `PropsWhen` bag applied to the body's box, never to the props struct | required panics before its condition; optional silently `None` |
| D | one mask, one node: `axes=` on two siblings aliases their bits | a parent cannot watch two children |
| E | `#[axe]` is an argument stripped from the signature that can never be passed | a `bool` that must be typed and cannot be used |
| F | four identifiers for one idea (`#[axe]`, `AXES`, `axes`, `axes=`, `with_axes`) | the spelling is unlearnable |
| G | a diagnostic names `#[component(axes(...))]`, removed | the error sends the reader to a dead spelling |
| H | the vocabulary is closed at five names and the mask at eight bits | an app's `open` cannot join |
| I | `write_axis_bit` marks `PAINT`, and `apply_external_paint_bindings` only calls `update_paint` | `if @hovered { w=320 }` compiles and never moves the box |
| J | capacity assertion at eight bits | a limit that exists only because of the storage, and disappears with it |

The three contradictions the previous draft carried, resolved here:

- **required + conditional** was both an error and a legal assignment → §6.6, error.
- **rebuild** was said to preserve hook slots and to reset them → §7.1, preserved.
- **direct mask writes** were proposed for apps and prohibited by the devtools note → §9, apps never
  write an axis; the owner writes its source, and an override is the test door.

The two findings that no amount of DSL work fixes, and which is why §8 exists: **I** (a write picks the
domain for the reader) and **B** (the channel is the feature, and it is dead).

## 13. The plan

Ordered by dependency, not by size. Each step names what it closes, what it touches, and the "done when"
a reviewer can check in a view.

### 13.1 Step 1 — reactive props

`Prop<T>` with `get`/`peek`/`when`; braces as the getter; conditionals as composed `Prop`s; the one
`IntoProp<T>` slot from `clunky.md`; dependency-based invalidation behind it. `PropsWhen` and the
`*_when` family are deleted.

```rust
// before
w(320.0)     w_when(|| hovered, 320.0)     prop_when::<W>(|| hovered, 320.0)
// after
<g w={Prop::from(100.0).when(|| hovered, 320.0)} />
<g if @hovered { w=320 } />                   // the same expression, from the macro
```

**Done when** `<Comp label={format!("{}", count)} />` is live without rebuilding the component, and
`grep PropsWhen` finds nothing.

### 13.2 Step 2 — typed axis interfaces

`Axis<T>`, `AxisSlot<T>`, the generated `<Component>Axes` struct, `expose!`, initial values, the unbound
error, slot identity across rebuilds.

**Done when** a component exposes a signal as `@open`, a caller configures a prop from it, and reading
it before the body binds is a named error rather than `false`.

### 13.3 Step 3 — native interaction state through the same interface

`hovered`, `pressed`, `focused`, `disabled`, `selected` become slots on the group's interface, backed by
packed storage. `GroupAxes` is the generated interface of a group element, and `#[axe(extend)] axes:
GroupAxes` + `@=axes` forward it.

**Done when** `if @hovered { w=320 }` relayouts, and `if @hovered { fill=… }` does not.

### 13.4 Step 4 — one lowering for `@name`

`@name` becomes a typed reactive expression in both positions (condition arms and value positions);
exposure, forwarding and override are separated (§9); the `CONDITIONAL` flag and the per-prop schema
die.

**Done when** `w={@progress * 300.0}`, `if @status == Failed { … }` and `<Field override @focused={true}>`
all lower, and a `#[axe]` name is checked at the call site.

### 13.5 Step 5 — composition

`expose!` from a signal, from a `computed`, and from another interface (forwarding); composed components
like §5.3; the ownership rules a slot needs when a body forwards what it does not own.

**Done when** the `SearchBox` of §5.3 works with three sources and one interface.

### 13.6 Step 6 — consumption outside the header

`ref={…}` and `@name.axis`, devtools inspection of an interface (names, types, sources, current values),
and the cycle diagnostics of §11.

**Done when** a parent's `Button` is configured from two children's axes without a signal of its own.

## 14. Open decisions

| # | decision | default if nobody answers |
| --- | --- | --- |
| 1 | declaration name: keep `#[axe]` or rename to `#[axis]` | keep `#[axe]` — one rename is not worth the churn, and the doc says "axis" |
| 2 | initial value: `#[axe] open: bool = false`, or a required `initial=` argument | the `= value` form |
| 3 | `expose!` macro or `axes.open.bind(…)` method only | both; the macro is sugar over the method |
| 4 | override spelling: `override @name={…}`, or `<Comp @name={…} override>` | the prefix keyword, as in §9 |
| 5 | wholesale forwarding type: `GroupAxes`, or the element's own generated interface | `GroupAxes` for the group elements, generated per component otherwise |
| 6 | per-instance access: `ref={…}` first, or `@name.axis` | `ref=` first — it reuses `ElementRef` |
| 7 | mediated cycle policy: bounded passes with a diagnostic, or refuse the write | bounded passes, reported by the frame |

## 15. The rule

**A prop is a reactive input, an axis is a reactive output, a signal is a state source, a conditional is
a composition of reactive values — and there is no mask.**

The test this design has to pass, and the whole reason it replaces the previous draft:

```rust
<Button   if @hovered { fill="white" } if @pressed { transform="scale 0.95" } />   // engine state
<Dropdown if @open { outline="2 blue" } />                                        // component state
<ItemList if @empty { opacity=0.5 } />                                            // derived state
<Download if @progress > 0.8 { fill="green" } />                                  // typed state
<SearchBox if @focused && !@empty { outline="2 green" } />                        // composed state
```

Five call sites, five different sources, one mechanism, and none of them knows whether what it reads is
a bit, a signal, a computed value or a forwarded interface.
