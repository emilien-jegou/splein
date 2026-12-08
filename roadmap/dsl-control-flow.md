# dsl-control-flow.md — Rust-style child control flow in `view!`

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

`if` is Rust-shaped now (`engine/child_if.rs`, 2026-12-15); `match` and `for` are still tag-only. The
child-position parser is unchanged otherwise — a raw-token prepass extracts `"if" | "for" | "match" |
"else" | "case"` tags (`crates/core/riode-elements/macros/src/engine/{if_node,for_node,match_node}.rs`,
`flow.rs`, `flow_util.rs`) and splices placeholders before `rstml` sees anything. One fact the
proposal predates: `<if>` takes a trailing presence attribute (`<if cond presence>`,
`presence="wait" | "pop"`, `engine/if_node.rs:1-29`). The bare chain has no spelling for it and takes
the default, so an author who needs `pop` still writes the tag — which is why the tags stay until
parity, not only until the grammar lands.

**What `if` settled, and what the other two inherit:** the shape is read as Rust rather than scanned.
A chain is a condition, a brace body, then any number of `else if` / `else`; the condition is
`syn::Expr::parse_without_eager_brace` — the function rustc uses in a `while` or `match` scrutinee —
and the body is the first brace group whose prefix is a condition. That single choice answers the
brace-boundary item below for this grammar (an unbraced struct literal is refused because syn refuses
it there, a block condition is a block, a closure's braces stay the condition's) and `else`
association (the grammar's, not a scanner's). `match` and `for` each owe the same treatment rather
than their own depth counter.

## Grammar

- [ ] 🧭 **Rust-style `match` in child position** — accept `match scrutinee { PAT [if GUARD] => { …RSX… }, … }`, preserving arm-local bindings, `|` alternatives, guards and exhaustiveness (Rust checks them), and arm laziness.
  - Where: `engine/match_node.rs` today splits `<case PAT if GUARD>` headers with `flow_util::find_ident_depth0`; the new form must not read a guard's `if` as a child-level `if`, and now that `if` *is* a child grammar the two have to be told apart by position — the guard is between `PAT` and `=>`, the chain is a body. `child_if.rs` is the model: `syn` reads the header, the braces it did not consume are the bodies.
  - Gate: patterns with bindings used in nested attribute expressions; unmatched arms build no elements.

  ```rust
  // before — an arm is a tag pair, and the header is a bare Rust scrutinee, not a prop
  <match state.get()>
      <case Some(id) if id > 0> <Row id={id} /> </case>
      <case _> "none" </case>
  </match>

  // after — bindings, guards, `|` alternatives and exhaustiveness come from Rust
  match state.get() {
      Some(id) if id > 0 => { <Row id={id} /> },
      _ => { "none" },
  }
  ```

- [ ] 🧭 **Rust-style keyed `for` in child position** — accept `for item in items key={…} { …RSX… }` (and `for (i, item) in items …`), still lowered to keyed child segments with per-item component hook scopes and generated child keys.
  - Why: this is a keyed, reactive list construct, not a Rust iterator loop; the key clause gives the per-item scope and child identity.
  - Where: `engine/for_node.rs`, `crates/core/riode-core/src/dsl/children_list.rs` (`IntoItems`, `ForKey`), the keyed-list helpers.
  - Gate: reorder preserves component state under `key={|item| item.id}`; `key=_` still opts into index identity; nested loops do not reuse each other's generated identity.
  - Needs: the loop-source contract decided first — `IntoItems<T>` (not `IntoIterator`), vectors/arrays cloned per rebuild, `Signal`/`Computed` collections read, and no accidental double evaluation or consuming the collection.

  ```rust
  // before — `in` and the key live inside a tag header, the body between tags
  <for (i, row) in rows key={|row| row.id}>
      <Row row={row} />
  </for>

  // after — the same keyed construct, header read as Rust, body in braces
  for (i, row) in rows key={|row| row.id} {
      <Row row={row} />
  }
  ```

## Parsing hazards to close while implementing

- [ ] 🧭 **Position-based grammar selection for `if`** — a child-position `if cond { children }` selects elements; an opening-tag `if @name { prop=value }` assigns a property. The parser must pick the grammar from position, not from the word `if`.
  - Where: `engine/flow.rs` dispatch, `engine/props.rs`, `engine/flow_util.rs:192-266` (the `"for" | "if" | "match" | "attr"` scanner).
  - Gate: cases proving both positions unambiguous in one element — `<g @selected={selected} fill=… if @selected { fill=… }> if selected.get() { <text>"x"</text> } </g>`.

  ```rust
  // before — each `if` is told apart by its spelling: a tag for a branch, an arm for a prop
  <g @hovered={hovered} if @hovered { fill=0x27272A }>
      <if hovered.get()> <text fs={13}>"on"</text> </if>
  </g>

  // after — both read as Rust, and position alone decides which grammar applies
  <g @hovered={hovered} if @hovered { fill=0x27272A }>
      if hovered.get() { <text fs={13}>"on"</text> }
  </g>
  ```

- [ ] 🧭 **Token-depth scanning that survives Rust groups** — the prepass may not mistake `if`/`for`/`match` inside an attribute, a Rust block, a closure, a string, a macro token group, or another control node for a child expression; token groups are opaque to the current scanner. **Settled for `if`** (`engine/child_if.rs::child_if_tests`): a group is never opened, an opening tag is skipped by tracking `<`/`>` so the property form `if @name { … }` stays the property grammar's, and the block-condition and closure-brace cases parse. Remaining: the same two cases for `match` and `for`.
  - Gate: a torture case — `if { let x = 1; x > 0 } { <text>"y"</text> }` inside a group, plus a `view!` nested in an attribute block.
