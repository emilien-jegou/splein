# missing-features.md — what riode does not do

An inventory of capabilities riode **does not have**, read against the tree (not against the docs) on
2026-12-20. It exists because `questions.md` records 150 questions a React developer could not get an
answer to, and a third of those are answered "not supported" while the rest are only undocumented.

Five labels, and the distinction between them is the point — "we do not have it" and "you have to
supply the file" are different problems with different fixes:

| Label | Means |
|---|---|
| **absent** | no code path exists; a reader who wants it is asking for new engine work |
| **asset** | the mechanism exists, but nothing ships with it, so it does not work until you supply a file |
| **partial** | works, within a stated boundary that a real app will meet |
| **undocumented** | works today and no page says so (see §10) — a docs gap, not a feature gap |
| **platform** | absent on one backend and present on another; the label names which |

This file is not the roadmap. `roadmap/` owns planned work and `roadmap/dsl-deferred.md` is the
authority for *parked DSL surface* — read it first for anything spelling-shaped, and note it is
already stale on baseline alignment, which landed. Where the two disagree, the tree wins and this file
says what the tree does.

### Priority

A priority is "how soon does a real app die without it", not effort. The **—** rows mean the
opposite of the rest: those features exist, and the row is here only to correct a stale claim.

| Priority | Means |
| :-: | :--- |
| **Critical** | an app in riode's own target set cannot ship without it, and there is no workaround that is not a subsystem of its own |
| **High** | a mainstream app meets it in its first weeks; a workaround exists but costs real work |
| **Medium** | one class of app meets it, or the workaround is cheap |
| **Low** | polish, a correctness nicety, or genuinely out of scope for a UI framework |
| **—** | present today; listed to correct a stale claim, not to plan |

### The critical rows

1. ~~**Colour glyphs**~~ — landed 2026-12-13. What remains is the *shaping* half, not the drawing
   one: a run has one family, so emoji mixed into prose need a split run.
2. ~~**A second window**~~ — landed 2026-12-21: a declared window a view opens, its own runtime,
   lazily built. The third kind of surface, **a popup that extends past the native window**, landed
   2026-12-22 on the Wayland host (and not as `xdg_popup` — see the High rows; a layer surface cannot
   parent one). What it still cannot do is take the keyboard.
3. ~~**One surface per monitor**~~ — landed: the layer-shell host keeps one session per output, keyed
   by the `wl_surface` every event names, and opens or drops one as monitors come and go (§2 and §8
   are the same fact). What it does not do is cheap: one device per surface, and `OutputPolicy` says
   every output or the first, with no way yet to name one.
4. ~~**Files, HTML and drag and drop between applications**~~ — landed, including both drag
   directions: `ClipboardPayload::Files` crosses the clipboard, `use_file_drop()` reports a drag in,
   and `use_drag_out()` carries one out through the layer-shell host's `wl_data_device.start_drag`.
   What is left is only **arbitrary MIME** on the clipboard (`application/x-…`), which needs our own
   `wl_data_offer` path rather than a library's.
5. ~~**A component inventory**~~ — landed: `components-inventory.json` renders every shipped
   component's `MANIFEST`, `80ComponentReference.mdx` lists all five with every argument, and three
   gates keep the file, the source and the page in step (which found two real gaps: `Input_attr` and
   the field props types were missing from the prelude).

Five rows left this list on 2026-12-13 and two more left it since: colour glyphs landed and draw, one
surface per monitor landed with the Wayland host's session rework, the release story became
`documentation/…/78Shipping.mdx` (a measured size and a CI bundle job still owe), the clipboard gained
pictures, files and an incoming drag, the DSL inventory landed, and the component inventory landed with
it. What is left of those two sits below at **High**, with its remaining halves named: markup, a drag
out, and emoji mixed into prose.

**Re-set 2026-12-21 on the owner's read.** `Nested scroll handoff` promoted to High, with the rule it
must adopt: the viewport that takes a gesture claims it for the whole gesture and calls prevent-default.
`Animated images` and `SVG from a runtime string or bytes` promoted to High — both are things an app
discovers it needs the first week it shows a preview or an API-delivered icon. `em`/`rem` became a
different feature entirely and promoted with it: a per-property `pt`/`px` unit, with the snapping that
makes `1px` mean one pixel (`roadmap/units.md` is the investigation). `An asset/resource pipeline` was left at
Medium then and is unambiguous either way: the network half belongs to a component, never to `<image>`.
`Code editor / syntax highlighting` demoted to Low — an app that needs one brings its own, and
`TextSpan` already colours whatever an app tokenizes.

