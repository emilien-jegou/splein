# toolkit-system.md — `crates/toolkit/`, system half: the unstarted crates, the sound backend, the core input fixes, and the deferred inventory

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

Companion to `toolkit.md`, which carries the application half (net, query, store, common, util,
intl, router) and the cross-cutting decisions. The system spec is
`docs/research/desired-toolkit-api.md`.

Everything shipped stays shipped: `dbus`, `io`, `xdg`, `desktop`, `power`, `network`, `bluetooth`,
`media`, `notifications`, `tray`, `display`, `system`, `monitor`, `auth`, `polkit`, `color` and
`sound`'s CLI backend all exist under `crates/toolkit/` with end-user docs in
`documentation/src/components/sections/libs/`. None of that is listed again here.

## The app's event bridge is pumped by the app, not by the frame

- [ ] 🧭 **Pump a bridge at the frame seam** — `Bridge<E: Send>` in `riode-toolkit-common` carries
  cross-thread events into the reactive thread, and nothing in core pumps it: every app that uses
  one has to call `.pump()` from a per-frame callback it remembers to write. `docs/research/application-state.md`
  §10 names it as the missing affordance of the model it blesses.
  - Why: a bridge nobody pumps is an app that silently stops reacting to worker events, and the
    forgetting is invisible because the type has no way to say it.
  - Where: `crates/core/riode-core/src/runtime/engine/frame.rs` (where `pump_tasks` is called),
    `crates/toolkit/riode-toolkit-common/src/bridge.rs`.
  - Gate: a bridge registered app-side is drained once per frame without an app callback, a probe
    shows the handler running inside the frame, and an app that never registers pays nothing.
  - Needs: a decision on how core names a toolkit type it does not depend on — a registered pump
    closure (`AppConfig`), not a `Bridge` mention in core.

## riode-toolkit-wayland and riode-toolkit-compositor — not started

- [ ] 🧱 **The whole `wayland` crate.** Neither `riode-toolkit-wayland` nor `riode-toolkit-compositor`
  exists under `crates/toolkit/`. Order inside the milestone: connection + registry + output
  tracking, fractional scale, layer surface, toplevels, idle pair, capture, background effect, popup
  positioner, data device.
  - Why: no shell can place a layer surface, read an output list or drive idle without it; it is the
    last system milestone and the only thing between the toolkit and a real bar.
  - Where: new `crates/toolkit/riode-toolkit-wayland`, following the `riode-platform-wayland` seam —
    protocol objects and event handling in the toolkit, presentation engine-side. The platform crate
    is read for `surface_target` patterns, never depended on.
  - Gate: every hook gets three tests against a headless compositor (devenv ships `pkgs.hyprland`,
    which is wlroots-family, so the fixture exists under that name): a protocol handshake, a
    configure-sequence state machine, and a protocol withdrawn mid-session.
    `crates/platforms/*/tests/protocol_sync.rs` is the style template.
  - Needs: two decisions — the night-light / gamma protocol (a `wlr-gamma-control`-class protocol or
    nothing), and the engine owner's surface work for `compositor`.
  - **Reverified 2026-12-16:** the fixture the gate asks for is on `PATH` in the devshell —
    `/nix/store/…-hyprland-0.56.2/bin/Hyprland`, from `devenv.nix`'s `pkgs.hyprland` (kept for the C++
    plugin's headers). It starts headless (`WLR_BACKENDS=headless`) and speaks the protocols in the list,
    so the three-tests-per-hook gate is runnable today; the missing pieces are the two decisions above,
    not the environment. Nothing is started in this tree yet — `crates/toolkit/` has no `wayland`
    directory — so what this reverification buys is the shape of the first commit: a crate whose tests
    own one headless compositor process, and a connection/registry/output module that the rest of the
    milestone hangs off.
- [!] 🧱 **`riode-toolkit-compositor`'s own backend.** The windowset/projection trait plus an
  ext-workspace backend is shippable now against a headless compositor that implements ext-workspace
  (wlroots-family fixtures) or a mock; the project's own compositor backend waits for the engine
  agent's surface work.

## riode-toolkit-sound — the native backend

- [ ] 🐛 **The native `pipewire` backend, for real per-channel peaks.** The `pipewire` feature
  (`crates/toolkit/riode-toolkit-sound/Cargo.toml`) is declared and enables nothing; the shipped
  backend is `pw-dump` snapshots + `wpctl` defaults + `pw-cli` verbs, and nothing in it calls
  `Peaks::handle`, so `level()` reports the zeros it was built with. The CLI meter path is settled
  and cannot be revived: `src/peaks.rs:94-100` records that `pw-top -b` carries no peak column
  (checked against a live daemon), so there is no row parser to write. The tap itself is real and
  tested (`peaks_tests` pins observe/land/release); only the producer is missing.
  - Why: a peak meter is the one audio control a CLI snapshot cannot fake; it is why the crate's own
    manifest calls `backend-cli` replaceable rather than finished (`Cargo.toml:13-18`) — the docs page
    (`documentation/src/components/sections/libs/sound.mdx`) teaches only the volume/mute verbs and
    the `Gone` degrade.
  - Where: `crates/toolkit/riode-toolkit-sound/src/` (`peaks.rs`, `peaks_tests.rs`, `lib.rs`),
    features `backend-cli` / `pipewire`.
  - Gate: a real level on a playing sink, and in the same test binary the CLI backend's degraded
    `Availability` when `pw-dump` is absent.
  - Needs: `libpipewire-0.3` development headers in the devenv shell — **reverified absent
    2026-12-16** (`pkg-config --exists libpipewire-0.3` fails in `direnv exec .`; `devenv.nix` names no
    pipewire package at all), which is why the feature is empty. This is the only thing standing between
    the item and a first commit: the tap, the frame fill and the degraded `Availability` are all
    already tested against fakes. Then one producer: a `pw_stream`/registry tap on the playing sink's
    monitor that feeds `Peaks::handle` per frame. Per-channel volume averaging from the registry also
    has known quirks, so the native backend's channel math needs its own fixtures.

  ```rust
  // before — the tap is observed, but nothing in the CLI backend calls `Peaks::handle`, so the
  // spelling works today and the meter paints 0.0
  let peaks = Peaks::new(Rc::clone(&runtime), 2);
  let _tap = peaks.observe();
  peaks.level(0);             // 0.0 — a real tap with no sample behind it

  // after — the same three calls: the frame is silent, the native backend fills it in
  let peaks = Peaks::new(Rc::clone(&runtime), 2);
  let _tap = peaks.observe();
  peaks.level(0);             // the playing sink's own level
  ```

