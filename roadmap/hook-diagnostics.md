# Hook diagnostics

When hooks are recalled after rebuilding, authors need a located diagnostic instead of silently
receiving another hook's state. Scope the checks to whichever component lifecycle is selected.

## p1

- [ ] 🐛 **Report hook type and order mismatches** — retain hook kind and location metadata and
  report the owner and previous/current site when a recalled hook shifts.
  - Why: ordinal `recall_value` treats type mismatch as a miss, while same-type shifts can silently
    exchange state.
  - Where: `crates/core/riode-core/src/reactive/hooks.rs`, hook state and component identity.
  - Gate: skip, insert and reorder hooks of matching and differing types; assert useful diagnostics,
    no state alias and no false report for an unchanged component.
  - Needs: decide persistent setup versus rebuilt hooks; use location for diagnosis, not an
    unproven identity scheme.
  ```rust
  // before — an earlier ordinal hook can disappear on rebuild
  if show_extra { let _extra = use_signal(0); }
  let count = use_signal(0);
  // after — the same mistake reports the two hook sites instead of swapping state
  if show_extra { let _extra = use_signal(0); }
  let count = use_signal(0);
  ```

- [ ] 🧭 **Explain keyed collisions and helper reuse** — keep location and identity in duplicate-key
  errors and provide a safe route for repeated custom hooks.
  - Why: a source location cannot alone distinguish two calls to the same helper or loop.
  - Where: `crates/core/riode-core/src/reactive/hooks.rs`, component/list scope entry.
  - Gate: call one custom hook twice, repeat it in a keyed list and intentionally duplicate a key;
    assert independent state for valid cases and a located remedy for the invalid one.
  - Needs: preserve `use_signal!` identity until a replacement is demonstrated.
  ```rust
  // before — the same helper's explicit key can collide in one owner
  let first = use_keyed_toggle();
  let second = use_keyed_toggle();
  // after — calls are independent or the diagnostic explains the required scope
  let first = use_keyed_toggle();
  let second = use_keyed_toggle();
  ```
