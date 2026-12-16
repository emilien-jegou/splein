# SVG: the engine draws it, not the compiler

**The row this answers, 2026-12-29.** **The owner's verdict: this is critical, and "perfect" is the
target** — not a subset that happens to cover icons. The first half landed 2026-12-30: `<svg>` is
`SvgElement`, the markup ships as a `&'static str` (a file through `include_svg!`, or an inline body
wrapped in the root it cannot state itself), the element parses it once at build, and one `DrawPath`
per shape carries the geometry under the node's box. Nothing rasterizes and the macro crate links no
rasterizer. What remains is the paint vocabulary a document can use and the scene cannot yet draw.

Four things are already true and this plan is built on them:

- **The scene can draw a path.** `<vec>` stamps one `SceneCommand::DrawPath { rect, path, fill, stroke }`
  (`primitives/src/vector.rs:53`), tessellated by `foundation/path/triangulate.rs`. A multi-shape SVG is
  that command repeated — no new scene op, no rasterizer.
- **The path parser takes file text as written.** `A` (arc) was refused by name until 2026-12-29; it now
  converts by the spec's own route (`foundation/path/parse.rs::arc_to`).
- **The parse exists.** `crates/core/riode-svg` flattens a document to `SvgTree { width, height,
  shapes }` — `usvg` for the parse (text and font discovery off), our own types at the boundary, one
  `SvgShape` per painted path in paint order, each already through the parser's accumulated
  `abs_transform`, every stroke length through the same transform's `extent()`.
- **The element measured it.** `primitives/src/svg.rs` paints a document in a 24-pt box and in a
  96-pt one with the geometry *and* the pen scaled fourfold, so the picture is identical at both
  sizes — `svg_tests::a_bigger_box_draws_the_same_picture_bigger`, through the built leaf. A bitmap
  could not answer that test at all.

## p1

- [ ] 🧭 **A round join** — `PathStroke` gains `join: Join { Miter, Round, Bevel }`, and the tessellator
  draws a round join as a fan at the vertex, keeping the mitre-with-bevel default.
  - Why: Hugeicons draws every mark with `stroke-linejoin="round"`; mitred corners are the visible
    difference between a vendor's icon and a copy of it, and the tree can currently only mitre. Found
    by reading the tessellator for this plan, not by looking at a screenshot.
  - Where: `foundation/path/mod.rs` (the value), `foundation/path/triangulate.rs` (the geometry, beside
    `cap_ends`, which already draws a fan), the stroke grammar for the attribute spelling, and
    `riode-svg`'s `stroke_of` to carry it.
  - Gate: a 90° corner at width 2 with `join=round` covers the corner at half a width from the vertex
    and not at the mitre's reach — a triangulated extent, not an eyeball; plus the plus sign in the
    demo, whose four junctions are the whole mark.

## p2

- [ ] 🧭 **A group's `opacity`** — `opacity=` on a `<g>` or a shape is dropped by the flattening, which
  reads the fill's and the stroke's own opacity but never the group's.
  - Why: a document that fades a layer paints it at full strength, and folding the number into each
    shape's alpha instead would be wrong in the other direction: two overlapping shapes at 0.5 as a
    *group* composite once, and as two shapes composite twice.
  - Note: `usvg` keeps it on the `Group`, which is why the flat list cannot carry it — the honest fix
    is an opacity on the ops a group scoped, i.e. the same layer capability a box's `opacity=` has.
  - Where: `riode-svg` (the walk, and a group on the shape list), `scene/command.rs` and the sink.
  - Gate: a two-shape group at `opacity="0.5"` paints the same pixels as the same group baked into
    one path at half alpha (a probe samples the overlap), and one shape at 0.5 is half alpha.
  - Needs: `<svg>` — landed.
  - Landed already: an element's `tint` is what `currentColor` resolves to
    (`SvgTree::parse_tinted`), and a shape's own `opacity` folds into its colour's alpha.

