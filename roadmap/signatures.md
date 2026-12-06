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
4. **A macro may shorten a spec; it may not be the only spelling.** `roadmap/grammars.md` owns the
   string form; every one of them has a Rust-side builder or `FromStr` beside it.
5. **The house builder is `bon`** — `#[builder]` on a function, `#[bon]` on an `impl` — and for a
   `#[component]` the builder is already generated (`{Component}PropsBuilder`). A hand-rolled builder
   is the fallback, not the first reach.

`.agents/coding-style.md` §2 states rules 1, 2, 3 and 5 as house style. This file is the work that
makes the codebase true against them: the rule was 5+ arguments and unenforced, so 84 functions sit
over the current three. **The gate is not here** — rule 1 and rule 2 are enforced by
`roadmap/lint.md`'s practices rule, which baselines the 84 and refuses new ones; this file is the
redesign that makes the baseline reachable.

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

- [ ] 🐛 **A parameter nobody reads, and a builder that restates its own name.** Two shapes of the
  same bug. `use_layout_id(id, target, handle, _spring)` (`dsl/layout_id.rs:53`) takes a `Spring` it
  throws away — the reader passes a value that does nothing (`roadmap/hooks.md` deletes this hook
  outright; if it survives, it loses the argument). And a dozen builders take a boolean
  named after the method: `MotionConfig::reduced_motion(reduced)` (`dsl/motion_config.rs:43`),
  `Binding::allow_repeat(allow)` (`riode-input/src/keymap.rs:41`),
  `GroupElement::clip(c: bool)` (`group/mod.rs:577`) and `scrollable(s: bool)` (`:794`) with
  single-letter parameters, `TextProps::selectable(s: bool)` (`text/setters.rs:80`),
  `Direction::from_rtl(rtl)` (`toolkit-intl/src/locale.rs:158`) where two constants would remove the
  argument entirely.
  - Why: a discarded argument is worse than an ugly one — it teaches the reader that the parameter
    matters. A `bool` that restates its own name is the reason the rule above exists.
  - Where: the sites above; `#[deny(unused_variables)]` does not catch `_`-prefixed parameters, which
    is why these survive.
  - Gate: no public function has a parameter it never reads; no builder method takes a `bool` whose
    name is the method's name; `use_layout_id` loses its fourth argument or honours it.

- [ ] 🧭 **Chain after the value instead of piling arguments onto it.** The precedent works and the
  exceptions are the page-of-arguments calls: `ExitRun::start(transition, targets, base_composite,
  base_transform)` and `start_entered(…, stagger_secs)` (`dsl/presence_exit.rs:50,73`) with an
  `Option<Chain>` in the middle that silently toggles a feature,
  `Transition::playback(runtime, from, to)` (`anim/transition.rs:277`) leaking the runtime as the
  first of three, and `TimelineBuilder::at`/`::stagger` at six arguments each
  (`anim/timeline_seq.rs:66,115`). The gated hook's chain is planned in `roadmap/hooks.md`.
  - Why: the chain form makes the uncommon decision visible and the common one short — `.once()`
    reads better than a fifth argument, and the same move works here.
  - Where: the calls above; `Tween` (`anim/tween.rs`) already owns `from`/`to`/`transition`, which is
    the value `at` and `stagger` should be taking.
  - Gate: each of these has a chained spelling that names its parts, with the positional form kept
    only where a chain cannot express it.

  ```rust
  // before — six arguments, and the writer is the fifth thing the reader must name
  timeline.at(">", 0.0, 1.0, Transition::spring(spring), move |v| o.set(v)).play();

  // after — the segment is a value, and the writing is the only closure left
  timeline.to(&o, 0.0, 1.0, Transition::spring(spring)).play();
  ```

- [ ] 🧭 **A record argument where the arguments are already a record.** `Notification::new` takes
  eleven positional arguments, five of them adjacent `String`s (`app_name`, `app_icon`, `summary`,
  `body` — any two swapped still compile, `toolkit-notifications/src/notification.rs:42`).
  `RawImage::from_hint` takes seven with a `bool` wedged between four `i32`s (`types.rs:66`).
  `ShellPaths::from_homes` takes four `Option<String>` where each `None` means "fall back to the env
  var of the same name" (`toolkit-util/src/paths.rs:34`). The D-Bus `(destination, path, interface)`
  triple is re-spelled at four call sites (`dbus/src/{object_manager,property_group}.rs:54,77,53,79`)
  — two of those four differ only by the fourth argument.
  - Why: a record's field names are the documentation the positional form does not have, and the
    compiler then catches the swap nobody would notice.
  - Where: the four sites; each type already exists (a plain data struct), so the record needs no
    machinery — `ImageHint` and a `HomeOverrides` value are the shape.
  - Gate: the field names appear at every call site; the adjacent-`String` constructions no longer
    compile in the wrong order.

- [ ] 🧱 **The positional component constructors must stop being the advertised spelling.** `ScrollView`
  takes 17 arguments, 13 of them `Option` (`scroll/view.rs:27`, with `#![allow(
  clippy::too_many_arguments)]` on line 2), and `offset` vs `offsets` differ by one letter.
  `Focusable` takes 13 (`riode-input/src/focusable.rs:29`), `FocusScope` 9 with four consecutive bare
  booleans — `trap`, `restore`, `autofocus`, `opaque` (`focus_scope.rs:26`). The builders already
  exist and are generated: `${Component}PropsBuilder` with one setter per field, `Option<T>` fields
  taking `impl Into<Inner>` (`riode-core/macros/src/engine/props.rs:325,135`).
  - Why: nothing has to be built here — the fix is that the prelude advertises the positional
    constructor next to the builder (`riode-facade/src/prelude.rs:14` exports both `ScrollView` and
    `ScrollViewProps`), so every author, example and doc picks the one nobody can read.
  - Where: `riode-facade/src/prelude.rs`, the three components' doc examples, and the allow attribute
    that hides the count.
  - Gate: the doc example on each of the three uses the builder; the `too_many_arguments` allow is
    gone or attached to the generated constructor with a reason.

- [ ] 🧭 **Marker methods for the flags a builder is going to carry anyway.** A `#[prop(default =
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
