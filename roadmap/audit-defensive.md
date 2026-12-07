# audit-defensive.md — defensive gates that stand in for a constructor, enum or ownership rule

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

The second half of the audit: findings from `keep_dont_delete/archive/audit/inelegant-concepts.md` and
its four archived `inelegant-findings-*.md` reviews, re-checked against the tree. IDs are `D<n>` in the order of
`inelegant-concepts.md` §1–§8, then its security-adjacent and Medium bullets, so both documents
stay citable. One line to know before reading: **every gate below guards a state that exists only
because a constructor, enum or ownership rule is missing** — so each fix deletes a class of
`unwrap_or*`/`is_finite`/`expect` call sites, not one instance.

Two items of the source review are gone and are not repeated here: the per-frame re-negotiation of
surface format/present mode in `context.rs` (the `SurfaceConfiguration` is negotiated once per surface
lifetime — at creation, `context.rs:266`, or once later by `ensure_configured` for a window that was
unmapped at init), and the `expect("scene pass")` on the scene hot path (no `expect("scene pass")`
remains in the engine). Ambient `RIODE_*` policy is not an item here either: it landed with M7 — the
dials are one `RenderOptions` value read once by the host, `riode-engine-wgpu/src/options.rs`.

## Values that admit garbage at construction

- [ ] 🧱 **D1 — bare `f32` dimension fields admit NaN/∞, so every reader defends** — `is_finite()` appears 187 times tree-wide, 142 of them across `riode-core`/`riode-elements`/`riode-primitives` (99/39/4; `constraints.rs`, `spacing.rs`, `alignment.rs:131`, `sizing.rs:122,136`, `viewport.rs:46`, `resample.rs:64`, `layer_paint.rs:104` are the read sites named by the review). The count went **up** since the review, which is the finding: the gates are still the idiom.
  - Why: one bad authored value silently degrades geometry instead of failing at the authored edge; the gates also hide which sites actually matter.
  - Where: `crates/core/riode-core/src/foundation/` (`constraints.rs`, `spacing.rs`, `sizing.rs`, `alignment.rs`, `viewport.rs`), `crates/core/riode-primitives/src/`.
  - Fix: `Px` / `Ratio` newtypes validated once at the authored surface; every `is_finite` gate dies.
- [ ] 🧱 **D2 — `.max(0.0)` re-clamping at use sites, plus a silent clamp inside `ResolvedRect::new`** — `ResolvedRect::new` clamps `width`/`height` to `>= 0` (`foundation/geometry.rs:44-52`), and clamps are still re-applied at use sites (`anim/clock.rs:94,112`, `anim/timeline_state.rs:37,62`, `layout/engine.rs:304,344,349,823-883`, `foundation/outsets.rs:44-47`, `positioning.rs:37-44`).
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
- [ ] 🧱 **D5 — hand-rolled generation-counter race guards in two crates** — the mutation path has landed a one-shot token; the flight path still keeps a bumped generation, takes a slot and re-checks the id before applying.
  - Landed: `RunTicket` (`crates/toolkit/riode-toolkit-query/src/mutation.rs:27-51`), "replaces a generation counter" in its own words.
  - Where: `crates/toolkit/riode-toolkit-query/src/entry.rs:61-131` (`FlightState { run: u64, .. }`, bumped in `start` and compared in `settle`).
  - Remains: the flight path on the same token, and the token itself promoted to the shared `ApplyTicket` in `riode-toolkit-common` — it is private to `query` today, so the second crate cannot use it.
- [ ] 🧱 **D6 — the store's tombstone protocol and its `strong_count` exit probe** — the state machine is a type now; the flusher still decides it is done by counting references.
  - Landed: one keyed `enum KeyState { Pending(Vec<u8>), Removed }` under a single mutex (`crates/toolkit/riode-toolkit-store/src/queue.rs:15-18,57-59`), so `{Absent, Pending, Removed}` is one enum instead of two maps with prose ordering.
  - Why: the strong-count probe can strand a final write that races a late `enqueue`, and it is the last piece of the protocol that is a guess rather than a signal.
  - Where: `crates/toolkit/riode-toolkit-store/src/storage.rs:258` (`if Arc::strong_count(&queue) == 1 { return; }`), softened by the `Drop` drain at `:240-242`.
  - Remains: an explicit shutdown signal instead of the count probe.
