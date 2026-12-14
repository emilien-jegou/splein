# Is a rerender-free signal API possible here?

The question behind `reactive-analysis.md` §1 and §7, asked directly: **can riode update a mounted
tree from signals without ever running a component body again?** This is the answer, from reading the
tree and from running the probes that already exist. Nothing below is a proposed API.

## The short verdict

| Claim | Answer | Evidence |
| :--- | :--- | :--- |
| A signal write already updates a mounted property without any body running | **true today** | `crates/primitives/tests/component_prop_live_probe.rs` — the caller's body runs once, the child consumes the new value |
| A body's *own locals* follow a signal without the body running | **not possible, and not the goal** — a local is a snapshot by definition | `dsl/component.rs` `component_scope` |
| A structural change (a branch, a list identity, a mount) can avoid a rebuild | **no, and it should not** — a flow node *is* "run this again when what it read moved" | `runtime/scheduler.rs` `rebuild_segments` |
| A component body can run once per mount and still take new inputs | **possible, and it is the whole of the remaining task** | §4 below |

So the honest framing is not "remove the rerender". It is: **the rerender is already absent from the
property path, and it must stop cascading into bodies that only pass values through.** What remains is
a retained component instance with replaceable inputs — one mechanism, not a new engine.

## 1. What actually re-runs, and why

Three paths build UI. They are already separated, and only the third is the problem:

1. **A retained property.** `Prop<T>` stores a source, not a value; the consumer reads it where it
   paints. The probe above is the proof: `name.set("second")` reaches the mounted text with the
   caller's body still at one run. Nothing here is deferred, deferred work would not help, and this
   path needs no change.
2. **A dynamic segment.** A flow node (`if`, `match`, `for`) is retained as a segment and rebuilt when
   a dependency moves (`runtime/scheduler.rs` `rebuild_segments`). That rebuild is the feature: it is
   how a branch changes its mind. It costs what the segment contains — including any component inside
   it, because a component is an ordinary Rust call (`dsl/component.rs`), so entering the segment
   enters the body.
3. **A child list.** `diff_children` matches by `Key`, or by position when nothing is keyed
   (`dsl/diff.rs`). It never compares *types*, because it is handed keys only — a description's
   identity is its `Key` or its index. The reuse is therefore already there at the node level: what
   re-runs is the builder that produced the description, not the node that adopts it.

Path 3 is where a body re-runs for no reason: the parent rebuilt, so the child's description was
constructed again, so the child's body ran again — even when the only thing that changed was a value
the child reads through a `Prop`.

## 2. Why the body cannot simply be skipped

A body is a `FnOnce` run by its caller. Two things inside it are *not* properties and cannot be
deferred:

```rust
#[component]
fn Row(item: Item) -> impl IntoElement {
    let label = format!("{}: {}", item.id, item.name);   // a local: a snapshot
    let count = use_signal(0);                           // a slot: ordinal, remembered
    view! { <text>{label}</text> }                       // a value, spliced
}
```

`label` is computed once per body run by definition — there is no mechanism by which a `String` in a
stack frame follows anything. That is not a defect to fix; it is what a local is. What a caller can do
is pass a *source* (`Prop<String>`, or a signal) instead of a value, and consume it where it paints —
which is §1.1, already true.

So "no rerender" is the wrong target for a body's locals. The reachable target is: **a body runs once
per mount even when its parent rebuilds, and takes its inputs through handles that reconcile can
replace.** That is path 3, and it needs three things the tree does not have yet.

## 3. The three things that are missing

1. **A deferred body.** `Element` carries a built description; `ElementNode::reconcile(&self, …)`
   adopts it (`dsl/reconcile_children.rs`). To skip a body, the description has to be a recipe the
   reconciler invokes at a *placement* — the same shape `Children` already has for content
   (`dsl/children_content.rs`), applied to the component boundary.
2. **A type check in the diff.** `diff_children` compares keys and positions, so a description of a
   different component at the same index "reuses" the node and re-runs the *new* body anyway. With
   deferred bodies, "same slot, different component" must be a remount, which means the diff has to
   see a type identity next to the key. This is the one structural change.
3. **Replaceable inputs.** `Prop<T>` can hold `Static`, a producer, or a context read; a long-lived
   instance needs the *source itself* to be swappable, and a callback (`Handler<T>`) too.
   Replacing a source must unlink the old edges and attach the new ones under the right context —
   `rearm_computed` is the shape of that operation, already written for memos
   (`reactive/runtime.rs`).

Everything else in the analysis's §7 list follows from these three, or is independent of them.

## 4. What would make it fail

Two conditions would sink it, and both are testable before writing it:

- **The presence path needs the body.** A leaver is retained while its `use_exit` runs
  (`runtime/presence_step.rs`), which is a *node* lifetime, so this looks safe — but if any exit
  recipe re-invokes the body to re-read its declaration, a persistent body has to keep answering for
  a build it did not run.
- **Hot reload needs a fresh body per build.** `runtime/engine.rs` `drain_hot_reload` rebuilds through
  `set_root`, which is a whole-tree path, so a persistent instance can be told "this build is new"
  exactly as a keyed row is today (`reactive/id.rs` `BuildTag`). Likely fine, unproven.

## 5. The order that answers the question cheaply

1. **Probe the cascade.** Count body runs for: a signal read inside the parent's body; a signal read
   through a prop handle; a sibling branch flipping; a keyed list reordering; a hot reload. If the
   body-run count is already one for the prop case (it is), the win is confined to the parent-rebuild
   case, and that is a much smaller prize than "no rerender" suggests. **Do this first** — it decides
   whether the rest is worth its cost.
2. **Deferred component descriptions**, with the diff type check, `use_exit` and hot reload pinned.
3. **Replaceable `Prop`/`Handler` sources**, with the rearm-style edge swap.
4. Only then: whether ordinal hooks should become keyed by default, since a body that runs once makes
   ordering *less* dangerous, not more.

## 6. What this is not

Not an argument to rewrite the engine. The scheduler, the arena, the segment builder and the property
bindings all stay; §3 adds a boundary in front of the component call and one comparison in the diff.
The measurable claim to hold the work to is a count, not an architecture: **a mounted component's body
runs once per mount, whatever its parent does**, with a list of inputs that changed underneath it.
