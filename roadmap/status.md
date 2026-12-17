# status.md — the ledger of every roadmap feature

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · `[PENDING]` awaiting the owner's decision · there is no `[~]` — see `.agents/roadmap-process.md`

One file per feature, named for the feature. There is no catch-all `roadmap.md`: a plan that covers
everything is a plan nobody can close, and "done" stops being answerable. Landed work leaves its
feature file — it lives in `documentation/` for the user-facing surface and in the git log for the
how. This table is the only place that says where a feature stands and in what order.

**Rebuilt 2026-12-19, ledger re-counted 2026-12-20.** Every flag in the folder was re-read against the working tree, one item at a
time, with the code quoted as evidence. What that pass changed: 21 items had already landed and left,
five files had no work left and moved to `keep_dont_delete/archive/` (records in
`docs/status-archives.md`), one review moved to `docs/research/`, fourteen `toolkit.md` deferrals lost
their premise and are open again, and roughly forty claims that the tree now contradicts were
corrected in place. Re-counted 2026-12-20 when `toolkit.md` left, and again 2026-12-21 when
`own-elements.md` and `table.md` joined — which is also when the totals were brought back into
agreement with the rows they sum. Re-counted 2026-12-21 when `video.md` joined, when `inline-flow.md` became
`rich-text.md`, and when five rows had drifted from their files. Re-counted 2026-12-22 when `units.md` left, and again the same day when eight reactive
feature files joined: the ledger is 30 rows: **132 open, 8 unverified, 32 deferred** — the three numbers are the sum of the
table, re-added 2026-12-22, because the previous totals had drifted from the rows by ten files and
sixty deferrals and a ledger that disagrees with itself is worse than a short one, and every row
is the count of its own file rather than of what the session remembered. Re-counted 2026-12-23, when `signal-read-syntax.md` joined (the ledger is 31 rows), and the same day when `unit-uniformity.md` joined: the totals had drifted from the rows again
(a rerun of the same sum disagreed with what the sentence said by twenty-three items), so the three
numbers above are the sum of the table as it stands, file by file. `length-capability.md` left when its own gate moved to `40PropReference` — the
one unit table is a page an author reads, and `length_census_tests.rs` now reads
that page. Three of the reactive files left the folder
the day they joined — `memo.md`, `reactive-call-reads.md`, `custom-hooks.md`,
`hook-diagnostics.md`, `callback-hook.md`, `reactive-read-capability.md`, `reactive-resource.md` and `application-state.md` landed with
their gates, so those files owed nothing — the last one as a research record, now
`docs/research/application-state.md`, whose verdict files the one piece of work it found
unbuilt as a row in `toolkit-system.md`.
Re-counted when `dsl-control-flow.md` gained the lifecycle defect the `examples/draw` demo found — a
flow node re-evaluates its body without re-creating its rows, so a hook owned there is disposed under
a painted child — the open total goes 153 → 154 and that file reads 5 open.
Re-counted when `dsl.md` gained its one p1 item — the file moves from `—` to P1, the
priority ladder takes it first and renumbers behind it, and the open total goes 171 → 172. The
same pass landed the container sweep, which closed one item and opened two in its place — the media
leaves, whose blocker is named, and the table column that tells an editor what the probe knows — so
the total goes 172 → 173 and `dsl.md` reads 2 open, then 174 when `perf-work.md` gained the GPU half
of the counter story.
Re-summed 2026-12-23 from this table's own columns, which is what the numbers above are defined to
be: it is **40 feature rows — 154 open, 7 unverified, 93 deferred**, and the sentence that read
31 rows / 132 / 8 / 32 had drifted by nine files and eighty-one countable items. The sum is
arithmetic over the rows; the rows themselves were *not* re-read against their files in this pass,
which is the separate job this ledger keeps owing. `perf-work.md` moved 25 → 28 here: one item for
the `opacity=` composite fold, one for the damage walk's rect epoch, and one for the bound-field
compare that replaces a whole-style clone; the last of those landed, and so did the unavailable-surface retry, so the row reads 26
open and the total 151, and the fold's first half landed inside its item rather than closing it. The row now reads 30 open: the stress suite's first measurement added the reconciler's depth ceiling,
and the same pass re-ranked the file by measured cost — two landed items left it, one paragraph became
an item, and eight instrumentation or investigation items moved to p2. The row's open count is unchanged
and gained no item: a 2026-12-27 pass wrote a `Budget:` line into each of the fifteen items that had none,
naming the arm and the metric that would answer it, and added the two workloads those lines need —
`scroll_storm/` (`tide`, `pingpong`, `grid`, and the unwindowed `flood` they are read against) and
`churn_storm/` (an input burst, a whole-state frame, and isolated layers under a moving transform).
Four instruments came with them: `frame.missed_deadline`, whose *mean* is the fraction of presents that
missed rather than one frame's bad p99; `frame.input_events`; `frame.reconcile_depth`, which turns the
reconciler's abort into a number on the rung below it; and `frame.allocations`, from an allocator the
harness installs. All seven scenarios were then run rather than assumed, which is what found the three
defects the demos shipped with — an arm that mounted its own default and timed out, two that demanded a
marker they never fired, and one that measured a still page and reported almost nothing. The first
readings are on the items; three of them move a ranking: input delivery at 151 µs per event (33 % of a
frame at 32 events), a whole-state frame that is 68 % reactive drain at 19.6 µs per changed row, and a
scroll jump that costs 6.5 ms more than a stride at an identical node count.
The long per-row history this table used to carry is `git log -p roadmap/status.md` — a ledger that
argues with the code is the thing this pass existed to remove.

Re-counted 2026-12-16 when `canvas.md`'s capability-boundary item became concrete: it was answered by a
written design, so it left, and four items took its place — the plane and its child, the window, and
the two contract holes the design does not close (accessibility for an unmounted item, and the three
readers that still treat a world rect as a window rect). That row reads 11 open and 1 deferred — the GPU-driven-rendering item, dismissed because the
measurements answer it (four draws, 0.17-0.33 ms of GPU against a 4.7-8 ms frame) — and the table sums
to **151 open, 8 unverified, 34 deferred** across 36 rows, file by file. Re-counted 2026-12-28 when `canvas.md` split in two along the seam the research note made
visible: `canvas.md` is now the coordinate space (`<plane>`, `<node>`, `PlaneView`, `Navigation`,
clamping) and `canvas-window.md` is mounting what is visible (`WorldWindow`, `ItemSet`, its
instruments) — the file was 302 plan lines against a 250 ceiling and held two capabilities, so the
plane's one `[L]` item became five landable slices, each deleting a piece of `examples/draw`'s
hand-rolled camera. The ledger is **36 rows — 157 open, 8 unverified, 35 deferred**, the sum of its
own columns after the split: 10 + 5 open, and 0 + 2 deferred, against the 11 and 1 the single row
carried, plus the plane page queued in `documentation.md` (2 open there).

Re-counted 2026-12-29 a second time, when `svg.md` was written: the ledger is **37 rows — 163 open, 8
unverified, 38 deferred**. The row is new work, not a re-filing — `<svg>` has always been an image and
nothing had ever said so — and the three things it builds on landed the same day: the path parser now
converts arcs, the scene already draws a path for `<vec>`, and `crates/core/riode-svg` flattens a
document to the shapes that command takes. The row reads 7 open because the owner called it critical:
the deferred list is now three items, each with the renderer capability it needs named.

Re-counted 2026-12-29 when `<plane>` landed: the item left `canvas.md`, so the row reads 9 open and the
ledger was **36 rows — 156 open, 8 unverified, 35 deferred**. The gate it carried did not leave with it —
the world-1e8 clause moved onto `<node>`, because implementing the plane proved a matrix alone cannot
hold a world coordinate at `f32` precision: a plane's local coordinate *is* the world coordinate, so
the precision has to come from the rebase that `<node>` does before layout sees the box. The
queue item for the plane page stays open in `documentation.md`, and it is now a landed feature's page
rather than a settled spelling's — the same 2 open there, one of them read first.

Re-counted 2026-12-30 when the `<svg>` tag switch landed: the item left `svg.md` (its gate is
`svg_tests::a_bigger_box_draws_the_same_picture_bigger`, measured through the built leaf, and the five
Hugeicons marks in `examples/images-demo` come from files) and three items replaced what it proved
missing — a document's ink reach, a pen that is not round, and the `fill=none` absence filed as
`[PENDING]` because it changes a scene command every sink reads. The row reads 9 open and the ledger
is **37 rows — 165 open, 8 unverified, 38 deferred**. The page for the feature was already queued in
`documentation.md`, and it now has more to teach: the tag draws a document, an inline body needs
literal `w=`/`h=`, and `tint` is `currentColor` rather than a multiply.

