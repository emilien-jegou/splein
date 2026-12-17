# The plane — a projected coordinate space

`<plane>` projects its subtree; everything outside it keeps ordinary DSL semantics, so screen-space
chrome is a *sibling* and there is no escape attribute. It owns a camera, a clip and optional
navigation, and it owns no items, no document and no mount policy — mounting what is visible is
`canvas-window.md`.

The decided surface, the refused props (`zoom_levels=`, `settle=`, `quality=`) and the reasoning are in
`canvas-research.md` at the repository root; this repo does not track that working note, so the
decisions that still constrain an item are restated on it. What they are, in one place: the camera's
`origin` is the **viewport corner** (which is what makes `Camera::IDENTITY` the identity and lets a
static plane agree with ordinary layout); clamping is resolved per plane and never written back, so two
planes may share one camera with different bounds; `x`/`y` are pose on `<g>` and placement on `<node>`,
which is a build-time diagnostic because the two are indistinguishable by type; and nothing that writes
the camera may read `PlaneView`.

The value layer landed: `foundation/{camera,world}.rs` hold `Camera`, `WorldPoint`, `WorldRect`,
zoom-at-cursor, composed zooms and the f64 rebase, with 12 tests.

`examples/draw` is the visual gate for every item below, and each landing deletes a piece of it.
`<plane>` and `<node>` landed: the board *is* a plane, `use_camera` owns the camera, `world::projection`
and its `use_window_size()` memo are gone, and a shape is `<node x= y= w= h=>` in world units instead
of a `<g>` with four `as f32` casts. What the demo still does by hand is the conversion half — every
answer to "where on screen" goes through the camera and the board ref, which is `PlaneView`. The
demo's probe asserts the geometry while the developer judges the picture.

## p1

- [ ] 🧭 **The `x`/`y` diagnostic: pose where placement was meant** — a warning when `x=`/`y=` are written
  on a tag that is not `<node>` **inside a plane**, where they are pose and mean something else.
  - Why: `<node>` landed, so the two spellings now exist side by side and only this warning separates
    them. Inside a plane a `<g x={…}>` translates a box inside a slot nobody states, and it looks
    exactly like the placement beside it. The trap is worse than before the tag existed, because there
    used to be nothing else to confuse it with.
  - What landed: `x`/`y` on `<node>` are `f64` placement, spent by the plane's rebase
    (`Camera::rebase`, `REBASE_QUANTUM`); `w`/`h` take a world `f64`; `<node>` is `Absolute` by
    construction. A node at world 10⁸ lands within half a pixel, which is the gate the `<plane>` item
    handed over. `examples/draw`'s shapes are `<node x= y= w= h=>` and the probe's geometry is
    unchanged.
  - Where: the lowering's attribute loop (`crates/primitives/macros/src/engine/generic.rs`), which
    needs the enclosing tag threaded into its context; `tags::world_placement_tag` is the predicate it
    asks.
  - Gate: the warning fires on `<g x={…}>` inside a `<plane>` and stays quiet on `<node>`, on a `<g>`
    outside a plane, and on `<node x=…>` itself.
  - Leaves: a **live** world placement (`x={signal}` in a row that is not rebuilt) does not exist —
    `world_x` takes an `f64`, so the spelling is a compile error rather than a silently dropped prop.
    That is the next item of this kind, not part of this one.

- [ ] 🧭 **`PlaneView`, `ViewRef`, and the reads that replace hand conversion** — a plane publishes its
  resolved projection once per frame, post layout; `bind_view=` attaches a `ViewRef`, `use_view()`
  creates one, and `plane_view()`, `camera()` and `camera_controller()` read the enclosing plane.
  - Why: today every consumer converts through the camera itself and a board ref — the demo's
    `selection.rs`, `grid.rs` and zoom bar each do it — and three wheel events in one frame each derive
    from a resolved snapshot instead of composing.
  - Where: `crates/core/riode-core/src/dsl/` (publication, `ViewRef`), `reactive/hooks.rs`,
    `primitives/src/group/` for `bind_view=`.
  - Gate: a `ViewRef` reads `None` before the first layout and its publication never re-enters layout;
    three 1.1× notches inside one frame compose to 1.331×; a probe reads a node's window rect through
    the view at 2× zoom within half a pixel.
  - Needs: landed — `<plane>`.

  ```rust
  // before — each layer inverts the camera itself, and needs the board's box to do it
  let p = camera.get().to_viewport(spot.at(&shape));

  // after — the plane's view answers in window coordinates
  let p = plane_view().world_to_window(spot.at(&shape));
  ```

