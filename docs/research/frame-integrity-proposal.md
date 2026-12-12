# The partial frame's caches are keyed like content and hold screen pixels

*Design review and change proposal. Nothing here is landed. `hardening-continued`.*

---

## The pipeline, end to end

Every finding below is a claim about one step of this walk, so the walk comes first. Steps are
numbered `P1 … P12` and referenced that way; the three spaces a coordinate can be in are named
`logical`, `device`, and `target`, because crossing them by accident is one of the defects (F5, and my
own `baad43e5`).

### The three spaces, and the one seam between them

| space | unit | who owns it | where it appears |
| --- | --- | --- | --- |
| **logical** | CSS px | the core | `DamageRegion`, `SceneChunk.bounds`, `abs_origin`, `inherited_clips`, the viewport |
| **device** | physical px | the engine's sink | every `Op` rect: `region`, `content`, `scissor`, `clear_*` |
| **target** | texels of one layer | the pass's ortho | vertices inside a layer, placed as `p − target.origin` through the target's texel grid |

The seam is `command/sink.rs`: chunks arrive in logical space and leave as ops in device space
(`transform_region(device_tx(…), …)`). `DamageRegion` stays logical all the way to
`render/scene/encode.rs`, which converts it with `device()` before anything compares it to an op rect.
Any rect compared across that seam without a conversion is a factor of `scale` wrong — at 1.0 it
coincides with being right, which is the worst possible failure mode.

### The frame is two GPU submissions, not one

```
present_one / render_frame
├─ acquire                                              (a failed acquire moves nothing)
├─ apply_scroll_shifts(damage.scroll_shifts())   SUBMIT #1   ← P12, runs before everything below
└─ render_scene_offscreen_inner                              ← P3 … P11
   ├─ begin_frame          decide clear, repaint, base fill
   ├─ rasterize_chunks     select chunks, emit or replay    → the batch
   ├─ batch.plan()         reorder and merge draws
   └─ encode_scene         build the ops → SUBMIT #2, then present
```

Submit #1 moves retained pixels; submit #2 paints the damage and blits to the swapchain. `encode_scene`
computes `writes`/`erased` *as if the blit were inside its own encoder*. That is F8, and it is why
`render_frame` offscreen — which every probe uses — never exercises the path the owner's bug lives on.

---

### P1 — The core decides what changed

`runtime/frame.rs::damage_pass` calls `DamagePlan::compute` (`pipeline/damage.rs`), producing a
`DamageRegion`: at most four disjoint rects (`push` absorbs intersecting ones, then merges the pair
with the least dead area) plus a list of `ScrollShift { clip, delta }`.

Per node: `accumulate_own_damage` pushes old ∪ new bounds, clipped; a node dirty *only* by `SCROLL`
goes to `resolve_shift` instead, which is the branch that makes partial frames worth having. It asks
one question — is the delta an integral number of **device** px? If not, the frame is not a blit and
the whole viewport is damaged. If it is, only the newly exposed strips are damaged, and
`push_scroll_shift` records the move the backend may apply. Returning `true` means *the blit has this
subtree*, and its descendants are not walked. `repair_scroll_overlays` patches the one case that walk
would otherwise miss (an overlay that is a sibling of the content, inside the same clip).

**What can be wrong here:** everything downstream inherits this plan's completeness. A pixel that
changed and is not in `rects()` is a ghost no later step can detect. F7 and F8 are about that.

### P2 — The core compiles a scene of chunks

`pipeline/compile` lowers the tree to `SceneChunk`s. The load-bearing contract (`scene/chunk.rs`):

- `commands` are relative to the chunk origin, so a replay paints the chunk as if its origin were
  `(0,0)`;
- `abs_origin` + `placement` locate it — `chunk_base = translate(abs_origin) * placement`;
- `inherited_clips` stay **absolute** (placement-time state, never baked into commands);
- `bounds` stays **absolute** — the spatial index for culling and damage;
- `fresh` means the commands were recompiled this frame;
- `content_hash` is memoized so the backend never re-walks the stream to key it.

A chunk that holds a layer also carries `layer_id` and a `chunk_revision`, which is what makes a
layer *cacheable* at all.

### P3 — The renderer begins the frame

`begin_frame` (`scene/frame_setup.rs`) turns damage into a repaint plan:

1. the reference arm replaces damage with the whole target (this is what makes the lab's `reference`
  arm an honest oracle: it can never disagree with itself);
