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

The last High finding, H10 — the surface target being `wgpu`-typed at the seam — landed
2026-12-14 as a type: `WgpuContext::init_target` takes `impl SurfaceHandles`, a blanket trait over
`raw-window-handle`'s two handle traits (`crates/engines/riode-engine-wgpu/src/surface.rs`), so a
platform crate describes the surface it owns without naming the rasterizer — and without pinning a
version of it. `riode-platform-wayland` follows: `surface_target.rs` became `foreign_surface.rs`,
which mints the handle pair and stops there, and its manifest lost `wgpu` and its `= "30"` pin.
`tests/foreign_surface.rs` pins the seam by playing a foreign platform. The rest of the finding
closed 2026-12-10: the device chain (`device`, `queue`, `persistent`, `persistent_view`, `instance`,
`config`, `adapter_info`, `WgpuRenderer::gpu`) is behind the `probe` feature.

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

## Feature boundaries the manifest defeats

**A18 is fixed 2026-12-10.** Every edge from `riode` down to `riode-core` now opts out of its
dependency's defaults (`riode-elements`, `riode-input`, `riode-primitives`, `riode-render-contract`,
`riode-image-assets`, `riode-toolkit-{common,net}`), the facade forwards what it stopped inheriting
(`core-default`, `text-runtime`, `hot-reload`, `tracy`, `devtools`), and the invariant is enforced at
commit time rather than remembered: `cargo lint`'s `manifest-default-features` rule walks the
facade's subtree over path edges and refuses any edge that leaves `default-features` on a dependency
whose own `default` is non-empty. Measured before and after with
`cargo tree -e features -p riode --no-default-features -i riode-core`: **nine `riode-core` feature
entries, `desktop`/`hot-reload`/`os-clipboard` among them — and winit in the build — became none.**
The rule was proved by removing one `default-features = false` and watching it name that edge.

Two things the fix turned up, which is why this paragraph is longer than a line:

- **`riode-core` did not compile without its defaults.** Five ungated items (`BackendFactory` in
  `app/config.rs`, three `use` lines and the desktop-only imports in `app/runner/mod.rs`) made
  `cargo check -p riode-core --no-default-features` fail with four unresolved imports. They are now
  cfg-gated, so the display-less engine core exists as a build for the first time.
- **`cargo build -p riode --no-default-features` did not build, and the reason was not a manifest.**
  `riode-elements --no-default-features` has twelve compile errors in `text/{runs,shape,balance}.rs`
  — the stub text engine the `text-runtime` flag advertises has never been compiled. That is a text
  pipeline defect, not a feature-boundary one, so it was filed and fixed there the same day
  (`architecture-text.md`, "the `text-runtime` kill-switch"): eleven ungated items and three
  shaping-only probes, after which `cargo check -p riode --no-default-features` exits 0. Worth
  stating plainly, because it is the whole point of the item: until A18 the broken stub was
  *unreachable*, since the re-enabled defaults kept `text-runtime` on — the failure mode this item
  was about, hiding a second one.
