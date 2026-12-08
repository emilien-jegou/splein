# axe.md — what an axis is, what it carries, and where the spelling fights itself

An axis is a **bit on a small shared mask** that three different parties write and one kind of
expression reads. Everything else in this file follows from that sentence: the mask is eight bits, it
lives behind one `Rc<Cell<u8>>` per handle, the parties disagree about whose bits they are, and the
read is a **polled closure**, not a subscription.

Written after a full pass over `dsl/axis.rs`, `input/router.rs`, `engine/generic.rs`,
`engine/component_arms.rs`, `engine/ast.rs`, `macros/component_axes.rs` and the element side. Every
claim below is quoted from the tree; the two I could not settle without compiling are marked
**probe**.

## 1. The vocabulary

```rust
// riode-core/src/dsl/axis.rs
pub enum AxisKind { Momentary, Toggle, Selection }

pub const HOVERED:  AxisSpec = AxisSpec { name: "hovered",  kind: Momentary };
pub const PRESSED:  AxisSpec = AxisSpec { name: "pressed",  kind: Momentary };
pub const FOCUSED:  AxisSpec = AxisSpec { name: "focused",  kind: Momentary };
pub const DISABLED: AxisSpec = AxisSpec { name: "disabled", kind: Toggle    };
pub const SELECTED: AxisSpec = AxisSpec { name: "selected", kind: Selection };

pub const AXIS_CAPACITY: usize = 8;
```

Five names, closed. `Momentary` is "true while the condition holds" and is written by the input
router; `Toggle` is "latched by its owner"; `Selection` is "one of a set the owner chooses". The kind
is read by the resolver and by tools — not by a view.

The mask itself:

```rust
pub struct AxisMask(u8);            // eight axes, one byte
pub struct Axes { mask: Rc<Cell<AxisMask>> }   // the handle; cloning shares the bits

impl Axes {
    pub fn has(&self, bit: u8) -> bool;      // what a condition reads
    pub fn set(&self, bit: u8);              // "called by the router and the focus controller"
    pub fn clear(&self, bit: u8);
    pub fn get(&self) -> AxisMask;           // for a tool that renders a variant switcher
}
```

`<g>`, `<col>` and `<row>` declare all five, in that order:

```rust
impl HasAxes for GroupElement {
    const AXES: &'static [AxisSpec] = &[HOVERED, PRESSED, FOCUSED, DISABLED, SELECTED];
}
```

**A bit index is the axis's position in the declaring type's `AXES` list.** That is the fact the
whole file turns on, and it is why §6.A is a bug.

## 2. The five doors

### a. Declare — the axes a tag may be tested for

A component declares with `#[axe]` arguments, and the arguments are then dropped from the signature so
they are neither props nor values:

```rust
#[component]
fn Button(
    #[axe] hovered: bool,
    #[axe] pressed: bool,
    label: String,
) -> impl IntoElement {
    // `hovered` and `pressed` are not in scope here, they are not props,
    // and the caller cannot pass them. Only their names and ORDER matter.
    view! { <g axes=axes if @hovered { fill="#2a2a31" } if @pressed { fill="#3a3a44" } … /> }
}
```

`component_axes::axes_tokens` emits `impl Button { pub const AXES: &[AxisSpec] }` plus `impl HasAxes
for Button`, both in *declaration order*, and the doc comment says so: "Declaration order is the bit
order; a duplicated name is a compile error." The engine vocabulary is the only legal source, so
`#[axe] open` is refused:

```
unknown axis `open`; the engine vocabulary is hovered, pressed, focused, disabled, selected
```

### b. Read — a condition in the header

```rust
<g if @hovered { fill="#18181b" } />
<g if @hovered == "hot" { fill="#f00" } />          // comparison against anything `IntoPropValue`
<g if @hovered { w=320 } if @pressed { w=300 } />    // several arms, later wins
<g if @hovered && @focused { outline="2 #0078d6" } />
```

The condition is lowered to a closure and handed to the *setter*, so it is re-read whenever the value
is: `w_when(move || __axes.has(bit(AXES, "hovered")), 320)`. Three consequences worth stating:

