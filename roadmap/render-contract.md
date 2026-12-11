# render-contract.md — program identity, the paint ABI, and the boundary around them

Three questions: what makes two paint programs the same program, what a pass is allowed to declare
about itself, and how much shader vocabulary the "neutral" core carries.

The first is answered once now (`foundation::hash_descriptor`) and the chunk key and the shader cache
differ only in what they add on top — instance identity against nothing — which is a decision, not a
divergence. The second has a door (`revision()`) with one half enforced by a probe. The third is
**answered as of 2026-12-10**: the paint ABI carries opaque text and no file of the neutral core names
a shading language, which the gate now checks over the whole crate rather than three subtrees.

## p1

**A12 is fixed 2026-12-10**, and its premise had partly moved by the time it was worked: `wgsl` was
already in the `backend-vocabulary` word list, and `Pass::wgsl` had already been renamed `Pass::body`.
What was still true is the part that mattered — core is *below* the crate that composes modules
(`riode-render-contract` depends on it, not the reverse), so the paint ABI must carry a body it cannot
name the language of, and core was spelling that language in two public constants and in the door's own
doc.

Three edits, one argument:

- `Pass::body`'s doc now says it hands over **opaque text** and that the language belongs to the crate
  that compiles it, with the dependency direction stated as the reason. It is the only wording that is
  true: a paint library has to be usable by the DSL below the contract, so the body lives here and the
  language does not.
- `SOLID_WGSL` and `EXIT_FADE_WGSL` became `SOLID_BODY` and `EXIT_FADE_BODY`. A name is API surface; a
  neutral crate spelling `wgsl` in a constant is the leak, whatever it holds.
- `neutral_roots` went from three subtrees to `crates/core/riode-core/src` — the whole crate. That is
  the half the audit was actually pointing at: the rule left `wgsl` out of the vocabulary *because* the
  door lived in core, so the one leak it was written for was the one it could not see. It now sees every
  file of core and reports 0, proved able to fail by adding a `wgsl` literal to `foundation/mod.rs` and
  watching it name the line.

The rejected alternative was a newtype around the body (`PassBody('static str)`), which would make the
type say nothing about the language. It is a `&'static str` with extra steps — dozens of `impl Pass`
sites changed to hide the same string — and the neutral contract is about what core can *name*, which a
rename settles and a wrapper only disguises.

What A12 does not and cannot fix: core carries program *text*. Moving the text above the contract would
mean moving `Pass`, `Chain` and `LayerPaint` with it, inverting the dependency the tree is built on. The
Zero-GPU contract is therefore "core names no backend and no shading language, and hands over text it
cannot interpret", and that is what the rule now enforces.

One item is priority 1 (the adversarial review): a program identity that silently serves stale pixels is
worse than a slow frame.

- [!] 🧱 [adversarial/A07] **A pass whose uniforms are not a pure function of geo says so** — *deferred
      2026-12-10: the declaration half is enforced and the damage duty has no pass to be exercised on.* The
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
  - Deferred because the gate needs the first shipped stateful pass, and there is none: every pass in the
    tree today is a pure function of the geo it reads, so the duty is *unexercisable* rather than
    unexercised. Kept rather than closed: the first pass that holds state (`Cell`, `Signal`, an atlas
    cursor) must land with both halves, and the probe already fails the build if it does not declare its
    `revision`. Re-open with that pass, not before.
  - Source: `adversarial.md` A07, residual of the landed structural key.

## Decisions that bind

**A pass's identity is structural, and the door for the rest is `revision()`.** The chunk key hashes
body, lane count, needs, blend and space (`scene/command.rs::hash_chain`); a pass whose uniforms are a
pure function of the geo it reads needs nothing else, and a pass with real state owns a revision and
folds that state into it. There is no per-pass "identity" value to keep in step — the same reason
`Pass` gains no instancing word: the lane derives instanceability from the pass's own answers
(`composition::Lane`, `command/batch/plan/key.rs::instanceable`), so there is nothing to declare.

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