- [ ] 🐛 **D7 — fixed-width artifact decode falls back to a plausible default** — `ArtifactKind` now errors on an unknown byte, but `alpha` still decodes `_ => AlphaKind::Straight`, and the remaining `try_into().unwrap()`s assume `HEADER_SIZE` bounds rather than proving them.
  - Why: a corrupt or future-version artifact decodes into plausible garbage instead of `ArtifactError::Corrupt`.
  - Where: `crates/maio/maio-compiler/src/artifact.rs:60-100` (`:83-86` is the alpha arm).
  - Fix: total `TryFrom<u8>` for `AlphaKind` (error on unknown), one single-pass header reader.
- [ ] 🐛 **D8 — `Keymap::bind(&str)` panics on its own input type** — the `Chord` door exists and the string door is still open beside it.
  - Landed: `bind_chords(Vec<Chord>, …)` (`crates/ui/riode-input/src/keymap.rs:170`), which is this item's own proposed "after".
  - Where: `crates/ui/riode-input/src/keymap.rs:147-166` (`bind(&str)` parses, `panic!`s in debug, installs an inert `Vec::new()` in release), `:185` (`.expect("just pushed")`).
  - Remains: delete the `&str` door and the `expect`, so a typo cannot be a release-time no-op. Pairs with H5 (`keymap_mut`) in `audit.md`.

  ```rust
  // before — a typo in the sequence is a debug panic and an inert binding in release
  keymap.bind("Primary+SS", "save", move || save());

  // after — the table takes parsed chords, so the typo is a `ChordError` the author must handle
  keymap.bind_chords(parse_sequence("Primary+SS")?, "save", move || save());
  ```

## Fail-open sentinels on the auth and decode paths

- [ ] 🔒 **D9 — empty-string sentinel on the PAM secret path** — `CString::new(...).unwrap_or_default()` turns a NUL-bearing password into `""` handed to PAM as a real answer: guaranteed `AuthFailed` at best, a confused deputy at worst.
  - Where: `crates/toolkit/riode-toolkit-auth/src/pam_replies.rs:67` (`Replies::answer`). The `pam_child.rs` conversion now serves only `service`/`user`/`config_dir` (`:167-175`), where an empty string is harmless.
  - Fix: a checked `Secret` newtype so a NUL-bearing secret is unrepresentable before the FFI boundary.
- [ ] 🔒 **D10 — `serde(default)` makes protocol omissions indistinguishable from "visible prompt"** — greetd message fields and `PamMessage.response_required` default in, so a missing message type reads as non-secret (passwords could echo) and a missing `response_required` reads as "no response needed" (the conversation stalls).
  - Where: `crates/toolkit/riode-toolkit-auth/src/greetd.rs:32,34,40,42`, `src/wire.rs:27`.
  - Fix: closed enums with an explicit fail-closed `Unknown` variant; no `#[serde(default)]` on a security-relevant field.

## Engine and renderer sentinels

- [ ] 🐛 **D11 — `unwrap_or(0)` collapses genuine absence into a plausible zero** — still present in the pass encoder and its layer ops: `scene_pass/mod.rs:281,532`, `layer_ops/end.rs:158,243`, `renderer/graph/liveness.rs:130`, `renderer/verify.rs:104`.
  - Why: a missing `ContentHash`/`ResourceId`/buffer slot becomes a valid-looking `0`, which is silent-corruption fuel rather than a loud failure.
  - Where: as listed; the data types are `scene/cache.rs`, `renderer/buffers.rs`.
  - Fix: non-optional `ContentHash`, `ResourceId::try_new`, typed buffer allocation results.
- [ ] 🧱 **D12 — side-`Vec`s shadow the arena, so every walk needs "skipped by validity checks"** — five mirrors now: `leavers`, `enterers`, `dirty_outbox`, `removed_damage` and `layout_movers` hold per-slot state that can desync, which is why `pipeline/damage.rs:58,176,259` guards every such walk with `is_valid` checks, and the presence step re-pushes what it could not purge (`runtime/presence_step.rs:33,48,71`).
  - Where: `crates/core/riode-core/src/tree/arena.rs:50,54,56,67,76` (the five fields, `pub(crate)` since H1), `pipeline/damage.rs` (validity-skipping walks), `runtime/presence_step.rs`, and the busy test they feed — `TreeArena::is_settling_presence` (`tree/arena.rs:164`) read from `Engine::has_active_motion` (`runtime/engine.rs:1334-1337`).
  - Fix: a `SlotPhase` state machine in the arena slot (absent/leaving/entering/live) so the mirror and its desync are unrepresentable. Pairs with H1.
