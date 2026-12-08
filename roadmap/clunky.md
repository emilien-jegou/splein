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

- [ ] 🐛 **Two surface names still refuse their conditional form: `absolute` and `bind_ref`** —
  every *value* on a component tag carries an arm now (2026-12-16): `w`/`h` through a gate the box
  applies to its own layout, `m`/`mx`/`my`/`mt`/`mb`/`ml`/`mr` as parts of one live `Prop<Margin>`, and
  `x`/`y`/`z` through the pose the box already re-resolves. What is left is a *mode* (`absolute`) and a
  ref, and both refuse with a message that says so.
  - Why: the refusal was never about those two names — it was that a component's surface wrote its
    slots once. `margin` moving to a rule (`DynamicBindings::margin`, drained by `update_group_layout`)
    is what closed the honest half: `if @open { m=8 }` merges over the body's margin per frame and
    withdraws with no rebuild (probe: `component_margin_arm_probe.rs`, both directions).
  - Where: `dsl/surface.rs` (`SurfaceProps::gated`, `arm_part`, `arm_or`, the margin rule),
    `macros/src/engine/props.rs` (`Gate` is a column of the one surface table — `None`/`Size`/`Arm` —
    and `geometry_gate_setters` generates the gated setter from the same body the plain one uses).
  - Gate: `if @open { absolute }` either becomes an arm the box can withdraw, or the message keeps
    saying why a layout mode is not one. It needs the same question answered on the element side
    (`clip`/`gap`/`justify`), which is `axes.md`'s p2.
  - **Still two mechanisms, deliberately, and now one column.** A size's base is what the component's
    own body stated, which only the reconcile can capture, so `w` hands the node a gated rule
    (`SurfaceGate`, `width_when`); every other name states a value over the caller's own base and
    composes the prop. `SurfaceGate` would disappear if a size's base could be captured into a prop at
    build time, which it cannot — the box does not exist yet.

  ```rust
  // landed — a value on a component tag takes an arm, and an inert arm states nothing
  <Comp if @open { w=320 } />                 // the box's own size while inert
  <Comp if @open { m=8 } if @open { mt=16 } /> // parts merge over the body's `m`
  <Comp if @open { x=4 } />                   // the pose the box already re-resolves
  // still refused, with a message that names why
  <Comp if @open { absolute } />              // a layout mode, not a value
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

- [ ] 🧭 **A `<g>` can switch axis but cannot state a spacing, so the two cannot be written together** —
  `if @open { col } if !@open { row }` on a `<g>` compiles (an AXIS row is legal *conditionally*), and
  `gap` is refused on `<g>` outright ("`gap` states how a container's children flow, so it belongs to
  `<col>`/`<row>`"), including inside an arm. So a box that picks its axis from an axis of its own has no
  way to state the gap for each arm: the `<col>`/`<row>` tag is the only place `gap` lives, and it
  refuses a contradicting arm ("`<col>` already states its main axis; drop `row`").
  - Why: these two rules were written independently — one protects `<g>` from claiming a flow, the other
    protects `<col>` from being contradicted — and each is reasonable alone. Together they make the one
    thing an axis arm is *for* (a box whose flow follows its state) unwritable.
  - Where: `macros/src/engine/generic.rs` (`reject_flow`), `macro-support/src/schema/group.rs`
    (`AXIS` rows).
  - Gate: one spelling lets a box state its axis and its gap per arm. The likeliest shape is to let
    `<col>`/`<row>` accept an axis arm that *replaces* their own (`<col if @wide { row gap=40 }>`), since
    the tag is already the flow's owner and "the tag states the base, an arm overrides it" is the rule
    every other prop follows.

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

