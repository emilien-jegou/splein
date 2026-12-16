# Silhouettes as coverage

A shape on a canvas is not geometry until something forces it to be. The engine already owns a
coverage vocabulary — `Mask` is a chain of passes evaluated in the same fragment as the paint it cuts,
so a stage costs no target, no pass and no copy — and a mask's edge is turned into area by
`sdf_coverage`, whose ramp is exactly one device pixel wide at any zoom because its width comes from
the derivative of the distance field. That makes a masked box the cheapest way to draw a silhouette
*and* the sharpest: analytic coverage instead of tessellated triangles, resolution independent, and
nothing on the CPU when the camera moves.

This file is what is left of moving the canvas onto that vocabulary. The owner's call fixed the
spelling: **`mask=` for every silhouette**, even where `rounded=` or `squircle=` could express the same
shape, because one vocabulary an author has to learn beats three that overlap. What that costs is
stated on the items rather than hidden: a mask is a stage list, so a shape that needs a corner radius
in percent needs a term for it, and a mask on a group with children needs the group to isolate.

Constraints that still bind, so the items stay decidable:

- A mask is **code, not values**. Its stages are emitted into the module and hashed into the pipeline
  signature (`material_pipeline::hash_mask`), so a shape that varies per instance varies through its
  *uniform lanes*, never through a generated body. That is why `polygon(…)` is one module with the
  corners in lanes and a fixed ceiling of 24.
- The composer passes a pass-uniform struct **one argument per lane** (`lowering::call_with`), so a
  stage's struct cannot have an array member. `ShadowUniforms` is special-cased there and the polygon
  stage spells twelve fields for that reason.
- A corner is a **percentage of the box**, because a mask cuts the box it is attached to and has no
  size of its own. A shape authored in px would keep its size through a resize and a zoom.
- `mask=` cuts the node's *surface* when the node has no composite chain, and its *layer* when it has
  one (`compose/composition/masks::phase`). A node with children is on the wrong side of that.

## p1

- [ ] 🐛 **A mask on a group with children must isolate** — `<g mask=…>` around children cuts only the
  group's own surface today, so the children paint at full coverage and the mask is silently half a
  mask.
  - Why: this is the spelling the canvas needs for a clip container — a shape whose children are nested
    inside it — and it is the one thing the coverage vocabulary cannot do yet. Nothing warns: the mask
    is present, the shader runs, and the picture is wrong exactly where a child is.
  - Where: two places, and the second is why this is not a one-liner. `layer_decision`
    (`pipeline/compile/hierarchy.rs`) gains `paint.mask.is_some() && has_children` as a reason to
    isolate — it already takes `node_has_layer` and `has_context_child`, so the child count is the one
    fact to thread. The cut then has to move with it: `compose/composition/masks::phase` picks the
    phase by asking whether `paint.composite` is non-empty, because a composite chain was the only way
    a bundle could reach a layer. A mask-caused layer has no such chain, so the mask would open a layer
    and then cut the *surface* inside it — children still unclipped, which is the same bug one layer
    deeper. The phase fact has to come from the tree, not be inferred from the chain.
  - Decision: the mask cuts **the last thing the node produces**. A node that paints only a surface
    produces a surface, so it is cut in-pass and costs no target — the zero-cost half the canvas
    depends on. A node with children produces a layer, so it is cut at the composite, over the whole
    content, children included. Exactly one phase, never both: cutting twice squares the coverage and
    a partially transparent mask then shows.
  - Options for the phase fact, cheapest first: **(a)** `BeginLayer` already carries the `LayerPaint`
    (`scene/command.rs`), so the command can carry the answer the tree computed, and the engine's
    composer reads it instead of asking the chain; **(b)** a fact on `LayerPaint` — honest, but every
    struct literal in the tree breaks for a flag the tree computes; **(c)** synthesise an identity
    composite pass so the existing "chain non-empty" test answers right — refused, it is a pass that
    exists to tell the composer something the command should say.
  - Gate: a probe over the compiled scene — a `<g mask>` with a child emits `BeginLayer` and the
    composite program contains `mask_cov` while its surface program does not; the same mask on a
    childless `<g fill=>` emits no layer and cuts at the surface. A naga test pins both phase answers
    for one paint, which is the pair that must never disagree.
  - Neighbour: `PushClip` cuts a rect on the axes it states, so there is no *shaped* container clip to
    reach for instead — a masked group is the only form that can clip children to an outline.

