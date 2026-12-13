# The DSL's children, adversarially — where a child list breaks

**Question (2026-12-22).** Can a component take `children` and show them under a branch? Answer: not
without a `.clone()`, and that turned out to be one of several places where a child list is only
*mostly* handled. This record is the sweep, ranked, with the fix that would permit the original shape
rather than the workaround.

Measured, not guessed: every claim marked **probe** was run.

## The shape that started it

```rust
#[component]
fn Gate(children: Vec<Element>, open: Signal<bool>) -> impl IntoElement {
    view! { <col> if open.get() { {children} } </col> }
}
```

```
error[E0507]: cannot move out of value, a captured variable in an `Fn` closure
    |       fn Gate(children: Vec<Element>, open: Signal<bool>) -> ...
    |               -------- captured outer variable
161 |                     {children}
    |                      ^^^^^^^^ value is moved here
    = help: `Fn` and `FnMut` closures require captured values to be consumed multiple times
```

The branch body is a re-runnable closure by construction (`if_node::expand` emits a literal
`if #cond { #children }` and the whole chain sits in a closure that reconciles again when the
condition changes), so anything it uses must be *consumable repeatedly*. `{children.clone()}`
compiles and behaves: **probe** `conditional_children` — zero children while closed, one after the
signal flips post-first-frame, so the disclosure works.

## Ranked

### CRITICAL

1. **A moved child value cannot appear in a branch, arm or row body.** `{x}` in a dynamic position
   must be `Clone`, and nothing says so — the error names `Fn` captures, not children. It hits
   `if`, `else if`, `match` arms and `for` bodies identically, which is to say everywhere a child
   list is dynamic. Workaround: `.clone()`. **probe** (the E0507 above).

2. **Duplicate keys from a clone, in one list.** `children.clone()` yields elements whose `key()` is
   the *same* value (`KeyedElement` clones the key with the Rc), so a cloned keyed child appearing
   twice in one parent's list is two siblings with one key. `reconcile_children` diffs by key, and
   nothing in the DSL refuses a duplicate key at build time — the failure mode is a child that
   silently disappears or swaps identity. Not probe-tested here; the mechanism is in
   `element.rs::with_key` (`KeyedElement { key, inner }`) and the key diff in `reconcile_children`.
   Ranked CRITICAL because it is silent.

3. **Mounting the same `Element` twice shares its hook state — measured, not suspected.** Two
   placements of one description produce **two nodes and one hook scope**: `placement_identity_probe`
   reads `(2, 1)` where a correct answer is `(2, 2)`, while two *distinct* siblings of the same
   component read `(2, 2)`. So it is the sharing of the description, not sibling identity, that
   collapses the scope — which means `{children.clone()}` today hands two subtrees one set of signals.
   This is the finding both reviews and I got wrong in opposite directions: the first called it
   CRITICAL on principle, the second downgraded it to "high, if state isolation fails", and I
   downgraded it to LOW on the strength of `reconcile(&self)` — which proves nothing, as the second
   review said. It fails. `Provider`, which reconciles `self.children.clone()`, is exposed to it too.

### HIGH

4. **Presence and children compose unverified.** `presence_wrap(child, PresenceMode::Wait)` is
   applied per branch child, and a component can declare `use_exit` on top of that, so a leaver is
   sometimes inside two removal contracts at once. No probe covers a component whose *children* are
   the thing that animates out, nor `Block` mode (which parks the incoming list) with component
   children.

5. **`for` multiplies a child list.** `for row in rows { {children.clone()} }` mounts the same
   children once per row — a shared subtree with one copy per row, which is legal-looking and
   almost never what is meant. Same E0507 text as #1, worse outcome: N mounts instead of one.

6. **Children are not reactive.** The only accepted shape is `children: Vec<Element>`; a
   `Signal<Vec<Element>>` or `Prop<Vec<Element>>` child list is not a concept, so a component cannot
   re-render *its caller's* children against a new value without the caller re-running.

### MEDIUM