Re-counted 2026-12-30 when the round join landed: `join(miter|round|bevel)` is a stroke clause
(`PathStroke::join`, the ribbon tessellator's fan), `stroke-linejoin` reaches it through `riode-svg`,
and the three styles are pinned as three different pictures at one vertex
(`triangulate_tests::a_round_join_is_an_arc_where_the_mitre_is_a_spike`). The item left `svg.md`, so
the row reads 8 open and the ledger is **37 rows — 164 open, 8 unverified, 38 deferred**. What is
left is what a document can ask for and the scene cannot draw: a group's `opacity`, gradients, clip
paths and masks — plus the two stroke-side gaps the element has and the `[PENDING]` on `DrawPath::fill`.

Re-counted 2026-12-30 when the fill became optional: `DrawPath::fill` and `PlacedPath::fill` are
`Option<Color>`, so `fill="none"` is an absence rather than a transparent paint that still tessellates
— pinned on a headless frame (`path_upload::a_shape_with_no_paint_uploads_nothing` uploads one
triangle's 72 bytes for two paths, and the old behaviour fails it). `<vec>` states the same rule for a
colour whose alpha is zero, so an icon drawn as a stroke stops paying for a surface nobody can see.
The item left `svg.md`, so the row reads 7 open, none `[PENDING]`, and the ledger is **37 rows — 163
open, 8 unverified, 38 deferred**.

Re-counted 2026-12-30 when the demo bench moved onto the tag: `examples/draw`'s chrome draws its five
marks as `<svg>` documents instead of `<vec>` paths, `icons.rs` stops holding hand-wired `PathStroke`s,
and `draw_paths` gates documents with the same parse the element runs (`SvgTree`, now reachable as
`riode::svg`). One item came back with it: the five vendor files are not in the repo, so the row reads
8 open with one `[PENDING]`, and the ledger is **37 rows — 164 open, 8 unverified, 38 deferred**.

Re-counted 2026-12-31 a second time, when the owner looked at the toolbar and called the icons
"horrible": `vector-coverage.md` is a new row, because the engine's picture quality had never been a
workstream at all — `svg.md`'s items are all *what a document may ask for*, and no item had ever asked
whether what is drawn is right. The numbers this row exists for are in `tests/geometry_coverage.rs`: a
1.5 px stroke at one sample per point lays down 143.7% of its area with its worst pixel 0.47 of a pixel
away, two samples per axis give 119.8%/0.22, and coverage is 100%/≤0.34. The row reads 2 open and 3
deferred, so the ledger is **38 rows — 166 open, 8 unverified, 41 deferred**.

Re-counted 2026-12-31 a third time, when the bake was wired: `sink::path` now hands each paint to
`command/path_tile.rs`, which bakes exact coverage for any path under 96 device px a side and draws it as
one atlas quad through the glyph pipeline — the mask ink, the tint on the vertex, the slot claimed per
frame so a repack cannot move a cell under cached UVs. `tests/geometry_coverage.rs` was retargeted from
its floor to the target in the same commit and passes: **102.5% of a 1.5 px stroke's area with its worst
pixel inside 0.34**, where stamping triangles measured 143.7% and 0.47. The landing left the row at 3
open, not 0: the large lane is still point-sampled, and the 2.6% the bake still owes is the tessellator's
own overlapping fans rather than coverage's. So the ledger is **38 rows — 167 open, 8 unverified, 41
deferred**, and the pen-and-pixel-grid decision is still the owner's. The same look found a
defect in the dial meant to mitigate it: `WgpuRenderer` began at scale 1.0 whatever factor the context
had allocated its target at, so a supersampled context drew a half-size frame — which is why every
headless probe of the feature measured `143.7 / scale²`. Fixed, and `geometry_coverage`'s second arm is
its regression test.

Re-counted 2026-12-30 when the bench's marks became vendor files: `examples/draw/assets/hugeicons/`
holds five SVGs taken from `@hugeicons/static` 0.1.5 and **byte-identical** to it, `icons.rs` draws them
through `include_svg!` so a malformed one is a compile error, and `draw_probe` counts the path ops the
toolbar produces (10 for five documents plus the grid's own path) so a silently-blank mark fails the
probe instead of a screenshot review. The `[PENDING]` item left, so the row reads 7 open with none
pending and the ledger is **37 rows — 163 open, 8 unverified, 38 deferred**. The vendoring also retired
the hand-written `PathStroke` wiring the icons used to carry, and the `tint` prop that reached nothing.

Re-counted 2026-12-31 when `riode-icons-hugeicons` landed: the set is vendored inside the engine (4 497
files, byte-identical to `@hugeicons/static` 0.1.5), `<Icon i="minus-sign" />` resolves its name **during
expansion** and hands the vendor's document to the `<svg>` leaf, and a typo is a compile error printing
the four nearest names. `examples/draw` draws its five marks through the component and no longer vendors
copies of them, so the bench's bytes and an app's bytes are one file. The compiler side had one gap, now
closed: `#[prop(grammar = …)]` emitted a parsing arm only for `Option<_>` arguments, so a custom grammar
on a plain argument was silently never invoked — `crates/core/riode-core/macros` names the framework-grammar
case instead of lowering it there. The icons page is queued in `documentation.md`, which reads 3 open, so
the ledger is **37 rows — 164 open, 8 unverified, 38 deferred**.

Re-counted 2026-12-31 when a silhouette became a coverage field: `coverage-shapes.md` is a new row,
because the canvas's cost had been filed as a rendering defect and the answer turned out to be a
vocabulary rather than a faster tessellator. What landed in this commit is the stage the mask
vocabulary was missing: `mask="polygon(50% 0%, 100% 38%, 19% 100%)"` — corners in percent of the box,
CSS's own spelling with the `%` optional, and **one shader module for any corner count** because the
corners are uniform lanes with a ceiling of 24 rather than a generated body per shape. A concave
outline is inside where its edge crossings say so, so a star's arms and a bubble's tail are the same
stage as a triangle. Three gates: the grammar's refusals
(`mask_tests::a_polygon_refuses_what_is_not_an_outline`), the lane packing the shader reads back
(`polygon_tests::a_corner_lands_in_the_lane_the_shader_reads`), and naga compiling the emitted module
for a star unioned with a triangle
(`naga_suites::mask::a_polygon_stage_validates_in_the_phase_it_lands_in`). The count was taken from the
table, not from the paragraph above it, which had drifted: the rows summed to 166 open, 8 unverified and
42 deferred before this one. The new row reads 5 open, so the ledger is **39 rows — 171 open, 8
unverified, 42 deferred**. `--fps 60` then showed the freeze is not the present rate — it is the
presentation engine on its own schedule — so `RIODE_PRESENT=fifo|mailbox|immediate` landed as a dial
(`options.rs`, honoured by `pick_present_mode` on the boot path and every reconfigure) to separate
the present mode from the compositor without a rebuild. `box(30%)` landed with it — a radius that is a percentage of the box's short side and says so in its
own uniform lane, which is what a silhouette needs since a corner stated in points pinches as its box
grows — and `RoundSquare` moved with it, because a rounded square was the one mark whose outline was a
`box` all along. The container form followed: a mask on a node with children now opens its layer and cuts everything
inside it (`MaskCut::Content`), the tree decides it in `layer_decision`, and the answer rides
`BeginLayer` to the composer and the lane writer — because the phase the cut lands in was inferred
from a composite chain, which a mask-opened layer does not have, so a mask that isolated would have
cut the surface *inside* its own layer and left the children uncut. A content cut also has to land
through a composite *program* rather than the plain blit: `end.rs` takes the chain when the cut is
`Content`, since the blit pipeline has no coverage stage. The demo followed in the next commit: nine
of the catalogue's fifteen marks
hand a silhouette to `MaskedMark` instead of a `PathData`, and `draw_probe` still passes its geometry
end to end (the created shape lands at the board's middle, the resize and zoom sizes are unchanged,
the pan moves the world by exactly the drag). The five that stayed are the ones a mask cannot state —
three stroked, `Bubble` (a rounded box plus a tail) and `Document`'s folded edge — and no probe counts the board's path ops yet, so what the nine bought is asserted as geometry
and left to the developer's eye.

Re-counted when `coverage-shapes.md` finished. The last five marks left the path pipeline — `stroke(…)`
for the three the pen draws, `inset(…)` for the bubble's body, and the container form for nothing in the
catalogue but every page that has one — and the grid followed them: `dots(…)` is a lattice stage, so
`grid.rs` hands it a pitch (the projected world step), a radius and a phase (the projected world
origin), and `draw_probe` reads 9 path ops where it read 10, all of them a document's. The row's last
item was written as "the quad belongs to the plane's own paint"; a mask stage was the better answer
because it needs no new leaf and composes with everything the vocabulary already does — a card's dot
background is the same term cut by a `box(30%)`. Three gates: `dots_tests` pins the four lanes the body
reads back, `mask_tests::a_lattice_takes_a_pitch_and_a_radius` pins the px-only refusal that keeps a
lattice a lattice, and `naga_suites::mask::a_lattice_validates_and_composes_with_a_box` compiles it
against a rounded box. So the ledger is **39 rows — 167 open, 8 unverified, 42 deferred**, the row reads
1 open, and what remains in it is the composer's one-lane-per-argument limitation.

Re-counted 2026-12-16 with nothing moved, which is the point of the entry: the owner reported that
`examples/draw` "takes more than 1 second to register the click sometimes", the canvas frame was
measured for the first time (pan 0.50 ms, drag one rectangle 3.74 ms with 11 commands for 6 % damage,
zoom 4.22 ms with a 25.2 ms max — a throwaway probe, recorded in `perf-work.md`'s latency item and in
`canvas-window.md`'s `canvas_plane` item), and **no item was added, deleted or re-ranked**, because a
measurement that rules the obvious causes out is not work. What landed with it is the counter the
report needs: `FrameDiagnostics::input_wait`, four tests, `stats.rs` printing it as `input wait X ms`,
and `examples/draw/main.rs` installing `fps::Fps` + `stats::Stats` — that demo had no readout at all
while `mask_lab` had both. Totals are unchanged: **39 rows — 167 open, 8 unverified, 42 deferred**.

Same day, the owner's first readout, one click, which is recorded in `perf-work.md`'s latency item
rather than counted: `frame 1033.17 ms` with `input wait 2.9 ms`, `compile 0.01`, `layout 0.01`,
`0 layers`, `0 draws` and **`raster 1032.85`** — the second is inside the raster stage, in a column
the line did not print. `stats.rs` now prints `acquire · view · pre · plan · submit · present` beside
it. The same line shows the app presenting **287 frames a second** while settled, and
`FpsLimit::Auto` resolving to the platform's rate *or a constant 240* (`pacing.rs:44`), which is
recorded and deliberately not changed in the same breath as the measurement.

The next run placed it: `raster 1029.63 [acquire 1011.96 …]` — the block is wgpu's own one-second
acquire timeout (`wgpu-core-30.0.2/src/present.rs:32`, `FRAME_TIMEOUT_MS = 1000`), hit because ~292
frames a second are handed to a compositor that is the only thing able to release a swapchain image,
and our recovery arm answers a timeout by rebuilding the swapchain and retrying, which is why the
click lands a second late rather than failing. Recorded in `perf-work.md` with the two fixes it needs
and the reason the second one is a decision. Totals unchanged again: **39 rows — 167 open, 8
unverified, 42 deferred**. Re-counted when the same investigation measured what the click's remaining
milliseconds are — six pipeline builds, `reopen` 1-2 ms against `open` 21-24 — and found that the
compile walk culls what it does not draw, so no material can be built before the frame that draws it:
`perf-work.md` gains the prewarm item, its row reads **23** open, and the ledger is **39 rows — 168
open, 8 unverified, 42 deferred**. The next pass read that click back and found the recorded reason was
wrong: `input_latency_ns` is `input_wait_ns` plus the frame
(`crates/bench/riode-bench/src/config.rs:136-145`), queued input is dispatched before the passes
(`runtime/engine/frame.rs:181`), and `present_one` presents the frame that dispatched it — so a click is
painted by the frame that learns about it and no click path can go below one frame boundary. The press
activation the same investigation recommended therefore saves the *hold*, 50-120 ms of a person's click,
not a frame, and it landed as a *derived* moment instead: `Activation::Auto` is the default, so a click
fires at the press unless something in the press chain can still take the press back — a drag or swipe
handler, a selectable run, clickable content, `on:long-press`, `on:pointer-up`, or a contact that can be
joined by a second one (`input/activation.rs`, `input/router.rs::press_cancellable`). The `on:press`
rename that would have unified the vocabulary is recorded as *not* landed, with what it would cost. `documentation.md` gains
the activation note and reads 3 open, and the ledger is **39 rows — 169 open, 8 unverified, 42
deferred**.
## Tags

Every item carries one tag, written directly after its flag and before the bold title:

```
- [ ] 🧭 **The `<g>` literal-property inventory** — …
```

| Tag | Name | What earns it |
| :-- | :-- | :-- |
| 📊 | benchmark | the item builds or repairs a measurement: a workload, a baseline, a census, a probe harness, a fixture whose numbers a decision rests on |
| 👁️ | visual testing | the deliverable *is* an eye — a frame on screen, a quality judgement no assertion can give. An item carrying it names, in its gate, the assertion that stands in for the eye and the one thing only a person can judge |
| 🔬 | research | the deliverable is knowledge, not code: a spike, a measurement whose answer changes the design, a question that must be settled before the work can be written down |
| ⚡ | performance | the item exists to make something cheaper — passes, allocations, copies, bytes, frame time. A renderer item that only restructures is not ⚡ |
| 🧭 | DSL | it changes what an app author writes or reads: a tag, a prop, a hook, a grammar, an error message, a page that teaches the surface |
| 🧱 | refactoring | same behaviour, different structure: a module move, a crate split, an extracted trait, a deleted duplicate |
| 🐛 | bugs | something is wrong *today* and the item fixes it: a defect, a false doc line, a gate that cannot pass, a claim the code contradicts |
| 🔒 | security | isolation, capabilities, secrets, auth, trust boundaries, input that came from outside the process |

A ninth tag is a cross-reference rather than a category: `[adversarial/<id>]` after the emoji names the finding an item answers, in `adversarial.md` (A01–A21 architecture, R22–R26 rendering, T01–T09 text). Every item filed from that review carries one, so `grep -rn '\[adversarial/' roadmap/` is the review's open work and nothing else — see `.agents/roadmap-process.md`.

The tag names the **work**, not the subject: an item about the renderer that makes it faster is ⚡,
not 🧱; a docs page that teaches a spelling the parser rejects is 🐛, not 🧭.

Two tags are allowed when an item genuinely needs two kinds of work, primary first — `🐛⚡` for a
leak that is also the frame-time win. A third means the item is two items.

Housekeeping that fits none of the eight — a test run nobody has done, a stale scratch tree — takes
🧱, because what it repairs is the repo's structure.

The tag always sits in the same place, immediately after the flag. Eleven deferral lines in
`audit-defensive.md` and `toolkit-system.md` carry no bold title at all; their tag is still the first
thing after the flag, which is the position that matters.

## Priority

The order is the owner's call, re-set 2026-12-19 after the audit. It answers one question — *what
should be worked next* — and it is deliberately **not** the open count: `glass.md` has the second-most
open items and sits below the code that runs it.

The four tiers, in the order they are decided:

1. **A wrong frame or a wrong box beats everything.** The framework's output *is* the product; a
   layout or a paint that lands somewhere the author did not ask for is not a rough edge.
2. **Then the instrument or the decision other work is waiting on.** A harness nobody trusts makes
   every finding it produces unfalsifiable; an undecided spelling gets more expensive every week.
3. **Then fidelity, coverage and contract work whose cost is known** — the absence no user meets
   directly, and nothing else is blocked behind.
4. **Then housekeeping, and whatever is blocked on a person.**

### P1 — wrong today

**`cli.md`** — high-priority app-author surface: bring project setup, lint, benchmarks, development/release runs, LSP launch and Flatpak packaging behind one CLI; define the project manifest and builder/update behavior.

1. **`dsl.md`** — the value channel, and it is first because an author meets it in the first prop
   they write: `fill=0x…` painted and the signal of the same colour did not. The setter sweep is in
   — every container prop, the viewport's five, a run's `z`, the replacement leaves' `src`/`fit`/`tint`
   and a `<vec>` path — and `prop_channel_probe.rs` holds it. What remains is `dash`, a write onto
   `stroke` rather than a slot of its own. p1 by the file's own definition — a capability that is
   expected and absent.

2. **`glass-renderer.md`** — the effect execution model. Every glass, blur, shadow and layer card
   runs through it, and the item list is mostly "the plan and the executor disagree, and only the
   picture shows it". Start here because a capture or damage defect is wrong pixels in the shipped
   engine, not in a lab.
3. **`layout-dsl.md`** — nothing open, two `[PENDING]`, and the first is the biggest open question in
   the DSL: whether a stated pixel size is a guarantee or a suggestion. Today `layout/min_size.rs`
   says a `Fixed` size is the flex *basis*, so `w=200` yields under pressure — which decides `min-w`,
   every layout written after the answer, and what `fit(min)` reads off a box that states a size.
4. **`windows.md`** — a second window and the popup loop landed, `xdg_popup` and per-window
   extensions did not. The registry
   is real (`WindowSlot` per declaration, events routed by surface), a view asks with
   `use_window().show(key)`, each window owns a runtime, and windows open lazily because `winit` hands
   out the window target inside the loop and nowhere else. The `<popup>` leaf is in as well, in both
   of its shapes: a host that can make a surface gets the ask, and one that cannot gets the tag's own
   `fixed` overlay with the grab written as a full-window box a press outside lands on. Left:
   `xdg_popup` — the one thing that would let a menu cross the window's edge — and extensions that
   know which window they run for (p3, which is also why a code swap reaches one window at a time).
5. **`documentation.md`** — nothing queued from `wayland-outputs.md`: the layer-shell host has its page
   ("A dock, not a window", `81LayerShell.mdx`), which says what a layer surface is, the two surface
   policies, `ExclusiveZone` and its three answers, one surface per output, and the two limits (one GPU
   device per surface, no output chosen by name). Eight page items closed in two sessions (the track
   vocabulary with `fit(min)`/`fit(max)`, the child-side alignment props and the sharing groups,
   `#[prop(...)]`, the viewport's bar/keys/wheel, one-draw batching, what publishes the a11y tree). The
   site is the front door; it now says what the tree does.
6. **`frame-integrity.md`** — nothing open as of 2026-12-20: the `fixed` box inside a scrolled clip is
   now repainted by right, and `damage_tests.rs` is the two-frame proof.
7. **`wayland-outputs.md`** — the layer-shell host keeps one session per output now, so a bar covers
   every screen and a hotplugged one joins on its own. What is left is cost and choice: one `wgpu`
   device per surface, and no way to name the output a shell wants.

### P2 — the instrument, or a decision the rest waits on

8. **`glass.md`** — the harness first. `reach_calibration`'s own `Tap` control is blind and two of
   the six ports are outside it, so *no* declared reach in the lab is verified. G1/G3 (the appearance
   flag and the mode selector) come next because they gate the rest of the audit; the fifteen
   per-shader findings are mechanical once the harness can tell a short reach from a generous one.
9. **`presence.md`** — two of five landed on 2026-12-20: `use_enter` closes the asymmetry the exit hook
   had, and a pending removal is now a fact the inspector states (`leaving 0.12s · clock · blocks the
   swap`) rather than something only the trace log knew. Three `[PENDING]` remain, all one subject:
   what the exit contract is allowed to wait for. They are cheap to answer and expensive to leave,
   because every removal in every app obeys whichever answer is current.
10. **`architecture-text.md`** — the capability table (Phase 7) is the open code; the platform's fonts
   are the default now (2026-12-21), which closed the parked fallback item — a script the bundled face
   does not cover reaches the machine's own face, and the emoji-in-prose limitation went with it. One
   `[PENDING]`: the hinting threshold and the moving-Y phase are product policy, and only an eye on a
   real display can settle them. Two `[?]` want a read of a written policy, not code.
11. **`render-contract.md`** — two of three landed 2026-12-20: the paint ABI lost its only value type
    (`Pass: Any` + `concrete::<T>`), and the composer no longer enumerates the shipped paints — it reads
    `riode_primitives::ships()`. One item left: a glyph shadow that should be a pass, not a payload.

### P3 — fidelity and coverage, cost known

12. **`caveats.md`** — twelve accepted gaps. The counts and the doc-gate numbers were corrected on
    2026-12-19 and are cheap; the 63 baselined files are a campaign.
13. **`animation-engine.md`** — two measurements before any code: one release mid-drag phase line,
    and the scope the culling costing already produced (>100-draw subtrees).
14. **`toolkit-system.md`** — the whole `wayland` crate and a real per-channel pipewire peak backend.
15. **`scroll.md`** — nothing open as of 2026-12-20: a click reads the bar it landed on (the bottom
    bar no longer pages `y`), `track-click="page|spot"` states the two platform behaviours, and
    Option inverts whichever is configured. The file keeps the decisions.
16. **`never-crash.md`** — nothing open as of 2026-12-20: the dev console's sixteen locks, the callback
    budget's warning list, the toolkit's `Backlog` and the runner's wake handle all moved to
    `parking_lot`, so the poison spellings are gone from every non-test file. The file keeps the policy.

### P4 — blocked on a person

17. **`justify.md`** — no flags at all and genuinely undone: `word-align` does not exist, and
    `TextAlign::Justify` still only redistributes slack. The file is the plan and the research.
18. **`crate.md`** — one `[PENDING]`: two repository directories are unclassified.
19. **`dsl-control-flow.md`** — five items: the eye on the refusals, the `{expr}`-child gap, the lost presence *mode*, a re-evaluated segment disposing handles its painted rows still read (`stale SignalId`, reproduced by `examples/draw`'s picker), and the children lowering owing the lint gate (file-length on `component_expr.rs`, `needless_borrow`, `too_many_arguments`). First item: run the demo and confirm the parser's
    refusals read right where an author meets them.

## Status

| P | File | What it is | Open | `[?]` | `[!]` | Now |
| :-: | :--- | :--- | --: | --: | --: | :--- |
| P1 | `svg.md` | the SVG the engine draws — parsed to paths, painted as vectors | 7 | 0 | 3 | **the owner's verdict, 2026-12-29: critical, and "perfect" is the target.** The first half landed 2026-12-30: `<svg>` is its own leaf (`SvgElement`), the markup ships as text — a file through `include_svg!`, or an inline body wrapped in the root it cannot state itself — the element parses it once at build, and one `DrawPath` per shape carries the geometry, with the pen scaled by the same box (24-pt and 96-pt prove it), and a stroke's corner rounded the way the file asks (`join(round)`, which every vendored mark spells). No rasterizer is linked anywhere in the compile path, and `<img src="x.svg">` is a build error naming `<svg>`. The bench draws five files exactly as Hugeicons ships them (`@hugeicons/static`, byte-identical), so a difference between the toolbar and the vendor's own drawing is an engine defect. Left: a group's `opacity`, gradients, clip paths and masks, an ink reach that can see the box, a pen that is not round, the op-count measurement, and `src=` at runtime — and `DrawPath::fill` is now the absence it should have been — a stroke-only shape generates no fill geometry at all. The set itself now ships with the engine (`riode-icons-hugeicons`, the vendor's files and a name checked while compiling), so the remaining paint gaps have real documents to be measured against. Filters, in-document `<text>` and SMIL are deferred with their reasons — a filter graph is a renderer pass compile, not a parse. |

| P1 | `vector-coverage.md` | the frame integrates its geometry — what a 1.5 px pen is actually drawn with | 3 | 0 | 3 | **the owner's verdict, 2026-12-31: the icons look horrible, "anti-aliasing way off", critical.** Measured rather than argued: a Hugeicons mark is a 1.5-unit pen at 24 points, and the frame writes a pixel when its *centre* is inside the shape — one sample, no coverage — so the pen is painted as one or two whole pixels chosen by its subphase (67%-133% of its weight) and every edge staircases. `tests/geometry_coverage.rs` puts that number in the tree: 143.7% of the stroke's area with a worst pixel 0.47 away, against 119.8%/0.22 at two samples per axis and 100%/0.34 for coverage. The supersample dial works and is not the fix — it band-limits, it does not integrate — and it was hiding a defect the file records: the renderer started at scale 1.0 whatever the context's factor was, so a scaled context drew a half-size picture and no headless probe could see what the dial did (fixed). The route chosen is a small-path coverage tile in the sink — Skia's "small path" cache, the same shape as the glyph atlas this engine already draws text with. Also filed: the pen scales with `size` and no leaf rounds its device rect, so a mark in an odd-width button lands on half-pixels by construction. MSAA on the frame target and analytic feathered edges are deferred with their reasons. |
| P1 | `cli.md` | one app-author CLI for setup, development, checks, LSP and packaging | 1 | 0 | 0 | settle the Cargo-conventional `new`/`init` split, safe context-aware planning, package-local config, builder/update behavior, and packaging commands before implementing the installable CLI |
| P1 | `render-architecture.md` | shared scene publication, generations, correctness and resource budgets | 7 | 0 | 0 | define publication/damage contracts and differential probes before temporal or spatial decoupling; likely files are mapped per item |
| P2 | `perf-work.md` | frame responsiveness under load | 23 | 0 | 0 | audit work proportionality, and it now has its counters: the frame is a partition of itself (`unattributed` measures 3-12 µs on frames from 1.3 to 37 ms) and every pass reports what it walked. A 2026-12-26 pass took the four highest-confidence terms. The drain's superlinearity was found and fixed: registering a read scanned the readers the signal already had, so the nth row of a page paid n comparisons and the frame paid n²/2 — `frame.drain_ns`'s 2.2 → 3.2 → 4.3 µs per binding over 1 000 → 4 000 rows. The audit's two unpriced stages now have prices: `marker.text_shape` splits the shaping funnel into the lookup and the work, and `frame.layout_nodes` is the node count `frame.layout_ns` never had, because `frame.layout_visits` was always the number of regions the box report keeps. The report that keeps them was quadratic inside layout — it scanned every rect in the frame per node — and is bounded to the subtree now. First findings, 2026-12-15: a per-frame signal read by every row costs a full binding evaluation per row (1.1-3.6 µs each). Two walk defects are fixed and measured — the queued-observer dedupe was quadratic (4 000 rows: 87 ms of tick advance, now 0.86 ms) and the host waker fired once per subscriber (4 000 queued wakes per frame). The walk-bound arm's frame went 120.3 → 20.0 ms; what is left is the binding application itself, at 3.0 µs each when 468 of 500 change nothing. Then the CPU frame instruments before renderer optimization; the CPU half of the stable counters is measured (in-process `perf_event_open`, per frame) and the GPU stage timings are metrics, while the GPU half (invocations, primitives) stays an open decision demoted by data — no measured rung was GPU-bound. A verification pass over the four candidate wins opened one item — `opacity=` isolates a node into its own layer at any value, `opacity=1.0` included — and wrote down, with file:line, why the cheap form of each of the other three is either unsound (`place_child` translates a child without marking it, so the damage walk cannot prune on `SUBTREE_DIRTY`) or a stated policy change (memos carry no equality filter by contract). The instrument for the follow-up is a seventh workload, `bench/material_density`: a grid of shader-bearing boxes climbed at a fixed covered area, in three arms one axis apart — no material, an instanced single-pass stage, and the same stage behind a composite — so that a cost rising with the box count is per-box overhead and a cost that stays flat is fill rate. The measurement named the per-draw term (~2.6 µs of CPU per draw against a GPU that takes 0.19 ms for all 2 051 of them) and, one layer down, why the instance lane never fired: it keyed on the five `Arc` addresses of a paint's chains, and `Chain::collect` allocates one per element, so no two boxes of one `fill=` ever shared a key. The lane now keys on the pipeline cache's own composition signature — the program — and `op_key` keeps the address key where being too fine costs nothing; the reading it owes is `frame.draw_calls` on `material_density.plain`. The same pass checked the damage-cap policy and found it is not cheap: the walk also maintains three memos per node, so bailing out mid-walk would damage from a stale position and cull with a stale bound — the cap waits on the same moved-subtree witness as the rect epoch, which is why those two findings are one item. A stress suite now sits beside the other workloads (`bench/stress`, five arms whose cheapest rung is already hundreds of elements, every element its own colour and every arm moving every frame) and its deep-nesting arm settled the claim this file had been repeating: at 512 levels of concentric 1pt-bordered boxes the frame is 3 076 ops and 3 076 draws in one pass, `raster_ns` 9.7 ms against `gpu_scene_ns` 4.8 ms, and `layout_ns` 0.7 µs — depth costs nothing per frame once laid out, the per-op price is the whole cost, and the GPU climbs only when a page genuinely paints over itself (`material_density`'s 40:1 becomes 2:1 here). The same arm found a limit nobody had measured: `ContainerDef::reconcile` is recursive, four frames a level, and a 1 024-level subtree aborts on the default 8 MB stack — filed as a p3 item rather than a p1 one because real pages sit under a hundred levels. The file was then re-ranked by measured cost instead of by the order the questions were asked: p1 is now the four terms with a unit price (0.29 µs per node per frame for the whole-tree compile, 400 ns per node for the damage walk, 55 µs per isolated box, and one op per element at 0.4-0.8 µs in each of four stages), the backend's 0.6 ms fixed floor (an [S] that makes every small rung readable), and the two questions nothing measures — presentation latency, and the stages the audit still owes. Eight instrumentation and investigation items moved to p2, the nested "one op per element" paragraph became its own p1 item, and the two landed items left the file: the bound-field compare is closed outright, and the unavailable-surface retry's one residual — the wgpu no-formats branch itself — is carried by the latency item. Two of the four p1 terms have since landed (the compile walk and the damage rect epoch), and a 2026-12-27 read of the codebase gave the rest of p1 its confidence. The drain's unit is neither registration nor the mark — the three domain subscribers are memoised per node, and `mark_dirty` is a small-vec push plus an ancestor walk that stops on the first parent already marked — it is the rebuild of every child of the changed list. And a container's terminal `mark_dirty(MEASURE|LAYOUT|PAINT)` is **unconditional**, so a windowed page re-solves every mounted row and every nested child on every frame: 63 % of tide's frame, 76 % of pingpong's, 39 % of grid's. That one call is a new p1 item; a rung of the same read also closed the flood arm's anomaly, which was a defect in the workload's own driver and not in the engine, and the mark itself landed the same day. That fix needed an arm the suite did not have — `scroll_storm.scenario.restate`, `flood`'s page with the driver moved from the rows to the list — which then answered what the other four could not: a restated page reports **0 dirtied nodes, 0 layout nodes, 22 µs of compile and 40.6 ms a frame**, against `flood`'s 8 001, 12 004, 2.19 ms and 388 ms for the same mounted set. The same measurement found the next two p1 items: a paint's equality is its address (`Chain`/`ShapeContainer` compare by `Arc::ptr_eq`), so that page with a `fill=` and a stroke reads 8 001 dirtied and 680 ms — the largest single term in the suite — and once that is answered the floor is the rebuild walk itself, 3.3 µs per node for elements that equal the ones already in the tree. Neither is fixed; both are recorded.
have since landed, both on a witness instead of a proof. A chunk boundary is taken where the box's
size does not read its content, every sibling after it is a chunk root too, and no in-pass
`stroke=` band sits above it (`compile/chunk_rule.rs`, called by all three membership walks); the
damage walk prunes on a per-node rect epoch whose aggregate is lifted at every door that moves a
box, which retired `StaticProof` and `frozen_subtree` with it. Both carry a debug cross-check that
re-derives the claim the expensive way and fails the node that disagrees. Both also corrected
their own gate: a flat list of 8 000 rows cannot get under 100 damaged nodes, because the walk
must read each sibling to know it did not move — what the epoch buys is the interior of every
subtree it can skip, and the flat-list fix is walking from the stamped set instead of the root. The
third term landed under it: the wgpu emitter now folds one program's disjoint boxes into a single
draw as it writes the stream (`command/batch/fold.rs`, keyed and padded by the planner's own two
rules), so the plan is handed four ops instead of two thousand. It reaches one op, so the planner
still folds what sits across an op between — and `frame.instance_blocked` now counts only that
remainder, which makes zero mean the opposite of what it meant before. The fourth landed under it, one
layer up from where it was planned: a layer whose only job is a pointwise composite over content that
cannot overlap itself is dropped at the head of `Batch::plan` and its stage appended to each member's
own surface, so `opacity=` stops costing a target and a 55 µs effect draw per box — the six facts it
refuses on are the six ways that fold could change a pixel, and the ten tests are one accepted case
and nine refusals. The reverification of those four landed terms found three defects and closed them:
a `then_some` that evaluated `group - 1` for the first group (an underflow panic the moment a phase
chain split into two fusion groups), the emitter fold being baked into the chunk cache without the
placements it was still holding — live frame right, every replay of that bake short one or more boxes,
now `Batch::seal_fold` before the snapshot — and the composite fold dropping the layer's *own* bundle,
which `begin_layer` stamps into the target before the body runs. Two of those were the fold's own
failure shape arriving on schedule; the third was older and worse: the instanced lane hashed the
program and not the payload, so a batch of differently-coloured `fill=`s painted every box in the
first one's colour — `scene_fuzz` could not see it because both renders were wrong the same way, and it
only surfaced once the emitter fold started forming the batches. `key::hash_payload` hashes each pass's
lanes through `Pass::params`, which corrects the planner's lane too, and
`tests/batched_surface_payload.rs` pins both halves of the claim — each one was verified by disabling
its fix. Two of the five owed readings were then taken, on commit `d5a348dd`, and they disagree with
each other in a useful way: the rect epoch is finished (`edit_latency.control` visits **2** nodes at
8 000 rows where it visited 8 004, for 0.95 ms of a 30.07 ms frame), while the chunk rule does not fire
on that shape at all — the same frame spends **28.41 ms** in compile, 94 % of it, climbing ×2.7 per
doubling of the row count, so an item whose gate asked for under 0.5 ms is unmet and now re-scoped
against a flat list rather than a nested page. The composite fold reads clean on `proportion`'s opacity
arm (201 passes at 100 rows before it, 21 now, 1 from 200 rows up, geometry flat at 3 530 triangles),
with one rung that keeps 20 passes the next one loses, filed as an anomaly. What still blocks is the
bench tooling: `material_density` rejected every run as missing `frame.pre_encode_ns` (or `view_ns`, or
`present_call_ns`) — the three spans the fixed-cost item added — although the same workload recorded
complete runs by hand under the same environment, which gated three of the five readings; that is fixed
(two hand-kept tables in `recorder.rs` had each lost the three ids, now tested from both sides) and all
three readings are in. **The row reads 21 open here**: the five finished items left the file with their
measurements, because landed work is the git log and the file lists what is left — the GPU-headroom
container, the damage epoch (2 nodes at 8 000 rows for 0.95 ms), the emitter fold (6.43 → 4.93 ms with
counts flat), the composite fold (201 → 21 → 1 passes) and the fixed floor (view + present_call = 1.7 %
of the frame). What is left is the compile term, the proportionality audit, the latency item, and a
`[?]` on the compile unit itself: the same arm measured 0.29 µs/node two days ago and 3.6 µs/node now,
with `frame.scene_ops` 77 → 5 in between, so the arm changed shape and the old unit cannot be carried
forward. **That question is answered, and the answer was neither of the two the item offered**: the
rule does fire on the arm — every row is `w="fill" h=26`, which is the boundary shape — so the page is
8 001 chunks, and an offscreen chunk's bake is viewport-truncated, which makes `content_complete`
false, which makes `resolve_replay` refuse it forever. 7 963 of 8 003 contexts were re-baked every
frame and then dropped by the very bounds test that could have spared the bake. The cull now runs in
`Partition::cull`, before placement, on that same predicate, and `content_chunk_children` stopped
returning a list that three callers scanned per child (10.2 ms a frame of quadratic membership, on the
one page shape the rule exists for). `edit_latency.control` at 8 000 rows: `frame.compile_ns` 28.41 →
**1.08 ms**, frame 30.07 → **1.89**, p95 3.31 — 16× off the regression and 1.8× better than the arm was
before the chunk rule existed. The gate's last term — the page root's own chunk, 0.72-0.99 ms to emit two
commands because `SUBTREE_DIRTY` reached it from any change and its bake walked 8 001 children to skip
them — has since landed on a second flag: `CONTENT_DIRTY` lifts a mark to the one chunk root that emits
it, stamped per node by the partition, and `edit_latency.control` now compiles 8 000 rows in **0.193 ms
of a 0.80 ms frame** (0.038 at 1 000), 24 ns per row against 135. The three other per-root terms were arena faults, not arithmetic —
`place` carried a placeholder per culled root (0.33 → 0.03 ms), and `resolve` was the epoch comparing
**7 966** nodes the cull had touched through `get_mut` on a retained-chunk lookup that was not a shape
(0.32 → 0.006). The binding drain also got the p1
item it was only prose for, and its ranking had to be corrected while writing it: 2.29 ms for 1 000
bound rows (2.3 µs per binding), not the 12.1 of 20.0 the old sweep recorded, because the emitter and
composite folds landed in between. And that arm's failure at 1 000 rows did not name a stage: 21.1 ms of
its 25.7 ms frame was `frame.spatial_ns`, which the profile did not demand. Demanded, it named the damage
pass, and the number was a defect rather than a shape — `refresh_ancestor_bounds` re-unioned the same
column's 1 000 children once per dirty row. Deduplicated and deepest-first, that rung is **0.686 ms** and
the arm's frontier went **500 → 2 000 rows** (its 1 000-row p95 26.24 → 5.41). One item closed
outright, which is worth more than its size: **the GPU half of the stable counters cannot be counted
here.** The CPU half is measured with no host dependency; `frame.triangles` counts primitives processed
at the draw site; but fragments shaded needs a device counter, `wgpu` 30 exposes no performance-query
entry point (only `TIMESTAMP_QUERY`, which the nine `frame.gpu_*_ns` spans already use), and the two
routes out are a vendor capture (`ncu`/`RGP` export, a different feature with a different owner) or
`Device::as_hal` raw-Vulkan interop that would ship unsafe device-level code to serve an instrument.
The framework-side estimate was already ruled out — the draw sites hold vertex-buffer ranges, not quad
rects, so area × passes means walking vertex data per draw on the hot path. Closed for that reason, and
because no measured rung in the suite is GPU-bound: at 2 048 boxes the GPU takes 0.19-0.35 ms against a
4.9-5.4 ms frame. Four more were dismissed on that same evidence rather than on taste, each because the
number refutes the premise the item was written on: **GPU execution and synchronization** (nine
`frame.gpu_*_ns` spans already exist, and the term is 5 % of the frame), **GPU backpressure** (the
surface asks for latency 2, uploads measure 0 bytes on every arm, and no overload of that queue has ever
been observed), **diagnostics and an inspector** (superseded — the frame is a partition of itself with
`unattributed` at 3-12 µs, and the gap left is a *demand* on `proportion`, filed on the benchmark item),
and **retained raster tiles** (raster is 0.30-0.44 ms of a 3.12 ms frame; tiles would spend texture
memory and seams to speed up the term that is not the cost). The architectural bets were kept and are
not dismissed by this pass: decoupling, latest-state queues, coalescing, snapshot sharing, deadline
scheduling, cancellation, late latches and independent composition all rest on a premise nothing has
measured yet, which makes them unproven rather than irrelevant |
| P2 | `coverage-shapes.md` | silhouettes as coverage | 1 | 0 | 0 | a shape is one masked surface rather than a tessellated path, and the vocabulary is complete: `box(30%)`, `ellipse`, `polygon(…)`, `stroke(…)`, `inset(…)` and `dots(…)` cover all fifteen catalogue marks *and* the board's dot lattice, a mask cuts the node's surface or the layer it produced depending on whether it has children, and the demo draws every mark and the grid as coverage with nothing left on the CPU per frame. Left: the composer's one-lane-per-argument limitation that makes a variable-length stage spell its lanes out. |
| P2 | `canvas.md` | the plane — a projected coordinate space | 10 | 0 | 0 | the coordinate-space half: the `x`/`y` diagnostic first (it is the trap `<node>` created beside itself), then `PlaneView`/`ViewRef`, then `Navigation`, then clamping. `<plane>` and `<node>` landed: the board is a plane, a shape is `<node x= y=>` in `f64` world units, and a plane's rebase (`Camera::rebase`, `REBASE_QUANTUM`) is what keeps the 10⁸ gate — the projection alone could not, because a plane's local coordinate *is* a world coordinate. The demo is still the visual gate for every item left. Nothing open in the value layer (`foundation/{camera,world}.rs`, 14 tests + `layout/world_placement_tests`, 3). |
| P2 | `canvas-window.md` | mounting what is visible — `WorldWindow`, `ItemSet`, its instruments | 5 | 0 | 2 | the window half: the `canvas_plane` workload and `frame.raster_level` first, because the window's own gates are counters, then `WorldWindow`+`ItemSet`, then a11y under windowing. Two deferrals carry their numbers: the batching audit's residue is `perf-work.md`'s "one op per element", and GPU-driven rendering is dismissed at four draws and 0.17-0.33 ms of GPU against a 4.7-8 ms frame. |
| P1 | `glass-renderer.md` | the effect execution model — capture, the ordered pass chain, damage | 28 | 4 | 5 | the plan and the executor still disagree in a dozen places, and the picture is the only witness; plus the atlas and ring paths |
| P1 | `layout-dsl.md` | the flexbox/grid/masonry vocabulary on `row`/`col` | 0 | 0 | 1 | the vocabulary is complete (`fit(min)`/`fit(max)` landed 2026-12-20 on both axes). The stated-size question was answered 2026-12-21: a stated pixel size is a **basis**, not a guarantee — CSS's own rule for a `width` on a flex item — so nothing shrinks *past* its floor and `min-w` is how a box refuses. `02Group.mdx` teaches it; `distribute_shrink` already said so in code. One `[PENDING]` left: named regions |
| P1 | `unit-uniformity.md` | one length, four units, and what a share is a share of | 3 | 0 | 1 | raised 2026-12-23 on the owner's word, after `p="10%"` landed and the question was "can I write `pl="12px"`?". **Every distance family has closed:** `foundation::Length` is the one carrier (points or device pixels, resolved once against the ambient scale), and the twelve spacing sides, the gap axes, the type size, the tracking, the corner radii, the pose offsets and the scroll offsets all hold it — so `px` is legal everywhere it was refused, and `8px` is 8pt at 1x and 4pt at 2x at every one of those boundaries, each proven by a probe (`spacing_share_probe`, `device_length_probe`, `pose_unit_probe`). A share a gap cannot have is refused by name, with the reason. Open: the four bounds still refuse `%` while the size they bound takes it (`clamp` disagrees with `min` inside one grammar), a placement (`left`/`top`/`center-x`) has no written length form at all, and a refusal on a property with nothing to take a share of still says "not a unit". One `[PENDING]`: what a gap's share would be of
| P1 | `documentation.md` | the end-user site, and the queue features feed page work into | 3 | 0 | 3 | queued: teach reactive hooks, shared prop reads, resources and callbacks as their features land |
| P1 | `frame-integrity.md` | what a repaint must cover, and the two shapes it fails in (hole, ghost) | 0 | 0 | 0 | nothing open: the `fixed` box inside a scrolled clip is damaged by right on every shifted frame (2026-12-20, `damage_tests.rs`) |
| P1 | `platforms.md` | what a platform crate is — the host seam, and the five directories that name it | 4 | 0 | 2 | opened 2026-12-22 as a direction, not a port: four of the five `crates/platforms/*` crates are empty files and the fifth is 2699 lines that re-implements `runner/{slot,slots,boot,lifecycle}.rs` because `BackendFactory` names `Arc<winit::Window>` (`backend.rs:181`). Decided: a platform crate **plugs into** `app::run` and is never the composition root — the engine already takes a host-owned surface (`init_with_target`, `context.rs:496`) and the loop asks a surface for exactly eight things. p1's seam landed 2026-12-22 — `Surface`, then `Host`/`HostEvent`/`HostLoop`/`Waker` with `AppConfig::run_on`, then `InputEvent` so a host no longer needs winit to describe input, all gated by `host_fake_tests`; what is left of p1 is the layer-shell host rewritten over it and un-parking the crate so `cargo lint` sees it; p2 the capability record and the plugin glue leaving; p3 the empty directories. **The popup surface is designed 2026-12-22** and replaces the earlier transient sketch: a popup is a `WindowSlot` with a different recipe (a parent + a dismissal rule), not a bare surface — four shapes were weighed and `open_child(kind)` lost because the three surface kinds differ in lifecycle, not attributes. Seam: `open_popup(&PopupRequest { parent, anchor, side, offset, size, grab })`; the seam states *what* and the host decides *how*, because `xdg_positioner`'s `constraint_adjustment` already flips and slides, so the ordered-fallback grammar became a host's private business. A popup shares its **parent's runtime** (a menu reads the page's signals) but has its own engine and backend; `Gone` closes that popup only, and the parent's close closes its popups first. DSL: a `<popup anchor={trigger} side="below" grab>` inside the DSL's own `if menu.open { … }`, because `if` already means mount and unmount and a `when=` attribute would be a second spelling of presence; the `use_menu()` hook holds state only (`open`, `at(position)`, `toggle`, `anchor`), so a right-click context menu is the same declaration with a point anchor and no `open_at(position, \|\| view!{…})` builder exists. macOS/Windows deferred: winit already expresses both. **The loop side landed 2026-12-22**: `SlotOwner::{Window, Popup}`, a `Gone` that dismisses a popup only, a window close that takes its popups with it, and `Engine::satellite_with_runtime` — the popup shares its window's runtime (a `Signal` resolves through the ambient one, so a menu item's write has to land on the page) and publishes no viewport, so `use_window_size()` keeps answering the window. The `<popup>` leaf landed the same day — `tag!("popup", RUNTIME, "dsl::popup")`, a marker node asked for once, `anchor=`/`w=`/`h=`/one child box — with `crates/riode/tests/popup_dsl_probe.rs` proving the `view!` lowering. Its two wires landed too — the ask names its node, the loop prunes a dead marker, and `dismiss=` carries a dismissal back to the app. Owed: an `xdg_popup` host. **The crate joined the workspace 2026-12-22** (the item at p1): six platform directories are now five that name it, the crate is a `members` entry with `[lints] workspace = true`, its pins live in the root manifest (un-parking cost the graph two crates — `xkbcommon` and a second `memmap2` — rather than the zero the item predicted), and the 25 Clippy warnings that had never been visible are paid down — under the structural rules it was already clean, because `riode-lint`'s roots are `crates/` and not the member list. **The host landed over the seam 2026-12-22** (`61ec25b1`): `overlay_run`, `HostBoot`, `EngineFactory`, `SurfaceSession`, `WaylandBackend` and `reload.rs` are gone — 1210 of 2699 lines — replaced by a `Host`/`HostLoop` pair, and the seam grew the two members that exposed (`Host::surfaces`, because a bar over three monitors is one declaration with three layouts; `Host::drag_out`, because the serial a drag begins at exists only in the press and only a host saw it). **The popup surface landed too, and not as `xdg_popup`**: an `xdg_popup` needs an `xdg_surface` parent and a layer surface is not one, so a menu that must leave its window is another layer surface on the overlay layer, placed by anchors and margins (`place.rs`) with the parent's origin on its output derived from the policy rather than guessed. Left: the popup's keyboard and its dismissal from another application (its own row), the capability record, and the four empty platform crates |
| P1 | `persistent-setup.md` | a mounted component's body runs once per mount | 5 | 0 | 0 | opened 2026-12-22 on the owner's question, answered in `docs/research/signal-render.md`: the property path already updates without a body running (`component_prop_live_probe.rs`), so what remains is not "remove the rerender" but "stop a parent's rebuild from entering a child's body" — a deferred description, a type identity in `diff_children` (which compares keys and positions only), and swappable `Prop`/`Handler` sources, with `use_exit` and hot reload pinned against a body that did not run. The census of body runs per cause is the first item and decides whether the rest is worth its cost |
| P2 | `media-sandbox.md` | confining the codec: a subprocess, landlock and seccomp | 2 | 0 | 2 | opened 2026-12-22 as an evaluation on the owner's question, and it concludes with work: Flatpak confines the *app*, so a codec CVE gains the app's permissions but still reads the UI process's memory — the only containment that matters is a decoder subprocess with the frame ring in a `memfd` and the child confined by `rustix`'s landlock/seccomp. Nono deferred (a young crate inside the trust boundary, for a policy that is a page). Nothing measured yet: the frame-channel cost is the first item's gate |
| P1 | `windows.md` | a second window, and popups past the native surface | 2 | 0 | 0 | a second window landed on 2026-12-21: `WindowSlot` per declaration, `App::config().window(key, options, root)`, `use_window().show`/`.hide`/`.is_open`, one runtime per window, lazy open, five probes. The popup loop landed on 2026-12-22 (`SlotOwner`, routing, the satellite engine, `use_window().popup(…)`); left: `xdg_popup` in the Wayland host and the `<popup>` leaf (p2), per-window extensions (p3) |
| P1 | `wayland-outputs.md` | the layer-shell host — a session per monitor, and what that costs | 2 | 0 | 0 | one session per output landed: keyed by `wl_surface.id()`, opened on hotplug, dropped with its output, and it now sends the buffer scale `wgpu` never sends. Left: one device per surface, and an output chosen by name |
| P2 | `glass.md` | the six upstream glass stages, shader for shader | 21 | 0 | 0 | the harness comes first: `reach_calibration`'s own control is blind and two of six ports are outside it, so no declared reach is verified |
| P2 | `presence.md` | the exit contract — what a removal waits for | 3 | 1 | 0 | two of five landed 2026-12-20 (`use_enter`, and the pending removal now visible in the inspector); three `[PENDING]` remain, all one subject: one door for `exit=`/`use_exit`, whether an arbitrary completion is accepted, and the in-flow ghost's spelling |
| P2 | `architecture-text.md` | the glyph pipeline — atlas, bearings, shaping handoff, the caret | 1 | 2 | 3 | **the platform's fonts are the default** (2026-12-21): `App::config()` enables them, a request lowers to a CSS list, and a per-script fallback draws Han/Arabic/Hebrew/Indic/emoji — pinned by `text/script_coverage_tests.rs` and `text/family_tests.rs`. That closed the parked fallback item. The capability table (Phase 7) is the open code; hinting and subpixel phase are one `[PENDING]` for the owner; the caret's cluster call site landed 2026-12-20 |
| P2 | `render-contract.md` | program identity, the paint ABI, and the boundary around them | 1 | 0 | 1 | two of the three landed 2026-12-20: the ABI names no value type (`Pass: Any` + `concrete::<T>`) and the shipped paints are discovered (`primitives::ships`). Left: a glyph shadow is still a payload where it should be a pass |
| P2 | `editor.md` | what an editor knows about `view!` | 1 | 0 | 0 | **the architecture landed 2026-12-22**: the tables are `riode-vocabulary`, a leaf crate the server *links*, so there is no compiled-in snapshot left and `cargo package --list -p riode-lsp` ships only its own `src/`; `Tag::states_axis` is gone (the server asks `group_tag` + `axisless_group_tag`); **value completion** reads the grammar crate's own word tables (`cols`, `justify`, `w` and their families); an app's own components arrive as a workspace artifact with a watched-file reload. 59 probes. Left: one predicate shared with the macro's refusal (`Verdict`), the *writer* for that artifact, and the closed vocabularies of the primitives grammars |
| P2 | `drag-out.md` | carrying a drag out of the window | 3 | 0 | 0 | drag-out landed 2026-12-21 on the Wayland layer shell: `use_drag_out()` queues `.files`/`.text`, the host starts `start_drag` at the press serial and serves the pipe, three probes. Left: a result signal (copy vs move), and a drag icon — plus incoming drops on a layer surface at p2 |
| P2 | `table.md` | a data grid: the concept, and the one prop it needs | 1 | 0 | 0 | **answered 2026-12-21, and the component is dropped by the owner's decision**: a table is `<row cols=… auto-rows=…>` with the cells as children — one container owns the tracks, auto-placement wraps, `span=(3, 1)` is a detail band, the frozen quadrants are one handle in three viewports. The concept is documented instead of shipped; the page is queued in `documentation.md`. Left: the one generic prop shape — a **live** track list (`IntoProp<TrackList> for Signal<TrackList>`, `dsl/prop.rs:119,183,397`), now filed in `missing-features.md` as "a partition the view can rewrite" — and column resize on top of it |
| P2 | `video.md` | a clip in a box: a picture, and the sound it came with | 1 | 0 | 3 | the picture and the sound both play. `riode-media` is the contract with no media library in it, `riode-media-gst` is the backend (GStreamer, because the target is Flatpak and the runtime ships it), `use_video` is the player, and `<video src={player} />` is three lines of tag. A file plays through `playbin` — one branch per stream the container has, and the audio sink is the clock `advance` presents against; a container in memory plays through a hand-wired graph and is silent, deferred with its reason. Left: `rate()`, now that a rate has to change the sound too. Proven by 12 + 9 + 6 probes; hardware decode, subtitles and sound-for-memory deferred |
| P2 | `stroke.md` | a stroke vocabulary: dashes, caps, joins, edge sets | 2 | 0 | 0 | investigated twice, and the first read's three errors are recorded: a `Pass` is a fragment body over existing geometry and cannot draw a path (`pass.rs:196`), no shape→path exists (`PathData` has no constructors; a shape is a `Geo`), and joins were already implemented and tested. **The dashes landed 2026-12-22** — `riode_grammar::path_stroke` is the clause tail (`dash(…) offset(…) cap(…)`) that `PathStroke` now reads instead of a two-word splitter, `Ribbon` carries cap and phase into the tessellator, and a box's `stroke=` refuses the clauses by name rather than dropping them. Left: `BoundaryStroke` (a `Geo` → segments, for a dashed *box* edge and for `edges(b)`, which waits on the owner's call) and the side-spelling merge that waits on the pass boundary in `render-contract.md` |
| P2 | `image-fill.md` | an image as a paint, not as an element | 2 | 0 | 0 | investigated 2026-12-21, no code changed: an image *stage* is rejected on structure (the `Pass` ABI carries no resources, and `reach` would grow for every box), so the recommendation is a **lowering** — `fill={hero}` becomes an absolute clipped `<image>` child, the way `<scroll>` already proves a box may add children — plus `ImageFit::Tile` for patterns. `url(#…)` is refused by decision |
| P3 | `caveats.md` | the shortcuts and unverified claims this branch accepted | 12 | 0 | 0 | twelve known gaps; the counts are an afternoon, the 63 baselined files are not |
| P3 | `animation-engine.md` | the animation execution model — tracks, sampling, scheduling | 2 | 0 | 1 | two measurements before any code: a release mid-drag phase line, and the scope the culling costing already produced |
| P3 | `toolkit-system.md` | desktop/system integration — wayland, sound, tray, polkit, store | 4 | 0 | 10 | the `wayland` crate and a real pipewire peak backend |
| P3 | `scroll.md` | the viewport: publication, windowing, the components that leave | 0 | 0 | 0 | nothing open: a track click reads the bar it landed on and honours `track-click="page|spot"` with Option inverting it (2026-12-20); the file keeps the decisions
| P3 | `never-crash.md` | the panic policy — what may panic and what must not | 0 | 0 | 0 | nothing open: the dev console's locks and the two others outside it went to `parking_lot` on 2026-12-20, so no non-test file in the tree names `std::sync::Mutex` and no poison spelling survives |
| P3 | `rich-text.md` | the cursor tools are the framework's, the document is a toolkit's | 3 | 0 | 0 | **re-scoped 2026-12-21 on the owner's word**: rich text is a toolkit built on the primitives, and the framework half is already public — shaping, per-glyph geometry, `draw_glyphs`, point→byte, caret and word motion, blink, IME, clipboard, and a leaf that owns its paint (`custom_leaf_probe.rs`). The file is now a table of those doors with their file, so "can a toolkit be written" has an answer instead of an opinion. Left: the toolkit crate itself (p1), hover on a clickable span (the leaf hit-tests already), and a span's accessibility identity. An element inside a paragraph is no longer a framework item — it is `own-elements.md` p1 |
| P4 | `justify.md` | fast-justify-backed text alignment through `<text word-align>` | 0 | 0 | 0 | no flags, and live: the prop does not exist and `TextAlign::Justify` still only redistributes slack. The file is the plan |
| P4 | `crate.md` | the crate ladder — what each crate is, and what may extend it | 0 | 0 | 0 | one `[PENDING]`: two repo directories are unclassified |
| P4 | `dsl-control-flow.md` | Rust-style control flow as expressions | 5 | 0 | 0 | the grammar is done; left are a person's eye on the refusals in situ, and the one structural gap the children sweep found — a `{expr}` child cannot appear in a dynamic body because the body is a re-runnable closure (`E0507`), with duplicate keys from a clone and double-mounting of one `Element` ranked beside it (`docs/research/dsl-children-edges.md`). Third: a branch lost its *mode* — `Wait` survives (a leaver stays mounted until its `use_exit` lands) but `Pop` is unmintable now that the tag is gone. Fourth: a re-evaluated segment disposes hook handles its already-painted rows still read (`stale SignalId`), reproduced by `examples/draw` |
| P4 | `signal-read-syntax.md` | callable reads and explicit field reads | 0 | 1 | 0 | both `count()` and `count.get()` stay supported; the focused `double-signal-call` matcher is implemented, awaiting its lint-test gate |
| — | `dsl-deferred.md` | parked DSL surface, each with its reason | 2 | 0 | 17 | two rows left the parking lot 2026-12-22 when the owner promoted percent padding and the click harness to High; re-check the reason before picking one up (one left on 2026-12-20: `tab_index` is honoured by the tab walk) |
| — | `odds-deferred.md` | the odds audit below the triage line | 0 | 0 | 22 | nothing open; each entry names what would reopen it |
| — | `animation.md` | the motion API — springs, transitions, phases, presence | 0 | 0 | 7 | nothing open |
| — | `architecture.md` | workspace and engine structure | 0 | 0 | 5 | nothing open; the two that closed on 2026-12-19 left |
| — | `audit.md` | domain isolation — capability surfaces, gates, re-exports | 0 | 0 | 2 | nothing open |
| — | `seams.md` | the child-value boundary, doc pins, verification debt | 0 | 0 | 3 | nothing open |
| — | `signatures.md` | what a call site may look like — arity, flags, chains | 0 | 0 | 2 | nothing open |
| P1 | `dsl.md` | the view macro, prop grammar and the value channel | 2 | 0 | 2 | every prop whose value is a value takes a signal now: the `Signal`/`Computed`/`Prop` twins are macro-generated beside each static door, the container set (clip, disabled, selected, scrollable, cursor, hit-test, role/label/tab-index, the four bounds), the viewport's five, a run's `z`, the replacement leaves' `src`/`fit`/`tint` and a `<vec>` path are `Prop`s, and `prop_channel_probe.rs` holds seven of them with a signal in hand and a read-back. `fit`/`tint` needed `ImageShape` to grow the paint drain `VectorShape` had; `src` and `d` needed nothing, because a source and a path are identity and are read at build — the rule `morph`/`reveal` already followed. What is left is `dash`, which is a write onto `stroke` rather than a slot, and the table flag that would let an editor answer what the probe answers. The two deferred grammars keep their value-typed slots |
| — | `axes.md` | a component's reactive output — the axes DSL | 0 | 0 | 1 | nothing open |
| — | `gestures.md` | the named gesture — pinch, swipe, cancel, press-and-hold | 0 | 0 | 1 | nothing open |
| | **50 files** | | **174** | **7** | **89** | |

## The lint debt, recorded 2026-12-21

`cargo lint` is the commit gate and the pre-commit hook runs it, so a red gate blocks every commit
rather than warning about one. It went red across two sessions of feature work and has now been paid
down to green — see `chore(lint): make the commit gate green again` for the whole ledger.

What is **fixed**, and must not come back: Clippy is at its baseline exactly (26, no entry raised), and
every warning category that had no baseline entry is gone by fixing the code — casts, an owned
comparison, a derived `Default`, three named types in the query persister, two `from_*` methods that
were not constructors, and one `pub` that nothing could reach. Five functions were split and eight
argument lists became values, which is where `too_many_arguments` 19 → 7 and `too_many_lines` 22 → 18
came from.

What is **recorded**, and is the next pass's first item:

| Rule | Files | What it wants |
| :-- | --: | :-- |
| `file-length` | 16 | the 250-code-line budget; mostly data tables (`schema/props.rs`, `track.rs`) and test modules (`bindings_tests.rs`, `allocate_main_tests.rs`) |
| `module-import` | 19 | a module folder's non-`mod.rs` files must read dependencies through `mod imports`; the `app/runner/` and `layout/` trees are where it clusters |
| `internal-path` | 5 | a file importing a sibling by its full path |
| `panic-site` | 4 | `boot.rs:116` (no backend, no app), `window.rs:146` (id overflow), `track_click.rs:37` (already debug-gated), `persist.rs:198` (a persister with no store) — each needs either an incident and a fallback, or an entry in `panic_allow` with the class `never-crash.md` §2 argues |
| `unbounded-read` | 1 | `riode-lsp/src/main.rs:53` reads a header line with no bound |

## Reading these numbers

- An open count is not a priority. The P column is; the count says how much work a file holds, and a
  file with one item can outrank a file with thirty-one.
- There is no `[~]`. Landed work is asserted or written down before its item leaves the file; the
  documentation page states what a test pins and what a person should look at.
- `[?]` means a completion claim in the source could not be confirmed against the tree. Treat those
  items as open until someone reads the code.
- `[!]` is deferred with its reason at the item. A deferral without a reason is a bug in the file.
- `justify.md` and `crate.md` show zeros because their work is prose, not flags: a zero in this table
  means "no flags", never "nothing to do" — read the `Now` column.

Re-counted 2026-12-31, when a pass over the demo's canvas interactions added one item to `canvas.md`:
`examples/draw` was reported as "pan sometimes stops working", a dot grid that never moved, and a crash
on hot reload, and all three reproduced headless in `draw_probe` — a plane's own hit box was computed
through its camera (so the clickable canvas walked off the window), a paint prop read as a value
(`mask={dots.get()}`) froze at build, and `close_rebuilt_window` dropped hook cells under the runtime's
borrow. The one thing that did **not** land is recorded as a new item: a plane still paints its own
surface through its camera, which is the same defect on the paint side and needs the box seen. The row
reads 10 open; counted from the table rather than the prose above, the ledger is **39 rows — 170 open,
8 unverified, 42 deferred**, three more open than the last stated total because the prose and the table
had already drifted by two.

## Keeping it true

A change to a feature file updates its row here in the same edit: the counts, the `P` rank when the
ordering moves, and `Now` when the feature's state changes. A feature that reaches zero open items
**and** zero live prose is deleted from both this table and the folder — landed work is
`documentation/`'s. The convention is written down in `.agents/roadmap-process.md`.
