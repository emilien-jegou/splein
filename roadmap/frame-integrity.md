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

**Landed 2026-12-18 — a blit repaints an overlay's whole lane** (`fc7e7d34`). The scrollbar thumb is a
sibling of the scrolled content *inside* the blitted box, so the blit carried its pixels by the
content's delta while the thumb moved by its own rate. The repair pushed `old` and `old + delta` from
`last_painted_bounds` — but by the time the damage pass reads that memo for a node that repainted
itself it already holds *this* frame's box, so the rect landed a whole delta past the band the blit
actually wrote. The ghost slipped through, and the next blit carried it further: on the lab's page
the thumb's ghost accumulated down the track on three of forty wheel frames, exactly the flash the
owner reports. `repair_scroll_overlays` now repaints the overlay's **lane** — its extent across the
shift axis, the viewport's along it — which is exact (a vertical blit cannot change x) and needs no
knowledge of where the overlay's pixels were, i.e. no memo. Probe: `scroll_real_page.rs`, the lab's
real page driven by real wheel events against a shadow renderer's full redraw, at densities 1 and 2,
with the wheel over the content and over a card. It went red on the `fast up` frames at both
densities before the fix.

The same file also un-`#[ignore]`d `real_page.rs`'s density-2 and first-frame-after-a-clear arms:
neither reproduces any more, and both pass against the pre-fix tree as well, so the annotations were
stale rather than the defects being closed here.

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

What is *outside* the shifted subtree is now covered: an overlay's whole lane is repainted (see the
landed entry above), so a thumb, a pinned row or any sibling overlay cannot be carried anywhere the
frame does not repaint. The case that remains is the one *inside* the subtree — a `fixed` child of
the scrolled content, or the lab's offset-compensated label — where the blit still moves a node that
did not move, and the label's own box is the only reason the lab's frames survive it (the engine
banks that box as damage because the compensated `y` is a change). Something with no dirt at all
inside the shifted subtree has nothing to bank.

