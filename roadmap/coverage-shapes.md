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
  - Where: `foundation/layer_paint.rs::requires_isolation` does not look at `mask`; the decision that
    consumes it is `pipeline/compile/hierarchy.rs::layer_decision`. The rule to add is "a mask on a node
    with children isolates", decided by the tree, not by a flag on the prop.
  - Gate: a probe over the compiled scene — a `<g mask>` with a child emits an isolated layer and its
    cut lands in the composite phase; the same mask on a childless `<g fill=>` stays in-pass and emits
    no layer at all, which is the zero-cost half the canvas depends on.
  - Leaves: whether a mask *also* cuts a group's own fill when it isolates. Both answers are defensible
    and the picture differs; the item lands the isolation and names the answer it chose.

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
