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
// NB: axes=axes is so ugly. if you wan’t axes passthrough we could have something like:

```rust
#[component]
// V1 the selective way
fn Button(
    #[axe] hovered: bool,
    #[axe] pressed: bool,
    label: String,
) -> impl IntoElement {
    // `hovered` and `pressed` are not in scope here, they are not props,
    // and the caller cannot pass them. Only their names and ORDER matter.
    view! { <g @hovered={hovered} @pressed={pressed} if @hovered { fill="#2a2a31" } if @pressed { fill="#3a3a44" } … /> }
}

// V2: full group passthrough via extend
#[component]
fn Button(
    #[axe(extend)] axes: GroupAxes,
    label: String,
) -> impl IntoElement {
    // now we can do axes=axes since axes is in scope. but @=axes is cleaner so let's do that
    // instead:
    view! { <g @=axes if @hovered { fill="#2a2a31" } if @pressed { fill="#3a3a44" } … /> }
}
```

> **Settled in §2d: V2 only** — `#[axe(extend)] axes: Axes` (one name, not `GroupAxes`) and `@=axes`.
> V1 is rejected because a bit lives in a mask and the mask has to enter the component as an argument,
> so the per-axis publish degenerates to one line per axis of the plumbing it says it removes.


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

### d. Share a handle — one argument, one splat

Today the body receives an implicit `axes: Axes` and hands it to its own box, so the whole passthrough
is written out by hand once per component:

```rust
// today — the mask is a parameter, and the box is told about it
#[component]
fn Button(#[axe] hovered: bool, #[axe] pressed: bool, label: String) -> impl IntoElement {
    view! { <g axes=axes if @hovered { fill="#2a2a31" } if @pressed { fill="#3a3a44" } … /> }
}
```

`axes=axes` is ugly for a reason worth naming: it is the *same handle* as the parameter, so the line
says nothing — and worse, it is the author's job to remember, so a component that forgets it silently
loses every axis condition. The handle is not information; it is plumbing that follows from the axis
names the body tests.

**The answer: the mask is one argument and one splat.**

```rust
#[component]
fn Button(#[axe(extend)] axes: Axes, label: String) -> impl IntoElement {
    view! { <g @=axes if @hovered { fill="#2a2a31" } if @pressed { fill="#3a3a44" } … /> }
}
```

`#[axe(extend)]` is the one declaration that names no axes: it says "this component takes the mask it
was given and owns it". `@=axes` splats that mask onto the element, which is the only door that attaches
a handle wholesale, and §D holds — one mask, one element.

What this buys, and why it is not a rename:

- **the line is information.** `@=axes` says *this element owns the mask I was handed*; `axes=axes` said
  the same thing through a handle name, which is why it read as noise and could be omitted.
- **`axes=` stops being an author spelling.** A publish attaches a mask because an axis is being
  published; a splat attaches one because a whole mask is being handed over. Two reasons, one type, and
  no third spelling to remember.
- **the declaration stays one door.** `#[axe] hovered: bool` declares one name, `#[axe(extend)] axes:
  Axes` declares the rest — same attribute, same argument position.

**The rejected per-axis form**, because it looks cleaner than it is:

```rust
// rejected: one publish per axis the body tests
view! { <g @hovered={hovered} @pressed={pressed} if @hovered { … } if @pressed { … } /> }
```

`hovered` here is a live read of bit `HOVERED`. But a bit lives in a mask, and a mask has to *enter* the
component from whoever owns it: `#[axe]` names carry no bits of their own. So the macro would have to
reintroduce the implicit `axes` parameter behind the name, and `@hovered={hovered}` degenerates to "this
element owns the mask that name came from" — one line per axis, the same plumbing under a new spelling.
If instead the macro attaches the mask because the body *tests* `@hovered`, there is no line at all and
also no mask to attach, because nothing was passed in. The mask must be an argument; that is the whole
of the decision.

`axes=handle` stays, for the case the DSL cannot imply: a hand-built element given a mask that came
from somewhere other than its own component's parameters.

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

## 3b. A prop is read, not evaluated — and what that means for rebuilds

This is the reactivity question the axis work runs into, because `if @hovered { … }` is a *conditional
prop* and a prop's update path is what decides whether a component is ever rebuilt.

### When a component body runs

`component_scope_named` runs the body through `cx.enter_named(path, scoped)`, and the body is a
`FnOnce`. So a component body runs **once per run of its caller**, and the caller re-runs when:

- the app root builds (once, at mount);
- a `Dynamic` child segment re-runs — `if`, `match`, or a `<for>` row list;
- a splice re-runs (`{expr}` in child position that re-evaluates);
- a signal read *in the caller's body* changes, because that read subscribes the caller.

A rebuild is **not** a state reset: hook slots are keyed by instance identity (`file!()::Name`, plus a
keyed position), so `use_signal` returns the same signal across rebuilds. What a rebuild costs is the
work: every `use_*` head re-armed, the whole element subtree under the component re-derived, then
reconciled and re-measured.

### The prop models, and where a non-signal prop lands

| model | spelling | how it updates | cost |
| --- | --- | --- | --- |
| **value** (today) | `label={"hi"}` or `label={format!(…)}` | only by the caller re-running | a caller rebuild, i.e. the subtree re-derived |
| **handle** | `label={sig}` where the arg is `Signal<String>` | the reader subscribes | the arg type dictates the source |
| **getter** (proposed) | `label={expr}` where the arg is `Prop<String>` | the reader evaluates the closure, so the read subscribes there | one `Rc` per braced attribute |

The value model has two failure shapes, and both exist today:

```rust
// 1. frozen: the expression has no signal read in it, so nothing subscribes, ever
<Card label={format!("{} items", count)} />       // count: Signal<i32> — `.get()` never happens

// 2. rebuild: the read is in the CALLER's body, so the caller subscribes
<Card label={format!("{}", count.get())} />       // the caller re-runs on every count change,
                                                  // which rebuilds the whole Card subtree
```

Shape 2 is the one to worry about: nothing in the line says "this component will be re-derived on every
tick of `count`", and it costs the component's entire subtree even when the only consumer is one
`<text>`. Shape 1 is worse in a different way — it looks live and is dead.

### The getter, and why braces are the right place to put it

Wrap what the author already wrote in braces into a closure, and make the unbraced literal the only
constant:

```rust
// the rule: braces = evaluate where it is read; no braces = a constant
<Card label="hi" />                    // Prop::Static("hi")
<Card label={format!("{} items", n)} /> // Prop::Dynamic(Rc::new(move || format!("{} items", n.get())))
```

Four things follow, and they are exactly what the plan wants:

1. **the component never rebuilds to see a prop change.** The closure is read by whoever consumes it —
   an element prop (per frame), or the container's `run`, which already stores a `Prop<String>` for its
   text children. The subscription belongs to the reader, not the caller.
2. **the caller's body stops subscribing for it.** The `.get()` moves inside the closure, so the
   dependency is registered when the closure runs, not when the view is built. A prop line stops being a
   rebuild trigger.
3. **the brace already means this elsewhere.** `{expr}` in child position is spliced and stores a
   `Prop<String>`; `if @x { p=v }` is a conditional value. Braces-as-getter is the same rule in a third
   position.
4. **a constant pays nothing.** The macro sees the tokens, so a literal or a `const` path folds to
   `Prop::Static` and no closure is allocated.

**Should only signals be allowed in braces?** No — and it is worth saying why, because it looks like the
conservative choice:

- a type list is the matrix problem again (§5.A/§5.I): every new handle would need an arm, and `Ctx`,
  `Computed`, `Prop` and a plain expression would each be a special case;
- the interesting braces are not handles: `{format!(…)}`, `{theme.panel.gap}`, `{items.len()}` are
  expressions that *read* handles inside. A type test on the outermost value sees none of them;
- the brace is a **syntactic** position the macro already distinguishes, so the rule needs no type
  information and cannot drift: braces are evaluated where the value is read, everything else is a
  constant.

What the getter does *not* give, and should not try to: a prop that decides a **build-time** branch. That
is a child segment (`if`/`match`), not a prop, because a branch has to choose an element tree rather than
a value. `label={…}` can be lazy forever; `if label == "x" { <a/> } else { <b/> }` must be a segment.

### The one footgun, stated plainly

An expression with a side effect in braces is now evaluated once per read instead of once per build:

```rust
<Card id={next_id()} />     // before: one id. after: a new id on every read.
```

That is a real change of meaning, and the answer is the same one the DSL already gives: a side effect
belongs in the body (`let id = next_id();` then `id={id}`), never in a value position. It is worth one
line in `01ViewMacro.mdx`, not a lint: `{next_id()}` is indistinguishable from `{items.len()}` without
typing the expression.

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

## 6. The plan