- it is **polled**, not subscribed — the router marks the node `PAINT` dirty when a bit flips, which is
  the whole invalidation story (`write_axis_bit`, "the invalidation the polled conditions rely on");
- a condition may only drive a prop the schema flags `CONDITIONAL`, so `if @hovered { w=320 }` compiles
  and `if @hovered { role="button" }` is refused with "this element target does not support the
  conditional assignment";
- on a component tag the same spelling is a *different mechanism* — see §6.C.

An undeclared name is caught at compile time by a `const` assertion built from the same list:

```
view!: this element does not declare `@open`
view!: this component does not declare `@pressed` — declare it with #[component(axes(...))]
```

That second message names a syntax that no longer exists. `parse_scope_arg` accepts only `name = …` and
`scope = …`; the declaration is `#[axe]` arguments. See §6.G.

### c. Bind a value over it — `@name={expr}`

This is the door the brief asked about, and it is the interesting one. `@name` **is** an override: the
expander collects every `@name=value` into a map, and a condition whose name is in that map uses the
supplied value instead of the mask read. Names that are *not* bound get seeded from the axes, with the
`declares` assertion.

```rust
// force a state, no pointer involved — a storybook, a snapshot test, a demo
<g @hovered={true} if @hovered { fill="#18181b" } />

// bind anything, test it by comparison — the name need not be an axis at all
<g @size={size} if @size == "lg" { gap=16 } if @size != "lg" { gap=8 } />

// on a component tag: the binding skips the axis machinery entirely,
// so the component does not even have to declare `hovered`
<Button @pressed={true} if @pressed { w=320 } />
```

The binding is *not* a parent-scope value, and it is *not* a publish. `if @name` inlines the caller's
own expression:

```rust
// what `if @size == "lg"` becomes
IntoPropValue::into_prop_value((size).clone()).evaluate() == "lg"
```

So `@name` is, exactly: **a header-local binding that a condition prefers over the element's declared
axis.** One rule, which the codebase never states.

It is also half-wired to a second, dead mechanism: `@name=value` additionally lowers to
`.expose("name", value)`, which pushes an `ExposedAttribute` — name, `Rc<dyn Fn() -> Box<dyn Any>>`, and
a typed `read::<T>()` — into `GroupDef.exposed_attributes`. **Nothing reads that vector.** The only two
uses of the field in the tree are the two `push`es, and `read::<T>()` has no caller. See §6.B.

### d. Share a handle

Two spellings that do the same thing at different layers:

```rust
// a group: hand this box a mask someone else holds
let hovered = Axes::new();
view! {
    <g axes={hovered.clone()} if @hovered { fill="#18181b" } />
    <other_thing axes={hovered} />
}

// a component tag: the tag's arms read the mask the component will use
<Button if @hovered { w=320 } />      // mints one, hands it to the builder, clones per arm
```

The component body is what makes the upward hop work: the body receives an implicit `axes: Axes`
parameter, hands it to its own box with `axes=axes`, and the router then writes into *that* handle when
the pointer enters the box. Body reads, box writes, one `Rc`.

### e. Write

```rust
// the input router — momentary axes only, on the node that holds the handle
pub(crate) fn write_axis_bit(arena, id, target /* Hovered | Pressed | Focused */, on: bool) -> bool {
    let Some(axes) = arena.get(id).state.input.axes.as_ref() else { return false };
    let bit = match target { Hovered => axes.hovered, Pressed => axes.pressed, Focused => axes.focused };
    if bit == AxisBits::UNDECLARED { return false; }
    if axes.handle.has(bit) == on { return false; }        // edge-triggered
    if on { axes.handle.set(bit) } else { axes.handle.clear(bit) }
    arena.mark_dirty(id, DirtyFlags::PAINT);               // and nothing else
    true
}
```

`disabled` and `selected` are never written by the router: they are `Toggle`/`Selection`, owned, so
they come from the element's own state. Anything else an app wants to flip it calls `Axes::set`
itself — the handle is in the prelude via `HasAxes`, `Axes` via `dsl::axis`.

The per-node indices come from the **element's** list, not the caller's:

