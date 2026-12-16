# draw — the canvas tester

A board on the engine as it stands today, reduced to the six things a canvas has to get right: create,
select, move, resize, pan/zoom, reset. Nothing else is on screen — no titlebar, no rail, no text tool —
because the point of this demo is to judge the coordinate space, not a product.

```
direnv exec . cargo run -p draw                    # the window
direnv exec . cargo run -p draw --bin draw_probe   # headless: the whole loop, asserted
direnv exec . cargo run -p draw --bin draw_paths   # the shape catalogue parses
```

The toolbar's marks are 1.5-unit pens in a 24-unit drawing, so at one device pixel per point a pen is
barely wider than a pixel. The frame bakes a mark that small into **exact area coverage** — the same
analytic rasterizer text goes through — and draws it as one tinted atlas quad, so a mark is a stroke
rather than one or two whole pixels. `tests/geometry_coverage.rs` holds the number: 102.5% of the
stroke's area, worst pixel inside 0.34, against 143.7% and 0.47 when the same frame stamped triangles.

## What it does

| Where | What |
| :-- | :-- |
| the shape button (bottom centre) | opens the card of marks; a mark lands at the middle of the board |
| a shape | click to select; drag to move it in world units |
| a corner handle | drag to resize, with the opposite corner holding still |
| empty board | click to deselect |
| the board | drag to pan, wheel to zoom at the pointer, shift+wheel to pan |
| `−` / `+` | one 1.25 step, anchored on the viewport's centre |
| the focus mark | puts the world origin back in the middle of the board at 100 % |
| the bin | empties the board *and* resets the view |

## What it deliberately does not have

Text on the canvas, a sidebar, a titlebar, layers, grouping, undo, filtering, minimaps, and every tool
that is not a shape. The canvas implementation is not finished, so the demo is the *core*: if a
feature is missing it is because the engine does not have it yet, not because the demo left it out.

The board is a `<plane camera=camera>`. `Camera` is the real `foundation::Camera` (f64 origin, `f32`
zoom, `zoom_at` taking the camera it replaces so notches compose) and the plane projects the subtree
with it, so `world.rs` states *what* space its children are in rather than writing a matrix. The grid
and the selection still derive from the camera in child segments, and shapes are still placed with
`f32` `left`/`top` — world-unit placement on `<node>`, and the view that answers "where on screen", are
not engine surface yet. Nothing is virtualised: every shape is mounted, and the dot grid is a new
mask value whenever the camera moves (two uniform lanes of it, not a thousand subpaths).

## Where the pieces are

| File | Responsibility |
| :-- | :-- |
| `view.rs` | the page and every signal the demo owns |
| `board.rs` | the input that moves the camera, the shapes and the selection; the layer composition |
| `world.rs` | the world transform and every shape placed in world units |
| `grid.rs` | the dot lattice, as one `dots(…)` surface over the viewport |
| `selection.rs` | the ring and the four resize handles over the selected shape |
| `edit.rs` | the editing arithmetic — a corner, the corner that anchors it, the box between them |
| `controls.rs` | the zoom bar and the button that opens the picker |
| `picker.rs` | the card of marks |
| `shapes.rs` | the fifteen-mark catalogue, each mark one coverage chain |
| `icons.rs` | the five chrome marks, named while compiling and drawn through `<Icon>` |
| `chrome.rs` | the palette, the icon button, the pill, the card shadow |
| `probe.rs` | headless smoke test: mounts, creates, moves, resizes, zooms, hovers, clears, reloads |
| `paths.rs` | the silhouette gate: every mark in the catalogue builds its stage chain (an icon is a compile error instead) |

## Seven rules this demo learned the hard way

