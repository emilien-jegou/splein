# signatures.md — what a call site is allowed to look like

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

The rules this file implements, in the order they bite:

1. **No public function takes more than three unnamed arguments.** Past three, nobody can read the
   call without the signature open beside it.
2. **No unnamed boolean, `Option`, or slice.** A `true` at a call site is a comment that was never
   written; `None` means something different in every slot.
3. **Prefer a chain off a value to a page of arguments.** The house precedent is
   `r.viewport_progress().map(|v| v >= 0.3).once()` — one subject, then methods that name what
   they change.
4. **A macro may shorten a spec; it may not be the only spelling.** The grammar layer owns the
   string form (`grammars.md`, closed 2026-12-09); every one of them has a Rust-side builder or
   `FromStr` beside it.
5. **The house builder is `bon`** — `#[builder]` on a function, `#[bon]` on an `impl` — and for a
   `#[component]` the builder is already generated (`{Component}PropsBuilder`). A hand-rolled builder
   is the fallback, not the first reach.

`.agents/coding-style.md` §2 states rules 1, 2, 3 and 5 as house style. This file is the work that
makes the codebase true against them. **The gate is not here** — rules 1 and 2 are enforced by the
lint's practices rule (`docs/riode-lint.md`), which baselines every wide signature and refuses new
ones; this file is the redesign that makes the baseline reachable.

Where the census stands: **115** public functions still take a bare `bool`/`Option`/`&[T]`/`Vec<T>`
or sit over three positional arguments, down from 121 when the file was last counted. Each landed
redesign is in the git log; what remains is two calls the tree cannot make on its own, and the
baseline holds the rest from growing.

## The rule

- [!] 🧭 **The D-Bus triple is a value, not three arguments.** *(Deferred 2026-12-09: the four
  sites are two `subscribe`/`subscribe_conn` pairs, and the object manager wants a
  `(destination, path)` pair while the property group wants the triple — so "the address" is two
  types, not one, and an internal toolkit crate does not pay that back. Revisit if a third head
  appears.)* The last survivor of the record sweep: `(destination, path, interface)` is re-spelled at
  four call sites (`dbus/src/{object_manager,property_group}.rs`), and two of those four differ only
  by the fourth argument.
  - Why: three strings that must agree, spelled four times, is the shape that produces a call to the
    wrong interface — and the compiler cannot tell `interface` from `path`.
  - Where: the four call sites; `ObjectPath<'static>`/`InterfaceName<'static>` already exist in
    `zbus::names`, so the value is `BusTarget { destination, path, interface }`.
  - Gate: the triple appears in one struct and one constructor; no call site passes three strings.

- [!] 🧭 **Marker methods for the flags a builder is going to carry anyway.** *(Deferred 2026-12-09:
  Rust cannot overload, so emitting `.trap()` beside `.trap(bool)` is not an addition but a
  replacement, and the setter is generated for every bool prop of every component. The call sites in
  this tree use the tag form (`<FocusScope trap …>`), so the breakage is elsewhere: a third-party
  builder. It needs the owner's call on whether `.trap()` replaces `.trap(true)` outright or arrives
  as `.trap_on()` beside it.)* A `#[prop(default = false)]` boolean field currently generates
  `fn trap(&mut self, trap: bool)`; four of them in a row is how `FocusScope` reads today.
  - Why: the argument exists only because the generator had nowhere else to put it.
  - Where: `riode-core/macros/src/engine/props.rs` (the setter emitter), consumers are every
    component with a bool prop.
  - Gate: no generated setter takes a `bool` named after itself; a conditional call site still reads
    as one line.

  ```rust
  // before — four booleans in a row, each one a comment nobody wrote
  let scope = FocusScope::builder().trap(true).restore(true).wrap(false).build();

  // after — the flag is the method; the conditional form keeps its place
  let scope = FocusScope::builder().trap().restore().wrap_if(wrapping).build();
  ```

## Decisions that bind

- **The positional form is not deprecated, it is demoted.** A generated constructor keeps working; it
  stops being what the prelude, the docs and the examples show.
- **A `bool` parameter is a design smell only when the call site cannot name it.** `set_paused(true)`
  is fine; `focused(true)` next to `mode` and `window_active` is not.
- **An `Option` parameter means "unset" only if the type says so.** Where `None` carries a feature
  switch, it becomes an explicit enum or a marker method — never a silent branch.
- **A slice parameter is a type that has not been written yet.** `&[f32]` snap points, `&[f32]` node
  volumes and `&[String]` tray addresses each have a name; using it also gives the length contract
  somewhere to live.
- **The value the arguments belong to is the value the function takes.** Two landings of this rule are
  the shape to copy: a timeline entry takes a `Segment` (from, to and the motion between) instead of
  three loose arguments, and a scroll release takes a `Release` (regime, offset, speed, λ) instead of
  four. Both were readable only with the signature open, and both had a stale-velocity bug waiting in
  the gap the loose form left.
- **Signature churn is not free:** every rename here touches call sites, so a change rides the item
  that needs it, never a sweep of its own.
