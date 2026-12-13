# platforms.md — what a platform crate is, and the one direction this layer never had

Five directories under `crates/platforms/`, and four of them are empty files: `android` is 0 lines,
`ios`, `macos` and `windows` are one blank line each. The fifth, `riode-platform-wayland`, is 2699
lines, sits in the root manifest's `exclude` list, and therefore has never been seen by `cargo lint`.
That is not a half-built layer. It is one crate that answered a question the other four have not been
asked yet — and Android will copy whatever answer it finds.

The question is the owner's, and it has two answers:

- **The platform crate controls riode.** It owns `main`, the event loop, protocol dispatch, hot
  reload, the dev console, and calls `Engine` and the rasterizer itself. That is what
  `runner::overlay_run` does today (`runner.rs:156`).
- **The platform crate plugs into riode.** `riode::app::run` stays the only composition root; a
  platform supplies only what core cannot know — a surface, a backend, the nine native calls, and the
  protocol extras the engine forwards.

**This file decides the second**, and the argument is that the first is 2699 lines of the second
having been wrong. `overlay_run` re-implements `runner/slots.rs`, `runner/slot.rs`, `runner/boot.rs`
and `runner/lifecycle.rs` — a runtime per surface, frame pacing, hot reload, the IME area, the cursor,
the dev console — because the loop in core is written against `winit::EventLoop`, and a layer surface
has no `winit` window. Two costs are paid today:

- **Every per-window feature gets written twice.** Drag-out, the pointer bridge, the clipboard mirror,
  the wheel accelerator, `pre_present_notify` and (in `scroll.md`) anchor preservation all live in
  `slot.rs`. A forked host keeps the copy that existed when it forked, and nothing in the tree makes
  the fork visible.
- **The crate cannot depend on the app crate, so it depends on a dylib image.** `riode_shared` is
  `riode-devkit`, and the crate's own manifest explains why: a static copy "would diverge every
  cross-boundary type". That edge exists only because the host is *outside* the app. Move the host
  inside and the edge, and the hazard it documents, both disappear.

## The good news: the expensive half of the seam already exists

The engine is platform-agnostic where it matters. `WgpuContext::init_with_target(target: impl
SurfaceHandles, …)` (`context.rs:496`) takes any surface, and its doc says so: "one context, two ways
to have a surface". The winit lock is at the *app* level and it is a single line —
`BackendFactory = fn(Arc<Window>, u32, u32)` (`runner/backend.rs:181`) — plus
`WindowSlot::window: Arc<Window>` (`slot.rs:85`) and the `Arc<Window>` the engine's `create_backend`
takes (`riode-engine-wgpu/src/lib.rs:97`).

And the surface the loop actually needs is small. Every native call core makes on a window today, in
the whole of `app/`:

| Call | Why the loop needs it |
| :--- | :--- |
| `id()` | routing an event to a slot |
| `scale_factor()` | logical↔device conversion, damage |
| `inner_size()` | configure, resize |
| `request_redraw()` | the pace |
| `set_visible()` | a declared-hidden window |
| `set_cursor_icon()` | the pointer contract |
| `set_ime_allowed()` / `set_ime_cursor_area()` | text input |

Eight methods. That is the whole trait. No window manager policy, no titlebar, no maximisation — a
surface handle is what the loop asks for, and a layer surface can answer all eight.

## What each platform forces out of the seam

The seam is not "a window". Reading the five targets against the eight calls is what says what it
must carry, and the mobile row is the one that changes the shape:

| Target | Surface comes from | Windows | Popups | Event loop owned by | Text input |
| :--- | :--- | :--- | :--- | :--- | :--- |
| Wayland layer shell | `zwlr_layer_surface_v1`, one per output, **size from `configure`** | none — layer only | `xdg_popup` + parent grab | us (poll the connection fd) | `text-input-v3` |
| Wayland toplevel | `xdg_toplevel`, via winit | several | `xdg_popup` | winit | `text-input-v3` |
| Windows / macOS | `HWND` / `NSView`, via winit | several | `WS_POPUP` / `NSPanel` | winit | TSF / `NSTextInputClient` |
| Android / iOS | `ANativeWindow` / `CAMetalLayer`, handed over by the OS | one Activity | app-level `Dialog` | **the OS, calling us** | IMM / UIKit |

