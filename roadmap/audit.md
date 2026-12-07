# audit.md — domain-isolation findings still open in the workspace

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

Severity and IDs are the ones from `audit/report.md`, kept so the report and the per-domain
reviews stay citable. Every item below was re-checked against the tree; each states what is
still there, not what was once there. Two findings of the report are fixed and are gone from this
file: M5 (`force_one_group_per_pass` no longer exists — `force_reference_mode` now only sets the
engine's own atomic, `engine-wgpu/src/context.rs:372`) and H4 (the facade's `pub use riode_core::*`
is an enumerated contract of twelve modules, and core's `pipeline`/`event` are crate-private with
`layout` two verbs wide — landed 2026-12-10 in `8b60c30e`). The report's own counts are also wrong:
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
arena at all. The amplifier closed too: `TreeArena::get_mut` is `pub(crate)` (H2,
`tree/arena.rs:386`), so an outside crate edits a node's *style* through `edit_style` and there is
no second door. H1 and H3 are what is left of the trio — crate-only plumbing fields and `NodeState`
groups, read through `window_size`/`is_settling_presence`/`axes_of`.

## High

Nothing here about re-export surface: H4's three layers are closed (the prelude globs
`foundation::authoring` only, `hot-reload` is a feature, and the facade's glob is now the twelve
rows of `crates/core/riode-facade/src/lib.rs` — a module reaches an app by being named there with
its reason, never by being `pub` in core). What that gate cost is in `8b60c30e`: demoting
`layout`/`pipeline`/`event` named five dead items and a 446-line unwired feature, which is the
argument for the gate rather than a side effect of it.

- [ ] 🔒 **H10 — the surface target is still `wgpu`-typed at the seam** — `WgpuContext::init_target` takes `impl Into<wgpu::SurfaceTarget<'static>>`, so `riode-platform-wayland` names wgpu to build a layer surface and bypasses the `Backend` factory seam the facade otherwise enforces. The rest of this finding closed 2026-12-10: the device chain (`device`, `queue`, `persistent`, `persistent_view`, `instance`, `config`, `adapter_info`, `WgpuRenderer::gpu`) is behind the `probe` feature.
  - Why: a backend the facade does not own should be reachable only through the factory. Today a platform crate links wgpu itself to hand the engine a handle pair, which is one more crate that must track wgpu's major version.
  - Where: `crates/engines/riode-engine-wgpu/src/context.rs` (`init_target`), `crates/platforms/riode-platform-wayland/src/{surface_target.rs,runner.rs}`.
  - Fix: a neutral `RenderTargetDesc` (`RawHandles { display, window }` plus an owned variant) that the engine converts to `wgpu::SurfaceTarget` internally, so the platform crate's only wgpu-shaped code is the `raw-window-handle` traits it already needs. Blocked on building that crate to verify: it is `exclude`d from the workspace and needs the wayland system libraries. Probed 2026-12-12 — the agent sandbox cannot do it: the `cc` wrapper resolves to clang out of the harness's own `_internal` directory, whose libstdc++ is too old (`GLIBCXX_3.4.30` not found), so `cargo check` there dies in dependency build scripts before reaching this crate. Verification is the developer's, or a `direnv exec .` build of a tree the agent must not create.

