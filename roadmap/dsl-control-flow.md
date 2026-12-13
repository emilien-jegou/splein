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
      `Vec<Element>`. The author's fix is `.clone()`, which is the framework's requirement leaking into
      the call site. `docs/research/dsl-children-edges.md` is the sweep (13 findings, three CRITICAL);
      this item is the fix, and the recommended shape is the macro hoisting a `{expr}` child to a
      local before the closure and cloning at the use site — zero API change, one `Rc` bump per run,
      and the same thing `Provider` already does by hand (`self.children.clone()`).
  - Ranked alongside it by that record: duplicate keys from a clone in one list (silent), mounting one
    `Element` twice (undefined), children under `for` multiplying a subtree, and presence/`use_exit`
    composed with a component's children.
  - Gate: `mod conditional_children`'s probe written as plain `{children}` (no `.clone()`) compiles and
    still reports zero children closed, one open; a second probe asserts a cloned keyed child is
    refused or re-keyed rather than silently collapsing; a third covers `use_exit` on children that
    leave with a branch.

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