Two rows say the same thing, and it is the thing that decides the seam: on Wayland a surface's size
arrives as a `configure` **after** the surface exists, and on Android a surface is created *and
destroyed* by the system around an app that keeps running. So a surface is **given and revoked**, not
created by the loop — `windows.md`'s "declared, opened lazily by the loop" is a desktop assumption
that the trait must not bake in. A `Host` that answers `configured(resized)` and `gone()` covers both;
`AppConfig::window(...)` stays the desktop door on top of it.

The parallel with a frontend framework's client/server split is worth exactly one sentence: a
component tree is the same on both sides, and what differs is *where a capability comes from* —
`document` on the client, a request on the server — which the framework **marks** rather than sniffs at
runtime. Riode's tree is already host-agnostic; what is unmarked is capability provenance, which is
why `backend_factory` can name `Arc<winit::Window>` and `riode-core` can link `arboard` for the
desktop path (`os-clipboard`, `Cargo.toml:44`). Where the parallel breaks, and it matters: a web app
renders in both places and the two outputs are interchangeable. A riode surface is drawn by exactly
one host, and "serialize the tree for the other side" has no equivalent here. Only the marking rule
carries over.

## What belongs in it — and what does not

| In a platform crate | Not in it |
| :--- | :--- |
| surface creation for the shells core cannot express, and its `configure`/`close` plumbing | the loop, `Slots`, `WindowSlot`, pacing, per-window runtimes |
| a `Backend` over the engine's `init_with_target`, for a `Surface` | hot reload, the dev console, the startup banner |
| the eight surface calls, implemented against the native object | `AppConfig`, window declarations, extension slots |
| protocol extras the engine must forward verbatim (blur region, item hints, `set_stage`) | any interpretation of what a paint *means* — that stays in `riode-engine-wgpu::compose` |

The last row of each column is the rule worth keeping: this crate forwards WSL modules and geometry
lanes and interprets nothing, which is what stops it from growing a second renderer. What it must
also stop growing is a **compositor-plugin client**: `item_hints.rs`, `background_effect.rs` and
`stage.rs` name Hyprland's `riode-item-v1` and `ext-background-effect-v1`, and no other compositor has
either. They are protocol clients, so they belong beside the protocol, and the platform crate should
be handed the stack to forward.

## What has landed: the seam

2026-12-22, in two halves.

**The surface.** `app::Surface` is what the loop asks a window for — id, scale, size, refresh rate,
redraw, visibility, cursor, IME, title, size request, and the two `raw-window-handle` supertraits.
`SurfaceId` is ours because a compositor has no twin for `winit::WindowId`, and `BackendFactory`
takes `Arc<dyn Surface>`, so nothing above `boot.rs` names a window.

**The pump.** `app::Host` is the four things core cannot know (`open`, `waker`, `exit`, `wake_after`);
`HostEvent` is the loop's vocabulary (`Ready`, `Resumed`, `Wake`, `AboutToWait`, `Input`, `Gone`,
`Exiting`); `HostLoop` is the loop a host owns, and `Waker` is the one call that wakes it.

**The input.** `app::InputEvent` is what `HostEvent::Input` carries: pointer moved / button / left,
wheel in lines or physical px, modifiers, a key, composing text, focus, a file drag, resize, rescale,
redraw, close. `runner/winit_input.rs` is the only file that translates a platform event into it, and
`pointer.rs`, `window_input.rs`, `slot.rs` and `AppExtension::on_event` stopped naming winit the same
day. The vocabulary gained one member the engine had been dropping — `KeyCode::Function(n)` — because
the inspector's F12 was reaching the extension and not the keyboard.
`AppConfig::run_on(root, host)` runs the app on a loop core does not own, and `run` is that call with
the winit host. `Slots` routes by `SurfaceId`, the loop's skeleton is `runner::Session`, and
`runner/winit_host.rs` is the only file that translates a platform event. The gate is
`runner/host_fake_tests.rs`: two surfaces opened, one resized, both closed, the loop ended — no window,
no device.

What has not landed is the item below: the layer-shell host is still written beside the seam rather
than over it.

## p1

