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
| a `Backend` over the engine's `init_with_target` | hot reload, the dev console, the startup banner |
| the eight surface calls, implemented against the native object | `AppConfig`, window declarations, extension slots |
| protocol extras the engine must forward verbatim (blur region, item hints, `set_stage`) | any interpretation of what a paint *means* — that stays in `riode-engine-wgpu::compose` |

The last row of each column is the rule worth keeping: this crate forwards WSL modules and geometry
lanes and interprets nothing, which is what stops it from growing a second renderer. What it must
also stop growing is a **compositor-plugin client**: `item_hints.rs`, `background_effect.rs` and
`stage.rs` name Hyprland's `riode-item-v1` and `ext-background-effect-v1`, and no other compositor has
either. They are protocol clients, so they belong beside the protocol, and the platform crate should
be handed the stack to forward.

## p1

- [ ] 🧱 **The loop's vocabulary is core's, not winit's** — a `Host` trait in `app/runner/`
      (`open_surface`, `surface_gone`, `resized`, `request_redraw`, `scale_factor`, `size`,
      `set_visible`, `set_cursor`, `set_ime_area`, `set_ime_allowed`, plus `run(on_event)`), and the
      `HostEvent` enum it pumps. `winit` becomes implementation one, `#[cfg(feature = "desktop")]` as
      it already is everywhere else.
  - Why: today `run_event_loop` *is* `winit::EventLoop::run` (`runner/mod.rs:107`), so no other shell
    can drive the loop that holds every per-window feature. This is the item the other three depend on.
  - Where: `app/runner/mod.rs`, `runner/boot.rs`, `runner/slot.rs`, `runner/slots.rs`,
    `runner/lifecycle.rs`; winit's impl in `runner/winit/` (new).
  - Gate: the desktop path is unchanged under its own probes, and a `Host` written against a fake
    surface — no window, no device — opens two surfaces, resizes one, and drops the other.

- [ ] 🧱 **`BackendFactory` takes a surface, not an `Arc<winit::Window>`** — the app-level door is
      `fn(impl SurfaceHandles, Extent)`, which is what the engine already accepts
      (`context.rs:496`). `WindowSlot::window` becomes whatever the host's surface handle is.
  - Why: one line (`backend.rs:181`) is the only reason an app cannot present into a host-owned
    surface, and it is the same line that keeps `riode-core` depending on `winit` for a *type*.
  - Where: `runner/backend.rs`, `runner/slot.rs:85`, `runner/boot.rs:67`,
    `engines/riode-engine-wgpu/src/lib.rs:97`.
  - Gate: `create_backend` moves to the surface door and the desktop demos still present;
    `grep -c 'winit::window::Window' crates/engines/` is 0.

- [ ] 🧱 **The layer-shell host is written over the seam, not beside it** —
      `overlay_run`/`HostBoot`/`EngineFactory`/`reload.rs`/`poll.rs` are replaced by a `Host` impl plus
      `App::config().host(wayland::layer_shell(policy))`. `SurfaceSession` keeps the surface and the
      engine; the pacing, the console, and the hot-reload supervisor become core's again.
  - Why: this is the delete that pays for the two items above — ~1200 of the crate's 2699 lines are
    policy core already owns, and the copy is what drifts.
  - Where: `crates/platforms/riode-platform-wayland/src/{runner,host,open,session,reload,poll}.rs`.
  - Gate: the overlay and the dock run through `riode::app::run` as two configurations of one app; the
    crate links `riode-core` + `riode-engine-wgpu` and no longer depends on `riode-devkit`.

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
  - Needs: the two items above, because a crate that duplicates the host would trip `module-import`
    and the arity rules the moment it becomes visible.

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

- [ ] 🔬 **Android's surface lifecycle, written against the seam** — the deliverable is knowledge, not
      code: what a `Host` must answer that the eight calls do not cover, given a surface the OS creates
      and destroys around a process that keeps running (lifecycle pause/resume, one Activity, no second
      surface, IME as a distinct connection, input as `MotionEvent` batches).
  - Why: Android is the target that will copy whatever the wayland crate became, and it is cheaper to
    find the seam's gaps on paper than in a port.
  - Where: this file, plus the `crates/platforms/riode-platform-android` README.
  - Gate: a table of the events core must accept and the ones it must emit, each mapped to the
    `Host`/`HostEvent` member that carries it — and either "no new member" or the member that is
    missing, named.
  - Needs: the three p1 seam items.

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
