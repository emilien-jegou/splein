# accessibility.md — the accessible tree, its state, and what publishes it

The record and the projection exist (`documentation/src/components/sections/67Accessibility.mdx`).
What is left is the half a screen reader actually needs: a live client, and focus in the record.

**A16's second half is fixed 2026-12-10.** Focus is published, not declared: `ControlState` gained no
`focused` field (it could not — a control does not know), and instead `riode_core::a11y` gained a
one-cell publication, `publish_focus` / `published_focus` / `is_focused`. The writer is the one place
focus moves, `InputController::commit`, and the join from a control to a node is the stop's bound
`ElementRef::node_id` — public for exactly this reason. A stop that is registered but not yet
reconciled publishes `None`, which is the truth while nothing on screen is focused. The sampler
projects `AccessibleNode::focused` from it and `bridge` emits AT-SPI's `focused` state name.
`tree_tests::focus_is_projected_from_the_publisher_not_declared` samples three times through a move
and a clear and fails when the projection is removed;
`controller/tests::a_stop_without_a_reconciled_node_publishes_no_focus` pins the fallback against the
tempting `unwrap_or_default()`. The positive end-to-end join (a mounted, focused control sampled from
a live tree) is what the item below will carry, since it needs a running frame.

## p1

Both remaining items are priority 1 (the adversarial review): the record and the projection landed, so
what is left is the half a client can attach to.

- [ ] 🧱 [adversarial/A16] **Publish the tree at run time** — `riode_a11y` has `AtspiSocket::register` and
      `AccessibilityExtension` (tree, generation, `on_change`), and **no crate in the workspace depends
      on it**, so a box's declaration is recorded and read by nothing. Wire the socket on a backend
      thread and re-publish from `on_change`.
  - Why: a declared, correct, tested projection that no client can attach to is a mock. The page says
    so plainly; the item is what makes the sentence false.
  - Where: `crates/core/riode-a11y/src/{socket.rs,extension.rs}`, `runtime/frame.rs` (where the
    snapshot is sampled), `crates/core/riode-facade` (the opt-in that depends on it).
  - Gate: an app registers the socket and `GetItems` from `/org/a11y/atspi/accessible/root` returns the
    sampled tree; a probe drives one attribute change and asserts the generation advanced and
    `on_change` fired once. `EXPOSED` stays the contract — do not add `Accessible` members to make a
    client's assumption true. It also owes the positive focus join: a mounted, focused control, sampled
    from the live tree, reports `focused` on exactly one node.
  - Source: `adversarial.md` A16, first half.

## Decisions that bind

**The record is declared, not derived from behaviour.** One exception is folded rather than declared:
`disabled` and `selected` come from the element's own latches, because two settlements of one fact is
how a control ends up announced as available while refusing clicks. Focus is the opposite shape — the
element does not know it — which is why it is a *publication*: the router that routes Tab writes it
into a single thread-local cell in `riode_core::a11y`, and the sampler reads it. Core does not learn
about `riode-input` and `riode-input` does not own the record.
