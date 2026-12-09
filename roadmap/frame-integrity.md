# frame-integrity.md — the partial frame is a frame

A frame that repaints less than the viewport is only correct because of one sentence:

```
persistent' = blit(persistent, shifts) · erase(repaint) · paint(selected chunks)
```

Every item here is that sentence failing somewhere. It fails in one of two shapes, and they look
different on screen: a **hole** (a pixel was erased and nothing painted it) or a **ghost** (a pixel
was left as last frame's). Both read as "the component disappeared" / "the component is cropped",
which is why they are one file rather than four.

**Landed 2026-12-17 — a layer body writes an intermediate** (`34b968bf`). The damage scissor bounded
a layer's body, so a partial frame cleared the content target whole and painted only the sliver, and
a composite that reads its own content at a distance read transparent across the clip's edge. The
rule is now structural — a chunk that opens a layer is repainted whole — so a paint that declares no
reach can no longer be cropped. Probe: `tests/layer_body_complete.rs`.

**Landed 2026-12-17 — a chunk the grid cannot place stays a candidate** (`9ee3ce72`). `Tile::span`
answers `None` for a box that is not a positive finite rectangle, and the index bucketed such a
chunk nowhere: no query returned it, so the renderer never drew it except on a frame that repainted
everything. Both ways a box becomes untillable reach the index — `Clip::to_unbounded_rect` writes an
infinity for an axis a clip does not cut, and a collapsed clip leaves a zero-extent box. The index
now gives that chunk the list it already had for a span that does not fit the grid. Probes:
`an_untillable_chunk_stays_a_candidate`, `a_chunk_that_stops_being_tillable_stays_a_candidate`.

## [ ] 🐛 **The blit moves pixels that do not move on screen**

`apply_scroll_shifts` translates every pixel inside `shift.clip` by `shift.delta`, unconditionally.
That is only correct if *everything inside the clip moved by exactly that delta*. Nothing enforces it,
and two things in the tree break it today:

- a `position="fixed"` node written inside scrolled content — the docs recommend exactly this for a
  toast anchored to the window;
- the lab's cursor label, which lives inside the scrolled content with its content-space `y`
  compensated by the offset so its screen position is invariant.

The damage walk has one repair for this — `repair_scroll_overlays` — and it only walks **children of
the viewport that are not on the shifted node's path**. A non-moving node *inside* the shifted
subtree is on the path, so `ancestor_shifted` suppresses its old/new bounds branch, and the second
branch only fires when the node is dirty. An invariant node with no dirt (fixed) is never damaged:
the blit displaces it and nothing repaints it.

Test to write: a scroll view whose content holds one `fixed` box, stepped two frames; the box's
device rect is unchanged and inside `shift.clip`, so it must be inside `damage`. Same assertion for
a node whose `y` is offset-compensated (the lab's shape).

## [ ] 🐛 **The capture ledger never sees the erase**

`CaptureShare::note_draw_write` has arms for `SurfaceDirect|Chain`, `Glyphs|Images|Path` and
`_ => {}` — and the frame's **base quads are not among them**. The base quads are the erase. So the
ledger records "nothing wrote here" for the pixels this frame wiped, and a later backdrop reader can
*join* a capture taken before the wipe instead of copying. The join is the mechanism that makes a
card sample the previous frame's backdrop while the frame around it is current.

Test to write: `capture_share` unit test — `note_write` a rect, take a capture, `note_write` nothing,
then draw a base quad over the rect and ask whether the old capture may be joined. It must not.

## [ ] 🐛 **A retained composite is judged against the damage, not against the erase**

`retained_composite_hit` refuses a reuse when this frame writes its region, and `writes` is
`damage.rects() ∪ shift clips` — the *incoming* damage, not `setup.repaint`, which is what the frame
actually erases (it also carries last frame's stale root-layer regions and
`expand_unclipped_rebuilds`' widening). A reuse can therefore restore a copy into a region the frame
erased *and* repainted for another reason.

`restore_retained_composite` makes it worse: it answers `true` on entry existence, and `copies.rs`
returns `None` for a copy with no area — so `landed: true` is reported for a composite that never
landed, which is the one fact the keep path is gated on.

Test to write: two frames on a card; frame 2's damage misses the card but its `stale` set contains
the card's region. The pixels must equal a full redraw.

## [?] 🔬 **The lab's mosaic**

Moving the pointer or scrolling the liquid-glass lab leaves the frame as a **mosaic of rectangular patches at different offsets** — the shape a blit/damage disagreement makes, not a cull. The three
candidate mechanisms are the three items above. What is missing is a reproduction that does not
depend on the lab's shaders, which is why the items above are written as their own probes rather
than one: each is provable on a fixture the engine crate already has (`virtual_raster_probe`'s
blit + `common`'s paint), and whichever of them turns the frame into a mosaic will say so.

The test matrix, in the order it should be built:

1. blit + strip repaint of a scene with one non-moving box inside the clip (item 1);
2. two frames where the second repaints elsewhere and the first's region is stale (item 3);
3. a backdrop reader over a base-quad erase (item 2);
4. all three against `reference_mode`, which repaints everything and cannot disagree with itself.
