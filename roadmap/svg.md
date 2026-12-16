# SVG: the engine draws it, not the compiler

**The row this answers, 2026-12-29.** `<svg>` exists and is not an SVG renderer: the tag lowers to
`image::ImageElement`, the markup is rasterized at expansion time (`preshape/svg.rs::bake_svg`,
`resvg 0.42`), and the pixels ride `ImageSource::from_static_rgba8`. So an icon is a bitmap: it blurs
the moment the box stops being exactly the size it was baked at, and a DPR that is not an integer
blurs it at every size. What a view author expects — `<svg viewBox="0 0 24 24"><path d="…"/></svg>`
painted as curves — has never existed.

Two things are already true and this plan is built on them:

- **The scene can draw a path.** `<vec>` stamps one `SceneCommand::DrawPath { rect, path, fill, stroke }`
  (`primitives/src/vector.rs:53`), tessellated by `foundation/path/triangulate.rs`. A multi-shape SVG is
  that command repeated — no new scene op, no rasterizer, no new engine surface.
- **The path parser takes file text as written.** `A` (arc) was refused by name until 2026-12-29; it
  now converts by the spec's own route (`foundation/path/parse.rs::arc_to`), which is what makes a
  vendor's `d` string usable without transcription.

## What a document SVG needs, and what does not pay for itself yet

| Element / attribute | v1 | Why |
| :--- | :--- | :--- |
| `svg`, `g`, `path`, `circle`, `ellipse`, `rect`, `line`, `polyline`, `polygon` | yes | every icon set is these |
| `d`, `points`, `x/y/width/height`, `cx/cy/r`, `rx/ry`, `x1/y1/x2/y2` | yes | shape geometry |
| `fill`, `stroke`, `stroke-width`, `stroke-linecap`, `stroke-linejoin`, `fill-rule`, `opacity` | yes | and `linejoin="round"` is the default of every Hugeicons mark |
| `transform`, inherited attributes down `<g>`, `viewBox`, `preserveAspectRatio` | yes | a file is a tree, not a flat list |
| `currentColor` | yes | it is how a vendored icon takes the app's tint |
| `linearGradient`/`radialGradient`, `clipPath`, `mask`, `filter`, `<text>`, animation | no | each is a paint or text capability of its own; none is in a 24-pt icon |
| `<use>`, `<defs>`, `<symbol>` | via the parser | they resolve in the parse, so the tree a view paints has none of them |

## p1

- [ ] 🧭 **`SvgTree`: the parse, and the boundary type** — markup in, a flat list of painted shapes out:
  `SvgTree { view_box, shapes: Vec<SvgShape> }`, `SvgShape { path: Arc<PathData>, fill: Option<Color>,
  stroke: Option<PathStroke>, transform: Transform }`. Groups are flattened into the transform, `<use>`
  is resolved here, and anything unsupported warns **by element name** at the call site rather than
  being dropped in silence.
  - Why: it is the one piece both halves need. The build-time half wants it to stop baking pixels; the
    runtime half will want it for `src=` from disk. Written as a plain value so neither depends on the
    other.
  - Where: a crate of its own (`crates/core/riode-svg`), depending on `usvg` for the parse and on
    `riode-core` for `PathData`/`PathStroke`/`Color`/`Transform`. `resvg 0.42` is already in the build
    graph (`primitives/macros/Cargo.toml:18`), so the parse is a capability the tree already pays for,
    and `usvg` is the half of it that does not need a rasterizer.
  - Gate: parsing a vendored Hugeicons file yields the shapes the file holds (count, per-shape bounds,
    fill/stroke presence); a `<g transform="rotate(45)">` composes into the child's transform to a
    tenth of a unit; an unsupported element produces a diagnostic naming it.
  - Note: `usvg` with `default-features = false` — its text and font discovery are not this feature's
    business, and pulling a font database into an icon path is how a build gets slow for no picture.

