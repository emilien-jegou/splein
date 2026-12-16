# dsl-control-flow.md — Rust-style child control flow in `view!`

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

The grammar landed on 2026-12-15: `if cond { … } else if cond { … } else { … }`,
`match scrutinee { PAT [if GUARD] => { …children… }, … }` and
`for item in items key={…} { …children… }` are accepted between children, and each lowers to the *same*
node its tag form builds (`IfNode`, `MatchNode`, `ForNode`) — one runtime representation, one presence
contract, one set of generated keys, never two systems. What remains is a decision this file cannot
make (removing the tags) and the owner's eye.

## The rules the three grammars follow

They are recorded here because they are what a fourth construct would have to inherit; each is pinned
by a test named below.

- **The shape is read as Rust, never scanned.** A chain is a condition, a brace body, then any number
  of `else if` / `else`; the condition is `syn::Expr::parse_without_eager_brace` — the function rustc
  uses in a `while` or `match` scrutinee — and the body is the first brace group whose prefix parses
  that way. `match` reads its scrutinee identically and splits an arm at the top-level `=>`; `for`
  reads the pattern before `in` and the iterator in a `for`-loop position. One choice, three
  constructs: an unbraced struct literal is refused because syn refuses it there, a block condition is
  a block, a closure's braces stay the condition's, and `else` association is the grammar's rather
  than a scanner's (`child_if_tests`, `child_match_tests`, `child_for_tests`).
- **A group is never opened.** The prepass walks one token level, so Rust's own `if`/`match`/`for` in
  a braced attribute or a child block stay Rust's, and a control chain inside another control's body
  re-enters the expansion with its own tables. Generated temporaries live in their own closures, so an
  author's `__riode_it` is still theirs (`control_flow_edges_probe::scanning_and_hygiene`).
- **Position decides, and `@` is the discriminator.** A bare `if` inside an opening tag is the
  property form; a bare `if` between children is a chain. The prepass tracks `<`…`>` regions and skips
  a word followed by `@`, so both can appear in one element
  (`child_control_flow_probe::both_positions`).
- **A body is an ordinary child list.** It is handed to `expand_children_vec`, the function a group's
  children go through, so several siblings, text mixed with elements and an empty body all work, and
  the result splices into the parent with no carrier node (`child_control_flow_probe`).
- **A control segment is a child anywhere.** `IntoSplice for ChildSegment` is what makes a branch, an
  arm or a keyed row usable in a *component's* child position, where the children are a
  `Vec<Element>`; it is evaluated where it is spliced, the same contract a `{expr}` child has
  (`control_flow_edges_probe::component_child`).
- **`for` is the keyed list, not an iterator loop.** `key=` is read by `for_node`'s own parser, so
  `key={.id}`, `key={|item| …}`, `key=_` and a path mean the same in both spellings, and a literal
  key stays rejected. A closure key needs its parameter type written (`key={|row: &u32| *row}`)
  because it sits inside the closure the expansion generates — a pre-existing wart of the tag, and the
  reason the key clause may one day take a *map* rather than a closure.
- **A malformed construct is a `view!:` error at its own token** — a missing `=>`, a body that is not
  a brace block, a dangling `else` — not an opaque parser failure and never silently text
  (`child_if_tests::a_malformed_chain_names_its_own_fault`,
  `child_match_tests::a_malformed_arm_names_its_own_fault`). Spans are the author's tokens; asserting
  the rendered text would need a UI harness this workspace does not vendor, so the message is what the
  tests pin.

Two tag-form bugs were found by writing the bare forms, and both are worth remembering: `<match>` had
never compiled (`ChildSegment::Dynamic` was handed a segment list where it wants a producer of
elements, and nothing in the tree expanded one), and a trailing `else` panicked the macro instead of
erroring. `child_control_flow_probe::the_match_tag_form_builds_the_same_arms` and the `else` case in
`child_if_tests` are the tests that would have caught them.

## Migration and docs