- [ ] 🧭 **Brace boundaries between Rust and RSX** — distinguish Rust expression braces (`format!("{value}")`), control body braces (`if c { <text/> }`), nested Rust blocks inside expressions, and braces in macro groups/closures. **Settled for `if`:** there is no depth counter — the condition is `Expr::parse_without_eager_brace` and the body is the first brace group whose prefix parses, so the four brace kinds are distinguished by choice of grammar (rustc's) rather than by a rule this file has to keep in step. Remaining: `match` arm bodies and `for` bodies.
  - Why: a token-depth scanner alone is not obviously sufficient; the grammar must either stay narrow or be backed by a real header/body boundary check.
  - Gate: a documented rule plus cases for each of the four brace kinds, including a body containing `{}`-only content.
- [ ] 🧭 **`else` association and diagnostics parity** — `else` binds to the nearest unmatched `if`; a body must not swallow an enclosing `else`, and dangling/duplicate/malformed `else if` must be diagnosed at the source span. **Settled for the bare chain:** the reader consumes `else` immediately after a body it just closed, so association is structural; a dangling or malformed `else` is a `view!:` error at its own token (`child_if::chain`). Remaining: the tag form's diagnostics (`if_branches::split_branches`) and `match`'s.
  - Where: the existing `<if>` extractor already validates branch ranges (`if_branches::split_branches`) — its diagnostics must not be lost.
- [ ] 🧭 **Content shape rule for control bodies** — state and enforce what a body may contain: multiple siblings, text mixed with elements, empty bodies, fragments, ordinary Rust blocks returning elements. Expect: a control body accepts the same child list as a group, and all resulting elements splice into the parent without a carrier node. **Answered for the bare chain by construction:** a body is handed to `expand_children_vec`, the same function a group's children go through, and `child_control_flow_probe` asserts that two siblings are two children and that a flip swaps one branch's list for the other's. "Fragments" is the one shape left: `<>…</>` is not a child this parser accepts anywhere yet.
- [ ] 🧭 **Hygiene for generated identifiers** — loop indexes and temporaries must not collide with user identifiers, sibling controls, or the placeholder mechanism.
  - Where: `flow_util::placeholder(kind, n)` and the generated scope ids.
  - Gate: a user variable named like a generated temporary compiles and resolves as written; error messages still point at the right span.
- [ ] 🧭 **Whitespace and text-node parity** — `if`/`match`/`for` now appear where the parser expects text or an element; adjacent whitespace, text concatenation and literal handling must not change.
  - Gate: the current text-node test set passes unchanged, plus a body whose text touches the control on both sides.
- [ ] 🧭 **Error recovery and spans** — malformed nested expressions must give useful spans and recoverability, never an opaque parser error, and never silently treat control syntax as text.
- [ ] 🧭 **Control flow inside component children and attributes** — component children go through the generated `ComponentPropsBuilder`; a child control expression must stay in the caller's child scope and must not become component-argument forwarding. Existing diagnostics forbidding `<if>`/`<match>`/`<for>` in attribute values stay meaningful or get equivalents.
  - Where: `crates/core/riode-core/macros/src/lib.rs` (component expansion), `riode-elements/macros/src/view_props.rs`, `props_bundle.rs`.

## Migration and docs

- [ ] 🧭 **Keep the legacy tags until parity, then decide** — additive syntax is the policy: `<if>`, `<match>`, `<for>` keep working while the new grammar lands; removal requires an explicit breaking-change decision and repository-wide coverage first. Both grammars must lower to the same child-segment/reconciliation representation — never two runtime systems.
  - Gate: the regression set for `<if>`/`<match>`/`<for>` (branch laziness, nesting, ordering, `<case>` guards, keyed reconciliation) passes untouched throughout.
- [ ] 🐛 **Correct the documentation the change invalidates** — `.agents/skills/riode-dsl.md` documents a `<for each={...}>` / `<case pat={...}>` spelling the parser does not accept, and describes the keyed list more loosely than `IntoItems`/`ForKey`/`ChildSegment::keyed`/hook-scope actually behave; `conditional-api.md` carries stale statements about component conditions; `better-props-api.md` must keep argument overrides in the opening tag. Examples must show child control flow and opening-tag property conditions side by side. Already corrected by hand, so nothing stale is left there: the `<else>`-as-a-sibling form (`documentation/…/36ControlFlow.mdx`, `.agents/dsl.md` §6.2), the `<for each=…>` header (`36ControlFlow.mdx`'s React table, `libs/desktop.mdx`, `libs/display.mdx`). The skill file is the one still wrong.
  - Why: this is part of the implementation, not a consequence of it — mechanically replacing angle brackets in prose produces false docs.
- [ ] 👁️ **Hand off a human visual/runtime check** — after the parser work, give the exact demo command and the expected behavior; do not claim correctness from compilation or tests.

## Decisions that bind

- Adopt Rust-style child control flow as an **additive** syntax, never as a replacement for opening-tag conditional property assignments.
- Child selection, property selection and component-argument forwarding stay three separate operations with distinct positions and semantics; a body-position `if @name { prop=… }` is out of scope (it would make branch contents ambiguous).
- `for` remains a Riode keyed-list construct spelled in Rust clothes: the optional `key` clause and the `IntoItems` source contract are part of its grammar.
- Key policy is preserved exactly: `key={…}` / `key={|item| item.id}` / function path keep item identity, `key=_` opts into index identity, an omitted key keeps index identity with the existing warning for non-range collections and the exemption for ranges. A literal key stays rejected. Do not change key semantics while changing syntax.
- A closed enum of control constructs stays closed: diagnostics for missing bodies, malformed arms and bad keys are part of the contract, not an afterthought.
