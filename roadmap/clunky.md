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
- **A mode takes an arm where it has a base to return to.** `if @open { absolute }` on a component tag
  is legal: the arm speaks the body's mode while it holds and states that base back when it does not
  (`SurfaceProps::position_when`). A ref cannot, because a handle is an identity rather than a value —
  `if @x { bind_ref=… }` is refused with a message that says so.
- **One length per slot, one type per arity.** `8` and a binding are accepted everywhere a length is
  (`w=8`, `p=8`, `pt=4`, `gap=8`); the *type* differs because the value does — `p` is a whole
  `Padding` (its arity is the value), a side is an `f32`, and `w` is a `Sizing`, which carries bounds
  a number cannot. Unifying them would either lose the bounds or put the arity in the setter's name.
- **`<vec fill>` takes a colour, and the container's `fill` takes a paint.** A path's paint is
  resolved per path in the scene (`DrawPath { fill: Color }`), so a gradient on a `<vec>` is a scene
  feature rather than a spelling; the tag says `Color` and a `Paint` is a type error at the call site.
- **An axis under a condition is legal on any container.** `<col if @wide { row gap=40 }>` states its
  own axis as the base and lets the arm override it; `gap` stays on the tag that owns the flow. The
  plain form (`<col row>`) is still refused.

## p1 — an app author meets it now

- [ ] 🧭 **A run's shape-time attribute is a value, so a condition on it has nowhere to land** — the
  *ink* lane is closed (2026-12-16): `color=` and `glyph-shadow=` on a run are now the same deferred
  entry `text:color=` / `text:glyph-shadow=` write, so one bound (`IntoProp`) serves the literal, the
  grammar word and the producer, and `color={sig}` re-paints through either spelling
  (`leaf.rs::the_plain_colour_setter_is_the_deferred_entry`, `live_paint_probe.rs::live_run_ink`).
  What is still a plain value is everything the *shaper* reads — `fs`, `fw`, `lh`, `ls`, `align`,
  `wrap`, `max_lines`, `variations`, `features`, `family`, `split`, `mask` — because re-reading one
  of those means re-shaping the run, and the leaf's binding lane reports PAINT only.
  - Why it is not closed by a marker: a paint-frame entry that writes `config.size` would paint the
    old glyph run at a new size. The missing piece is a *dirt answer*, not a second setter.
  - What the ink half cost, recorded because it is the shape the rest will follow: `color` and
    `text_shadow` are no longer `TextElement` fields (a field and an entry for one attribute is the
    trap again), so the builder's ink is asked with `resolved_config()`, and `base_config()` is the
    same run before the entries.
  - Where: `elements/src/text/{setters.rs,mod.rs,leaf.rs}` (`paint_dynamic`, `update_paint_bindings`),
    `tree/binding.rs` (`update_primitive_paint`), `runtime/scheduler.rs:371` (a boolean becomes
    `PAINT` only), `text/config.rs` (`TextShapeParams`, which already lists exactly the shape inputs).
  - Gate: `fs={sig}` re-shapes — the run's layout and its glyph run both move — and
    `if @x { fs=… }` compiles on a tag that declares axes.
  - Design, in two pieces and both structural rather than a per-attribute check: (1) the leaf answers a
    three-valued `LeafDirt` (`None`/`Paint`/`Shape`) instead of a bool, and the scheduler turns `Shape`
    into `MEASURE | LAYOUT | PAINT` — one line where the boolean is read today; (2) the leaf decides by
    comparing `TextShapeParams` before and after the entries are applied, which is the shaper's own
    input list rather than a second one written beside it.
  - Needs: a run to declare axes at all before a condition can be written on a `<text>`
    (`axes.md`'s `<text>` row: none today; an editable run's `focused` is the first name).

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
## p3 — worth doing, nothing blocks on it

Nothing open. Three items left this section on 2026-12-16 by being *decided* rather than fixed, and
the decisions are in **Decisions that bind** above: one length type per arity (`p`/`pt`/`w` already
take `8` and a binding), `<vec fill>` staying a `Color` while the container's `fill` is a `Paint`, and
`attach` as the third entry point — the last is page work and moved to `documentation.md`.