**Re-set 2026-12-22 on the owner's read: four rows promoted to High.** `An asset/resource
pipeline` (the split is decided — a component owns URLs and eviction, `<image>` stays bytes), a
`stroke vocabulary` on a box (a dashed or single-edge rule is the one shape the vector work left
unreachable from a `<g>`), `percentage padding and gap`, and a `click simulation` harness (a test that
cannot click is why the DSL's own probes hand-drive event sequences). None of the four is new work
discovered late; each is a gap a real app meets in its first weeks, which is the whole test for High.

**Re-set again the same day, on a second read of the whole file.** Three moves. **`<video>` promoted
from Low to High** — it was filed as "no decoder dependency", which is the smallest of its four gaps and
the only one that is somebody else's code; the other three are ours (`roadmap/video.md`). **RTL and
vertical writing deleted** — no support is planned, and the row was the largest single commitment in the
file priced as if it were a prop; it is in §11 with what would reopen it. **Both popup rows scoped to
Wayland** and labelled as such: `winit` has no popup path, the platform crate owns the surface, and a
"present on neither backend, planned on both" row reads as twice the work it is.

**And a third read the same day, on two more owner decisions.** **Rich text left the High band for
Medium**, re-scoped: it is a *toolkit* to build on the primitives, not a framework feature, and the
framework's half — every cursor tool — is already public (`roadmap/rich-text.md` lists them with their
file). **The data grid stopped being a gap at all** and became a `—` row: a table is one `<row>` that
owns its tracks, so there is no component and none is planned; the concept is documented instead, and the
page is queued in `roadmap/documentation.md`. What survived from it is the one prop shape it needed —
**a partition the view can rewrite** (`cols={signal}`), filed at Medium under Layout because a split pane
meets it too.

### Rows that need a human first

Theming and design-token import both say **needs a human design**: the token set, the variant axes and
the handover format are decisions a designer makes. Everything else in this file is code, a decision
with two answers, or a measurement.

---

## 1. Text and scripts

The two questions that come up first, answered precisely.

| Priority | Missing | Label | Mechanism today |
| :-: |---|---|---|
| — | **Colour glyphs (emoji)** | **present** | Landed 2026-12-13: a colour bitmap is cached with its `Ink`, filed into an `Rgba8UnormSrgb` atlas page, and drawn by `fs_colour` on its own pipeline (`tests/glyph_colour.rs` paints a frame and finds chromatic pixels). As of the platform-font work, `"a😀b"` draws: the shaper selects per cluster and chains the `emoji` generic after the run's families, so the machine's own colour face answers. The vendored face (`riode::text::EMOJI_FONT`, 10 MB) is the fallback for a machine with none — registered bytes join no generic list, so those are reachable by `font-family` only |
| — | **Chinese, Japanese, Korean, Arabic, Hebrew, Indic** | **present** | The platform's font set is loaded at bootstrap (`App::config()` → `text::use_system_fonts()`), and Parley picks a per-script fallback out of it, so han/arabic/hebrew/devanagari draw on any machine that has a face for them. Nothing is *bundled*: a container image with no fonts still shapes `.notdef` (a visible box). `text/script_coverage_tests.rs` pins both halves — the embedded face's coverage, and that every script reaches a face the platform reports |
| — | **Font fallback chains** (`font-family="Inter, Noto Sans"`) | **present** | A request lowers to a CSS `font-family` list: a named face is followed by `sans-serif`, a generic keyword is handed over unresolved so the platform's whole chain applies, and a run with no family asks for `system-ui, sans-serif`. Parsed by Parley's own CSS-list parser (`text/family.rs`) |
| — | **Using an installed system font by name** | **present** | `Collection` carries the platform's fonts (fontconfig / DirectWrite / CoreText through fontique), so `font-family="DejaVu Sans"` and `font-family="mono"` reach installed faces. Deliberately opt-in at the library seam — `TextContext::new()` stays hermetic for tests, `App::config()` enables it — see `roadmap/architecture-text.md` |
| **Medium** | **Rich text** — an element inside a paragraph, or a paragraph the app lays out itself | **partial** — and the framework half is done | Re-scoped 2026-12-21 on the owner's word: **rich text is a toolkit built on the primitives, not a framework feature.** The framework's job is the cursor tools, and they are already public: shape a range (`TextContext::shape`), read per-line and per-glyph geometry (`TextLayout::run`, every field of `GlyphRun`/`GlyphLine`/`GlyphPoint` public and `Clone`), draw a run *and a modified one* (`PaintContext::draw_glyphs`, `scene/context.rs:99`), point→byte and byte→line (`caret_at_point`, `caret_line_col`), caret geometry, grapheme and word motion, selection bands, blink policy, IME (`Composition`), clipboard including markup, and a leaf that owns its paint (`#[derive(LeafElement)]`, proven out-of-crate). What is *not* there is the crate: a document, a line breaker, inline items — a toolkit's, filed as `roadmap/rich-text.md` p1. The one framework blocker is a container that arranges children by a rule (`roadmap/own-elements.md` p1), and it is the leaf/container distinction, not a paragraph one. A span's `background` landed 2026-12-21, and a link has been expressible since the interactive-span work |
| **Low** | **Code editor / syntax highlighting** | **absent** | editable runs are plain text — no tokenizer, no per-token colour, no line gutter. Downgraded 2026-12-21: an app that needs one embeds an editor surface of its own, and `TextSpan` already colours any range an app tokenizes itself |
| **Low** | **Subpixel (LCD) text** | **absent** | always grayscale coverage |
| **Low** | **Justified text** | **absent** | `roadmap/justify.md`; `TextAlign::Justify` currently only redistributes slack |
| **Low** | **`text-transform`** (`uppercase`, `capitalize`) | **absent** | `roadmap/dsl-deferred.md`; shaping applies `features`/`italic`, not case mapping |
| **Low** | **A word or line index the app can read** | **partial** | text is measured during layout; `TextContext::shape_config` is public, so measuring is possible, but there is no line-level API to ask "where did line 3 break" after layout |

## 2. Windows and desktop surface

The largest cluster. Two backends exist and they are **not** equal, so the label matters.