- [ ] 🧭 **A transient surface in the seam — popups, menus and context menus** — the third kind of
      surface, and the one the two High rows in `missing-features.md` are actually waiting on. A popup
      is not a window: it has no frame and no task-switcher entry, it is positioned against a *rect*
      inside its parent rather than against the screen, it is dismissed by a click outside it, it
      follows its parent when the parent moves, and it dies with the parent. A right-click context menu
      is the same thing with a grab; a tooltip is the same thing without one.

      The request, one member on [`Host`](../../crates/core/riode-core/src/app/host.rs):

      ```rust
      fn open_transient(&mut self, request: &TransientRequest) -> Option<Arc<dyn Surface>>;
      ```

      ```rust
      pub struct TransientRequest {
          /// The surface it belongs to. A transient with no live parent is gone, not merely hidden.
          pub parent: SurfaceId,
          /// The rect inside the parent it is placed against, in the parent's logical px — the
          /// trigger's own rect, which a view already has (`use_ref()`), not the pointer's position.
          pub anchor: ResolvedRect,
          /// Which edge of `anchor` the popup's own edge touches, and the gap between them.
          pub side: PopupSide,
          pub offset: (i32, i32),
          /// The size the content wants. A host may clamp it to the region it must stay inside.
          pub size: (u32, u32),
          /// Whether the compositor grabs the seat for it: a menu takes the grab (a click outside
          /// dismisses and is swallowed), a tooltip does not.
          pub grab: bool,
          /// What it may be moved inside when `size` does not fit where `side` asked for.
          pub within: Constraint,
      }
      ```

  - Why a request and not a `WindowOptions`: a window is *declared* by the app and opened by the loop
    from a key. A transient is opened by a view, anchored to a rect the layout resolved in the same
    frame, and lives exactly as long as the menu it shows. Folding it into `WindowOptions` would give
    the window table a second lifecycle and a `WindowId` nobody can name.
  - Placement policy, and where it lives: the host asks the platform. `xdg_positioner` carries an
    anchor rect, an anchor/gravity pair, an offset and `constraint_adjustment`, and the compositor
    flips and slides the popup itself — that is the same work twice if riode computes it. So the
    ordered-fallback grammar the earlier DSL proposals carried is **not** in this item; it is a host's
    private business, and the seam states only `side`, `offset`, `size` and `within`. A host with no
    positioner (a future Android) implements the same four fields its own way.
  - Lifecycle, in the seam's existing words: `HostEvent::Gone` when the platform dismissed it, the same
    event as a window closing; a parent's `Gone` closes its transients first. `Surface::request_size`
    re-asks for a size when the menu's content reflows, and the parent moving does not need an event at
    all — the compositor moves the popup.
  - What winit cannot do, stated so nobody waits for it: winit 0.29 exposes no popup path, so the winit
    host answers `None` and a menu declared on a toplevel window stays inside it. That is why this item
    sits behind the layer-shell host rather than beside it.
  - Where: `app/host.rs` (the member and the request type), `app/window.rs` (the declaration a menu
    names), `runner/session.rs` (a transient in the slot set is not a window: it has no engine of its
    own), the wayland crate's `open.rs`/`surface.rs` for `xdg_popup`.
  - Gate: the fake host opens a transient against a rect and drops it, and the session reports one
    window with one transient alive rather than two windows; on the compositor side, a menu that
    extends past its parent's edge and dismisses on an outside click.
  - Needs: the layer-shell host below, because it is the only host that will implement it first.

- [ ] 🧱 **The layer-shell host is written over the seam, not beside it** —
      `overlay_run`/`HostBoot`/`EngineFactory`/`reload.rs`/`poll.rs` are replaced by a `Host` impl plus
      `App::config().host(wayland::layer_shell(policy))`. `SurfaceSession` keeps the surface and the
      engine; the pacing, the console, and the hot-reload supervisor become core's again.
  - Why: this is the delete that pays for the seam above — ~1200 of the crate's 2699 lines are
    policy core already owns, and the copy is what drifts.
  - Where: `crates/platforms/riode-platform-wayland/src/{runner,host,open,session,reload,poll}.rs`.
  - Gate: the overlay and the dock run through `riode::app::run` as two configurations of one app; the
    crate links `riode-core` + `riode-engine-wgpu` and no longer depends on `riode-devkit`.
  - Needs: the crate in the workspace (the item below) — a host written against a seam `cargo lint`
    cannot see is a host nobody checks. Both halves of the seam landed 2026-12-22, surface and input,
    so nothing in core blocks this.