```rust
// riode-elements/src/group/mod.rs, into_def
axes: {
    let mut bits = AxisBits::from_specs(<GroupElement as HasAxes>::AXES);  // 0..4, always
    if let Some(handle) = self.axes.take() { bits.handle = handle; }        // handle replaced, bits not
    Some(bits)
}
```

## 3. What flows where

```
              input router / focus controller
                        │  writes a bit into the handle on the node
                        ▼
   <g axes=H> ──────► handle H (Rc<Cell<u8>>)  ◄────── H is also held by the component body
                        ▲                                   │
   owner props ─────────┘                                   ▼
   (disabled, selected)                   if @hovered { … }  →  polled once per re-read
```

- **Engine → node → holder.** Momentary axes come from the pointer and the focus ring.
- **Owner → own mask.** Toggle and selection come from props.
- **Parent → child, by handle.** `axes=` hands a mask down; the box writes into it; the parent's
  conditions read the same `Rc`. This is the one upward hop and it is exactly one level.
- **Nothing else.** There is no sibling→parent, no deep-child→parent, and no per-child channel: bits
  are per axis, not per child, and one handle attaches to one node.

## 4. What works today

| spelling | outcome |
| --- | --- |
| `<g if @hovered { fill=… } />` | ✓ polled, repaints on pointer enter |
| `<g if @hovered { w=320 } />` | ✗ compiles and **never moves the box** — the write is paint-only, §6.I |
| `<g if @hovered == "hot" { … } />` | ✓ any comparison, any bound value |
| `<g @hovered={true} if @hovered { … } />` | ✓ forced state, no pointer needed |
| `<g @size={s} if @size == "lg" { … } />` | ✓ `@name` is a general header-local binding |
| `<g if @open { … } />` with no `@open=` | ✗ `@open` is not an axis, and a condition needs a binding or a declared axis |
| `<Button if @hovered { … } />` (declared) | ✓ *if* the declaration order matches `<g>` — §6.A |
| `<Button if @pressed { … } />` (`#[axe] pressed` alone) | ✗ reads the hovered bit — §6.A |
| `<Button if @hovered { w=320 } />` | compiles, and the value lands on the box, not the prop — §6.C |
| `<Button @hovered={true} if @hovered { … } />` | ✓ no `#[axe]` needed, since the binding wins |
| `<SomeComp if @hovered { required=1 } />` | ✗ `.expect()` panics at build, even when true — §6.C |
| `<SomeComp if @hovered { optional_prop="hi" } />` | ✗ silently `None` — §6.C |

## 5. Where the spelling fights itself

### A. 🐞 A bit index is declaration order, and the node's bits are the *group's* order

The component's condition computes its bit from `<Comp as HasAxes>::AXES`; the node that carries the
handle computes its bits from `<GroupElement as HasAxes>::AXES`. Those agree only when the component
declares the five names **in the group's order**. Any subset silently shifts:

```rust
// declares pressed at bit 0
#[component]
fn Chip(#[axe] pressed: bool) -> impl IntoElement {
    view! { <g axes=axes if @pressed { fill="#f00" } /> }
}

// what the router does for this box, because the box is a `<g>`:
//   pressed → AxisBits::from_specs(<GroupElement as HasAxes>::AXES).pressed == 1
// what the condition reads, because the tag is a component:
//   bit(Chip::AXES, "pressed") == 0
// → the fill never changes, and `@hovered` (bit 0) is what would trigger it
```

`AxisBits::from_specs(<GroupElement as HasAxes>::AXES)` is unconditional, so the shift is guaranteed
for any component whose list is not the group's prefix. Nothing warns.

**Elegant fix:** a bit is not a fact about a declaring type, it is a fact about an *axis name* in the
engine vocabulary. Declare the vocabulary once (`HOVERED=0 … SELECTED=4`) and let `#[axe]` be a set,
not an ordered list; then no two lists can disagree. Failing that, the group's `Bits` must be built
from the *handle's owner's* `AXES`, and the component must pass its list down.

### B. 🐞 The publish half of `@name` is dead

```rust
// what the expander emits for `@size={s}`
.expose("size", s)                       // → ExposedAttribute { name, Rc<dyn Fn() -> Box<dyn Any>> }
                                         // → GroupDef.exposed_attributes (a Vec nobody reads)
```

