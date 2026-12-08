# caveats.md — what was accepted rather than solved

Every item here is a shortcut, a claim that is weaker than it sounds, or a defect found while doing
something else. They are recorded because the alternative is rediscovering them: each one names the
tree, why it is that way, and what would retire it. Nothing here is a plan for a feature — the feature
files own those — and an item leaves this file when the code makes it untrue, not when it is re-read.

The flags, the tags and the item shape are `roadmap/status.md`'s. One extra convention: an item may
carry a **Claim** line, which is the sentence a commit message or a report said, so a later reader can
see where the overstatement came from.

## What stands verified (2026-12-16, this branch)

`cargo check --workspace --all-targets` is clean; `cargo test` over `riode-core`, `riode-elements`,
`riode`, `riode-input`, `riode-widgets` is **1109 passed, 0 failed**. The five spellings this turn
added are each pinned by a named probe: `component_box_gate_probe.rs` (a component-tag size arm),
`axis_default_probe.rs` (`#[axe(default = …)]`), `padding_part_probe.rs` (a live spacing part and an
arm on it), `gated_value_probe.rs` (a one-value prop's arm, and a size arm crossing the whole pipeline), `unstable_frame_probe.rs` (a frame that
cannot settle reports once). The four failures below are ones the probes do **not** cover, and none of
them is a regression from this turn's work.

Two sweeps back that up, and they are cheap enough to repeat. Every `*_probe.rs` and `*_tests.rs` named
in `roadmap/*.md` was checked to exist (one stale name found: `dsl-deferred.md`'s row credited
`exposed_condition_probe.rs`, which is gone — corrected to the file that pins the same behaviour today),
and every symbol the files lean on (`expose!`, `AxesGroup`, `Axis::is_set`, `Prop::{when,peek,combine}`,
`GroupElement::{gated,arm_or,arm_part}`, `SurfaceGate`, `report_unsettled`, the `GATED` flag) was
grepped. **Existence is not behaviour**: a probe file that contains the right test name can still assert
the wrong thing, so the sweeps say "nobody renamed a file out from under the ledger", not "the claim is
true".

## p1 — wrong today

- [ ] 🐛 **A static `overscroll` band never reaches the style** — `<g overscroll=40 />` and even
  `<scroll overscroll="12px" />` lay out with `style.overscroll == 0`. `GroupDef` has no `overscroll`
  field, so the only writer is the group-layout binding, and that binding exists only when some
  layout prop is live or a conditional arm writes layout. A viewport's rubber band therefore depends on
  something unrelated being animated.
  - Claim: `ea2e6ecb` says `finalize_scroll` "reads the band and writes it back through the field,
    which is where the `<scroll overscroll=…>` tag passes". It writes it back into the *builder*
    field, which this item shows is then dropped. Read that sentence as "the value survives up to
    `into_def`", nothing further.
  - Where: `dsl/group_def.rs` (no field), `elements/src/group/mod.rs` (`resolve_aux` is the only
    carry), `tree/binding.rs` (`update_group_layout` is the only writer of `style.overscroll`).
  - Gate: a probe that reads `nodes().with_arena(|arena, id| arena.get(id).style.overscroll)` for a
    purely static `<g scrollable overscroll=40>` and asserts 40. Verified wrong 2026-12-16 by exactly
    that read (it printed 0), so the probe is half-written already.
  - Verified: read the tree and ran the scratch probe; no assertion exists yet, which is why this is
    the first item rather than a landed fix.

- [ ] 🧱 **`cargo lint` has not run on this branch** — every commit this session used `--no-verify` on
  the owner's instruction ("we will fix lint after all tasks are complete"), so module boundaries, the
  250-code-line budget, responsibility headers and Clippy regressions on ~2000 changed lines are
  unmeasured. The tree already carries 70 `unnecessary qualification` warnings, two of which this
  session fixed in passing.
  - Why: the lint gate is the only thing that notices a module growing past its budget, and by the
    rule's own counting (blank and comment lines excluded) four files this branch edited are over 250
    code lines: `group/mod.rs` 1216, `reactive/prop.rs` 406, `runtime/scheduler.rs` 479,
    `dsl/surface.rs` 330, and `dsl/axis.rs` 300. Whether they are baselined is exactly the question
    nobody has asked since the gate stopped running.
  - Where: `docs/riode-lint.md` (R2), `.agents/skills/riode-lint.md`.
  - Gate: `cargo lint` exits 0 on the branch, and the two warnings this session introduced are gone.