Test to write: a scroll view whose content holds one `fixed` box, stepped two frames; the box's
device rect is unchanged and inside `shift.clip`, so it must be inside `damage`. Same assertion for
a node whose `y` is offset-compensated (the lab's shape).

**Landed 2026-12-18 — a retained layer is placed by the frame, and judged in device px**
(`baad43e5`). Three defects, one family: a cache answering about the *frame* with something that is
not the frame's answer.

- **The mosaic, explained.** A retained layer's content texture holds the layer's own pixels in its
  own coordinates; `slot.origin` is the only thing that says where they land on screen. Neither
  cache-hit path wrote it — `ensure_cached` returns early on a size match, and `begin_cached_layer`
  skips `ensure_cached` entirely — while `acquire_slot` already refreshed it on a sized match. So a
  layer composited where it was when *its* content last changed. Different cards changed content at
  different moments, which is why the frame read as rectangular patches at different offsets, why it
  survived on an idle page (nothing invalidates it), and why a hover put a card back (a new revision,
  a fresh slot at the current origin).
- **The ruler.** `writes` came from the engine's damage (logical px) and was compared against op
  rects (device px). Coincident at scale 1, so every integer-ratio probe agreed; at 2 — or the 1.28
  a window reports — the rect is `scale` times too small to touch what it should have touched.
- **The wipe.** The capture ledger was seeded with the damage, but the base fill wipes `repaint`
  (damage + stale root-layer regions + `expand_unclipped_rebuilds`), so a snapshot taken before the
  fill could be joined and sampled the base colour. `repaint` is now its own `erased` set, fed only
  to the ledger; the retained composite deliberately still reads the damage, because a widened
  repaint redraws the same content (the three `retained_composite` probes fail if it is handed the
  erase — the tests are what settled the distinction).

## [x] 🐛 **The capture ledger never sees the erase**

`CaptureShare::note_draw_write` has arms for `SurfaceDirect|Chain`, `Glyphs|Images|Path` and
`_ => {}` — and the frame's **base quads are not among them**. The base quads are the erase. So the
ledger records "nothing wrote here" for the pixels this frame wiped, and a later backdrop reader can
*join* a capture taken before the wipe instead of copying. The join is the mechanism that makes a
card sample the previous frame's backdrop while the frame around it is current.

Test to write: `capture_share` unit test — `note_write` a rect, take a capture, `note_write` nothing,
then draw a base quad over the rect and ask whether the old capture may be joined. It must not.

## [x] 🐛 **A retained composite is judged against the damage, not against the erase**

`retained_composite_hit` refuses a reuse when this frame writes its region, and `writes` is
`damage.rects() ∪ shift clips` — the *incoming* damage, not `setup.repaint`, which is what the frame
actually erases (it also carries last frame's stale root-layer regions and
`expand_unclipped_rebuilds`' widening). A reuse can therefore restore a copy into a region the frame
erased *and* repainted for another reason.

`restore_retained_composite`'s `landed: true` on a zero-area copy stays as written, but is not
reachable through a hit: a hit requires `entry.region == key.region`, so the copy always has area.
The item that was real is the **unit**, closed above: the damage compared against device-space op
rects. What was written here as "the damage, not the erase" was the wrong diagnosis — handing this
cache the erase is too strict, and the probes say so.

## [x] 🔬 **The lab's mosaic**

Moving the pointer or scrolling the liquid-glass lab leaves the frame as a **mosaic of rectangular patches at different offsets** — the shape a blit/damage disagreement makes, not a cull. The three
candidate mechanisms are the three items above. What is missing is a reproduction that does not
depend on the lab's shaders, which is why the items above are written as their own probes rather
than one: each is provable on a fixture the engine crate already has (`virtual_raster_probe`'s
blit + `common`'s paint), and whichever of them turns the frame into a mosaic will say so.

**Measured 2026-12-18, on the drag the owner reports and cannot be explained by the three below.**

- `ScrollMotion::shown` cannot displace content past 0.355 of the viewport: `over` is clamped to one
  viewport by `aim_range`, so `(1 - 1/(over·0.55/V + 1))·V ≤ 0.355V`. A band deeper than that is not
  a band any more, it is something else moving the content.
- A band **never blits**. Its per-frame steps are sub-pixel, so `resolve_shift` fails its
  `integral(delta)` test and repaints the viewport instead (`damage.push(viewport)`). Stubbing
  `apply_scroll_shifts` out of a drag sweep changes no pixel, which is how this was found. Every
  claim about "the blit during a band" was therefore about a path a band does not take.
- The engine keeps asking for frames until the band is home (`has_active_motion` true throughout),
  including when the release lands outside the window, and the spring settles in ~28 frames of 60 Hz.
- A held band's frames equal a full redraw of the same scene at densities 1 and 2, and the page is
  fully inked on every one of them.

So the owner's two reports - a band that stays, and cards in place but unrendered that a hover
reveals - are not in the headless pipeline. What is left unverified is the windowed present
(`render_frame` on a real swapchain, at the app's own scale factor) and the overlay-extension pass
(`begin_overlay`/`end_overlay`, which `present_one` runs and a probe does not). `RIODE_TRACE_FRAME=1`
around the moment names which: `scroll.resolve` for the offset against `max`, `damage` for the rects,
`raster.scroll_shift` for the move, and `raster.chunk` for whether the cards were selected at all.

2026-12-18: answered. The mosaic was a retained layer composited at a stale origin — one patch per
card, each at the offset it had when its own content last changed (`baad43e5`). The ghost shape — a card or a thumb in two
places at once, faint — is the overlay blit (`fc7e7d34`), and it is closed for every overlay outside
the shifted subtree; the lab's scrolling frames now match a full redraw at densities 1 and 2
(`tests/scroll_real_page.rs`). What the `[?]` still covers is the **mosaic**: patches at *different*
offsets, which is a wider disagreement than one overlay's ink. That shape is not this item's, and the
matrix below is still the way to find it.

The test matrix, in the order it should be built:

1. two frames where the second repaints elsewhere and the first's region is stale (item 3);
2. a backdrop reader over a base-quad erase (item 2);
3. both against `reference_mode`, which repaints everything and cannot disagree with itself,
   and against `scroll_real_page`'s wheel sweep, which is the page the mosaic was seen on.