- [ ] 🧭 **`<svg>` stops being an image** — the tag loses `IMAGE | BAKES_MARKUP` and becomes a leaf
  whose value is an `Arc<SvgTree>`; inline markup is parsed at expansion time (compile-time cost, zero
  runtime parse), `include_svg!("…")` parses the same way, and both paint one `DrawPath` per shape
  under the node's box, honouring `fit` and `tint`.
  - Why: this is the feature. A rasterized icon is wrong at every size but the baked one, and it cannot
    take a tint without a per-tint bake.
  - Where: `primitives/src/svg.rs` (element and paint), `primitives/macros/src/preshape/svg.rs` (inline
    and `include_svg!` lowering), the tag table row, `primitives/vocabulary/src/props/table.rs`.
  - Gate: an inline `<svg viewBox="0 0 24 24">` paints inside a 24-pt box and again inside a 96-pt box
    with the stroke still 1.5 pt — the resolution-independence claim, measured through
    `frame.draw_calls` and the painted rect; `include_svg!` of the same file yields the same tree; and
    the demo's five marks come from files, with `icons.rs` gone.
  - Needs: `SvgTree`.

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
    difference between a vendor's icon and a copy of it, and the tree can currently only mitre.
  - Where: `foundation/path/mod.rs` (the value), `foundation/path/triangulate.rs` (the geometry,
    beside `cap_ends`, which already draws a fan), the stroke grammar for the attribute spelling.
  - Gate: a 90° corner at width 2 with `join=round` covers the corner at half a width from the vertex
    and not at the mitre's reach — a triangulated count and an extent, not an eyeball; plus the plus
    sign in the demo, whose four junctions are the whole mark.
  - Needs: nothing — it is a defect in the existing stroke, found while reading it for this plan.

## p2

- [ ] 🧭 **Inheritance, `currentColor`, and `opacity`** — attributes inherited down `<g>`, `fill="none"`
  as an absence rather than a transparent paint (a transparent fill still tessellates), `currentColor`
  resolving to the element's tint, and `opacity` on a shape folding into its colour's alpha.
  - Why: a stroke-only icon is the common case, and painting a transparent fill for it is both wrong
    (it fills the interior against an underlay) and slower.
  - Where: `riode-svg` (resolution during the flatten), `primitives/src/svg.rs` (the tint wire).
  - Gate: a stroke-only file paints zero fill ops; `<svg tint=…>` on a `currentColor` file changes the
    painted colour; `opacity="0.5"` halves the alpha rather than the width.
  - Needs: `SvgTree`, `<svg>`.

- [ ] 📊 **What an icon page costs** — one `DrawPath` per shape means an icon bar is dozens of ops where
  a baked bitmap was one; measure a 40-icon page in the frame instruments and record the numbers on the
  item before deciding whether the batching lane should see paths.
  - Why: the honest counter-argument to this whole plan is op count, and it should be a number rather
    than a hunch. A path op is tessellated per frame only when its chunk is re-emitted, so the guess is
    "cheap until it moves", which is exactly the kind of guess the bench exists to replace.
  - Where: `bench/` (a workload beside the others), `frame.draw_calls` / `frame.compile_ns`.
  - Gate: a 40-icon page's `draw_calls` and per-frame cost, recorded on this item, with the tessellation
    either amortised or named as the reason it is not.
  - Needs: `<svg>`, the raster-free path.

- [ ] 🧭 **`src=` from disk at runtime** — the same tree, loaded and cached at runtime, for a document
  that is not compiled in.
  - Why: a plugin or a theme supplies its icons after the compile; `include_svg!` cannot.
  - Where: `primitives/src/svg.rs` (`src=` behind the `svg` feature), an asset cache beside the image
    task.
  - Gate: a `src=` icon paints the same ops as the inline one for the same file; a missing file is a
    diagnostic and an empty box, not a panic.
  - Needs: `SvgTree`, `<svg>`.

## Deferred, with the reason

- [!] **Gradients, clip paths, masks, filters** — each needs a paint or clip capability the scene does
  not have (`SceneCommand::DrawPath` takes one solid fill and one solid stroke). This is not an SVG
  parser gap: `usvg` parses them today. It is `image-fill.md`'s and `render-architecture.md`'s surface,
  and a gradient paint is worth doing once, for boxes and paths both, which is where it is filed.
- [!] **`<text>` in an SVG** — the run element already owns text layout, shapes and fonts; an SVG text
  node would be a second one, and no icon set in scope uses it.
- [!] **SMIL / CSS animation inside the document** — the animation engine is this tree's own
  (`animation.md`); a second timeline language inside an asset is not a feature request, it is a
  dependency.
