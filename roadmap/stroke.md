# stroke.md — a stroke vocabulary, and the fact that a pass cannot draw a path

**The row this answers (2026-12-21).** `missing-features.md` asked for "per-side stroke width, dashed or
dotted borders". **No CSS `border-style`** — `dashed`/`dotted`/`double` describe a border-box painting
idiom, and this tree already speaks the SVG one. **No code changed; this is the investigation, rewritten
after a second pass.** The first read proposed "one pass type, two draw shapes", which the pass ABI
forbids; the corrections are listed at the end so they are not re-proposed.

## What exists — two engines, and only one of them can dash

| | Box stroke (`stroke=` on a `<g>`) | Path stroke (`<vec>`, `<svg>`) |
| :--- | :--- | :--- |
| What it is | a **fragment stage**: `abs(geo.dist) - width/2` over the shape's signed distance field (`primitives/src/primitives/stroke/mod.rs:15`, `STROKE_WGSL`) | a **scene command**: `SceneCommand::DrawPath { rect, path, fill, stroke }` (`scene/command.rs:87`) |
| Geometry | none — it colours the quad already drawn | a tessellated ribbon along the flattened contour (`foundation/path/triangulate.rs:13`) |
| Dash | **impossible**: an SDF has no arc length to walk | a pattern of up to four lengths (`PathStroke::dash`, `dash_from`) |
| Caps | no concept — there is no path | butt only, hard-coded (`triangulate.rs:14`) |
| Joins | no concept | mitre with a 4× limit, bevel past it, **and tested** (`triangulate_tests.rs:156,167`) |
| Reach | half the width outside the box, `Reach::painting` (`stroke/mod.rs:141`) | `PathStroke::ink_reach` + the mitre bound (`path/mod.rs:85`) |

Two findings that decide the design, both of which the first pass got wrong:

1. **A `Pass` cannot emit geometry.** The trait is `body() -> &'static str`, `param_lanes()`, `params()`,
   `needs()`, `space()`, `blend_mode()`, `reach()`, `backdrop_sigma()`, `resolve_geo()`, `revision()` —
   a shader body plus uniform lanes over the quad that is already there (`foundation/pass.rs:196`). Its
   only inputs are the textures `Needs` names (content, backdrop). So "the stroke pass takes the ribbon
   backend" is not a thing.