## riode-core input — carried over from the bug sweep

## Deferred, with reasons

Every item below was researched in `docs/research/more-toolkid.md`. Most are out of scope until a
consumer exists — but two of them named consumers that have since arrived in core (`riode-input`'s
keys/focus/drag, `riode_core::a11y`, `riode-inspector`, `riode-image-assets`), so those two rows are the
remaining gap rather than the whole feature.

- [!] 🧭 Forms + schema, tables, virtualization, search (§2.4–2.7) — no consumer.
- [!] 🧭 Zustand/Jotai/Redux-shaped state, machines, worker pools (§2.10, §2.11, §2.13) — `util` +
  `query` cover today's needs.
- [!] 🧭 Streams (WebSocket/SSE/RPC) and the §2.16 extras (typeahead, `use_announce`) — the rest of
  this row now ships in core: drag-reorder as `dsl::reorder` (`on:reorder`, `riode-input`'s
  `autoscroll`), the chord keymap, focus scope with trap/roving/tab-order in
  `crates/primitives/src/input/{keymap,chord,focus_scope,roving,focus,tab_order}.rs`, and the
  accessibility tree with its AT-SPI bridge in `crates/core/riode-core/src/a11y/` (feature `a11y`).
- [ ] 🧭 **The asset component: URLs, priority, progress, eviction.** Promoted to High 2026-12-22, and
  the split is decided rather than open: `<image>` stays a file-or-bytes raster and never fetches,
  while one component from this folder owns the URL — its policy, retry, priority, progress surface
  and cache eviction — and hands decoded bytes down. It absorbs the old `image cache control` row for
  the reason the two were always one: eviction needs a URL, and only the component that fetched has
  one. Today: `load_asset`/`ImageLimits` decode and cap (`crates/primitives/src/image/`), `image-remote`
  fetches, and nothing queues, prioritizes or reports.
  - Where: a new `crates/toolkit/riode-toolkit-asset`, with the network half behind its own feature —
    the network half has no mime parsing here and no proxy policy here, and a crate that does not
    exist yet must not name a TLS stack.
  - Gate: two `<image>`s over one URL fetch once; a low-priority fetch yields to a visible one; a
    cancelled fetch releases its slot; and a probe showing `<image src={url}>` no longer compiles into
    a fetch, because the tag never learned to fetch.
- [!] 🧭 Toasts (§2.19), and a query-cache view inside the existing inspector — images and fonts load
  through `crates/primitives/src/image/` (`load_asset`, `ImageLimits`) — there is no
  `riode-image-assets` crate and no `FontSource` type — and an
  in-app inspector ships (`riode-inspector`' `inspector.rs` + `toggle.rs`: F12/⌘I, box outlines, hover
  reports, status HUD). Toasts exist only as a hand-rolled `ToastProvider` in a test file.
- [!] 🧭 A record store with indices (`use_db`, IndexedDB's real job) — an index is a cursor engine,
  not a value; a later phase of `store` if ever.
- [!] 🧭 The intl extras named in that crate's doc: compact/currency notation (`icu_experimental`), a
  message-extraction script, compile-time `t!()` codegen (it bakes the locale into the binary and
  blocks runtime switching), per-zone *names* ("Pacific Time").
- [!] 🧭 The router extras named in that crate's doc: string paths with `useParams` (the enum is the
  contract), file-based route codegen (nothing to codegen in a compiled binary), transition ownership
  (a route says *what*, the animation layer says *how it appears*).
- [!] 🔒 A clipboard *hook* stays engine-gated — but the engine is no longer write-only.
  `riode-toolkit-io` has no clipboard hook and no `[features]` section at all, and the toolkit reaches
  the clipboard only through `riode_core::reactive::use_clipboard()`, whose `write(..)` is queued and
  handed to the router each frame. What the row must stop claiming: "reading the system clipboard is
  nobody's job" — `app/runner/clipboard.rs:94-109` reads it through arboard (feature `os-clipboard`)
  for Ctrl+V/Ctrl+X, and `sync()` pushes the engine's clipboard out after each presented frame.
  Remains: a toolkit-level hook, and any `available`/failure surfacing.
- [!] 🧱 Persistent-property survival across a hot reload is the engine agent's reload story, not a
  toolkit one — the toolkit only provides `common::Reloadable` and `carry_over`.
