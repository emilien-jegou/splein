# status.md — the ledger of every roadmap feature

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

One file per feature, named for the feature. There is no catch-all `roadmap.md`: a plan that covers
everything is a plan nobody can close, and "done" stops being answerable. Landed work leaves its
feature file — it lives in `documentation/` for the user-facing surface and in the git log for the
how. This table is the only place that says where a feature stands.

## Tags

Every item carries one tag, written directly after its flag and before the bold title:

```
- [ ] 🧭 **The `<g>` literal-property inventory** — …
```

| Tag | Name | What earns it |
| :-- | :-- | :-- |
| 📊 | benchmark | the item builds or repairs a measurement: a workload, a baseline, a census, a probe harness, a fixture whose numbers a decision rests on |
| 👁️ | visual testing | the deliverable *is* an eye — a frame on screen, a quality judgement no assertion can give. An item carrying it names, in its gate, the assertion that stands in for the eye and the one thing only a person can judge |
| 🔬 | research | the deliverable is knowledge, not code: a spike, a measurement whose answer changes the design, a question that must be settled before the work can be written down |
| ⚡ | performance | the item exists to make something cheaper — passes, allocations, copies, bytes, frame time. A renderer item that only restructures is not ⚡ |
| 🧭 | DSL | it changes what an app author writes or reads: a tag, a prop, a hook, a grammar, an error message, a page that teaches the surface |
| 🧱 | refactoring | same behaviour, different structure: a module move, a crate split, an extracted trait, a deleted duplicate |
| 🐛 | bugs | something is wrong *today* and the item fixes it: a defect, a false doc line, a gate that cannot pass, a claim the code contradicts |
| 🔒 | security | isolation, capabilities, secrets, auth, trust boundaries, input that came from outside the process |

The tag names the **work**, not the subject: an item about the renderer that makes it faster is ⚡,
not 🧱; a docs page that teaches a spelling the parser rejects is 🐛, not 🧭.

Two tags are allowed when an item genuinely needs two kinds of work, primary first — `🐛⚡` for a
leak that is also the frame-time win. A third means the item is two items.

Housekeeping that fits none of the eight — a test run nobody has done, a stale scratch tree — takes
🧱, because what it repairs is the repo's structure.

The tag always sits in the same place, immediately after the flag. Eleven deferral lines in
`audit-defensive.md` and `toolkit-system.md` carry no bold title at all; their tag is still the first
thing after the flag, which is the position that matters.

## Highest priority