- [ ] 👁️ **Hand off a human visual/runtime check** — the parser work is done and every claim above is
  pinned headless; what no test can say is that a branch's pixels land where the tag's did. Run
  `devenv shell -c "spleen nu scripts/toolbox.nu example demo1"` with an `if`/`match`/`for` in the hot
  view, and check three things: a branch that flips does not shift the layout around it, a keyed row
  keeps its own state across a reorder, and a component's control child appears inside the component
  rather than replacing it. Expected: identical to the tag spellings, one vsync of reactivity
  included.

## Decisions that bind

- Adopt Rust-style child control flow as an **additive** syntax, never as a replacement for
  opening-tag conditional property assignments.
- Child selection, property selection and component-argument forwarding stay three separate operations
  with distinct positions and semantics; a body-position `if @name { prop=… }` is out of scope (it
  would make branch contents ambiguous).
- `for` remains a Riode keyed-list construct spelled in Rust clothes: the optional `key` clause and the
  `IntoItems` source contract are part of its grammar.
- Key policy is preserved exactly: `key={…}` / `key={|item| item.id}` / function path keep item
  identity, `key=_` opts into index identity, an omitted key keeps index identity with the existing
  warning for non-range collections and the exemption for ranges. A literal key stays rejected. Do not
  change key semantics while changing syntax.
- A closed enum of control constructs stays closed: diagnostics for missing bodies, malformed arms and
  bad keys are part of the contract, not an afterthought.

- [ ] 🧩 **A child value survives a dynamic position** — `{children}` inside a branch, an arm or a row
      body is `E0507` today: the body is a re-runnable closure, so it may not consume a moved
      `Vec<Element>`. `docs/research/dsl-children-edges.md` is the sweep (13 findings) and the record of
      what has landed since.
  - **Landed 2026-12-22:** `Children` (`dsl/children_content.rs`) — a recipe a component can build or
    place; `Children::place(site)` with a `ContentElement` whose reconcile seats the placement's own
    keyed scope; the site is also the element's key, without which the diff handed a survivor its
    departed neighbour's node; `Children` is a component argument type (`content: Children`), filled at
    the call site. Six probes across `placement_identity_probe` and `placement_sites_probe`, and
    `IncidentKind::Placement` files a diagnostic when one child list carries two children of one key
    (`duplicate_key_tests`). Documented for authors in `80ComponentReference.mdx`.
  - **Rejected, with the reason recorded:** having the view macro wrap nested RSX in a recipe. It defers
    the caller's own moves — `Data::held(inner)` inside nested RSX becomes an `FnOnce` capture — so it
    breaks call sites that have nothing to do with children. Children stay built inline, and the recipe
    is opt-in.
  - **Presence over a placement landed 2026-12-22:** a component inside placed content that declares
    `use_exit` holds the box past its site's removal and is purged when the run lands
    (`placement_presence_probe`, validated by taking the departure out and watching the hold assertion
    fail).
  - **Declined:** the `{content}` sugar. A `Children` is not an `IntoElement`, so a site-aware
    `IntoSplice` twin is *possible* without a coherence conflict (checked), but it would double every
    existing child impl for a parameter they ignore, and a source-position site is unavailable on stable
    (no `span-locations`, `Span::start()` is `0:0`). `place("header")` names the placement where it
    happens, which is the better spelling anyway.
  - **Still owed:** the `(2, 1)` defect itself — one `Element` reconciled into two parents shares one
    hook scope, because `component_scope` seats the scope at construction (`cx.enter`), and repairing it
    means deferring component bodies, which is the same `FnOnce` problem that killed deferred children.
    It is diagnosed now (`NamedComponentBoundary` names the component and both nodes) and the probe that
    shows it stays `#[ignore]`d.
  - Gate: the two `#[ignore]`d probes go green, a `{content}`-in-a-branch probe compiles, and a
    `use_exit` probe shows a placed subtree leaving on its own departure.