Six steps, ordered by dependency. Each one names the finding it closes, the files it touches, the code
before and after, the DSL consequence, the test that proves it, and the "done when" a reviewer can see
in a view rather than in a diff. Two of them (1 and 3) are bugs that ship on their own; 4 is the wide
one; 5 needs a decision from the owner; 6 is the door to the future.

### 6.0 The shape being built toward

One page of DSL, so the rest of the plan has a target:

```rust
#[component]
fn Menu(
    #[axe(extend)] axes: Axes,               // the mask enters once, as an argument (§2d)
    #[axe] open: bool,                       // an owner axis, declared like an engine one (§6.6)
    items: Prop<Vec<Item>>,
) -> impl IntoElement {
    view! {
        <col gap=8
             @=axes                                 // one splat attaches it; no `axes=axes` line to forget
             disabled={!ready}                      // a value or a binding, and it clears
             if @hovered { fill="#18181b" }         // paint class: cheap, no relayout
             if @hovered { transform="scale 1.01" } // paint class
             if @open    { h=240 }                  // measure class: relayouts, because the write
             if @open    { gap=12 }                 //   now dirties what the read reads
             if @open    { role="dialog" }>         // every prop is conditional, not a flagged few
            {items}                                 // the container splices them, as today
        </col>
    }
}

// the caller hands the axis over through the same door the router writes it by
<Menu @open={open} items={rows} />

// force a state — storybook, snapshot, demo — with no pointer and no declaration needed
<Menu @hovered={true} if @hovered { fill="#18181b" } />

// bind any value and compare it
<Menu @width={w} if @width > 600 { gap=16 } />
```

And the Rust side the plan is aiming at:

```rust
pub fn w(mut self, v: impl IntoProp<Sizing>) -> Self;         // a value or any handle
pub fn fill(mut self, v: impl IntoProp<Paint>) -> Self;       // Color/&str/u32/Gradient included
pub fn disabled(mut self, on: impl IntoProp<bool>) -> Self;   // a latch that clears
pub fn role(mut self, v: impl IntoProp<Role>) -> Self;        // a11y, live

impl<T: Clone + 'static> Prop<T> {
    /// This value while `condition` holds, the previous one otherwise.
    pub fn when<F: Fn() -> bool + 'static>(self, condition: F, then: impl IntoProp<T>) -> Prop<T>;
}
```

### 6.1 Step 1 — a write dirties what a read would change  (closes §I, the flagship bug)

**Why.** `write_axis_bit` marks `PAINT` and `apply_external_paint_bindings` only re-runs
`update_paint`, so `if @hovered { w=320 }` compiles and never moves the box.

**Files.** `input/router.rs` (the writer), `tree/binding.rs` (a domain query), no scheduler change: the
pre-layout drain already accepts a `MEASURE` mark (its deferred-subscriber branch assumes exactly
this).

```rust
// tree/binding.rs — the query the writer needs
impl NodeBindings {
    /// The domains a re-read of these bindings can change.
    pub fn domains(&self) -> DirtyFlags {
        match self.inner.as_ref() {
            Some(b) if b.width.is_some() || b.height.is_some() || b.layout.is_some()
                     || b.presence.is_some() => DirtyFlags::MEASURE | DirtyFlags::LAYOUT,
            Some(_) => DirtyFlags::PAINT,
            None => DirtyFlags::NONE,
        }
    }
}

// input/router.rs — the one writer
pub(crate) fn write_axis_bit(arena: &mut TreeArena, id: NodeId, target: AxisTarget, on: bool) -> bool {
    let Some(axes) = arena.get(id).state.input.axes.as_ref() else { return false };
    let bit = match target { /* as today */ };
    if bit == AxisBits::UNDECLARED || axes.handle.has(bit) == on { return false; }
    if on { axes.handle.set(bit) } else { axes.handle.clear(bit) }
    let domains = arena.get(id).state.core.bindings.domains();
    arena.mark_dirty(id, DirtyFlags::PAINT | domains);     // was: DirtyFlags::PAINT
    true
}
```

**Test** (`crates/core/riode-core/tests/axis_drives_layout.rs`, `--features devtools`): key a box,
pin the axis through the one write door, and assert geometry. The shape, not the harness — `pin_axis` is
the real signature, the helpers around it are whatever the test module already offers.

