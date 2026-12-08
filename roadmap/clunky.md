# clunky.md — the DSL and external API, as a reader meets it

What a person writing an app hits: spellings that mislead, capabilities the framework should have and
does not, and errors that name the wrong thing. Each item is small enough to land alone; the ones
marked `[PENDING]` need the owner's call before they can be written.

The axes half of the DSL has its own file: `axes.md`, in this folder. Items here that depend on it say
so under `Needs`.

Flags: `[ ]` open · `[?]` unverified · `[!]` deferred · `[PENDING]` awaiting an owner decision. Each
item carries a priority: `p1` is "an app author meets this today".

## Decisions that bind

- **A retired spelling is deleted, not deprecated.** The tree is in alpha; `material`/`overlay`/`effect`
  already hard-error, and every other survivor follows them.
- **A prop is a binding.** A raw value is a `Prop::Static`; a handle carries reactivity. A component
  body passes, it does not read.
- **Conditionality belongs to the binding, not the assignment.** `if @x { p=v }` must lower to a
  conditional *value*, so an optional prop becomes `Some`, not "never written".
- **One slot, one trait.** A prop slot takes one type and every source converts into it through a `From`
  the type already has; no per-slot impl list, no source×handle matrix.
- **Kebab is the attribute spelling,** including for named props and `@` names.
- **An element and a component are one concept.** A tag is a builder with a props type; liveness and
  hook scope belong to the props type, not to the casing.
- **`src` is the only image source name.**

## p1 — an app author meets it now