`read::<T>()` exists and has no callers; the vector is carried through `GroupDef` into the element and
dropped. The *condition* never touches it either — it inlines `(s).clone().into_prop_value().evaluate()`.

So the feature is a complete publish with no consumer, which is worse than no publish: it is the first
thing a reader finds when asking "how does a child tell a parent". Either the reconciler gives a node's
exposed set to its parent's scope — which *would* be the general per-node child→parent channel, and
would make `@name` a real publish — or the storage goes and `@name` is documented as a header-local
binding.

### C. 🐞 A conditional prop on a component tag never reaches the prop

`if @x { p=v }` on `<Comp>` lowers into a `PropsWhen` bag; the body applies that bag to its own box
(`<g when=props_when>`); the props struct is untouched. So `takes` decides from a field nobody wrote:

```rust
<SomeComp if @hovered { required = 0xffffff } />
// takes: self.required.expect("SomeComp: missing required prop `required`")
// the panic runs BEFORE the conditional list is consulted — so it panics even when `@hovered` is true

<SomeComp if @hovered { optional_prop = "hello" } />
// takes: self.optional_prop.unwrap_or(None)
// → None, always, silently. Some(String) never arrives.
```

Two earlier stops before that: a *literal* value routes through `group::syntax::<prop>::__prop!(…)`,
an element grammar named after the attribute, which a component argument does not have; and the axis
name must be declared, or the `const` assertion fails.

**Elegant fix:** one write, not a bag — the condition folds into the binding, so the prop *is* `Some`:

```rust
<Comp if @hovered { optional_prop = "hello" } />
// → .optional_prop(Prop::Dynamic(Rc::new(move || axes.has(HOVERED).then(|| "hello".to_string()))))
```

Optional becomes `Some(binding)` whenever the write exists; the toggle happens in the value, which is
already polled; and required-plus-conditional stays a compile error, because a non-`Option` prop has no
absent state.

### D. 🌀 One mask, one node

A handle is a single bit set, and `axes=` attaches it to one tag. So:

```rust
// a parent cannot watch two children: both would write the same bits
let mask = Axes::new();
<g>
    <g axes={mask.clone()} />       // hovered bit 0
    <g axes={mask} />               // also hovered bit 0 — clearing one clears both
</g>
```

Sharing across siblings makes `hovered` mean "any of them", and a leave on one clears the other. There
is no `Axes` per child, no `Vec<Axes>`, and no index-by-key anywhere in the DSL. If a list wants
"which row is hovered", the answer today is one mask per row plus a condition per row — i.e. the
parent cannot express it at all.

**Elegant fix:** an axis is a value about a node, so it should be readable *as a node's state*, not as
a bit on a hand-passed handle — which is the exposed-set idea from §B: `@name` reads as a binding the
parent can see, keyed by child. The mask then becomes the *fast path* for the one-node case rather
than the model.

### E. 🌀 `#[axe]` is an argument that is not an argument

```rust
#[component]
fn Button(#[axe] hovered: bool, #[axe] pressed: bool, label: String) -> impl IntoElement
```

`hovered` and `pressed` are stripped from the signature (`clean_sig` filters `#[axe]`), skipped as
props (`parse_fields`), and skipped as call arguments (`call_arg_names`). A `bool` that must be *typed*
but can never be passed, for names that must match a closed vocabulary. The declaration would read
plainly as an attribute on the component — `#[axes(hovered, pressed)]` — except that spelling was
just removed (see §G).

### F. 🌀 Four names for one idea

`#[axe]` declares, `AXES` is the list, `axes` is the implicit parameter, `axes=` binds a handle, and
`with_axes` is the builder call the tag makes. One concept, five identifiers, two spellings of the
declaration that are not the same thing (`#[axe] hovered` vs the removed `axes(hovered)`).

### F2. 🌀 An `@name` is snake-only on a group and anything on a component

`@name` is validated on one path and not the other:

```rust
<g @some-axe={true} if @some-axe { … } />      // ✗ "exposed attribute names must be snake_case identifiers after `@`"
<Comp @some-axe={true} if @some-axe { … } />   // ✓ accepted — the component path checks only for duplicates
```