- [ ] 🧭 **`Navigation` and `PanGestures`** — the plane's optional input behaviour: wheel and pinch zoom
  anchored at the pointer, drag to pan, keyboard shortcuts only for keys no focused descendant stopped
  (`Propagation::Stop`), and a tab stop only when the navigation carries keyboard capability.
  - Why: every app writes the same handlers and gets the composition rule wrong. The demo's `board.rs`
    is that code, including the `pan_from` snapshot that a real composition rule does not need.
  - Where: `crates/primitives/src/group/` (the prop, the router wiring), `input/router.rs` for the
    focused-descendant rule.
  - Gate: the demo pans and zooms identically before and after `board.rs`'s wheel and drag closures are
    deleted; a text input inside a plane keeps its own keys.
  - Needs: `PlaneView` (the pointer anchor is a `window_to_viewport`, which is the view's), **and a
    conditional ticker.** An edge crawl that keeps panning while the pointer is parked needs frames
    while it runs, and the two wake sources an app has are `use_interval` — which never sleeps, so a
    zero period pins the loop at full speed — and a spring, which settles. `reactive/ticker.rs` already
    answers `is_active()` per ticker, which is exactly the predicate; what is missing is the hook that
    registers one whose activity is a signal (`use_ticker(active, advance)`).
  - Landed in the demo, and this item is the engine absorbing it: `examples/draw/world.rs` now splits
    the wheel the way the platform means it (`precise` → pan, `ctrl` → zoom), anchors a pinch at its
    centroid while panning by its delta, and crawls the camera from the board's edges during a shape
    drag; `examples/draw/zoom.rs` is the handle wheel, pinch and buttons share — a compounding target
    on a spring with the anchor as state, so a fourth `+` press stays on the curve the first began
    instead of restarting from wherever the last one had reached. The crawl advances per pointer
    event, which is the gap above and not a shortcut: nothing else wakes the loop.

  ```rust
  // before — the app keeps a camera snapshot per gesture so a step does not accumulate
  let pan_from = use_signal(None::<Camera>);
  on:drag-start={move |_| pan_from.set(Some(camera.get()))}
  on:drag-step={move |e| if let Some(from) = pan_from.get() { camera.set(panned(from, e.delta)) }}

  // after — behaviour, not handlers
  <plane camera=camera navigation=Navigation::EDITOR>
  ```

- [ ] 🧭 **Camera clamping: `bounds=`, `zoom_min=`, `zoom_max=`, `on:camera`** — resolved when the plane
  derives its view and never written back to the signal; an app that wants to commit a clamped camera
  does it in `on:camera`.
  - Why: clamping through the signal is what makes two planes on one camera fight, and a write from a
    resolved snapshot loses the event that caused it.
  - Where: `primitives/src/group/`, the plane's `PlaneView` derivation.
  - Gate: two planes share one camera with different bounds and neither writes to it; the demo floors its
    zoom at 5 % and 800 % and its percentage label reads the clamped camera.
  - Needs: `PlaneView`.

  ```rust
  // before — every handler that writes the camera repeats the same floor
  let zoomed = camera.get().zoom_at(centre(), 1.25);
  camera.set(zoomed.with_zoom(zoomed.zoom.clamp(0.05, 8.0)));

  // after — the plane resolves the clamp, and the signal keeps what the app wrote
  <plane camera=camera zoom_min=0.05 zoom_max=8.0 bounds={doc.extent()}>
  ```

## p2

- [ ] 🧭 **Project world rects for the three readers that assume window rects** — a `<node>`'s absolute
  rect is a *world* rect. Paint and hit both compose the camera for what is *inside* a plane
  (`input/hit.rs`), but the
  accessibility rect projection (`a11y/tree.rs`), `popup` anchoring through `anchor=`/`within={Boundary}`
  (`dsl/popup.rs`) and the drag ghost under `use_drag_out` all read absolute rects as window rects.
  - Why: today a tooltip on a node inside a 200 % plane is wrong by the zoom factor, and it is the most
    likely user-visible defect this design creates.
  - Where: `a11y/tree.rs`, `dsl/popup.rs`, `dsl/element_ref.rs`, `input/selection.rs`.
  - Gate: a headless probe places a node at world 1e8 under a 2× camera and reads the popup anchor, the
    a11y rect and the drag ghost rect back in window coordinates, each within half a pixel. The demo
    gains a label inside its plane so the same claim has a picture.
  - Needs: landed — `<plane>`.

- [ ] 🐛 **A plane paints its own surface through its own camera** — the projection is pushed into
  the scene before the node's *own* paint (`pipeline/compile/emit.rs`, `enter_node_frame`), so a
  `<plane fill=…>` draws a box that pans and zooms with the world it holds. Hit testing answers the
  opposite since the box is stated in layout space (`LayoutNode::own_transform`, `input/hit.rs`), so
  the two disagree: a filled plane is clickable where it is and painted where its world has travelled.
  - Why: the `camera` prop's own contract is "the camera this box projects its **children** with", and
    a background that slides out from under its frame is the first thing an app author puts on a plane.
    Nothing in `examples/draw` or the benches paints a plane, which is why this survived: every gate
    looks at shapes *inside* one.
  - Where: `pipeline/compile/emit.rs` (`enter_node_frame`/`exit_node_frame`), and whatever consumes
    `NodeLayer::rect`/`extent` there.
  - Gate: a scene-level test compiles a plane that states `fill=` and asserts the own surface is
    emitted inside `own_transform` with the projection pushed after it, and the children still arrive
    projected; `pipeline/damage.rs`'s `assert_untouched` stays green for the same tree.
  - Not done with the hit fix (2026-12-31) because the split is not a move of one command: the two
    matrices are centre-corrected separately (`about_centre`), and `A_c·B_c ≠ (A·B)_c` in general, so
    getting the offsets right needs the box to be laid out and seen. `hit.rs` was the half whose
    answer is derivable without a frame on screen.

- [ ] 🐛 **A resize under a zoomed-out camera scales a projected shape back up** — place a square,
  zoom out (one `zoom-out` click), then resize the window: the square draws larger, at roughly the
  zoom-1 size, while its selection ring — which the demo derives from the camera in screen space —
  stays at the zoomed size. A pan restores it, so nothing is recompiled until something dirties.
  - Evidence: the *core* side is right. `draw_probe`'s zoom-out-then-`Engine::resize` step reads the
    shape's projected rect back as 260x250 before and 260x250 after, every scene chunk's bounds
    follow the new viewport (1200 -> 900), and every `SceneChunk::placement` is identity — the
    camera is baked into the commands, and the commands are fresh. So the disagreement is between
    the scene and the pixels, in the wgpu engine's viewport-dependent half.
  - Suspects, in order: the layer target's `device_extent` (`renderer/layers.rs::LayerTarget`, whose
    `position / device_extent` normalisation rescales everything inside a layer); the retained
    composite (`layers/retained.rs`); and the ortho uniform upload, whose shadow `Renderer::resize`
    clears on purpose. `Renderer::resize` does clear `chunks` and `layers`, so a cache that survives
    the resize is the thing to find.
  - Gate: extend the probe with the resize step (it is written and was read back as correct at the
    scene level), then a renderer-side readback of the layer target's extents against the scene
    bounds for the same frame, both within half a pixel.
