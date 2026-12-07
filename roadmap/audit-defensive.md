# audit-defensive.md — defensive gates that stand in for a constructor, enum or ownership rule

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

The second half of the audit: findings from `audit/inelegant-concepts.md` and the four
`inelegant-findings-*.md` reviews, re-checked against the tree. IDs are `D<n>` in the order of
`inelegant-concepts.md` §1–§8, then its security-adjacent and Medium bullets, so both documents
stay citable. One line to know before reading: **every gate below guards a state that exists only
because a constructor, enum or ownership rule is missing** — so each fix deletes a class of
`unwrap_or*`/`is_finite`/`expect` call sites, not one instance.

Two items of the source review are gone and are not repeated here: the per-frame re-negotiation of
surface format/present mode in `context.rs` (the `SurfaceConfiguration` is now negotiated once at
context creation, `context.rs:264`), and the `expect("scene pass")` on the scene hot path
(no `expect("scene pass")` remains in the engine). Ambient `RIODE_*` policy is finding M7 in
`audit.md`, not duplicated here.

## Reverify this file before working it

- [ ] 🧱 **Reverify status** — written 2026-12-02, against a tree that has since closed the hardening
  trio (twelve findings became types: a finite number, a landing, a keyed identity, a read view, a run
  ticket), landed the capability pass (C1, H1, H2, H3), put `hot-reload` behind a feature and emptied
  the clippy cast baseline. Read every `D` finding against the code before working one: delete what the
  tree already answers, restate what changed shape, and keep only what is still true.
  - Why: `D1` and `D2` ask for exactly the family `hardening-state` then built —
    `crates/core/riode-grammar/src/finite.rs` is a `Finite`, so the question for every `is_finite()` and
    `.max(0.0)` site is now "does this reader still defend a state the type forbids?". A stale gate is
    worse than no gate: it hides the sites that still matter behind a hundred that no longer do.
  - Where: `crates/core/riode-core/src/foundation/` (the `is_finite` read sites D1 names),
    `crates/core/riode-grammar/src/finite.rs`, `crates/engines/riode-engine-wgpu/src/glyph/` (D15),
    `crates/toolkit/` (D9, D10).
  - Gate: every surviving item names a `file:symbol` that exists today, and no item describes a shape
    the tree no longer has; the count in `status.md` is updated to what the read leaves.

## Values that admit garbage at construction

- [ ] 🧱 **D1 — bare `f32` dimension fields admit NaN/∞, so every reader defends** — `is_finite()` appears 132 times across `riode-core`/`riode-elements`/`riode-primitives` (91/39/2; `constraints.rs`, `spacing.rs`, `alignment.rs:125`, `sizing.rs:116,130`, `viewport.rs:46`, `resample.rs:62`, `layer_paint.rs:104` are the read sites named by the review).
  - Why: one bad authored value silently degrades geometry instead of failing at the authored edge; the gates also hide which sites actually matter.
  - Where: `crates/core/riode-core/src/foundation/` (`constraints.rs`, `spacing.rs`, `sizing.rs`, `alignment.rs`, `viewport.rs`), `crates/core/riode-primitives/src/`.
  - Fix: `Px` / `Ratio` newtypes validated once at the authored surface; every `is_finite` gate dies.
- [ ] 🧱 **D2 — `.max(0.0)` re-clamping at use sites, plus a silent clamp inside `ResolvedRect::new`** — `ResolvedRect::new` clamps `width`/`height` to `>= 0` (`foundation/geometry.rs:38-44`), and clamps are still re-applied at use sites (`anim/clock.rs:92,110`, `anim/timeline_state.rs:36,61`, `render/damage.rs:49-52`, plus the Gap/Outsets/anchor sites the review counted).
  - Why: a clamp that cannot be observed at construction is a clamp every reader re-implements, and the layout pass's own comment admits double-clamping — a protocol kept in prose.
  - Where: `foundation/geometry.rs`, `layout/engine.rs:35-36`, `foundation/{spacing,outsets,positioning,sizing}.rs`.
  - Fix: `NonNeg`/`Length` newtypes whose constructors validate once; `Rect::new` becomes a `try_new` or takes the newtypes.
- [ ] 🧱 **D3 — total `From<&str>` into closed enums is a hidden fallback variant, with three different policies for one parse class** — `From<&str>` impls still exist for `Ease`, `Transition`, `Spring`, `Position`, `Size`, `Sizing`, `AspectRatio`, `ImageFit`; `conversions.rs` falls back silently, `ease.rs` uses a sentinel plus a log, `transition.rs` panics in debug but silently animates differently in release.
  - Where: `core/riode-core/src/anim/{ease.rs:202,transition.rs:335,spring.rs:184,position.rs:162}`, `foundation/{sizing.rs:75,171,245,content.rs:33}`, `foundation/conversions.rs`.
  - Fix: delete the total impls; keep fallible `FromStr` and compile-time checked literals. A closed enum must be closed.