`engine/generic.rs` runs `is_prop_name(name)` on every exposed name; `engine/ast.rs`'s component path
inserts the name into its map with no check at all. So the kebab spelling that the `on:` namespace
documents is refused on the tag that owns the axes, and accepted on the tag that does not.

### G. 🐞 A diagnostic that names a removed syntax

```rust
"view!: this component does not declare `@pressed` — declare it with #[component(axes(...))]"
```

`parse_scope_arg` accepts only `name = …` and `scope = …`; `axes(...)` is gone. The message sends the
reader to a spelling that cannot compile.

### H. 🕳️ The vocabulary is closed, and it is not the one an app needs

Five names. There is no `open`, `checked`, `active`, `dragging`, `invalid`, `loading`, `empty`,
`hovered-inside`, or `visible`. `@name` lets an app *reference* its own flag inside a condition, but
only as a value it already has:

```rust
<g @open={open} if @open { h=240 } />          // works: a binding, re-evaluated per read
<g @open={open} if @open { role="dialog" } />   // still refused: `role` is not CONDITIONAL
```

So an app's own states work for *conditional props* but never join the axis vocabulary — no `set`/`clear`
handle, no router participation, no `Axes::get()` for a tool. `AxisKind` has three variants and exactly
one of them is engine-written, so the enum's shape promises an extensibility the vocabulary refuses.

**Elegant fix:** let `#[axe]` name app axes too (a `Toggle` by default), so an app gets the same handle,
the same polled read, and the same `AXES` assertion for `open` as for `hovered`. The engine keeps the
three momentary ones.

### I. 🐞 An axis flip re-applies **paint** bindings only, so every measure-class condition is frozen

This one is settled, and it is the largest finding in the file. An axis write owns no subscriber — the
scheduler says so in a doc comment and then does exactly one thing about it:

```rust
/// Re-applies paint-class bindings for externally-dirtied nodes — input
/// and engine writes (the axis writer among them) own no subscriber, so
/// the reactive drains never see them. Paint-only on purpose: a write
/// that could move a box goes through reconciliation, not this pass.
fn apply_external_paint_bindings(&mut self, marks: &[(NodeId, DirtyFlags)]) -> DirtyFlags {
    …
    if bindings.update_paint(&mut n.style.paint) { … }
}
```

`NodeBindings` has `update_layout` and `update_paint`, and only the second is called for an external
mark. `write_axis_bit` marks `DirtyFlags::PAINT`, and nothing reconciles the node. So the domain a
condition can drive is exactly the paint domain:

```rust
<g if @hovered { fill="#18181b" } />       // ✓ paint binding, re-applied
<g if @hovered { transform="scale 1.02" } /> // ✓
<g if @hovered { opacity=0.9 } />            // ✓
<g if @hovered { w=320 } />                  // ✗ compiles, never moves the box
<g if @hovered { gap=12 } />                 // ✗ measure class
<g if @hovered { p=16 } />                   // ✗ measure class
<g if @hovered { col } />                    // ✗ group_layout, measure class
```

And the schema advertises all of them as `CONDITIONAL`. The hover-reveal card — the first thing anyone
builds — is the one that does not work, while a hover colour change does. `resolve_prop` is not at
fault: it produces a live closure (`assignments.iter().rev().find(|(c, _)| c())`); the closure is simply
never re-run in the domain that reads it.

**Rework:** a write dirties what a *read* would change. `write_axis_bit` is already the single door
(`devtools` reuses it "as the one write"), so the fix belongs there: ask the node's bindings which
domains are dynamic and mark those — `MEASURE | LAYOUT` for a conditional size, `PAINT` otherwise. The
post-layout pass keeps its paint-only rule; the pre-layout drain is where a geometry change is welcome,
which is exactly what the deferred-subscriber branch already assumes. Alternatively the mask becomes a
real signal and the drain does the domain work, which is more uniform and more plumbing.

### J. 🌀 Capacity, and the panic behind the assertion

`AXIS_CAPACITY` is eight, and `bit()` panics outside a `const` context:

```rust
pub const fn bit(axes: &[AxisSpec], name: &str) -> u8 {
    match find(axes, name) {
        Some(index) if index < AXIS_CAPACITY => index as u8,
        _ => panic!("riode: axis bit requested for an undeclared or over-capacity axis"),
    }
}
```