| Priority | Missing | Label | Mechanism today |
| :-: |---|---|---|
| — | **A second window** | **present** | Landed 2026-12-21: `App::config().window(key, WindowOptions, root)` declares a window and `use_window().show(key)` / `.hide(key)` / `.is_open(key)` / `.open()` asks for one (`app/window.rs`). The loop holds a `WindowSlot` per window (`runner/slot.rs`: surface, engine, backend, pointer bridge, drag, cursor, IME, clipboard mirror, pacing) and routes every event by the surface it names (`runner/windows.rs`); the boot that turns a declaration into a surface is one function, used by the main window and by every later `show` (`runner/boot.rs`). Each window owns its runtime, windows open lazily (winit hands the window target inside the loop and nowhere else), closing drops the slot so a reopen starts fresh, and an undeclared key is reported instead of silently ignored. Five probes in `app/window_tests.rs`; the page is `82Windows.mdx`. **A popup** is still absent — row below |
| **High** | **A popup past the native window** | **present** — Wayland only | Landed 2026-12-22, and **not** as `xdg_popup`: that was the row's premise and it is impossible here. `xdg_popup` must be parented to an `xdg_surface`, and a layer surface is not one — so a bar or a dock cannot parent a popup at all. A popup is another **layer surface** on the overlay layer: a separate surface, so it extends past its parent's edges exactly as far as an `xdg_popup` would, positioned by anchors and margins (`place.rs`, 6 probes) instead of a positioner. The parent's origin on its output is derived, not guessed: a fullscreen surface is pinned to all four edges so its origin is the output's, and a bottom-anchored one is at the output's height minus its own. Winit still answers `None` and the DSL falls back to an in-window box. **Still absent**: the keyboard — no `wl_keyboard`, and a surface is created with `KeyboardInteractivity::None` — so a menu cannot be driven with arrows or Escape, and a click on *another application* is invisible to a layer surface, which is told nothing about clients it does not own (`roadmap/platforms.md`, its own row) |
| **—** | **One surface per monitor** | **present** (Wayland; listed to correct the record) | `riode-platform-wayland` keeps one `SurfaceSession` per output in a map keyed by `wl_surface.id()`, opens one for every output `OutputPolicy` asks for (`EveryOutput`, `FirstOutput`), drops it on `output_destroyed`, and sends the buffer scale the output reports. The winit backend follows the compositor on its own |
| **High** | **Menus, tooltips or dropdowns that extend past the native window** | **present** — Wayland only | the same mechanism as the row above, and the reason it was High: portals escape the *scene* clip, not the surface, so every menu and tooltip in a real app was drawn inside a box it did not fit in. `<popup>` lowers to a surface of its own when the host says it can make one (`Host::popup_surfaces`, `Host::open_popup`), and the Wayland layer-shell host now answers yes — one surface per menu, grab or no grab, on the compositor's overlay layer. A host that cannot (winit) still gets the in-window box: `fixed` at the anchor, overlay layer, taking clicks, with the compositor's grab written as a box so `dismiss=` fires on a press outside without the page underneath also acting. What a menu still cannot do on Wayland is take the keyboard — see the row above — so it is reachable by pointer only |
| **Medium** | **Window minimum size, window icon, decorations, custom title bar** | **present** | landed 2026-12-22: `App::config().min_size(w, h)`, `.decorations(false)` and `.window_icon(WindowIcon::new(w, h, rgba))` reach `WindowOptions`, and the winit host applies all three as creation-time attributes. A custom title bar is `decorations(false)` plus a bar the app paints; a popup *past* the window is the separate `xdg_popup` row |
| — | **Native file pickers and dialogs** | **present** (open, save and folders) | Landed 2026-12-21 in `riode-toolkit-xdg`: `use_file_picker()` shows the desktop's own dialog through `org.freedesktop.portal.FileChooser` (`picker.rs` for the head and its three states, `picker_request.rs` for the DBus conversation, `uri.rs` turning `file://` answers into paths). `PickerOptions` covers multiple, folders, `accept_label`, a proposed save name and the type dropdown; `Picked` distinguishes *chosen*, *dismissed* and *refused*, because an app has to offer a fallback only in the last case. The subscription to `Request.Response` is opened **before** the call, so a desktop that answers without showing a dialog cannot leave the picker waiting forever, and only the returned handle's answer is accepted. Nine probes; the page is `libs/xdg.mdx` |
| **Low** | **Programmatic screenshot of a running app** | **absent** | off-screen render plus pixel readback exists for tests; nothing captures a live window |
| **Low** | **Export to PNG / SVG / PDF, printing** | **absent** | no export path of any kind |
| **—** | **Layer-shell panels and docks** | **present** (not missing, listed to correct the record) | `riode-platform-wayland` binds `wlr-layer-shell` (`LayerShellHandler`, overlay and bottom surfaces) |
| **—** | **Click-through windows** | **present** (Wayland only) | `surface.rs` sets an empty `wl_input_region`; `session.rs::sync_input_region` narrows it per frame |
| — | **Reserving screen space (a real dock)** | **present** | `SurfacePolicy::BottomFixed { reserve: ExclusiveZone }` (`platform-wayland/src/runner.rs`): `None` floats — the overlay's old behaviour and the default — `SelfSize` reserves the surface's own height so a maximised window stops at the dock's edge, `Pixels(n)` reserves a visible strip shorter than the box. `surface.rs` hands it to `layer.set_exclusive_zone`, a stated `0` and an unrepresentable number both collapse to the protocol's `-1` rather than to a degenerate zone, and a `Fullscreen` policy has no zone because a surface pinned to four edges leaves nothing to shrink towards. Four probes in `runner.rs`; the page is `81LayerShell.mdx` |

## 3. Input