```rust
#[test]
fn a_hovered_condition_resizes_the_box() {
    let mut engine = harness::engine();
    engine.mount(view! { <g key="card" w=100 if @hovered { w=320 } /> });
    engine.frame();
    assert_eq!(engine.layout_rect(key("card")).width, 100.0);

    engine.pin_axis("card", DevAxis::Hovered, true);   // the same writer the pointer uses
    engine.frame();
    assert_eq!(engine.layout_rect(key("card")).width, 320.0);   // fails today
}
```

**Done when** a hover-reveal card resizes, and a hover-only `fill` still costs one paint pass.

### 6.2 Step 2 — one numbering  (closes §A, the silent-subset bug)

**Why.** A bit is the axis's index in *its declaring type's* list, while the node's bits are always
built from `<GroupElement as HasAxes>::AXES`. `#[axe] pressed` alone therefore writes bit 1 and reads
bit 0.

**Files.** `dsl/axis.rs`, `macros/component_axes.rs`, `engine/generic.rs`, `engine/component_arms.rs`,
`elements/group/mod.rs`.

```rust
// dsl/axis.rs — before
pub struct AxisSpec { pub name: &'static str, pub kind: AxisKind }
pub const fn bit(axes: &[AxisSpec], name: &str) -> u8 { /* index, or panic */ }
pub const fn declares(axes: &[AxisSpec], name: &str) -> bool { /* linear search */ }

// after: the id is the name's, once, engine-wide
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct AxisId(u8);
pub const HOVERED: AxisSpec  = AxisSpec { id: AxisId(0), name: "hovered",  kind: Momentary };
pub const PRESSED: AxisSpec  = AxisSpec { id: AxisId(1), name: "pressed",  kind: Momentary };
pub const FOCUSED: AxisSpec  = AxisSpec { id: AxisId(2), name: "focused",  kind: Momentary };
pub const DISABLED: AxisSpec = AxisSpec { id: AxisId(3), name: "disabled", kind: Toggle    };
pub const SELECTED: AxisSpec = AxisSpec { id: AxisId(4), name: "selected", kind: Selection };

pub const fn bit(spec: &AxisSpec) -> u8 { spec.id.0 }     // no lookup, no panic, no capacity check
pub const fn declares(axes: &[AxisSpec], name: &str) -> bool { /* unchanged, the assertion stays */ }
```

```rust
// the group keeps its five, the component keeps whatever it declares — order stops mattering
impl HasAxes for GroupElement { const AXES: &[AxisSpec] = &[HOVERED, PRESSED, FOCUSED, DISABLED, SELECTED]; }

#[component]
fn Chip(#[axe] pressed: bool) -> impl IntoElement {
    // reads bit(PRESSED) == 1, and the box's AxisBits::from_specs writes 1 — they agree at last
    view! { <g axes=axes if @pressed { fill="#f00" } /> }
}
```

**Done when** a component declaring a single `#[axe]` reacts to that state, and a test asserts
`bit(PRESSED) == 1` for every declaring type.

### 6.3 Step 3 — one latch  (closes the disabled/selected split)

**Why.** `disabled` latches at build from a plain `bool` and never clears; `selected` clears; and the
same fact lives twice (a def `bool` and a mask bit).

**Files.** `elements/group/mod.rs`, `dsl/group_def.rs`, `dsl/axis.rs`.

```rust
// before — two representations and two rules
pub fn disabled(mut self, on: bool) -> Self { self.disabled = on; self }
// group_def.rs
if self.disabled { bits.set_disabled(true) }          // no else: a rebuild never clears
bits.set_selected(self.selected);                     // this one clears

// after — a prop, written wherever dynamic props are written
pub fn disabled(mut self, on: impl IntoProp<bool>) -> Self { self.disabled = on.into_prop(); self }
// the node applies it through the one writer, so set and clear both happen
apply_axis_latch(node, DISABLED, self.disabled.evaluate());
```

```rust
<g disabled={loading} />            // a binding, not a build-time snapshot
<g disabled={false} />              // clears the bit it set last build
```

**Done when** a box disabled at runtime stops hit-testing and starts again when re-enabled, and
`AxisBits::is_disabled()` in `hit.rs` is the only answer to "is this box disabled".

### 6.4 Step 4 — one conditional, in two halves

**4a, storage (mechanical, no DSL change).** `resolve_prop`'s `(Option<T>, Option<Rc<dyn Fn() -> T>>)`
pair becomes one `Prop<T>`, and `NodeBindings` stores `Prop<T>`:

```rust
// elements/group/mod.rs — before
struct VisualProps { z: i32, dyn_z: Option<Rc<dyn Fn() -> i32>>, width: Option<Sizing>,
                     dyn_w: Option<Rc<dyn Fn() -> Sizing>>, /* … twice per prop, everywhere */ }

// after
struct VisualProps { z: Prop<i32>, width: Prop<Sizing>, /* … */ }

// group_def.rs — resolve_prop returns the type that already exists
fn resolve<T: Clone + 'static>(base: Option<Prop<T>>, conditional: &Conditional<T>, default: T) -> Prop<T> {
    if conditional.is_empty() { base.unwrap_or(Prop::Static(default)) }
    else { /* one Dynamic closure, the reverse-scan that is there today */ }
}
```

**4b, the grammar (DSL-visible).** The `*_when` setters, `prop_when`, `Conditional<T>` and the
component-side `PropsWhen` all become `Prop::when`:

```rust
// before: three setters and a bag for one idea
w(320.0)                 w_when(|| hovered, 320.0)         prop_when::<W>(|| hovered, 320.0)
<Comp if @x { p=v } />   →  PropsWhen::of::<P>(move || x, v)   →  the body applies it to its box

// after: one value
<g w={Prop::from(100.0).when(|| hovered, 320.0)} />
<g if @hovered { w=320 } />                       // → the same expression, from the macro
<Comp if @x { p=v } />                            // → .p(Prop::from(default).when(|| x, v))
```

Three consequences: the `CONDITIONAL` schema flag dies (every prop takes a `Prop`, so
`if @hovered { role="button" }` compiles), a conditional write satisfies a required component prop
instead of panicking (§C), and `PropsWhen` plus the 43 `*_when` twins are deleted.

**And braces become the getter (§3b).** `label={expr}` lowers to `Prop::Dynamic`, an unbraced literal
to `Prop::Static`, so a component prop is read by whoever consumes it and a prop line stops being a
rebuild trigger. That is the half of step 4 that answers "how do we not rebuild the component when a
prop changes": we do not rebuild it, because the value is read where it is used.

```rust
// before — the read happens in the caller, so the caller subscribes and the subtree is re-derived
<Card label={format!("{}", count.get())} />
// after — the read happens inside the prop, i.e. wherever the value is consumed
<Card label={format!("{}", count)} />       // count: Signal<i32>; `.get()` is the closure's job
```

**Dependency to state plainly:** 4b's clean form (`w={Prop::when(…)}`) needs the one-slot trait work
from `clunky.md` — `IntoProp<Sizing> for Prop<f32>`, the generic handle family — because the macro has
to hand a `Prop<f32>` to a setter that wants `Sizing`. Without it, 4b can only compose `Prop<Slot>` and
the macro keeps a per-prop `_when` that takes `impl IntoProp<Slot>`.

**Done when** `<g if @hovered { role="button" } />` compiles, `<Comp if @x { required=1 } />` works, and
`grep PropsWhen` finds nothing.

### 6.5 Step 5 — one binding, and the `@name` fork  (closes §B, §D)

**Why.** `@name={expr}` *is* a working header-local binding, and it *also* pushes an
`ExposedAttribute` into a vector nobody reads. Prove or delete.

```rust
// A. delete — the honest minimum
//    remove ExposedAttribute, read::<T>(), GroupDef.exposed_attributes, and the `.expose()` call
//    the expander emits. `@name` stays exactly what the condition lowering uses: a local alias.
<g @size={size} if @size == "lg" { gap=16 } />      // still works, still local

// B. wire — the per-node channel, and the answer to "children tell the parent"
//    the reconciler copies a node's exposed set into the enclosing scope, so a parent binds it
<Row @hovered={hovering} />                         // the child publishes
<g if @row-hovered { … } />                          // the parent reads — needs a naming rule
```

**Recommendation:** A now, B when something in the tree needs it. B's cost is a scope entry per node, a
collision rule, and a story for "the child is not built yet" — and note that `axes=` cannot be it (§D:
one mask, one node, aliasing bits).

**Done when** `grep exposed_attributes` finds nothing (A) or a test shows a parent reading a child's
exposed value (B). Nothing in between.

### 6.6 Step 6 — let the vocabulary open  (closes §H, §J)

**Why.** Five names, three kinds, one kind in use. An app's own `open`/`checked`/`dragging` cannot join
the handle, the router or `Axes::get`.

**And `axes=` stops being an author spelling (§2d).** The mask is one argument and one splat — no
per-axis publish, for the reason §2d gives: a bit lives in a mask, and the mask has to enter the
component as an argument.