The `const` `declares` assertion catches an undeclared name first, so this is defence in depth — but
the macro emits `bit(...)` in a runtime expression, so if an assertion were ever filtered out (a
component path, a spread), the failure is a runtime panic naming the engine rather than the view. Eight
is also small for an open vocabulary (§H): five engine axes leave three.

## 6. The rework, in one model

Five facts force it: a bit index is per-type declaration order (§A); the write is paint-only (§I);
`disabled` latches and never clears while `selected` does (§6.3); `@name` publishes into a store
nobody reads (§B); and a conditional prop is stored twice, as `Option<T>` beside `Option<Rc<dyn Fn>>`,
in `VisualProps` and again in `NodeBindings`, while `Prop<T>` — the type that exists for exactly this —
is not used there.

### 6.1 One numbering

A bit is a fact about an axis *name*, not about a type. Declare the engine vocabulary once, as ids:

```rust
// riode-core/src/dsl/axis.rs
pub struct AxisId(u8);
pub const HOVERED: AxisId = AxisId(0);
pub const PRESSED: AxisId = AxisId(1);
pub const FOCUSED: AxisId = AxisId(2);
pub const DISABLED: AxisId = AxisId(3);
pub const SELECTED: AxisId = AxisId(4);
// owner-declared axes start here
pub const FIRST_OWNER: u8 = 5;

pub struct AxisSpec { id: AxisId, name: &'static str, kind: AxisKind }

pub trait HasAxes { const AXES: &'static [AxisSpec]; }

pub const fn bit(spec: &AxisSpec) -> u8 { spec.id.0 }     // no lookup, no panic, no capacity check
```

`#[axes(hovered, pressed)]` then records *which* ids a tag offers, not *where* they land, so two lists
can no longer disagree — §A dies by construction rather than by convention. `declares` still answers
"may this tag be tested for that name", and keeps the compile-time assertion.

### 6.2 One write, and it dirties what a read reads

```rust
/// The only writer: the pointer, the focus ring, an owner latch, and the devtools pin.
pub(crate) fn write_axis(arena: &mut TreeArena, id: NodeId, axis: AxisId, on: bool) -> bool {
    let Some(bits) = arena.get(id).state.input.axes.as_ref() else { return false };
    if bits.handle.has(bit) == on { return false }          // edge-triggered, as today
    bits.handle.set_or_clear(bit, on);
    let bindings = &arena.get(id).state.core.bindings;
    let mut flags = DirtyFlags::PAINT;
    if bindings.has_dynamic_measure() { flags |= DirtyFlags::MEASURE | DirtyFlags::LAYOUT }
    arena.mark_dirty(id, flags);
    true
}
```

Three properties fall out: a hover-driven `w` relayouts (§I), a hover-driven `fill` stays cheap, and
there is still exactly one function that writes a bit — the invariant `devtools.rs` already documents
("a door that handed out `Axes` and let the caller `set` a bit would skip the invalidation").

### 6.3 One latch

`disabled` and `selected` are owner states, so they are written like any other owner state — on every
evaluation, including the clear:

```rust
// today: latches at build, from a plain bool, and never clears
if self.disabled { bits.set_disabled(true) }
bits.set_selected(self.selected)          // this one does clear — the two disagree

// rework: a prop, like everything else
pub fn disabled(mut self, on: impl IntoProp<bool>) -> Self { self.disabled = on.into_prop(); self }
// and the node applies it wherever it applies its other dynamic paint/layout props,
// latching and clearing the same bit through `write_axis`
```

`GroupElement.disabled: bool` and `AxisBits.disabled` are the same fact stored twice; the def field
goes, the bit stays, `is_disabled()` (§hit.rs) then means what it says.

### 6.4 One conditional

The `resolve_prop`/`Conditional<T>`/`_when`/`PropsWhen` family all become the one thing they are:

```rust
// riode-core/src/reactive/prop.rs — the combinator the DSL needs anyway
impl<T: Clone + 'static> Prop<T> {
    pub fn when<F: Fn() -> bool + 'static>(self, condition: F, value: impl IntoProp<T>) -> Prop<T>;
}
```

