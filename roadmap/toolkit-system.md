# toolkit-system.md — `crates/toolkit/`, system half: the unstarted crates, the sound backend, the core input fixes, and the deferred inventory

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

Companion to `toolkit.md`, which carries the application half (net, query, store, common, util,
intl, router) and the cross-cutting decisions. The system spec is
`docs/research/desired-toolkit-api.md`.

Everything shipped stays shipped: `dbus`, `io`, `xdg`, `desktop`, `power`, `network`, `bluetooth`,
`media`, `notifications`, `tray`, `display`, `system`, `monitor`, `auth`, `polkit`, `color` and
`sound`'s CLI backend all exist under `crates/toolkit/` with end-user docs in
`documentation/src/components/sections/libs/`. None of that is listed again here.

## Reverify this file before working it

- [ ] 🧱 **Reverify status** — written 2026-12-02, and `crates/toolkit/` has moved since: the L-tier
  landed (`riode-toolkit-io` fakes processes through a `Spawner` port instead of shelling out, the online
  probe is `OnlineProbe`, the device chain is a `probe` feature), the PAM conversation was reshaped, and
  the end-user docs pages for the shipped crates exist. Read each item, open and deferred, against the
  code before working one.
  - Why: the deferred half is ten `[!]` rows whose reasons are the only thing keeping them parked; if a
    reason has stopped being true the row is quietly shippable, and if a crate has appeared under
    another name the row is a duplicate. "Not started" is the claim most likely to be wrong here.
  - Where: `crates/toolkit/` (what exists), `docs/research/desired-toolkit-api.md` (the spec),
    `documentation/src/components/sections/libs/` (what is already taught).
  - Gate: every surviving item names a crate or `file:symbol` that exists today, each `[!]` still carries a
    reason that is true, and the two "not started" crates are confirmed against the tree.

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
  - Gate: every hook gets three tests against a headless compositor (wlroots or Sway in devenv, stub
    scene): a protocol handshake, a configure-sequence state machine, and a protocol withdrawn
    mid-session. `crates/platforms/*/tests/protocol_sync.rs` is the style template.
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
  `Peaks::handle`, so `level()` reports the zeros it was built with. The CLI meter path is
  half-written and contradicts itself: `PeakSample`'s doc (`src/peaks.rs`) says the CLI backend reads
  a single `pw-top` peak per node, `src/peaks_tests.rs` tests a `parse_pw_top_row` for that column,
  and `src/peaks.rs` defines no such function — the test file is not a declared module either.
  - Why: a peak meter is the one audio control a CLI snapshot cannot fake; it is why
    `backend-cli` is documented as replaceable rather than finished.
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

Every item below was researched in `docs/research/more-toolkid.md` and is out of scope until a
consumer exists.

- [!] 🧭 Forms + schema, tables, virtualization, search (§2.4–2.7) — no consumer.
- [!] 🧭 Zustand/Jotai/Redux-shaped state, machines, worker pools (§2.10, §2.11, §2.13) — `util` +
  `query` cover today's needs.
- [!] 🧭 Streams (WebSocket/SSE/RPC), drag, shortcuts, focus management (§2.12, §2.14–2.16) — the
  largest a11y gaps, deliberately out.
- [!] 🧭 Resources (images/fonts), toasts, a devtools inspector window (§2.18, §2.19, §2.21) — `query`
  records entries; no inspector ships.
- [!] 🧭 A record store with indices (`use_db`, IndexedDB's real job) — an index is a cursor engine,
  not a value; a later phase of `store` if ever.
- [!] 🧭 The intl extras named in that crate's doc: compact/currency notation (`icu_experimental`), a
  message-extraction script, compile-time `t!()` codegen (it bakes the locale into the binary and
  blocks runtime switching), per-zone *names* ("Pacific Time").
- [!] 🧭 The router extras named in that crate's doc: string paths with `useParams` (the enum is the
  contract), file-based route codegen (nothing to codegen in a compiled binary), transition ownership
  (a route says *what*, the animation layer says *how it appears*).
- [!] 🔒 A clipboard backend stays engine-gated. `riode-toolkit-io` has no clipboard hook and no
  `[features]` section at all; the only surface is `riode_core::reactive::use_clipboard()`, a
  write-only handle whose `write(..)` is queued on the runtime and handed to the router each frame.
  There is no `available` flag anywhere, and reading the system clipboard is nobody's job — an
  X11/wlroots implementation does not belong to the toolkit.
- [!] 🧱 Persistent-property survival across a hot reload is the engine agent's reload story, not a
  toolkit one — the toolkit only provides `common::Reloadable` and `carry_over`.
