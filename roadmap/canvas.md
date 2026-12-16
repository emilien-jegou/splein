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

`examples/draw` is the visual gate for every item below. It hand-rolls the camera today — `world::projection`,
the centre term the engine's transform forces, the `use_window_size()` read, its own wheel and pan, and
its own conversions — so each landing deletes a piece of the demo, and the demo's probe asserts the
geometry while the developer judges the picture.

## p1

- [ ] 🧭 **`<plane>`: a projected subtree** — the tag, `camera=` taking a binding (owned, `Fixed` over a
  `Prop<Camera>`, or `Writable` over a `Signal<Camera>`), `use_camera(initial)` for the owned case, and
  the projection written by the compile pass — which is where the node's box is known, so the centre
  term `LayoutNode::effective_transform` adds is absorbed by the engine instead of by every app.
  - Why: nothing can be projected without it, and today each app re-derives the matrix and corrects it
    by hand. `examples/draw` carries exactly that workaround in `world.rs`.
  - Where: `crates/primitives/src/group/` (tag and props), the vocabulary table,
    `dsl/{container_def,placement}.rs`, `reactive/hooks.rs` (`use_camera`), the transform the camera
    writes in `pipeline/compile/`.
  - Gate: a headless probe places a node at world 1e8 and reads its viewport rect within half a pixel; a
    static plane with `Camera::IDENTITY` puts a child exactly where ordinary layout would; the demo's
    probe (`draw_probe`) still reports the same board, shape and selection boxes after
    `world::projection` is deleted. The eye judges the picture, not the numbers.
  - Needs: landed — the value layer.

  ```rust
  // before — the app owns the matrix, and the centre correction the engine forces
  let transform = use_memo(move || {
      let view = use_window_size().get();
      projection(camera.get(), (view.w, view.h))
  });
  <g key="world" absolute w="fill" h="fill" transform=transform>

  // after — the plane projects what is inside it
  <plane camera=camera>
  ```

- [ ] 🧭 **`<node>`: `f64` world placement, and the `x`/`y` diagnostic** — a container whose `x`/`y` are
  world placement in `f64`, rebased toward the camera before layout sees it so no `f32` in the tree
  carries a world magnitude; and the build-time diagnostic that warns when `x`/`y` are written on a
  non-`<node>` inside a plane.
  - Why: `left`/`top` take a `Coord`, which is an `f32` reading, so a world coordinate cannot ride them;
    and a `<g x=…>` inside a plane silently means pose, which is the one mistake the type cannot catch.
  - Where: `crates/primitives/src/group/` (a second tag), `dsl/{container_def,placement}.rs`,
    `props/table.rs` for the diagnostic's gate.
  - Gate: `<node x y w h>` lands where `<g absolute left top w h>` did, to half a pixel; the diagnostic
    fires on `<g x={…}>` inside a plane and stays quiet on `<node>`.
  - Needs: `<plane>`.

  ```rust
  // before — a screen-space box holding a world position, cast down to f32 at build
  <g key="mark" absolute left={shape.x as f32} top={shape.y as f32} w={shape.w as f32} h={shape.h as f32}>

  // after — the row's own placement, in world units
  <node x={shape.x} y={shape.y} w={shape.w} h={shape.h}>
  ```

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
  - Needs: `<plane>`.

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
  - Needs: `PlaneView` (the pointer anchor is a `window_to_viewport`, which is the view's).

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
  rect is a *world* rect. Paint and hit already compose the camera (`input/hit.rs`), but the
  accessibility rect projection (`a11y/tree.rs`), `popup` anchoring through `anchor=`/`within={Boundary}`
  (`dsl/popup.rs`) and the drag ghost under `use_drag_out` all read absolute rects as window rects.
  - Why: today a tooltip on a node inside a 200 % plane is wrong by the zoom factor, and it is the most
    likely user-visible defect this design creates.
  - Where: `a11y/tree.rs`, `dsl/popup.rs`, `dsl/element_ref.rs`, `input/selection.rs`.
  - Gate: a headless probe places a node at world 1e8 under a 2× camera and reads the popup anchor, the
    a11y rect and the drag ghost rect back in window coordinates, each within half a pixel. The demo
    gains a label inside its plane so the same claim has a picture.
  - Needs: `<plane>`.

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