and the lowering for `if @hovered { w=320 }` becomes *the setter, once*:

```rust
<g w={PROP.when(hovered, 320.0)} />        // what the author would write by hand
<g if @hovered { w=320 } />                // → the same call, from the macro
```

Consequences: `Conditional<T>` and `resolve_prop`'s `(Option<T>, Option<Rc<dyn Fn>>)` pair disappear;
`VisualProps`/`NodeBindings` hold `Prop<T>` instead of two fields per prop; `PropsWhen` and the 43
`*_when` twins go; and a conditional write to a required component prop becomes satisfiable, because
the field *is* written — with a binding (see §C).

### 6.5 One binding, and one publish

`@name={expr}` is a header-local binding — that is real, works, and should be documented as such. The
other half is a decision:

- **Delete it.** `ExposedAttribute`, `read::<T>()` and `GroupDef.exposed_attributes` go. `@name` is a
  local alias, full stop. Cheapest, and honest.
- **Make it the channel.** The reconciler copies a node's exposed set into the enclosing scope, so
  `@name` is a per-node publish a parent can read — which is the per-child channel §D says is missing,
  and the answer to "children provide reactive values to the parent". Costs a scope entry per node and
  a rule for collisions.

Pick one. Today's state — publish into a store nobody reads — is the only indefensible option.

### 6.6 What the DSL looks like after

```rust
// declare: one spelling, and an app axis is a first-class Toggle
#[component]
#[axes(hovered, pressed, open)]
fn Menu(…) -> impl IntoElement {
    view! {
        <col gap=8
             if @hovered { fill="#18181b" }        // paint: cheap, unchanged
             if @open   { h=240 }                  // measure: now actually moves
             if @open   { gap=12 }>                // measure: ditto
            …
        </col>
    }
}

// force a state, with no pointer and no declaration
<Menu @hovered={true} if @hovered { fill="#18181b" } />

// bind any value and test it
<Menu @size={size} if @size == "lg" { gap=16 } />

// a per-child channel, once §6.5 is decided the second way
<for row in rows key={.id}>
    <Row axes={axes_of(row.id)} />        // (shape to design, not to guess)
</for>
```

## 6b. Migration order

1. **`write_axis` dirties by domain** (§6.2). Independent, small, and it fixes the flagship example
   `if @hovered { w=320 }` — which today compiles and does nothing.
2. **One numbering** (§6.1). Fixes every subset declaration; touches `AXES`, `bit`, `declares`,
   `from_specs` and both macro paths.
3. **One latch** (§6.3). `disabled`/`selected` as `IntoProp<bool>`, clearing included; delete the def
   bool.
4. **One conditional** (§6.4). The widest: `resolve_prop`, `Conditional<T>`, `_when`, `PropsWhen`.
   Depends on 1 (a combinator is live only if the write schedules it) and lands the `Prop` storage.
5. **`@name` decided** (§6.5). Delete or wire; one commit either way.
6. **Vocabulary opened** (§H) with `AxisId`, `AxisKind` honoured for owner axes, capacity widened.

`#[axes(...)]` on the component is the spelling to standardise on (item 4 of the old list); it reads as
a declaration, and `#[axe]` arguments were only ever a place to put the names.

## 7. The rule, restated

**A condition tests a binding if the header wrote one, else the element's declared axis; an axis is one
name in one engine-wide vocabulary; and a write dirties what a read would change.**

Everything above is that sentence applied. Where it holds — `fill`, `opacity`, `transform` — the DSL
already behaves; where it does not, the failure is silent, which is why this file is long. Two
consequences worth keeping in view while the six migration steps land:

- the spelling does not change for anyone: `if @hovered { … }`, `@name={expr}`, `axes=` and `#[axe]`
  keep working while the model underneath them becomes one numbering, one writer, one latch, one
  conditional and one binding;
- the four places the compiler can start telling the truth are, in order: a conditional on a required
  prop (a contradiction, §C), a condition on an undeclared name (already asserted), a conditional on a
  measure prop whose domain cannot observe the write (§6.I — until step 1 lands, this should be an
  error, not a silent freeze), and `disabled`/`selected` written as values (§6.3).

