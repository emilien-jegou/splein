# animation-triggers.md — the motion that something other than a state change starts: layout, gestures, scroll, stagger

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

Split from `animation.md`, which owns the motion API proper: tweening, easing, springs, the
declarative phase props, presence and the control handles. What is left here is the other half of the
motion layer — the things that *start* an animation without a `set` on a signal: a layout change, a
gesture, a scroll offset, a stagger. The grammar the prop work needs is `roadmap/dsl.md`; scroll
*publication* is `roadmap/scroll.md`; the engine half is `roadmap/animation-engine.md`.

**The decisions that bind this file are stated once, at the end of `roadmap/animation.md`.** Read them
there — a rule copied into two files is a rule that drifts.

Paths below are relative to `crates/core/riode-core/src/` unless they start with `crates/`; `macros/`
means `crates/core/riode-elements/macros/` (there is no root `macros/`).

## Gestures

The gesture *vocabulary* is `roadmap/gestures.md`: two-pointer recognition (`pinch`, `swipe`), the
cancel report, `context-menu`, `long-press`, `key-up` and focus. What stays here is what a *list*
does with a gesture it already has.

## Scroll-driven motion

Scroll values are read, never owned: the axis keeps the retarget and the velocity, and a scroll change
in `crates/` wins any disagreement.

- [ ] 🧭 **A declared scroll-driven timeline.** The CSS-parity form — `from=` plus `timeline="view entry
  cover 40%"` on the element — is not in the group schema, and neither is `scrub_view`. The
  lowerings all exist (`use_viewport_progress` + `scrub_with`), so nothing is declared.
  - Why: the declarative form needs no Rust at the call site, and it is the only version a designer
    can read.
  - Where: `macros/src/schema/group.rs`, `dsl/group_def.rs`, `anim/scrub.rs`, `reactive/viewport.rs`.
  - Gate: the props compile, lower to those two, and a scrubbed timeline asserts at any fraction.

  ```rust
  // before — the declaration does not parse: the binding is Rust at the call site
  let p = use_viewport_progress(&r);
  let _hold = scrub_with(timeline().then(0.0, 1.0, t, move |v| o.set(v)).play(), p, Scrub::Smooth(0.3));

  // after — declared on the element, read by a designer, no Rust at the call site
  <g from="opacity 0" timeline="view entry cover 40%" transition={spring} />
  ```
