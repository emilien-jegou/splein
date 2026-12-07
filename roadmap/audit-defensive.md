# audit-defensive.md — defensive gates that stand in for a constructor, enum or ownership rule

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

The second half of the audit: findings from `keep_dont_delete/archive/audit/inelegant-concepts.md` and
its four archived `inelegant-findings-*.md` reviews, re-checked against the tree. IDs are `D<n>` in the order of
`inelegant-concepts.md` §1–§8, then its security-adjacent and Medium bullets, so both documents
stay citable. One line to know before reading: **every gate below guards a state that exists only
because a constructor, enum or ownership rule is missing** — so each fix deletes a class of
`unwrap_or*`/`is_finite`/`expect` call sites, not one instance.

Four items of the source review are gone and are not repeated here: D7 (the artifact header is one
single-pass reader with a `TryFrom<u8>` per flag enum, so an unknown `alpha` is corruption rather
than a silent `Straight` — landed 2026-12-10, `crates/maio/maio-compiler/src/artifact/`); D5 (one
`ApplyTicket` in `riode-toolkit-common` is the token both the mutation and the flight path hold, so
`settle` asks "am I still the live one" instead of comparing a counter somebody had to bump —
landed 2026-12-10, `src/ticket.rs` and `flight_state_tests.rs`); D9 (the PAM answer is a `Secret`
— validated NUL-free at construction and at frame decode, so the FFI boundary has no `unwrap_or_default`
left to take, and it prints as `<redacted>` where the old `String` was `Debug`-printed — landed
2026-12-10, `crates/toolkit/riode-toolkit-auth/src/secret.rs`); D10 (greetd's message type is a
closed enum whose unknown variant reads as *secret*, and neither it nor `PamMessage.response_required`
carries a `serde(default)` any more — an omission is a bad frame, not a guess — landed 2026-12-10);
D8 (`Keymap::bind` and `InputController::bind` return `Result<_, ChordError>`, so an unreadable
spelling installs nothing instead of panicking in debug and leaving an inert binding in release —
landed 2026-12-10, `keymap.rs` and `controller/keys.rs`); D17 (`riode-input` has a `Clock` port
with a `ManualClock`, the dispatcher holds a deadline instead of an accumulated float, and
`dispatch`/`pending` consult it themselves — so a prefix expires even when no frame ran, and
sequence timing is a test fact rather than a sleep — landed 2026-12-10, `src/clock.rs`); D12 (the three
`Vec<NodeId>` mirrors of the arena's runs are gone — `SlotPhase` derives leaving/entering/moving
from the node, the steps walk `nodes_in_phase`, and the only state left beside the runs is a pair
of tallies `TreeArena::edit_runs` maintains by comparing the phase before and after each write, so
a purged node cannot be walked and no walk needs an `is_valid` guard for list drift — landed
2026-12-10, `tree/slot_phase.rs`); D15 (the atlas hands out the page it holds and nothing when it
holds none, so a glyph range or a shadow segment naming an uncreated page is dropped and logged
instead of drawn against page 0's coverage — landed 2026-12-10, `glyph/atlas.rs`); D16 (the tab
walk sorts on a `Rank` whose tier is an enum rather than a `0|1` lane shared with `tabindex="0"`,
and the roving cursor re-states its membership from the key list in hand (`Roving::reshape`), so
"the nominal stop is not in this list" stops being answerable — landed 2026-12-10); D11 (the two
spellings of a conjured uniform offset are gone: the ortho and source-rect allocators return a
`UniformSlot` or a `RingFull`, and every caller skips the draw instead of binding slot 0, which is
the *surface’s* matrix — and the one legitimate slot-0 binding is named `UniformSlot::surface()`
rather than written as a literal. The other two sites the review named, `graph/liveness.rs` and
`verify.rs`, are `.max()` folds over fixed non-empty ranges, not absence — landed 2026-12-10,
`renderer/buffers/uniforms.rs`); D6 (the store's flusher exits on a `stop` flag the store sets in
its `Drop`, not on `Arc::strong_count(&queue) == 1` — the probe asked a question about ownership
and answered one about the store only by accident, and the flag makes the ordering explicit —
landed 2026-12-10, `riode-toolkit-store/src/storage.rs`); D13 (the node-local lifecycles are
types: `subtree_static` is a three-state `StaticProof` instead of an `Option<bool>` every reader
collapsed with `!= Some(true)`, and the arena owns the run protocol — `advance_leaving` /
`advance_entering` return the run and whether it landed in one borrow, so the
`expect("just checked")` re-borrows are gone — landed 2026-12-10, `tree/state.rs` and
`tree/arena.rs`); D14 (the surface moved out of the context and into a `Presenting` — the only
type that can acquire a frame — so "presenting needs a surface" is the type of the thing you
hold, and `Presenting::new` returns `Err` for a headless context instead of a public entry
point panicking on `expect` — landed 2026-12-10, `renderer/presenting.rs`); D4 (the three parallel-boolean machines are one fact each: the socket's
writer is cleared by the event that clears `connected`, the PAM head's child handle is released
by the `Exit` event that clears `active` — so `start` no longer needs a "stale handle" reap
branch — and a *supersede* (identity switch) publishes no result where an *abort* publishes
`Aborted`, which is what polkit's `switching` cell existed to explain — landed 2026-12-10,
`socket/mod.rs`, `pam.rs`, `polkit/flow.rs`); the per-frame re-negotiation of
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
  - Landed so far: `foundation::units` holds `Px` (finite, non-negative, one private field,
    `Display` as `12px`, `const Px::saturating` so the spacing builders stay `const`) and `Bound`
    (`At(Px)` | `Unbounded` — the sentinel's replacement), with `Px::new` as the strict door and
    `From<f32>` as the single documented saturation. It now backs `Constraints`, `IntrinsicSize`,
    `DesiredSize`, `Gap`, `Margin`, `Padding` and `GridCols::column_count`, and the `Add<f32>` bridge
    `Px` briefly carried is deleted now that both sides of an inset sum are lengths.
  - `is_finite()` went 187 → 164 tree-wide, 142 → 127 in the three crates the review counted. What
    is left there is not the idiom any more: `units.rs` and `narrow.rs` are the *narrowing* boundary
    (a platform `f64` becoming an `f32`/`i32`, `riode-bench`'s configuration reader is the same
    shape), and `geometry.rs`/`layout` are `ResolvedRect`, which is D2.
  - Left: `ResolvedRect`'s `width`/`height` — the largest remaining piece, folded into D2 because it
    is the same change (a validated `Px` pair instead of a clamp nothing can observe) and it is what
    lets `Constraints::clamp_width`/`clamp_height` drop their last gate. It is sequenced *behind*
    D2's clip spans, for the reason recorded there; then `Viewport::new`'s scale (a `Ratio`, not a
    `Px`), `Size`'s payloads as `Ratio`, and the `riode-primitives` four.
- [ ] 🧱 **D2 — `.max(0.0)` re-clamping at use sites, plus a silent clamp inside `ResolvedRect::new`** — `ResolvedRect::new` clamps `width`/`height` to `>= 0` (`foundation/geometry.rs:44-52`), and clamps are still re-applied at use sites (`anim/clock.rs:94,112`, `anim/timeline_state.rs:37,62`, `layout/engine.rs:304,344,349,823-883`, `foundation/outsets.rs:44-47`, `positioning.rs:37-44`).
  - Why: a clamp that cannot be observed at construction is a clamp every reader re-implements, and the layout pass's own comment admits double-clamping — a protocol kept in prose.
  - Where: `foundation/geometry.rs`, `layout/engine.rs:35-36`, `foundation/{spacing,outsets,positioning,sizing}.rs`.
  - Fix: `NonNeg`/`Length` newtypes whose constructors validate once; `Rect::new` becomes a `try_new` or takes the newtypes.
  - **Sequencing, learned by attempting it 2026-12-11.** The `Px` pair for `ResolvedRect`'s extent was
    written and compiled: 70 errors in `riode-core` alone, all mechanical (`f32 + Px` at ~50 read
    sites, plus `to_bits`/`round`/unary `-`), and the patch pattern is `.get()` per read. It was
    parked for one reason, and it is a design question rather than a volume one:
    `ClipAxes::bound` spells "this axis is not clipped" as an **infinite extent**
    (`foundation/clip_axes.rs:59-62`, an `f32::INFINITY` width with a `NEG_INFINITY` origin), and the
    clip stack folds those rects by `intersect`. A `Px` cannot hold an infinity — that is the point of
    it — so the conversion forces the question the sentinel was postponing. Order:
    1. **The clip is a span per axis, not a rect.** `Option<ClipSpan>` per axis (a `Clip` value),
       narrowed axis by axis, so "unbounded" is a variant instead of an infinity. Scope, counted on
       2026-12-11 after the naive estimate of "seventeen call sites" proved wrong: the hit path is
       plumbing (`input/hit.rs` `contains_clipped`, `tree/node.rs` `compute_visual_bounds` /
       `compute_layout_bounds`), but `pipeline/damage.rs` uses the carried clip as a **rect**, not as
       a bound — `DamageAccum::clip` intersects old and new boxes (lines 452-474), the shift merge
       tests `a.clip.contains_rect(&b.clip)` and pushes `a.clip` into `plan.region` (294-295), and
       `SpatialContext::clip` is threaded through the walk. So this half owns the damage pipeline's
       clip arithmetic too: four files, not a rename. `Clip` should therefore answer the three
       questions damage asks of a rect — `intersect(bounds)`, `contains_rect(other)`, and a way to
       state a merge key — instead of exposing a rect to re-derive them.
    2. **Then the extent.** `ResolvedRect::new` takes `impl Into<Px>` for both, `is_finite` narrows to
       the origin, and `clamp_width`/`clamp_height` lose their last gate (that is D1's tail).
    Doing it the other way round lands a `Px::UNBOUNDED = f32::MAX` sentinel, which is the same
    compromise under a nicer name.
- [ ] 🧱 **D3 — total `From<&str>` into closed enums is a hidden fallback variant, with three different policies for one parse class** — `From<&str>` impls still exist for `Ease`, `Transition`, `Spring`, `Position`, `Size`, `Sizing`, `AspectRatio`, `ImageFit`; `conversions.rs` falls back silently, `ease.rs` uses a sentinel plus a log, `transition.rs` panics in debug but silently animates differently in release.
  - Where: `core/riode-core/src/anim/{ease.rs:202,transition.rs:335,spring.rs:184,position.rs:162}`, `foundation/{sizing.rs:75,171,245,content.rs:33}`, `foundation/conversions.rs`.
  - Fix: delete the total impls; keep fallible `FromStr` and compile-time checked literals. A closed enum must be closed.
  - **Counted by deleting them, 2026-12-11.** The blanket sweep is not mechanical, and the reason is
    the one the review suspected: three *different* doorways consume these impls, and a doorway is a
    surface decision, not an implementation detail.
    | Type | What consumes `From<&str>` | Verdict |
    | :--- | :--- | :--- |
    | `Size`, `Sizing` | `impl_str_prop!` (`dsl/prop.rs:88-105`) — the dynamic-string prop door, `w={some_string}` | keep; its *policy* is the open question |
    | `Transition`, `Position` | builder setters taking `impl Into<T>` — `.transition("0.2s ease-out")`, `.position("<")`, used by `gate_tests.rs` and `position_tests.rs` | keep; same policy question |
    | `ImageFit` | `ImageConfig::fit(impl Into<ImageFit>)` | keep; same policy question |
    | `Ease` | two call sites fed by a **grammar-validated** string (`anim/transition.rs:272`, `dsl/presence.rs:218`) | keep — an `unwrap_or` at both would be the same fallback written twice |
    | `Spring`, `AspectRatio` | **nothing** — no prop door, no builder, no call site | **deleted 2026-12-11** (`AspectRatio` was also the only one that `panic!`ed in release) |
    What is left is therefore not "delete eight impls" but one decision with a shape: *what does a
    malformed string do at each of the four doorways?* Today: `Ease` logs and uses `OutCubic`,
    `Size` `debug_assert!`s and asks for `Fit`, `Transition` panics in debug and animates differently
    in release, `ImageFit` silently answers `Cover`, and `impl_str_prop!` inherits whatever the type
    does. `never-crash.md` §5.6 already names the house answer for authoring grammars (debug panic,
    release log + fallback) — so the item reduces to applying §5.6 at `impl_str_prop!` and at
    `ImageFit`, and giving `Transition` a release path to match. Nothing else to decide.

## Engine and renderer sentinels

## Deliberate exceptions

- [!] 🧱 Wayland `delegate_noop!`/`unreachable!` traps in `platforms/riode-platform-wayland/src/handlers.rs` — the protocol surface genuinely cannot be narrowed client-side; document, do not fix.
- [!] 🔒 Fail-closed auth defaults (`PamResult::default() == PamError`, EOF → `Aborted`, load-failure never overwrites a record) — defensive in the right direction: they guard the external world, which types cannot seal. Do not "simplify" them.

## Decisions that bind

- The rule that deletes all of the above: *every gate guarding "this should be impossible" becomes a constructor or enum that makes it impossible; every "caller must call X after Y" prose rule becomes an owned token or guard type.*
- Order: closed enums first — `AlphaKind` and the artifact header landed 2026-12-10; what is left
  of that group is the greetd message type (D10) and the `From<&str>` impls (D3), whose blanket
  deletion turned out not to be mechanical: `clamp(280, "fill", 600)` is a documented spelling that
  *is* `impl Into<Size> for &str`, so D3's scope is a surface decision before it is a sweep. Then the
  PAM `Secret` newtype; then the arena `SlotPhase` state machine, which is the largest and pairs
  with H1/H2.
- Media/pixel-math has no exception left to make: `render/swizzle.rs` is deleted, and `render/` is now `BackendError` plus `damage_tiles`, whose module doc argues tile planning is a frame question that outlives any one rasterizer.
