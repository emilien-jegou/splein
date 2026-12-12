# status.md — the ledger of every roadmap feature

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · `[PENDING]` awaiting the owner's decision · there is no `[~]` — see `.agents/roadmap-process.md`

One file per feature, named for the feature. There is no catch-all `roadmap.md`: a plan that covers
everything is a plan nobody can close, and "done" stops being answerable. Landed work leaves its
feature file — it lives in `documentation/` for the user-facing surface and in the git log for the
how. This table is the only place that says where a feature stands and in what order.

**Rebuilt 2026-12-19.** Every flag in the folder was re-read against the working tree, one item at a
time, with the code quoted as evidence. What that pass changed: 21 items had already landed and left,
five files had no work left and moved to `keep_dont_delete/archive/` (records in
`docs/status-archives.md`), one review moved to `docs/research/`, fourteen `toolkit.md` deferrals lost
their premise and are open again, and roughly forty claims that the tree now contradicts were
corrected in place. The ledger is 28 files: **117 open, 7 unverified, 87 deferred**.
The long per-row history this table used to carry is `git log -p roadmap/status.md` — a ledger that
argues with the code is the thing this pass existed to remove.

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

1. **`glass-renderer.md`** — the effect execution model. Every glass, blur, shadow and layer card
   runs through it, and the item list is mostly "the plan and the executor disagree, and only the
   picture shows it". Start here because a capture or damage defect is wrong pixels in the shipped
   engine, not in a lab.
2. **`layout-solver.md`** — five contracts with no syntax in them: `rows=3` cannot turn excess items
   into overflow, an unoccupied implicit track has no rule, `pack="dense"`/`"masonry"` reorder
   without a word to the accessibility tree, and `items="baseline"` does not parse.
3. **`layout-dsl.md`** — two of its five flags are `[PENDING]`, and the first is the biggest open
   question in the DSL: whether a stated pixel size is a guarantee or a suggestion. Today
   `layout/min_size.rs` says a `Fixed` size is the flex *basis*, so `w=200` yields under pressure —
   which decides `min-w` and every layout written after the answer.
4. **`documentation.md`** — six of the ten taught what the tree contradicts, and were rewritten on
   2026-12-19; the four left are pages an author will look for and not find (`pack`/`auto-rows`,
   the track vocabulary, the scroll wheel curve, one-draw batching). The site is the front door.
5. **`frame-integrity.md`** — one open item, same pipeline as #1: a `fixed` box inside a scrolled
   clip is repainted when it did not move, and the two-frame test that would prove it is unwritten.

### P2 — the instrument, or a decision the rest waits on

6. **`glass.md`** — the harness first. `reach_calibration`'s own `Tap` control is blind and two of
   the six ports are outside it, so *no* declared reach in the lab is verified. G1/G3 (the appearance
   flag and the mode selector) come next because they gate the rest of the audit; the fifteen
   per-shader findings are mechanical once the harness can tell a short reach from a generous one.
7. **`presence.md`** — three `[PENDING]`, all one subject: what the exit contract is allowed to wait
   for. They are cheap to answer and expensive to leave, because every removal in every app obeys
   whichever answer is current.
8. **`toolkit.md`** — fourteen items, all unparked on 2026-12-19 when their one argument (no
   dependents) stopped being true. Each is a defect with no in-tree instance yet, so this needs an
   ordering rather than a design.
9. **`architecture-text.md`** — colour glyphs, fallback and script correctness, a stated hinting
   policy, frame-batched preparation; two `[?]` want a read of a written policy, not code.
10. **`render-contract.md`** — one value left in the paint ABI for the inspector's sake, a glyph
    shadow that should be a pass rather than a payload, and paints enumerated by hand in the
    composer's own test.

### P3 — fidelity and coverage, cost known

11. **`caveats.md`** — twelve accepted gaps. The counts and the doc-gate numbers were corrected on
    2026-12-19 and are cheap; the 63 baselined files are a campaign.
12. **`animation-engine.md`** — two measurements before any code: one release mid-drag phase line,
    and the scope the culling costing already produced (>100-draw subtrees).
13. **`toolkit-system.md`** — the whole `wayland` crate and a real per-channel pipewire peak backend.
14. **`scroll.md`** — a track click always pages toward the pointer; macOS asks a modifier and this
    has none.
15. **`never-crash.md`** — five `std::sync::Mutex` sites in the dev console poison-recover with the
    exact spelling the policy forbids. Convert them or write the exception; either is an hour.

### P4 — blocked on a person

16. **`justify.md`** — no flags at all and genuinely undone: `word-align` does not exist, and
    `TextAlign::Justify` still only redistributes slack. The file is the plan and the research.
17. **`crate.md`** — one `[PENDING]`: two repository directories are unclassified.
18. **`dsl-control-flow.md`** — one item, and it is an eye: run the demo and confirm the parser's
    refusals read right where an author meets them.

## Status

