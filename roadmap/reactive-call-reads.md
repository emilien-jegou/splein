# Reactive call reads — signals and memo results

An application author should be able to read a signal and a memo result with the same call syntax.
Calling is a tracked read and returns an owned snapshot with the same clone and runtime rules as
`.get()`; passing the handle itself remains a live binding. Keep `.get()` as an explicit spelling.

## p1

- [ ] 🧭 **Call signal and memo handles to read them** — implement `count()` for `Signal<T>` and
  `doubled()` for the result of `use_memo`, with exactly their tracked `.get()` semantics. A view
  author is the non-test caller: conditions and derived calculations should use the same shorthand.
  - Why: `.get()` obscures expressions, and giving only signals the shorthand would make derived
    values unnecessarily different from their inputs.
  - Where: `crates/core/riode-core/src/reactive/{signal,computed,readable}.rs`,
    `crates/core/riode-core/src/lib.rs`.
  - Gate: compile and runtime probes exercise both spellings in components, `view!` conditions,
    `use_memo`, effects, `untracked`, handler closures, stale handles and wrong-runtime access;
    verify tracked subscription and owned-snapshot behavior are identical.
  - Needs: `memo.md` must establish the memo result and its lifetime; a call in a normal expression
    remains an immediate read, not an implicitly live binding.
  ```rust
  // before
  let label = format!("{} / {}", count.get(), doubled.get());
  // after
  let label = format!("{} / {}", count(), doubled());
  ```

- [ ] 🧭 **Preserve live props and closure producers** — make callable handles coexist with the
  existing `IntoProp<T>` conversions and child-splice surface. A component author must still be
  able to pass a signal, memo, static value or producer closure in the positions that accept them.
  - Why: implementing `Fn() -> T` for handles overlaps the existing explicit handle `IntoProp`
    implementations and the blanket `Fn() -> T` conversion; adding the call syntax alone cannot
    compile without resolving that coherence conflict.
  - Where: `crates/core/riode-core/src/reactive/prop.rs`,
    `crates/core/riode-core/src/dsl/splice.rs`, component prop expansion and primitive setters.
  - Gate: compile probes cover signal, memo, closure and custom static prop values; runtime probes
    verify each live input updates, including source replacement. Explicitly name any required
    migration rather than silently changing callback-versus-producer meaning.
  - Needs: choose a non-overlapping conversion design; avoid silently removing closure props.
  ```rust
  // before — both are accepted in suitable Prop<String> positions
  <Label text=name />
  <Label text=move || count.get().to_string() />
  // after — both remain live while reads gain call syntax
  <Label text=name />
  <Label text=move || count().to_string() />
  ```

- [ ] 🧭 **Keep writes independent of `mut` and call syntax** — calling a handle only reads it;
  `set`, `update`, `toggle` and `increment` remain available through an immutable handle binding.
  - Why: `count()` must not imply a write guard or force application authors to declare the signal
    handle `mut`; the value is mutable, not the local binding.
  - Where: `crates/core/riode-core/src/reactive/{signal,computed}.rs`.
  - Gate: a component compile probe reads `count()` and `doubled()` and mutates `count` from
    multiple move handlers without `mut` or cloning the signal handle.
  ```rust
  // before
  let count = use_signal(0);
  let next = count.get() + 1;
  count.set(next);
  // after
  let count = use_signal(0);
  count.set(count() + 1);
  ```