| Priority | Missing | Label | Mechanism today |
| :-: |---|---|---|
| — | **Drag and drop between applications** | **present** (incoming everywhere, outgoing on the Wayland layer shell) | Landed 2026-12-21. *In*: `use_file_drop()` publishes a `Signal<FileDrop>` from `HoveredFile`/`DroppedFile`. *Out*: `use_drag_out()` queues `.files(paths)` or `.text(str)`, and the layer-shell host starts `wl_data_device.start_drag` at the serial of the press that asked for it, then writes whatever MIME type the receiver requests into the pipe it hands over — files as RFC 2483 `text/uri-list` (plus the GNOME spelling that states the action), text as UTF-8. The encoding lives in core (`input/drag_out.rs`), the protocol in `platform-wayland` (`drag_out.rs` + `DataSourceHandler`/`DataDeviceHandler`). Three probes drive a real pipe. Two limits stay: `winit` exposes no drag source, so an ordinary window reports and drops the request, and nothing comes back yet — `roadmap/drag-out.md` holds the result signal and the drag icon |
| — | **Clipboard beyond text** — HTML (images and files landed) | **present** | `ClipboardPayload::Html { html, plain }` crosses both ways: arboard publishes the markup with its plain rendering as the alternative, and the read tries *files, then markup, then text, then picture* so a rich copy is never silently downgraded. `clip.write_html(html, plain)` is the view-side door, and a paste publishes the payload while queueing its plain rendering into a live edit. **Arbitrary MIME** stays absent on purpose: a private `application/x-…` format needs the platform's data-offer protocol (`wl_data_offer`), which is the same subsystem as the cross-application drag and is filed with it. Pinned by `clipboard_payload.rs` tests |
| **Low** | **Primary selection** (Linux middle-click paste) | **absent** | not wired |
| — | **Hit testing that follows painted shape** | **present** | Landed 2026-12-21: `Geo::contains_point` is the CPU twin of the corner SDF the shape passes run (`foundation/geo.rs`), and `input/hit.rs` asks it with the same `LayerPaint::resolve_shape_geo` the painter uses — so `rounded=`, four different corners, `squircle` and the half-side capsule cap all decide where a box is clickable. Masks stay a paint pass and are not evaluable on the CPU, so a box whose *silhouette* is a mask is still hit on its box: `hit_test = Passthrough` plus a shaped child covers that case. Pinned by `foundation/geo_tests.rs` and `input/hit_tests.rs` |
| — | **Passing a click through part of a box** | **present** | Two doors, both declarative. *Where the box is drawn*: a rounded or squircle box passes a click through its cut corners to whatever shows through them (the shaped hit test above). *Which region of the box listens*: `hit_test = Passthrough` on the wrapper makes it invisible to the pointer while its children stay hittable, so a scrim, a vignette or a decorative overlay is one declaration and the control inside it still works |
| — | **A capture phase, or prevent-default** | **present** | Landed 2026-12-21: `on:capture-press` is the engine's only root-first walk (`input/router.rs::press_capture`) — the outermost ancestor is asked before the box the press landed on. `Propagation::Stop` there claims the press: no descendant `pointer-down`/`click`/drag ladder runs, no click on release, and focus and selection are not taken, which is prevent-default in the same word. Returning nothing is observation only. Pinned by `input/press_claim_tests.rs` |
| **Medium** | **Keyboard-driven reorder of a list** | **absent** | drag-to-reorder exists; no keyboard path |
| **—** | **`tab_index` honoured by the focus walk** | **present** (correcting `dsl-deferred.md`, which is stale) | verified: `primitives/input/tab_order.rs` sorts stops by `Rank { tier, value, order }` — a positive `tabindex` is *hoisted* ahead of document order, the declared `order` corrects mount order, and mount order breaks the rest. The stale half of the roadmap claim is true for a different thing: a plain `<g>` that declares the a11y-grammar `tab_index` publishes it to AT-SPI without becoming a stop, because a stop is a `Focusable` control |
| **High** | **Nested scroll handoff** | **present** (wheel) | the rule landed 2026-12-22 in `scroll/bindings.rs`: a wheel gesture is **claimed by the innermost viewport that can still move the way the delta pushes**, and from then on every delta of that gesture is its — including the ones after it reaches an edge, where it stops or bands in place. An unclaimed viewport bubbles, so a page scrolls under a gallery the moment the gallery is at its end; a bouncing viewport keeps the gesture at its edge, because the band is how it says it has nothing left. A `Started` or a lift releases the claim, and a drag is claimed at the press by pointer capture rather than by this rule. Probes: `bindings_tests.rs` (`a_pinned_viewport_declines_the_gesture`, `a_claimed_gesture_stays_with_its_viewport`, `a_new_gesture_is_claimed_again`, `a_bouncing_viewport_keeps_the_gesture_at_its_edge`). What is still missing is the carve: a gesture whose dominant axis belongs to the inner viewport does not hand its *residual* on that axis outward, because propagation carries no modified event |

## 4. Content and media

| Priority | Missing | Label | Mechanism today |
| :-: |---|---|---|
| — | **Animated images** (GIF/APNG/WebP animation) | **present** | landed 2026-12-22: `decode_animation(bytes, limits)` reads GIF, APNG and animated WebP into an `Animation` — frames plus their delays, the pixel cap spent as a budget for the whole list — and `use_animation` plays one into a single `SceneImage`, so a sticker is one texture and one write per due frame. `<image src={sticker} />` is the whole DSL surface. The delay rules are the browsers': a sub-20 ms delay is read as 100 ms, and a one-shot holds its last frame. The player is a `Ticker`, so the loop idles when it is paused. Gates: `animated_image_probe.rs` (the frame that reaches the *screen*, three frames over real engine frames, pause/resume/seek) and `player_tests.rs`/`decode_tests.rs`/`frame_tests.rs` behind it |
| **High** | **`<video>`** — play a clip in a box | **present** | Landed 2026-12-22: `<video src={player} />` draws a player's frames through the image leaf's live handle (`primitives/src/video.rs`), `use_video(source)` owns the playhead (`core/riode-media/src/player.rs`), and the decoder is a seam with one shipped backend — `riode-media` names no media library, `riode-media-gst` is GStreamer's pipeline on its own thread, prerolled at `PAUSED` for size and duration (`engines/riode-media-gst/src/graph.rs`). Drop-late clock, held last frame, a paused clip asking for nothing; 12 + 9 + 6 probes (`player_tests`, `decoder_tests`, `crates/riode/tests/video_probe.rs`). The page is `66Images.mdx` §"A clip". **The sound plays too**, and it is the clock: a file plays through `playbin`, whose audio sink becomes the pipeline clock, so `Decoder::clock` is what `advance` presents frames against instead of `dt`; the gain and the mute are `Sound` on the `VideoPlayer` handle, and a silenced or silent clip falls back to the frame clock with no seek. A container in memory keeps a hand-wired graph and is silent (`playbin` takes no source element) — `roadmap/video.md`. **Still absent**: the codec runs in process, so a codec CVE reaches the app — `roadmap/media-sandbox.md` |
| **Medium** | **An image as a paint, not as an element** | **absent** | paints are solid, gradient (linear/radial), glass and colour-matrix; an image is its own element, so a card whose background is a picture is a `<g>` with an `<image>` under its content. Rewritten 2026-12-21: `url(#…)` is CSS's way of smuggling a resource into a paint, and this DSL owns its paint grammar — so the question is what an image *stage* looks like when it can be authored directly. `roadmap/image-fill.md` is the investigation |
| **High** | **SVG from a runtime string or bytes** | **present** | landed 2026-12-22 as `riode-toolkit-svg`: `rasterize(markup, (w, h))` turns markup the app received into an `ImageSource`, which is what `<image src=…>` already takes — so nothing new entered the DSL. It is a toolkit crate rather than a feature on the primitives on purpose: the primitives compile no rasterizer (`.agents/skills/riode-architecture.md`), and `<svg>` draws its document with the engine's own path renderer since 2026-12-30 — the macro crate emits the markup, not pixels — so an app that only ships icons links neither `resvg` nor `tiny-skia`. Caps refuse *before* the pixmap exists (`SvgLimits`), and bad markup is a `SvgError`, never a panic in the frame |
| **High** | **An asset/resource pipeline** — priority, progress, cancellation, policy | **partial** | decode, caps (`ImageLimits`) and remote fetch exist; there is no queue, priority or progress surface. Clarified 2026-12-21: the *network* half belongs in a component, not in the tag — an `<image>` stays a file/bytes raster and never fetches, while a dedicated component from the query toolkit crate owns URL fetching (policy, retry, cache, progress) and hands the decoded bytes down. Evaluating that split is the item, and it absorbs the separate `image cache control` row: eviction policy is that component's, since it is the only thing that knows a URL |
| **—** | **Raw pixel buffers as an image** | **present, undocumented** | `ImageSource::try_from_rgba8` plus `image(source)` / `.src(source)` — see §10 |