2. **There is no shape→path anywhere.** `PathData` is `Vec<Segment>` with no constructors
   (`path/mod.rs:134`); a box's shape is a `Geo` — width, height, four corner radii, one superellipse
   exponent (`ImageCut`'s fields, `layer_paint.rs:294`). Geometry is only ever built by hand or parsed
   from `d=`. A boundary path is **new geometry**, not a selection of existing segments.

And the fact that makes the row worth keeping: **dashes are unreachable from the DSL at all**, not just
on boxes. `PathStroke::dashed` and `<vec>`'s `.dash(…)` exist in Rust, but every `stroke=` value in the
DSL goes through one grammar that accepts exactly `<width> [colour]` and refuses a third word
(`grammar/src/stroke.rs:33`) — so `<vec d="…" stroke="1 #fff">` cannot dash either.

## The API

One grammar, named clauses after the two words that are there today — the same shape as every other
compound value here (`mask="box(24) minus band(45, 40)"`, `filter="saturate 0.5, hue-rotate 90deg"`):

```
stroke="1 #fff"                        // whole outline — today's spelling, unchanged
stroke="1px #fff"                      // a hairline, once roadmap/units.md lands
stroke="1 #fff dash(4 2)"              // dashes: alternating on/off, up to four
stroke="1 #fff dash(4 2) offset(2)"    // phase — the number SVG calls stroke-dashoffset
stroke="1 #fff cap(round)"             // butt | round | square
stroke="1 #fff join(round)"            // mitre | round | bevel
stroke="1 #fff edges(b)"               // one straight run: a side selection, not a border style
```

- **`dotted` does not exist.** `dash(1 2) cap(round)` is a dotted line, and it is the same geometry a
  designer means; a `dotted` keyword would be a second spelling with no way to say the dot's diameter.
- **The clause set is closed and listed on refusal**, like `filter`'s (`grammar/src/filter.rs:90`).
- **`edges` takes sides, not widths**: `t b l r`, or `x`/`y` for a pair. It keeps the straight runs whose
  outward normal faces those sides, plus a corner arc only when both of its sides are chosen. An ellipse
  has no sides, so `edges` is refused there rather than guessed.
- **Two widths on one box is not this feature.** A prop is single-valued; "3px left accent + 1px bottom
  rule" is two boxes or one `<vec>` path. A comma-separated stroke list would collide with `fill=`'s
  meaning for `,` (a list of materials).
- **`outline` gets the same clauses or none.** It is the same ribbon one gap further out; allowing dashes
  on a border and refusing them on a focus ring would be arbitrary.

## How it lands — a lowering, because a pass cannot draw

The backend is chosen by *what was written*, and the second backend is a **leaf that draws a path**, not a
pass:

| Written | Backend | Why |
| :--- | :--- | :--- |
| width + colour, no dash/cap/join/edges | the SDF stage, unchanged | exact at any radius and scale, and already the fast path |
| any of `dash`, `offset`, `cap`, `join`, `edges` | a lowered `BoundaryStroke` leaf drawing `DrawPath` with a `PathStroke` | the only thing that can walk a perimeter |

`BoundaryStroke` is a leaf whose paint builds the shape's boundary path **from `input.bounds`** — the same
door `<vec>` uses (`vector.rs:46` passes `bounds` as the command's `rect`), so paths are authored in scene
coordinates and no layout cooperation is needed. It carries `Geo` (corners, exponent), the `PathStroke`
(width, colour, dash, cap, join, offset) and the edge set; it builds segments per paint, with a cache
keyed on `(bounds, geo, stroke)` because a list of 500 bordered cards must not flatten 500 superellipses
per frame.

The precedence is already in the tree twice: `<scroll>` is a box whose assembly produces a machine
(`group/mod.rs:1635`), and `roadmap/image-fill.md` recommends exactly this shape for image fills. **The
DSL lowers what a fragment stage cannot express.**

## p1

- [x] 🧭 **The grammar and the types** — landed 2026-12-22 as one module,
      `riode_grammar::path_stroke`: `Spec { width, colour, dash[4], dash_len, offset, cap }`, the clause
      tail `dash(…) offset(…) cap(…)`, and `CLAUSES`/`clause()`/`find_clause()`/`refusal()` so the list a
      parser accepts and the list an error names cannot drift.
  - **The drift was the bug.** `<vec stroke="1 #fff dash(4 2)">` was parsed by a hand-rolled
    `split_whitespace` pair in `foundation/path/mod.rs` that read two words and dropped the rest, so the
    clause compiled and painted a solid line. `PathStroke::from(&str)` now reads the same grammar the
    box's `stroke=` reads, and the phase and the cap travel as fields of the value (`offset`, `cap`).
  - **The box half refuses by name**, over every token and *before* the arity check — a clause is a
    different kind of word, not a fourth one — with a sentence that says a distance field has no length
    to walk and points at `<vec>`. Both entry points share it, so `outline` gets the same answer.
  - Probes: 9 in `path_stroke_tests.rs` (the pattern, the phase's unit, the dotted recipe, order-free
    clauses, four refusals, the clause list, colour words), 1 in `stroke_tests.rs` (the box refusal, for
    both properties), and `vector_stroke_probe.rs::a_dash_written_in_a_view_reaches_the_scene` — the
    end-to-end one, which reads the `PathStroke` the scene was stamped with.
  - Not done, and why: `join(…)` is **not** in the vocabulary. Joins already behave (mitre with a 4×
    bevel fallback, tested), so a clause that selects between two styles that already agree would be
    surface without a decision; it lands when a round join does. `edges(…)` waits on the owner's answer
    below.

- [x] 🧱 **Caps and the dash phase in the tessellator** — landed 2026-12-22. `Ribbon` is the four knobs
      as one value (`tolerance`, `width`, `cap`, `offset`), because the two entry points share three and a
      sixth argument tripped `too_many_arguments`; `stroke_triangles(path, ribbon)` and
      `stroke_triangles_dashed(path, ribbon, pattern)`. A cap exists only on an **open** contour — a
      closed one has no ends, which `flatten` states by repeating the start point — and a round cap is a
      six-segment half-disc fan past the endpoint.
  - Why the cap is not per dash: a dash's ends are cut square by the pattern, which is exactly what makes
    `dash(1 2) cap(round)` a row of dots rather than a row of slivers.
  - Probes: `a_cap_extends_an_open_run_by_half_a_width` (butt stops at the end, round reaches past it and
    stops half a width on, square fills its corners), `a_closed_contour_ignores_the_cap`,
    `an_offset_starts_the_pattern_further_in`; the five existing ribbon probes and the three dash probes
    still pass with the style threaded through.

- [ ] 🧭 **`BoundaryStroke`: the shape's boundary as a path.** Rect and rounded-rect first (lines plus
      corner arcs), then superellipse flattening for `squircle`, then `ellipse` and `band`. `edges`
      selection lands with it, and the DSL lowers a stroke that needs path semantics to this leaf while a
      plain one keeps the SDF stage.
  - Why: this is the piece the first read assumed existed. Nothing converts a `Geo` to segments.
  - Where: a new module beside `foundation/path/`, and the lowering in `primitives/src/group/`.
  - Gate: a rounded box with `stroke="1px #fff edges(b)"` paints one straight run and no arc; the same box
    with `stroke="1px #fff"` still paints through the SDF stage (asserted by which command the scene
    carries); a squircle's flattened boundary is within a tolerance of the analytic SDF it came from.
  - Needs: the owner's answer on `edges` (below) before the superellipse half is worth writing.

- [ ] 🧱 **Two side spellings on one corner are blended twice.** The six `stroke-t/r/b/l/x/y` props each
      contribute their own `SideStroke` pass, so `stroke-b` + `stroke-x` paint the bottom-left corner
      twice: invisible for an opaque rule, one shade darker for a translucent one. One spelling is
      already one band (`Sides` is a mask, so its own edges never overlap), so what is missing is a
      *merge*: two side passes of the same width and colour combining into one mask before the group
      compiles. `Chain` has no merge today, and that is the design work — a `Pass` that can fold into
      another changes the ABI, so it waits for `render-contract.md`'s pass boundary rather than growing
      a special case for this one family.
  - Why: a separator is usually drawn with alpha (`#ffffff14`), which is exactly the case that darkens.
  - Where: `primitives/src/primitives/stroke/side.rs` (`Sides::and` is already the fold), the chain that
    collects the six props (`primitives/src/props.rs`), `core/riode-core/src/dsl/prop.rs` (`Chain`).
  - Gate: a group with `stroke-b` and `stroke-x` of the same width and colour compiles to one pass whose
    mask is both bits; a probe composites a translucent corner and reads one application, not two.

## Gates a person owns

Whether a 4/2 dash at 1pt reads as a dashed rule or as a dotted one at @2x, and whether a dashed 1px
border is visibly softer than the SDF-anti-aliased solid one (the ribbon uses the triangle path, not SDF
coverage). Both are pictures (`DESIGN.md`).

## Decisions for the owner

- **Does `edges` earn its place?** Without it, "a 1px rule under a header" is `<g h=1 fill=…/>` — one box,
  no new geometry. With it, a box can say "this edge of me", which needs the superellipse work.
- **`outline` with the same clauses, or neither?** One answer for both is better than two.
- **Should the SDF stage grow an arc-length-free dash as a special case?** It cannot in general; a
  horizontal-only dash on a rectangle could be a shader trick, but a special case that draws differently
  from the general one is how two renderers of one feature start disagreeing.

## Re-verified 2026-12-21 — what the first read got wrong

| First read | The tree | Evidence |
| :--- | :--- | :--- |
| "one pass type, two draw shapes" | a `Pass` is a fragment body over existing geometry and cannot emit triangles | `foundation/pass.rs:196` |
| "the SDF shapes already have path generators; `edges` selects arcs and segments" | no shape→path exists; `PathData` has no constructors and a shape is a `Geo` | `path/mod.rs:134`, `layer_paint.rs:294` |
| "no cap/join cases at all today" | joins are implemented **and tested** (mitre limit, bevel fallback); caps are absent as a concept | `triangulate_tests.rs:156,167` |
| "`DrawSVG`'s reveal rotates the pattern instead" | true of the reveal, but the sharper fact is that no DSL value reaches a dash at all | `grammar/src/stroke.rs:33` |
