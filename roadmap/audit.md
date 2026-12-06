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

Nothing open. C1 — the reconciler handing `&mut TreeArena` + `&mut SubscriberRouter` to element
code — landed: `ElementNode::reconcile` now takes a `ReconcileCtx`, whose constructor is
`pub(crate)` and whose public verbs are purpose-shaped (`insert`, `set_key`, `mark_dirty`,
`remove_subtree`, `reconcile_children`, …). The free `reconcile`/`replace_child`/
`reconcile_children`/`purge_node` are `pub(crate)`, so no public signature in `dsl/` takes the
arena at all. **What C1 does not close is its amplifier:** `TreeArena::get_mut` is still `pub`
(H2), so the same reach-in is one call away through `Engine::with_arena`. H1/H2/H3 remain the
real gate.

## High

- [ ] 🧱 **H4 — Open-by-default re-export surface across three layers** — the prelude's half is done 2026-12-09: it globs `foundation::authoring` (an exhaustive, documented list of the values an app names — `Color`, `Sizing`, `Key`, `Transform`, `Chain`, `Margin`…) instead of `foundation::*`, and `hot_reload::*` left it, so passes, invalidation masks, snapshots, layer paint and `dlopen` machinery are no longer in every app author's glob. Three layers still leak:
  - Why: any new `pub` item in core becomes application API with no inclusion gate.
  - Where: `crates/core/riode-facade/src/lib.rs:8` (`pub use riode_core::*` — the facade forwards all 18 core modules), `crates/core/riode-core/src/lib.rs:3-20` (18 `pub mod`, `internal` and `hot_reload` among them), `crates/core/riode-core/src/prelude.rs` (a second, now-bare `hot_reload` mention would re-add the machinery).
  - Done 2026-12-09: step (1), the `#[doc(hidden)] __contract` module (`crates/core/riode-core/src/contract.rs`) holding the nine paths generated code names — `Margin`, `Sizing`, `Propagation` and the six event types — with `riode-core/macros/src/engine/props.rs` emitting `#runtime::__contract::…` instead of `#runtime::prelude::…`, so a type can no longer enter an app author's glob by being needed by a macro.
  - Open, in the order the layers stack: (2) `hot_reload` behind a feature (`hot-reload`, on for the dev loop and off for a shipped app), with `riode-shared`/`dev` gated on it; (3) the facade replacing its glob with an enumerated contract, and core's `lib.rs` moving `internal` into `__contract` and demoting what no sibling crate needs.
- [ ] 🔒 **H10 — the surface target is still `wgpu`-typed at the seam** — `WgpuContext::init_target` takes `impl Into<wgpu::SurfaceTarget<'static>>`, so `riode-platform-wayland` names wgpu to build a layer surface and bypasses the `Backend` factory seam the facade otherwise enforces. The rest of this finding closed 2026-12-10: the device chain (`device`, `queue`, `persistent`, `persistent_view`, `instance`, `config`, `adapter_info`, `WgpuRenderer::gpu`) is behind the `probe` feature.
  - Why: a backend the facade does not own should be reachable only through the factory. Today a platform crate links wgpu itself to hand the engine a handle pair, which is one more crate that must track wgpu's major version.
  - Where: `crates/engines/riode-engine-wgpu/src/context.rs` (`init_target`), `crates/platforms/riode-platform-wayland/src/{surface_target.rs,runner.rs}`.
  - Fix: a neutral `RenderTargetDesc` (`RawHandles { display, window }` plus an owned variant) that the engine converts to `wgpu::SurfaceTarget` internally, so the platform crate's only wgpu-shaped code is the `raw-window-handle` traits it already needs. Blocked on building that crate to verify: it is `exclude`d from the workspace and needs the wayland system libraries.

## Medium

- [ ] 🔒 **M8 — `PamConversation::start(config_dir, config, user)` accepts arbitrary PAM stacks** — a caller can point the conversation at any `pam.d`-shaped directory it controls.
  - Where: `crates/toolkit/riode-toolkit-auth/src/pam.rs:70`.
  - Fix: a `PamStack` enum (`Polkit`, `Greeter`, explicit `Path` constructor behind a feature); `config_dir` resolved inside the crate.
- [ ] 🔒 **M9 — `MaxTries` is silently converted into unbounded session restarts** — `AuthFailed | MaxTries` both `start_session()` again, with no cap and no cooldown.
  - Where: `crates/toolkit/riode-toolkit-polkit/src/flow.rs:256-260`.
  - Fix: a bounded `Attempts(u8)` in the type and a cooldown; kill `switching: Rc<Cell<bool>>` in the same pass (see audit-defensive D4).