- [ ] 🕳️ **A branch can no longer choose how its leaver leaves** — the behaviour is intact: `if` and
      `match` wrap every branch child in `presence_wrap(e, PresenceMode::Wait)`, the `Remove` arm calls
      `start_departure` (which is inherited down the removed subtree, so a `use_exit` anywhere inside
      holds the whole subtree on screen), keeps the leaver in the parent's child order and purges it
      when the run lands — pinned by `a_departing_component_keeps_its_state_until_its_run_lands`
      (state survives the logical removal; the purge is where the hooks go). What is gone is the *mode*:
      `if_node` and `match_node` hardcode `Wait`, so nothing in the DSL mints
      `presence_wrap(e, Pop)` any more and the `ChildOp::Remove` arm that handles `Pop` is unreachable
      from an author's keyboard. "Siblings reflow immediately while the leaver animates as a ghost" has
      no spelling. `use_exit_block` still expresses the incoming-waits case, through the departure's
      `blocks` flag rather than through `PresenceMode::Block`, so that one survived.
  - Where: `if_node::expand` / `match_node::expand` take a mode from somewhere an author can name — a
    `presence="pop"` child prop read by `ElementNode::presence_mode`, which is the door that already
    exists for `PresenceWrapped` — rather than a hardcoded constant.
  - Gate: a probe flips a branch and asserts the leaver's siblings reflow on the removal frame under
    `Pop`, and do not reflow until the run lands under `Wait`; a second asserts the default is still
    `Wait`, so nothing changes for an author who says nothing.
- [ ] ♻️ **A re-evaluated segment disposes handles its rows still read** — a live `if` between
      children is re-evaluated *without* re-creating the rows it already painted, so a `use_signal`
      owned inside that body is a slot whose generation moves while a painted child still holds the
      old handle: `stale SignalId: slot N is at generation 1, handle names 0`, thrown from
      `dispose_signal` during `finish_node_binding` and surfacing on the next paint drain
      (`GroupElement::prop_with_condition` → the child's `fill` closure). `examples/draw` reproduces it
      in one line: the shape picker is mounted under `if picker.get()`, and its body ran three times on
      the first frame while the rows underneath it painted with the previous run's `Signal<usize>`.
  - Why: the workaround is a rule no author can guess — *never own a hook in a subtree a flow node
    re-evaluates* — and it pushed the demo's card state up into the board to stay green. Any app that
    writes the natural thing (`use_signal` in the component under an `if`) crashes on frame one.
  - Where: `reactive/runtime.rs` (`close_rebuilt_window`'s sweep, `dispose_signal`) and the
    re-evaluation path in `runtime/scheduler.rs` (`apply_node_binding` → `finish_node_binding`); either
    the sweep keeps a slot alive while a registered binding can still read it, or re-evaluation
    re-derives its whole subtree so no painted element outlives its owner.
  - Gate: the demo's card goes back to owning its own `use_signal`, `cargo run -p draw --bin
    draw_probe` drains eight frames with no panic, and a probe that rebuilds a branch whose body owns a
    signal and reads it from a child component paints afterwards.
- [ ] 🧹 **The children lowering owes the lint gate** — the working tree that carries the
      placement/children work is red on the gate, and the findings are recorded here because the
      lowering is this file's code, not the docs agent's:
  - `component_expr.rs` is 341 raw lines against the 250-code-line budget; the split that was drafted
    moved the two name-shaped helpers (`component_axis_write`, `value_by_name`) to an
    `engine/component_value.rs` and was reverted only because the working tree is shared.
  - clippy regressions against the baseline: `needless_borrow` ×7 (four pass-through `&` in
    `lower_attributes`'s `component_when_entries` call, three `&key` calls in `generic.rs` where the
    callee takes `&str`), and `too_many_arguments` ×5 new (`lower_attributes`, the two
    `lower_conditional_attribute*` walkers, `apply_element_attribute`, `ast.rs::predicate`); the
    siblings' answer is the allow-with-reason (`component_arms.rs:19` is the precedent) or a bundled
    `Dispatch` struct.
  - The bench half (`numeric_event_value` moved into `event_validation`, `is_multiple_of` in
    `recorder.rs`) is already applied in the working tree and matches the file's own style — keep or
    redo at whoever lands this.
  - Gate: `cargo lint` exits 0 with no new violations and no clippy regression.
