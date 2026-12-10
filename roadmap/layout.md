# layout.md — the solver contract

One item, and it is a boundary rather than a repair: the layout passes read and write retained nodes in
place, so "layout of a frame" is not a value anything can be handed, restarted, measured or run off the
caller's thread.

## p1

Priority 1 (the adversarial review): the boundary every other layout item keeps bumping into.

- [ ] 🧱 [adversarial/A20] **Layout is a solver with a contract, not a walk over mutable framework state** — the layout
      passes read and write retained nodes in place, so a partial pass leaves the tree describing
      half a frame and nothing can be measured, restarted or run off-thread.
  - Why: this is the boundary the other layout work keeps bumping into (`frame-integrity.md`'s partial
    frame is the same shape one layer up).
  - Where: `crates/core/riode-core/src/layout/`, `pipeline/compile/`.
  - Gate: layout is a function from an input snapshot to an output snapshot, asserted by running it
    twice from one snapshot and getting identical results, with the retained tree untouched in between.
  - **Half that gate exists as of 2026-12-12** (`crates/core/riode-core/src/layout/purity_tests.rs`,
    667 core tests green). Two properties hold and are asserted: the pass is idempotent (a second pass
    over an unchanged tree lands every box where the first did) and history-independent (a tree that
    has laid out at one width and is then asked for another lands where a tree built fresh at that
    width lands). The first fails if a pass reads state it wrote; the second fails if a node is removed
    rather than recomputed, or if a cache outlives the pass. The third probe records what the deck
    still cannot do: the input and output snapshots are the same memory — `layout_node_full` takes
    `&mut TreeArena` and writes as it walks — so "the retained tree untouched in between" has nothing
    to compare against. A snapshot value is the fix, and that is what remains.
  - Source: `adversarial.md` A20.