- [ ] 🧭 **A conditional attribute has two doors, and nothing checks that a name uses the right one** —
  the schema carries `CONDITIONAL` (a `_when` twin exists) and `GATED` (the plain setter composes the
  arm) as separate bits on the same row, and the lowering picks the route from them. 18 `_when` twins
  and two `prop_when` remain; 24 names are migrated. If a name is marked `GATED` but its setter does
  not read `GroupElement::gate`, the arm is applied unconditionally and **nothing fails** — the
  condition is silently dropped.
  - Why: this is the one way the migration can produce a wrong frame instead of a compile error, and
    it is exactly the failure mode the two-door design was supposed to end.
  - Where: `elements/schema/src/lib.rs` (`GATED`), `macro-support/src/schema/group.rs`,
    `macros/src/engine/generic.rs` (the `property.gate` branch), `elements/src/group/mod.rs` (`arm_or`,
    `arm_part`).
  - Gate: `conditional_setters_probe.rs` grows a case per migrated name — an arm that is `never()` must
    leave the base standing — until deleting the `CONDITIONAL`/`GATED` distinction is possible. Today
    that file calls all twenty-four migrated setters but under `always()`, which only proves the call
    compiles; the *silence* of an inert arm is asserted for five names (`p`, `m`, `is_overlay`, `w`,
    `visible`, in the two probes below), so nineteen would pass with a setter that ignored the gate.
  - Verified: the flag semantics were read in all three files and the probe's coverage was counted, not
    extended.

## p2 — the shape is knowingly unfinished

- [ ] 🧱 **Three conditional-layout mechanisms still exist** — `Conditional<T>` lists (w/h/z/transform/
  x/y/visible), `conditional_layout` actions (~19 names: col/row/justify/items/place/gap*/clip/
  position/anchor/absolute/scroll*/flow_wrap), and `GroupPropEntry.active` for painted slots. Each has
  its own resolve path into the same snapshot. 38 names have left the middle one. A fourth exists on the
  component tag, where the surface states `w`/`h` through a `SurfaceGate` (the base is the body's, and
  only the reconcile can capture it) and every other value through `SurfaceProps::gated` — one table
  with a `Gate` column, so it is one door with two locks rather than two doors.
  - Why: while three exist, "how does an arm reach this prop" has three answers, and the painted
    slots' answer (`prop_when`) is the only one that never composes.
  - Where: `elements/src/group/mod.rs` (`type Conditional`, `conditional_layout`, `prop_with_condition`),
    `elements/src/group/shorthands.rs`.
  - Gate: `rg "conditional_layout|conditional_"` finds only the migrated shape; `conditional_setters_probe`
    is deleted with the setters it pins. The blockers for the middle one are recorded in `axes.md` —
    part/whole (`clip`, `gap`), side effects (`scrollable` implies `clip`), and the transition-gates
    reading of the `x`/`y` arm list as data.

- [ ] 🧭 **A composed prop erases `Prop::Context`** — `Prop::when` and the new `Prop::combine` collapse
  a context read into `Dynamic`, so a `Ctx<T>`-valued padding or arm resolves when the drain evaluates
  it instead of through node evaluation. Nothing refuses it, and the result is a value read against
  the wrong ancestors.
  - Why: `Context` is the one variant that must resolve against a node; composing it into a closure
    throws that property away, and the failure is a wrong value rather than an error.
  - Where: `core/src/reactive/prop.rs` (`when`, `combine`).
  - Gate: decide whether a composed slot may hold a context read at all — if not, `combine`/`when`
    panic (or refuse) on `Prop::Context` with a message naming the slot.

- [ ] ⚡ **An arm makes the whole field dynamic, including the parts around it** — `arm_part` and
  `arm_or` return `Prop::dynamic` whenever a gate is in force, so `p=4 if @pressed { p=16 }` evaluates
  a closure per group-layout drain and forces the binding to exist. The condition *is* live, so some
  closure is unavoidable; what is avoidable is the static base travelling through it.
  - Why: it turns every gated box into a per-frame evaluation, on a path (`update_group_layout`) that
    already compares eleven fields for change.
  - Where: `elements/src/group/mod.rs` (`arm_part`, `arm_or`, `resolve_aux`).
  - Gate: a measurement — build time and per-frame cost of a `g` with one gated spacing prop against
    one with the same value unconditional. Only worth doing if the difference shows.

- [ ] 🧭 **A deliberately panicking test can fail a neighbouring test** — the panic hook is process-wide,
  so a test that asserts the remedy for a panic (there are several, on purpose) records an incident that
  another test's engine can pick up; `a_clean_component_is_untouched_by_the_boundary` failed once this way
  and passed alone.
  - Why: the boundary's incident ledger is global by design (it is what a devtools panel reads), and the
    hook cannot know which engine a panic "belongs" to unless the panicking test is the only thing running.
  - Where: `core/src/runtime/panic/hook.rs`, `core/src/dsl/component_boundary_tests.rs`.
  - Gate: either the incident assertion reads its own engine's incidents only, or the panic tests run in a
    serial block with the ledger cleared between them. Nothing here is wrong today — it is a flake.

