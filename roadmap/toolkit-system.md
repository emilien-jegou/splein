# toolkit-system.md — `crates/toolkit/`, system half: the unstarted crates, the sound backend, the core input fixes, and the deferred inventory

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

Companion to `toolkit.md`, which carries the application half (net, query, store, common, util,
intl, router) and the cross-cutting decisions. The system spec is
`docs/research/desired-toolkit-api.md`.

Everything shipped stays shipped: `dbus`, `io`, `xdg`, `desktop`, `power`, `network`, `bluetooth`,
`media`, `notifications`, `tray`, `display`, `system`, `monitor`, `auth`, `polkit`, `color` and
`sound`'s CLI backend all exist under `crates/toolkit/` with end-user docs in
`documentation/src/components/sections/libs/`. None of that is listed again here.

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
- [!] 🧱 **`riode-toolkit-compositor`'s own backend.** The windowset/projection trait plus an
  ext-workspace backend is shippable now against a headless compositor that implements ext-workspace
  (wlroots-family fixtures) or a mock; the project's own compositor backend waits for the engine
  agent's surface work.

## riode-toolkit-sound — the native backend

- [ ] 🐛 **The native `pipewire` backend, for real per-channel peaks.** The `pipewire` feature
  (`crates/toolkit/riode-toolkit-sound/Cargo.toml`) is declared and enables nothing; the shipped
  backend is `pw-dump` snapshots + `wpctl` defaults + `pw-cli` verbs, and nothing in it calls
  `Peaks::handle`, so `level()` reports the zeros it was built with. The CLI meter path's decision is
  already settled by the crate: `src/peaks.rs:94-100` records that `pw-top -b` carries no peak column
  (checked against a live daemon), which contradicts `PeakSample`'s doc at `src/peaks.rs:7-10`. What is
  left over from the abandoned branch is an orphan: `src/peaks_tests.rs` tests a `parse_pw_top_row`
  that `src/peaks.rs` does not define, and no `mod peaks_tests` declares the file.
  - Why: a peak meter is the one audio control a CLI snapshot cannot fake; it is why the crate's own
    manifest calls `backend-cli` replaceable rather than finished (`Cargo.toml:13-18`) — the docs page
    (`documentation/src/components/sections/libs/sound.mdx`) teaches only the volume/mute verbs and
    the `Gone` degrade.
  - Where: `crates/toolkit/riode-toolkit-sound/src/` (`peaks.rs`, `peaks_tests.rs`, `lib.rs`),
    features `backend-cli` / `pipewire`.
  - Gate: a real level on a playing sink, and in the same test binary the CLI backend's degraded
    `Availability` when `pw-dump` is absent.
  - Needs: `libpipewire-0.3` development headers in the devenv shell — absent today, which is why
    the feature is empty — and one decision: whether the first meter is the `pw-top` single-peak path
    (then `parse_pw_top_row` lands, `peaks_tests` is registered, and the column is confirmed on a
    live daemon) or the native tap. Per-channel volume averaging from the registry also has known
    quirks, so the native backend's channel math needs its own fixtures.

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

- [ ] 🐛 **`PointerEvent::is_dragging` doc and impl disagree.**
  `crates/core/riode-core/src/input/event.rs` documents "whether this event carries a held button,
  whether it moved or not" and implements `matches!(self.phase, PointerPhase::Drag)`, so a `Down` or
  `Up` with a held button answers `false`.
  - Why: doc-only today (callers gate on tracker state separately) but a trap for the next caller.
  - Where: `crates/core/riode-core/src/input/event.rs`.
  - Gate: rename to `is_drag_phase`, or make the implementation match the doc; test over the four
    phases.

  ```rust
  // before — the doc says "carries a held button"; the code answers the `Drag` phase only
  on_pointer_move={move |e: &PointerEvent| if e.is_dragging() { at.set(e.position) }}

  // after — the Gate's rename: the name answers the phase, not the button
  on_pointer_move={move |e: &PointerEvent| if e.is_drag_phase() { at.set(e.position) }}
  ```

- [ ] 🐛 **`contains_clipped` admits a zero-sized clip at exactly (0,0).**
  `crates/core/riode-core/src/input/hit.rs` rejects empty bounds then trusts
  `clip.is_none_or(|c| c.contains(point))`, and `contains` is inclusive at the edge — so a child
  scrolled entirely away stays clickable on the window's top-left pixel.
  - Why: a phantom hit steals a click from whatever is actually there.
  - Where: `crates/core/riode-core/src/input/hit.rs` (`contains_clipped`).
  - Gate: a zero-sized clip at `(0, 0)` reports a miss; test beside the existing hit tests.
- [ ] 🐛 **`pointer_leave` receives the position the pointer moved _to_.**
  `crates/core/riode-core/src/input/router.rs` (`update_hover`) fires `HoverInfo { position }` from
  the enclosing move branch, so a leave handler wanting the last inside-position gets the
  destination.
  - Why: a handler computing "which edge did I exit by" is wrong on every diagonal exit.
  - Where: `crates/core/riode-core/src/input/router.rs` (`update_hover`), the hover tracker.
  - Gate: a leave handler asserts the last inside-position; test walks the pointer out diagonally.

  ```rust
  // before — `position` is the destination, so "which edge did I exit by" is wrong on every diagonal
  on_pointer_leave={move |e: &HoverInfo| edge.set(edge_of(e.position))}

  // after — the same handler reading the same field; the value is the last position inside
  on_pointer_leave={move |e: &HoverInfo| edge.set(edge_of(e.position))}
  ```

## Deferred, with reasons

Every item below was researched in `docs/research/more-toolkid.md`. Most are out of scope until a
consumer exists — but two of them named consumers that have since arrived in core (`riode-input`'s
keys/focus/drag, `riode-a11y`, `riode-devtools`, `riode-image-assets`), so those two rows are the
remaining gap rather than the whole feature.

- [!] 🧭 Forms + schema, tables, virtualization, search (§2.4–2.7) — no consumer.
- [!] 🧭 Zustand/Jotai/Redux-shaped state, machines, worker pools (§2.10, §2.11, §2.13) — `util` +
  `query` cover today's needs.
- [!] 🧭 Streams (WebSocket/SSE/RPC) and the §2.16 extras (typeahead, `use_announce`) — the rest of
  this row now ships in core: drag-reorder as `dsl::reorder` (`on:reorder`, `riode-input`'s
  `autoscroll`), the chord keymap, focus scope with trap/roving/tab-order in
  `crates/ui/riode-input/src/{keymap,chord,focus_scope,roving,focus,tab_order}.rs`, and the
  accessibility tree with its AT-SPI bridge in `crates/core/riode-a11y` (feature `atspi`).
- [!] 🧭 Toasts (§2.19), and a query-cache view inside the existing inspector — images and fonts load
  through `riode-image-assets` (`load_asset`, `ImageLimits`) and `scene::glyph::FontSource`, and an
  in-app inspector ships (`riode-devtools`' `inspector.rs` + `toggle.rs`: F12/⌘I, box outlines, hover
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