The order is the owner's call — first set 2026-12-05, revised 2026-12-10 — and it is about what the
framework *is* rather than what is broken: the items below change the spelling of every app written
after them, so they get cheaper the sooner they land and more expensive the longer the current
spellings are copied.
**`audit.md` owes no open item since 2026-12-14** (H10, the last row, landed): the ladder below now
starts at `architecture.md`, its position unchanged behind `never-crash.md`, `seams.md` and
`audit-defensive.md`, which also owe nothing open. It stays at priority 1 in this list as the record
of the capability work, and because the two deferrals left in it are the owner's call.
**Ahead of the ladder, since 2026-12-12: `odds.md`.** The owner's call is that every finding the
oddities audit scored 3/5 or above is worked now — 17 items, ordered by the audit's own score, 5/5
first. Fifteen have landed; the two that remain are both in `riode-platform-wayland`, which is
`exclude`d from the workspace and has not compiled since 2026-12-10, so neither is verifiable or
buildable here. The ladder below stands unchanged behind it.
**The hardening call is discharged: all three files are closed.** The owner's 2026-12-09 flag made
every confirmed critical/high review finding the highest priority, with external-interface inputs and
bounded resource use first, and none of it resolved without a regression gate. The set was split into
three on 2026-12-06 when it outgrew one file, and each closed in turn: `hardening-lifecycle.md` (who
owns the thread, the collector and the pump — 2026-12-09, last item the tray's group lease),
`hardening-state.md` (state machines and arithmetic that must not report a wrong answer as true —
its eight remaining items landed as types: a finite number, a landing, a keyed identity, a read view,
a run ticket) and `hardening.md` (the boundary — last items the URL's parsed parts, a bounded feed
that is a type, a menu descent that carries its budget, an opaque trash id, the conversation's frame
codec and reply block, and a picture decode reached only through a checked header).
Every repair took `never-crash.md`'s order — a type that makes the defect unwritable first, a guard at
the boundary last — and a class that repeats earns a `riode-lint` row so its next instance is a build
failure. Those rows were their own file, `lint-guidelines.md`, and it is closed: its filter was that a
rule must be a sentence true in any Rust codebase — a silenced error, an unbounded read, an assertion
that cannot fail, an identity taken from a rendering, a lossy cast — and five of them now fail the
build (`docs/riode-lint.md` R18-R21). The last, the numeric cast, drained to an empty clippy baseline.
**Closed 2026-12-06 — `namespace-props.md`.** A namespace is a prop group and a component may own
one: `#[props(default_namespace = "on")]` on a `Props` record declares it, `on : member` from a call
site and `: member` from a component that resolved the name are the two doors, and any other
namespace is refused with the one declared. `#[expand]` on a component argument takes the record
whole, `#[expand(ns = "onv2")]` serves it under another name, and `riode-grammar::namespace` is the
one resolution point both macro crates link. The element table lost its eleven `on_*` rows, so the
member list exists once, and `Handler<T>` is now the storage type as well as the record's field
type. Gate: `crates/core/riode-elements/tests/namespace_probe.rs`. Page work: the first item of
`documentation.md`'s queue.


**Closed on the way to this list, and left here as one line each:** `gestures.md` (2026-12-08 — nine
gestures on one `GesturePhase`; three- and four-finger gestures are the compositor's),
`animation-triggers.md` (2026-12-08 — the declared scroll timeline seeks the pose as paint and
measures the crossing through the layout slot, so it cannot chase its own answer),
`lint.md` (2026-12-07 — nineteen practice rules, warnings only, catalogue in `docs/riode-lint.md`
R17), `grammars.md` (2026-12-09 — every attribute grammar build-time in `riode-grammar`, the property
table in `riode-elements-schema`, `riode_grammar!` for a prop that owns a keyword table) and
`lint-guidelines.md` (five rules now fail the build, `docs/riode-lint.md` R18-R21).
`signatures.md` is deferred 2026-12-09: every redesign item landed, and the two calls left need the
owner to choose a spelling — the D-Bus triple and the marker methods for generated `bool` setters.

What is left, in this order and for these reasons:

1. `audit.md` — the tree is a closed domain now; what is left is the crates around it. Landed
   2026-12-09: C1 (`ElementNode::reconcile` takes a `ReconcileCtx`, so no public signature in `dsl/`
   takes `&mut TreeArena`), H2 (`TreeArena::get_mut` is crate-only; an outside crate edits a node's
   *style* through `edit_style`), H1 (the damage list, the presence lists, the dirty outbox, the
   transform epoch and the window are crate-only, read through `window_size` / `is_settling_presence`),
   H3 (`NodeState`'s domain groups are crate-only; `leaf_state` stays public because it is the leaf
   extension point, and `axes_of` answers the one question a probe or inspector asks), plus H5, H6 and
   H9. **H4 closed 2026-12-10**: the facade's `pub use riode_core::*` is an enumerated contract of
   twelve modules and their reasons, and core's `pipeline`/`event` are crate-private with `layout`
   two verbs wide. What that gate named on its first run is the argument for it — five dead items and
   a 446-line feature nothing called.
   Nothing outside this repository exploits any of it today, but it is the last of the capability work
   the hardening call named, and the spellings it fixes are the ones every app inherits.
   **2026-12-14: nothing open.** H10, the last row — the surface target still `wgpu`-typed at the
   seam — landed as a type: the engine's door takes `impl SurfaceHandles`, a blanket trait over
   `raw-window-handle`'s two handle traits, and `riode-platform-wayland` hands over a handle pair
   instead of building a wgpu target, so its manifest no longer names the rasterizer or pins its
   version. The file keeps two deferrals (M14, L3), both the owner's call, and drops off the ladder.
2. `seams.md` — the child seam is the surface users write every day. Landed 2026-12-09: `.child()`
   and `.splice()` take the same trait (`IntoSplice`), so text is a child through either name and
   `IntoChildList` — the elements-only twin — is gone; the tuple and array impls moved across, so
   nothing that compiled before stopped. Landed 2026-12-10: the child bound is pinned by a
   `compile_fail` doc test, every crate in the `view!` chain re-ran green, and two items were closed
   on the count that settled them (a `{expr}` root would inherit no typography, and the
   `on_unimplemented` message needs a UI harness the workspace does not vendor). What is left is the
   platform crates the workspace does not build.
   **2026-12-13: nothing open.** The last item (the pages with no compile pin) was deferred on the
   owner's call, after the fence-extraction harness was built and measured rather than argued about:
   191 fences, 27 that compile as written, 162 that do not. The file now owes three deferrals and
   drops off the ladder.
3. `audit-defensive.md` — the defensive half of the audit. Most of it landed as types on 2026-12-10
   (the apply ticket, the `Secret`, greetd's closed enum, the fallible binds, the clock port, the slot
   phase, the opaque uniform slot, `StaticProof`, `Presenting`, abort-vs-supersede), which is why it
   moved up and shrank: `D1` landed its authored and measured halves on 2026-12-11 as `Px`/`Bound`
   (`is_finite()` 142 → 127 across the three crates, and every one left is a narrowing boundary or
   `ResolvedRect`) and `D3` closed the same day (two fallback policies with reasons instead of three,
   and the two impls with no door behind them deleted), which leaves one item: the validated rect
   pair, which is also `D2`'s unobservable clamp, sequenced behind the clip-span design that
   `audit-defensive.md` records.
4. `architecture.md` — the structural half. The retained stacking tree and the paint ABI have both
   landed, so what is left is GPU-side chunk placement and the items a second backend waits on.
   **2026-12-14: the placement item's first half landed** (`a0dd5936`) — every chunk emits clip-free
   under a clip-free key and `clip_op` narrows the clip at replay, layer pairs included, so the
   damage-selected card stops re-lowering: idle arm misses 2 → 1 and hits 1 → 3, hover arm 4.2 → 3
   and 4.8 → 8.85. What it still owes is (b): the root chunk holds the moving marker, and giving that
   node its own chunk is a paint-order decision that needs the owner's eye.
5. `scroll.md` — Stage 4's deletions are done (nothing named `VirtualScrollView` survives in the
   framework) and `VirtualList`/`VirtualTable` ship as example code; what is left is `Sheet` and
   `Tiles` as further examples, the extent wire's silence, and the window's construction lifetime.
   2026-12-10 settled the trace-event question (no trace; the same-frame test is the witness) and
   corrected the "frame-late body read" item, whose premise the code contradicts:
   `ScrollArea` is signals, every derived value reads them inside its `Computed`, and the segment
   drains it.
6. `documentation.md` — the docs are the product surface, and three of its open items are pages the
   plan maps and the site does not have yet.
7. `architecture-text.md` — the glyph phases, every one conditional on Phase 0's baseline, which is
   not measured. The reverify found five phases half-done and none finished, so the file now says which
   half each one owes before it can be ranked by cost.
8. `dsl.md` — what is left of `view!` after `grammars.md` closed. Its biggest item lost its first half
   in the reverify (the property table already moved to `riode-elements/schema`; the routing did not),
   which is what makes the rest answerable.
9. `toolkit-system.md` — the system half of `crates/toolkit/`, five open and ten deferred. Lowest
    because most of it is parked with reasons, and the reverify found the reasons sound for eight of
    the ten: the other two (`[!]` streams/shortcuts/focus, `[!]` resources/toasts/inspector) lost most
    of their content to core and now name only what is missing.

Five of the files above — `audit-defensive.md`, `architecture.md`, `architecture-text.md`, `dsl.md`,
`toolkit-system.md` — went through a reverify pass *(owner's call, 2026-12-07)* before they were
ranked: each was written between 2026-11-23 and 2026-12-02, so every item was re-read against the
tree. The result is in each file and in the rows below — **no item had landed outright**, which is the
useful finding: the tail is a work queue, not a review queue. What the pass changed is how much of
each item is left, and in three cases where it was pointing.

### Parked

`glass-renderer.md` is parked *(owner's call, 2026-12-07)*. Its headline item, the `Pass::wgsl()` still
living in core (the paint-ABI leak against the Zero-GPU contract), is a structure fix nothing outside
the engine observes; its ⚡ items want a frame-time baseline that `animation-engine.md`'s measurement
has not produced yet, so landing them now would be guessing. It keeps its 17 open items and its five
`[!]`; nothing about it became unreachable, it stopped competing with the spelling work an app author
pays for today. The one row on it that does not wait on a baseline is the **wgpu 31 bump** — an API
break is not a perf claim — and that is the exception that pulls the file back in when the engine next
opens that dependency. It sits at 249 of its 250 plan lines, so the next item it takes splits it.

## Status

| File | Feature | Created | Open | `[?]` | `[!]` | Status |
| :--- | :--- | :--- | --: | --: | --: | :--- |
| `audit.md` | domain isolation — capability surfaces, gates, re-exports | 2026-12-02 | 0 | 0 | 2 | **no open item** — priority 1 (**L6 closed 2026-12-13**: the fake bus landed, and the ambient half resolved into three public runtime-taking doors — `Storage::for_scope`, `HttpClient::install`, `query_client_of` with `RouterBuilder::install`/`LayoutBuilder::install` — plus `use_runtime()` redefined through `Cx::runtime()` so the ambient read has one owner. What remains of the 150 `ambient_guard` mentions under `crates/toolkit/` is hook-shaped by nature: a head that arms `use_cell`/`use_signal` cannot be built outside a body, and faking one is how a hook is tested. The last open row is H10; L6's bus half landed 2026-12-13: a fake p2p peer in `riode-toolkit-dbus/tests/fake_bus.rs`, which on its first run found `collect_sync` addressing `GetAll` to the watched interface instead of `org.freedesktop.DBus.Properties`; L6 now owes the 135-site ambient sweep); C1, H1, H2, H3, H5, H6, H7, H8, H9, M1, M2 and M7 landed 2026-12-09 (the reconciler takes a ctx; `get_mut` is crate-only and outside code edits style through `edit_style`; the PAM stub is an argv argument, not an environment variable; an `AssetId` is minted only by `hash()` or `FromStr`; the keymap has one writer, `input.bind`; the tree's plumbing fields and `NodeState` groups are crate-only, read through `window_size`/`is_settling_presence`/`axes_of`; the polkit flow is read through `flow()` and its `handle` door is crate-only; a `Storage` is reached only through `use_storage`, its byte verbs are crate-only, and `namespace(name)` gives a crate its own key space; the prelude globs `foundation::authoring` rather than `foundation::*`, and `hot_reload` left it; the `internal` module is gone, its emitted paths now aim at the doc-hidden `__contract`; a macro that cannot resolve the runtime crate now says so instead of guessing `::riode`; and the renderer's ten `RIODE_*` dials are a `RenderOptions` value read once by the host, so two arms live in one process; the motion preference has one writer, `input.set_reduced_motion`, which sets its own window's reveals and publishes the engine's copy, the free setter gone; the scheduler's runtime handle is crate-only behind `Engine::runtime()`, with `Signal::new` doc-hidden as the head-and-probe door the views never take; the hot-reload image names its rasterizer as `backend` with an allow-list instead of aliasing the engine to `wgpu`; `riode-input` no longer re-exports the DSL or `view!`; identity is written only by the reconciler (`Key`'s field and `LayoutNode.key` are closed, read through `key()`); the online probe is `OnlineProbe` so it stops sharing a name with NetworkManager's enum; a PAM conversation names an installed stack instead of taking a `pam.d` directory, answers stop carrying the dead `consumed` flag and no-op unless a prompt is awaited, and a failed password stops re-prompting at the third attempt; the device chain is a `probe` feature and `WgpuRenderer::gpu()` is behind it; the dead XDG resolver and the SIMD swizzle kernels are deleted; `ChildHandle` is no longer `Clone`; and `riode-toolkit-io` fakes processes through a `Spawner` port instead of shelling out) L1, L4, L5, M3, M4, M8, M9, M10, M11, M12, M15, M16 and half of M13/H10 landed with it; H4 closed 2026-12-10 — the facade enumerates its contract and core's `pipeline`/`event` are crate-private, which named five dead items and a deleted 446-line feature; M14 and L3 are deferred with reasons, and M13 landed 2026-12-12 — `DBusConnection` hands out proxies, match rules and served objects instead of the `zbus` connection, so the six consumer crates can no longer bypass the collectors; H10 landed 2026-12-14 (`e6fc0d89`) — `WgpuContext::init_target` takes `impl SurfaceHandles`, a blanket trait over `raw-window-handle`'s two handle traits, so `riode-platform-wayland` describes its surface without naming the rasterizer and its manifest lost `wgpu = "30"`; `tests/foreign_surface.rs` pins the seam. What is left in this file is two deferrals, M14 and L3, both the owner's call — so it sits with `never-crash.md` and `seams.md`: a record, no open item. H1/H3 stay the amplifier |
| `audit-defensive.md` | defensive gates — the defensive half of the same audit | 2026-12-02 | 0 | 0 | 2 | no open item — priority 3 (2026-12-13: D2's step 1 landed — the clip carried down `hit.rs`, `node.rs` and the whole damage walk is a `ClipSpan` per axis instead of a rect with `±INFINITY` on the uncut axes; `ancestor_clipping` had been ignoring the axes, which it no longer can. D2 stays open on step 2, the `Px` extent, whose last sentinel is `Clip::to_unbounded_rect` for the renderer's scissor); 2026-12-11: D3 closed — the `From<&str>` impls are two policies with reasons (`§5.6` debug-panic for the literal doors `Transition`/`Position`, log-once-and-default for the run-time doors: `impl_str_prop!`'s eight, `ImageFit`, `Size`'s release path), and `Spring`'s and `AspectRatio`'s had no door and are deleted; the reverify ran 2026-12-07: no item had landed outright, D5/D6/D8/D13 lost their landed halves, D9 and D16 were pointing at the wrong symbol, and D1's count went **up** to 142 across the three crates (it has since come down to 127 — see `Px`/`Bound`, 2026-12-11). 2026-12-10: D7 landed — one single-pass header reader, `TryFrom<u8>` for both flag enums, so an unknown `alpha` is corruption instead of a silent `Straight`. D5 landed: one `ApplyTicket` in `riode-toolkit-common` is the token both the mutation and the flight path hold, spending it on settle. D9 landed: the PAM answer is a `Secret` — NUL-free at construction and at frame decode, redacted in `Debug`, so the FFI boundary keeps no sentinel. D10 landed: greetd's message type is a closed enum whose unknown variant is read as *secret*, and no security-relevant field carries a `serde(default)` any more. D8 landed: `Keymap::bind` and `InputController::bind` are fallible, so an unreadable spelling installs nothing instead of leaving an inert binding in release. D17 landed: `riode-input` carries a `Clock` port, the dispatcher holds a deadline rather than an accumulated float, and expiry no longer depends on a frame loop. D3 turned out not to be a sweep: `clamp(280, "fill", 600)` is a documented spelling that *is* the `&str` impl. D12 landed: the arena's three id lists are deleted, `SlotPhase` derives the phase from the node's own runs, and the steps walk live slots instead of a mirror a purge could leave stale — the tallies that remain are checked against the slots in every debug build. D15 landed: an atlas page lookup returns the page or nothing, so a bad range is dropped and logged rather than drawn against page 0. D16 landed: the tab walk sorts on a `Rank` with an enum tier, and the roving cursor restates its membership from the key list it indexes. D11 landed: ortho and source-rect allocations return a `UniformSlot` or a `RingFull`, so a caller cannot conjure offset 0 — the surface's own matrix — when the ring is out. D6 landed: the store's flusher exits on a `stop` flag its `Drop` sets, not on a `strong_count` probe. D13 landed: `subtree_static` is a `StaticProof` enum and the arena owns the presence-run advance, so the `expect("just checked")` re-borrows are gone. D4 landed in part: the socket's transport is one fact now, so `send` reads the same answer a view does; the polkit and PAM halves remain. D14 landed: the swapchain lives in a `Presenting`, the only type that presents, so a headless context cannot be asked for a frame. D4 landed: the socket's writer, the PAM head's child handle and polkit's abort-vs-supersede are each one fact, and the sentinels they needed are gone 2026-12-07: **D2 step 2 is dropped, owner's call** — `ResolvedRect` keeps `f32` width/height; a clamp nobody can observe is not worth 1117 call sites and `.get()` on every read, and a clamp that matters belongs to the engine's frame arithmetic. Recorded in the file's deliberate exceptions with its two consequences (`Clip::to_unbounded_rect` stays the one sentinel; step 1's per-axis `ClipSpan` is unaffected). `audit-defensive.md` now owes no open item. |
| `glass.md` | the four upstream glass ports, shader for shader | 2026-11-29 | 24 | 0 | 0 | open |
| `glass-renderer.md` | the effect execution model (capture → ordered pass chain) | 2026-12-04 | 17 | 0 | 5 | open, parked — off the ladder until a frame-time baseline exists; the wgpu 31 bump on the file is the one row that does not wait on one |
| `architecture.md` | workspace and engine structure — retention, placement, paint ABI | 2026-11-27 | 3 | 0 | 5 | open — priority 4; 2026-12-14: the placement item's clip half landed (`a0dd5936`), leaving only its chunk-boundary half, which is a paint-order call; the reverify ran 2026-12-07: the overlay `[?]` is answered (three producers, all through `OverlayPainter`), `imports` is 38 blocks and covers `layout` and `pipeline` as of 2026-12-12 (their leaves name no `crate::` path; only `shadow`'s three internal-only names are left, deferred because they are absent from the façade), guardrail (a) landed as `riode-lint`, and the SLAP names are all decomposed, leaving the size signal as the open item; 2026-12-12: `ContentId` is deferred — every address-keyed cache now retains or bounds its payload, so the type waits for the worker pool; the same day `Engine` became `runtime/engine/` with session, presentation, input, roots, frame, reload and probe parts, which also burned the folder's `file-length` and `module-import` baseline rows; later that day a measurement pass re-ranked the ⚡ set on numbers: an idle frame spends 176 µs of a 882 µs frame re-lowering content that did not change, which makes chunk retention the first item, and the two that looked dismissible at 0.6% of the 16.6 ms cap were re-weighed against the frame they actually run in; 2026-12-07: the damage primitive left `foundation` — `DamageRegion` and `ScrollShift` now live in `render/hint.rs`, so the repaint unit is where the repaint policy is, and the move also cleared the file's `file-length` baseline row; the same day the SLAP size signal landed as the `long-body` practice — every body is measured from its signature to its closing brace, warned at 80 code lines, escaped per site with `riode-lint: allow(long-body): <reason>`, which reports 91 sites today  2026-12-07: **closing core's module tree is dropped, owner's call** — 33 modules and 285 importing files for a boundary nothing outside the workspace consumes; `event` and `pipeline` are already crate-private and the `imports` sweep covers `layout` and `pipeline`, so the tree stays open and `riode-lint`'s import rules do the guarding. Recorded in the file as a decision, with the "decisions that bind" bullet that used to gate `imports` on it rewritten to match.  2026-12-07: **the GPU ledger is a value** — `PROCESS_GPU_BYTES`/`PROCESS_TEXTURES`/`PROCESS_BUFFERS` are gone; `GpuMeter` is created by the context, held by the renderer, and cloned into every owner that allocates (image cache, glyph atlas pages, layer pool, staging buffers, the text-shadow stage), with `GpuAllocation` holding the meter it books into so `Drop` releases into the same one. Two renderers now report independent totals and `gpu_memory.rs` proves it. What stays process-global is deliberate and recorded: `INSTANCE_LOCK` (the Vulkan loader is not thread-safe during ICD scanning) and the two opt-in switches (`STEM_DARKENING`, `encode_census::ENABLED`), which belong to the `RenderOptions` dial family rather than to a total.  2026-12-07: **overlay chunks are tagged** — `overlay_base` is gone; a chunk now carries `ChunkTag::{Tree, Overlay(producer)}`, `Scene::begin_overlays`/`end_overlays` bracket each frame's overlay pass, and the drop is by tag rather than by an index the compile pass invalidates. Damage: a recorded overlay banks the rect it now covers and the one it left, an unchanged one banks nothing (so a HUD that says the same thing still lets the window settle), and a producer that stops drawing banks its box. The chunk cache key carries the producer, so one overlay can never replay as another's. Pinned by five `Scene` tests and one `chunk_key` test.  2026-12-07: **guardrail (c) landed as a rule** — `backend-vocabulary` (`riode-lint/src/neutrals.rs`) reads `neutral_roots` from the policy file and reports a code line in `foundation`/`scene`/`layout` that names `wgpu`, `swapchain`, `bind_group`, `pipeline_layout` or `shader`; comments are not code, and `uniform`/`binding`/`device`/`dpr` are deliberately absent because each has an honest second life. It reports nothing today. The item goes to `[!]`: (a) and (c) are rules, (d) is moot with the open module tree, and (b) — a public-API snapshot — waits on a tool this workspace does not vendor.  2026-12-14: **the stacking walk was measured and it is linear at ~500–600 ns per node** (100 nodes 52.6 µs, 10k nodes 5.99 ms, probe deleted afterwards) — the item's "one number first" is answered, and the fix is now named as a partition/place split gated on a tree revision, with the invariant that makes it sound stated.  2026-12-14: **the per-frame tile index is gone from the steady state** — measuring the chunk-placement item found that an idle frame spent ~100 µs of its 133 µs `scene_build` rebuilding a tile→chunk map for 25 chunks to select 2 of them. The index is now retained (`renderer/scene_build/selection.rs`, rebuilt only when the ordered chunk bounds, viewport or scale change) and bucketed in a dense grid over the viewport instead of a hash map keyed by tile (`scene/chunk_index.rs`); idle `scene_build` 133.1 → 37.8 µs and flat in chunk count, the hover arm 182 → 145–170 µs. The chunk-placement item keeps the two misses that remain, ~25 µs. The same measurement showed `encoder finish` + `queue.submit` at 460 µs of that 700 µs frame, which a scratch probe explained rather than promoted: one empty render pass costs 170 µs to finish and submit in the debug profile, so that share is wgpu's debug build and the software rasterizer, not the engine — recorded as a measurement rule instead of a new item, and our own idle CPU is now ~95 µs. Two local wins landed with the measurement — an unchanged uniform ring is no longer rewritten (uniform flush 65 → 28 µs on idle, unchanged on the hover arm after the span diff proved to be the wrong shape there) and the four rings now share one diffing writer with the vertex buffers.  2026-12-14: chunk placement was re-measured headlessly and the item's shape changed — on a frame where nothing changed, the two misses are the full-screen root chunk (the moving marker lives in it) and one damage-selected card; see the item.  2026-12-14: **the shader half of the paint ABI landed** — `Pass::wgsl` is out of core. A pass reports a `StageId` (a name) and, for a primitive that ships its own source, `own_body()`; `riode_primitives::stage_source` is the one table from name to WGSL and `riode_primitives::body_of(pass)` is the one door the composer and the engine's material hash read, so a body reaches a pipeline by one route instead of three. `wgsl` then joined `backend-vocabulary`'s word list, which is exactly what that rule was waiting on. What was still open then was the uniform layout, and it landed the same day: `uniform_size` and `write_uniforms` are gone from `Pass`, which now reports `param_lanes()` and fills `params(geo, lanes)` — a pass hands core numbers, and the paint crate packs the bytes. The count and the slice are one fact, so no pass can declare one size and write another, and a lane write has no way to overrun a buffer. The whole item's gate now passes: `grep -rn "wgsl\|uniform_size\|write_uniforms" crates/core/riode-core/src` returns nothing, core's paint ABI is a stage name, an optional own body, and a lane count. 2026-12-14: **the retained stacking tree landed** — the walk split into `Partition::resolve` (which nodes open a chunk, their z, their parent, in paint order: a function of shape and of the style fields behind the decision) and `Partition::place` (origins, bounds and inherited clips from this frame's rects and transforms). Place replays a per-root chain of plain ancestors, so it is O(roots × chain) and not O(nodes); measured 7.4/78.7/978 µs against the walk's 52/520/6 560 µs at 100/1 000/10 000 rows, ~6.7×. The cache is keyed on a signature of exactly what the decision reads rather than on a tree revision, and the reason is recorded: `arena.get_mut` hands out style that can be written without marking anything, so a missed bump would be a wrong paint order instead of a slow frame — a signature cannot be missed, only paid for, and the ~98 ns per node that is left is that hash against the walk's 500–600. `build_stacking_tree` stays as the reference implementation, held to the new pass by 32 seeded random trees in `partition_tests`. The literal gate (a 10k-node tree as cheap as a 100-node one) is not met by this — the signature is still linear — so what is left of it is the epoch that would replace the hash, and that is now the price of the invariant, not of the walk. 2026-12-14: **the chunk-placement item is down to one deferred row** — its clip half landed (`a0dd5936`) and its chunk-boundary half was measured with the split mirrored faithfully in the harness (`RIODE_BENCH_MARKER_CHUNK=1`): misses 1.00 → 0.00, hits 3.00 → 6.00, `scene_build` unchanged within noise, because the root chunk it would stop re-lowering is two quads. It is now a `[!]` row with its re-open condition (a chunk whose command count is large) and its paint-order cost written down. The first read of that mirror was a regression, and it was the harness: it minted a fresh paint chain per frame, which `hash_commands` names by allocation address, so a rebuilt-equal chunk can never hit. That address identity also had the other half of the bug — an entry could outlive the allocation its key named and replay its verts over an unrelated paint once the address was recycled — so a cache entry now holds the stream it keyed on (`CachedChunk::retained`), pinned by `cache::tests::an_entry_keeps_the_stream_its_key_names_alive`. **Closed.** |
| `architecture-text.md` | the glyph pipeline — atlas, bearing, shaping handoff | 2026-11-27 | 9 | 0 | 1 | open — priority 7; the reverify ran 2026-12-07: five phases turned out half-landed (key/phase/scale identity, the shadow effect, batched uploads, fallback identity, ink-outset), none fully, and Phase 0's baseline is still what everything after it waits on. 2026-12-14: **ink bounds left the file** — a leaf now says how far past its box it paints (`Primitive::ink_reach`, default nothing) and `compute_paint_bounds` folds that into the node's bounds, so a shadowed run grows its chunk's cull rect and its damage rect instead of being painted and never repaired. The text leaf answers with `GlyphShadow::outset()`. Strokes and mask filters keep the same door open: they implement one method when Phase 6 decides they exist 2026-12-14: **Phase 0 landed — the glyph baseline exists** (`docs/glyph-baseline.md`, `tests/glyph_baseline.rs`, counters at `RendererCounters::glyph`). Three arms (labels 13 px, display 48 px, churning subpixel phases) say what the phases were guessing at: a replayed chunk consults neither the bitmap cache nor the atlas while 2 880 glyph vertices replay, so emitted-glyph work is a re-lower cost and only there; large type is 7.7× the bitmap per glyph and a third of the frame; nothing evicted and no repack reached at ordinary volume, so Phase 3 waits for a large *changing* set rather than for code. Two instrumentation gaps are written down with it: The first of the two instrumentation gaps it found was closed in the same pass: the glyph raster marker now brackets only pixel production, so a full labels frame reads 3.5 ms of raster rather than 60 ms of per-glyph entry. No counter yet names "frames that missed chunk replay". The file is down to 10 open and no longer waits on a baseline. 2026-12-14: **Phase 2 deferred on the baseline that was supposed to decide it** — the gate asked for "material emitted-glyph work on frames that miss chunk replay", which the baseline answered yes to, but not for the work Phase 2 would remove: 480 bitmap lookups cost nothing measurable while 32 rasterizations cost 3.5 ms, so the bearing metadata buys a lookup, 2.9-7.2 KB of bitmap memory and one atlas probe, against metadata that must survive every repack. Re-open condition written down (bitmap evictions > 0, or a memory-bound glyph workload). What the file still owes is Phase 1 (selection policy) and Phases 3/4, and the number that matters to them is the 17x per-glyph raster cost of large type. Also 2026-12-14: **Phase 5’s matrix is measured** (`tests/glyph_transforms.rs`, `docs/glyph-baseline.md`) — with integer pens a 2x and a 0.5x placement rasterize nothing and reuse the identity bitmaps, so a scaled run draws a stretched device-scale raster; what a transform does re-raster is the subpixel phase (a half-pixel translation re-rasterizes all fifteen cells). The item is now a four-question policy review rather than an investigation. |
| `dsl.md` | the view macro, prop grammar and inventory | 2026-11-23 | 6 | 0 | 1 | open — priority 8; the reverify ran 2026-12-07: the property table already moved to the shared crate (108 rows) and only the routing is left, `prop_value.rs` still exists where the item says, and the reduced-motion item was describing a flag that has since moved. 2026-12-14: **the retired paint-slot names are refused, not ignored** — `material`, `overlay` and `effect` were matched as stage arrays and closures in the macro's lowerer with no schema row behind them, so the branch was unreachable and the spelling looked supported; it is gone, and `lower` refuses the three with a message naming `fill=` (verified by hand — the message is the compiler's, and a UI harness to assert an error text is not vendored). `the_retired_paint_slot_names_are_not_props` pins the other half: a table row for one of them would re-open what the refusal closes. **`fixed` now escapes its ancestors' clips for painting, reach and damage** — one predicate (`LayoutNode::escapes_ancestor_clips`, `Position::is_fixed`) read by the retained partition, the recursive reference walk, the hit walk and the damage plan, so a toast anchored to the window is painted where it lands, clickable there, and repaired there. `06Anchors.mdx` already promised the exemption; the code is what caught up. Also 2026-12-14: the
**inventory routing is one question with a shape answer** (`group_grammar`/`text_grammar` →
`Grammar::{Group, Sized, Text}`, the size vocabulary moved beside it, `macros/src/schema/sizes.rs`
gone) and **an axis can be pinned without a pointer** — `Engine::pin_axis` through the router's own
`write_axis_bit`, behind a new `devtools` feature that `riode-devtools` enables, gated by
`riode-devtools/tests/pin_axis.rs` on the compiled scene. The pin's in-tree caller today is that
test: the inspector reads axes and does not yet draw a variant switcher, so the door is the editor's
half of the contract, not a live feature. Third, the **inspector prints each box's applied props**,
`(10, fill*) (10, shadow*) (20, …)` on a second line under the hover badge, with `*` on every entry
whose `ORDER` is shared — the list is retained by a `devtools`-gated `GroupDef`/`NodeStyle` field
whose 21 literals carry it as a `#[cfg]`-annotated line, and `group/applied_props.rs` applies the
same `(ORDER, NAME)` sort the paint does |
| `dsl-deferred.md` | parked DSL surface, each with its reason | 2026-11-23 | 0 | 0 | 20 | deferred — the external `.rio` theme-file item was removed to be re-thought whole, not parked; the last `[?]` closed 2026-12-11 — `exposed_condition_probe.rs` shows an `if @hot` arm on a `<g>` appearing and withdrawing as its signal flips, with no rebuild |
| `dsl-control-flow.md` | Rust-style control flow (`if`/`match`/`for` as expressions) | 2026-11-23 | 15 | 0 | 0 | open |
| `grammars.md` | one grammar, one parser, callable from `view!` and from Rust | 2026-12-05 | 0 | 0 | 0 | closed — every attribute grammar is build-time and lives in `riode-grammar` with its `FromStr`/`parse` twin, all seven divergences are closed, the spelling audit is closed, every `grammar::` re-export carries its six-section doc under a probe, and `riode_grammar!` lets a prop outside the framework own a keyword table. Left the framework by design: a *shaped* third-party grammar is `dsl.md`'s `riode-macro-grammar` |
| `signatures.md` | what a call site may look like — arity, flags, chains | 2026-12-05 | 0 | 0 | 2 | deferred — the redesign landed (the value the arguments belong to is the value the function takes: `Segment` for a timeline entry, `Release` for a scroll release); the baseline is 115 wide signatures, and the two left need an owner's call |
| `toolkit.md` | `crates/toolkit/` — the platform and service crates | 2026-12-01 | 3 | 0 | 14 | open — the three open items are the ones where the crate's own truth is at stake; the fourteen deferrals are conditional deferrals (*2026-12-12*: no crate or app in the tree depends on these yet) and **lapse on the first dependent**, not on a review |
| `toolkit-system.md` | desktop/system integration — tray, notifications, polkit, store | 2026-12-02 | 2 | 0 | 10 | open, mostly deferred — priority 9; 2026-12-13: the two input bugs closed — `PointerEvent::is_dragging` is `is_drag_phase` (the name answers the phase, the tracker answers the button) and `on_pointer_leave` now carries the last position *inside* the box instead of the destination, so "which edge did I exit by" is answerable on a diagonal; the reverify ran 2026-12-07: the five open items all stand, two `[!]` rows lost most of their content to core (focus/drag/shortcuts/a11y, and images/fonts/an inspector), and the clipboard row was claiming the engine cannot read the clipboard, which it now does |
| `animation.md` | the motion API — springs, transitions, the declared phases, presence | 2026-12-03 | 12 | 0 | 1 | open |
| `gestures.md` | the named gesture — pinch, swipe, cancel, the press-and-hold family | 2026-12-07 | 0 | 0 | 1 | closed — every gesture landed; three/four-finger is the compositor's |
| `animation-engine.md` | the animation execution model — tracks, sampling, scheduling | 2026-12-03 | 5 | 0 | 1 | open |
| `documentation.md` | the end-user documentation site, and the queue features feed page work into | 2026-12-03 | 9 | 0 | 0 | open — priority 6; three pages that do not exist yet, the generated prop reference, the grammar-door sweep, the kit page and the picture loader's page. The auth/xdg signature drift and `libs/net.mdx`'s parsed URL types are written |
| `scroll.md` | the viewport: publication, windowing, the components that leave | 2026-12-04 | 1 | 0 | 2 | open — priority 5; Stage 4's deletions landed and only `Tiles` is left open (`Sheet` is deferred). 2026-12-10 answered the `window.update` trace (none, by decision) and re-cut the body-read item around the lifetime it actually is; 2026-12-07: `Sheet` is deferred (owner's call) — a demo component, not a seam, and `Tiles` already exercises the two-axis `ScrollWindow` path; it reopens when an app needs one. 2026-12-14: **the drain-time window closed as not reproducible** — the item claimed a window could only be built where a component body runs, because `ScrollWindow::new` reads `current_scope()`; it does, and the reconciler installs exactly that scope around deferred segments (`Cx::new(runtime).enter(|| flatten_segments(..))` in `dsl/group_def.rs`), so a segment closure has one. `scroll/window/scope_tests.rs::a_window_built_inside_a_segment_closure_reports_the_body_range` pins it, and no `in_scope(cx, spec)` door was added: a head that finds its runtime by asking the thread needed nothing new, and a public `_in` twin with no caller is the shape this file exists to refuse. The same day: **the extent wire stops being silent** — `units::wire_eaten` holds a viewport's measurement to the extent a window claims for it (`max + viewport` is the height it actually measured, so a claim above it never arrived), and the window emits one `scroll.extent` trace line naming both heights the first time they disagree. The rule is tested; the line is exercised by hand, since `frame_trace` writes to stderr |
| `odds.md` | the oddities audit's negative findings at 3/5 and above | 2026-12-12 | 0 | 2 | 0 | blocked — worked ahead of the ladder (owner's call, 2026-12-12); the audit's score is the order, 5/5 bands first, and each `Where` is where the claim was located by grep, so an item's first act is to confirm it still holds 2026-12-14: **the 4/5 surface item landed as ownership** — `ForeignSurface` now holds a clone of both wayland proxies instead of erasing the caller's borrow into raw pointers, so the addresses it hands the engine cannot be freed under it, and the pointer-level `unsafe fn foreign_surface` is gone. It joins the 5/5 poll item in `[?]`: the crate has not compiled since 2026-12-10 and now reports eight errors against the current `riode-shared`, so nothing in it can be verified until that build is healed (`seams.md`'s excluded-platform item). Both `[?]` rows are cleared by that one build, not by more code. |
| `odds-deferred.md` | the same audit, below the triage line | 2026-12-12 | 0 | 0 | 27 | cost without a demonstrated defect — every entry scores under 3/5 and each carries the condition that would reopen it; two classes are folded rather than repeated (the platform support-claim group, and the PAM leak already in `odds.md`) |
| `never-crash.md` | the panic policy — what may panic and what must not | 2026-12-05 | 0 | 0 | 0 | **policy record, nothing open** — kept off the ladder because `riode-project-lint.ron`'s `panic-site` rule and the tool `Cargo.toml` names cite it; its two integrity items closed 2026-12-11 (the boundaries decide the aftermath and print nothing, the error box is named as opt-in) and the build/test surface landed as `runtime/incident/report.rs` |
| `seams.md` | the child-value boundary, doc pins, verification debt | 2026-12-05 | 0 | 0 | 3 | deferred — priority 2, no open item; 2026-12-11: the excluded-platform item is deferred *with* its finding (a published backend drifting against a seam nothing in-tree builds; re-pointing it is an unverifiable rewrite, so it waits for a host that runs it); 2026-12-11: the `docs/` `[?]` is answered — 32 of the 37 `<text` occurrences are `docs/research/*` proposals (records, they stay) and the five in `docs/riode-lint.md` describe today's `text-child-shorthand` rule correctly; 2026-12-10: the child bound's mechanism is pinned by a `compile_fail,E0277` doc test; 2026-12-12: the `{expr}` root and the message-text items were closed on counted evidence (14 of the 17 `<text>` wrappers under `sections/` state a typography a root run cannot inherit; observing a rendered message needs a UI harness the workspace does not vendor), so the file now owes one open item (the pages that are compile-pinned) and two deferrals (the template read; the excluded platform crates, whose cost is `riode-platform-wayland` no longer compiling against `riode-shared`). The verification debt closed the same day: every crate in the `view!` chain, every `riode-toolkit-*` crate and `riode-engine-wgpu`'s whole suite re-ran green. What is left is new: the excluded platform and shim crates are gated by nothing, and `riode-platform-wayland` has drifted to the point of not compiling against `riode-shared`; 2026-12-13: the compile-pin item was deferred on the owner's call after the harness was measured — 191 fences, 27 compiling, 162 not, so the gate would be a documentation rewrite to prove a snippet compiles when pasted. `seams.md` now owes no open item |

