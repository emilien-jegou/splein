# Custom hooks — composable component behavior

An application author composes state, effects and resources in ordinary `use_*` functions, then
calls those functions from a component. A hook is lifecycle-aware behavior, not a component and
not a requirement that component setup rerun.

Some custom hooks already work by calling existing `use_*` functions. This plan preserves that
surface and closes the lifetime and composition gaps; it does not introduce a second kind of
read-only prop (`Prop<T>` already serves that purpose).

## p1

- [ ] 🧭 **Make custom hook composition a supported contract** — let a user-defined hook call
  built-in hooks and other custom hooks, returning a signal or a struct of state and operations.
  The caller is an application's `use_toggle` or `use_search`, reused in multiple components.
  - Why: a reusable behavior should be an ordinary Rust function, without `Cx` or private slot
    plumbing; separate calls and component instances must not accidentally share state.
  - Where: `crates/core/riode-core/src/reactive/hooks.rs`, component scopes and public prelude.
  - Gate: component probes cover nested custom hooks, two calls to the same hook in one component,
    two component instances, signal updates and keyed-list reorders; every instance retains its own
    state and existing `Signal` mutation remains possible without a `mut` handle.
  - Needs: `reactive-call-reads.md` for the shown call syntax; decide persistent setup versus recall
    before specifying identity rules.
  ```rust
  // before — behavior is repeated in each component
  let open = use_signal(false);
  // after — a reusable hook; its body can still use the same built-in hook
  fn use_toggle(initial: bool) -> Signal<bool> { use_signal(initial) }
  let open = use_toggle(false);
  ```

- [ ] 🧭 **Give custom behavior one owner and predictable teardown** — hook-owned effects,
  subscriptions and tasks follow the component instance, including when a keyed row is removed.
  Rebuilding a surviving instance must not duplicate a registration or lose its cleanup.
  - Why: composing hooks is unsafe if a helper's work outlives its owner or restarts for unrelated
    list reconciliation.
  - Where: `crates/core/riode-core/src/reactive/{hooks,effect,watch,task}.rs`, scope teardown and
    retained component reconciliation.
  - Gate: a custom hook combining a signal, effect/cleanup and task is mounted twice, rebuilt,
    reordered, removed and reinserted; assert independent state, exact cleanup and no stale task
    delivery, including a caught panic and an exiting component.
  - Needs: resolve component setup lifetime and task cancellation; preserve current keyed-hook
    behavior or provide a tested migration rather than assuming ordinal calls are sufficient.
  ```rust
  // before — cleanup and state must be coordinated at the component site
  let open = use_signal(false);
  use_effect(move || { observe(open.get()); || {} });
  // after — the same behavior and teardown travel together
  let open = use_observed_toggle(false);
  ```

- [ ] 🧭 **Provide a supported hook-owned initializer for custom state** — make it possible for a
  custom hook to initialize and retain a non-signal resource, such as a shared service handle,
  without calling the hidden `next_slot` / `remember_value` machinery.
  - Why: custom hooks must compose behavior beyond `Signal<T>`; an application hook cannot safely
    build an owner-scoped controller once using hidden implementation hooks.
  - Where: `crates/core/riode-core/src/reactive/hooks.rs` and public hook exports.
  - Gate: an application-style `use_connection` probe counts initialization and teardown across
    component rebuild, removal and remount, and proves two calls do not alias; check closure capture,
    errors and a non-`Copy` owner.
  - Needs: choose the lifecycle first. A lazy `use_hook` is a candidate if rebuild-and-recall remains;
    persistent setup may supply the guarantee without exposing an ordinal slot API.
  ```rust
  // before — no supported generic hook-owned initializer is exposed
  let connection = Connection::new();
  // after — illustrative spelling; select the final API with the lifecycle
  let connection = use_hook(|| Connection::new());
  ```