- [ ] 🧱 **D4 — parallel booleans and `Option`s encode one state machine** — polkit's `switching: Rc<Cell<bool>>` exists only so `PamResult::Aborted` is not misread as a user cancel (`flow.rs:263`); auth carries a `ChildHandle` plus an `active` signal with a "stale handle" reap dance (`pam.rs:71-80`); `io::Socket` holds `connected: Signal<bool>` *and* `writer: Arc<Mutex<Option<UnixStream>>>` for the same fact (`socket/mod.rs:38-40`).
  - Why: fields that can disagree force every reader to defend; the disagreement is also what lets `respond` write into a half-finished child.
  - Where: `crates/toolkit/riode-toolkit-polkit/src/flow.rs`, `riode-toolkit-auth/src/pam.rs`, `riode-toolkit-io/src/socket/mod.rs`.
  - Fix: one `ConversationState`/`AbortReason` enum per domain; the sentinel cells and their match guards delete.
- [ ] 🧱 **D5 — hand-rolled generation-counter race guards in two crates** — `riode-toolkit-query`'s flight and mutation paths each keep a `Rc<RefCell<u64>>` generation, take a slot, and re-check the id before applying, all defending against a cooperative cancel.
  - Where: `crates/toolkit/riode-toolkit-query/src/flight.rs:32,64,90`, `src/mutation.rs:40`.
  - Fix: one-shot `ApplyTicket` ownership token in `riode-toolkit-common`; both counters delete.
- [ ] 🧱 **D6 — the store's two-mutex tombstone protocol and its `strong_count` exit probe** — `removed: Mutex<HashSet>` + `pending: Mutex<HashMap>` implicitly encode `{Absent, Pending, Removed}` with ordering rules in prose ("remove before unlink; write clears removal"), and the flusher decides it is done with `Arc::strong_count(&flushing) == 1`.
  - Why: concurrency-critical, currently enforced by comments; the strong-count probe can strand a final write that races a late `enqueue`.
  - Where: `crates/toolkit/riode-toolkit-store/src/storage.rs:29-33,50-73`.
  - Fix: one keyed `enum KeyState { Pending(Vec<u8>), Removed }` map; an explicit shutdown signal instead of the count probe.
- [ ] 🐛 **D7 — fixed-width artifact decode falls back to a plausible default** — `ArtifactKind` now errors on an unknown byte, but `alpha` still decodes `_ => AlphaKind::Straight`, and the remaining `try_into().unwrap()`s assume `HEADER_SIZE` bounds rather than proving them.
  - Why: a corrupt or future-version artifact decodes into plausible garbage instead of `ArtifactError::Corrupt`.
  - Where: `crates/maio/maio-compiler/src/artifact.rs:60-100` (`:83-86` is the alpha arm).
  - Fix: total `TryFrom<u8>` for `AlphaKind` (error on unknown), one single-pass header reader.
- [ ] 🐛 **D8 — `Keymap::bind(&str)` panics on its own input type** — parse + `panic!` + `.expect("just pushed")` defend table state a `Chord`-typed parameter would make unconstructible.
  - Where: `crates/ui/riode-input/src/keymap.rs:151-158,185`.
  - Fix: validate literals at the authored edge; the table takes `Chord`. Pairs with H5 (`keymap_mut`) in `audit.md`.

  ```rust
  // before — a typo in the sequence is a debug panic and an inert binding in release
  keymap.bind("Primary+SS", "save", move || save());

  // after — the table takes parsed chords, so the typo is a `ChordError` the author must handle
  keymap.bind_chords(parse_sequence("Primary+SS")?, "save", move || save());
  ```

## Fail-open sentinels on the auth and decode paths

- [ ] 🔒 **D9 — empty-string sentinel on the PAM secret path** — `CString::new(...).unwrap_or_default()` turns a NUL-bearing password into `""` handed to PAM as a real answer: guaranteed `AuthFailed` at best, a confused deputy at worst.
  - Where: `crates/toolkit/riode-toolkit-auth/src/pam_child.rs:152,231`.
  - Fix: a checked `Secret` newtype so a NUL-bearing secret is unrepresentable before the FFI boundary.
- [ ] 🔒 **D10 — `serde(default)` makes protocol omissions indistinguishable from "visible prompt"** — greetd message fields and `PamMessage.response_required` default in, so a missing message type reads as non-secret (passwords could echo) and a missing `response_required` reads as "no response needed" (the conversation stalls).
  - Where: `crates/toolkit/riode-toolkit-auth/src/greetd.rs:32,34,40,42`, `src/wire.rs:27`.
  - Fix: closed enums with an explicit fail-closed `Unknown` variant; no `#[serde(default)]` on a security-relevant field.

## Engine and renderer sentinels

- [ ] 🐛 **D11 — `unwrap_or(0)` collapses genuine absence into a plausible zero** — still present in the pass encoder and its layer ops: `scene_pass/mod.rs:281,532`, `layer_ops/end.rs:158,243`, `renderer/graph/liveness.rs:130`, `renderer/verify.rs:104`.
  - Why: a missing `ContentHash`/`ResourceId`/buffer slot becomes a valid-looking `0`, which is silent-corruption fuel rather than a loud failure.
  - Where: as listed; the data types are `scene/cache.rs`, `renderer/buffers.rs`.
  - Fix: non-optional `ContentHash`, `ResourceId::try_new`, typed buffer allocation results.
