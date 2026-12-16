# Silhouettes as coverage

A shape on a canvas is not geometry until something forces it to be. The engine already owns a
coverage vocabulary — `Mask` is a chain of passes evaluated in the same fragment as the paint it cuts,
so a stage costs no target, no pass and no copy — and a mask's edge is turned into area by
`sdf_coverage`, whose ramp is exactly one device pixel wide at any zoom because its width comes from
the derivative of the distance field. That makes a masked box the cheapest way to draw a silhouette
*and* the sharpest: analytic coverage instead of tessellated triangles, resolution independent, and
nothing on the CPU when the camera moves.

This file is what is left of moving the canvas onto that vocabulary — and the vocabulary itself is
complete: `box(30%)`, `ellipse`, `polygon(…)`, `stroke(…)` and `inset(…)` cover every silhouette the
catalogue has, and a mark that needs two shapes says so with `plus`. The owner's call fixed the
spelling: **`mask=` for every silhouette**, even where `rounded=` or `squircle=` could express the same
shape, because one vocabulary an author has to learn beats three that overlap. Both unit questions that
call raised are answered: a corner is a percentage, in `polygon(…)`'s points and in `box(30%)`'s radius,
while a feather is always a length — an edge width that scaled with the box would be a different edge. What that costs is
stated on the items rather than hidden: a mask is a stage list, so a shape that needs a corner radius
in percent needs a term for it, and a mask on a group with children needs the group to isolate.

Constraints that still bind, so the items stay decidable:

- A silhouette that is two shapes is a **union**, not a new stage: the speech bubble is an
  `inset(…)` body plus a triangular tail, and a stroke is a capsule per segment rather than a body per
  join. Stages answer "what is the distance to this shape"; composition answers everything else.
- A mask is **code, not values**. Its stages are emitted into the module and hashed into the pipeline
  signature (`material_pipeline::hash_mask`), so a shape that varies per instance varies through its
  *uniform lanes*, never through a generated body. That is why `polygon(…)` is one module with the
  corners in lanes and a fixed ceiling of 24.
- The composer passes a pass-uniform struct **one argument per lane** (`lowering::call_with`), so a
  stage's struct cannot have an array member. `ShadowUniforms` is special-cased there and the polygon
  stage spells twelve fields for that reason.
- A corner is a **percentage of the box**, because a mask cuts the box it is attached to and has no
  size of its own. A shape authored in px would keep its size through a resize and a zoom.
- A mask cuts **what the node produced**, and the tree says which: a node that paints only a surface
  is cut in-pass (`MaskCut::Surface`), a node with children opens a layer and is cut over all of it
  (`MaskCut::Content`), and exactly one of the two happens. That answer travels on `BeginLayer`,
  because a mask that opened its own layer has no composite chain for the composer to infer it from.

## p1

- [ ] ⚡ **The lattice as one shader quad** — `grid.rs::lattice` builds ~1 400 subpaths of `PathData` in
  Rust on every camera change and the fill tessellator eats all of them.
  - Why: with the shapes off the path pipeline this is the whole remaining pan cost, and it is also the
    one thing that makes the grid sub-pixel stable at any zoom, which a tessellated lattice is not.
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