## 5. Layout

| Priority | Missing | Label | Mechanism today |
| :-: |---|---|---|
| — | **An app-defined layout** (radial, tree, free-form, canvas) | **present** | landed 2026-12-22: an app supplies the arrangement rule. `Arranger` (`foundation/arranger.rs`) is handed its children's measured sizes (`ChildBox`) and the room (`Room`), and answers one rect each; `arrange={rule}` states it on any container and `layout/custom.rs` places and lays out the children inside those rects. The canvas half was already open (`PrimitiveShape` leaves, `custom_leaf_probe.rs`), and this is the half that was missing — a leaf draws, a container places. `arrange=` replaces the flow vocabulary on that box, and the container's floor becomes its widest child rather than a sum, because an arrangement may overlap. Gates: `crates/riode/tests/custom_layout_probe.rs` (six probes, from outside the crates); taught in `72Primitives.mdx`, "Your own layout" |
| **Low** | **Named grid regions** | **absent** | `at=`/`span=` only; `regions={…}` is a `[PENDING]` in `roadmap/layout-dsl.md` |
| **High** | **A partition the view can rewrite** — `cols={signal}` | **present** | landed 2026-12-22, with a correction to the row it replaces: the list lane already worked (`IntoProp<T>` has a blanket `Signal<T>`/`Computed<T>` impl, so `cols={columns}` always compiled). What was missing was the **count** door and the proof. `Signal<u32>`/`Computed<u32>` now convert to a `TrackList` (`dsl/prop.rs`), and `crates/riode/tests/live_tracks_probe.rs` shows a live list re-partitioning on the next frame, a live count going 2 → 4 tracks, and the frozen-table case: one signal over a header and a body with a `clamp(120, fill, 200)` track, both moving together. A live *string* is deliberately refused — a malformed partition is refused at the literal, in debug, and a data-driven list cannot give that answer; parse once, where it can still refuse. Column resize is the remaining recipe (`roadmap/table.md` p2) |
| **Medium** | **Per-element `position="sticky"`** | **absent** | one pinned row per viewport (`sticky=`); a column header or a sticky cell is not expressible |
| **High** | **Percentage padding and gap** | **present**; gap takes none by decision | `p="10%"` is a share of the containing block's width on every side, `pl="50%"` and the axes too — pinned by `spacing_share_probe.rs` (11 probes, the share resolves at the same boundary every other arranged length does). A gap takes **no** share: the owner ruled that a gap is the space between children, so the only box it could be a share of is its own container, and the grammar refuses it by name |
| **High** | **A per-property unit: `pt` by default, `px` where it matters** | **present** | sizes are logical px, `fill`, `fit`, `fold` or percentages of the parent axis. Rewritten 2026-12-21 — **no `em`/`rem`**, since there is no cascade to inherit from: the unit is stated per property and defaults to the property's own kind. Layout and type are `pt` (padding, margin, gap, width, height, font size, radius, icon size, control height); **`stroke` and every property that is painted rather than laid out default to `px`**, so `stroke="1"` is one *device* pixel at every backing scale and a 1pt border says `stroke="1pt"`. There is no separate `separator`/`border` property: `stroke` plus its per-side spellings is the whole vocabulary. `1px` is one *surface* pixel, i.e. `1/dsf` pt (AppKit's rule), and snapping aligns a box's paint rect — fill, side rules and its layer region together — nearest edge per axis, so two flush boxes share one device edge. A clip is deliberately *not* aligned: it is expanded outward, because a clip may only ever be conservative (the one exception is named in `scene/snap.rs`, with glyphs at their subpixel quantum and image quads and paths, which are sampled or tessellated rather than stamped). 1pt = 1 logical px at @1x, so the two agree until a scale is applied. It carries a snapping requirement with it: a 1px line is only sharp if its edges land on the device pixel grid, which is `backingAlignedRect(.alignAllEdgesNearest)` and three coordinate spaces (layout pt, backing px, physical display px), not a multiplication by the scale factor. **Started:** `riode_grammar::length` is now the one length door — `Measure::{Points, Pixels}`, `Bare::{Layout, Paint}`, `parse(token, bare, what)` and `layout(token, what)` as the refusal — core re-exports it, and `stroke=`/`outline=` carry a `Measure`, so `stroke="1pt"` parses and is a different value from `stroke="1"` (9 probes in `length_tests.rs`, plus the stroke grammar's). Sizes read through it too: `w="8"` and `w="8pt"` are one box, and `w="8px"` is an error naming the fix (`h="120px"` in `examples/demo1/view.rs` migrated to `h="120"`). **Finished 2026-12-22.** The attribute layer's scalar door is `riode_grammar::length::layout`, so every laid-out length — padding, gap, size, track, shadow, radius, `ls`/`lh` — reads the same grammar and refuses `px` with one sentence; the track, shadow, gradient-stop and letter-spacing grammars keep the unit too (`LetterSpacing::Absolute`). The painted half keeps its `Measure` in the payload and `Pass::params` resolves it against `Geo::density`, which the engine stamps at compile and in both material-runner doors. The per-side spellings closed the vocabulary (`stroke-t/r/b/l/x/y`, inside the box, so a separator is not a growing border). Taught on `05FillStrokeRadius.mdx`; `units.md` left the roadmap |
| **High** | **A stroke vocabulary: dashes, caps, joins, per-side rules** | **partial — paths done 2026-12-22; a box lowering is not** | A `<vec>`'s `stroke=` now takes the SVG clause tail: `dash(4 2)`, `offset(2)`, `cap(butt\|round\|square)`, parsed by one module (`riode_grammar::path_stroke`) that the box's grammar also reads, so the two cannot drift. A dotted rule is `dash(1 2) cap(round)` — there is no `dotted` keyword, because the cap is the dot's diameter. The ribbon tessellator honours all three on an open contour, which is where a cap exists at all. **A box still cannot dash and now says so**: `stroke="1 #fff dash(4 2)"` on a `<g>` is a compile error naming `<vec>`, because a border is painted from the shape's signed distance field and a distance has no length to walk. Per-side is settled: `stroke-t`, `stroke-r`, `stroke-b`, `stroke-l`, `stroke-x`, `stroke-y`, no `separator` property. Left: the lowering that gives *a box* a dashed or single-edge boundary (`BoundaryStroke`, `edges(b)`), joins as a clause (mitre with a bevel fallback already behaves), and the owner's call on whether `edges` earns its place. `roadmap/stroke.md` stays open for that with 2 items |
| **Low** | **Constant-thickness strokes under scale** | **absent** | transforms stretch finished pixels, so a zoomed canvas fattens its strokes |
| — | **A stated size is a guarantee, or a suggestion** | **decided** | Answered 2026-12-21: a stated `px` size is a **basis**, not a guarantee, which is CSS's rule for a `width` on a flex item and therefore the one a reader arriving from the web already has. `layout/min_size.rs` treats it as the basis and `allocate_main.rs::distribute_shrink` shares the overflow by size; a box that must not give states `min-w`/`min-h`, and the default floor is the content minimum so text wraps rather than being crushed. Tracks keep the opposite answer on purpose (a track has no content of its own). Taught in `02Group.mdx` |