```rust
// one argument, one splat, one rule — a mask belongs to one element (§D)
#[component]
fn Button(#[axe(extend)] axes: Axes, label: Prop<String>) -> impl IntoElement {
    view! { <g @=axes if @hovered { … } if @pressed { … }> {label} </g> }
}
```

An owner axis is declared the way an engine axis is — one argument, one attribute — and its kind is
spelled only when it is not the default:

```rust
#[component]
fn Panel(
    #[axe(extend)] axes: Axes,
    #[axe] open: bool,              // an owner axis; `Toggle` is the default kind for a declared name
    #[axe(selection)] tab: bool,    // a `Selection`: one of a set the owner chooses
    title: Prop<String>,
) -> impl IntoElement { … }
```

`#[axes(...)]` does not exist and is not coming back (§5.F keeps the removal): a declaration is an
argument, so it is checked like one — duplicated, misspelled against the engine vocabulary, or named
twice is a compile error in the same place.

```rust
// the app writes it through the same door the router does
<Panel @open={open} />              // a binding
// or, for imperative code, the handle:
panel_axes.set(open_id, true);

// and it reads like any other
<g if @open { h=240 } />
```

```rust
// axis.rs — capacity and the owner range
#[derive(Clone, Copy)]
pub struct AxisMask(u16);            // was u8; `AXIS_CAPACITY` follows to 16
pub const FIRST_OWNER: u8 = 5;       // owner axes are assigned from here by the `#[axe]` macro
```

**Done when** a component declares `open`, a signal drives it, and `@open` behaves exactly like
`@hovered` — same write, same dirty domains, same `Axes::get()` for a tool.

## 7. What this plan does not do

- **The mask does not become a signal.** Tempting (`Rc<Cell<u8>>` → `Signal<AxisMask>`), and it would
  make conditions ordinary reactive dependencies. It also puts every hover through the reactive drain,
  allocates an observer per conditional, and turns a one-byte write into a scheduler entry. The domain
  query in step 1 buys the same correctness for a comparison.
- **No reconciliation on an axis write.** A write that dirties `MEASURE` is enough; a rebuild would
  reset hook slots and re-shape children for a hover.
- **No per-child axes yet.** `Axes` per row is a design (`axes_of(key)`), not a patch; §D is the
  evidence that the current shape cannot be stretched into it.
- **No `Axes` handed to app code for writing.** `devtools.rs` states why: a `set` outside the writer
  skips the invalidation the polled conditions rely on. Step 6 gives apps a *declared* axis through
  `write_axis`, not a mutable handle.

## 8. Decisions this plan needs

| # | decision | default if nobody answers |
| --- | --- | --- |
| 1 | `@name`: delete the publish or wire it into the parent's scope (§6.5) | delete |
| 2 | declaration spelling: `#[axes(...)]` on the component, or keep `#[axe]` arguments | `#[axe]` arguments; `#[axes(...)]` is deleted — `#[axe] name: bool` declares one axis, `#[axe(extend)] axes: Axes` declares the rest |
| 3 | does a conditional on a **required** prop become a compile error, or is `Prop` enough | compile error |
| 4 | capacity: widen the mask to `u16` now, or keep 8 and refuse a sixth axis | widen in step 6 |
| 5 | is `role`-style a11y a valid conditional target (§6.4 makes it legal) | yes |
| 6 | axes passthrough: V1 selective `@hovered={hovered}`, or V2 `#[axe(extend)]` + `@=axes` (§2d) | V2 only. V1 is rejected: a bit lives in a mask, the mask must enter as an argument, so V1 reintroduces the implicit parameter behind one line per axis |
| 7 | braces are getters (§3b): accept the side-effect footgun and document it, or land it as a hard error for `#[component]` props only | accept and document |

## 9. The rule, restated

**A condition tests a binding if the header wrote one, else the element's declared axis; an axis is one
name in one engine-wide vocabulary; and a write dirties what a read would change.**

Where that sentence already holds — `fill`, `opacity`, `transform`, and the pointer's own bits — the DSL
behaves. Where it does not, the failure is silent, which is why this file is long: a subset declaration
reads someone else's bit, a measure-class condition never re-runs, a required prop panics before its
condition is read, and a publish goes into a vector with no reader. The six steps are that sentence
applied, in the order the dependencies allow.

The spelling does not change for anyone while they land: `if @hovered { … }`, `@name={expr}`, `axes=` and
`#[axe]` keep working, and each step is small enough to ship alone.