Totals: **106 open, 2 unverified, 97 deferred**. Twenty-one features; eleven closed.

The three numbers are the column sums, counted from the files rather than carried forward by hand;
the drift that had accumulated (a `documentation.md` row one short, a `seams.md` deferral double
counted, `Totals` thirteen high) is why `Totals` is now derived. Re-counted 2026-12-14 and two rows
were adrift again: `documentation.md` said 8 open and the file holds 9, and `odds.md` counted its one
`[?]` as a deferral. Re-counted again the same day after H10 landed: 113 open, from 113 `- [ ]` lines
across the feature files (the count in this file's own tag legend is not one). Then 112 after the
`dsl.md` routing item closed (`aa893cd3`), 111 after the dev-only axis pin (`25ad1179`), 110 after the inspector's prop list
(`0e9be299`), and 109 after the chunk-boundary split became a measured deferral.

## Reading these numbers

- An open count is not a priority. `glass.md` has the most open items and is *not on the priority
  list at all*, because a port can wait and a leak cannot.
- There is no `[~]`. Landed work is asserted or written down before its item leaves the file; the
  documentation page states what a test pins and what a person should look at.
- `[?]` means a completion claim in the source could not be confirmed against the tree. Treat those
  items as open until someone reads the code.
- `[!]` is deferred with its reason at the item. A deferral without a reason is a bug in the file.

## Keeping it true

A change to a feature file updates its row here in the same edit: the counts, and `Status` when the
feature's state changes. A feature that reaches zero open items is deleted from both this table and
the folder — landed work is `documentation/`'s. The convention is written down in
`.agents/roadmap-process.md`.
