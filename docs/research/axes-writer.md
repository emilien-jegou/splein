# The axes writer — making `if @hovered` real

Status: proposal, awaiting a decision on §3 before implementation.
Related: roadmap/dsl.md T5.8 (PARTIAL), `dsl/axis.rs` (vocabulary), the research
report on primitive/component unification.

## 1. What exists

- The vocabulary: `AxisSpec`, `AxisKind`, `AxisMask` (u8, capacity 8), and the
  `Axes` handle (`Rc<Cell<AxisMask>>`) — all in `dsl/axis.rs`, all complete and
  tested.
- The declaration: `<g>` hand-writes `HasAxes` + `pub const AXES`; components
  get the same from `#[component(axes(...))]` (this iteration).
- The state source: `InputRouter` already tracks `hovered: Option<NodeId>`,
  focus (`focused: Option<NodeId>`), and pointer capture, and fires
  enter/leave/down/up handlers on exactly the transitions the axes mirror.
- The consumers: conditional props (`prop_when`) take `move || bool` closures
  polled when the prop resolves; "a read never subscribes... the writer marks
  the node dirty" is the documented contract.

## 2. What is missing (the writer)

Three seams, in dependency order:

1. **Handle storage on the node.** Nothing creates an `Axes` handle, and no
   node carries one. The router can only write through the tree.
2. **Condition capture at build.** `if @hovered { fill=... }` in `view!` today
   resolves against *exposed* attributes only; `condition_expression` has no
   path to a tag's `AXES`, and even if it did, the emitted closure has no
   handle to read — the handle must exist before the element mounts, created
   where the condition is compiled: inside the element builder.
3. **Bit writing + invalidation.** On each hover/press/focus transition the
   router must map the node to its bit (via the node's `AXES` list) and, when
   a bit flips, mark the node dirty so conditional props re-resolve.

## 3. The decision: who owns the mask

### Option A — element-owned handle (recommended)

The element builder owns the handle, exactly like every other prop value:

- `GroupElement` (and later any element that declares axes) creates one
  `Axes` per `build()`; the def carries it; `reconcile` stores a clone in the
  node's state.
- The macro lowers `if @hovered { ... }` on a tag whose `AXES` declares the
  name by creating the binding *at the tag*: the tag's builder gains
  `.axes_handle(h)` implicitly — concretely, the lowered code binds the
  handle once per tag scope (`let __axes = Axes::new();`) before the builder
  chain, passes clones to both the builder (`.axes(__axes.clone())` setter)
  and every `if @axis` closure (`move || __axes.has(bit(...))`), with the
  usual `declares` const assertion carrying the error message.
- The router writes `hovered`/`pressed`/`focused` bits on the node's stored
  handle on the transitions it already detects, and marks the node dirty on a
  flip.
- Components: `#[component(axes(...))]` makes the component own its handle —
  the generated code creates it in the component scope and offers it to the
  body the same way the bundles flow (an implicit `axes: Axes` value the body
  spreads onto its `<g>`), and the call-site arm reads a clone captured by the
  generated `*PropsBuilder`. The component is the state; its box mirrors it.

Why A: it reuses the joint-ownership pattern `ElementRef` established, keeps
the condition closure a plain closure (no new polling machinery), and makes
component ownership trivially the T5.6 shape — the state rides the same
channel as the props.

### Option B — node-owned, conditions read through the tree

The node owns the mask outright (created at reconcile); conditions compile to
`(arena, node) -> bool` thunks the router evaluates on transition. No handle
threading at build, but every conditional-prop resolution site needs node
context it does not have today, and the build-time `declares` assertion is
all that remains at the call site. Bigger diff, weaker typing.

### Option C — reactive signals per axis

Each axis is a `Signal<bool>` in a component scope. Conditions subscribe
naturally; but the router then needs scope identity for arbitrary nodes, and
signal churn on every hover move contradicts the polled-conditions contract
already documented in `axis.rs`.

## 4. Recommended sequencing

1. Node storage + def/reconcile plumbing for a `GroupElement`-owned handle
   (no macro changes; unit-testable: build a `<g>`, assert the node carries a
   handle).
2. Router writing: `hovered`, `pressed`, `focused` on the transitions
   `update_hover`/press dispatch already detect; dirty-mark on flip. Unit
   test: dispatch synthetic events, assert bits.
3. Macro lowering: `if @axis` on tags whose `AXES` declares the name —
   handle binding + const assertion + closure. `declares` failures name the
   tag.
4. Component ownership: `#[component(axes(...))]` creates the handle in the
   component scope; the call-site arm reads the builder's clone. This is the
   step that needs the §3 decision confirmed — it is A's shape above.

Steps 1–2 are option-independent; only 3–4 depend on the choice.