7. **No builder-shaped children.** A component receives `Vec<Element>` only — `<Card
   header={…}>` (named child slots) is not expressible, so anything with two content areas takes
   two `Vec<Element>` props and the call site reads as two attribute-shaped lists.

8. **Text adjacency across a branch is unproven inside a component.** **probe** covers a container's
   own text on both sides of a chain (`text_on_both_sides_of_a_chain_stays_the_containers`), not a
   component's `children` interleaved with the component's own text.

9. **An empty child list still wraps.** `{children.clone()}` with `children.is_empty()` mounts
   nothing, but the branch has already wrapped zero children in presence transport: harmless today,
   untested as a contract.

10. **A `children=` attribute is refused with a hint** (`ast.rs:371`, "pass children as nested RSX,
    not `children=`"), which is good — but a second argument that also wants the nested position has
    no spelling at all, which is #7's other half.

### LOW

11. **Retired flow tags in a *nested* `view!` get the wrong message.** `nested.rs:35` answers
    "control nodes must be direct children" for `<if>`/`<for>`/`<match>`/`<case>`, where the top-level
    path would say the tag is retired and name the Rust form (`ast.rs::retired_flow_tag`). Same
    author, two different sentences for one mistake.

12. **The editor learns `children` by convention only.** `vocabulary.json` marks a `Vec<Element>`
    argument with `"children": true`; a component that calls its child argument anything else is
    invisible to completion, and nothing enforces the name.

13. **The name `children` is a convention, not a rule.** Passing `children` twice is a compile error
    from Rust, not from the DSL; nothing says what a component with two `Vec<Element>` arguments
    means.

## The fix that permits the original shape

The workaround is one word, but it is the *author's* word for a framework detail. Three ways to make
`{children}` legal in a dynamic position:

- **(a) Capture once, clone per run — recommended.** The macro already knows which child positions are
  dynamic. For a `{expr}` child inside a branch/arm/row body, hoist it: `let __kid0 = {expr};` before
  the closure, then emit `__kid0.clone()` at the use site. Zero API change, one Rc bump per re-run,
  and the requirement (`Clone`) is one every child expression already meets — `Element` is `Rc`,
  `String` and `&'static str` are `Clone`. It is also exactly what `Provider` does by hand
  (`self.children.clone()`), so the framework would stop writing something its authors must.
- **(b) Children as a factory.** `children: Rc<dyn Fn() -> Vec<Element>>`, rebuilt per take. Solves
  #2 and #3 too — every branch builds its own nodes and mints its own keys — at the cost of children
  losing identity across a re-take, and a hook inside children restarting each time.
- **(c) Auto-clone at `{expr}` in dynamic positions only.** Smallest diff, but it makes `.clone()`
  invisible and breaks a deliberately moved value (a `FnOnce` capture, a `let _ = take()`) with an
  error that looks unrelated.

(a) and (b) differ in one decision: whether a child list is a *value* (identity preserved, must be
cloneable) or a *recipe* (identity fresh, can be rebuilt). Today it is a value everywhere else in the
DSL, so (a) is the consistent answer; (b) is the right one if children ever need to outlive a
re-take, which is #5's case.

## What is not in doubt

The composition itself works: a component's children cross the seam like any other child position
(**probe** `carded` — a chain, a `match` and a `for` are all acceptable as a component's children), a
branch mounts them after the first frame (**probe** `conditional_children`), and text on both sides of
a chain stays the container's own (**probe** `text_on_both_sides_of_a_chain_stays_the_containers`).
The gap is not composition; it is consumption.

## The same list, in the DSL

Each finding with the code that shows it. Numbers match the ranking above.

**1 — a moved child in a dynamic position (CRITICAL).**

```rust
#[component]
fn Gate(children: Vec<Element>, open: Signal<bool>) -> impl IntoElement {
    view! {
        <col gap=8>
            if open.get() {
                {children}                 // E0507: the branch body is a re-runnable closure
            }
        </col>
    }
}

// compiles, and means the same thing the author thought {children} meant:
if open.get() { {children.clone()} }
```

**2 — duplicate keys from a clone (CRITICAL).**

```rust
#[component]
fn Twice(children: Vec<Element>) -> impl IntoElement {
    view! {
        <col gap=4>
            {children.clone()}             // both entries carry the caller's key
            {children.clone()}
        </col>
    }
}

// caller — one key, minted twice in one parent's child list:
<Twice>
    <row key="a">"first"</row>
</Twice>
```

**3 — one `Element` mounted twice (CRITICAL).**

```rust
#[component]
fn SideBySide() -> impl IntoElement {
    let card: Element = view! { <Card title="same" /> }.into_element();
    view! {
        <row gap=12>
            {card.clone()}
            {card.clone()}                 // two mounts of one Rc: state sharing is unstated
        </row>
    }
}
```

**4 — presence and a component's children (HIGH).**

```rust
#[component]
fn Toast(children: Vec<Element>) -> impl IntoElement {
    let exit = use_exit("opacity 0", Duration::from_millis(180));
    view! {
        <g opacity={exit.progress().map(|done| 1.0 - done)}>
            {children.clone()}
        </g>
    }
}

// caller — the leaver sits inside the branch's contract *and* the component's:
if toast_open.get() {
    <Toast><text fs=13>"saved"</text></Toast>
}
```

**5 — `for` multiplies one child list (HIGH).**

```rust
#[component]
fn Cells(children: Vec<Element>) -> impl IntoElement {
    view! {
        <row cols=3 gap=8>
            for (index, _) in (0..3) key={|index: &usize| *index} {
                {children.clone()}         // three sibling subtrees from one list
            }
        </row>
    }
}
```

**6 — children are not reactive (HIGH).**

```rust
// what an author reaches for, and cannot write today:
#[component]
fn Slot(children: Signal<Vec<Element>>) -> impl IntoElement { /* … */ }

// what exists: the list is a value, built by the caller, once.
#[component]
fn Ticker(children: Vec<Element>) -> impl IntoElement {
    let count = use_signal(0u32);
    view! {
        <col>
            {children.clone()}
            <text fs=12>{format!("{}", count.get())}</text>
        </col>
    }
}
```

**7 — no named child slots (MEDIUM).**

```rust
#[component]
fn Card(children: Vec<Element>, header: Vec<Element>) -> impl IntoElement {
    view! {
        <col rounded=10 p=12 gap=8>
            {header.clone()}
            {children.clone()}
        </col>
    }
}

// caller: only the *nested* position is children, so the header has to be built out of line.
<Card header={vec![view! { <text text:fs=15>"Title"</text> }.into_element()]}>
    <text>"body"</text>
</Card>
```

**8 — text adjacency across a branch inside a component (MEDIUM).**

```rust
#[component]
fn Label(children: Vec<Element>) -> impl IntoElement {
    view! {
        <text text:fs=13>
            "before "
            if true { {children.clone()} }
            " after"
        </text>
    }
}
```

**9 — an empty child list is still wrapped (MEDIUM).**

```rust
<Card />                                // children is empty; the branch wraps zero children in
                                        // PresenceWrapped(Wait) and mounts nothing
```

**10 — `children=` as an attribute (MEDIUM).**

```rust
<Card children={vec![Element::empty()]} />
// view!: pass children as nested RSX, not `children=`   (ast.rs:371)
```

**11 — a retired flow tag inside a nested `view!` (LOW).**

```rust
let body = view! { <if>                       // "control nodes must be direct children"
    <text>"x"</text>
</if> };
// the top-level path would say: it is retired, write `if cond { … }` instead
```

**12 — the editor learns `children` by convention (LOW).**

```json
{ "tag": "Card", "arguments": [
  { "name": "children", "type": "Vec<Element>", "children": true }
]}
```

```rust
#[component]
fn Card(kids: Vec<Element>) -> impl IntoElement { /* … */ }   // invisible to completion
```

**13 — the name is a convention, not a rule (LOW).**

```rust
#[component]
fn Split(left: Vec<Element>, right: Vec<Element>) -> impl IntoElement { /* … */ }

// caller: which argument receives the nested RSX? Nothing says, so nothing does.
<Split>
    <text>"where does this go?"</text>
</Split>
```

## The plan, revised after review (2026-12-22)

An architectural review rejected the first version of this plan, and it was right about four things I
had asserted without probing them. This section replaces that plan; the ranking above stands except
where noted.

### What the review got right, and what it costs me

- **Expression hoisting was a bad idea.** My P0 proposed hoisting a `{expr}` child out of the closure
  and cloning it per run. That moves evaluation out of the branch (so `{format!("{}", count.get())}`
  runs while the branch is closed, collects its dependency in the wrong scope, and returns a stale
  value), and it cannot work at all for a row-local value: `for item in items.get() { {render_item(item)} }`
  has no `item` outside the body. Withdrawn.
- **`Vec<Element>::clone()` is not one refcount bump.** It allocates a vector and bumps every element.
  I wrote "one `Rc` bump" about a `Vec` clone; that is O(n). Corrected wherever it appears.
- **A factory does not mint keys.** Keys come from the authored RSX (`with_key`), so
  `Children::new(|| vec![row().with_key("a")])` taken twice yields `"a"` twice. My claim that "two
  placements cannot collide" was false: identity has to be `(placement, key)`, and the placement is the
  half that was missing.
- **Rebuild is not remount.** I claimed a re-take restarts hooks. That is only true for an *anonymous*
  scope. `reactive/scope_identity.rs` composes identity from `Named`, `Keyed`, `List` and
  **`Position`** segments, and `Cx::enter`'s own doc says the rule: nested inside a keyed component the
  identity is reproducible from the parent's, and `enter_keyed`'s comment names this exact case — "the
  list is rebuilt by re-running its builder, and without a name the rebuild allocates fresh signals".
  So a rebuild at a stable position already preserves state.
- **A recipe does not collapse presence.** Two nested `AnimatedPanel`/`AnimatedContent` exits are two
  removal contracts whatever the content type is. My "one contract per take" was unsupported.

### What the code settles, that the review could not see

- **Sharing one `Element` is safe by construction here.** `ElementNode::reconcile` takes `&self`, and
  every piece of mount state lives outside it: nodes in the arena (`ctx.insert`), hooks in the
  scope-keyed registry, context in a descent guard. An `Element` is a description, not an instance, so
  finding #3 was over-ranked at CRITICAL. It is **LOW**, needing only a probe that two mounts run.
- **Placement identity already exists.** The review's `ReconcileIdentity { parent, placement, key }` is
  `ScopeIdentity`'s `Named`/`Keyed`/`List`/`Position` segments. So the phase order it prescribed
  ("establish reconciliation boundaries before `Children`") is already half-done, and the real gap is
  narrower: *a content recipe has no declared position of its own*. It inherits the placing
  component's position, which is the wrong owner, or it lands in an anonymous scope, which loses state.
- **The danger that remains is build-order dependence.** Because `Position(n)` comes from an incrementing
  counter during a build, two placements are distinguished by *the order they were built in*. A
  conditional placement that flips which one builds first swaps their state. That — not duplicated
  keys — is the sharp consequence of placing a caller's content twice, and it is testable.

### The corrected model

Three identities, kept apart, because the review is right that one type cannot carry all three:

| Identity | Lives in | Question it answers |
| :--- | :--- | :--- |
| Element (description) | `Element(Rc<dyn ElementNode>)` | what to build |
| Placement | `ScopeIdentity` segments | which build slot this is, for state and diffing |
| Mount (instance) | arena node + hook scope | when it starts and stops existing |

**Content is a description or a recipe. Each placement establishes its own reconciliation identity,
reactive scope and mount lifetime.** A placement is identified by its parent scope plus a stable
segment — `Position` for a fixed slot, `Key` for a keyed one, `List` for a row — and never by build
order alone.

`Children` stays, but smaller and named honestly:

```rust
#[derive(Clone)]
pub struct Children(Rc<dyn Fn() -> Vec<Element>>);

impl Children {
    pub fn new(build: impl Fn() -> Vec<Element> + 'static) -> Self { /* … */ }
    /// Constructs descriptions. Does not reconcile and does not own a scope.
    pub fn build(&self) -> Vec<Element> { (self.0)() }
}
```

`Fn`, not `FnMut`: mutable construction makes the UI depend on invocation order and risks a
`RefCell` borrow panic when a build runs during reconcile. `build()`, not `take()`: nothing is
consumed. No `is_empty()`: emptiness is deferred and two different questions, so an optional slot is
`Option<Children>` and rendered emptiness is read from the built list.

`{children}` keeps its explicit `.clone()` for now, and that is cheap once `Children` is the type
(it is `Rc`, so one bump). The long-term goal is the original spelling, but that requires the macro to
lower a content interpolation as a **placement operation** rather than a Rust move — which is a change
to reconciliation, not to `Children`.

Not doing: prohibiting `Vec<Element>` component arguments. A prebuilt list is legitimate data with
different semantics; the review is right that it needs a rule, not a ban.

### Phases

| Phase | Objective | Gate |
| :--- | :--- | :--- |
| P0 | Record the invariants the ranking assumed | Three probes: one `Element` mounted twice runs with independent state; duplicate keys in one list are diagnosed at materialise time; a rebuild at a stable position keeps a hook's value |
| P1 | Give content a declared placement | A placement segment a recipe can name, so a take is not identified by build order. Probe: two placements whose build order flips do not swap state |
| P2 | `Children` (`Fn`, `build()`) | Branch, re-take, two placements, empty, and `for` — five probes, `control_flow_edges_probe` unchanged |
| P3 | Interpolate content as a placement op | `{children}` compiles without `.clone()` **and** a closed branch does not evaluate it |
| P4 | Named slots | `Option<Children>` for optional, unknown slot refused at the tag, LSP learns the type |
| P5 | Presence on mounted instances | nested exits, cancellation, disposal exactly once, reopening during exit |
| P6 | Deprecate the value form | migration notes, doc snippets, compatibility probes |

### The acceptance list this has to pass

Identity: two placements independent; rebuild at a placement preserves state; duplicate keys in one
placement diagnosed; identical keys across placements legal; keyed reorder preserves state.
Reactivity: a closed branch evaluates nothing; a reactive change rebuilds the right content;
branch-local and row-local expressions still work; context resolves through deferred content;
disposing one placement leaves the other alone.
Presence: nested exits complete; reopening during exit follows a stated contract; `Block` does not
mount early; hooks and effects dispose exactly once; empty content creates no boundary.

The one thing still unanswered is the review's question about who *owns* a hook when children are
placed twice — lexical ownership by the caller is the current answer (`portal.rs`: children keep the
declaring scope) and it is order-dependent in exactly the way P1 is meant to fix.

## The placement design, agreed after the second review (2026-12-22)

A second review raised the assessment of this plan and made two corrections that the code confirms.
Both are about *placement*, and neither needs a new identity model.

### Confirmed: identity currently follows execution order

`Cx::enter` allocates a scope from a per-scope counter:

```rust
// reactive/hooks.rs
let n = parent.children.get();
parent.children.set(n + 1);
(parent.instance.with_position(n), true)
```

So the nth scope entered under a parent is `Position(n)`, whatever it built. With one content site that
is fine; with two, the second inherits or loses the first's state as soon as the first is conditional:

```rust
<col>
    if show_first.get() { {children.build()} }   // Position 0 when present, absent otherwise
    {children.build()}                           // Position 1, or 0
</col>
```

The review's table is right, and it is a property of `Position`, not of `Children`.

### The framework already has the answer, and states it

`Cx::enter_keyed`'s own doc is the invariant this whole file is missing:

> `key` must identify the *instance*, not its position — a list that reorders must key by item
> identity, or a component would inherit the state of whichever item took its index.

Identity from a keyed scope is `Key` qualified by the parent when the parent is stable, and by the
list owner when it is not. So a content site should be a keyed scope with a **structural key**, the way
a row is. The review's conceptual tree —

```
Component scope
  └── Keyed("row-42")
       └── Placement("content-1")
            └── Child key("button")
```

— is `enter_keyed(parent)` → `enter_keyed(site)` → the child's own key, which is three existing calls.

### The shape: build is immediate, placement is an element

```rust
/// Built now, in this execution context. Ordinary Rust semantics, ordinary ordering.
{children.build()}

/// A deferred content node. Its reconcile establishes the placement scope, then builds.
{children}
```

```rust
pub struct ContentElement {
    children: Children,
    /// The interpolation site, from the macro: stable across builds, unique within its parent.
    site: &'static str,
}

impl ElementNode for ContentElement {
    fn reconcile(&self, ctx: &mut ReconcileCtx<'_>, existing: Option<NodeId>) -> NodeId {
        // `ReconcileCtx` exposes the runtime, not a `Cx`; a scope is entered through one.
        let cx = Cx::new(Rc::clone(ctx.runtime()));
        cx.enter_keyed(self.site, || {
            let built = self.children.build();
            let id = existing.unwrap_or_else(|| ctx.insert(LayoutNode::default()));
            ctx.reconcile_children(id, built);
            id
        })
    }
}
```

This is why the review's §3 is better than what I proposed: the macro does **not** need to know the
type of an arbitrary expression (so ordinary `{expr}` interpolation keeps its exact evaluation
semantics — no hoisting, ever), and it does not need to reach into reconciliation. It numbers the
interpolation site, which it already does for control-flow placeholders, and the runtime does the rest.

### The ownership contract

| Resource | Owner |
| :--- | :--- |
| A signal the caller captured in the recipe | the caller (it is an `Rc` in the closure) |
| Hooks a mounted child creates | that placement's keyed scope |
| Dependencies the recipe's evaluation collects | that placement |
| Effects the mounted children file | that placement's mount |
| The recipe allocation itself | shared (`Children` is an `Rc`) |

> Lexical ownership says what content can *access*. Placement ownership says what content *creates and
> disposes*.

And the portal rule stops being a precedent here: a portal **preserves** logical identity while changing
physical parent (`portal.rs`: children keep the declaring scope). A placement **establishes** identity.
Same machinery, opposite answer, so `portal.rs` is not a model for this.

### Probes, in the order they unblock the API

Ten, from the review, and I would run the first six before writing `ContentElement`:

1. Conditional first placement — the second retains state.
2. Two simultaneous placements — local hooks independent.
3. Captured caller signal — both placements observe it.
4. Repeated rebuild — a retained mount initialises its hooks once.
5. Keyed loop reorder — state follows the key.
6. Remove one placement — only its resources are disposed.
7. Remove the caller during exit — the retained content has a stated lifetime.
8. Nested content recipes — placements compose without collision.
9. Same key across placements — valid, independently reconciled.
10. Same key within a placement — an explicit duplicate-key diagnostic.

4 and 6 are the ones I would not skip: 4 is what "a rebuild is not a remount" means in practice, and 6
is where the caller-owned-scope rule would leak (a scope filed under the caller would survive its own
placement).

### What changes in the phases

P1 stops being "invent a placement segment" and becomes "make a content site a keyed scope", which is
`ContentElement` plus a site number from the macro. P3 (interpolation without `.clone()`) becomes the
same element reached by the sugar path. Nothing in `reconcile_children` has to move.

One correction to my own evidence, accepted: `ElementNode::reconcile` taking `&self` is not proof of
independent mounts, because interior mutability is legal. The real evidence is that mount state lives in
arena nodes, scope-keyed hooks and context descent — and the independent-mount probe stays, as the
review says, because it guards an invariant against future `ElementNode` implementations.

## Implementation, started (2026-12-22)

### The root cause of the sharing defect, located

`component_scope` enters the hook scope **while the element is being built**, not while it is being
reconciled:

```rust
pub fn component_scope<T: IntoElement>(body: impl FnOnce() -> T) -> Element {
    let cx = Cx::expect_current();
    match crate::runtime::panic::boundary("component", || cx.enter(body)) { … }
}
```

`Cx::enter` allocates `Position(n)` from the parent's counter and seats the hooks against it. So a
description *is* its scope: reconciling the same `Rc` into two parents creates two nodes and reuses the
one scope the description already carries. Nothing in reconcile can fix that — by then the state
exists. Identity has to be established per mount, which means the thing that gets reused must be a
recipe that builds descriptions, not a description.

### Landed: `Children` (`dsl/children_content.rs`)

```rust
#[derive(Clone)]
pub struct Children(Rc<dyn Fn() -> Vec<Element>>);

impl Children {
    pub fn new(build: impl Fn() -> Vec<Element> + 'static) -> Self;
    pub fn empty() -> Self;
    pub fn build(&self) -> Vec<Element>;   // fresh descriptions, every call
}
```

Small on purpose: it constructs and nothing else. It does not reconcile, does not own a scope, and has
no opinion about placement.

Measured, in `placement_identity_probe`:

| Case | Nodes | Hook scopes |
| :--- | :--- | :--- |
| Two distinct siblings of one component | 2 | 2 |
| One description mounted twice | 2 | **1** (defect, `#[ignore]`d) |
| One recipe built twice | 2 | 2 |

So the recipe is the answer and the sharing is not a knobs-and-whistles bug: `(2, 2)` from a recipe
against `(2, 1)` from a clone is the whole difference between the two models.

### Two consequences found while landing it

- **A prop named `children` cannot be set by attribute.** `view!` refuses `children=` by name
  (finding #10) — which is right for the nested-RSX position, but it means a `Children`-typed prop has
  to be called something else (`content=`, or the slots of P4). The probes were renamed accordingly,
  and it is worth deciding deliberately rather than discovering it in each component.
- **`From<Vec<Element>> for Children` is a trap and is documented as one.** It exists so a
  prebuilt list still reaches a `Children` argument, and it re-introduces `(2, 1)` the moment the
  result is placed twice. If that conversion survives P2, it should be `#[deprecated]` with this record
  cited.

Next: `ContentElement` (the site-keyed placement element) and the macro's site numbering, then the
remaining eight probes.

### `Children::place` — the placement element

```rust
pub fn place(&self, site: &'static str) -> Element   // ContentElement { children, site }
```

`ContentElement::reconcile` enters `enter_keyed(site)`, builds the content *inside* that scope, and
reconciles the result into its own node. Two things about it are load-bearing and were both learned by
watching a probe fail:

- **It takes `&self`.** A placement borrows its content, so it is legal inside a re-runnable body
  without cloning a `Vec<Element>` — the only clone left is one `Rc` bump for the branch's own capture,
  because a branch body is captured by move.
- **`key()` is the site.** With `key() == None` the child diff paired by position, so hiding the *first*
  site handed the survivor the departed neighbour's node and re-mounted it. With the site as the key,
  the pair is by name and the survivor keeps its mount. This is the plan's "(placement, key)" made
  literal, and it was the difference between `[1, 2, 2]` and `[1, 2]`.

### Measured, after the implementation

`placement_identity_probe` (identity) and `placement_sites_probe` (sites), five green probes and one
ignored:

| Probe | Claim | Result |
| :--- | :--- | :--- |
| one description mounted twice | shares a scope | `(2, 1)` — the defect, `#[ignore]`d |
| two distinct siblings | independent | `(2, 2)` |
| one recipe built twice | independent | `(2, 2)` |
| a rebuild does not remount a fixed site | rebuild ≠ remount | `"11"` → `"11"` |
| hiding one site does not remount the other | the site is the identity | `"12"` → `"12"` → `"121"` |
| a conditional sibling does not disturb its neighbour | engine baseline | scope count unchanged |

### An instrument that lies, worth recording

The first version of these probes logged mounts with `use_effect`, and it reported a remount that was
not happening: **an effect re-arms on every rebuild** (`arm_effect` hands the recalled cell a fresh
effect), so the log counted builds, not mounts, and the "defect" it showed was the instrument. Writing
a signal from inside the effect also panics on a re-entrant borrow (`hooks.rs:1197`), and writing one
during a build feeds back into the rebuild that wrote it. The instrument that works is a per-scope
`use_signal` guard read once — 0 means this scope is new — with the log in a `Signal<String>`.

### What is left

`ContentElement` is landed and keyed; `Children` is landed. Still owed, in order:

1. The component API: `children: Vec<Element>` → `Children`, with the macro wrapping nested RSX as a
   recipe. That is what makes the `(2, 1)` row unreachable rather than merely avoidable.
2. The sugar: `{children}` lowered to a placement, which needs the macro to number the interpolation
   site. Today the author writes `{content.place("site")}`, which is explicit but verbose.
3. Duplicate-key diagnostics at materialise time (finding #2), now that placements have keys.

### Evaluated and rejected: making the macro defer children

The obvious way to make `{children}` work everywhere is to have the view macro wrap nested RSX in a
recipe (`Children::new(move || vec![…])`) so that a component's `children` argument is already reusable.
It was tried, and it does not survive the tree:

```rust
<Provider data={Data::held(outer)}>
    <Provider data={Data::held(inner)}>   // moves `inner` inside the recipe
        <ProvidedReader/>
    </Provider>
</Provider>
```

`Data::held(inner)` moves a value, so the closure is `FnOnce` — and a recipe must be `Fn`, because it
may be built again. The compile error is `E0507` at the call site, in a file that has nothing to do
with children (`context_declaration_probe.rs`). Deferring construction defers the caller's own moves,
which is the review's §1.1 objection arriving from the other direction: it is not just interpolated
expressions that cannot be hoisted, it is the whole child list.

So the macro keeps building children inline, in the caller's scope, exactly as before, and the recipe
is **opt-in**:

| What the component declares | How the call site fills it | Reusable |
| :--- | :--- | :--- |
| `children: Vec<Element>` | nested RSX | no — one description, one scope |
| `content: Children` | `content={kids}` | yes — `place("site")` per placement |

Two knock-on decisions, both made rather than discovered later:

- **A `Children` argument cannot be named `children`.** `view!` refuses a `children=` attribute on
  purpose, so a recipe argument has to be called something else. `content` is the spelling used by the
  probes, and `header`/`footer` are the slot names P4 will add.
- **`From<Vec<Element>> for Children` is gone.** It was a one-line convenience that would hand two
  placements the same descriptions — the `(2, 1)` defect through the front door. Filling a `Children`
  argument is now only possible with a recipe, so the trap is unrepresentable rather than documented.

### The `{content}` sugar, evaluated and declined

A `Children` in a child position still needs `.place("site")`. Making `{content}` enough was tried two
ways and both are worse than the explicit call.

**Type-driven lowering.** `IntoSplice` is the trait every child position goes through, and it has a
blanket `impl<T: IntoElement>` beside its text impls. A site-aware twin would work — `Children` is
deliberately not an `IntoElement`, so `impl<T: IntoElement> IntoSpliceAt for T` beside
`impl IntoSpliceAt for Children` does *not* conflict (checked, not assumed) — but every existing child
type would need a second impl for a parameter it ignores, twice over.

**The site as a source position.** Which needs `proc-macro2`'s `span-locations`, and on stable a real
proc-macro span carries no location anyway, so `Span::start()` answers `0:0` for every site — one
placement for all of them. The alternative is threading a structural path down through
`expand_children_vec` → `children_vec` → `child_expr` and into every control-flow node's lowering, so
that a branch body's index cannot collide with its parent list's.

Both exist to remove one string per placement, and the string is the thing that makes a placement
readable: `place("header")` says which placement it is at the point it is placed. The sugar is declined,
not pending.

### Where the item stands

| Piece | State |
| :--- | :--- |
| `Children` (recipe) | landed, six probes |
| `Children::place(site)` + `ContentElement` | landed, site is the key |
| `Children` as a component argument | landed, `content: Children` at the call site |
| duplicate keys in one list | diagnosed (`IncidentKind::Placement`) |
| one description mounted twice | diagnosed, not repaired |
| presence through a placement | landed, `use_exit` holds and purges |
| `{content}` sugar | declined, with the two evaluations above |
| deferred component bodies | not attempted: it is the same `FnOnce` problem as deferred children |