- [ ] 🐛 **Only `w` and `h` have a gated form on a component tag, and no other surface setter does** —
  `if @open { w=320 }` works now (landed 2026-12-16: the arm carries a gate the box applies to its own
  layout, so an inert arm states nothing and the body's own `w` survives — probe:
  `component_box_gate_probe.rs`). The rest of the geometry table still refuses in its conditional form:
  `if @open { m=8 }`, `if @open { absolute }`, `if @open { x=0 }` are compile errors naming the box.
  - Why: a size is the arm a reader reaches for first, and a size is what landed; spacing and placement
    are the same sentence with a different slot, so the refusal now reads as a leftover rather than as a
    rule. The reason it was refused at all — "the box belongs to the component's body" — is gone for
    `w`, and nothing distinguishes `m`.
  - Where: `macros/src/engine/props.rs` (`geometry_gate_setters` is the two-row table; the refusal loop
    beside it covers the other thirteen names), `dsl/surface.rs` (`SurfaceGate` is `Sizing`-shaped, one
    per dimension).
  - Gate: `<Comp if @open { m=8 } />` relayouts the component's box, per frame, with the body's own
    margin back when the arm goes inert.
  - Needs: **not a longer table — the same refactor the element side is blocked on.** A component tag's
    surface is `SurfaceProps`, and there `w`/`h`/`x`/`y`/`z`/`presence` are `Prop`-shaped while
    `margin`, `position` and `anchor` are plain values (`Option<Margin>`, `Position`, `Option<Anchor>`)
    that the reconcile *writes once*. An arm is only live where the slot is: `w` is, because the reconcile
    hands the node a measure rule that reads the gate per frame (`surface.rs`'s `gated`, `stated_rule`);
    `m` would have to be, and there is nothing to hand. So `if @open { m=8 }` needs a live margin rule in
    the node's bindings, which is the same missing piece that blocks `clip`/`gap`/`justify` on the element
    side (`axes.md`, and item 126 here): *a layout slot the binding store can re-resolve*. One refactor
    closes both; a `SurfaceGate` per slot would paper over it with six more fields and still write `m`
    once. The vacuous shape when it does land: the surface's slots become props, the arm becomes
    `Prop::when` on the slot, and `SurfaceGate` and the two `*_when` fields disappear.

  ```rust
  // today
  <Comp if @open { w=320 } />        // ✓ the box takes the arm's width
  <Comp if @open { m=8 } />          // ✗ `m` is the box's, and the box is the component's own
  <Comp if @open { absolute } />     // ✗ same refusal
  // after
  <Comp if @open { m=8 } />          // ✓ the same sentence, a different slot
  ```

- [ ] 🧭 **A text leaf's own attribute has no conditional form** — `color`, `fs`, `wrap`,
  `max_lines` and the rest are *setters* on the run builder: they take a value once, at build. Only
  the named properties (`text:color`, `text:text_shadow`) are deferred entries that re-apply, so a
  conditional write on a run only exists for those two, and `if @active { color=… }` is refused with
  a message naming the spelling it wanted.
  - Why: this is the axis lane in one tag. `<text color={sig}>` reads as live and is not — `color`
    takes a value, not a `Prop` — while `text:color` is. Two spellings that look like the same
    attribute differ in reactivity, which is exactly the trap `clunky.md` exists to close.
  - Where: `elements/src/text/setters.rs` (25 setters, `impl Into<T>`), `text/mod.rs:266`
    (`prop`), `text/props.rs` (the two `TextViewProp` impls).
  - Gate: a leaf attribute written with a signal re-paints, and `if @x { color=… }` compiles.
  - Needs: a decision on the end state — leaf properties become markers carrying a `Prop` value
    (`TextViewProp` gaining the value type, the setters becoming sugar over `prop::<…>`), which is
    what `axes.md`'s `Prop<T>` unification does for the group and component lanes. **The namespaced
    half landed 2026-12-16** (`text:color` inside `if` compiles and re-applies); **its `view!` proof
    went with the caller-published attributes** (`a_conditional_run_prop_is_the_named_spelling`
    deleted 2026-12-16): a run declares no axes, so nothing can drive an arm on a `<text>` at all —
    the runtime half stays pinned through `prop_when::<text_color>` on the builder. The setters and
    the missing axes are what remain.

## p2 — the shape is wrong, the work is larger

- [ ] 🧭 **A component's dispatch macro leaves crate-root scope** — `#[macro_export] macro_rules! Card_attr`
  means two components named `Card` in two modules collide crate-wide, and `<module::Card>` is refused, so
  there is no workaround.
  - Why: a per-module `Card` is not a hypothetical; a documentation gate cannot compile sixty pages that
    each open with `Page` without renaming every item.
  - Where: `riode-core/macros/src/engine/props.rs`, `engine/ast.rs`.
  - Gate: two `Card`s in one crate compile.

- [ ] 🧭 **An element and a component are one concept** (owner's call, 2026-12-16) — both end at `Element`,
  and what differs — liveness and hook scope — is decided by which macro built the builder; the casing
  rule, the crate-root macro, the refused path-qualified tag and the component-only `*Props` all follow.
  - Why: the split is invisible at a call site and costs four constraints.
  - Where: `engine/ast.rs` (`element_expr`), `engine/generic.rs`, `riode-core/src/dsl/component.rs`.
  - Gate: a hand-written builder and a `#[component]` are interchangeable at a tag.
  - Needs: items 1 and 2.
  - Progress 2026-12-16: the *interface* half is one mechanism already — `<g>` declares its five states
    with `#[axes] struct GroupAxes`, exactly as a component declares its own, and `AxesAccess` gives
    both a group type a call site can read. What is still two spellings is the tag: an element tag is
    a lowercase name lowered to a builder call, a component tag is a capitalized name lowered to a
    record.

- [PENDING] 🧭 **The editable run's `on_input` is the last handler with a shape of its own** — an element's
  `on:` setter and a component tag's surface setter both take one generic closure now (the return
  type decides whether the event continues), but `TextElement::on_input` still takes
  `impl Fn(&str)`, so the one control that *edits* is the one that cannot say it took the key.
  - Why: it is the last place a handler has a weaker contract than its neighbours. The flag is on the
    item because "cannot cancel" has two readings and only one of them is cheap: the callback runs from
    `leaf.rs`'s `notify`, *after* the text has been written, so a `Propagation` return can govern
    whether the key is also offered to the app — it cannot un-write the edit. Either that is the
    meaning (a run stops the app's shortcut once it has taken the byte, which is what an editor
    wants), or the handler has to run before the write, which is a different call site.
  - Where: `riode-elements/src/text/{setters.rs,leaf.rs,config.rs}` (`TextInput`), `input/text_input.rs`.
  - Gate: `on_input` returns a `Propagation`, and a Ctrl-key a focused run consumed does not also
    fire the app's shortcut.

- [ ] 🧭 **A stored handler is forwarded by calling it, not by passing it** — a handler is a prop you
  can hold (`#[props(default_namespace = "on")] struct Listener { click: Option<Handler<ClickInfo>> }`),
  and nothing in handler position takes one: `on:click={state.on_close}` is a type error, and the
  forwarding spelling is a closure that calls it (`on:click={move |e| (state.on_close)(e)}`).
  - Why: this is the one asymmetry left in the handler story, and it is a language limit rather than a
    choice worth documenting as one: `Handler<T>` cannot implement `Fn` (closure-trait impls are
    unstable), and a blanket `impl<F: Fn(&T) -> R> IntoHandler<T> for F` cannot coexist with
    `impl<T> IntoHandler<T> for Handler<T>` because coherence will not accept the negative reasoning.
  - Where: `riode-core/src/input/handler.rs`, `group/handlers.rs` (the `R: Into<Propagation>` shape).
  - Gate: either a decided spelling that takes a stored handler without a wrapper closure, or a
    documentation line stating the closure form beside the prop.

- [ ] 🧭 **Five types for one length collapse into one** — `Sizing` for `w`/`h`, `Padding`/`Margin`/`Gap` for
  the shorthands, and `impl Px` for every side, min/max and `gap_x`/`gap_y`, which is the only one with
  neither grammar nor liveness.
  - Where: `foundation/{sizing,spacing}.rs`, `dsl/prop.rs` (`Px`).
  - Gate: `p=8`, `pt=4` and `w=8` take one type, and every one of them accepts a binding.
  - **Padding and margin landed 2026-12-16**: `p`, `px`, `py`, `pt`, `pb`, `pl`, `pr` are parts of one
    `Prop<Padding>`, and `m`/`mx`/`my`/`mt`/`mb`/`ml`/`mr` the same over `Prop<Margin>`, so a part may be live (`p={move || Padding::all(space.get())}`, `px={signal}`) and
    merges with the parts around it. Two shape decisions came out of it and apply to margin/gap next:
    `p` takes `IntoProp<Padding>` because its arity *is* the value (the grammar builds a `Padding`),
    while a side takes `IntoProp<f32>` because a side is a length — so a live whole-padding is a
    `Padding` producer rather than a number; and an arm composes by *identity* (`Padding::ZERO`), never
    by a fabricated zero side. `gap` is the next candidate and is shaped differently: `gap_x`/`gap_y`
    are `Option<f32>` axes of one `Gap`, so a part merges *beside* its sibling rather than inside one
    value — that part/whole question is the one to answer before it moves.
  - Needs: item 1, and the same refactor `axes.md`'s `*_when` deletion is blocked on — every layout
    slot becoming a `Prop`. Padding and margin are *merging* shorthands (`p=8 px=4` is one
    `Padding`), so a binding per part composes through a merge rule rather than one `Prop<Padding>`
    per name; that merge is the piece to design before any of the five types moves.

## p3 — worth doing, nothing blocks on it

- [ ] 🧭 **`<vec fill>` is a `Paint`, not a `Color`** — the same attribute name is a different type per tag,
  so `fill="linear-gradient(…)"` is a container spelling and a vector error.
  - Where: `riode-elements/src/vector.rs:108`.
  - Gate: one `fill` grammar on every tag that paints.

- [ ] 🧭 **`attach` is named as the third door** — an element takes props, children, and a `Behavior`; only
  the first two are described anywhere.
  - Where: `riode-elements/src/group/mod.rs` (`attach`), `01ViewMacro.mdx`.
  - Gate: the page names the three entry points and shows one of each.

