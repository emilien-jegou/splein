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
- **An element and a component are one concept at the interface, and two spellings at the tag — the
  casing stays.** `view!` reads a lowercase tag as an element builder and a capitalized one as a record
  (`ast.rs:154`), because a proc macro sees tokens and not types: it cannot ask whether `Card` is a
  builder, so the *case* is the only signal available. What the item asked for is delivered where it can
  be: both are `Element` at the end, liveness and hook scope belong to the props type rather than the
  case, and `<g>` and a component declare their axes the same way (`#[axes]` + `expose!`). Renaming the
  rule would cost a large refactor and buy a call site nothing.
- **An event is a member of `on`, and the run's edit callback is one.** It is spelled `on:input` — a
  member of the same namespace as `on:click`, with a payload (`InputInfo { text }`) — and a flat
  `on-input` is refused by name, because a flat event name resolves by name-mangling alone and so can
  never tell an author which events exist.
- **A handler is not styling, so `text:` carries none.** The `text:` namespace is "the runs I own"
  and carries *values* (`text:fs`, `text:color`, …); an event belongs to the tag whose state it
  reads, so a run's `on:input` is written on the `<text>` itself and `text:on-input` is refused with
  the member list. A container that wants a run's edit as its own event is a component with a prop
  (`riode-widgets`' `Input`).
- **An edit callback is a notification, not a filter.** The edit has landed and the key was consumed
  before `on:input` runs; the app's own key handlers run *before* the focused run writes
  (`dispatch_key` walks them first and stops at the leaf only when it consumed). So there is nothing
  left to cancel — refusing a keystroke is declarative (`max-chars`, `single-line`) or an `on:key`
  handler. That is why the item sat `[PENDING]`: the question presumed a choice that the routing had
  already made.
- **A component tag's dispatch macro is crate-root scope, and that is a language limit.** The macro is
  named after the component (`Card_attr`) and `macro_rules!` cannot be namespaced per item — `pub macro`
  is nightly-only — so two components called `Card` in one crate collide and a path-qualified
  `<ui::Card>` cannot name its dispatcher. The rule an author lives with: a component's name is unique
  in its crate; a crate that needs two takes one into another crate. Recorded rather than fixed
  (2026-12-16) because the fix is a language feature, not a spelling.
- **A stored handler is forwarded by calling it.** `Handler<T>` cannot implement `Fn` (closure-trait
  impls are unstable), and a blanket `impl<F: Fn(&T) -> R> IntoHandler<T> for F` cannot coexist with
  `impl<T> IntoHandler<T> for Handler<T>` — coherence refuses the negative reasoning — so
  `on:click={state.on_close}` is a type error and the forwarding spelling is
  `on:click={move |e| (state.on_close)(e)}`. The page says so beside the prop (queued in
  `documentation.md`).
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
