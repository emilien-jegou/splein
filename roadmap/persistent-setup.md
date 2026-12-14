# persistent-setup.md — a mounted component's body runs once per mount

`docs/research/signal-render.md` is the design record and the reason for the order below: the property
path already updates without a body running, so the prize is not "no rerender" — it is that a rebuild
in a parent stops re-running bodies that only pass values through.

The target behaviour, in one sentence: **a mounted component's body runs once per mount, whatever its
parent does, and the inputs it was given can be replaced underneath it.**

```rust
#[component]
fn Row(item: Prop<Item>) -> impl IntoElement {
    let label = format!("{}: {}", item.id(), item.name());  // runs once, by design
    view! { <text>{label}</text> }                          // a snapshot: pass a source to follow it
}
```

## Items

- [ ] 📊 **Census of body runs per cause** — count how many times a component body runs for each of
  five causes: a signal read inside the parent's own body, a signal read through a prop handle, a
  sibling branch flipping, a keyed list reordering, and a hot reload.
  - Why: it decides the size of everything below. If only one of the five re-runs a body, the payoff
    is confined to that one and the rest of this file is not worth its cost; if four do, it is the
    largest remaining item in the tree. `docs/research/signal-render.md` §5 asks for this first for
    exactly that reason.
  - Where: `crates/primitives/tests/component_prop_live_probe.rs` is the harness (a body that counts
    its own runs through a thread-local, driven by a real `Engine`).
  - Gate: a table in the research record, one row per cause, with the count measured rather than
    asserted.

- [ ] 🧱 **Deferred component descriptions** — a component is a recipe the reconciler invokes at a
  placement, not a body the caller runs, so a parent's rebuild no longer enters the child's body.
  - Why: this is the mechanism. Without it, every list rebuild and every parent rebuild is a body run.
  - Where: `dsl/component.rs` (`component_scope`, `component_scope_named`), `dsl/element.rs`,
    `core/riode-core/macros/src/component.rs` (the generated `build`). `dsl/children_content.rs`
    `Children` is the working precedent for a deferred description.
  - Gate: a mounted child whose parent rebuilds three times runs its body once, and still paints what
    changed (`component_prop_live_probe.rs`, extended).
  - Needs: the type identity below — a deferred body that is not told apart from its neighbour at the
    same index adopts the wrong mount.

- [ ] 🧱 **A type identity in the child diff** — reconciliation matches by `Key` or position
  (`dsl/diff.rs` `diff_children`), so "same slot, different component" currently "reuses" the node.
  With deferred bodies that would splice one component's state onto another's.
  - Why: the safety condition of the item above. `Element` descriptions that are recipes carry their
    type; the diff has to compare it, and a mismatch has to be a remount, not a reuse.
  - Where: `dsl/diff.rs` (`ChildOp`), `dsl/reconcile_children.rs`.
  - Gate: a probe that swaps `<A/>` for `<B/>` at one index and asserts `B` started fresh while a
    keyed row with the same key and the same type kept its state.

- [ ] 🧱 **Replaceable inputs** — `Prop<T>` and `Handler<T>` hold the *current* source of a live
  instance, and reconciliation can swap it: the old dependency edges unlink, the new source attaches
  under the instance's own context, and a value read before the swap is not handed out after it.
  - Why: a body that runs once captured `user_a`; supplying `user_b` has to reach it anyway. Without
    this, persistent setup makes stale captures permanent instead of transient.
  - Where: `reactive/prop.rs`, `reactive/callback.rs`; `reactive/runtime.rs` `rearm_computed` is the
    shape of the edge swap, already written for memos.
  - Gate: the four acceptance cases in `reactive-analysis.md` §1 — a source that changes, a source
    that is replaced, a source replaced twice, and a callback replaced mid-flight — each with the
    body-run count still at one.

- [ ] 🧱 **`use_exit` and hot reload against a body that did not run** — a leaver is retained while its
  exit runs, and hot reload rebuilds the tree from a new build. Both must answer for an instance whose
  body is not the body of this rebuild.
  - Why: these are the two ways the change can quietly break something that works today, and both are
    named in the research record as the conditions that would sink it.
  - Where: `runtime/presence_step.rs`, `runtime/engine.rs` (`drain_hot_reload`, `set_root`),
    `reactive/id.rs` (`BuildTag`).
  - Gate: an exit animation completes for a component whose parent rebuilt during the exit, and a hot
    reload replaces the body of a mounted instance without losing its hook state.

## Not in this file

Whether ordinal hooks should default to keyed. A body that runs once makes hook ordering *less*
dangerous, not more, so that decision waits for the items above and belongs to wherever it lands.
