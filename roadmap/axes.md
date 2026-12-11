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

**Both halves of the cycle question are answered (2026-12-16).** The *mediated* half (a frame that
cannot settle) is one `unstable` incident with the stuck nodes as its detail — it cannot be a compile
error, because the loop closes through layout or the pointer. The *direct* half was refused at last and
is a name comparison, not an analysis: `if @disabled { disabled=… }` on a component tag is an error
naming both sides, because the arm would be evaluated against the value it sets. It is one comparison
of two names the lowering already holds (`component_arms.rs`), so there is nothing to keep in sync —
pinned by `direct_loop_tests`, which also pins that the same shape on a different prop is *not* refused.

**A call-site arm on a painted slot lands on the root node (2026-12-16).** It used to ride a
`PropsWhen` bag that the component's body had to consume with `<g when={props_when}>` — and
`#[component]` injected the bag into *every* component's arguments, so a body that never wrote that
line accepted `if @hovered { fill=0xFF0000 }` and painted nothing, while the same attribute written
unconditionally was refused by the record's dispatch. The conditional form was the less-checked one.
Now the arm is a `PaintArm` on `SurfaceProps` — the one wrapper every component tag already carries —
and the wrapper composes it into the root node's paint rule, over whatever the body stated. No body
cooperation is asked for, so none can be forgotten. The precedence rule (a later arm wins over the
same name or the same exclusive family) moved to core with it, so a box's own arm and a tag's arm are
one implementation. `PropsWhen`, `GroupElement::when`, the reserved `<g when=…>` attribute and the
injected argument are gone. Two things fell out of the move and are worth keeping in mind: the rule
has to be resolved *under the node's paint observer* at reconcile (a condition reads a signal, and the
read is what subscribes the node — resolved outside an observer, the arm never comes back), and the
group's paint entries now keep write order and sort internally instead of being pre-sorted.

## p3 — worth doing, nothing blocks on it

**Registration cost, counted (2026-12-16).** The claim the design rests on is that the reactive lane
costs *nodes per domain*, not props, and it is now a count rather than an estimate:
`SubscriberRouter::counts()` is the router's own tables read back (`SubscriberCounts`), surfaced as
`engine.nodes().subscriber_counts()`. The numbers, from `axis_registration_counts.rs`:

- forty boxes with a live `fill` → **40 paint subscribers, 0 measure**; the one measure subscriber is
  the `<for>` around them (a children segment re-merges when a signal it reads moves).
- twenty live widths plus forty static boxes → **21 measure, 0 paint**: the static boxes cost nothing.
- two live paint props on one box → **1 paint subscriber**, not two.
- one `if @hovered { fill=… }` arm on a box → **1 paint subscriber**, on the box it paints.
- a view with no bindings → **1 in total** (the `<for>`), so the lane is opt-in end to end.

So the affordable unit is the node that is live *in a domain*, and a flip wakes only the nodes that
read the signal it wrote. The per-frame time of that is `riode-bench`'s number on a release build and
is not quoted here: a debug build's microseconds would be a number with no meaning.

- [!] 🔬 **The frame time, on a release build** — deferred, not dropped: the counts above settle
  *what* is registered, and `crates/bench/riode-bench` settles *what it costs per frame* on a real window.
  Running it needs the owner's tree and a release build (a `--release` build of the whole graph is
  hours of compilation and would poison the warm debug tree), which is why this is the one number
  still missing beside the counts.

**An instance is addressable from outside its header (2026-12-16).** `ref={handle}` now carries the
instance's *store*, not just its geometry and its events. One spelling everywhere: the attribute-key
pass maps `ref` to `bind_ref` before it asks whether a word is a Rust identifier, because `ref` is a
keyword and a component tag was the one place the taught spelling was refused. The handle is a deferred `Axes`: readable the moment the body that holds it
runs, resolved when the element binds, and honest in between (an unbound store answers "nothing
publishes this yet"). `ElementRef::axes()` hands the interface; `ElementRef::axis::<T>("valid")` is the
typed read.

```rust
#[axes]
struct FieldAxes { valid: bool }

#[component]
fn Field(#[axe(group)] axes: FieldAxes) -> impl IntoElement {
    let typed = use_signal(0usize);
    let valid = use_signal(false);
    expose!(valid = valid);                       // the interface is the body's own state
    view! { <g @=axes on:click={move |_| valid.toggle()} /> }
}

#[component]
fn Form() -> impl IntoElement {
    let first = use_ref();
    let second = use_ref();
    let (a, b) = (first.clone(), second.clone());
    view! {
        <col>
            <Field ref={first} />
            <Field ref={second} />
            // no signal of its own: the prop is derived from two children's axes
            <g w={move || {
                let both = a.axis::<bool>("valid").is_set() && b.axis::<bool>("valid").is_set();
                Into::<Sizing>::into(if both { 100.0 } else { 10.0 })
            }} />
        </col>
    }
}
```

Two halves had to land for that to be live rather than merely correct. **The read records its
reader**: a store resolving a published source is on a thread-local resolve stack, and any store read
underneath it registers it as a dependent — so `expose!(hovered = row.axis::<bool>("hovered")` is an
edge discovered by reading, not declared by an API, and an opaque closure is no obstacle. **The write
fans out**: `write_axis_bit` marks every node `Axes::watched_nodes()` answers with
`DirtyFlags::INTERACTION`, the fact rather than a domain, so each reader's own subscribers pick what
re-resolves. Before this a write reached exactly one node and every consumer of a republished axis
froze on its first answer.

`Axis<T>` is a `SignalRead<T>`, which is why `expose!` needs no axis-specific arm: an axis is
readable, so it is a legal source for the same reason a signal is.

One consequence was not optional. `hovered`, `pressed`, `focused`, `disabled` and `selected` are now
declared with their **off value** (`AxisSpec::default = Some(off)`): a momentary axis that does not
hold is off, not unknown, and the difference was a typed read of an unwritten `hovered` panicking —
turning "the pointer is elsewhere" into an incident, which is what republishing a momentary axis does
on its very first frame. `selected` still reports `Written` (the selection rule latches it at build);
the other four now report `Default`, and `crates/core/riode-devtools/tests/axis_report.rs` pins the
distinction that survives when both read `false`.

**A panel can read an interface (2026-12-16).** `Axes::report()` answers per declared name: the
kind, where the value comes from (`AxisSource::Published` for `expose!`, `Written` for a call-site
override or an engine latch, `Default` for `#[axe(default = …)]`, `Unbound` for nothing), and the
live flag when the axis is a boolean. The inspector samples it into `InspectedBox::axes`, beside the
`MANIFEST` it already read — so the panel lists a component's interface without a registry and without
per-component code. `Unbound` is the answer an author cannot get from the view: `if @hovered` is false
and *nothing feeds hovered* are the same frame. Two facts fell out and are pinned: the engine's own
`selected` is `Written` (the selection rule clears it at build) while `disabled` is `Unbound`, and a
`<g>` declares all five names whether or not anything happens to it. What is still the owner's is the
*drawing*: the panel paints from these fields, and a typed axis shows only that something answers —
an `Rc<dyn Any>` has no `Display`, and a blessed type list is the closed vocabulary this design
deleted.

## Where the design is written down

The reasoning behind the shape is in the git log (`docs(axe): an axis is a component's reactive output`).
Page work is queued in `documentation.md`. Nothing in this file is
outstanding: the interface can be declared, published, read, forwarded, addressed from outside its
header, and inspected by a tool, and each of those has a probe.
