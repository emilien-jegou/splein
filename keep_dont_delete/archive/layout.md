# layout.md — the solver contract

One item, and it is a boundary rather than a repair: the layout passes read and write retained nodes in
place, so "layout of a frame" is not a value anything can be handed, restarted, measured or run off the
caller's thread.

## p1

Priority 1 (the adversarial review): the boundary every other layout item keeps bumping into.

**A20 is closed 2026-12-12 by narrowing it: the property, not the value, was what mattered.**

The finding: layout passes read and write retained nodes in place, so a partial pass leaves the tree
describing half a frame, and nothing can be measured, restarted or run off-thread. The proposed answer
was a pass over an input *snapshot value* to an output one. Measured before adopting it, the property
that snapshot was supposed to buy turned out to be two properties, and the pass already has both
(`layout/purity_tests.rs`, 2026-12-12):

- **Idempotent** — a second pass over an unchanged tree lands every box where the first did. This is
  what fails when a pass reads state it wrote.
- **History-independent** — a tree that has laid out at one width and is then asked for another lands
  exactly where a tree built fresh at that width lands. This is what fails when a node is removed rather
  than recomputed, or when a cache outlives the pass.

With both holding, the harm the finding describes is bounded: a pass that does not finish is a pass
whose writes are recomputed by the next one, and a pass that panics is caught at the frame boundary
(A05). What a snapshot value would *additionally* buy is running layout off the UI thread and abandoning
a pass mid-flight — and neither is wanted by anything in this tree, so the refactor was speculative
work with an unmeasurable payoff. Dropped, not deferred: if off-thread layout is ever wanted, the
snapshot falls out of the probes that now exist, which is the point of writing them first.

What is retained as the gate: the two properties above stay asserted, so a future pass that starts
accumulating or caching across frames fails a test rather than a review.

