# SVG: the engine draws it, not the compiler

**The row this answers, 2026-12-29.** `<svg>` exists and is not an SVG renderer: the tag lowers to
`image::ImageElement`, the markup is rasterized at expansion time (`preshape/svg.rs::bake_svg`,
`resvg 0.42`), and the pixels ride `ImageSource::from_static_rgba8`. So an icon is a bitmap: it blurs
the moment the box stops being exactly the size it was baked at, and a DPR that is not an integer
blurs it at every size. What a view author expects — `<svg viewBox="0 0 24 24"><path d="…"/></svg>`
painted as curves — has never existed. **The owner's verdict, 2026-12-29: this is critical, and
"perfect" is the target** — not a subset that happens to cover icons.

Three things are already true and this plan is built on them:

- **The scene can draw a path.** `<vec>` stamps one `SceneCommand::DrawPath { rect, path, fill, stroke }`
  (`primitives/src/vector.rs:53`), tessellated by `foundation/path/triangulate.rs`. A multi-shape SVG is
  that command repeated — no new scene op, no rasterizer.
- **The path parser takes file text as written.** `A` (arc) was refused by name until 2026-12-29; it now
  converts by the spec's own route (`foundation/path/parse.rs::arc_to`).
- **The parse exists.** `crates/core/riode-svg` flattens a document to `SvgTree { width, height,
  shapes }` — `usvg` for the parse (text and font discovery off), our own types at the boundary, one
  `SvgShape` per painted path in paint order, each already through the parser's accumulated
  `abs_transform`. 6 tests: a stroke-only icon paints no fill, the box is the document's, a `<g>`
  transform reaches its children, a `<circle>` becomes a path, an arc-bearing `d` is a curve.

## p1

- [ ] 🧭 **`<svg>` stops being an image** — the tag loses `IMAGE | BAKES_MARKUP` and becomes a leaf
  whose value is an `Arc<SvgTree>`; inline markup is parsed at expansion time (compile-time cost, zero
  runtime parse), `include_svg!("…")` parses the same way, and both paint one `DrawPath` per shape under
  the node's box, honouring `fit` and `tint`.
  - Why: this is the feature. A rasterized icon is wrong at every size but the baked one, and it cannot
    take a tint without a per-tint bake.
  - Where: `primitives/src/svg.rs` (element and paint), `primitives/macros/src/preshape/svg.rs` (inline
    and `include_svg!` lowering), the tag table row, `primitives/vocabulary/src/props/table.rs`.
  - Gate: an inline `<svg viewBox="0 0 24 24">` paints inside a 24-pt box and again inside a 96-pt box
    with the stroke still 1.5 pt — resolution independence, measured through `frame.draw_calls` and the
    painted rect; `include_svg!` of the same file yields the same tree; the demo's five marks come from
    files and `icons.rs` is gone.
  - Needs: landed — `riode-svg`.

  ```rust
  // before — a bitmap of the file, baked at one size, in one colour
  <svg src=include_svg!("assets/trash.svg", 24, 24) w=24 h=24 />

  // after — the markup itself, painted as curves
  <svg viewBox="0 0 24 24" w=24 h=24 tint=on_surface>
    <path d="M18.85 16.37L19.5 6H4.5l.648 10.37C5.31 19.04 5.4 20.37 6.26 21.19…" />
  </svg>
  ```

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

- [ ] 🧭 **Inheritance, `currentColor`, and `opacity` at the element** — the element's `tint` reaching a
  document that says `currentColor`, `fill="none"` as an absence rather than a transparent paint, and
  `opacity` on a shape folding into its colour's alpha rather than into its width.
  - Why: every vendored icon set is `currentColor` plus `fill="none"`; without both, a `<svg>` is a
    picture with the app's colours baked out of it.
  - Note: `usvg 0.42` has no `current_color` option, so the resolution is a rewrite of the markup's
    `currentColor` **in one place** before the parse, and the test is that a `currentColor` file with a
    tint paints the tint.
  - Where: `riode-svg` (the rewrite, and the alpha fold), `primitives/src/svg.rs` (the tint wire).
  - Gate: a stroke-only file paints zero fill ops; `<svg tint=…>` on a `currentColor` file changes the
    painted colour; `opacity="0.5"` halves the alpha rather than the width.
  - Needs: `<svg>`.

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
