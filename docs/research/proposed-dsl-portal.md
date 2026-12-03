# Proposed: portal as a DSL primitive

Status: proposal, not implemented. Companion to `html-gap.md` ("Portals / teleport — absent").

## The ask

A portal renders a subtree at a different place in the scene tree than where it
was written, keeping the reactive scope of where it was written:

```rust
let portal_ref = PortalRef::new(runtime);

// somewhere in the tree — the anchor, an ordinary group:
<g ref={portal_ref} />

// elsewhere — imperative, e.g. inside an effect, like appendChild in React:
portal_ref.mount(element! { <text>"hello"</text> });

// or declarative:
<portal on={portal_ref}>
    <text>"Consumed the ref"</text>
</portal>
```

## What the code has today

**`ElementRef` is read-only by design.** `riode-core/src/dsl/element_ref.rs`
is a pull handle for geometry: `node: Rc<Cell<Option<NodeId>>>`, `bind()` and
`node_id()` are `pub(crate)`, and the only reads are `rect`/`position`/`size`/
`child_rects` off the geometry snapshot. Its doc comment states the contract
explicitly: *"reading geometry should not be able to schedule a frame."*
There is no mutation API and none is meant to exist on this type.

**Binding already works for any element.** The `ref={...}` attribute lowers to
`bind_ref` (`macros/src/primitives/attr.rs:8`), and each element implements it
(e.g. `GroupElement::bind_ref`, `riode-elements/src/group/mod.rs:874`, storing
into `SurfaceProps::element_ref`). The reconciler calls `ElementRef::bind`
once the node id exists.

**Reconciliation is per-parent, from the arena.** `reconcile_children`
(`riode-core/src/dsl/reconcile_children.rs:74`) reads the arena's *current*
children of `parent`, diffs them against the declared `Vec<Element>` (keyed
diff in `diff.rs`), and applies reuse/create/remove. `TreeArena::set_children`
(`tree/arena.rs:384`) is the only way child lists change. There is no
reparenting primitive and no way for reconciliation to target a parent other
than the syntactic one.

**Cleanup is tree-walk based.** `dsl/cleanup.rs::purge_node` removes a node
and its subtree; children of a portaled subtree really live under the target,
so removal follows the real tree — that part works for free.

**Component tags lower to idents.** A `<portal>` tag resolves to a `portal`
item in scope (`macros/src/engine/component_arms.rs:131` formats the tag as an
ident), so a portal component needs no macro changes — only a type named
`portal` (or `Portal`) exported from the facade.

## Why naive `ElementRef::append` is wrong

The tempting v0 — expose `node_id()` and let an effect push nodes into
`arena.set_children(target, ...)` — breaks against reconciliation:

1. The next `reconcile_children` run for the target's *declared* children
   reads the arena, sees the intruder node as an unkeyed old child, and either
   reuses it for a declared child (wrong identity, state bleed) or removes it
   (the portaled content vanishes on the next reactive tick of the host).
2. Nothing marks the target dirty, so the frame may not even re-layout.
3. It bypasses keys, presence enter/exit, and `purge_node` bookkeeping.

The rule that falls out: **a portal must mount through `reconcile_children`,
never around it.** An imperative `mount()` should enqueue a reconcile job
targeted at the portal's node — the same path declarative children take — not
mutate the arena directly.

## Proposal

### 1. A second handle type, not a fattened `ElementRef`

`ElementRef` keeps its read-only contract. Add `PortalRef` in
`riode-core/src/dsl/` (or `element_ref.rs`'s sibling):

```rust
pub struct PortalRef {
    node: Rc<Cell<Option<NodeId>>>,          // same binding shape as ElementRef
    runtime: Rc<RefCell<ReactiveRuntime>>,
    pending: Rc<RefCell<Vec<Element>>>,      // mounts before the target binds
}
```

- Bound by the reconciler through the same `ref=` plumbing. Make the `ref`
  attribute accept both handles — either `bind_ref` takes a small
  `RefTarget` enum, or a parallel `portal=` attribute lowers to `bind_portal`.
  Preferring the enum keeps the user-facing syntax exactly `<g ref={portal_ref}>`.
- `mount(&self, element: Element)` / `unmount(&self)` push into `pending` and
  request a drain; the frame drain (where reconciliation already runs,
  alongside the focus-request drain that resolves queued `ElementRef`s —
  precedent for "handle resolved later" lives in `element_ref.rs`'s doc) calls
  `reconcile_children(target, pending.take())`.
- Ordering: the anchor may unbind/rebind to a new `NodeId` (keyed reuse moves
  nodes; keys are stable across `set_children`). The portal must resolve the
  target **at drain time**, not cache the `NodeId` at mount time.

### 2. `<portal on={ref}>` as a component with a parent override

A `portal` component whose `reconcile` does not create a boxed child of its
own. It:

1. Resolves `on` to the target `NodeId` (deferred if unbound — register
   pending children on the `PortalRef`, same as the imperative path).
2. Calls `reconcile_children(target_node, children)` instead of reconciling
   children under its own node.
3. On removal, its cleanup reconciles the target with `[]` (or removes only
   its own keyed children), so `purge_node` of the portal site doesn't strand
   content under the target.

The portal node itself should stay in the tree as a zero-extent marker (or not
exist at all); v0 can render nothing where it is written.

### 3. Semantics to pin down (and the recommendations)

| Question | Recommendation |
|---|---|
| Does the anchor `<g>` size to portaled children? | Yes, v0: they are real children, so layout is the target's. Document it; a `capture`/pass-through mode (children laid out but excluded from the anchor's sizing) is a later addition. |
| Event routing | Hits follow the real tree, so events go to the portal target's subtree and bubble through the *target's* ancestors. This matches DOM portals; document it, since it surprises people who expect authoring-order bubbling. |
| Target unmounts first | `Arena::remove_with` / registry cleanup must drop the portal binding; `is_valid` guards at drain time. A portaled subtree whose anchor dies is removed (React drops the portal content too). |
| Two portals on one ref | Last mount wins per keyed child; keyed diff already dedupes. |
| Presence/exit animation | Works unchanged — exit runs live on the real nodes under the target. |
| Styling context | Inherited style flows through the *real* tree, so portaled content inherits from the anchor's ancestors, not the authoring site. This is the biggest semantic difference from React context and must be called out in docs. |

### 4. Suggested landing order

1. `PortalRef` + imperative `mount`/`unmount` through a drain-time
   `reconcile_children` (no macro changes; testable from Rust directly).
2. `ref=` accepting `PortalRef` (RefTarget enum in the `bind_ref` lowering).
3. The `<portal on={...}>` component (pure `riode-facade`/elements work; the
   macro already lowers the tag).
4. Update `html-gap.md:132` once landed.

## Evaluation against the code — verdict

- The ask is implementable without touching the reconciler's diff logic: the
  portal is a *client* of `reconcile_children`, not a change to it.
- The one real prerequisite is drain-time resolution of the target handle;
  the reactive runtime already has the pattern (queued focus requests
  resolving through `ElementRef::node_id`).
- The main risk is the imperative path racing declarative children of the
  anchor: if the anchor also declares children, portal mounts and declared
  children both call `reconcile_children(target, ...)` and will diff against
  each other. Recommendation: v0 restricts portals to anchors with **no
  declared children** (assert in the drain), and lifts that restriction later
  by partitioning the target's children into a dedicated portal slot
  (e.g. a synthetic child container under the anchor, which also solves the
  sizing question).
