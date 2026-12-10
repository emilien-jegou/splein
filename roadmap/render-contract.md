# render-contract.md — program identity, the paint ABI, and the boundary around them

Three questions that have four answers today: what makes two paint programs the same program, what a
pass is allowed to declare about itself, and how much shader vocabulary the "neutral" core carries.
The structural chunk key and the shader cache are the two places that answer the first, and they do not
share a definition.

## p1

Every item here is priority 1 (the adversarial review): a program identity that silently serves stale
pixels is worse than a slow frame, and the four entries below are the answers 'the same program'
currently has.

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

- [ ] 🧱 [adversarial/A08] **One definition of a program, shared by the shader cache and the chunk key** — the shader
      cache keys compilation by its own tuple while the chunk key hashes the pass structurally, so two
      answers to "is this the same program" exist and can disagree.
  - Why: a disagreement is either a redundant compile or a cache hit for a program that changed —
    the second is wrong pixels on the frame a body is edited.
  - Where: `crates/engines/riode-engine-wgpu/src/material_pipeline.rs` (the cache),
    `crates/core/riode-core/src/scene/command.rs::hash_chain`, `foundation/pass.rs`.
  - Gate: a probe that compiles two chains the two keys call equal and asserts the same pipeline is
    returned, plus one where they disagree today and the shared key makes the chunk miss.
  - Source: `adversarial.md` A08 (not re-verified here; the audit's evidence is the two key sites).

- [ ] 🧱 [adversarial/A12] **The neutral core stops naming shader vocabulary** — `riode-lint`'s `backend-vocabulary`
      rule exempts `wgsl` *because* `Pass::wgsl` lives in core, so the rule cannot see the leak it was
      written for.
  - Why: a "backend-neutral" crate whose paint ABI is a WGSL string is neutral by declaration only, and
      the lint rule that should say so is muted by the same decision.
  - Where: `crates/core/riode-core/src/foundation/pass.rs`, `crates/riode-lint/src/neutrals.rs`
      (the word list), `crates/core/riode-primitives/`.
  - Gate: `wgsl` joins the policy's word list and reports nothing, because the ABI moved.
  - Source: `adversarial.md` A12.

- [ ] 🔬 [adversarial/A13] **`GeoFn` cannot claim a topology its geometry does not have** — a `GeoFn` decides the shader's
      vertex topology while the geometry it is handed decides the actual vertices, and nothing compares
      the two.
  - Why: a mismatch is a malformed draw whose symptom is a wrong shape, not an error.
  - Where: `crates/core/riode-core/src/foundation/geo.rs` (or wherever `GeoFn` lands),
    `renderer/material_runner/surface.rs`.
  - Gate: the topology a `GeoFn` declares is checked against the vertex count it produced, at debug
    time and in the devtools report.
  - Source: `adversarial.md` A13 (research item: the check's shape is not settled).

## Decisions that bind

**A pass's identity is structural, and the door for the rest is `revision()`.** The chunk key hashes
body, lane count, needs, blend and space (`scene/command.rs::hash_chain`); a pass whose uniforms are a
pure function of the geo it reads needs nothing else, and a pass with real state owns a revision and
folds that state into it. There is no per-pass "identity" value to keep in step — the same reason
`Pass` gains no instancing word (`batching.md`).
