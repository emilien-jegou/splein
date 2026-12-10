# accessibility.md — the accessible tree, its state, and what publishes it

The record and the projection exist (`documentation/src/components/sections/67Accessibility.mdx`).
What is left is the half a screen reader actually needs: a live client, and focus in the record.

## p1

Both items are priority 1 (the adversarial review): the record and the projection landed, so what is
left is the half a client can attach to.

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
    client's assumption true.
  - Source: `adversarial.md` A16, second half.

- [ ] 🧱 [adversarial/A16] **Project focus from the controller that routes it** — `ControlState` deliberately has no
      `focused` field: live focus belongs to `riode-input`'s controller and core cannot depend on it.
      The state names a control reports are the record's; focus is a fact the *input* layer owns.
  - Why: a client that cannot ask "which control has focus" narrates a caption rather than a live
    application, and the missing piece is the one fact that changes every time the user presses Tab.
  - Where: `crates/ui/riode-input/src/controller.rs` (the focus owner), `crates/core/riode-core/src/a11y.rs`
    (the field), `crates/core/riode-a11y/src/tree.rs` (the projection), and the door between them —
    core must not learn about `riode-input`, so the controller publishes into the record the way a
    signal publishes into a prop.
  - Gate: focus a control, sample the tree, and assert exactly one node reports `focused`; move focus
    and assert the previous node reports `false`. The door that carries it is named in the item that
    lands it, not invented here.
  - Source: `adversarial.md` A16, residual stated on the page.

## Decisions that bind

**The record is declared, not derived from behaviour.** One exception is folded rather than declared:
`disabled` and `selected` come from the element's own latches, because two settlements of one fact is
how a control ends up announced as available while refusing clicks. Focus is the opposite shape — the
element does not know it — which is why it needs a publishing door rather than a fold.
