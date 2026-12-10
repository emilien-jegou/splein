# frame-integrity.md — the partial frame is a frame

A frame that repaints less than the viewport is only correct because of one sentence:

```
persistent' = blit(persistent, shifts) · erase(repaint) · paint(selected chunks)
```

Every item here is that sentence failing somewhere. It fails in one of two shapes, and they look
different on screen: a **hole** (a pixel was erased and nothing painted it) or a **ghost** (a pixel
was left as last frame's). Both read as "the component disappeared" / "the component is cropped",
which is why they are one file rather than four.

The design note behind these items is `frame-integrity-proposal.md`: the pipeline walk end to end, the
findings F1–F10 in paint order, the two cache laws stated where a pass author will read them, and the
triage of two external reviews. Read it before changing anything here; the items below cite it rather
than restating it.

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

**Landed 2026-12-19 — the retained composite's grid is its region** (`ae1981ae`). `LayerSlot.origin` was the field that mapped device space into a slot's texels,
three of the four slot-providing paths refreshed it on a size match and `retain_composite` did not —
its `resized` test compared `(width, height)` and nothing else. So the copy that restored a composite
read its source at `Δ = floor(region − slot.origin)` texels and wrote only `slot.width − Δx` of the
region, where Δ was the card's travel since its slot was allocated. Every card carried a different Δ,
which is why the frame read as patches at different offsets, cropped at a seam, surviving idle because
nothing invalidated it.

The field is gone from the copy path rather than refreshed: `CopyBounds::of_slot` takes the region and
the slot, so the grid *is* the region's and Δ is zero by construction. `copy_back`/`copy_region` answer
how much they moved; admission (`retained_composite_hit`) requires the same planner to cover
`region ∩ host` **and** the store to have written exactly that, because an entry that holds the visible
band of a half-offscreen card must say so. The interval is clipped in device space before either end is
asked for an offset, which also stops a region starting left of its host being read one column out —
the old code saturated a negative offset to zero, which *moved* what it copied instead of shortening it.
`restore_composite` answers `Option<bool>` and `landed` is the copy's own answer; a miss traces
`raster.retained_miss` instead of being stamped as pixels.

Observed on the owner's page: the content that was disappearing stopped disappearing. Pinned by
`renderer::layers::copies::tests` (four: the grid is the region's, a moved region is copied whole, a
host clips rather than moves, an interval meeting nothing is no copy) plus the three probes that were
already here — `retained_composite`, `retained_nested`, `region_layer_origin` — all green.

*A pixel probe for this was written and thrown away.* Two frames, the card displaced, the second
frame's damage missing it, compared against a rebuild: it passed on the **pre-fix** code, so it would
have certified the fix without ever testing it. The reason is worth keeping, because it is the shape
of the defect: a truncated restore leaves the region's far band as whatever was already there, and the
frame that stored it had just painted that band correctly — so on any target that keeps its pixels the
truncation is invisible. It surfaces only when the band is erased, and the two ways to erase it (a
clear, or damage) either do not repaint the scene the comparison needs or refuse the hit. The
planner-level pins above do not depend on any of that.

Not the same defect as `baad43e5` above, and the entry there says otherwise: every card on the lab page
is a backdrop reader, so it is retained as a *composite* (`sink.rs`'s `cacheable` takes the effect arm)
and never touches the content cache `place_cached` fixed. That commit was real and moved no card on
that page.

**Landed 2026-12-19 — the validity set grows as the frame paints** (F10).

`writes` was an immutable slice (`scene_pass/mod.rs`), fixed before the first op. The dependency model
was right about *what* to intersect — `capture` for a sampling composite, `region` for the rest — and
blind to paint order: when card A re-ran its effect because something changed inside A's capture, A's
output changed inside A's own box, and card B, whose capture reaches over that box, still hit and
restored B's pixels as they were. The chain `D₀ → A → D_A → B` stopped after one hop.

The executor now carries `rebuilt: Vec<ResolvedRect>`, appended in `execute_end_layer`'s caller for
every layer that **built** and landed — never for a restored one, whose pixels are the ones the frame
would have shown anyway, and never before the layer's own hit test, or a layer could not hit its own
entry. The hit test reads both sets.

Probe: `tests/retained_neighbour.rs`. Two cards that overlap, one damage inside A's capture only, and
a second fixture with the same cards far enough apart that neither reaches the other: the overlapping
frame must run strictly more material draws, because B had to rebuild in one and may be reused in the
other. It read `1` against `1` on the pre-4.6 tree and reads more now.

*The first version of that probe counted copies and was thrown away.* A reused composite is one copy
and no draws; a rebuilt one is draws **and** a copy of its own, the store — so "zero restores" is not
"zero copies", and the assertion measured four where it expected none. The relative draw-count is the
shape that survives that.

- Why: `frame-integrity-proposal.md` F10. Idle is when it bites — while scrolling the shift clip covers
  the viewport, so everything misses and the chain is trivially consistent.
- Where: `scene_pass/mod.rs` (the field), `layer_ops/end.rs` (the append), `layer_ops/retained.rs`.
- Gate: two cards whose captures overlap, first frame painting both, second frame damaging only a rect
  inside A's capture and outside B's; compared against `reference: true`. One rect, one overlap, no
  timing.
- Needs: decides the same ledger as the `stale_root_layers` deferral below — that one is the cross-frame
  half of this sentence and they err in opposite directions.

**Landed 2026-12-19 — the content path refuses a backdrop reader by name.**

`begin_cached_layer` never asked `paint.reads_backdrop()`. It relied on there being no entry in
`cached`, an invariant maintained three functions away in `execute_begin_layer`, while `sink.rs` marks
a reader `cacheable` for the composite path. A content hit for a reader composites with
`backdrop: None` — a 1×1 transparent capture, which is a card that keeps its text and loses its glass.

`LayerCacheHit` now carries the paint and the function refuses a reader on it. The condition is the
gate: no fixture can reach it any more, because a reader can no longer be offered a content entry at
all, so what pins it is that the refusal exists where the hit is decided.

**Landed 2026-12-19 — the retained-composite budget is in bytes.** `MAX_RETAINED_BYTES` is 64 MiB,
derived rather than chosen: sixteen composites of a card-sized region at density 1, which is where
the entry count stops and this starts. `inside_budget` measures with `retained_bytes` — the same
function the memory report prints — and the entry cap stays as a hard stop.

Budgeting by bytes put `layers/retained.rs` over the file-length gate, which is the gate working:
"where does a composite land" — `SurfaceHost`, `CompositeHost`, `LayerStackRefs`, `resolve_host`,
`host_of` — moved to `layers/host.rs`, and `retained.rs` went from 258 code lines to 198.

The trade is deliberate and worth knowing: past 1× the bytes bind, so the lab's page at density 2
(~218 MB) and 3 (~492 MB) now evicts and re-composites rather than holding half a gigabyte. Correct
either way, and slower at 2× and 3× — a dropped layer or a lost device is not. Raise the constant if
the frame time at those densities matters more than the ceiling.

**Landed 2026-12-19 — a composite about to move is not retained.**

The half that cost *every* scroll frame: F2 says a composite whose region is in a frame's moved set
misses by construction, because the shift clip is the whole viewport in `writes`. So during a scroll
every card was stored, at full cost, for a hit that could not happen.

The executor now carries `moved` — the shift clips as their own set, in device px — and the retention
filter refuses a composite whose region intersects one. It has to be its own set rather than `writes`:
refusing on the *damage* would stop a layer being retained after any legitimate change, which is the
cache never working at all, and the two questions are different in kind — a damage rect invalidates a
composite for one frame, a shift clip for as long as the shift lasts.

Probe: `tests/retained_admission.rs`. Three frames that all repaint the frame, so the card is rebuilt
in each: no shift stores it, a shift over the card drops exactly one copy, a shift over a far corner
changes nothing. Removing the condition makes it read two copies where it expects one.

Probes are relative on purpose here too: a *build* issues more than one copy — the store, and the
effect chain's own — so the assertion is `built - 1`, not `0`. Absolute counts in this subsystem
measure the fixture, not the rule.

`MAX_RETAINED_COMPOSITES = 16` sits under a comment claiming the ceiling is about bytes. A retained
composite is a region-sized texture at `Rgba16Float`: the lab's fifteen cards are ~3.6 MB each at
density 1, **218 MB at density 2 and 492 MB at density 3**, all inside an entry cap of sixteen. A failed
allocation is a dropped layer or a lost device, and it is the one mechanism here that produces "some
cards fine, some not" with no cache decision involved.

Budget bytes, keep the entry cap as a hard stop, and do not admit a composite whose region is in this
frame's moved set — F2 says it misses on every scroll frame by construction, so retaining it buys
nothing.

- Why: `frame-integrity-proposal.md` F6 and §9.5.
- Where: `layers/retained.rs` (`retained_bytes` already computes the right number for the report).
- Gate: `gpu_memory_report`'s `retained_bytes` plus `retention_fusion` and `material_steady_state`.

## [!] 🐛 **`stale_root_layers` is gated on `fresh`, which asks about compilation**

A layer composited from a *replayed* chunk is not banked for the next frame's erase, and `cache/ops.rs`'s
`rebased` hardcodes `fresh: false` on replay, so the omission is systematic. Masked today by
`expand_unclipped_rebuilds`; a change that narrows that widening exposes a hole.

- Deferred: banking every composited root layer turns most of the lab's page into a repaint every
  frame, and `stale` feeds chunk selection as well as the erase. Needs `encode_census` numbers before
  and after, not an argument.
- Needs: the monotone validity set above — same ledger, seen across frames, and the two err in opposite
  directions (extra misses there, a hole here).

**A05 is fixed 2026-12-10.** The compile is a transaction, so the containment the runtime pass gave the
frame now has a recovery: `Scene::begin_compile` builds the frame in a second, reused list and leaves
the published one readable, `commit_compile` swaps it in at the end, and `abandon_compile` drops it —
and `compile_scene_instrumented` runs the fill inside `panic::boundary("compile", …)`, so an unwind
files the incident as any other boundary does and the frame reports emitting nothing. Node retention
became a *published* fact with it (`compile/retention.rs`): the previous `retained_chunk` is kept per
write and put back on an unwind, which matters because `resolve_replay` reads exactly that field and
would otherwise replay the chunk of the frame that failed. Two probes compile the same tree twice,
panic on the second, and compare — the scene's chunks, bounds and command counts, and the root's
retained chunk (that one fails when the revert is removed; the scene one fails under the old
clear-and-fill). What is *not* restored is the arena's dirty flags and settled-content marks: the
frame's work is redone by the next compile, which is the cheaper half of the same guarantee.