2. `clear` = damage empty, or `full_clear`, or a pending `clear_next`;
3. take `stale_root_layers` (last frame's root layer regions, F7);
4. advance every per-frame cache (`layers.next_frame`, `chunks.next_frame`, atlas, images) — this is
  where LRU stamps and evictions happen;
5. **`repaint = damage ∪ stale`**, then `expand_unclipped_rebuilds` widens it to the full bounds of
  every layer-bearing chunk whose *read region* overlaps it;
6. emit the base quads that fill `repaint` with the base colour (unless the frame clears).

`repaint` is the set the frame erases and paints; `damage` is the set that *changed*. The difference
between those two sentences is the whole of §5.1 and §5.2.

### P4 — Which chunks this frame draws

`rasterize_chunks`: cull against the logical viewport; `SelectionIndex::resolve` patches a retained
`TileChunkIndex` (a rebuild costs ~100 µs, so it is patched, not rebuilt — the mover's tiles only);
two `TileMask`s are asked (damage, stale) and each candidate is then probed precisely against
`chunk.bounds`. `selected = clear || hit_damage || hit_stale`.

**Sound.** The index is a pure function of (order, bounds), and the precise probe is conservative.

### P5 — Under what clip a selected chunk is rasterized

`repaint_clips`: for a chunk that holds a layer, or on a clear frame, **one unclipped pass** — a
layer body writes an intermediate and cannot be cropped (`34b968bf`). Otherwise, one pass per damage
rect the chunk meets, scissored to `chunk.bounds ∩ rect`.

### P6 — Emit, or replay from the chunk cache

`chunk_key` = content hash ⊕ tag ⊕ (translation `t` | `placement` + `abs_origin`) ⊕ scale ⊕ each
inherited clip and repaint clip (shifted by `−t` when translation-only). A translation-only chunk
*normalises `t` out of the key* and stores geometry relative to it; replay adds the live `t` back.
`cache/ops.rs` is the convention in both directions: `localized` subtracts `t` (vertices, scissors,
layer rects, clear ranges), `rebased` adds it, and `clip_op` narrows every scissor to the replay's
damage clip. The output is the batch: four vertex arrays plus the `Op` stream, in **device** px.

**Sound today**, and it is the most load-bearing cache in the engine: it is what makes a scrolled page
cheap. It is also where the `localized`/`rebased` asymmetry bugs lived (fixed in an earlier pass).

### P7 — The plan

`batch.plan()` is a second phase over the emitted ops: rebase vertex ranges onto the live buffers,
reorder disjoint runs, merge draws that differ in nothing but their vertex range (`op_key`), and
rebuild the vertex arrays — so a quad no op references is dropped. This is the only place a draw's
*order* can change, and it only reorders draws whose bounds are disjoint.

### P8 — The executor's frame scope

`encode_scene` builds the `ScenePassExecutor` and decides the frame's *policies*, before a single op
runs:

- `region_sized_layers`: which layers get a target of their own box versus the whole surface (a
  backdrop reader or a non-normal landing forces a surface-sized parent unless the paint declared a
  resolution);
- `capture_plan`: which root backdrop readers may share one copy, predicted from the op stream;
- the **ledger seed**: `erased` (device px) → `CaptureShare::note_write`, so "what this frame wiped"
  is recorded before the first op;
- `writes` (device px): the set the retained composite is judged against;
- `reference`: no content cache, no retained composite, no partial repaint.

Then the scene pass opens on `persistent` with `LoadOp::Load` (or `Clear` on a clear frame).

### P9 — Op dispatch, and where each cache answers

Per op, in order: cull if the op's own clip excludes its bounds; record the write for the ledger;
dispatch.

| op | what it does |
| --- | --- |
| `BaseQuads` | the damage fill emitted in P3 |
| `Glyphs` `Images` `Path` | leaf draws into the current target, scissored by the op's clip |
| `SurfaceDirect` | a chain stamped directly on the current target |
| `Chain` | an `after_children` overlay phase |
| `BeginLayer` | `begin_retained`: **content cache** → **retained composite** → build. Building resolves a target, clears it, takes the **capture** (`copy_backdrop` + level chain), then the body draws into the target |
| `EndLayer` | the composite (plain quad, or the effect chain), then `retain_composite` if it landed and the paint is a Normal-landing chain |

The third space appears inside `BeginLayer`: the target's ortho uniform is
`(device_width, device_height, target.origin)`, so an op vertex that is absolute device `p` lands at
`p − target.origin` in the target's own texel grid. This is exactly why the content cache may re-place
a slot (`place_cached`) — the texels are the layer's own, in the layer's own coordinates — and exactly
why the *composite* cache may not (F1, F9).

The four caches, and the question each answers:

| cache | question | keyed on | findings |
| --- | --- | --- | --- |
| chunk cache | are these *vertices* still what this chunk paints? | content hash, placement, scale, clips | — |
| content layer | are these *layer texels* still what this layer draws? | key, revision, scale, extent | F4 |
| retained composite | are these *frame pixels* still what this layer would composite? | + region, capture, paint | **F1, F2, F3, F6** |
| capture ledger | does the snapshot already hold what this card would copy? | slot, rect, chain depth, ordered writes | — |

### P10 — The audit

`FrameCoverage` records every pass's declared read region and checks it against what the frame wrote —
"a partial frame is correct only if nothing read past the region painted into it". The optional
damage tint draws `damage.rects()`. §5.5 proposes extending this to the retained composite's
assumption, which is the same question one level in.

### P11 — Encode finishes

Material and layer uniforms flush; the swapchain blit pass draws `persistent` into the acquired view;
GPU timings close; `finish()`; **submit #2**.

### P12 — Present

`render_frame` presents, then the next frame's `acquire` gates whether the blit may move anything.
Note the ordering: P12's blit runs *before* P3–P11 of the same frame, in a different submission — the
single most confusing thing about reading this engine in order, and F8.

---

## 0. Verdict

The caching in `riode-engine-wgpu` is structurally wrong, and not in the way a bug is wrong. Two
caches share one stored-value type, one slot-providing mechanism and one vocabulary, and they need
**two different laws**. The code mostly writes one law and mostly gets away with it, because the two
laws agree whenever nothing moves. When something moves, one of them is silently wrong, and it is
wrong in the only direction that matters: it reports success.

The owner's screenshot is the visible half. The invisible half is that this class of defect keeps
escaping the test suite, for a structural reason F8 names: **the frame is assembled from two disjoint
GPU submissions**, and every probe only ever sees one of them. A second hole is not escaping at all —
it is F10, the hit test asking about the incoming damage rather than about what the frame has painted.

Five changes are needed: three structural corrections with no downside, one defensive condition that
makes a correctness argument local, and one budget. Three further items I am **withdrawing** from my
own previous proposal after reading the probes that constrain them, and I say why in §5.

---

## 1. The contract the pipeline claims to satisfy

```
persistent' = blit(persistent, shifts) · erase(repaint) · paint(selected chunks)
```

A frame that repaints less than the viewport is correct only if three things are true at once:

1. the coordinates each chunk is painted at are the coordinates the scene means, *this* frame;
2. every pixel whose content changed is in the erased-and-repainted set;
3. every pixel a cache shows again is a pixel the frame would have painted anyway.

(1) is damage and chunk translation. (2) is the damage plan. (3) is the caches. Each cache in the
tree answers (3) with a *key*, and the whole argument of this document is that the keys are drawn
from the wrong algebra.

---

## 2. Findings

Severity is my judgement of "can this corrupt a frame the user is looking at".

### F1 — The retained composite's slot is anchored at a stale screen origin. **Critical.**

`LayerSlot.origin` is the field that maps device space into a slot's texels. Every copy and every
composite goes through it:

- `layers/copies.rs:22` — `CopyBounds::of_slot` reads `slot.origin`;
- `layers/copies.rs:99` — `offset(region, end) = floor(region.x − end.origin.x)`, on both ends;
- `layer_ops/end.rs` — `alloc_src_rect(child.origin, …)` allocates the source matrix from it.

Four things hand out a slot, and three of them say out loud that the origin must travel:

| path | refreshes `origin` on a size match |
| --- | --- |
| `layers/ensure.rs:86` `acquire_slot` | yes — *"the origin is metadata, the texels are not addressed by it"* |
| `layers/ensure.rs` `acquire_backdrop` | yes, unconditionally — *"the rect and grid travel with the slot"* |
| `layers/cache.rs` `ensure_cached` | yes (added in `baad43e5`) |
| `layers/retained.rs:209` `retain_composite` | **no** |

`retain_composite` creates the slot once with `origin: key.region.x/y` and then reuses it whenever
the *extent* matches — `resized` at line 210 compares `(width, height)` and nothing else. The
entry's `region`, `capture` and `revision` all advance with every scroll frame; the slot's grid does
not.

So the store's offset is `Δ = floor(region.x − slot.origin.x) = ` **the distance the card has
travelled since its slot was allocated**, and `plan` clamps against it:

```
width  = floor(region.width).min(slot.width − Δx).min(host.width − region.x)
```

A store with Δ > 0 writes the card into `slot[Δ … ]` and silently drops everything past
`slot.width − Δ`. A restore with the same Δ reads it back and writes only the region's **first**
`width − Δ` columns. **Δ grows monotonically** — which is the property that makes this fatal rather
than cosmetic — because during a scroll *every card misses* (F2), so every scroll frame runs
`retain_composite` again with a larger Δ.

After a long scroll, Δ exceeds the slot's extent, `plan` returns `None`, and the pair meets F3: the
restore writes nothing and reports that it landed. The entry's key still matches — `region`, `extent`,
`revision`, `paint`, `capture` are all current — because the region did not move *between those two
frames*, only between the slot's allocation and now.

**On screen:** the first quiet frame that renders gives each settled card a band of its own pixels it
did not write, sized by that card's own Δ, so **each card is wrong by a different amount** — a mosaic
of patches at different offsets, sharp edges, no dither, surviving on an idle page. That is the
owner's report, three screenshots deep, and it is the one shape the roadmap has been unable to
explain.

### F2 — The retained composite pays nothing while scrolling, and stores lossily while it waits. **High.**

`retained_composite_hit` refuses a reuse when `writes` intersects the capture rect, and `writes`
contains `shift.clip` for every scroll shift (`scene/encode.rs:78`). The shift clip is the scroll
viewport — so on any frame where the content translated by a whole device pixel, *every card in the
viewport* misses. The cache is therefore at its most expensive exactly when it is least useful, and
its whole purpose ("a layer whose content did not change but which scrolled") is the case it cannot
serve. That is not a bug in isolation; it is what makes F1's Δ monotonic.

The interaction is the finding: a cache whose invalidation condition is *always true for the case it
was built for* will never be observed to be wrong until the case ends. Then it is.

### F3 — The copy helpers cannot fail, so `landed` is a lie. **Critical.**

`copies.rs::plan` returns `Option<Plan>` and both callers discard it. `copy_region` and `copy_back`
return `()`. `restore_composite` (`layers/retained.rs:276`) returns `true` unconditionally, and
`end_layer` derives `landed` from it — with the comment explaining that `landed` exists precisely so
"a keep recorded for pixels the layer never wrote" cannot happen.

So the one guard the subsystem has against showing pixels it did not produce is a boolean that is
hardcoded at the point where it could be false. In `frame-integrity.md` I wrote that the
zero-area-`landed: true` case was unreachable through a hit, because a hit requires
`entry.region == key.region`. That reasoning assumed the slot's grid was the entry's region. With F1
it is not, and the case is reachable on any card that has scrolled further than its own width.

### F4 — A backdrop reader is kept out of the content cache by the *absence of a map entry*. **Medium.**

`scene_pass/mod.rs:405` `begin_cached_layer` never asks whether the paint reads the backdrop. The
guard that makes this safe is three functions away, on the miss path
(`layer_ops.rs::execute_begin_layer` — `if needs_backdrop { return None }`), and it only prevents an
entry from being *created*. Today no entry exists, so `cached_hit` cannot hit, and the behaviour is
correct by construction — of the other function.

`command/sink.rs:124` sets `cacheable = true` for exactly these layers, because a backdrop reader with
a composite chain is `effect`, so the op arriving at `begin_cached_layer` says "cacheable" and the
only thing that stops it is a map lookup. `cached` and `retained` are keyed by the same
`LayerKey{id, ordinal}`. If any future path creates a content entry for a key that a backdrop reader
shares, the reader skips its body and composites with `backdrop: None` — `capture_of` then answers
`None` and the material binds a transparent 1×1. The card loses its glass and keeps its text.

### F5 — The retained slot is anchored at the *unsnapped* region. **Low (correct by accident).**

`retain_composite` passes `origin: Point::new(key.region.x, key.region.y)`; `layer_target` and
`plan` both work in `region.snapped_to_texels()`, which **floors**. So the offset is
`floor(floor(x) − x)`, a negative number, and it only survives because `texel::offset` clamps to zero.
Nothing states that this is load-bearing, and the next person to touch `plan` will not know.

### F6 — The retained-composite budget is in entries, and the comment says it is in bytes. **Low.**

`MAX_RETAINED_COMPOSITES = 16` with a comment saying "the ceiling is about bytes rather than entries".
The lab page carries **fifteen** composite layers (3 + 2 + 5 + 1 + 4), and each retains a region, not
a card: `content ⊕ painting ⊕ sampling` — for `glassen` that is +108 px painted and +120 px sampled,
so a 280×200 card costs a ~700×650 texture at `INTERMEDIATE` = `Rgba16Float` = 8 bytes per texel:
**~3.6 MB each, ~55 MB for the page, against an entry cap of 16.** The page sits one layer inside the
cap, so the accounting is wrong by an order of magnitude (16 entries means nothing about memory) and
a scene with four more effect layers begins evicting on every frame. The budget needs to be the number
the comment already claims it is.

### F7 — `stale_root_layers` is gated on a predicate that answers a different question. **Medium.**

`root_layer_regions.push(…)` is guarded by `fresh`, and `fresh` means "the core recompiled this
chunk's content this frame" (`scene/chunk.rs:60`). `cache/ops.rs::rebased` hardcodes
`fresh: false` on replay. So a root layer composited from a replayed chunk — i.e. every card on every
frame of a scroll — is not banked for the next frame's erase, while the field exists to prevent
exactly the failure its own comment describes ("the card blended into its own previous frame, frame
after frame, which is what 'the card lost its glass' looks like").

It is masked by `expand_unclipped_rebuilds`, which widens `repaint` to the chunk bounds for any
layer-bearing chunk that is selected at all. The two mechanisms overlap, and one of them is keyed on
an unrelated predicate. I am **not** changing this in this pass (§5.4) — see the measured argument
there — but it is the next thing I would look at.

### F8 — The blit is not part of the frame. **Structural.**

`apply_scroll_shifts` runs in `presenting.rs:97`, in its own command encoder, submitted before the
frame's own encoder exists. `encode_scene` then computes `writes` and `erased` from
`damage.scroll_shifts()` *as if the blit were part of the frame it is describing*. The two halves of
one frame are two submissions that no single piece of code can reason about together, and no headless
probe runs the blit at all — `render_frame` offscreen never calls it.

This is why "green at densities 1, 2 and 1.28" has been worth less than it looked, three times now.

### F9 — Two laws, one vocabulary. **The finding under the findings.**

`CachedLayer` (content) and `RetainedComposite` are both keyed on
`(LayerKey, revision, scale_q16, extent)` and both treat position as free metadata. For the content
cache that is *true*: its texels are drawn in layer-local space (the target's ortho subtracts the
origin), so `p_live − origin_live` is invariant for a subtree that translates together, and
`place_cached` is the correct law.

For the retained composite it is *false*: its texels are the **frame target's pixels**, already
composited, in screen space. Its key must contain the placement it was captured at, and the copy must
be anchored to that placement. `retained_composite_hit` half-knows — it compares
`entry.region == key.region` — but the slot's grid, which is the thing the copy actually uses, is not
re-anchored. **The entry's key says "same place" while the texture's mapping says "somewhere else".**

Every defect above except F10 is downstream of this sentence.

### F10 — The validity set is the incoming damage, not what the frame has painted. **High.**

The hit test is right about *what* to intersect, and I checked that rather than assuming it.
`RetainedComposite` carries both `capture` ("the device-space rect the composite *sampled*") and
`region` (what a restore overwrites), and `retained_composite_hit` (`layers/retained.rs:175`) does the
right thing per class: a capture sampler is tested against `capture` **and** required to be the same
capture rect, a non-sampler against `region`. Behind it sit `Invalidation::CAPTURE`, `Reach::sampling`
and `Dependency { region, footprint }` in `scene_build/damage.rs` — so a formal dependency model
exists here, one hop deep. Whatever else is true of this subsystem, "there is no dependency model" is
not.

What it cannot see is paint order. `writes` is `&'a [ResolvedRect]` (`scene_pass/mod.rs:1047`) — a
slice closed before the frame paints, and nothing appends to it while painting. So take two cards
where B's capture reaches past A's box: F6's numbers put the glass sampling reach at +120 px, and a
card whose neighbour sits inside that reach is the ordinary case on a card grid rather than a special
one. Something changes inside A's capture and outside B's: A misses, re-runs the capture and the
effect, and A's output changes **inside A's own box**. B's hit test intersects `writes` with B's
capture, which does not contain that something, and hits. B restores its own pixels as they were, so B
shows A's glass as A no longer is.

The chain the external review writes as `D0 → A → D_A → B → D_B` is real, and the set that makes it
true is not the damage — it is the damage **plus every composite that re-rendered earlier in this
frame**.

Two things make this live rather than theoretical:

- **Idle is when it bites.** While scrolling, `writes` holds the whole viewport (F2), so every card
  misses and the chain is trivially consistent. A frame that repaints one region is the frame with
  only one hop in it.
- **The tree already has half a mechanism for it, one frame late and behind the wrong predicate.**
  `begin_retained_composite` banks `root_layer_regions` when `fresh && stack.is_empty()`, so a
  re-rendered layer's region becomes damage *next* frame, and only when its chunk was recompiled. That
  is F7's shape again — a predicate about compilation where the question is about painting — with a
  delay where the correction should be.

F10 is independent of F1–F9. §4.1 makes the grid honest, §4.2 makes the landing honest, §4.3 refuses
an unsound admission; none of them changes *when* a composite is stale.

---

## 3. The law I want written down

Two caches, two laws, stated where a future pass author will read them — beside `Invalidation` in
`crates/core/riode-core/src/foundation/invalidation.rs`, which is the file that exists to name these
classes.

**Content** — `cached` in `layers/cache.rs`.
> A layer's content texture holds the layer's own pixels in the layer's own coordinates. It is a pure
> function of `(key, revision, scale, extent)`. Position is *not* an input, so a hit re-places the
> slot (`place_cached`) and never re-keys.

**Composite** — `retained` in `layers/retained.rs`.
> A retained composite holds the frame target's pixels for a screen rect, with the effect already in
> them. It is a function of `(key, revision, paint, scale, extent, region, capture, and the content
> of the capture as the frame has painted it by then)`. Position *is* an input: the entry is valid
> only at the rect it was captured at, and the copy that restores it is anchored to that rect —
> derived from it, never read from a field that something else may have moved.

The last clause is F10, and it is *not* the damage plan. The capture's content is whatever the frame
has painted into it by the time this layer runs, so a composite that re-rendered earlier in the same
frame is one of the things that changed it — which is why the set the hit test reads has to grow as
the frame paints, and cannot be closed before the first op.

The second law is not currently enforced anywhere. §4.1, §4.2 and §4.6 enforce it by construction.

---

## 4. Proposed changes

Ordered by (certainty × blast radius). Five are in this pass; §4.5 is proposed and deferred, because it
needs a full engine run and this document does not.

### 4.1 Derive the retained slot's texel grid from the region. Kills F1.

`layers/copies.rs`: the two ends of a copy become *the host target* and *the region*, not the host
target and a stored slot origin.

```
host end : origin = host.origin,  texels = host.extent
slot end : origin = region.x/y,   texels = (slot.width, slot.height)   // derived
```

so `Δ` cannot exist: `dx` is structurally 0, and a store writes `slot[0 … w]` from
`host[region … region+w]` while a restore writes `host[region … region+w]` from `slot[0 … w]`.

- **Pro (dominant):** the defect becomes unrepresentable. Not "fixed where I found it" — *no
  caller can produce a nonzero destination offset*, so no future path can reintroduce it. This is
  the same shape as `34b968bf` ("a chunk that opens a layer is repainted whole"): the answer is
  structural, not a guard.
- **Pro:** it removes a *class*, not an instance. `place_cached` fixed an instance of the same class
  last turn, in the sibling cache, and left this one live.
- **Pro:** zero runtime cost. It deletes arithmetic.
- **Pro:** and it deletes a field rather than refreshing it. As this section was first written, a
  retained slot kept `LayerSlot.origin`, set from the snapped region on every store, for traces and
  dumps — and that concession is the mistake §9.1 takes from the external review. A value that is
  both stored and derivable is two representations of one fact, and F1 *is* a disagreement between two
  representations (`slot.origin` against `key.region`). A retained slot therefore carries no origin at
  all: its grid is `(region.x, region.y, slot.width, slot.height)`, read where the copy is built, and a
  trace prints the region it already prints. Deleted cannot drift; refreshed-by-convention drifts on
  the first caller that forgets.
- **Con (theoretical):** a retained composite can no longer be *shifted* between regions by the copy
  operator — restoring into a different region is now impossible by construction rather than
  discouraged by the hit test. That is the intent (§5.3 explains why shifting is not sound here), but
  it does close a door that the code currently leaves ajar without knowing it.
- **Blast radius:** `copies.rs` (one signature set), `retained.rs` (`retain_composite`,
  `restore_composite`), no shader, no pipeline, no public API.
- **Pinned by:** `retained_composite.rs` (3 probes), `retained_nested.rs` (1), plus **one new probe**
  that is *not* a guess about flakiness — see §7.

### 4.2 The hit test must prove the restore can land, with the same planner. Kills F3.

`plan` becomes the shared answer. `retained_composite_hit` gains the host (it already has the stack to
resolve it) and admits an entry only when the plan covers what the frame needs — equality, not a
positive extent:

```
hit  ⇔  plan(region, host, slot) covers region ∩ host exactly
```

`copy_region`/`copy_back` perform that plan, `restore_composite` reports whether it landed, and
`landed` is `false` when it did not. The clip is `region ∩ host` rather than `region` so that a card
half off the window edge still lands; the test is equality rather than overlap because only equality
can *refuse*.

- **Pro:** it puts the boolean on the only thing that knows the answer. Today `landed` is hardcoded
  `true` at the exact site that can be wrong — the single worst property of the subsystem, because it
  *hides* every other defect in it.
- **Pro:** it costs one rect-intersection per hit test and one `Option` thread.
- **Pro:** a failed admission falls through the existing path to a real composite, so the failure mode
  becomes "slower frame" instead of "wrong pixels". Every remaining unknown in this area becomes
  survivable.
- **Con:** `retained_composite_hit` needs the host, which means resolving it before the layer opens
  (`resolve_host` reads `stack.last()`, which is the parent at that point — correct, and the same
  call `retain_composite` makes). One extra borrow split; the code already has `LayerStackRefs` for
  precisely this.
- **Con:** a hit is refused whenever the slot is smaller than `region ∩ host`, which costs a repaint
  rather than producing a wrong picture — the intended trade. Edge-clipped cards are unaffected: the
  requirement is the visible band, not the whole region.
- **Blast radius:** `copies.rs`, `retained.rs`, `retained.rs::begin_retained_composite`, `end.rs`.
- **Pinned by:** the same four probes; `landed`'s existing comment becomes true.

### 4.3 `begin_cached_layer` refuses a backdrop reader, by name. Kills F4.

One condition, `if paint.reads_backdrop() { return false }`, mirroring `execute_begin_layer`'s.

- **Pro:** pure. It makes a correctness argument local instead of distributed across a function three
  calls away and a map that happens to be empty.
- **Pro:** it is the difference between "correct by construction" and "correct by absence".
- **Con:** none I can construct. It cannot refuse a case that was working, because the case it refuses
  has no content entry to hit.
- **Blast radius:** one function, one `if`.

### 4.4 Budget the retained composites in bytes. Kills F6.

`MAX_RETAINED_BYTES` alongside the entry cap; evict LRU by bytes, keep the entry cap as a hard stop.

- **Pro:** makes the constant agree with its own comment. The current number reads as "16 textures",
  which is 16 × 3.6 MB on a page like this one — a budget nobody chose, expressed in the wrong unit,
  three lines under a comment saying the ceiling is in bytes. `retained_bytes()` already computes the
  right number for the memory report; it is just not what the decision reads.
- **Pro:** it lets the cap be raised for a scene of small cards and lowered for a scene of large ones,
  which is the trade the entry count cannot express at all.
- **Con:** a page with many small cards retains more entries than today and a page with few large ones
  retains fewer. That is the trade the comment already claims to be making; `retention_fusion` and
  `material_steady_state` will say whether it bites.
- **Blast radius:** `retained.rs` only.

### 4.5 The blit moves into the frame's encoder. Kills F8. **Proposed, not in this pass.**

`apply_scroll_shifts` becomes part of `encode_scene`'s encoder, before the scene pass, instead of a
separate submission in `presenting.rs`.

- **Pro:** the frame becomes one submission, so "the blit wrote this frame" stops being an assumption
  `encode_scene` makes about code it cannot see. Ordering is then guaranteed by the encoder rather
  than by two `submit` calls and a comment.
- **Pro:** a headless probe can finally exercise the path the owner's bug lives on. This is the
  highest-value item in the document for *future* bugs, and the reason this class keeps escaping.
- **Pro:** it deletes the `ScrollCopy`/`CopyTexels` arithmetic from one place and the "don't move
  pixels into a frame that never presents" note from another.
- **Con:** wgpu inserts the barrier between a copy and a render pass on the same texture; a submission
  split that used to be free becomes an explicit dependency, which is *correct* but changes the
  timing profile. Must be measured with `encode_census`.
- **Con:** `present_one`'s acquire-then-blit-then-render ordering is deliberate ("a failed acquire
  moves nothing"). If the blit moves inside `encode_scene`, that property must be preserved by
  ordering, not by luck. It is preservable — the blit happens after a successful acquire either way —
  but it must be stated.
- **Blast radius:** `presenting.rs`, `scene/encode.rs`, `renderer/scroll.rs`. This is the one change in
  the document I would want a full `cargo test -p riode-engine-wgpu` for.

### 4.6 The validity set grows as the frame paints. Kills F10.

`writes` stops being a slice closed before the first op and becomes a set the frame appends to: when a
composite lands, its `region` joins the set, and every hit test after that sees it.

Two constraints decide the whole implementation, and both are about *when* rather than *what*:

- **After the hit test, never before.** A layer that appended its own region first could never hit its
  own entry. The append belongs where the composite lands — `end_layer`, after the hit test has
  returned and after the copy has been issued.
- **The region, not the capture.** What a later reader can observe is the pixels this composite
  *wrote*, i.e. its region. Its capture is what it read, and putting that in the set would evict
  readers a layer of glass away for no reason — the same mistake §5.1 makes by handing this cache the
  erase.

- **Pro:** it is the only change here that makes the cache answer a question about *content* rather
  than about geometry. Every other fix in this document makes an existing comparison honest; this one
  makes the comparison cover the case that was never in it.
- **Pro:** no allocation and no new type. The frame already owns a rect set; the append is a push, and
  the hit test already takes a slice.
- **Pro:** it turns §4.3 from the only defence into an option. A reader whose footprint is tracked is
  sound to retain; a layer that changes pixels it does not own with no declared reach is not, and that
  is the class §4.3 refuses by name.
- **Con:** it errs toward misses, by construction. Any re-composite invalidates every later composite
  whose capture contains it, and on a page like this one captures overlap — the frame that rebuilt one
  card re-composites its neighbours. That direction is the correct one, since the alternative is stale
  glass in a neighbour, but it is a real cost and it is why this ships with the `reference` comparison
  rather than on its own.
- **Con (the ordering trap):** the set is now read *and* written by the same traversal, so a future
  author who moves the append one function earlier reintroduces F10's opposite — every entry invalid
  forever. The comment on the field has to say why it is written after the read, not what it contains.
- **Con (overlapping ledger):** its absence is masked by `root_layer_regions`, which banks a
  re-rendered root layer's region as *next* frame's damage behind `fresh`. Once this set grows within
  the frame, that bank is a later and narrower duplicate of the same idea, and the two err in opposite
  directions: this one costs extra misses, F7's leaves a hole. They cannot be reasoned about
  separately, which is what makes §5.4's pass the second half of this one rather than a separate idea.
- **Blast radius:** `scene_pass/mod.rs` (the field and its doc), `layer_ops/end.rs` (the append),
  `layer_ops/retained.rs` (the parameter becomes the growing set).
- **Pinned by:** a two-card probe. Frame 1 paints both; frame 2 damages a rect that is inside A's
  capture and outside B's. Assert frame 2's pixels equal `reference: true` on the same scene. Today B
  restores a stale neighbour, and the two arms differ by exactly B's rect. Deterministic: one damage
  rect, one overlap, no timing.

---

## 5. What I am withdrawing from my own previous proposal, and why

### 5.1 Withdrawn: "give the retained composite the capture ledger instead of the damage."

I proposed it last turn and again in the review. It is wrong, and the probes said so before I read
them properly.

The ledger records **what was written**. The retained composite needs **what changed**. Those differ in
the direction that matters: the base fill writes every texel of `repaint` in the base colour
(`frame_setup.rs`), and `repaint ⊇ expand_unclipped_rebuilds`, which widens to the full bounds of
every layer-bearing chunk that is selected at all. A card's own chunk bounds contain its own region,
so a ledger seeded with the erase contains **the card itself, every frame**. Reuse becomes unreachable
— not conservative, degenerate.

I already hit this once: in `baad43e5` I fed the retained composite `repaint` and three probes went
red. I read that as "the distinction between damage and erase" and wrote it up as settled. It is
settled, but the conclusion is the opposite of the one I proposed next: **`damage` is the right set for
this cache**, because the composite already contains its backdrop, so writes underneath it are
irrelevant and only *changes* can spoil it.

### 5.2 Withdrawn: "add `stale` to the set the retained composite reads."

Same argument, one step further. `stale_root_layers` is the list of regions that held a **root layer
last frame** — which includes the card itself, by construction. Union it in and every card misses
every frame. The under-approximation I was trying to close (a chunk repainted into a capture through
`stale` or through the widening, with different content) cannot be closed by unioning frame-level rect
sets, because every set the frame can compute either excludes the cache's own paint or includes it.
That is the structural dead end, and it deserves to be written down rather than rediscovered:
**rect algebra cannot express "wrote the same pixels"**, and this cache's invalidation is exactly that
question.

### 5.3 Refused: reuse a retained composite across a translation.

F1 makes the *copy* translation-consistent, which raises the temptation to let a scrolled card hit
(its pixels are the same up to Δ, and during a scroll the backdrop translates too). It is unsound: the
page contains things that do **not** translate with the content — the cursor label whose `y` is
compensated, the scrollbar thumb, a `position="fixed"` child — so the capture rect's *content* is not
translation-invariant. Keeping `entry.region == key.region` is the correct restriction, and F1/§4.1
must be read as "the store and restore agree with each other", never as "a move is free".

### 5.4 Deferred: `stale_root_layers`' `fresh` predicate (F7).

The honest fix is to bank every root layer that composited, not only those from freshly compiled
chunks. The consequences are not small: `stale` feeds both the erase and chunk selection, so banking
all fifteen of the lab's cards every frame turns most of the page into a repaint every frame — and
whatever `fresh` was protecting against, it is protecting against something, because the code has a
comment three paragraphs long about the ghost that appears when the erase set is a strict subset of
the reuse set.

It is masked by `expand_unclipped_rebuilds`, which is why it does not visibly break today. I will not
change two overlapping ledgers in the same pass as the cache that reads them. **This is the next
pass**, and it needs `encode_census` numbers before and after, not an argument. It is also the second
half of §4.6 and should be read that way: §4.6 makes the record grow within a frame, this makes the
cross-frame bank agree with it, and the two err in opposite directions — extra misses there, a hole
here — so neither is safe to leave out once the other is in.

### 5.5 Deferred: the coverage audit.

`renderer/frame_coverage.rs` exists to detect "a read outran its paint". The same machinery could make
the retained composite's assumption *checked* in trace mode: a restore whose capture rect was painted
by a non-identical op this frame is a defect the audit could name. It is a better answer than the
stronger sets I withdrew (§5.1, §5.2) — both of which fail for the reason this section used to give as
"any stronger set", namely that they over-cover into self-reference or degeneracy. §4.6 is the one
stronger set that does not, because it grows monotonically as the frame paints. What the audit still
owes is the class that has no set at all: a pass that writes pixels it does not own without declaring a
reach. That is an instrument, not a fix, and the fix comes first.

---

## 6. Sequencing

1. **§4.1 + §4.2 together.** They are one change: the grid is derived from the region, and the hit
   test asks the same planner whether the restore can land. Landing either alone leaves the pair
   inconsistent. This is the mosaic, and it is provable by construction.
2. **§4.6**, in the same pass as 1 if the two review cleanly: same three files, same subsystem, and it
   is the one hole §4.1–§4.3 leave open. Its con is a miss rate, so it wants the `reference`
   comparison in the same commit that introduces it.
3. **§4.4**, budget *and* admission, verified by the memory report and `retention_fusion`. It was
   step 3; §9.5 promotes it, because 492 MB on a density-3 page is an allocation failure, and an
   allocation failure is the one mechanism that produces "some cards fine, some not" with no cache
   involved at all.
4. **§4.3**, one condition, verified in isolation.
5. **Roadmap correction**, in the pass that lands §4.1–§4.3: `roadmap/frame-integrity.md` currently
   says the mosaic was a retained *layer* at a stale origin, and that is wrong for this page — every
   card is a backdrop reader and never touches the content cache. The entry must say the mosaic was a
   retained *composite* at a stale slot anchor, that `baad43e5`'s `place_cached` was real but in the
   cache this page does not use for those pixels, and that the `landed: true` item I closed as
   unreachable is reachable through exactly this.
6. **§4.5** as its own pass, with a full engine test run.

Rollback is per commit and per change; nothing here requires a migration, a flag, or a public API
change. If §4.1 turns out wrong (I do not believe it can — it removes an input rather than adding
one), reverting it restores today's behaviour exactly.

---

## 7. How each change is proven, without me looking at your screen

I do not take screenshots and I will not claim a visual fix. Each change carries a claim that is
checkable in a probe, and I have deliberately chosen probes that are *arithmetic*, not timing:

- **§4.1** — a plausible, non-flaky probe: two frames, the card's region displaced by more than the
  region's own width between them, second frame with a damage rect that misses the card. Assert the
  pixels equal a `reference: true` render of the same scene at the same offset. Today the restore
  cannot even find its source texels, so it cannot pass; after §4.1 the copy is `slot[0] → region`,
  which is exact. This is a *displacement* test, not a timing test, so luck is not an input.
- **§4.2** — the `landed` boolean becomes an assertion: `restore_composite` must agree with
  `copy_back`'s extent, and a restore that wrote nothing must not be reported as landed. Provable by
  unit test on the planner (`plan` returns `None` for the exact inputs that used to truncate).
- **§4.3** — a probe with a paint that becomes a backdrop reader while a content entry exists for its
  key: the executor must not composite a content texture with a transparent capture. Today it would.
- **§4.4** — the memory report (`retained_bytes`) plus `material_steady_state`.
- **§4.6** — two cards whose captures overlap the way the lab page's do, first frame painting both,
  second frame damaging only a rect inside A's capture and outside B's. Assert the frame equals
  `reference: true` on the same scene. One damage rect, one overlap, no timing: today B restores a
  stale neighbour and the two arms differ by exactly B's rect.
- **§4.5** — the existing wheel sweep in `examples/liquid_glass_lab/tests/scroll_real_page.rs` run
  against the *real* present path rather than an offscreen one; before that, the probe cannot see the
  blit at all.

Commands, when you want them (I will not run cargo unprompted, per `AGENTS.md`):

```
direnv exec . env CARGO_HOME=$HOME/.cargo cargo test -p riode-engine-wgpu --test retained_composite
direnv exec . env CARGO_HOME=$HOME/.cargo cargo test -p riode-engine-wgpu --test retained_nested
direnv exec . env CARGO_HOME=$HOME/.cargo cargo test -p riode-engine-wgpu --test region_layer_origin
direnv exec . env CARGO_HOME=$HOME/.cargo cargo test -p riode-core --lib
```

---

## 8. Two questions only you can answer

1. **Does the mosaic appear on the first frame after a scroll *settles*, rather than during it?** If it
   heals while you keep scrolling and only the settled frame is wrong, it is F1 and this document is
   pointed at the right defect. If the corruption is *live during* the scroll, F1 is a contributing
   cause at most, and the primary suspect becomes the blit (F8) and the shift accounting.

2. **Is a whole card wrong, or one band of it?** F1's mechanism predicts a band on the right or bottom
   edge — the last Δ columns that nothing writes — and a whole card once Δ passes the card's own
   width. A card that is *entirely* missing, with the page showing through, points at the same
   failure at its extreme. A card that is intact but shifted by a uniform amount, with its own text
   in the right place inside it, points somewhere else entirely and I would go to the chunk
   translation instead.

Screenshots will not settle either; both answers are one sentence each.

---

## 9. The external review, triaged

It reviews this document, not the tree, and says so twice. Read it that way and the split is clean:
its strongest claims are the ones it derived from the two laws, and its weakest are the ones where it
had to guess what the code does. Four of its points change what I do, one I refuse, one is right about
the shape and wrong about the reason.

### 9.1 Taken: storage is not placement

Its §3.2 is better than my §4.1 and the difference is one sentence: **a texture allocation describes
storage, not placement.** My version derived `LayerSlot.origin` from the region and kept the field for
debugging. Keeping it is the mistake — a value that is both stored and derivable is a second
representation of one fact, and F1 is a disagreement between two representations. Derived-and-stored
can drift the day someone writes the other one; deleted cannot.

So §4.1 now deletes it from the copy path. `CopyBounds::of_slot` becomes a function of `(region,
slot)` alone — the grid from the region, the extent from the slot — `offset()` disappears with it, and
`plan`'s `Δ = floor(region.x − slot.origin.x)` disappears *because Δ is zero by construction*.

**Landed as a narrower claim than the sentence above.** The field itself stays on `LayerSlot`,
because content slots and filter targets are placed by it (`place_cached`, `layer_target`), and it is
what a trace or a dump reports as a texture's device position. What changed is that the retained copy
never reads it: its grid comes from the region, so the two can no longer disagree. The proposal said
"a retained slot carries no origin at all"; the tree says "no copy is allowed to read one", and the
second is the version that is true.

This settles F5 for free. There is no unsnapped anchor left to disagree with `snapped_to_texels()`,
because the snapped region is the only input.

### 9.2 Taken, and stated stronger: coverage, not extent

Its §3.3 says a positive copy extent does not prove the region was restored, and that the validated
plan should be handed to the executor rather than recomputed. The first half is right and my §4.2 was
too weak. The second half is hygiene rather than the fix: after §4.1 the planner is pure in `(host,
region)`, so a recomputation in the executor is *provably* the same plan — passing it along deletes a
call, not a class of bug.

The load-bearing part is the equality in §4.2: `hit ⇔ plan covers region ∩ host exactly`. Equality and
not positivity, because only equality can refuse. `landed` then becomes the planner's own answer
instead of an unconditional `true`.

### 9.3 Corrected: F8 was never about ordering

It writes that ordered submissions to one queue give correct ordering, and that merging the two
encoders "is not inherently necessary for correctness". Both true, and neither is the defect. F8 is not
that the blit happens too early or too late. It is that `apply_scroll_shifts` runs at `presenting.rs:97`
from `damage.scroll_shifts()`, and `begin_frame` then builds `writes` and `erased` from those same
shifts as though the blit had been inside `encode_scene`. A single queue orders two submissions; it
does not put the ledger in the arm that moved the pixels.

Its own conclusion is my §4.5 with the reason missing: "the logical frame boundary does not match its
execution and testing boundaries" is one `FramePlan` executed by two presenters.

### 9.4 Refused: property-based differential testing

Its §7 recommends randomised sequences of translations, clips, fractional scales, nested layers,
effect changes and evictions, compared against a full render. I will not write that, for two reasons
and one admission.

On this page, with fifteen backdrop readers, a random frame mostly fully repaints and never consults
the composite cache — the fuzzer would spend its budget where every path agrees. And a failure it did
find would be a random sequence I would first have to minimise before I could reason about it, which is
the luck-shaped test that produced three wrong conclusions in this file already.

What replaces it is in the tree: `verify_frame` renders a frame as planned and then again from
scratch, clearing the chunk and layer caches for the second arm (`verify.rs`), and reports where the
two disagree in device px with a bounding region. That is a differential oracle that cannot be wrong
about its own schedule. `RIODE_TRACE_FRAME` already records the plan that produced a bad frame — replay
a recorded frame, do not generate new ones.

### 9.5 Promoted: §4.4 is P0

Its §6 numbers are right and worse than mine. A retained composite at `INTERMEDIATE`
(`Rgba16Float`, 8 B/texel) over a 700×650 device-px region is 3.6 MB, and the lab's page keeps fifteen
of them: **54.6 MB at density 1, 218 MB at density 2, 492 MB at density 3.** Memory goes with the
square of density and the lab runs all three. `MAX_RETAINED_COMPOSITES = 16` is a budget in the one
unit that does not bound what it is budgeting.

A failed allocation is not a visual style. On an integrated GPU it is a dropped layer or a device
loss, and it is the only mechanism in this system that produces "some cards fine, some not" *with no
cache decision involved* — which makes it a competing explanation for the flakiness, not just a
resource concern. §4.4 moves ahead of §4.3.

Its "selective admission" refinement is the sharper half of the same point, and I am taking a narrower
version: F2 says every card misses on every scroll frame *by construction* (the shift clip is the whole
viewport in `writes`), so a composite whose region is moving is retained for a hit that cannot happen.
Do not admit it. That is a memory fix, not a correctness fix, and it says so.

### 9.6 Where it is describing a different engine

Its §2.3 (Rune) recommends instanced SDF primitives so that rendering is cheap enough that retention
matters less. That is a different renderer; its own comparison concedes the strategies are not
mutually exclusive, and on this tree the frame is not dominated by geometry — `scene_build` is 38.5 µs
idle in `roadmap/architecture.md`'s own measurements. Noted in §11 as a direction not to start.

---

## 10. The bisection ladder, which you can run today

`RenderOptions::reference` is documented at `options.rs:87` as "the conservative arm every equivalence
probe compares against … the only path that makes no claims", and for once the doc comment is exactly
true: under it the chunk cache forces a miss (`scene_build/rasterize.rs`), the content-layer cache
refuses (`layers/cache.rs:105`), the retained composite refuses (`layers/retained.rs:159`),
`begin_frame` replaces the damage with the whole target and clears (`scene/frame_setup.rs:56`, `:71`),
every pass materialises on its own (`Fusion::of(reference)`), and supersampling is forced to 1.0
(`options.rs:166`).

So the oracle the external review asks for already ships, and it is a bisector rather than a
test-infrastructure project. Three dials, cheapest first; each answers one question and no other.

| Dial | What it changes | Artefact gone means | Artefact survives means |
|---|---|---|---|
| `RIODE_REFERENCE=1 RIODE_SCALE=<density>` | no cache hit anywhere, full repaint, target cleared | the pixels were stale: F1/F2/F3/F8 — the partial frame disagreed with a repaint | the op stream writes it: the sink/density seam, a clip, or the effect chain |
| `RIODE_TEMP_FULL_CLEAR=1` | partial repaint, target cleared every frame | the damage plan under-covers what it reuses — F3's silent `None`, and F8's ledger | the composite copy writes it — F1's Δ |
| `RIODE_SHOW_DAMAGE=1` | tints the repainted set after drawing | — | look: is the artefact inside a tinted rect, on the edge of one, or outside every one |

Two conditions for a valid reading, both easy to get wrong:

- **Pin the density explicitly** (`RIODE_SCALE=2`, say). Reference mode forces `render_scale` to 1.0
  but `density()` (`options.rs:149`) is not forced, so a supersampled arm changes two dials at once
  and the result reads as noise.
- **Row one cannot see a blit defect** by construction: the reference arm repaints the whole target and
  never calls `apply_scroll_shifts`. That is F8's blind spot, and the reason row one rules the caches
  in or out while saying nothing about the blit.

I have not run any of this. Your window, your eyes; visual verification is yours.

It replaces none of §8 — the two questions there are still the cheapest evidence — but if you would
rather not characterise the artefact by hand, the ladder makes it characterise itself.

---

## 11. What this leaves of the architecture

The review's strategic half is right about direction and unhelpful about order, so this is the order.
Everything here is deferred work rather than part of this fix, and the file that owns it is named,
because a direction with no owner is a wish.

**One frame plan, two executors.** The highest-value structural item, and its §5 and my §4.5 are the
same item. It belongs in `roadmap/frame-integrity.md`, as the completion of the open "the blit moves
pixels that do not move on screen". Why it is first: every other item below is a fix, and this one is
the reason the class keeps escaping. A headless probe cannot execute the blit, so a blit defect is
invisible to the entire suite by construction, and the frame's ledger describes work a different
encoder performed. One `FramePlan`, executed by a windowed presenter and a headless one, with
presentation as an output concern.

**Content-space retention.** Its GPUI-Fast comparison is the strongest paragraph in the review, and it
converges on what I refused in §5.3 from the other side. All three things I withdrew failed for one
reason: a composite's validity in screen space is a *global* question, so any set handed to it either
under- or over-covers, and rect algebra cannot say "the same pixels are still there". Tiles make it
local — "this tile's content is unchanged" — which is the question the content cache already answers
correctly with `place_cached`. It is the direction, and it is not this fix: on the lab page all fifteen
cards are backdrop readers, so their pixels are not relocatable content at all, and a tile that samples
the environment is still context-dependent. §4.3's eligibility rule is its first commit, not its last.
Owner: `roadmap/scroll.md`.

**Cache value types.** Cheap, and it belongs in the same commit as §4.1: `ContentLayer { revision,
raster_key }` and `RetainedComposite { region, dependency_key }` over a shared allocation. The type is
how the law in §3 stops being a paragraph.

**Coordinate-space types.** Right idea, wrong moment. `Rect<Logical>` / `Rect<Device>` /
`Rect<Target>` would have caught the scale bug in `baad43e5` at compile time, which is the strongest
argument for it, and it touches every call site in the renderer, which is the argument against doing it
during a correctness hunt. First step, alone and later: one newtype at `command/sink.rs`, the seam
where the conversion actually happens.

**Cost-based partial repaint.** Flutter's lesson, and the one piece of it I would adopt verbatim:
partial repaint is a policy, not a commitment. Two reasons it matters here and neither is frame time —
it is the escape hatch that makes any residual defect survivable (paint everything and the artefact
cannot be stale), and it is the measurement that says whether the rest of this document's optimisations
are worth their risk. Owner: `roadmap/architecture.md`, behind the measurement gate that file already
demands of everything in it.

**Dependency tracking.** Its §4 transitive case is real: two overlapping backdrop readers, where damage
to one is a dependency of the other that no intersection sees. §4.6 is the cheap and sufficient answer
for a frame — order the propagation by paint order and let the set grow — and it is why I would not
build a dependency graph here. Two things remain, and neither is a graph. F7's cross-frame ledger
(`root_layer_regions` banked behind `fresh`) is the same ledger seen across frames and has to agree
with §4.6's within-frame set, which is why it is the next pass rather than a separate idea. And §4.6
is coarse: it invalidates a whole region where only some pixels changed, so per-tile content
generations are the refinement if the miss rate ever shows in a measurement. Neither waits on
anything but F7's census.

**What I would not start.** Instanced SDF primitives are a different renderer, and the frame here is
not geometry-bound. A rewrite is the other non-starter, and the review agrees: nothing in the shape is
wrong.

The one sentence of its I would keep as policy, and the reason this document exists at all:

> Every rendering optimisation must establish that its output is equivalent to recomputation; when
> that equivalence cannot be established, the renderer must fall back to recomputation.

This tree already has the fallback. It is `reference: true`, it makes no claims, and no shipped frame
ever asks it whether it agrees.

---

## 12. The second review, triaged

A second reading of the same document, from a different angle: eight claims, all architectural, none
reproduced against the tree. Its method is fair and its closing caveat is honest ("I have not inspected
the complete repository"), so the verdicts below are best read as *what the code says back*.

It also forces a question I had been answering too generously — **is the design wrong from the get-go,
or are the contracts wrong?** Three of the six preconditions this pipeline encodes do not hold, so
"contracts, not the design" put the line in the wrong place. What is true is narrower and more useful:
no failing precondition requires a mechanism to be abandoned.

| Precondition the design encodes | Verdict |
|---|---|
| A chunk's geometry is a function of content, scale and extent; position lives in the draw transform | holds — split-free, and the strongest thing in here |
| A content layer's texels are the same, plus extent | holds — `place_cached` is correct because position is free |
| A composite's validity is `damage ∩ capture`, for a composite that samples a capture | holds — implemented at `layers/retained.rs:175`, with `Invalidation::CAPTURE` and `Reach::sampling` behind it |
| A composite's validity is the **incoming** damage | **fails** — paint order is a dependency (F10) |
| A clip can be blitted | **fails** — nothing checks that everything inside it moved (F8) |
| A restore lands | **fails** — `landed: true` (F3) |

The failures are two representation errors (§4.1 deletes a field, §4.2 turns a claim into a plan), one
set that must grow (§4.6), and one blit that belongs inside the frame it describes (§4.5).

| Its claim | Verdict |
|---|---|
| 1. Incomplete dependency model | **Half right, and the right half is the important one.** One hop is implemented and correct; the chain is not (F10) |
| 2. The framebuffer has too much semantic responsibility | **Wrong framing, right conclusion.** Persistent pixels plus an exact ledger is what Rune proposes too; the fault is that nothing records what the framebuffer holds. `repair_scroll_overlays` is the symptom |
| 3. Correctness distributed across nine subsystems | **Agree with the list, not with the size of the fix.** Its `FramePlan` sketch is fine; the load-bearing part is that `writes` becomes writable during encode — a mutable record, not a struct |
| 4. Cache identity lacks semantics | **Agree on types (§11), disagree on keys.** `(key, revision, scale, extent)` is complete for content because the fractional offset lives in placement, not in the tessellation. The caveat would bite a cache that bakes the offset; this one does not |
| 5. Tests cannot establish frame correctness | **Agree, and it is half-built then stops.** `verify_frame`, `RIODE_REFERENCE` and `frame_coverage` exist; nothing runs the oracle in a gate, and the missing arm is the windowed one (F8). Property-based testing is refused, §9.4 |
| 6. Four-rect damage is prematurely restrictive | **Mechanism confirmed, severity wrong.** `MAX_RECTS = 4` with least-added-area merge (`render/hint.rs:43`), but the merge is a union, so it costs work and never pixels, and the tile infrastructure it recommends already exists (`TileMask`, `chunk_index`, `tile_damage_selection`). The real cost is narrow: a merged rect widens `writes` and evicts composites for changes that did not happen |
| 7. No cost model | **Agree, disagree with the remedy.** Its equation is unmeasured here, so no modelled admission policy; the cheap instrument is `reference: true` as a comparison arm plus §9.5's rule |
| 8. Optimization-driven, not semantics-driven | **Agree, and its five examples are one shape:** a check that lives one function away from its use (F3, F4, F5). That property is lintable; "an optimization must preserve semantics independently of others" is a wish |

Two corrections to its keep/redesign table. **Retained composites** should be kept, re-anchored and
gated — nothing in the mechanism is unsalvageable once the placement representation is deleted and a
reader is either footprint-checked or refused. And **damage propagation** does not need a new model; it
needs one property, that the set is monotone within a frame.

Read together, the two reviews say one sentence each. The first: the caches are keyed like content and
hold screen pixels. The second: correctness emerges from nine mechanisms cooperating instead of from
one plan. Those are the same defect at two scales, and both are answered by making the frame's record
authoritative — which is §4.6 and §4.5, and is why this document asks for those rather than for a
dependency graph.
