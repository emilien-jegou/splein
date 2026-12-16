# vector-coverage.md — the frame integrates its geometry, instead of sampling it

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

**The owner's verdict, 2026-12-31:** the icons look "horrible", "anti-aliasing way off", critical. This file
is that finding, measured, and what answering it costs.

## What is wrong, in numbers

A Hugeicons mark is a 24-unit drawing with a **1.5-unit pen**, drawn at 24 points. At one device pixel per
point that pen is 1.5 px, and the frame writes a pixel if its **centre** is inside the shape — one sample,
no coverage. So the pen is painted as **one or two whole pixels, chosen by its subphase**:

| pen's subphase | 0.000 | 0.125 | 0.250 | 0.375 | 0.500 | 0.625 | 0.750 | 0.875 |
| :-- | --: | --: | --: | --: | --: | --: | --: | --: |
| ink laid down (px) | 2.00 | 2.00 | 2.00 | 1.00 | 1.00 | 1.00 | 1.00 | 2.00 |
| of the intended weight | 133% | 133% | 133% | 67% | 67% | 67% | 67% | 133% |

Three symptoms, one cause: the **edge staircase** (a boundary cannot say "40% inside"), **thin-feature
dropout or doubling** (the table), and a **phase beat** round a small circle (the ring in `center-focus`
sweeps every phase, which is what breaks it into dashes). It is aliasing in the strict sense: the picture
is point-sampled below the Nyquist rate of its own edges.

Measured on the fixture the gate renders — a 1.5 px round-capped diagonal stroke, white on black, against
the capsule's area integrated at 16×16 samples per pixel:

| frame | ink | worst pixel |
| :-- | --: | --: |
| one device pixel per point (shipped) | 143.7% | 0.47 |
| two samples per axis (`RIODE_RENDER_SCALE=2`) | 119.8% | 0.22 |
| three samples per axis | 112.5% | 0.14 |
| four samples per axis | 108.6% | 0.10 |
| area coverage (what "correct" means) | 100% | ≤ 0.34 |

`crates/engines/riode-engine-wgpu/tests/geometry_coverage.rs` is that measurement, in the tree, holding the
shipped frame to its floor so it cannot regress while this file is open. **It is meant to be tightened to
≤ 1.02× and ≤ 0.34** by whichever item below lands, in the same commit.

Two facts found on the way, both already fixed or filed:

- `WgpuRenderer` started at scale `1.0` whatever the context's factor was, so a scaled context drew a
  half-size picture — every headless probe of supersampling measured `143.7 / scale²` instead of the dial's
  real effect. Fixed: the renderer adopts the context's factor.
- The dial is *band-limiting*, not coverage: even at four samples per axis a third of the error survives,
  because a pen whose whole extent is an edge needs the area, not more points.

## p1

- [ ] 🧭 **Coverage for the large lane** — a path past `path_tile::TILE_MAX` (96 device px per side)
  still stamps triangles, so a big `<vec>` or a zoomed document is point-sampled: a 12 px pen is off by a
  fraction of its width per edge instead of a third of it, but the staircase is still there.

  - Why: an engine whose picture quality depends on how big the shape is has two renderers, and the
    second one is the one the user sees when they zoom in. The bake answered icons; this is the rest.
  - Where: the geometry lane's coverage — a compute rasterizer in Vello's shape (per-tile area
    accumulation in GPU workgroups) is the reference implementation; MSAA on the frame target is the
    cheap version and needs a resolve between every layer and its backdrop capture.
  - Gate: `tests/geometry_coverage.rs`'s fixture at a 300 px box, at the same 1.03/0.34.
  - Needs: the decision between compute rasterization and MSAA, and asked *after* the tessellator item
    above, because 2.6% of that fixture's error is geometry rather than sampling.

- [ ] 🧭 **The tessellator's overlapping fans** — a cap's fan lands on the quad it caps and two segments'
  ribbons meet at a join, so summing contour areas counts those slivers twice: 2.6% of a 1.5 px pen's
  area, measured (`path_tile_tests`), and it is what keeps the bake at 102.5% instead of 100%.

  - Why: it is the last error the bake has, it is pure geometry, and it is also *why* the frame once
    measured 143.7% rather than the 133% pure aliasing gives — so it is owed to more than the tile.
  - Where: `foundation/path/triangulate.rs` — the cap and join fans, which should tile the end without
    repeating it.
  - Gate: `path_tile_tests::the_tile_is_the_area_of_the_triangles_it_was_given` tightens from 3% to
    0.2%, and `geometry_coverage` from 1.03 to 1.00.

- [ ] 🧭 **The pen and the pixel grid** — `size` multiplies the pen (`24` → 1.5 px, `20` → 1.25 px) and no
  leaf rounds its device rect, so a mark in an odd-width button lands on half-pixels by construction.

  - Why: with coverage, a 1.5 px pen is *supposed* to look slightly soft at 1×; without snapping, the same
    mark is soft in a different way depending on where the button sits, which is the part that reads as
    unstable as things move.
  - Where: `primitives/src/svg.rs` and `vector.rs` (the leaf's device rect), `core/src/tree/kind.rs` if the
    snap belongs on the trait, `scene/command.rs` if it belongs to the sink.
  - Gate: a mark placed at `x = 8.5` paints the same pixels as at `x = 8` except for a whole-pixel shift —
    a probe compares the two frames' ink, not their bytes.
  - Decision needed: snap to the device grid (crisp, but a 24-unit drawing shifted by half a pixel stops
    being the designer's drawing), or leave placement alone and let coverage carry it.

## Deferred, with the reason

- [!] **MSAA on the frame target** — the graph-owned alternative. Real engines do take it (Skia's GPU path
  AA is 4–16 samples), but here the target is a graph resource that layers *sample* for their backdrop, so
  a multisampled target needs a resolve between every layer and its capture. That is a renderer pass
  restructure, not a flag; the atlas route pays for itself on icons alone.
- [!] **Analytic per-edge coverage (feathered triangles, webrender-style)** — exact for a straight edge and
  the right answer for `<vec>` at arbitrary size, but a fill needs its boundary inset to avoid double
  coverage, and an inset polygon degenerates for a shape thinner than the feather — which is exactly the
  1.5 px stroke. The atlas route handles thin geometry natively; revisit this when a path must animate its
  scale every frame.
- [!] **A supersampled default** — `RIODE_RENDER_SCALE=2` halves the error for four times the fill, and it
  is one environment variable away for a demo or a screenshot. Shipping it as the default spends 4× the
  frame on a band-limit rather than a fix; the atlas item is what earns that cost back.