- [ ] ⌨️ **Touchpad pinch needs a winit that speaks the gesture protocol** — `on:pinch` exists and
  is wired (`examples/draw/world.rs`), but it is fed by multi-touch *pointer* events. A touchpad
  pinch arrives as `zwp_pointer_gesture_pinch_v1` and never as pointer events.
  - Verified: winit 0.29.15 exposes `TouchpadMagnify` **macOS only**; 0.30.13 has `PinchGesture` in
    the event enum but no Linux backend; only **0.31.0-beta.4/5** implements
    `zwp_pointer_gesture_pinch_v1` (`winit-wayland/src/seat/pointer/pointer_gesture.rs`).
  - Migration facts: 4 manifests pin `winit = "0.29"` (`riode-core`, `riode-inspector`,
    `riode-engine-wgpu`, `riode-bench`), 27 direct `winit::` paths, and 0.31 **drops the `rwh_06`
    feature** (raw-window-handle is unconditional there) while keeping `x11`/`wayland`. Resolution
    against beta.4 fails on exactly that feature, so the bump is: drop `rwh_06`, add the version,
    then fix the event-enum deltas and wire `PinchGesture` into `InputEvent`.
  - Verified here against the running compositor: Hyprland advertises **`zwp_pointer_gestures_v1`
    v3** (probed with a throwaway `wayland-client` registry dump, 74 globals). So the gesture reaches
    clients; the client side is what is missing.
  - Measured break, from bumping all four manifests to `0.31.0-beta.5` and checking `riode-core
    --features desktop`: **25 errors, 15 of them in three files** — `runner/winit_input.rs` (8),
    `runner/winit_host.rs` (5), `runner/winit_surface.rs` (2). What breaks: `winit::event::Event` is
    gone (one unified event enum), `EventLoop`/`EventLoopProxy` are no longer generic,
    `WindowBuilder` is removed, `window::{CursorIcon, Fullscreen, Icon}` moved out of `window`, and
    `ActiveEventLoop` replaces `EventLoopWindowTarget`. Needs its own change, not a bump.