- [ ] 🧭 **`p` and `px` take different types, on purpose, and the page must say so** — `p` takes
  `IntoProp<Padding>` because its arity is the value, `px`/`py`/`pt`/… take `IntoProp<f32>` because a
  side is a length. A consequence: `px={signal}` reads a signal, while a live *whole* padding has to
  be a `Padding` producer (`p={move || Padding::all(space.get())}`) — `Signal<f32>` does not convert.
  - Why: `p=4` and `px=4` look interchangeable and are not; without the sentence a reader will write
    one and wonder why the other does not compile.
  - Where: `elements/src/group/shorthands.rs`, `core/src/reactive/prop.rs` (the `IntoProp<Padding>`
    impls), `documentation.md` (item queued).
  - Gate: the queued documentation item lands with the asymmetry stated.

- [ ] 🧭 **An axis default is rebuilt per group and cannot capture** — `#[axe(default = …)]` is compiled
  into a `fn` stored in a `const` spec, so the expression may not reference anything, and the value is
  constructed each time a group's handle is built. Fine for `false`, an allocation per declaration for
  anything owning one.
  - Why: the error a reader gets from a capturing default is a `const`-context error naming the
    generated function, which is not obviously about their default.
  - Where: `macros/src/axes_group.rs` (`defaulted_spec`), `core/src/dsl/axis.rs` (`Axes::declaring`).
  - Gate: the macro's error is given a `#[track_caller]`-style span on the expression, or the doc says
    "a default is a value, not a closure" — the second is cheaper and probably enough.

- [ ] 🧱 **`SurfaceGate` is one field per dimension** — `SurfaceProps` carries `width_when` and
  `height_when` as two `Option<SurfaceGate<Sizing>>`; a third gated dimension would be a third field,
  and the rest of the geometry table is still refused outright.
  - Why: this is the shape question `clunky.md`'s first item leaves open (per-slot gate versus one
    gated bag). Recording it here stops the next slot being added without that answer.
  - Where: `core/src/dsl/surface.rs`, `macros/src/engine/props.rs` (`geometry_gate_setters`).
  - Gate: `clunky.md`'s item is answered; this record goes with it.

- [ ] 🧱 **`IncidentKind` has no extension seam** — the enum is not `#[non_exhaustive]`, so adding
  `Unstable` (this turn) is a breaking change for any downstream exhaustive match.
  - Why: incident kinds are exactly the enum an app or an overlay renders, so it is read exhaustively
    by design; every future kind is then a major bump.
  - Where: `core/src/runtime/incident/value.rs`.
  - Gate: `#[non_exhaustive]` plus a `label()` (already total) so a matcher never has to name a kind it
    does not render.

## p3 — noted, nothing blocked

- [ ] 🧱 **The unsettled report is visibility, not a fix** — a frame that cannot settle is stopped at
  its budget and filed once, but the requeue keeps the loop alive: the frame pays 16 drain passes
  before layout (8 after) forever, and the incident's count grows each frame without limit. There is no
  damping and no throttle, and the same message is filed by both drains, so two different loops collapse
  into one row.
  - Why: "one row instead of silence" was the goal and it is met; a view that spins still spins, and a
    reader of the row cannot tell which of the two drains caught it.
  - Where: `core/src/runtime/scheduler.rs` (`report_unsettled`, both call sites).
  - Gate: a decision about what the engine does *after* the first report — deny the loop its passes for
    a frame, name the drain in the message, or both. None of it is needed to diagnose, all of it is
    needed to survive a bad app.

- [ ] 🧭 **`Prop<T>: Default` is a convention, not an invariant** — a blanket `Default` gives every
  prop "the value's own default stated", which is only honest where the field's merge treats that
  default as its identity (`Padding::ZERO`, `Margin::ZERO`). A future `Prop` field whose default is not
  its identity inherits a silent lie.
  - Why: the impl exists so a composing slot can start from nothing; misuse looks correct and reads
    nothing.
  - Where: `core/src/reactive/prop.rs` (`impl<T: Default> Default for Prop<T>`).
  - Gate: the doc comment (present) is the guard; a second user of the impl is the moment to reconsider
    it.

- [ ] 👁️ **No page was written for any spelling this branch added** — the five DSL changes are queued
  in `documentation.md` (component-tag size arms, `#[axe(default)]`, spacing parts and their arms, the
  live `overscroll`/`is_overlay`/`isolate_children`, and the unsettled report). Sixteen pages' worth of
  queue, none of it written.
  - Why: a spelling nobody documented is a spelling apps copy from the source, and the queue is the one
    place that says so.
  - Where: `roadmap/documentation.md`.
  - Gate: the queued items land.

- [ ] 👁️ **Nothing visual was checked** — no frame was rendered, captured or inspected for any of this
  branch's work, per the owner's standing rule that visual confirmation is theirs. Everything claimed
  here is an assertion over the tree, the compiled scene or the layout rects.
  - Gate: the owner's eye, on an app, for the spacing and gated-layout changes in particular — a
    precedence bug between `p` and `px` would look like a design choice.
