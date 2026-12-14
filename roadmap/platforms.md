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

Both halves are landed and in use: the crate is a member, and the host is written *over* the seam —
`overlay_run` and the engine, pacing and hot-reload it owned are gone (2026-12-22, `61ec25b1`).

## p1

- [x] 🧭 **A popup surface — menus, tooltips, dropdowns, context menus** — the third kind of surface,
      and the one both High menu rows waited on. Decided 2026-12-22 after weighing four shapes, and
      landed the same day (`61ec25b1`).

      **What a popup is.** A surface parented to a window, positioned against a *rect* inside it,
      dismissed by a click outside it when it holds the grab, moved by the compositor when the parent
      moves, and destroyed with the parent. Not a window: no frame, no task-switcher entry, no entry in
      the window table. A right-click context menu is the same thing anchored at the pointer; a tooltip
      is the same thing without the grab.

      **The four shapes weighed.**
      1. *An overlay painted by the parent.* No protocol, no second engine — and it cannot leave the
         parent's rectangle, which is the entire point. Kept as the winit fallback, not as the design.
      2. *`open_child(kind)` on the host, `kind ∈ {Toplevel, Popup, Layer}`.* Looks tidy and is the
         worst of the three: it puts platform vocabulary in core, and the three kinds differ in
         **lifecycle**, not in attributes — a layer has no parent and a window has no grab.
      3. *A bare `Arc<dyn Surface>` from the host, content painted by the caller's engine.* Right about
         the surface, wrong about everything above it: a menu is its own tree, sized to its own content,
         hit-tested on its own surface, so it needs its own engine and backend.
      4. **A window slot with a different recipe** — the same `WindowSlot` (engine, backend, pacing,
         input bridge, cursor) plus a parent and a dismissal rule, and a host that creates the surface
         as a popup. Chosen.

      **The seam member.**
      ```rust
      fn open_popup(&mut self, request: &PopupRequest) -> Option<Arc<dyn Surface>>;

      pub struct PopupRequest {
          /// The window it belongs to. A popup whose parent closes is gone.
          pub parent: WindowId,
          /// What it is placed against: the trigger's resolved rect, or the pointer for a context menu.
          pub anchor: PopupAnchor,
          /// Which edge touches which, and the gap between them.
          pub side: PopupSide,
          pub offset: (i32, i32),
          /// The size the content asks for; a host may shrink it to the region it must stay inside.
          pub size: (u32, u32),
          /// Whether the compositor grabs the seat: true for a menu, false for a tooltip.
          pub grab: bool,
      }
      ```

      **Why the size is stated and the placement is not.** `xdg_positioner` carries an anchor rect, an
      anchor/gravity pair, an offset and `constraint_adjustment`, and the compositor flips and slides
      the popup itself; computing that in riode would be the same work twice and wrong for the shells
      that do it differently. So the seam states *what* (anchor, side, offset, size, grab) and a host
      decides *how*. The ordered-fallback grammar the earlier DSL proposals carried is dropped: it is a
      host's private business.

      **The loop side.** A popup is a `WindowSlot` in `Slots` with `transient: Some(parent)` — same
      engine build, same pacing, same input bridge. Two rules fall out and they are the testable part:
      a popup shares its **parent's runtime** (unlike a window, which has its own), because a menu reads
      the same signals as the page it belongs to; and `HostEvent::Gone { surface }` for a popup closes
      that popup only, while the parent's close closes its popups first.

      **The DSL, and why `<popup>`.** A declaration, and presence is the DSL's own `if`:
      ```rust
      let trigger = use_ref();
      let menu = use_menu();

      view! {
          <g>
              <Button bind_ref={trigger}
                      on:click={move |_| menu.toggle(&trigger)} />
              <Button on:context-menu={move |event| menu.at(event.position)} />

              if menu.open.get() {
                  <popup anchor={trigger} side="below" grab>
                      <MenuItem label="Rename" />
                      <MenuItem label="Delete" />
                  </popup>
              }
          </g>
      }
      ```
      Presence is the DSL's own control flow, which is Rust syntax between children: `if` / `else if` /
      `else`, `match`, and the keyed `for`. There is no `<if>` tag to compare against — the flow tags
      were retired and are refused by name with the Rust form offered instead (`engine/ast.rs`,
      `retired_flow_tag`). The condition is any Rust expression, so it reads `menu.open.get()` and
      re-evaluates because the enclosing `#[component]` body re-runs on a tracked read; that is the
      reason `examples/portal_demo/view.rs:129` can already write `if open.get() { <portal on={menu}> … }`.
      A branch mounts and unmounts, and each branch keeps its own state, which is precisely the popup's
      contract: mounting builds the engine and asks the host for the surface, unmounting closes it, and
      every dismissal path is one assignment to the signal the branch reads.

      A `when=` attribute was the alternative and is rejected: it would be a second spelling of
      presence, sitting beside the one the DSL already has, with its own remount rules to document.
      The prop-switch form (`if @open { … }` inside an opening tag) does not apply — a popup is not a
      box that stays mounted with a different look.

      **This option already ships, as `<portal>`.** `dsl/portal.rs` routes declarative content into an
      anchor elsewhere in the tree: it positions in the anchor's coordinate space, paints in its layer,
      takes hits through its ancestors, and keeps the *declaring* scope's hooks and signal reads. That
      is shape 1 below, implemented — so `<popup>` is the native-surface sibling of `<portal>` and not a
      new painting path, and a host answering `None` falls back to the thing that already exists rather
      than to an overlay invented for the occasion.

      The hook holds **state only** — `open`, `at(position)`, `toggle(&ref)`, `anchor()` — and never
      content. There is therefore no imperative `open_at(position, || view! { … })` sibling: a builder
      closure would have rebuilt the tree on every open and forced a second API for the same object.
      A right-click context menu is the same declaration with a point anchor, so `anchor` accepts a
      `use_ref()` box or a point from the hook and the two paths meet in `PopupAnchor`.

      `<popup>` is chosen over `<surface>` because `surface` is a synonym for all three kinds and names
      nothing; a popup is what a menu, a tooltip and a dropdown are. Layer surfaces stay a host policy
      (`SurfacePolicy` in the wayland crate) because an overlay app is a different composition root, and
      windows stay `App::config().window(…)`, because a popup has no key, no title and no taskbar entry.

  - Where: `app/host.rs` (the member and the request), `app/window.rs` (`PopupAnchor`, `PopupSide`),
    `runner/{slot,slots,session}.rs` (a transient slot), `primitives/` for the `<popup>` leaf, the
    wayland crate's `open.rs`/`surface.rs` for `xdg_popup`.
  - Gate: the fake host opens a popup against a rect, the session reports one window with one popup
    alive, an outside `Gone` closes the popup and not the window, and a parent `Gone` leaves no popup
    behind. On a compositor: a menu that extends past its parent's edge and dismisses on an outside
    click.
  - Needs: the layer-shell host below — winit 0.29 has no popup path, so the winit host answers `None`
    and this cannot be proven before a host exists that can say yes.
  - Done 2026-12-22: `app/popup.rs` (`PopupAnchor`, `PopupSide`, `PopupRequest` and its three
    builders) and the seam member with a `None` default, gated by `app/popup_tests.rs` (three probes).
    A point anchor is a rect with no area, so a context menu and a dropdown reach a host by one path.
    `passive()` is the whole difference between a menu and a tooltip at this seam.
  - Done 2026-12-22, the loop side: the three rules above are code, not prose.
    `SlotOwner::{Window, Popup}` (`runner/slot.rs`) says what a slot is, so one `WindowSlot` draws
    both and `Slots` routes a host event to either — a `Gone` on a popup dismisses it
    (`Session::event`), and `Slots::close` drops a window's popups with it. Pacing, `request_all`
    and the idle pull cover popups, because a menu that never gets a frame is not a menu.
    **A popup's engine is a satellite**: `Engine::satellite_with_runtime` shares the parent's
    `Rc<RefCell<ReactiveRuntime>>` — that sharing is the point, since a `Signal` resolves through the
    ambient runtime and a menu item's write has to land on the page — while publishing **no**
    viewport, so `use_window_size()` keeps answering the window's rectangle instead of a popup's for
    as long as a popup is open. Its frames take no `AppExtension`, so the hot-reload watcher and the
    frame budget stay the window's. The ask is `PopupAsk { request, root }` on
    `Windows::request_popup`, drained in `lifecycle::drain`; a view writes one through
    `use_window().popup(request, || view! { … })`, which stamps the parent from the room's own
    `WindowId` (now published to the runtime, `use_window().window_id()`) rather than trusting the
    caller. Gated by `runner/popup_fake_tests.rs`: a popup opened on request presents its own frame,
    a `Gone` on it leaves the window drawing, and the window's `Gone` takes its popup with it —
    asserted on `Arc::strong_count`, so a slot left in the table fails the test. Mutation-checked:
    removing the cascade fails it.
  - Done 2026-12-22, owed (1): **a host that can say yes**, and it is not `xdg_popup`.
    That was the item's premise and it is wrong for this host: an `xdg_popup` must be parented to an
    `xdg_surface`, and a layer surface is not one — `zwlr_layer_surface_v1` and `xdg_surface` are two
    roles for the same `wl_surface`, so a bar cannot parent a popup at all. A popup is therefore
    another layer surface on the overlay layer: a separate surface, so it extends past its parent's
    edges exactly as far as an `xdg_popup` would, positioned by anchors and margins instead of a
    positioner. `place.rs` resolves the anchor, which needs the parent's origin *on its output* — a
    fact a layer surface is never told — and it is exact for the two policies that exist: a fullscreen
    surface is pinned to all four edges, so its origin is the output's, and a bottom-anchored one is at
    the output's height minus its own. That is the one place a guess could have gone in; instead the
    case that cannot be resolved is not attempted.
    Owed, and now their own rows below: (2) the two rules the leaf does not enforce yet; (3) the
    overlay's own dismissal, landed 2026-12-22.

    (3) landed 2026-12-22. The grab means one thing — *a press anywhere else dismisses this* — and
    without a surface it is a box: a full-window transparent sibling painted under the popup's
    content, `fixed` at the window origin, whose `pointer_down` runs the app's `dismiss=` and returns
    `Propagation::Stop` (the half of a grab that stops the page underneath acting too). It exists
    only when the tag can dismiss *and* is not `passive`, because a tooltip must not swallow the
    pointer it describes. It required `impl Default for ContainerDef` — core had no way to make a
    bare container, and forty fields written out at a call site is how a second "empty box" gets a
    subtly different default. Gated by `dsl/popup_tests.rs`: the backdrop is `fixed`, fills the
    window, is first, runs the dismissal on a press and answers `Stop`; a `passive` popup and one
    with no `dismiss=` have no backdrop at all.
  - Done 2026-12-22, the fallback (owed 3, and not `<portal>` after all): `Host::popup_surfaces`
    says whether a host has an answer to give, the loop copies that answer onto `Windows` before the
    first frame builds, and the tag lowers to one of two shapes — the ask, or **its own box**: a
    `fixed` overlay at the anchor, in the overlay layer, with its content as its children. `fixed`
    rather than `absolute` is the whole point (an ancestor's clip does not cut a menu in half), and
    the box is the author's stated `w=`/`h=` because nothing measures it first. It cannot cross the
    window's edge — a compositor is also what slides a popup back into the view region — which is the
    one limit `82Windows.mdx` states. Gated by `dsl/popup_overlay_tests.rs`: the declining host gets
    the overlay (placed per side, `fixed`, overlay layer, no ask queued), and the four loop probes
    still exercise the surface path because the fake host answers `true`.
  - The one design question the leaf has to answer, recorded so it is not rediscovered: **a popup's
    size is unknown until its content is laid out, and the surface has to exist before that.** Three
    answers, in the order they should be tried. (a) Ask with the size the app states — `<popup w=…
    h=…>` — and be done; a tooltip and a context menu both usually can. (b) Ask with a small
    placeholder and grow into the content on the first frame with `Surface::request_size`, which
    already exists and is already called (`hot_reload/component.rs:98` clamps a window to its minimum
    the same way); a compositor that sizes a popup from its buffer takes the second size, and one that
    sizes it from a positioner configure ignores the request, so this needs a real compositor to
    confirm. (c) Build the content once into a headless probe to measure it, ask with that size, then
    build it again in the popup's engine — correct and expensive, and the only option that survives a
    host which cannot resize. (b) with (a) as the stated-size path is the design; (c) is the fallback
    if a compositor proves (b) wrong.

- [ ] ⌨️ **A popup that holds the seat — the keyboard, and dismissal from outside this app** —
      what the two High menu rows still cannot claim, split out of the popup item rather than left
      inside it, because the surface half is landed and this half is different work.
  - Why: a menu is reachable by keyboard in every desktop a person already uses — arrows move, Enter
    activates, Escape closes — and today a Wayland popup takes no keyboard at all: it is created with
    `KeyboardInteractivity::None`, or `OnDemand` for a grabbing one, and the host binds no
    `wl_keyboard`. Dismissal has the same shape of gap: a click on *another application* is invisible
    to a layer surface, which is told nothing about clients it does not own, so a menu closes on the
    compositor's `closed` or on a press on one of our own surfaces.
  - Where: `winit_input.rs`'s vocabulary is the target (`KeyCode`, `Mods`, `Composition`); the wayland
    host is `crates/platforms/riode-platform-wayland/src/{handlers,input}.rs`, plus `text-input-v3`
    for an IME. A keymap is `xkbcommon`, already in the graph through this crate.
  - Gate: a probe translating a `wl_keyboard` frame into the three events core has; a real compositor
    showing a menu that moves with the arrows and closes on Escape; and a documented answer for the
    other-application click, which without a grab may simply be "not dismissed until you click here".

- [x] 🧱 **The layer-shell host is written over the seam, not beside it** — landed 2026-12-22.

      `overlay_run`, `HostBoot`, `EngineFactory`, `SurfaceSession`, `WaylandBackend`, `reload.rs` and
      the crate's own supervisor are deleted: 1210 of 2699 lines, all of them policy core already
      owns. What replaces them is `WaylandHost` — a `Host` and a `HostLoop` — plus
      `LayerShell::new(namespace)`, and the app supplies `riode_engine_wgpu::create_backend` where it
      used to get a swapchain for free. The file table in the crate's README is the shape.

      The gate held: the crate links `riode-core` + `riode-engine-wgpu` and no longer depends on
      `riode-devkit`, and glass survives without an engine because `stages_for` composes from the
      `LayerPaint` and the surface size alone.

      **What the seam had to grow, and why that is the honest record.** Two members, neither foreseen:

      - `Host::surfaces` — how many surfaces one declaration becomes. A bar over three monitors is one
        declaration with three layouts, and `Slots` keyed one slot per declaration could not say so.
        `Slots` now holds a *set* per declaration and `Route` names which of them an event landed on.
      - `Host::drag_out` — handing a queued payload to the platform from the surface it started on.
        It could not stay in `WindowSlot`: the serial a Wayland drag begins at exists only in the press
        that started it, and only the host saw that press.
  - Why: this is the delete that pays for the seam above — ~1200 of the crate's 2699 lines are
    policy core already owns, and the copy is what drifts.
  - Where: `crates/platforms/riode-platform-wayland/src/{runner,host,open,session,reload,poll}.rs`.
  - Gate: the overlay and the dock run through `riode::app::run` as two configurations of one app; the
    crate links `riode-core` + `riode-engine-wgpu` and no longer depends on `riode-devkit`.
  - Needs: the crate in the workspace (the item below) — a host written against a seam `cargo lint`
    cannot see is a host nobody checks. Both halves of the seam landed 2026-12-22, surface and input,
    so nothing in core blocks this.

- [x] 🐛 **The wayland crate joins the workspace** — landed 2026-12-22, and **two of its three
      premises were wrong**, which is worth keeping because both were arguments for waiting.
  - *Wrong, the first*: "`cargo lint` cannot see the crate today". Half true, and the half that was
    true is the smaller one. `riode-lint`'s roots are `crates`, `examples`, `bench` and `plugins` —
    **not** the member list — so the 250-code-line budget, the responsibility headers and the
    `module-import` rule had been reading this crate all along, and it was already clean under them.
    Only `clippy --workspace` was blind, and only because that one command takes its crate set from
    cargo.
  - *Wrong, the second*: "a crate that duplicates the host would trip `module-import` and the arity
    rules the moment it becomes visible". Nothing tripped. The duplication is real and is the other
    item's work; it was never what the structural gate objected to.
  - What it actually cost is what the gate now says: **25 Clippy warnings**, none of which had ever
    been visible — `cast_possible_truncation` ×8, `cast_possible_wrap` ×3, `cast_sign_loss` ×3,
    `unreachable_pub` ×4, `unused_qualifications` ×3, `let_underscore_must_use`, `too_many_arguments`
    ×2, `too_many_lines`, `undocumented_unsafe_blocks` ×4, `manual_is_multiple_of`. All paid down
    rather than baselined: the casts through one `px` module with the reason stated once, the two
    long argument lists as values (`BottomSpec`, a rect for the item hint), `overlay_run` split into
    `boot_image` + `bind_optional` + `pump`, and the `SAFETY` notes the four unsafe blocks owed.
  - Landed: the crate in `members` (not in `default-members` — no ordinary build links a Wayland
    host), out of `exclude`, `[lints] workspace = true`, the licence inherited, the pins in the root
    `[workspace.dependencies]`, the private `Cargo.lock` deleted, `scripts/check-parked.sh` cut down
    to the two shims, and the README rewritten against the tree it now describes.
  - **Two crates joined the graph, not zero**, and the number is worth stating because the item
    assumed zero: `smithay-client-toolkit`, `wayland-client`, `wayland-backend`,
    `wayland-protocols`, `raw-window-handle`, `pollster` and `libc` were all already resolved through
    the desktop path, but SKT's feature set also pulls `xkbcommon` 0.7 (the keyboard keymap binding,
    which no other member used) and a second `memmap2` at 0.8 beside the 0.9 the font stack takes.
  - Gate, met: `cargo lint` exits 0 with the crate in `members` (clippy 26, the baseline exactly);
    `cargo test -p riode-platform-wayland` is 19 unit + 2 protocol probes; `cargo check` on it is
    28 s in the warm tree.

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
