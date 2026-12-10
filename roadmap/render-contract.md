# render-contract.md — program identity, the paint ABI, and the boundary around them

Three questions: what makes two paint programs the same program, what a pass is allowed to declare
about itself, and how much shader vocabulary the "neutral" core carries.

The first is answered once now (`foundation::hash_descriptor`) and the chunk key and the shader cache
differ only in what they add on top — instance identity against nothing — which is a decision, not a
divergence. The second has a door (`revision()`) with one half enforced by a probe. The third is the
item left in this file: the paint ABI is still a WGSL string in a crate that calls itself neutral.

## p1

Both items are priority 1 (the adversarial review): a program identity that silently serves stale
pixels is worse than a slow frame, and an ABI whose central door names a shader language is neutral
by declaration only.

- [ ] 🧱 [adversarial/A07] **A pass whose uniforms are not a pure function of geo says so** — the
      door and the key are both there (`Pass::revision()`, hashed by `hash_chain`), and **the first
      half is now enforced instead of reviewed**: `pass_identity_probe.rs` scans `crates/core` and
      `crates/engines` for an `impl Pass for` whose struct holds interior state (`Cell`, `RefCell`,
      `Signal`, `Mutex`, `RwLock`, `Atomic`, `OnceCell`, `OnceLock`) and fails when that impl does
      not override `revision`. What is left is the *second* duty in the trait's doc, which no
      detector can see: returning a new revision re-keys the cache, it does not schedule damage, so a
      pass whose output changes without the tree changing has to mark the damage itself or the frame
      that would re-play the stale uniforms never paints.
  - Why: the residual is a pass that re-keys correctly and still shows the old pixels, because
    nothing repainted. It needs the first shipped stateful pass to have a damage path to hang off;
    until one exists, the duty is unexercised and the probe only holds the declaration half.
  - Where: `crates/core/riode-core/src/foundation/pass.rs` (`revision`'s doc, the damage duty),
    `crates/core/riode-facade/tests/pass_identity_probe.rs` (the declaration half, landed).
  - Gate: the first pass with real state lands with both halves — the `revision` the probe now
    requires, and a damage mark on the frame its state changes in, pinned by a probe that changes
    only that state and asserts the frame repainted *and* re-keyed.
  - Source: `adversarial.md` A07, residual of the landed structural key.

- [ ] 🧱 [adversarial/A12] **The neutral core stops naming shader vocabulary** — `riode-lint`'s `backend-vocabulary`
      rule exempts `wgsl` *because* `Pass::wgsl` lives in core, so the rule cannot see the leak it was
      written for.
  - Why: a "backend-neutral" crate whose paint ABI is a WGSL string is neutral by declaration only, and
      the lint rule that should say so is muted by the same decision.
  - Where: `crates/core/riode-core/src/foundation/pass.rs`, `crates/riode-lint/src/neutrals.rs`
      (the word list), `crates/core/riode-primitives/`.
  - Gate: `wgsl` joins the policy's word list and reports nothing, because the ABI moved.
  - Source: `adversarial.md` A12.

## Decisions that bind

**A pass's identity is structural, and the door for the rest is `revision()`.** The chunk key hashes
body, lane count, needs, blend and space (`scene/command.rs::hash_chain`); a pass whose uniforms are a
pure function of the geo it reads needs nothing else, and a pass with real state owns a revision and
folds that state into it. There is no per-pass "identity" value to keep in step — the same reason
`Pass` gains no instancing word (`batching.md`).

**Two keys, two questions, one definition of a program (A08).** The chunk key answers *is this the
same paint content* and hashes instance identity (allocation address, `revision`) on top; the engine's
material cache answers *is this the same generated code* and hashes nothing but the declared facts.
Both ask `foundation::hash_descriptor` for those facts — body, lane count, needs, blend, space — so
the two can no longer enumerate different ones, which is how `space` came to be in the composer and
in neither key. Widening either key to the other's question is what reopens the class of bug the
shared function closed.

**The surface quad's vertex count is one number (A13).** There is no topology declaration anywhere in
the tree: every surface and overlay draw is a generated quad, `pass.draw(0..SURFACE_VERTICES, 0..1)`
in `renderer/material_runner/surface.rs`, over the corner array the vertex shader indexes with
`vertex_index`. The constant is published by `riode-render-contract` beside the WGSL it describes, and
`module_tests.rs` asserts the shader's half, because an out-of-bounds `vertex_index` is garbage rather
than an error. A pass cannot claim a topology, so the mismatch A13 predicted has no way to be
expressed.
