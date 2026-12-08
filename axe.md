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
| `<g if @hovered { w=320 } />` | ✓ compiles — and see §6.I about the dirty flag |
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

### I. ⚠️ An axis flip marks `PAINT` — probe

`write_axis_bit` marks `DirtyFlags::PAINT`. But the conditions the schema flags `CONDITIONAL` are
overwhelmingly *layout* props: `w`, `h`, `gap`, `p`, `m`, `x`, `y`, `transform`, `visible`, `position`.
A hover that changes `w` is a layout change, so either PAINT-dirty re-evaluates props and re-raises
layout invalidation, or a hover-driven size change does not relayout. Worth one probe before trusting
either answer:

```rust
<g if @hovered { w=320 } />        // does the box widen on hover?
```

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

## 6. The shape I would argue for

**One rule.** A condition tests a *binding* if the header wrote one, else the element's declared axis;
an axis is one name in one engine-wide vocabulary, and a binding is a `Prop` like any other.

From that rule, four consequences with no new concepts:

```rust
// 1. declare: one spelling, and app axes are legal
#[axes(hovered, pressed, open)]        // or #[axe] on args, kept — but ONE of them
fn Menu(…) -> impl IntoElement { … }

// 2. read: unchanged, and it works for every declared name
<g if @open { h=240 } if @hovered { fill="#18181b" } />

// 3. bind over: unchanged spelling, and now it is *only* a binding —
//    the ExposedAttribute store either feeds the parent or is deleted
<g @hovered={true} if @hovered { fill="#18181b" } />        // force, for a storybook
<g @size={size} if @size == "lg" { gap=16 } />               // any name, any comparison

// 4. carry: a node's axes are a value about that node, so a parent can read them
<For each=rows key={.id}>                                    // the per-child channel of §D
    <g if @hovered { … } if @hovered-of={0} { … } />         // (shape to be designed, not guessed)
</For>
```

And the conditional write stops being a bag:

```rust
<Comp if @hovered { optional_prop = "hello" } />
// → .optional_prop(Prop::Dynamic(move || axes.has(HOVERED).then(|| "hello".to_string())))
```

which makes required-plus-conditional a compile error instead of a panic, makes optional a real
`Some`/`None`, and deletes `PropsWhen` and the 43 `*_when` twins on the element side.

## 7. Work, in the order the dependencies force

1. **One bit numbering.** Engine-wide indices, or pass the owner's `AXES` down. Fixes §A, which today
   makes every component that declares a subset dead. This is a correctness bug, not a cleanup.
2. **Decide what `@name` is.** Either the reconciler reads `exposed_attributes` into the parent's scope
   (a real per-node publish, and the answer to §D) or the storage and `read::<T>()` are deleted and the
   doc says "a header-local binding". Do not keep both halves.
3. **Fold the condition into the binding** (§C): one setter, `PropsWhen` and the `_when` twins go.
4. **One declaration spelling** (§E, §F): `#[axes(...)]` on the component, `#[axe]` args retired; the
   `axes=` attribute and the implicit `axes` parameter keep their names.
5. **Open the vocabulary to the owner** (§H): app axes as `Toggle`s, capacity raised or the mask
   widened, `Axes::get()` documented as the tool door.
6. **Settle the invalidation** (§I) with one probe: does an axis flip that changes a layout prop
   relayout? Then either the router marks more than `PAINT` or `Prop` evaluation re-dirties layout —
   and the one that is true should be written down next to `write_axis_bit`.
7. **Fix the stale diagnostic** (§G). One string.