- [ ] 🐛 **The wayland crate joins the workspace** — add `crates/platforms/*` to `members` (keeping
      the four empty ones out until they hold something), inherit the workspace's `smithay-client-toolkit` /
      `wayland-client` pins, and delete its private `Cargo.lock`. Its `README.md` also needs repairing:
      its file table names `src/surface_target.rs`, which is `foreign_surface.rs`, and omits
      `open.rs`, `session.rs`, `poll.rs`, `reload.rs`, `drag_out.rs` and `stage.rs`.
  - Why: `cargo lint` cannot see the crate today, so the 250-line budget, the responsibility headers
    and the Clippy ratchet have never applied to it — and a doc table that names a deleted file is the
    first symptom of that.
  - Where: root `Cargo.toml` (`members`, `exclude`), the crate's `Cargo.toml`, its `README.md`.
  - Gate: `cargo lint` exits 0 with the crate in `members`; `scripts/check-parked.sh` is deleted or
    names only crates that still need it.
  - Needs: the item above, because a crate that duplicates the host would trip `module-import` and
    the arity rules the moment it becomes visible.

## p2

- [ ] 🧱 **Capabilities travel as a value, not as a build dependency of core** — clipboard, IME,
      cursor, drag-out and popups are what a host *has*, and two of them are linked into `riode-core`
      today (`arboard` behind `os-clipboard`, `wl-clipboard-rs` in the desktop path). The seam should
      hand the loop a capability record; an Android host has a clipboard, an IME and a cursor, and has
      none of `arboard`.
  - Why: without it, "Android support" means a fourth `cfg(target_os)` in core, which is the same
    mistake as `cfg(winit)` one layer down.
  - Where: `app/runner/clipboard.rs`, `runner/clipboard_pixels.rs`, `runner/text_input.rs`,
    `runner/cursor.rs`; the desktop impl stays where it is.
  - Gate: core builds with no clipboard crate and no `winit` for a host that supplies its own, and the
    desktop demos still copy and paste.

- [ ] 🧱 **The compositor protocol glue leaves the platform crate** — `item_hints.rs`,
      `background_effect.rs` and `stage.rs` become a client of `riode-item-v1` and
      `ext-background-effect-v1` (the `compositor` half `toolkit-system.md` already plans), and the
      platform crate is handed a stack to forward. `protocols/riode-item-v1.xml` stays byte-identical
      to the plugin's copy, checked by `tests/protocol_sync.rs`.
  - Why: the crate's headline responsibility is "present a surface"; a Hyprland glass channel living
    inside it is why the crate reads as a framework rather than a backend.
  - Where: `src/{item_hints,background_effect,stage}.rs`, and the plugin's client crate.
  - Gate: the overlay still sends the same stack to the same plugin, and nothing in the platform crate
    names a compositor.

## p3

- [ ] 🧱 **The four empty platform crates are promises nobody can check** — `android`, `ios`, `macos`
      and `windows` hold 0, 1, 1 and 1 lines. Each is either deleted (the name comes back with the
      port) or reduced to a README stating what it will hold and what the seam gives it.
  - Why: an empty member in `exclude` reads as "in progress" to everyone who greps for it, and costs a
    real investigation to discover it is empty.
  - Where: `crates/platforms/*`, root `Cargo.toml`.
  - Gate: no directory under `crates/platforms/` without a `Cargo.toml` whose crate builds.

## Deferred

- [!] **macOS and Windows platform crates** — deferred: neither has a shell winit cannot express.
  A toplevel, a second window and a popup are all in `winit`'s vocabulary, so the work there is
  configuration, not a crate. What would reopen it is a native popup with a parent grab on those
  platforms, which `windows.md` p2 keeps Wayland-only by the owner's decision.
- [!] **A second host for toplevels on Wayland** — deferred: `xdg_toplevel` already works through
  winit, and a hand-written toplevel host would be the *third* copy of the loop. The layer-shell host
  is the only one that earns its place, because it is the only one winit refuses.
