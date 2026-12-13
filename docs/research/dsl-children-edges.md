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

3. **Mounting the same `Element` twice is never stated as legal or illegal.** `Element` is
   `Rc<dyn ElementNode>` and `reconcile` takes `&self`, so the same Rc can be reconciled into two
   different parents. Nothing documents whether that shares state (it should not) or is undefined.
   `Provider` reconciles `self.children.clone()` today, which is the same question asked of the
   framework itself — a `Provider` whose children are used twice is in the same position.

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

## The plan

### The diagnosis, in one sentence

A child list is a **value** (`Vec<Element>` of `Rc<dyn ElementNode>`, moved once) sitting in a DSL whose
dynamic positions are **recipes** (closures the engine runs again whenever the condition changes), and
every one of #1, #2, #3, #5, #9 and #4 is that mismatch showing up somewhere different.

That framing rules out the cheap fixes. Making `{children}` clone automatically fixes #1 and nothing
else: a clone is a second reference to *the same nodes*, which is #2 (duplicate keys) and #3 (one
element in two parents) by construction. A child list cannot be both one identity and reusable.

### The decision

**Content crosses a component boundary as a recipe, not a value.**

```rust
// The one content type. Clone is a refcount bump, and taking it builds fresh nodes.
#[derive(Clone)]
pub struct Children(Rc<ChildrenInner>);

struct ChildrenInner {
    /// The scope the children were *written* in, so hooks inside them belong to the caller.
    scope: ScopeIdentity,
    /// Re-runs the caller's RSX. Cheap: it builds, it does not reconcile.
    build: RefCell<Box<dyn FnMut() -> Vec<Element>>>,
}

impl Children {
    /// A fresh instance. Called once per position the component places them in.
    pub fn take(&self) -> Vec<Element> { /* enter scope, run build */ }
    pub fn is_empty(&self) -> bool { /* … */ }
}
```

The call site does not change:

```rust
<Card>
    <row key="a">"first"</row>
</Card>
```

but the macro emits a closure instead of an eager `Vec`, and the component says:

```rust
#[component]
fn Gate(children: Children, open: Signal<bool>) -> impl IntoElement {
    view! {
        <col gap=8>
            if open.get() {
                {children.take()}          // legal: taking is not moving
            }
        </col>
    }
}
```

What each finding becomes:

| # | Today | With a recipe |
| :--- | :--- | :--- |
| 1 | `E0507`, workaround `.clone()` | `{children.take()}` is a method call; the `Fn` closure only clones the `Rc` |
| 2 | duplicate keys from a clone | every take mints its own keys, so two placements cannot collide |
| 3 | one `Element` in two parents | two takes are two subtrees; double-mounting stops being expressible |
| 4 | presence inside presence, unverified | each take is a subtree the component places, so the leaver has one contract |
| 5 | `for` multiplies one list | still legal, and now well-defined: N takes are N independent instances |
| 6 | children cannot be re-rendered | the recipe can be taken in a `for`, in a branch, or on demand |
| 7 | no named slots | a slot is the same type: `header: Children` |
| 9 | empty list still wrapped | an empty take yields no children, and no presence wrapper is made for none |
| 13 | which argument gets the nested RSX | unchanged by itself; #7's slots answer it |

What it costs, stated plainly: **a re-take rebuilds**, so hooks inside children restart every time they
are taken twice. That is already the truth of a branch (a branch mounts fresh state), so the recipe is
the DSL being honest rather than a new limitation — but it does mean the pattern "keep a stateful
subtree alive across a branch" needs a box that stays mounted, not a branch, and that is worth
documenting next to `presence.md`.

### What about element props?

Same rule, one level out: **a prop is data; content is a recipe.** A `Vec<Element>` prop is neither,
which is why #7 and #13 exist. So:

- a component argument typed `Children` receives nested RSX (or a named `<slot>`);
- a component argument typed `Prop<T>` / `Signal<T>` / a plain `Clone` value receives data;
- a component argument typed `Vec<Element>` becomes a lint error naming the two right answers.

Named slots ride on the same type, and are the answer to "which argument gets the nested RSX":

```rust
#[component]
fn Card(header: Children, children: Children) -> impl IntoElement {
    view! {
        <col rounded=10 p=12 gap=8>
            {header.take()}
            {children.take()}
        </col>
    }
}

// caller — named content is named:
<Card>
    <slot name="header">
        <text text:fs=15>"Title"</text>
    </slot>
    <text>"body"</text>
</Card>
```

### Phases, each shippable and each gated

- **P0 — make today's behaviour honest, no API change.** The macro hoists a `{expr}` child to a local
  before the closure and emits a clone at the use site, so `{children}` compiles and means what it
  says; a build-time duplicate-key check refuses two siblings with one key (#2); a lint refuses a
  `Vec<Element>` argument that is not named `children` and a `{children}` used in two positions (#3 by
  convention, until P1 makes it unrepresentable).
  *Gate:* the `conditional_children` probe compiles without `.clone()`; a probe asserts two same-keyed
  siblings are refused with a diagnostic naming both; a passing `use_exit`-on-children probe.
- **P1 — `Children` exists and components take it.** `dsl/children_value.rs` (name TBD: `Children` is
  free), the macro emitting a recipe, `Children::take`, `into_children` for the call site's nested RSX.
  `children: Vec<Element>` still compiles through a deprecated `From<Children>` that takes once.
  *Gate:* branch, re-take, two placements, `for`, and empty — five probes, plus the existing
  `control_flow_edges_probe` suites unchanged.
- **P2 — remove the value form.** Delete the deprecated conversion, delete the hoist from P0 (dead),
  update every in-tree component and the docs snippets. This is the breaking release note.
- **P3 — named slots** (`header: Children` + `<slot name=…>`), the compiler refusing an unknown slot
  name at the tag, and the LSP vocabulary learning `Children` so `children: true` stops being a
  convention.
- **P4 — presence and lifetime audit.** `use_exit` on children under a branch, under `Block` mode, and
  under a re-take; `docs/research/`'s four presence findings become probes. Plus one docs page:
  *"a branch mounts fresh state; a box that stays mounted keeps it"*.

### The one thing I would decide before P1 starts

Whether the recipe is **session-scoped** (a take inside a branch reuses the node ids of the previous
take, so state survives a close-and-reopen) or **fresh every take** (state restarts, keys are new).
Fresh is simpler and matches a branch today. Session-scoped is what a user actually wants from a
disclosure panel and would mean threading the take's position into the key path — a bigger change that
belongs in its own item, not smuggled into P1.