- [ ] 📊 **Finish the precision assertion** — the rebase is already pinned at one point
  (`camera_tests::the_world_origin_keeps_f32_output_at_pixel_precision`: world 1e8, zoom 8, a 0.05-unit
  move staying distinct). What is owed is the sweep — world extent to 1e9 across zoom and device ratio,
  bounding world-to-screen error — and the claim that a camera move of a million units reindexes nothing.
  - Why: `f32` spacing at world 1e8 is 8 units, so a document there cannot express adjacent positions if
    any coordinate outside the camera carries the magnitude. One pinned point is not the bound.
  - Where: `foundation/{camera_tests.rs,world_tests.rs}`, `renderer/buffers/uniforms.rs` for the last cast.
  - Gate: the sweep test, and a probe that moves the camera by 1e6 units and reads an unchanged node count.

- [ ] 🔬 **Picking: the one place a spatial index may still be worth it** — render visibility left this
  file: a window asks the app's `ItemSet` what is inside (`canvas-window.md`), so the walk that remains
  is hit testing, which is painter-ordered with no index (`input/hit.rs`).
  - Why: a large plane answers a pointer by walking layers in reverse paint order, and it must keep
    painter order, nested clips and `Propagation::Stop` intact if it stops doing that.
  - Where: `input/hit.rs`, `tree/arena.rs`; a conservative world-bounds candidate set if a crossover is
    measured.
  - Gate: compare query and maintenance cost against linear traversal for sparse, clustered, overlapping
    and moving items, with conservative bounds under nested transforms and clips; adopt an index only
    where the crossover is measured, and only after `<plane>` and `<node>` give it a coordinate space.

## p3

- [ ] 🔬 **Evaluate hierarchical and semantic LOD [L]** — compare per-item geometric simplification,
  subtree aggregation and app-supplied semantic proxies. Keep semantic omission opt-in; never silently
  remove text, controls or accessibility content. Include opacity, overdraw and transparent content in
  the visibility/error model.
  - Why: screen-space size can justify a simpler representation, but overlap and transparency make
    element count or area alone an unsafe proxy for visual contribution.
  - Where: the plane's context, `scene/`, `pipeline/compile/hierarchy.rs`, the effect and layer passes.
  - Gate: a workload establishes projected-error and overdraw thresholds, transition stability,
    accessibility behaviour and the memory/cost crossover against full detail. The hook the app needs
    already has a name: `plane_view().effective_scale()`.
  - Needs: the plane, the raster-level counter (`canvas-window.md`) and the baselines.

- [ ] 🔬 **Evaluate tiled multiresolution caches and asynchronous refinement [L]** — compare bounded
  world-space tiles, resolution pyramids, low-resolution fallback and background refinement with the
  existing retained chunks and layers. Specify eviction and recovery when predictions miss.
  - Why: one huge raster target is not viable for an unbounded scene, while a pyramid multiplies memory
    and introduces seams, stale content and synchronisation work.
  - Where: `scene/{scene_image,chunk,tiles}.rs`, wgpu `renderer/{layers,scene_build,scroll}` and upload.
  - Gate: pan/zoom measurements report resident bytes, cache hit rate, refinement latency and fallback
    quality; damage, seams, invalidation and pressure eviction are checked against a full redraw.
  - Needs: the plane, the baselines, and `render-architecture.md`'s resource budgets.