- [ ] 🧭 **Gradients as a paint** — `linearGradient`/`radialGradient` resolved to a paint the scene can
  carry, for paths *and* boxes, since it is one capability and not two.
  - Why: "perfect" includes the files that use them, and `usvg` already hands us the stops, the matrix
    and the spread method — what is missing is `SceneCommand`'s paint, which takes one solid colour.
  - Where: `scene/command.rs` (`DrawPath`'s fill/stroke becoming a paint), the wgpu sink's path
    pipeline, `image-fill.md`'s surface for the box half, `riode-svg`'s `colour_of`.
  - Gate: a two-stop gradient paints a measurable ramp across its box (a probe reads the two ends);
    a `userSpaceOnUse` gradient under a rotated `<g>` lands where the file says.
  - Needs: `<svg>`, and the paint decision filed in `render-architecture.md`.

- [ ] 🧭 **Clip paths and masks** — `clipPath` and `mask` reaching the scene as a clip on the ops they
  scope, with the parse already done.
  - Why: an icon set that draws a shape and clips it is common enough that dropping the clip is a wrong
    picture, not a missing feature — and it is silently wrong today.
  - Where: `scene/command.rs` (a clip on a path op), the sink's scissor/stencil path,
    `render-architecture.md` for the surface, `riode-svg` for the tree walk.
  - Gate: a clipped shape paints nothing outside its clip (a probe samples two points, one each side);
    a mask with a fading stop fades the ink.
  - Needs: `<svg>`, and the clip capability named in `render-architecture.md`.

- [ ] 📊 **What an icon page costs** — one `DrawPath` per shape means an icon bar is dozens of ops where
  a baked bitmap was one; measure a 40-icon page and record the numbers here before deciding whether the
  batching lane should see paths.
  - Why: the honest counter-argument to this whole plan is op count, and it should be a number rather
    than a hunch. A path op is tessellated only when its chunk is re-emitted, so the guess is "cheap
    until it moves" — exactly what the bench exists to replace.
  - Where: `bench/` (a workload beside the others), `frame.draw_calls` / `frame.compile_ns`.
  - Gate: a 40-icon page's `draw_calls` and per-frame cost, recorded on this item.
  - Needs: `<svg>`, the raster-free path.

- [ ] 🧭 **`src=` from disk at runtime** — the same tree, loaded and cached at runtime, for a document
  that is not compiled in.
  - Why: a plugin or a theme supplies its icons after the compile; `include_svg!` cannot.
  - Where: `primitives/src/svg.rs` (`src=` behind the `svg` feature), an asset cache beside the image
    task.
  - Gate: a `src=` icon paints the same ops as the inline one for the same file; a missing file is a
    diagnostic and an empty box, not a panic.
  - Needs: `<svg>`.

- [ ] 🧭 **A document's ink reach** — the leaf reports no reach, so the outboard half of every stroke is
  outside the node's bounds, and a partial repaint's scissor is the bounds.
  - Why: a stroke ribbon is centred on its path, so half of it is always outside; a mark that touches
    its own `viewBox` edge loses that half on every frame that repaints partially, which is the class
    of defect `PathStroke::ink_reach` was added for on `<vec>`.
  - Note: the number needs the *pen* (a document length) and the *scale* (a fact about the box), and
    `PrimitiveShape::ink_reach` receives neither a box nor a scale. The fix is the trait's, not this
    leaf's: a reach that can see the box.
  - Where: `core/src/tree/kind.rs` (the trait signature), `primitives/src/svg.rs` (the answer),
    every leaf that already answers 0.
  - Gate: an icon whose path rides its own edge paints the same pixels after a partial repaint as
    after a full one — the damage rect covers the painted extent, measured on the scene, not the eye.

- [PENDING] 🧭 **`fill=none` as an absence** — `SceneCommand::DrawPath.fill` is a `Color`, so a shape
  the file leaves unfilled paints a *transparent* fill: it tessellates, it costs an op, and it is a
  paint that covers nothing.
  - Why: an icon set is mostly strokes; today each of those shapes pays for a fill pass that draws
    nothing. The type says `Color`, so the leaf cannot say "no fill" even though the parse can.
  - Where: `scene/command.rs` (`fill: Option<Color>`), every sink that reads it, `primitives/src/svg.rs`
    (the `unwrap_or(TRANSPARENT)` goes away), and `<vec>`, whose `fill` is a paint on a box.
  - Gate: a stroke-only document emits **zero** fill rasterizations and paints the same pixels; a
    path with both keeps both.
  - Needs: the owner's sign-off — it changes a scene command every sink reads, which is a shared
    surface rather than this feature's own.

- [ ] 🧭 **A pen that is not round** — a stroke width is one number, so a non-uniform `scale` or a skew
  (which turns a round pen into an ellipse) is approximated by the square root of the area scale.
  - Why: `<g transform="scale(4 1)">` around a stroked path is legal SVG, and the approximation is
    close for a mild scale and visibly wrong for a strong one — the mark keeps a pen too thin across
    the axis the transform stretched.
  - Where: `riode-svg::stroke_of` (where the approximation is stated), `PathStroke` (which would carry
    a second width), the tessellator (an elliptical join), or — the exact route — a per-op transform
    on the path command.
  - Gate: a `scale(4 1)` stroke covers the ellipse the file asks for: the triangulated ribbon's extent
    across the unstretched axis is `width`, across the stretched one `width × 4`.

## Deferred, with the reason

- [!] **Filters** (`feGaussianBlur`, `feColorMatrix`, …) — a filter graph is a renderer pass compile:
  it needs render targets, a pass description per primitive and a cache keyed by it. `blur=` on a box is
  the one primitive the tree has, and it is one op; taking the graph on means owning a second scheduler.
  Filed here so it is not re-proposed as "just parse the filter".
- [!] **`<text>` in an SVG** — the run element already owns text layout, shaping and fonts; an SVG text
  node would be a second one. If a document ever needs it, the answer is `usvg`'s `text` feature plus a
  bridge to the run element, not a second text engine.
- [!] **SMIL / CSS animation inside the document** — the animation engine is this tree's own
  (`animation.md`); a second timeline language inside an asset is a dependency, not a feature request.
