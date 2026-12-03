# Behavioral audit — animation and toolkit surfaces

Date: 2026-12-03. Scope: every animation path (clock, timeline, spring, variants, drag,
layout allocation) and the toolkit crates (store, query, router, net, util, intl), plus
the engine plumbing they run over. Method: full test sweep, then adversarial reads of the
riskiest code (boundary conditions, stale caches, panics on edge input, float hazards).
Scores are severity × confidence, 1 (trivial) to 10 (ship-blocking).

## Findings

| # | Finding | Score | Status |
| --- | --- | --- | --- |
| 1 | **`Size::Fixed` width used as the shrink floor.** `measure_min_size` treated the declared width as the `min-*: auto` floor, so every fixed-width box was unshrinkable and `distribute_shrink` never gave — overflow went undistributed in any row that needed it. The highest-impact bug found: silently wrong layout on every overflowing line. | **9** | FIXED (`57d44c2e`) |
| 2 | **`WriteBehind` flush order nondeterministic.** `due()` walked a `HashMap`, so the documented "stop at the first error, everything after stays pending" promise served keys in hash order — a failed put could orphan an arbitrary subset. | **6** | FIXED (`84268528`) |
| 3 | **`Storage` final-write race.** The flusher thread's arc-count exit check raced writes in its last 40 ms window: a final write could vanish ("my setting did not stick"). Now drained synchronously on drop. | **5** | FIXED (`ad0771f1`) |
| 4 | **Clock step requests double-advanced a running frame.** A request stacked an extra quantum on top of the frame's own, so a `request_step`-heavy path ran animations faster than the time scale says. | **4** | FIXED |
| 5 | **`progress()` overshoot.** A finished timeline could read 1.0000001; clamped at the accessor. | **2** | FIXED |
| 6 | **`selection_bands` recomputed its normalization per span.** Wasted work per frame per span, not a correctness bug. | **2** | FIXED |
| 7 | **No randomized scene equivalence test.** The engine's byte-level paths (`Batch::plan` merges, capture pooling) are covered only by hand-written cases; a reordering/merge bug that the fixed fixtures miss would ship. A fuzzer replaying random scenes and asserting pixel-identity under reordering would close it. | **4 (risk)** | OPEN |
| 8 | **Mitre joins were only tested turning one way.** The CW case now pinned; was a latent untested path, not a found defect. | **3 (was latent)** | FIXED |
| 9 | **Spring/velocity flicker on noisy signals.** `use_velocity` reports any 1-ulp change; a jittery source flickers the readout. Cosmetic, motion-smoothing is a design choice. | **2** | OPEN (design) |
| 10 | **Fixture/demo crates cannot link test binaries** (`addr2line` duplicate-std). Environment quirk, no user impact; masks `--workspace` test sweeps. | **2** | OPEN (env) |

## Verified sound (adversarially read, no defect found)

- Fill tessellation: degenerate, NaN, self-intersecting, and touching-contour inputs all
  degrade correctly (stress probes now part of the suite).
- The reactive hook lifecycle: `use_query` client identity, `use_stored` scoping,
  router guards, cancel-on-reenter.
- The engine planner's painter-order invariants: run partitioning, layer barriers, and
  the bounds/reorder interplay read correctly against the documented contract.
- Text selection caret/cluster math against multi-byte content.

## Standing risk

The one uncovered surface is the fuzzer gap above: the engine has no randomized
differential test. Everything else in the animation and toolkit stack is now either
tested, fixed, or flagged with its specific reason.
