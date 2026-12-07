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

- [ ] 🧱 **H4 — Open-by-default re-export surface across three layers** — the prelude's half and the
  reload module are closed; the facade still globs core. The prelude globs `foundation::authoring` (an
  exhaustive, documented list of the values an app names — `Color`, `Sizing`, `Key`, `Transform`,
  `Chain`, `Margin`…) instead of `foundation::*`, and `hot_reload::*` left it, so passes, invalidation
  masks, snapshots, layer paint and `dlopen` machinery are not in every app author's glob.
  - Why: any new `pub` item in core becomes application API with no inclusion gate.
  - Where: `crates/core/riode-facade/src/lib.rs` (`pub use riode_core::*` — the facade forwards every
    core module), and the demotion pass over `crates/core/riode-core/src/lib.rs`'s `pub mod` list.
  - Done 2026-12-09 — step (1), `#[doc(hidden)] __contract`: `crates/core/riode-core/src/contract.rs`
    holds the nine paths generated code names — `Margin`, `Sizing`, `Propagation` and the six event
    types — and `riode-core/macros/src/engine/props.rs` emits `#runtime::__contract::…`, so a type
    cannot enter an app author's glob by being needed by a macro.
  - Done 2026-12-10 — step (2), `hot-reload`: `riode-core` declares
    `hot-reload = ["dep:notify", "dep:libloading"]`, the facade forwards it, and `riode-shared`'s
    devkit is gated on it. Two decisions were taken here rather than left open, both following the
    item's own argument that silent absence is the shape this audit deletes: the feature is
    **default-on** (the dev loop is what a demo is built from, so the loop is the default and a
    shipped app says `default-features = false`), and the surface **disappears** without it rather
    than no-opping — `pub mod hot_reload`, `Engine`'s orchestrator field and its six accessors, the
    staged reload error, the frame report, and `AppConfig::hot_reload`/`hot_reload_with` are all
    absent, so a build that cannot swap code has no call site to compile. `AppConfig::dev_console`
    stays ungated: the console selects the tracing filter and prints the frame's failures, which a
    shipped app keeps.
  - What is left — step (3), the top layer: the facade replaces its glob with an enumerated contract,
    and core's `lib.rs` demotes what no sibling crate names. Step (2) is what makes it tractable:
    `hot_reload` no longer has to be enumerated, because without the feature it is not there.
  - Measured with the step (2) pass: gating the module in `lib.rs` alone failed the no-feature build in
    19 places, which is what named the three decouplings — the console and the logging were dev
    tooling, not reload machinery, and now live in `crate::dev`; the build notes are the reconciler's
    state, not the reload loop's, and now live in `runtime/instances.rs`; and the registry that maps
    instances to source files went back to `hot_reload` where its only reader is.
- [ ] 🔒 **H10 — the surface target is still `wgpu`-typed at the seam** — `WgpuContext::init_target` takes `impl Into<wgpu::SurfaceTarget<'static>>`, so `riode-platform-wayland` names wgpu to build a layer surface and bypasses the `Backend` factory seam the facade otherwise enforces. The rest of this finding closed 2026-12-10: the device chain (`device`, `queue`, `persistent`, `persistent_view`, `instance`, `config`, `adapter_info`, `WgpuRenderer::gpu`) is behind the `probe` feature.
  - Why: a backend the facade does not own should be reachable only through the factory. Today a platform crate links wgpu itself to hand the engine a handle pair, which is one more crate that must track wgpu's major version.
  - Where: `crates/engines/riode-engine-wgpu/src/context.rs` (`init_target`), `crates/platforms/riode-platform-wayland/src/{surface_target.rs,runner.rs}`.
  - Fix: a neutral `RenderTargetDesc` (`RawHandles { display, window }` plus an owned variant) that the engine converts to `wgpu::SurfaceTarget` internally, so the platform crate's only wgpu-shaped code is the `raw-window-handle` traits it already needs. Blocked on building that crate to verify: it is `exclude`d from the workspace and needs the wayland system libraries.

## Medium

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
- [ ] 🧱 **L6 — two test seams still missing: no fake bus, and 135 ambient runtime reads** — the `Clock` and `Spawner` ports landed (`riode-toolkit-common/src/{clock,spawn}.rs`, read through `clock_of`/`spawner_of` on the runtime), so a test can now state time and processes instead of inheriting them. What is left: `riode-toolkit-dbus` has no fake bus — its tests build `detached` managers and feed events, which pins the state machine but never the transport, so a `MessageIterator`/proxy call that misbehaves is only found in the field; and 135 `ambient_guard` sites under `crates/toolkit/` take their runtime from the thread rather than from a constructor, which is why a test cannot mount two heads of the same domain without them sharing an ambient stack.
  - Why: the missing bus seam is structural, not test hygiene — the domain offers only "the real thing", so a test author has nothing else to plug in. The ambient reads are the second half: a constructor that takes its runtime would let a test own two runtimes, and the guard would stop being the way every head is assembled.
  - Where: `crates/toolkit/riode-toolkit-dbus/tests/`, `crates/toolkit/riode-toolkit-common/src/{clock,spawn}.rs` (the shape to copy), 135 `ambient_guard(` call sites under `crates/toolkit/`.
  - Fix: a `Bus` port beside `clock_of`/`spawner_of` (`bus_of(runtime)`, a `FakeBus` that answers calls and emits signals), then the ambient sweep crate by crate as each head's constructor starts taking the runtime it already receives.