## Medium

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
- [ ] 🧱 **L6 — 135 ambient runtime reads are the last missing test seam** — the `Clock` and `Spawner`
  ports landed, and the bus seam landed on 2026-12-13: `crates/toolkit/riode-toolkit-dbus/tests/fake_bus.rs`
  is a fake peer on a `UnixStream::pair` — a served interface with typed properties, `GetAll`, `Get`,
  `PropertiesChanged`, `GetManagedObjects` and `InterfacesAdded`, and both collectors (the property
  group and the object manager) syncing and then following a change, no daemon and no desktop. What is left is the other half: 135 `ambient_guard` sites under `crates/toolkit/` take their
  runtime from the thread rather than from a constructor, which is why a test cannot mount two heads of
  the same domain without them sharing an ambient stack.
  - Why: a constructor that takes its runtime would let a test own two runtimes, and the guard would
    stop being the way every head is assembled. The bus half was structural for the same reason —
    the domain offered only "the real thing", so a test author had nothing else to plug in.
  - Where: 135 `ambient_guard(` call sites under `crates/toolkit/`, `crates/toolkit/riode-toolkit-common/src/{clock,spawn}.rs`
    (the shape to copy).
  - Fix: the ambient sweep crate by crate as each head's constructor starts taking the runtime it
    already receives.
  - **Read the "why" precisely (2026-12-13).** The ambient runtime has two jobs and the sweep can only
    take one. A head's *construction* asks the thread which runtime it is on — `use_runtime()` is
    `current_scope().runtime()` — and that is what a constructor taking the runtime it already receives
    fixes. A head's *result* is a `Copy` `Signal<T>`, and every `get`/`set` on it resolves its runtime
    ambiently too (`reactive/ambient.rs` panics "signals cannot cross engines" when the epochs differ;
    `ambient_tests.rs` pins it). So after the sweep a test can still not read two heads' signals under
    one guard: what it gains is that building the second head no longer requires faking a component
    body. Read the item above as that, not as "two live heads share nothing".
  - **No `*_in` twins (owner's call, 2026-12-13).** The runtime-taking door is the domain's own
    constructor — `PropertyGroup::subscribe(runtime, …)`, `Storage::open(dir, scope)`, `Http::new` —
    which is named for the thing it builds, not for the hook it shadows. A `use_stored_in(&runtime, …)`
    beside `use_stored(…)` is two spellings for one job and is refused. Six of the fourteen ambient
    heads cannot have a runtime-only door at all, because they recall hook state (`use_cell`/`is_stable`:
    `query`, `mutation`, `persist`, `remembered`, `timed`): their environment is a scope, not a runtime,
    so they keep `detached`-style constructors. The sweep's deliverable is therefore each head's body
    reduced to `let runtime = use_runtime(); <Constructor>(&runtime, …)`, and nothing in an app's
    `view!` changes. Making even that ambient read disappear is the wider fork — the component handing
    its `cx` to every hook — and that is a `signals.md`-scale DSL change, not this item.
  - **The shape, settled 2026-12-13 (owner's call: ambient stays).** Providers *are* ambient, so a
    framework whose hooks take their context as a parameter has traded a dynamic scope for an argument
    on every call. The sweep therefore keeps all three thread-locals (`CURRENT` for hook slots,
    `DESCENT` for providers, `STACK`/`LAST` for `Copy` handle resolution) and changes only where a head
    reads them: `Cx` owns the runtime already (`Inner.runtime`), so a head asks the context once and
    hands the result to the domain's **public constructor** — `Storage::for_scope(runtime, scope)`,
    `PropertyGroup::subscribe(runtime, …)` — with the head reduced to one line. No `_in` twin, no
    carried `Cx`, nothing in a `view!` moves. First slice landed: `Cx::runtime()` and
    `use_runtime()` defined through it, so the ambient read has one owner and one panic message.
    Rejected: `Cx::enter(|cx| …)` handing every body its context (a compile error instead of a panic,
    at the price of a parameter everywhere), and the `use_stored_in` twin above.
  - **What the bus fixture cost, kept because each line was a hang or a wrong answer (2026-12-13).** A
    p2p server's `build()` does not return until its peer's authentication handshake arrives, so it must
    be built on its own thread before the client half exists. A p2p server has no `unique_name()` and
    zbus's object server never reads a destination, so the address is a label — but a call with *no*
    destination hangs, so some name must be there. And `GetAll` belongs to
    `org.freedesktop.DBus.Properties`, with the watched interface as its argument: `collect_sync` was
    addressing it to the watched interface, which the GDBus services on every desktop accept and a
    strict peer refuses. That was a real defect the fixture found on its first run, which is the
    argument for the seam.