- [ ] 🔒 **M10 — `respond(&str, consumed: bool)` leaks PAM wire semantics and the first caller is already wrong** — `consumed` must mirror the prompt's echo style; `AuthFlow::submit` hardcodes `true` for visible prompts, and `respond` does not check `response_required`, so a caller can desynchronize the lockstep protocol.
  - Where: `crates/toolkit/riode-toolkit-auth/src/pam.rs:115`, `riode-toolkit-polkit/src/flow.rs` `submit`.
  - Fix: `respond(&self, value: &str)` deriving `consumed` from the stored `PamMessage`; no-op or queue when no prompt is awaited.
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
- [ ] 🔒 **M13 — `DBusConnection::raw()` exposes the bus plumbing as the API** — any consumer of the toolkit gets a `&zbus::blocking::Connection` and can issue arbitrary system-bus calls, bypassing the collectors that keep a service's state coherent (a hand-rolled `Set` on NetworkManager's proxy leaves the object tree's signals saying something else).
  - Where: `crates/toolkit/riode-toolkit-dbus/src/connection.rs` (`pub fn raw`), and 20 call sites in six sibling crates (`network`, `system`, `xdg`, `polkit`, `tray`, `dbus`'s own collectors) that build zbus proxies on it.
  - Fix: a typed proxy factory on `DBusConnection` (`conn.proxy::<NetworkManager>(path)`) with `raw()` crate-only, which is also what would let the bus plumbing change without touching six crates. Not done here because it is an API design over five different proxy shapes (`Proxy::new`, `new_owned`, `MessageIterator::for_match_rule`, a collector's `.inner()`), and every call site has to move in one commit — a half-migrated seam is worse than an honest accessor.
  - The `Network::manager()/objects()` half of this finding is the head/sink decision recorded under L3, not a separate item: `manager()` is documented as "custom reads, tests" and its real use in the tree is feeding events.
- [!] 🧱 **M14 — every `shims/*` crate is a one-line glob of a parked platform crate** — the old name forwards whatever the new crate exports tomorrow, with no gate and no way to evolve independently.
  - Deferred 2026-12-10, reason: these six crates are **published compatibility tombstones** for renamed crates (`riode-engine-wgpu-link`, `riode-platform-{android,ios,macos,windows}-link`, and `riode-wayland` under its old name), each with a `build.rs` that warns on every build. Nothing in the tree depends on any of them; they exist so the old name on crates.io resolves to the new crate, which is exactly a glob's semantics.
  - So the remaining choice is a release one, not a code one: delete the tombstones (freeing six published names) or keep reserving them. That is the owner's call, and no code changes either way — which is why it sits here rather than in a refactor.
  - Where: `crates/shims/riode-{wayland,macos,windows,android,ios,wgpu}/src/lib.rs:1` (all verified as bare `pub use …::*`).
  - Fix: delete them (none is a build input), or enumerate + `#[deprecated]`.

## Low

- [!] 🧱 **L3 — `Availability` setters are public on the UI-facing head** — the read side and the write side ship together, so any UI code can claim or revoke availability.
  - Where: `crates/toolkit/riode-toolkit-common/src/availability.rs`, every `*::handle(&self, event)` in `crates/toolkit/`.
  - Deferred 2026-12-10, reason: splitting `Availability` alone would be cosmetic. The head a view holds is also the event sink — `use_power` returns one `Power`, and the bridge closure calls `power.handle(&PowerEvent::Gone)`, which sets availability just as directly as `set_available`. So the door the item names is one of two, and the second is the head's public API.
  - The real seam is therefore the head's construction: `let (head, sink) = Power::new(…)`, the `Bridge`/`BridgeSender` shape one level up, with `handle`/`set_*` on the sink. That changes what an app author writes for every toolkit hook (~30 heads, all their callers and tests), so it is the owner's call on shape and timing rather than a sweep to run here.
  - This is one decision, not several: it is also the remaining half of M13 (`Network::manager()/objects()` exist because a test has to feed the head events), and it is why `Availability`'s setters cannot be closed alone.
- [ ] 🧱 **L6 — test-interface gaps: no `Spawner` port and no fake bus; tests still reach time and runtime ambiently** — the `Clock` port landed (`riode-toolkit-common/src/clock.rs`: `trait Clock`, `SystemClock`, `ManualClock`, `clock_of`/`set_clock` on the runtime, used by `toolkit-util/src/timed.rs,hooks.rs`), so time is injectable on the toolkit side. What is left: `toolkit-io/tests/process.rs` still spawns real `/bin/sh` and polls with 10 ms sleeps against a deadline because there is no `Spawner` port, `toolkit-dbus` has no fake bus (its tests build `detached` managers and feed events, which pins the state machine but never the transport), 135 `ambient_guard` sites under `crates/toolkit/` still take their runtime from the thread rather than a constructor, and sibling `*_tests.rs` modules reach internals through `super::*`.
  - Why: the missing seam is structural, not test hygiene — the domain offers only "the real thing", so a test author has nothing else to plug in, and tests passing through internals never prove the public API sufficient.
  - Where: `crates/toolkit/riode-toolkit-io/tests/process.rs`, `crates/toolkit/riode-toolkit-dbus/tests/`, workspace-wide `ambient_guard` usage (135 sites under `crates/toolkit/`).
  - Fix: a `Spawner` port, a fake DBus, `Runtime` threaded through constructors (see the analysis in `audit/domain-investigation.md`); the `Clock` half is the template now.

## Decisions that bind

- Closed-by-default is the target model; closed domains already in the tree are the templates, not the exceptions: `riode-lint` (`deny_unknown_fields` + explicit allow-list), `Bridge`/`BridgeSender`, `WaylandBackend`/`OverlayHost`, `KeyDispatcher`, `PamResult::default() == PamError`, EOF → `Aborted`, unloadable records never overwritten.
- The Zero-GPU contract is the proof that Cargo-enforced gates work here: core has no rasterizer dependency, backends arrive via `AppConfig::backend_factory` consuming only the `scene` display list. Do not weaken it for a convenience.
- Fail-closed auth defaults are deliberate and stay: the thesis applies to *internal* invariants, not to guards against the external world that types cannot seal.
- Wayland `delegate_noop!`/`unreachable!` traps are a documented exception: the protocol surface cannot be narrowed client-side.
- Fix order (each step is small and test-first through the new API): (1) ~~`TreeArena` pilot~~ — landed 2026-12-09 with H1/H2/H3; (2) thread `Runtime` explicitly and drop `ambient_guard` from the public path; (3) security gates at compile time (capped retries, sealed `Polkit.flow`/`AuthRequest`); (4) identity minting closed (`Key`, `Signal::new`); (5) enumerated re-exports, de-glob or delete shims, stop the DSL re-exports in `riode-input`; (6) `Spawner`/`Clock`/fake-bus seams.