- [ ] 🧱 **D13 — prose-enforced field lifecycles in `NodeState`** — the visibility half landed with H3; what is left is the protocols, not the permissions.
  - Landed: the fields are `pub(crate)` and `NodeState` is grouped into `core`/`input`/`scene`/`paint`, with only `leaf_state` public (`crates/core/riode-core/src/tree/state.rs:133-145`).
  - Where: `tree/state.rs:57` (`subtree_static: Option<bool>`, a tri-state), `:61`/`:65` (`leaving`/`entering: Option<ExitRun>`, "set by X, advanced by Y, cleared by Z"), `runtime/presence_step.rs:30,50` (the `.expect("just checked")` re-borrows).
  - Remains: computed proof enums plus the D12 slot state machine, so the fields stop being writable rather than just unreadable from outside.
- [ ] 🧱 **D14 — `Option` + `expect` on the present path** — `render_frame` does `self.gpu.surface.as_ref().expect("render_frame requires a presentation surface")`, so "presenting needs a surface" is a panic on a public entry point instead of a type.
  - Where: `crates/engines/riode-engine-wgpu/src/renderer/present.rs:23-25`.
  - Fix: two-phase constructors (`Renderer<NoSurface>` → `Renderer<Surface>`), or a `PresentSurface` guard passed into `render_frame`.
- [ ] 🐛 **D15 — stale glyph-atlas page index silently renders page 0** — `bind_group(page)` and `page_view(page)` both end in `unwrap_or(&self.pages[0])`, so a bad slot renders another page's pixels instead of reporting eviction.
  - Where: `crates/engines/riode-engine-wgpu/src/glyph/atlas.rs:73,84`.
  - Fix: `{page, gen}` handle plus a typed `Evicted` variant; the caller decides (re-raster) rather than a silent wrong texture.
- [ ] 🧱 **D16 — no rank type at all: the tiers are an inline tuple, and the roving cursor's nominal key may not exist** — tab order sorts on `(0|1, value, entry.order.unwrap_or(0))`, and roving focus does `keys.get(nominal).map(...).unwrap_or(false)`, so "unlinked" and "absent" both read as zero/false.
  - Where: `crates/ui/riode-input/src/tab_order.rs:73-76` (the tuple sort; `entry.order` is `Option<_>`), `controller.rs:190`, `focus.rs:19` (`TabIndex` — already an enum, so the missing piece is the mount-order fold, not the type).
  - Fix: give the entry a mount-order field that is not an `Option`, so the sort key is `TabIndex` itself rather than `(0|1, value, order.unwrap_or(0))` — and one roving cursor type that owns its membership.
- [ ] 🧱 **D17 — no `Clock` seam under the key dispatcher's float clock** — `KeyDispatcher` keeps a float clock with `.max(0.0)` clamps and hand-rolled expiry, so time is not injectable and sequence timing is untestable without sleeping.
  - Where: `crates/ui/riode-input/src/key_dispatch.rs` (`set_sequence_timeout_ms`, `tick`).
  - Fix: a `Clock` port on this crate — the toolkit already has the shape to copy (`riode-toolkit-common/src/clock.rs`: `trait Clock` + `ManualClock` + a per-runtime slot), and `riode-input` cannot reach it; expiry becomes a deadline comparison, not accumulating clamp arithmetic.

## Deliberate exceptions

- [!] 🧱 Wayland `delegate_noop!`/`unreachable!` traps in `platforms/riode-platform-wayland/src/handlers.rs` — the protocol surface genuinely cannot be narrowed client-side; document, do not fix.
- [!] 🔒 Fail-closed auth defaults (`PamResult::default() == PamError`, EOF → `Aborted`, load-failure never overwrites a record) — defensive in the right direction: they guard the external world, which types cannot seal. Do not "simplify" them.

## Decisions that bind

- The rule that deletes all of the above: *every gate guarding "this should be impossible" becomes a constructor or enum that makes it impossible; every "caller must call X after Y" prose rule becomes an owned token or guard type.*
- Order: closed enums first (`AlphaKind`, greetd message type, the `From<&str>` impls) — cheap and behavior-visible; then the PAM `Secret` newtype; then the arena `SlotPhase` state machine, which is the largest and pairs with H1/H2.
- Media/pixel-math has no exception left to make: `render/swizzle.rs` is deleted, and `render/` is now `BackendError` plus `damage_tiles`, whose module doc argues tile planning is a frame question that outlives any one rasterizer.
