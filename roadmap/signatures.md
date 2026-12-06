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
makes the codebase true against them: the rule was 5+ arguments and unenforced, so 84 functions sit
over the current three. **The gate is not here** — rule 1 and rule 2 are enforced by
`roadmap/lint.md`'s practices rule, which baselines the 84 and refuses new ones; this file is the
redesign that makes the baseline reachable.

The positional component constructors landed 2026-12-09: `ScrollView`, `Focusable` and `FocusScope`
lost their file-level `#![allow(clippy::too_many_arguments)]` — the allow sits on the generated
constructor with the reason — `ScrollView` documents the tag and the builder as the two spellings, and
the prelude exports `ScrollViewPropsBuilder` beside `ScrollViewProps` so the by-hand form is reachable
without a `view!`.

The flag sweep landed 2026-12-09: every `bool` setter names its parameter `on` (`clip`,
`scrollable`, `selectable`, `italic`, `reduced_motion`, `allow_repeat` had `c`, `s`, letter-for-method
or a restatement of the method's own name), and `use_layout_id`'s discarded `_spring` went with the
hook it belonged to.

The constructor minimum landed 2026-12-09: `Transition::ease(d)` is linear, the curve is a chain
(`.out_cubic()`, `.in_out_quint()`, …), and `ease_with(d, ease)` is the inner form the macro emits —
59 call sites stopped naming `Ease::Linear`. The hook half of that call is `roadmap/hooks.md`.

The census, from the tree: **84** public functions took more than three positional arguments, **114**
take a bare `bool`/`Option`/`&[T]`/`Vec<T>` at three arguments or fewer, and **34** of those have a
parameter whose meaning cannot be recovered from the call site. None of this is hidden — one file
carries `#![allow(clippy::too_many_arguments)]` and admits it. One is gone: `use_drag_value`, the
five-argument drag hook with zero call sites, is now `use_drag(spec)` with the spec built by `drag!` —
which is the shape every item below repeats, and the reason it went first.

## The rule

- [ ] 🧭 **The timeline segment is a `Tween`, not three loose values.** *(Landed 2026-12-09:
  `ExitRun::start`/`start_entered` take a `Base` — the captured composite and declared transform as
  one value — so four positional parameters became three, and the `Option<Chain>` that silently
  toggled the fade can no longer be passed without its transform. `Transition::playback(from, to)`
  was already ambient; the item's `playback(runtime, from, to)` claim was stale. `at`/`::stagger`
  carry `#[builder]`, so the named spelling exists.)* What is left is the one the builder cannot
  fix, because the values are read positionally inside the body: `TimelineBuilder::at`/
  `::stagger` take `from`, `to` and a `Transition` that name the same three things a `Tween` does.
  Either they take the `Tween` or the three stay — and the second is only honest if the item says
  so.
  - Why: three parameters that always travel together are one value the type could check.
  - Where: `anim/timeline_seq.rs:66,115`; `Tween` (`anim/tween.rs`) already owns `from`/`to`/ease.
  - Gate: one of the two is written down — the `Tween` argument, or the refusal, with the reason a
    builder cannot state it.

- [!] 🧭 **The D-Bus triple is a value, not three arguments.** *(Deferred 2026-12-09: the four
  sites are two `subscribe`/`subscribe_conn` pairs, and the object manager wants a
  `(destination, path)` pair while the property group wants the triple — so "the address" is two
  types, not one, and an internal toolkit crate does not pay that back. Revisit if a third head
  appears.)* The last survivor of the record sweep: `(destination, path, interface)` is re-spelled at four call sites
  (`dbus/src/{object_manager,property_group}.rs:54,77,53,79`), and two of those four differ only by
  the fourth argument. *(The other three sites are done — `Notification::new` takes
  `NotificationFields`, `RawImage::validated` takes the record it validates, and
  `ShellPaths::from_homes` takes `HomeOverrides`, which also absorbed `with_config_home`. The
  practice count fell from 125 to 122 wide functions.)*
  - Why: three strings that must agree, spelled four times, is the shape that produces a call to the
    wrong interface — and the compiler cannot tell `interface` from `path`.
  - Where: the four call sites; `ObjectPath<'static>`/`InterfaceName<'static>` already exist in
    `zbus::names`, so the value is `BusTarget { destination, path, interface }`.
  - Gate: the triple appears in one struct and one constructor; no call site passes three strings.

- [!] 🧭 **Marker methods for the flags a builder is going to carry anyway.** *(Deferred 2026-12-09:
  Rust cannot overload, so emitting `.trap()` beside `.trap(bool)` is not an addition but a
  replacement, and the setter is generated for every bool prop of every component. The call sites
  in this tree use the tag form (`<FocusScope trap …>`), so the breakage is elsewhere: a
  third-party builder. It needs the owner's call on whether `.trap()` replaces `.trap(true)`
  outright or arrives as `.trap_on()` beside it.)* A `#[prop(default =
  false)]` boolean field currently generates `fn trap(&mut self, trap: bool)`; four of them in a row
  is how `FocusScope` reads today. The generator can emit `.trap()` (no argument) and
  `.trap_if(cond)` beside it, which removes the boolean at the call site without losing the
  conditional form.
  - Why: the argument exists only because the generator had nowhere else to put it.
  - Where: `riode-core/macros/src/engine/props.rs` (the setter emitter), consumers are every
    component with a bool prop.
  - Gate: no generated setter takes a `bool` named after itself; a conditional call site still reads
    as one line.

## Where it hurts most

The ten offenders whose call site is unreadable today, with the host each fix should use. This table
is the work order for the items above.

| Site | Args | Fix | Host |
| :-- | --: | :-- | :-- |
| `ScrollView` (`scroll/view.rs:27`) | 17 | builder is generated; stop advertising the fn | `ScrollViewPropsBuilder` |
| `Focusable` (`focusable.rs:29`) | 13 | same, and the four `Option`s become named setters | `FocusablePropsBuilder` |
| `Notification::new` (`notification.rs:42`) | 11 | record argument | `Notification` itself |
| `FocusScope` (`focus_scope.rs:26`) | 9 | four marker methods, then the builder | `FocusScopePropsBuilder` |
| `RawImage::from_hint` (`types.rs:66`) | 7 | take the wire struct it is unpacking | `ImageHint` |
| `TimelineBuilder::at`/`::stagger` (`timeline_seq.rs:66,115`) | 6 | one `Tween` value instead of `from`/`to`/`transition` | `Tween` |
| `settle_target` (`scroll/snap.rs:120`) | 5, ends in `&[f32]` | the slice becomes a type | `ScrollMotion` |
| `ShellPaths::from_homes` (`paths.rs:34`) | 5, four `Option<String>` | record with named fallbacks | `ShellPaths` |
| `ring_material` / `ring_shows` (`ring.rs:28,16`) | 5 / 3, two booleans | one `FocusVisibility` value | `SelectionTheme` |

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
- **Signature churn is not free:** every rename here touches call sites, so a change rides the item
  that needs it, never a sweep of its own.