| P | File | What it is | Open | `[?]` | `[!]` | Now |
| :-: | :--- | :--- | --: | --: | --: | :--- |
| P1 | `glass-renderer.md` | the effect execution model — capture, the ordered pass chain, damage | 31 | 4 | 5 | the plan and the executor still disagree in a dozen places, and the picture is the only witness; plus the atlas and ring paths |
| P1 | `layout-solver.md` | the allocation contracts tracks rest on — no DSL syntax in this file | 5 | 0 | 0 | overflow has no spelling, implicit tracks grow without a cap, dense/masonry reorder without telling the a11y tree, no baseline |
| P1 | `layout-dsl.md` | the flexbox/grid/masonry vocabulary on `row`/`col` | 2 | 0 | 1 | two `[PENDING]`: is a stated pixel size a guarantee or a suggestion — the answer decides `min-w` and every layout written after it — and named regions |
| P1 | `documentation.md` | the end-user site, and the queue features feed page work into | 10 | 0 | 0 | six items taught what the tree contradicts (re-measured 2026-12-19); four are pages an author looks for and does not find |
| P1 | `frame-integrity.md` | what a repaint must cover, and the two shapes it fails in (hole, ghost) | 1 | 0 | 1 | a `fixed` box inside a scrolled clip is repainted when it should not be; the test that would prove it is unwritten |
| P2 | `glass.md` | the six upstream glass stages, shader for shader | 21 | 0 | 0 | the harness comes first: `reach_calibration`'s own control is blind and two of six ports are outside it, so no declared reach is verified |
| P2 | `presence.md` | the exit contract — what a removal waits for | 5 | 1 | 0 | three `[PENDING]`: one door for `exit=`/`use_exit`, whether an arbitrary completion is accepted, and the in-flow ghost's spelling |
| P2 | `toolkit.md` | `crates/toolkit/` — the platform and service crates | 14 | 0 | 0 | all fourteen unparked 2026-12-19 when their deferral condition lapsed; each is a documented defect with no in-tree instance yet |
| P2 | `architecture-text.md` | the glyph pipeline — atlas, bearings, shaping handoff, the caret | 6 | 2 | 2 | colour glyphs, fallback/shaping correctness, hinting policy and frame-batched preparation; two `[?]` want an owner's read |
| P2 | `render-contract.md` | program identity, the paint ABI, and the boundary around them | 3 | 0 | 1 | one ABI value that exists for the inspector, a glyph shadow that should be a pass, paints enumerated by hand in a test |
| P3 | `caveats.md` | the shortcuts and unverified claims this branch accepted | 12 | 0 | 0 | twelve known gaps; the counts are an afternoon, the 63 baselined files are not |
| P3 | `animation-engine.md` | the animation execution model — tracks, sampling, scheduling | 2 | 0 | 1 | two measurements before any code: a release mid-drag phase line, and the scope the culling costing already produced |
| P3 | `toolkit-system.md` | desktop/system integration — wayland, sound, tray, polkit, store | 2 | 0 | 10 | the `wayland` crate and a real pipewire peak backend |
| P3 | `scroll.md` | the viewport: publication, windowing, the components that leave | 1 | 0 | 0 | a track click always pages toward the pointer; macOS has two answers and this one has no modifier |
| P3 | `never-crash.md` | the panic policy — what may panic and what must not | 1 | 0 | 0 | the dev console's five `std::sync::Mutex` sites poison-recover with the spelling §5.2 forbids; convert or state the exception |
| P4 | `justify.md` | fast-justify-backed text alignment through `<text word-align>` | 0 | 0 | 0 | no flags, and live: the prop does not exist and `TextAlign::Justify` still only redistributes slack. The file is the plan |
| P4 | `crate.md` | the crate ladder — what each crate is, and what may extend it | 0 | 0 | 0 | one `[PENDING]`: two repo directories are unclassified |
| P4 | `dsl-control-flow.md` | Rust-style control flow as expressions | 1 | 0 | 0 | one item, and it is a person's eye: run the demo and confirm the parser's refusals read right in situ |
| — | `dsl-deferred.md` | parked DSL surface, each with its reason | 0 | 0 | 21 | nothing open; re-check the reason before picking one up |
| — | `odds-deferred.md` | the odds audit below the triage line | 0 | 0 | 22 | nothing open; each entry names what would reopen it |
| — | `animation.md` | the motion API — springs, transitions, phases, presence | 0 | 0 | 7 | nothing open |
| — | `architecture.md` | workspace and engine structure | 0 | 0 | 5 | nothing open; the two that closed on 2026-12-19 left |
| — | `audit.md` | domain isolation — capability surfaces, gates, re-exports | 0 | 0 | 2 | nothing open |
| — | `seams.md` | the child-value boundary, doc pins, verification debt | 0 | 0 | 3 | nothing open |
| — | `signatures.md` | what a call site may look like — arity, flags, chains | 0 | 0 | 2 | nothing open |
| — | `dsl.md` | the view macro, prop grammar and inventory | 0 | 0 | 2 | nothing open |
| — | `axes.md` | a component's reactive output — the axes DSL | 0 | 0 | 1 | nothing open |
| — | `gestures.md` | the named gesture — pinch, swipe, cancel, press-and-hold | 0 | 0 | 1 | nothing open |
| | **28 files** | | **117** | **7** | **87** | |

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

## Keeping it true

A change to a feature file updates its row here in the same edit: the counts, the `P` rank when the
ordering moves, and `Now` when the feature's state changes. A feature that reaches zero open items
**and** zero live prose is deleted from both this table and the folder — landed work is
`documentation/`'s. The convention is written down in `.agents/roadmap-process.md`.