- **Lists are the DSL's `for`, not a hand-built `ChildSegment`.** `for (index, shape) in shapes
  key={|s: &Placed| s.id}` is the reactive keyed list: it names each row's scope, namespaces the row's
  element keys, and patches the rows whose identity survived instead of rebuilding the list. The
  hand-rolled `ChildSegment::Dynamic` this file used to carry did none of that — it re-created every
  row on every write, which is also why the board hitched when a shape was added. Key by the shape's
  own id: by position, a shape that leaves hands its state to its neighbour; by position *value*, a
  drag re-keys the row ten times a second.
- **A row that leaves the tree must not own hook state.** `if picker.get()` between children is a flow
  node, and its subtree is rebuilt without re-creating what is already painted; a `use_signal` owned
  inside the card is a slot disposed while its cells still read the handle (`stale SignalId`). The
  page owns the hover index, and the card is a pure function of it.
- **A layer derives from signals, never from a resolved box.** `ElementRef::rect()` reads a snapshot
  the reactive graph does not track, so a layer that reads it subscribes to nothing: the dot grid
  asked for the board's box on the first build, got `None` because layout had not run, and stayed
  empty for the life of the window. The grid reads the camera and `use_window_size()` instead, and is
  right on the first frame.
- **A grid is coverage, not geometry.** At a 26-point pitch a 1400 × 900 window holds ~1 400 dots. As
  nodes they sat in the same chunk as the shapes, so every shape change re-stamped all of them — the
  hitch on `+`; as one `PathData` of two-point squares it was one drawing that still re-tessellated
  on every camera move, and its dots had to be snapped onto whole pixels because a fractional square
  antialiases into four grey corners. `grid::lattice` now hands `dots(pitch, radius, phase)` to a
  masked surface: the pitch is the projected world step, the phase is the projected world origin, and
  a pan writes two uniforms. The dots are round and sub-pixel-smooth, and the grid costs one quad at
  any zoom.
- **A 24-point mark is drawn in a 24-point box, or not at all.** Hugeicons authors every icon in a
  24-unit box with a 1.5 stroke, and a `<vec>` paints in path units: at one unit per point the stroke
  is exactly 1.5 and the geometry lands on integers. Handing a mark `size * 0.58` resamples it to 0.68
  units per point, and a 1.5-point stroke on a fractional offset is the grey mush the chrome used to
  show. The button is even points larger on each side, and the inset stays integral.
- **A mark is a document, not a path tree.** The chrome used to re-type Hugeicons' geometry, hand-
  converting `circle`/`rect`/`line` into cubics with the 0.5523 handle factor, and every such
  conversion was a second source of truth for someone else's art — the reason the toolbar was never
  quite the icon. `<Icon i="minus-sign" />` resolves the name while this crate compiles and hands the
  vendor's own bytes to `<svg>`, so what is painted is the file. The parser takes `A` as well now, so
  even an arc needs no converting.
- **A subtree that a flow node re-evaluates must not own hook state.** `if picker.get()` between
  children is a flow node, and its subtree is rebuilt without re-creating what is already painted; a
  `use_signal` owned inside the card is a slot disposed while its cells still read the handle
  (`stale SignalId`). The page owns the hover index, and the card is a pure function of it.
- **A silhouette is coverage, not geometry.** A shape is one quad whose fragment shader holds its
  outline: a mask stage measures distance to an edge and the engine turns that into area, at exactly
  one device pixel of ramp at any zoom. Nothing about a shape is on the CPU, so a camera move uploads
  nothing, and a corner written in percent is already relative to the box the shape is being dragged
  to. This is what the `fit` transform, the 100-unit `d` strings and the per-frame retessellation used
  to do — and the fifteen marks cost fifteen quads, not fifteen polylines.
- **A `<vec>` still paints in its own units; the box only sizes its ink.** The wgpu sink tessellates a
  path in path coordinates and applies the node's transform, whatever the leaf's header says — which is
  right for a document that has an author's own coordinates (an icon's 24-unit box) and wrong for a
  shape that must fill a box the user drags. That is why the catalogue left the path pipeline, and why
  every icon is still drawn in the box its author drew it in. The demo has no `<vec>` left: an icon is
  a vendor document (`<Icon>`, `<svg>`), and everything the board itself draws is coverage.
- **A group's linear transform is applied about its box centre** (`LayoutNode::effective_transform`),
  not its origin: a `scale` on a full-bleed `w × h` carrier is `T(c)·S·T(−c)` with `c = (w/2, h/2)`,
  so a matrix written by hand lands everything `c·(1 − zoom)` off — invisible at 100 %, drifting
  further the more you zoom. The demo cancelled it itself until `Camera::plane_transform` took the
  arithmetic over, and that is the whole reason a plane carries a camera instead of a `transform`: the
  correction needs the box, which only layout knows. The projection carrier also has to be full-bleed
  either way — a zero-sized carrier is culled before it emits a path at all.
