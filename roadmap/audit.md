# audit.md — domain-isolation findings still open in the workspace

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

Severity and IDs are the ones from `audit/report.md`, kept so the report and the per-domain
reviews stay citable. Every item below was re-checked against the tree; each states what is
still there, not what was once there. One finding of the report is fixed and is gone from this
file: M5 (`force_one_group_per_pass` no longer exists — `force_reference_mode` now only sets the
engine's own atomic, `engine-wgpu/src/context.rs:372`). The report's own counts are also wrong:
it says "9 High, 11 Medium" while its tables list H1–H10 and M1–M16.

The root pattern all of this comes from, stated once: **Riode is open-by-default wherever an
invariant matters.** `pub` fields, raw escape hatches, glob re-exports and runtime env gates
carry invariants that live in doc comments. The workspace already builds real gates where a
type forces it (`riode-lint`'s `deny_unknown_fields` allow-list, `Bridge`/`BridgeSender`,
`WaylandBackend`/`OverlayHost`, `PamResult`'s fail-closed default) — the work is to make that
the default. Fix order is at the bottom.

## Critical

- [ ] 🔒 **C1 — `ElementNode::reconcile` hands `&mut TreeArena` + `&mut SubscriberRouter` to arbitrary downstream code** — every element/component author, and anyone calling the free `reconcile`/`replace_child`, gets mutable access to the whole arena and router. `arena.get_mut(any_node)` can rewrite styles, dirty flags, `NodeState`, presence signals and router subscriptions for nodes the caller does not own, so the dirty-flag discipline, cache coherency and presence purge hold only by convention.
  - Why: it is the one hole that makes every other tree-domain invariant advisory; H1/H2/H3 are its amplifiers.
  - Where: `crates/core/riode-core/src/dsl/element.rs:19-25` (trait), `:64,75` (`Element::reconcile`; `:75` clears `component_owner` via `get_mut`), `dsl/reconciler.rs:13,35`, `dsl/reconcile_children.rs:74`. Verified 2026-12-05: no `ReconcileCtx` type exists anywhere in `crates/` — the only hits are this file and `keep_dont_delete/archive/audit/` — and 24 `&mut TreeArena` parameters across `dsl/` still take the raw arena.
  - Fix: `ElementNode::reconcile(ctx: &mut ReconcileCtx)` exposing only `insert`, `set_style_for(id)` (marks dirty), `remove_subtree`, `subscribe`; raw free fns become `pub(crate)`; macro-facing ones move under `internal`.
  - Gate: `grep -r "&mut TreeArena" crates/core/riode-core/src/dsl` returns only the ctx implementation, and every element crate compiles against the ctx.

  ```rust
  // before — an element author takes the whole arena and the whole router
  fn reconcile(&self, runtime: &Rc<RefCell<ReactiveRuntime>>,
               arena: &mut TreeArena, router: &mut SubscriberRouter,
               existing: Option<NodeId>) -> NodeId

  // after — the ctx exposes insert / set_style_for / remove_subtree / subscribe
  fn reconcile(&self, ctx: &mut ReconcileCtx) -> NodeId
  ```

## High

- [ ] 🧱 **H1 — `TreeArena`'s engine-plumbing fields are `pub` mutable** — `removed_damage`, `leavers`, `enterers`, `dirty_outbox`, `tx_frame`, `window` are public while their neighbours (`slots`, `keys`, `has_unsettled_content`, `resize_window`, `id`) are private.
  - Why: scheduler and presence bookkeeping is writable by anyone holding `&mut TreeArena`; the neighbouring private fields show the rule was known and applied inconsistently.
  - Where: `crates/core/riode-core/src/tree/arena.rs:47-95`.
  - Fix: private fields + verbs (`drain_dirty_outbox`, `window_size`, `leavers()`/`enterers()` slices, `bump_tx_frame`, `set_rect`).
  - Gate: `arena_tests.rs` rewritten through those verbs only.
- [ ] 🧱 **H2 — `with_arena` / `TreeArena::get_mut` is a documented diagnostics-only hatch, `pub` to all crates** — both `Engine::with_arena` and `NodeQuery::with_arena` hand a closure the whole arena, and `get_mut` is public on the type, so the read-only guarantee is only the borrow direction of one parameter.
  - Why: used by `riode-a11y`, `riode-devtools`, elements and widgets; the moment any of them takes `&mut`, it is universal reach-in.
  - Where: `runtime/engine.rs:1295`, `runtime/node_query.rs:80`, `tree/arena.rs:305` (`pub fn get_mut`).
  - Fix: a `TreeReader<'a>` view (`get`, `children`, `key_of`, `absolute_transform`); `get_mut` → `pub(crate)`; a `#[doc(hidden)]` mut variant behind a `dev` feature.
  - Gate: `grep -rn "fn get_mut" crates/core/riode-core/src` shows `pub(crate)`; a11y and devtools compile on `TreeReader`.
- [ ] 🧱 **H3 — `NodeState` domain groups are all-pub, including a reactive handle inside tree state** — `CoreState`/`InputState`/`SceneState`/`PaintState` and every field are `pub`, and `CoreState.leave_signal` embeds `Signal<bool>`.
  - Why: with H1/H2 any crate can write `core.dirty` or `core.leave_signal`, hijacking presence and dirty invariants; the tree module's own docs claim groups are private domains.
  - Where: `crates/core/riode-core/src/tree/state.rs:18-139`.
  - Fix: `pub(crate)` fields + narrow setters (`core.mark(flags)`, `set_leave_signal`); `LeafStateSlot`'s write-through-the-owner model is the template.
- [ ] 🧱 **H4 — Open-by-default re-export surface across three layers** — the facade globs core (`pub use riode_core::*`), the prelude globs `hot_reload::*` (libloading/unsafe dev machinery) and `foundation::*`, and every module in core's `lib.rs` is `pub`.
  - Why: any new `pub` item in core becomes application API with no inclusion gate, and dynamic-code-loading internals sit in every app author's namespace.
  - Where: `crates/core/riode-facade/src/lib.rs:8`, `crates/core/riode-core/src/prelude.rs:20,21`, `crates/core/riode-core/src/lib.rs:3-20` (18 `pub mod`, `internal` and `hot_reload` among them).
  - Fix: enumerated curated re-exports, `hot_reload` behind a feature, macro contracts in one `#[doc(hidden)]` versioned module. The engine already does this (its `lib.rs` is `mod` + curated `pub use`) — copy it.
- [ ] 🧭 **H5 — `InputController::keymap_mut()` bypasses every keymap invariant** — any `Rc<InputController>` holder mutates the binding table raw: no chord parse, no conflict re-check, no capture policy.
  - Why: `bind`/`rebind`/`unbind` exist to validate and re-run `Keymap::conflicts()`; the escape hatch is what callers actually reach for (`focus_scope.rs:61,71`, `defaults.rs:16` already do).
  - Where: `crates/ui/riode-input/src/controller.rs:244`.
  - Fix: delete it; expose `bind`/`rebind`/`unbind` on the controller; test-only escape under `#[doc(hidden)]`.

  ```rust
  // before — the escape hatch: a `RefMut` around the table, no chord parse, no conflict re-check
  let mut keymap = input.keymap_mut();
  keymap.bind("Primary+S", "save", move || save());

  // after — the controller is the table's only writer, and it validates
  input.bind("Primary+S", "save", move || save());
  ```
- [ ] 🔒 **H6 — `RIODE_PAM_STUB` is a runtime environment variable on the PAM helper child** — a shell env var swaps the real PAM conversation for a scripted one that can end in `Success`.
  - Why: fail-open switch compiled into the production helper path (launcher script, `.desktop`, leaked debug profile, plugin in the same process); the child can raise its own trust level at runtime.
  - Where: `crates/toolkit/riode-toolkit-auth/src/pam_child.rs:16-22` (`if let Ok(script) = std::env::var("RIODE_PAM_STUB")`), `pam_fork.rs:66`.
  - Fix: `#[cfg(any(test, feature = "pam-stub"))]`; or pass the script path over the socketpair from the parent and never read the ambient environment in the child.
  - Gate: a default-feature build has no `RIODE_PAM_STUB` string (`grep` on the source of the release path) and the stub tests still pass behind the feature.
- [ ] 🔒 **H7 — Polkit auth success is a public signal, not a capability** — `Polkit.flow` is a `pub` field, `AuthRequest` fields are all `pub`, and `AuthFlow::handle(Begin(fake_request))` / `submit` are public, so the invariant "the authority hears a cookie only after a real PAM Success" rests on caller cooperation.
  - Why: the polkit domain (what the authority believes) and the UI domain (what the user saw) are one mutable public state machine.
  - Where: `crates/toolkit/riode-toolkit-polkit/src/lib.rs:25-28`, `types.rs:75-86`, `flow.rs:169,243,275`.
  - Fix: private `flow` + read-only UI view; `AuthRequest` built only inside the DBus agent (`pub(crate)` constructor); keep the cookie out of public signals.
- [ ] 🔒 **H8 — `Storage` is a mutable open vault** — `open(any_dir, scope)`, a free-form shared key namespace, and raw byte `read`/`write` that bypass the versioned `Envelope`.
  - Why: the write path is careful (removal-under-lock, atomic rename, injective escaping), but any crate can open another crate's data dir, collide on a key, or plant bytes `use_record` will later fail to parse.
  - Where: `crates/toolkit/riode-toolkit-store/src/storage.rs:48,84,89,96,107`.
  - Fix: `open(scope)` resolving the dir internally, a `Namespace` handle that prefixes keys, raw byte access `pub(crate)`, `dir()` debug-only.
- [ ] 🔒 **H9 — `AssetId::from_bytes` forges content-addressed identity** — a `pub const` constructor bypassing `hash()`, so any crate (including `maio-macros`) can mint an id for bytes that were never hashed.
  - Why: the whole maio journal, dedup and artifact store trust `AssetId` to be the blake3 identity of `(input, transform_params, engine_version)`.
  - Where: `crates/maio/maio-core/src/lib.rs:42` (used by `FromStr` at `:92` and by `hash()` at `:38`).
  - Fix: `pub(crate)`; the only public mints stay `hash()` and `FromStr`.
- [ ] 🔒 **H10 — Engine raw GPU capability chain** — `device()`, `queue()`, `persistent()`, `persistent_view()`, `instance()`, `config()`, `adapter_info()` and `init_with_target(impl Into<wgpu::SurfaceTarget>)` expose the raw device, and `WgpuRenderer::gpu()` re-exports the whole context upward.
  - Why: the renderer's job is to *be* the wgpu domain; the platform crate is already wgpu-typed through `init_with_target` (`riode-platform-wayland/src/runner.rs:190`), bypassing the `Backend` seam, and `renderer.gpu().device()` reaches every `pub(crate)` cache two steps away.
  - Where: `crates/engines/riode-engine-wgpu/src/context.rs:647-691`, `:451`; `renderer/mod.rs:111`.
  - Fix: narrow purpose-named capabilities (`create_debug_texture`, `poll_device`), a neutral `RenderTargetDesc` for `init_with_target`, an engine-defined `AdapterSummary` instead of `wgpu::AdapterInfo`, and `gpu()` gone or gated behind an installed probe capability.

## Medium

- [ ] 🧱 **M1 — `pub mod internal` exports macro plumbing unhidden and ungated** — `component_scope`, `component_scope_named`, `view_child`, `presence_wrap`, `PresenceMode`, callable by any crate to mint component scopes or fabricate presence runs, bypassing hook-slot discipline.
  - Where: `crates/core/riode-core/src/lib.rs:12`, `src/internal.rs` (verified: no `#[doc(hidden)]` on the module).
  - Fix: `#[doc(hidden)]` + an unstable one-module contract (`__macro_contract`) that generated code alone targets; everything else `pub(crate)`.
- [ ] 🧱 **M2 — `#[component]` emits a public raw body fn and silently guesses the runtime path** — the generated `__riode_component_body_*` keeps the original fn's visibility (`body_sig` cloned from `input.sig`), so a downstream crate can run hooks outside a `component_scope`; `runtime_path::resolve` falls back to `quote!(::riode)` when neither crate is found.
  - Where: `crates/core/riode-core/macros/src/lib.rs:98,124-135`, `macros/src/runtime_path.rs:19`.
  - Fix: emit the body with no `vis`; make `resolve` emit `compile_error!` with a dependency hint.
- [ ] 🧱 **M3 — `Signal::new` takes a raw `Rc<RefCell<ReactiveRuntime>>`; `FrameScheduler.runtime` is a `pub` field** — anyone can construct signals against a runtime captured from a public field, hold the `Rc` past the engine's lifetime, or `borrow_mut()` mid-frame.
  - Where: `crates/core/riode-core/src/reactive/signal.rs:48`, `runtime/scheduler.rs:52`.
  - Fix: `Signal::new` `pub(crate)`/doc-hidden; `use_signal(cx, …)` with a scope token as the only creation path; hide `runtime` behind `Engine::with_reactive`.
- [ ] 🧱 **M4 — `Key(pub String)` plus a blanket `From<S>` makes tree identity forgeable** — a colliding key merges or steals reconciliation and per-key hook state; `LayoutNode.key` is a `pub` field, so with H1/H2 identity can be rewritten outside `bind_key`.
  - Where: `crates/core/riode-core/src/foundation/key.rs:5-19`.
  - Fix: private field, string conversions only on the builder surface, `LayoutNode.key` private and written through `TreeArena::bind_key`.
- [ ] 🧱 **M6 — `riode-shared` re-exports the engine as `wgpu`, and `shims/riode-wgpu` is a pure glob** — the core-side hot-reload image hard-binds the concrete rasterizer under a name that reads like the raw wgpu crate, and the shim forwards every current and future engine item.
  - Where: `crates/core/riode-shared/src/lib.rs:4` (`pub use riode_engine_wgpu as wgpu;`), `crates/shims/riode-wgpu/src/lib.rs:1`.
  - Fix: expose deliberate entry points under a `backend` namespace; enumerate the shim or delete it; gate the engine dependency behind a feature.
- [ ] 🔒 **M7 — Ten ambient `RIODE_*` env vars still change render semantics, cached in `OnceLock`s** — `RIODE_SCALE`, `RIODE_REFERENCE`, `RIODE_SHOW_DAMAGE`, `RIODE_RENDER_SCALE`, `RIODE_DITHER`, `RIODE_PIPELINE_CACHE`, `RIODE_PIPELINE_CACHE_DIR`, `RIODE_GPU_TIME`, `RIODE_TEMP_FULL_CLEAR`, `RIODE_TRACE_FRAME`. (An eleventh, `RIODE_VERIFY_FRAMES`, is gone from the code — the coverage check runs unconditionally at `renderer/scene.rs:85` — but `lib.rs:72` and `renderer/frame_coverage.rs:24` still name it as the instrument, so drop the prose with the rest.)
  - Why: any library, script or stray export flips supersampling, dither, clear strategy or frame verification with no API trace, and first-read timing decides the arm for the whole session.
  - Where: `crates/engines/riode-engine-wgpu/src/backend.rs:27` (`RIODE_SCALE`), `context.rs:327,338,357,385` (`RIODE_GPU_TIME`, `RIODE_RENDER_SCALE`, `RIODE_REFERENCE`, `RIODE_SHOW_DAMAGE`), `pipeline/disk.rs:126,137` (`RIODE_PIPELINE_CACHE`, `RIODE_PIPELINE_CACHE_DIR`), `formats.rs:43` (`RIODE_DITHER`), `renderer/init.rs:124` (`RIODE_TRACE_FRAME`), `renderer/scene/frame_setup.rs:140` (`RIODE_TEMP_FULL_CLEAR`).
  - Fix: a single `RenderOptions::from_env()` in the host/platform layer handing an explicit struct to `WgpuBackend`/`WgpuRenderer`; the engine reads only struct fields.

  ```rust
  // before — the dials are the shell's: process-wide, read once, unreachable from the app
  AppConfig::new().backend_factory(riode_engine_wgpu::create_backend)

  // after — the host layer reads the environment once and hands the engine a struct
  AppConfig::new()
      .render_options(RenderOptions::from_env().scale(2.0).dither(false))
      .backend_factory(riode_engine_wgpu::create_backend)
  ```
- [ ] 🔒 **M8 — `PamConversation::start(config_dir, config, user)` accepts arbitrary PAM stacks** — a caller can point the conversation at any `pam.d`-shaped directory it controls.
  - Where: `crates/toolkit/riode-toolkit-auth/src/pam.rs:70`.
  - Fix: a `PamStack` enum (`Polkit`, `Greeter`, explicit `Path` constructor behind a feature); `config_dir` resolved inside the crate.
- [ ] 🔒 **M9 — `MaxTries` is silently converted into unbounded session restarts** — `AuthFailed | MaxTries` both `start_session()` again, with no cap and no cooldown.
  - Where: `crates/toolkit/riode-toolkit-polkit/src/flow.rs:256-260`.
  - Fix: a bounded `Attempts(u8)` in the type and a cooldown; kill `switching: Rc<Cell<bool>>` in the same pass (see audit-defensive D4).
- [ ] 🔒 **M10 — `respond(&str, consumed: bool)` leaks PAM wire semantics and the first caller is already wrong** — `consumed` must mirror the prompt's echo style; `AuthFlow::submit` hardcodes `true` for visible prompts, and `respond` does not check `response_required`, so a caller can desynchronize the lockstep protocol.
  - Where: `crates/toolkit/riode-toolkit-auth/src/pam.rs:115`, `riode-toolkit-polkit/src/flow.rs` `submit`.
  - Fix: `respond(&self, value: &str)` deriving `consumed` from the stored `PamMessage`; no-op or queue when no prompt is awaited.
- [ ] 🧱 **M11 — `QueryClient::find` hands out the live `Rc<Entry>` with all-pub signals** — any consumer can set `Success` with arbitrary data, flip `fetching` mid-flight, or corrupt `updated_at`; `set_data` needs no ownership proof.
  - Where: `crates/toolkit/riode-toolkit-query/src/client.rs:141,204`, `src/entry.rs:16-30`.
  - Fix: private `Entry` fields + read accessors, a narrow `seed`/`MutationHandle` write path, and a reader type instead of the live `Rc` out of `find`.
- [ ] 🧱 **M12 — `net` vs `network` naming collision with two unrelated `Connectivity` types, and `ManagedObject` re-exported raw** — transport vs NetworkManager is the right split, but a wifi-picker file compiles or fails depending on which `Connectivity` import wins.
  - Where: `crates/toolkit/riode-toolkit-net/src/connectivity.rs:10` (`pub trait Connectivity`), `riode-toolkit-network/src/types.rs:5` (`pub enum Connectivity`), `riode-toolkit-network/src/lib.rs` (`pub use riode_toolkit_dbus::ManagedObject`).
  - Fix: rename one side (`riode-toolkit-nm`, or the trait → `OnlineProbe`); reshape `ManagedObject` into `WifiNetwork`/`WiredDevice` before it leaves the crate.

  ```rust
  // before — two `Connectivity` types, so a file that needs both has to alias one
  use riode_toolkit_net::Connectivity as Transport;   // a trait
  use riode_toolkit_network::Connectivity;            // NetworkManager's enum

  // after — the transport probe has its own name
  use riode_toolkit_net::OnlineProbe;
  use riode_toolkit_network::Connectivity;
  ```
- [ ] 🔒 **M13 — `DBusConnection::raw()`, `Network::manager()/objects()` expose the bus plumbing as the API** — any consumer issues arbitrary system-bus calls, bypassing the state machines that keep NM interactions coherent.
  - Where: `crates/toolkit/riode-toolkit-dbus/src/connection.rs:59`, `riode-toolkit-network/src/net.rs:75,80`.
  - Fix: `raw()` `pub(crate)` (polkit's agent serving moves inside the dbus crate); `Network` exposes operations and derived signals only.
- [ ] 🧱 **M14 — every `shims/*` crate is a one-line glob of a parked platform crate** — the old name forwards whatever the new crate exports tomorrow, with no gate and no way to evolve independently.
  - Where: `crates/shims/riode-{wayland,macos,windows,android,ios,wgpu}/src/lib.rs:1` (all verified as bare `pub use …::*`).
  - Fix: delete them (none is a build input), or enumerate + `#[deprecated]`.
- [ ] 🧱 **M15 — two writers to the reduced-motion preference** — a process-global `AtomicBool` with free fns *and* `InputController::set_reduced_motion`; the doc comment claiming the controller is "the one writer" is contradicted four lines later.
  - Where: `crates/ui/riode-input/src/motion.rs:13,16,25`, `controller.rs:294`.
  - Fix: fold the static into `InputController` (per-runtime, fixes multi-window and test isolation); keep `prefers_reduced_motion()` read-only if pull callers need it.
- [ ] 🧱 **M16 — `riode-input` re-exports the element DSL and the `view!` macro** — `pub use riode_core::input;`, `riode_elements::{g, group, GroupElement}`, `riode_elements_macros::view`, so consumers who wanted focus handling get three upstream surfaces and no version pin.
  - Where: `crates/ui/riode-input/src/lib.rs:14-16`.
  - Fix: re-export the input contract only (`Focusable`, `FocusScope`, `Roving`, `Keymap`, `use_input`); `#[doc(hidden)] #[deprecated]` for one release if compatibility is needed.

## Low

- [ ] 🧱 **L1 — `unsafe` SIMD swizzle kernels live in core** — AVX2/SSSE3/NEON pixel math in a crate whose manifest deliberately depends on no rasterizer.
  - Where: `crates/core/riode-core/src/render/swizzle.rs:17-123` (verified: `swizzle_avx2` and friends still `unsafe`).
  - Fix: move to a `riode-raster-kernels` crate (or a core feature gate) so `unsafe` in core is zero.
- [ ] 🧱 **L2 — the wayland platform crate's module tree advertises an API it does not have** — every module is `pub` while the interesting types inside are `pub(crate)`, so `riode_platform_wayland::handlers` and `::host` resolve for importers although `handlers` exports nothing and `HostSurface`/`HostConfig` are crate-private; the intended entry points are `WaylandBackend`, `overlay_run`, `OverlayConfig`/`SurfacePolicy`/`HotConfig`.
  - Where: `crates/platforms/riode-platform-wayland/src/lib.rs:9-17` (`pub mod` tree; the `pub use` allow-list below it, `:19-28`, is already the half that exists), `host.rs:44,56` (`pub(crate)` types reachable only as an unimportable module path).
  - Fix: demote to `pub(crate) mod handlers/host/stage/surface_target` and re-export what embeds need through the existing allow-list.
- [ ] 🧱 **L3 — `Availability` setters are public on the UI-facing head** — the read side and the write side ship together, so any UI code can claim or revoke availability.
  - Where: `crates/toolkit/riode-toolkit-common/src/availability.rs:52,58`.
  - Fix: `AvailabilityHandle` (backend: `set_*`) vs `Availability` (UI: `available()`/`ready()`), the `Bridge`/`BridgeSender` shape.
- [ ] 🧱 **L4 — `util::paths` violates util's own "no filesystem" contract and duplicates store/xdg resolution** — two crates own "where the shell's XDG dirs live" and resolve them differently (store per scope, util per shell id).
  - Where: `crates/toolkit/riode-toolkit-util/src/paths.rs:21-98` (`ShellPaths::from_env`, `use_paths`), vs `riode-toolkit-store/src/paths.rs`.
  - Fix: move `ShellPaths`/`use_paths` into `riode-toolkit-store` (or `riode-toolkit-xdg`).
- [ ] 🧱 **L5 — `ChildHandle: Clone` clones a live child process handle** — two clones share the pid, so `abort()` from one kills the other's conversation; "at most one live head" is a comment.
  - Where: `crates/toolkit/riode-toolkit-auth/src/pam_fork.rs:16-28`.
  - Fix: `ChildHandle: !Clone` (it already sits in `Rc<RefCell<Option<…>>>`); clone semantics share signals, never the child.
- [ ] 🧱 **L6 — test-interface gaps: no `Spawner` port and no fake bus; tests still reach time and runtime ambiently** — the `Clock` port landed (`riode-toolkit-common/src/clock.rs`: `trait Clock`, `SystemClock`, `ManualClock`, `clock_of`/`set_clock` on the runtime, used by `toolkit-util/src/timed.rs,hooks.rs`), so time is injectable on the toolkit side. What is left: `toolkit-io/tests/process.rs` still spawns real `/bin/sh` and polls with 10 ms sleeps against a deadline because there is no `Spawner` port, `toolkit-dbus` has no fake bus (its tests build `detached` managers and feed events, which pins the state machine but never the transport), 135 `ambient_guard` sites under `crates/toolkit/` still take their runtime from the thread rather than a constructor, and sibling `*_tests.rs` modules reach internals through `super::*`.
  - Why: the missing seam is structural, not test hygiene — the domain offers only "the real thing", so a test author has nothing else to plug in, and tests passing through internals never prove the public API sufficient.
  - Where: `crates/toolkit/riode-toolkit-io/tests/process.rs`, `crates/toolkit/riode-toolkit-dbus/tests/`, workspace-wide `ambient_guard` usage (135 sites under `crates/toolkit/`).
  - Fix: a `Spawner` port, a fake DBus, `Runtime` threaded through constructors (see the analysis in `audit/domain-investigation.md`); the `Clock` half is the template now.

## Decisions that bind

- Closed-by-default is the target model; closed domains already in the tree are the templates, not the exceptions: `riode-lint` (`deny_unknown_fields` + explicit allow-list), `Bridge`/`BridgeSender`, `WaylandBackend`/`OverlayHost`, `KeyDispatcher`, `PamResult::default() == PamError`, EOF → `Aborted`, unloadable records never overwritten.
- The Zero-GPU contract is the proof that Cargo-enforced gates work here: core has no rasterizer dependency, backends arrive via `AppConfig::backend_factory` consuming only the `scene` display list. Do not weaken it for a convenience.
- Fail-closed auth defaults are deliberate and stay: the thesis applies to *internal* invariants, not to guards against the external world that types cannot seal.
- Wayland `delegate_noop!`/`unreachable!` traps are a documented exception: the protocol surface cannot be narrowed client-side.
- Fix order (each step is small and test-first through the new API): (1) `TreeArena` pilot — private plumbing fields + verbs, `arena_tests.rs` rewritten through the public API; (2) thread `Runtime` explicitly and drop `ambient_guard` from the public path; (3) security gates at compile time (`RIODE_PAM_STUB`, capped retries, sealed `Polkit.flow`/`AuthRequest`); (4) identity minting closed (`AssetId::from_bytes`, `Key`, `Signal::new`); (5) enumerated re-exports, de-glob or delete shims, stop the DSL re-exports in `riode-input`; (6) `Spawner`/`Clock`/fake-bus seams.