- [ ] 🧱 **D12 — side-`Vec`s shadow the arena, so every walk needs "skipped by validity checks"** — `leavers`, `enterers`, `dirty_outbox`, `removed_damage` mirror per-slot state that can desync — which is why `pipeline/damage.rs:58,176,259` guards every such walk with `is_valid` checks, and the presence step re-pushes what it could not purge (`runtime/presence_step.rs:37,68`).
  - Where: `crates/core/riode-core/src/tree/arena.rs:50-58` (the four `pub` fields), `pipeline/damage.rs` (validity-skipping walks), `runtime/presence_step.rs`, `runtime/engine.rs:1307-1308` (`leavers`/`enterers` read as an "is the frame busy" test).
  - Fix: a `SlotPhase` state machine in the arena slot (absent/leaving/entering/live) so the mirror and its desync are unrepresentable. Pairs with H1.
- [ ] 🧱 **D13 — prose-enforced field lifecycles in `NodeState`** — `subtree_static: Option<bool>` is a tri-state, `leaving`/`entering: Option<ExitRun>` are multi-actor protocols ("set by X, advanced by Y, cleared by Z") over `pub` fields.
  - Where: `crates/core/riode-core/src/tree/state.rs:57-75`.
  - Fix: computed proof enums plus the D12 slot state machine; the fields stop being writable (H3).
- [ ] 🧱 **D14 — `Option` + `expect` on the present path** — `render_frame` does `self.gpu.surface.as_ref().expect("render_frame requires a presentation surface")`, so "presenting needs a surface" is a panic on a public entry point instead of a type.
  - Where: `crates/engines/riode-engine-wgpu/src/renderer/present.rs:23-25`.
  - Fix: two-phase constructors (`Renderer<NoSurface>` → `Renderer<Surface>`), or a `PresentSurface` guard passed into `render_frame`.
- [ ] 🐛 **D15 — stale glyph-atlas page index silently renders page 0** — `bind_group(page)` and `page_view(page)` both end in `unwrap_or(&self.pages[0])`, so a bad slot renders another page's pixels instead of reporting eviction.
  - Where: `crates/engines/riode-engine-wgpu/src/glyph/atlas.rs:73,84`.
  - Fix: `{page, gen}` handle plus a typed `Evicted` variant; the caller decides (re-raster) rather than a silent wrong texture.
- [ ] 🧱 **D16 — `TabRank` tiers reconstructed from a tuple with `unwrap_or(0)`, and a roving cursor whose nominal key may not exist** — tab order sorts on `(0|1, value, entry.order.unwrap_or(0))`, and roving focus does `keys.get(nominal).map(...).unwrap_or(false)`, so "unlinked" and "absent" both read as zero/false.
  - Where: `crates/ui/riode-input/src/tab_order.rs:74-77` (the tuple sort; `entry.order` is `Option<_>`), `controller.rs:181`, `focus.rs:19` (`TabIndex` — already an enum, so the missing piece is the mount-order fold, not the type).
  - Fix: give the rank the ordering — a mount-order field on the entry that is not an `Option`, so the sort key is `TabIndex` itself rather than `(0|1, value, order.unwrap_or(0))` — and one roving cursor type that owns its membership.
- [ ] 🧱 **D17 — no `Clock` seam under the key dispatcher's float clock** — `KeyDispatcher` keeps a float clock with `.max(0.0)` clamps and hand-rolled expiry, so time is not injectable and sequence timing is untestable without sleeping.
  - Where: `crates/ui/riode-input/src/key_dispatch.rs` (`set_sequence_timeout_ms`, `tick`).
  - Fix: a `Clock` port on this crate — the toolkit already has the shape to copy (`riode-toolkit-common/src/clock.rs`: `trait Clock` + `ManualClock` + a per-runtime slot), and `riode-input` cannot reach it; expiry becomes a deadline comparison, not accumulating clamp arithmetic.

## Deliberate exceptions

- [!] 🧱 Wayland `delegate_noop!`/`unreachable!` traps in `platforms/riode-platform-wayland/src/handlers.rs` — the protocol surface genuinely cannot be narrowed client-side; document, do not fix.
- [!] 🔒 Fail-closed auth defaults (`PamResult::default() == PamError`, EOF → `Aborted`, load-failure never overwrites a record) — defensive in the right direction: they guard the external world, which types cannot seal. Do not "simplify" them.

## Decisions that bind

- The rule that deletes all of the above: *every gate guarding "this should be impossible" becomes a constructor or enum that makes it impossible; every "caller must call X after Y" prose rule becomes an owned token or guard type.*
- Order: closed enums first (`AlphaKind`, greetd message type, the `From<&str>` impls) — cheap and behavior-visible; then the PAM `Secret` newtype; then the arena `SlotPhase` state machine, which is the largest and pairs with H1/H2.
- Media/pixel-math exceptions are not in scope here: `riode-core/src/render/swizzle.rs`'s `unsafe` kernels are L1 in `audit.md`.