- [ ] ⚡ **The catalogue paints as coverage** — nine of `examples/draw`'s fifteen marks are now one masked
  surface each (`ShapeMark` hands a silhouette to `MaskedMark`; `draw_probe` still passes its geometry
  end to end). The six left are the ones a mask cannot state yet: the three stroked marks, `Bubble` and
  `RoundSquare` (their corners are rounded by the artwork), and `Document` (its fold is a line, not an
  edge).
  - Why: `sink::path` tessellates in *device* space (`flatten(positions, &t)`), so the camera is baked
    into the triangles and the cheapest possible move invalidates all geometry. A shape drawn as a
    masked surface is one quad and a uniform: nothing to retessellate, nothing to upload, and its edge
    gets sharper rather than falling apart.
  - Where: `examples/draw/shapes.rs` (`ShapeMark` builds a `PathData` from a 100-unit path string and
    fits it), `board.rs`, `picker.rs`; the marks that stay paths are the ones a path is the right
    answer for.
  - Gate: `draw_probe` counts the board's path ops as well as the chrome's — it does not today, which is
    why the nine that moved are pinned by the probe's geometry rather than by an op count. The other
    half is a pan script's frame cost on `canvas_plane`, which does not exist either (`canvas-window.md`
    owes it). The developer judges the picture; the probe counts the ops.
  - Needs: the polygon stage (landed — `mask="polygon(50% 0%, 100% 38%, …)"`); the container form is
    the item above.

## p2

- [ ] 🧭 **`box(30%)`: a corner radius that follows its box** — `MaskBox`'s radius is logical px, so a
  rounded silhouette pinches as its box grows and blurs as it shrinks.
  - Why: the owner's call makes `mask=` the one silhouette vocabulary, and the one shape it cannot
    express proportionally is the rounded rectangle — the most common shape on a canvas. A percentage
    radius is the same idea the polygon's corners already use, and CSS spells it the same way.
  - Where: `primitives/grammar/src/mask.rs` (`box(radius[, feather])`), `primitives/mask/mod.rs`
    (`MASK_BOX_WGSL` reads `uniforms.x * geo.dpr`).
  - Gate: a grammar test reads `box(30%)`; a naga test compiles the body; the radius tracks the box's
    short side at two sizes, asserted as coverage, not as pixels.
  - Needs: a decision the item settles — whether `box(30%, 8)`'s feather is percent too. It should not
    be: a feather is an edge width, and an edge width that scales is a different edge.

  ```rust
  // before — a box radius is logical px, so the shape is only right at one size
  mask="box(60)"

  // after — and a corner that keeps its proportion, which is what a canvas shape needs
  mask="box(30%)"
  ```

- [ ] 🧭 **A stroke a mask can cut: `line`, `arrow`, `curve`** — three of the catalogue's fifteen marks
  are stroked, and no coverage stage can express a stroke.
  - Why: a stroke has a capsule's distance, not a polygon's, and tessellating a 1.5 px ribbon is exactly
    the case where point-sampling fails (the measurement is in `vector-coverage.md`'s row: 143.7% of the
    area, worst pixel 0.47). A capsule/polyline distance stage answers both the cost and the quality,
    and a cubic stroke is the same stage over a subdivision.
  - Where: `primitives/mask/` gains a stage beside `polygon.rs`; the grammar gains a `stroke(…)` term.
  - Gate: a naga test compiles it; a coverage test holds a 1.5 px stroked line to the ink the vector
    coverage suite demands (100% ±0.5, worst pixel ≤ 0.34), which the tessellated arm does not meet.
  - Needs: the same lane ceiling as `polygon` — a polyline's points are lanes, so a curve's subdivision
    is bounded by the shader, not by the author.

- [ ] ⚡ **The lattice as one shader quad** — `grid.rs::lattice` builds ~1 400 subpaths of `PathData` in
  Rust on every camera change and the fill tessellator eats all of them.
  - Why: after the shapes leave the path pipeline this is the whole remaining pan cost, and it is also
    the one thing that makes the grid sub-pixel stable at any zoom, which a tessellated lattice is not.
  - Where: `examples/draw/grid.rs` builds the lattice; the quad belongs to the plane's own paint, one
    full-bleed surface whose shader draws lines from pitch and offset in the uniform.
  - Gate: the pan script's frame cost on `canvas_plane` falls again, and `draw_probe`'s path-op count
    loses the grid's own op.

## p3

- [ ] 🧱 **A pass-uniform member that is an array** — the composer passes a struct one argument per lane,
  so the natural `array<vec4<f32>, 12>` cannot be a member and the polygon stage spells twelve fields;
  `ShadowUniforms` is special-cased in `call_with` for the same limitation.
  - Why: every future stage with a variable-length parameter pays the same tax in generated source, and
    the special case in the composer is the kind of thing that gets a second copy when a third stage
    needs it.
  - Where: `compose/composition/lowering.rs::call_with` builds one `param(i)` per lane; the framework
    side is `Pass::param_lanes`.
  - Gate: a stage declaring an array member composes, validates, and reads the same lanes the flat
    spelling does — asserted on the emitted WGSL and its uniform block, no picture needed.
