# Callback hook

Application components need to share a callback without hand-managing repeated `Rc` clones, and a
retained child must not keep an obsolete closure after its parent replaces an input.

## p1

- [ ] 🧭 **Add `use_callback`** — create a lifecycle-aware callback from an ordinary closure that a
  component or custom hook can pass to multiple children.
  - Why: reusable operations need a clear owner without forcing application authors to manage
    repeated `Rc` clones.
  - Where: `crates/core/riode-core/src/input/handler.rs`, `reactive/hooks.rs`, component prop
    expansion and public prelude.
  - Gate: a component passes one callback to two children, invokes each, rebuilds and unmounts;
    assert intended changes and cleanup without `mut` signal handles.
  - Needs: `custom-hooks.md` ownership; preserve plain closures in event positions.
  ```rust
  // before — explicitly clone the existing event handler
  let reset = Handler::new(move |_: &ClickInfo| count.set(0));
  let second = reset.clone();
  // after — proposed lifecycle-aware reusable handle
  let reset = use_callback(move |_: &ClickInfo| count.set(0));
  ```

- [ ] 🧭 **Define callback replacement** — a retained child invokes the latest callback supplied by
  its parent, while a call already in flight finishes with the closure it started with.
  - Why: a persistent child must not retain an obsolete callback capture after prop replacement.
  - Where: callback storage, component input reconciliation and owner teardown.
  - Gate: replace callbacks while retaining child identity, including replacement during a call;
    assert exact invocations, capture drops, no borrow panic and stale-owner behavior.
  - Needs: component lifecycle and replaceable props.
  ```rust
  // before — a captured callback may refer to an earlier build's closure
  view! { <Child on_click=old_handler /> }
  // after — the same child can observe the replacement without rerunning setup
  view! { <Child on_click=current_handler /> }
  ```

- [ ] 🧭 **Preserve event propagation and forwarding** — integrate with existing `Handler<T>` and
  `Callback<T>` instead of silently replacing their `Fn(&T) -> Propagation` contract.
  - Why: empty callbacks bubble, handlers can stop propagation, and namespaced `on:` forwarding is
    already used by component authors.
  - Where: `crates/core/riode-core/src/input/handler.rs`, namespace and event routing probes.
  - Gate: plain closures, stored handlers, empty callbacks, stop/bubble and expanded namespaces
    remain valid; specify generic callback arguments and results separately.
  ```rust
  // before — a stored event callback forwards directly
  view! { <g on:pointer-down=on.pointer_down /> }
  // after — the same event forwarding remains valid
  view! { <g on:pointer-down=on.pointer_down /> }
  ```