## 6. State and app structure

| Priority | Missing | Label | Mechanism today |
| :-: |---|---|---|
| **Low** | **Undo/redo of app state** | **absent** | undo exists for editable text only |
| **Low** | **A form / validation layer** | **absent** | fields report edits; validation, masks and error display are the app's own |
| **Low** | **A store/selector layer** | **absent** | signals, `context`, `use_stored` and query are the pieces; no store API, no recommended global pattern |
| — | **A data grid or table** | **present** — listed to correct the record | No component, and **none is planned** (owner's decision, 2026-12-21): a table is one container that owns the tracks, and it reads as four shapes. `<row cols="220 \| fill \| 120" auto-rows=44>` with the cells as plain children *is* a table — the stated list bounds the main axis, the cross axis grows freely, so auto-placement fills a line and wraps (`layout/grid.rs`), and `auto-rows` sizes the lines nobody stated (`layout/engine.rs:993`). `at=(col, row)` pins a cell and `span=(3, 1)` makes a row expand into a detail band, both *physical* — column then row, whichever way the parent flows (`foundation/slot.rs`). A frozen header and first column are three viewports over one `ScrollHandle`, **proven** (`crates/riode/tests/linked_scroll_probe.rs`, 4 probes; `08Scroll.mdx`). A cell is an element, so a cell holding an avatar and a name is not a special case. `roadmap/table.md` keeps the DSL, and the page that teaches it is queued in `roadmap/documentation.md` |
| **Low** | **A general selection model** (multi-select, marquee) | **absent** | text and sibling selection exist; app-object selection is app state |
| **Low** | **Anchor preservation across list mutations** | **absent** | nothing reconciles the offset when the content's extent changes: the clamp updates `max` and the motion keeps its `x`, so an insertion above slides what you were reading. The behaviour to build is recorded below the table |

### Recorded behaviour — the scroll anchor

Today the offset is a bare number of logical px. Insert content above the viewport and `max` grows while
the number stays, so everything you were reading slides down by the inserted height. That is the defect;
this is the rule to build to. It is a specification, not a sketch — when the item is scheduled this block
is its behaviour section.

- **The top of the view is the anchor.** Whatever sits at the top of the visible region stays at the top
  of the visible region across a change in the content's extent, on either channel.
- **A change above the anchor moves the offset by exactly that change.** An insertion of 80 px above it
  moves the offset 80 px; a removal above it moves it back. Nothing above may scroll the reading
  position — and nothing below already does not, which is the same rule from the other side.
- **The anchor is a child identity, not an offset.** "Three rows were inserted above" means the offset
  that shows your row is a different number, so an adjustment computed from the offset cannot be right.
  The anchor is the key of the first child at or below the top edge, resolved after the reconcile that
  changed the children.
- **If the anchored child is gone**, the anchor becomes the nearest surviving child below it; if none
  survives, the offset clamps to the new `max`. It does not jump to zero: surviving a removal by showing
  the next thing is right, and jumping to the top is not.
- **A drag or a fling wins.** The adjustment is a placement of an offset the user is not touching, so
  while a drag or a fling is in flight the change lands unadjusted and the anchor is re-taken after.
- **`snap=` does not re-snap it.** The anchored offset is not rounded to the nearest snap point: the
  anchor is where the reader is, and a snap would move them.
- **Virtualised lists are the hard half.** `ScrollWindow` derives its index range from the offset, so an
  insertion above the window has to move the index origin by the same delta, or the window re-derives a
  different range from a number that now means another row. This is the one place the anchor has to be
  applied to the model rather than to the pixels.

What exists to build it on: `ElementRef::child_rects()` gives every child's box for the frame, nodes
carry a `Key`, and the clamp already computes the `(content_extent, view_extent)` pair `max` comes from
(`scroll/clamp.rs`). What does not exist is the memory of which child was at the top, and a reconcile-time
delta saying how far it moved.

Why it stays **Medium**: the workaround is real. A viewport bound with `offset=`/`offsets=` lets the app
own the number, and the app can read `child_rects()`, spot the insertion and add the delta itself. That is
an afternoon for one list and the wrong thing to write in twenty, which is the definition of High — but it
is also exactly the kind of arithmetic a framework should own, so expect it to climb the moment a second
app needs it.

## 7. Tooling and distribution

| Priority | Missing | Label | Mechanism today |
| :-: |---|---|---|
| **High** | **A release/packaging story, Flatpak first** | **partial** | `78Shipping.mdx` carries the release build (features to drop, `panic = "unwind"`), a full `org.freedesktop.Platform` 24.08 manifest with `--socket=wayland`, the GL/Vulkan driver extensions and the sandbox consequences. The devshell ships `flatpak-builder`, `flatpak`, `appstream` and `ostree` (2026-12-22), so the blocker is gone. The bundle is now checked in rather than only documented: `packaging/flatpak/` carries the manifest, desktop entry, metainfo and icon for the demo app, `scripts/packaging-check.sh` refuses the set when the app-id, desktop basename, metainfo `<id>` and `Exec`-against-`command` disagree (proven by breaking the `Exec` and watching it fail; `appstreamcli validate` passes when they agree), and `.github/workflows/flatpak.yml` runs that check, builds the release binary and produces the bundle. What is left is the *measurement*: a release build's size, and a first green run of that job |
| **Medium** | **Editor support** (LSP, formatting, prop completion) | **partial** — completion, hover and diagnostics | `crates/tools/riode-lsp`: a language server over stdio answering `textDocument/completion` and `textDocument/hover` inside a `view!` block, and **publishing `textDocument/publishDiagnostics`** (landed 2026-12-21): an unknown element, an attribute the tag does not have with the nearest name suggested, and an attribute written twice. Only inside `view!` bodies, and values are skipped rather than read, so `Vec<T>` and `fill="a < b"` are never flagged; a fixed document publishes an empty list. 43 probes. Left, and it is architectural rather than a missing feature: the server **does not know what the macro knows** — it completes against two JSON snapshots compiled in with `include_str!` (`dsl-inventory.json`, four directories above the crate's own manifest, which a `publish = true` package cannot even build), and it re-derives rules the macro already owns (`Tag::states_axis` is a hand-copied version of `props::FLOW`). So an app's own components cannot complete at all, and a value after `=` — the hardest thing in the DSL to remember — is offered nothing. `roadmap/editor.md` p1 is the fix: one vocabulary crate the macro and the server both link |
| — | **A machine-readable DSL inventory** — tags, props, feature list | **present** | Two generated documents, each with a gate. `dsl-inventory.json` renders the tables the `view!` macro lowers through (`primitives/vocabulary/src/inventory.rs`; `inventory_tests.rs` holds it, `riode/tests/prop_reference_probe.rs` holds the site against it). `components-inventory.json` renders every `PROPS::MANIFEST` in the tree, with `riode/tests/components_inventory.rs` proving it matches what each component renders *and* that no component is missing from it. A generated **capability** list is deliberately not attempted: "can the engine do X" is a judgement with a `present/partial/absent` label and a paragraph of why, and this file is that judgement, reviewed rather than derived |
| **Low** | **An element-tree inspector view** | **partial** | the inspector reports the hovered box; there is no tree browser |
| **High** | **Click simulation in tests** | **absent** | `hit_test(x, y)` exists, and so do `queue_pointer_event`/`queue_key_event` (`runtime/engine/input.rs:51,83`) — so a test *can* drive a sequence by hand. What is missing is the harness: a `click(x, y)`, a `type_text("…")`, and the frame advance between them, written once instead of in every probe (`dsl-deferred.md`) |
| **Low** | **Web / wasm target** | **parked** (2026-12-21) | no story for the GPU path (`dsl-deferred.md`). Parked by the owner: not a target — the platform set is Wayland (layer shell + winit) and that is where the work goes. Reopens only if a real app needs to ship in a browser, and it would need its own renderer behind the existing surface door, not a port of this one |
| **Low** | **A real theming system** — variants, light/dark switching, per-widget tokens | **absent** | typed props are the only channel; a theme is a value you pass through `context` (`dsl-deferred.md`, "parked behind another epic"). **Needs a human design**: the token set, the variant axes and which component owns which slot are design decisions, not code |
| **Low** | **Design-token import/export** | **absent** | no workflow from Figma or a token file. **Needs a human design**: it cannot be written before the token model above exists, and what a designer hands over (a Figma variables export? a JSON schema?) is their call |

## 8. Platform targets

| Priority | Missing | Label | Mechanism today |
| :-: |---|---|---|
| **Low** | **macOS, Windows, iOS, Android backends** | **stub** | `riode-platform-macos`, `-windows`, `-ios`, `-android` are one-line crates. The desktop path is winit, which is not the same thing as a tested platform |
| **Low** | **Windows UI Automation / macOS accessibility bridge** | **absent** | `a11y/` speaks AT-SPI over `zbus` (Linux only), behind the `a11y` feature and `AccessibilityExtension` |
| **—** | **A second Wayland output** | **present** | see §2; each output gets its own layer surface, engine and swapchain |

## 9. Not gaps, despite what the questions imply

Checked, present, and worth not re-investigating: glass, backdrop blur, masks (box, ellipse, band),
linear and radial gradients, shadows, colour matrices, opacity, blend modes, transform, clipping,
z-order and layers, scroll snap, the viewport's pinned row, scrollbars with the macOS behaviours,
virtualized scrolling and its tracks, gestures (pinch, swipe, press-and-hold), drag-to-reorder,
animation (springs, transitions, phases, presence, stagger), hooks and presence, keymap and focus
scopes, accessibility vocabulary and the AT-SPI bridge, hot reload, image decoding with caps,
localization and formatting (`riode-toolkit-intl`), typed routing with query parameters
(`query_param`/`query_string`), and twenty-five toolkit crates — among them net (gzip, multipart,
total budget), query (paging, persistence, eviction), store (scopes, byte budget, file watching),
sound, tray, notifications, power, polkit, bluetooth, display, monitor, dbus, desktop, auth, color,
io, media, network, xdg, system and util.

## 10. Works today, undocumented

Not feature gaps, listed so a docs pass has a queue and nobody "adds" them twice: raw pixel images
(`ImageSource::try_from_rgba8`, `image(source)`, `.src(source)`), text measurement before layout
(`TextContext::shape_config`), router query parameters, layer-shell panels and click-through regions
on Wayland, the AT-SPI accessibility bridge, image formats (whatever `image` 0.25's default features
give: png, jpeg, gif frame 0, webp, bmp, ico, tiff, tga, qoi, hdr, exr, dds, pnm, ff), IME preedit
(`input/text_input.rs` `Composition`), pointer pressure (`PointerEvent::force`), shape cuts on images
(`ImageCut`), and the glyph counters (`RendererCounters::glyph`).

## 11. Dropped — decided 2026-12-21

Rows that left this file because the answer is *no*, not *later*. Each one names what would reopen it,
and the evidence that settled it — so nobody re-adds a row that was answered.

| Was | Why it is not a gap |
| :--- | :--- |
| **`align-self` / `order`** (Medium) | The child-side override already exists under this DSL's own names: `self-align`, `self-justify`, `self-place` (`dsl-inventory.json`), honoured in the allocator itself (`layout/allocate_cross.rs:23`, `self_align.unwrap_or(container)`), with `self-place` as the both-axis shorthand and an inert arm able to give the opinion back. CSS needs `align-self` because its alignment is a cascade; here it is a prop on the box being placed, which is the same feature spelled once. `order` was never proposed for good reason: a list that must reorder reorders its *data*, and the children are declared in the order they paint. Reopens only if an app must paint in an order its data does not have — and grid `at`/`span` already answers that. |
| **RTL and vertical writing** (was High) | Dropped 2026-12-21 by the owner: **no support planned.** It is not one prop — a direction reverses the main axis of every container, the cross-axis start/end of every alignment word, the order of the shaper's runs, the meaning of `left`/`right` insets, every `at=`/`span=` coordinate, and the sign of every horizontal gesture. That is a second solver, and riode's target set is Wayland desktops for apps whose text is LTR. Reopens only if an app that must ship Arabic or Hebrew asks, and it then starts at the axis (a `direction` on the track list, not a `dir=` painted onto props), never at the props. |
| **Skew and perspective transforms** (Low) | Deliberate, not missing: `Transform` refuses `skew` by name (`foundation/transform.rs:197` — "no skew in the matrix"), because a UI framework's transforms are affine in 2D and perspective needs a 3D pipeline the scene has no space for. Reopens if a design system ships a skew token, which is a picture nobody wants. |
| **Gamepad, haptics, force feedback** (Low) | Not this layer's device. An app reads evdev or SDL and drives signals with what it reads; the framework's job starts where there is a box to paint. Reopens if riode grows an input-device crate with the other toolkit domains. |
| **A bundled icon set** (Low) | A design asset, not a framework feature — and which icons ship is a product decision. `<svg>` bakes any icon at build time and `roadmap/image-fill.md` is about runtime ones. Reopens only with a design system the project owns. |
| **Safe areas, notches, rounded window corners** (Low) | No platform in the target set reports insets: on Wayland a layer surface is placed by the compositor and rounded corners of a toplevel belong to the compositor, not to the client drawing into it. Reopens on a platform that hands us a safe-area rect — which is then an inset, not a feature. |
| **Wheel speed / acceleration tuning** (Low) | A knob, not a feature: the feel is decided once in `scroll/motion.rs` and every viewport agrees, which is the point of a framework not exposing it. An app that wants different physics calls `animate_to`/`reveal`. Reopens if two platforms need genuinely different wheel gain. |
| **Image cache control** (Low) | Folded into **an asset/resource pipeline**, where the policy belongs: only the component that owns a URL knows what to evict. |

## Re-verifying

Every row above is a `grep` away, which is how this was written:

```
grep -rn "system_fonts" crates/primitives/src/text/engine.rs        # no system fonts
grep -rn "Content::Mask" crates/engines/riode-engine-wgpu/src/glyph  # colour payload dropped
grep -rn "fn create_window" crates/core/riode-core/src/app/run.rs    # one window
grep -n  "outputs().next()" crates/platforms/riode-platform-wayland/src/runner.rs
grep -rn "set_input_region" crates/platforms/riode-platform-wayland/src
grep -rn "pub fn \|pub enum" crates/core/riode-core/src/foundation/transform.rs
ls crates/core/riode-core/src/layout/                               # closed allocator set
grep -rn "image = " Cargo.toml                                      # no video dependency
grep -n  "Arc::as_ptr(&image.data)" crates/engines/riode-engine-wgpu/src/image.rs  # textures are content-addressed
grep -rn "share" crates/core/riode-core/src/layout/share.rs        # shared bands are measured, never stated
```

When something here lands, delete the row and document the behaviour on the site — this file lists
what is missing, not what was fixed.
