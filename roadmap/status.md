# status.md — the ledger of every roadmap feature

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

One file per feature, named for the feature. There is no catch-all `roadmap.md`: a plan that covers
everything is a plan nobody can close, and "done" stops being answerable. Landed work leaves its
feature file — it lives in `documentation/` for the user-facing surface and in the git log for the
how. This table is the only place that says where a feature stands.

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

The tag names the **work**, not the subject: an item about the renderer that makes it faster is ⚡,
not 🧱; a docs page that teaches a spelling the parser rejects is 🐛, not 🧭.

Two tags are allowed when an item genuinely needs two kinds of work, primary first — `🐛⚡` for a
leak that is also the frame-time win. A third means the item is two items.

Housekeeping that fits none of the eight — a test run nobody has done, a stale scratch tree — takes
🧱, because what it repairs is the repo's structure.

The tag always sits in the same place, immediately after the flag. Eleven deferral lines in
`audit-defensive.md` and `toolkit-system.md` carry no bold title at all; their tag is still the first
thing after the flag, which is the position that matters.

## Highest priority

The order is the owner's call of 2026-12-05, and it is about what the framework *is* rather than what
is broken: the items below change the spelling of every app written after them, so they get
cheaper the sooner they land and more expensive the longer the current spellings are copied.
**Closed 2026-12-06 — `namespace-props.md`.** A namespace is a prop group and a component may own
one: `#[props(default_namespace = "on")]` on a `Props` record declares it, `on : member` from a call
site and `: member` from a component that resolved the name are the two doors, and any other
namespace is refused with the one declared. `#[expand]` on a component argument takes the record
whole, `#[expand(ns = "onv2")]` serves it under another name, and `riode-grammar::namespace` is the
one resolution point both macro crates link. The element table lost its eleven `on_*` rows, so the
member list exists once, and `Handler<T>` is now the storage type as well as the record's field
type. Gate: `crates/core/riode-elements/tests/namespace_probe.rs`. Page work: the first item of
`documentation.md`'s queue.


1. **`gestures.md` — the gesture, named instead of derived.** *(Owner's call, 2026-12-07: high
   priority, `pinch` first.)* The engine publishes samples — a press, a move, a wheel delta, a key —
   and that layer is complete; what an app author writes is the layer above it, and only
   `on:drag-*` exists. The file names the nine gestures that earn a prop: `pinch` (scale, rotation
   and a two-finger pan are three readings of the same two points, so they are one event), `swipe`
   (the commitment a gesture's end makes, fired once), `pointer-cancel` (a correctness bug before it
   is a feature — the tracker already clears the state and reports nothing), `context-menu`,
   `long-press`, `key-up`, `focus`/`blur`, `ClickInfo::contacts` (a tap is a tap whatever the finger
   count, which is macOS's smart zoom for free instead of a prop per platform), and
   `PointerKind::Pen` (a pen in proximity is not a mouse, and enter/leave is already the right
   life for it). **`pinch` landed 2026-12-07**: `input/gesture.rs` recognises two contacts and reads
   scale, rotation and centroid against the origin the second contact made; `PinchInfo` is one
   payload for a pinch, a pan and a twist; the router routes it to the common ancestor of both
   contacts; and a pinch is never also a click. **`swipe` landed with it**: `SwipeInfo` carries a
   direction, the travel and the throw's velocity, fired once at the gesture's end past two
   thresholds — and a box that declares `on:swipe` becomes a drag target, because a swipe is a drag
   that ended fast. **`pointer-cancel` landed with them**, closing the oldest hole of the three: the
   tracker always cleared an abandoned gesture and never reported it, so a view could not learn that
   its drag was over; a live pinch now reports `GesturePhase::Cancelled` first, and the press reports
   `CancelInfo` after it. **`context-menu` landed too**: the secondary press is one named event, so
   the `if e.button == Secondary` dance is gone, and a press that arrives while a button is held
   cannot open a menu mid-drag. **`long-press` landed as well**: `LONG_PRESS_SECS` is the engine's,
   the frame clock is what notices a still press, and the disarm — the half a hand-rolled timeout
   forgets — is the engine's too. **`key-up` landed last**: a key release is the same `KeyEvent` with
   `pressed: false`, it walks to `on:key-up` and to nothing else — running the press path on a
   release would type the key twice — and the platform bridge now forwards both ends, which is the
   half that made "the key is still held" unwritable. **`focus`/`blur` landed with it**: focus moved
   silently before — the router wrote the `focused` axis bit and told nobody — so `on:focus` and
   `on:blur` are the announcement, fired on the node itself with the bit already written, blur
   first, and the typed channel is the bubbling half that gives a container its focusin. **A tap
   became a tap whatever the finger count**: `ClickInfo` grew `contacts`, so a two-finger tap and a
   three-finger one are the same click event with a different count — macOS's smart zoom is
   `(2, 2)` in the burst machinery that already existed, not a prop per platform. The recogniser
   answers `take_tap()`, the burst carries the count across the gap between the gesture's end and
   the press's end, and both live in `input/click_burst.rs`. **`PointerKind::Pen` landed last**: a
   `PointerEvent` says what is pointing (`Mouse` / `Pen` / `Touch`) and carries `force`, `HoverInfo`
   carries both, and the hover life was already right — a pen in proximity enters and leaves with no
   contact and no click. The platform half is recorded as fact, not as work: no current bridge can
   report a pen, so every one of them says `Mouse`. Two rules: a gesture reports what the samples
   cannot, and a gesture's life is `GesturePhase` — one enum, shared with the wheel. The groundwork
   landed earlier the same day: `PointerEvent` carries a `PointerId`, and `ScrollPhase` became
   `GesturePhase`. **Closed 2026-12-08** — nine gestures, one vocabulary, and one deferral left
   (three/four-finger gestures are the compositor's). The page work is `documentation.md`'s queue.
2. **`animation-triggers.md` — the motion that follows a gesture, not a `set`.** *(Reorder's edge
   cases closed 2026-12-08: `riode_input::ReorderAutoscroll` is the frame step a reorder list ticks —
   crawl the innermost viewport that can still move, then re-ask the drag with the same window
   position, because the rows moved and the pointer did not, and the move only commits on a fresh
   measurement. The nested-control half turned out to need no code: a press belongs to what it
   landed on, so a control that answers `Propagation::Stop` keeps the row's grab from running —
   `input/press_claim_tests.rs` pins that, and both `Propagation` and the `Drag` helper now say it.)* *(FLIP landed 2026-12-06:
   the layout pass seeds the offset, the engine decays it, `painted_rect` is the one drawn box, and
   every claim is pinned by `pipeline/layout_motion_tests.rs`. The owner's call of 2026-12-07 then
   landed too, 2026-12-06: a layout write is a **transaction** — `layout::transaction(|| …)` with a
   depth counter and a `Drop` guard, plus `layout::forget(&r)` for a box the next diff must read as
   new — and `drag="x snap=0,110,220 elastic=0.15 momentum"` is now spelled on the box, lowering
   through the same `riode_grammar::drag` parser `drag!(…)` calls. The scroll release landed too,
   2026-12-07: `Computed<bool>::once()` latches a reveal, and `TimelineHandle::snap_to_nearest_label`
   spends a spring landing a released playhead on a declared beat — the first consumer
   `GesturePhase::Ended` has ever had. The element-site stagger was verified the same day: the word
   `stagger <secs>` in `enter=` is the whole spelling, applied by child index, and it matches
   `Stagger` to the micron. The stagger grew its second dimension the same day: `Stagger::grid` counts
   rings from an anchor cell, and `stagger_each` computes each item's target when the timeline
   plays.)* What leads the file now is no longer a gesture — the vocabulary moved to `gestures.md`
   on 2026-12-07 — but what a *list* does with one it already has: reorder's autoscroll wiring, and
   the declared scroll timeline.
3. ~~`lint.md` — the best-practice lint.~~ **Closed 2026-12-07**; the file is gone and the catalogue
   is `docs/riode-lint.md` R17. Nineteen rules, warnings only. The last two were `manual-layout-motion`
   (a `use_layout(` site, because the engine glides a moved box itself) and the arity rule's `->`
   blind spot, which turned out to be two flat bracket counts rather than one. The lint now gates no
   spelling it has not learned, so the obligation passes to `grammars.md`: a new grammar arrives with
   its rule.
   ~~`props.md` — the value on the right of the `=`, and the name on the left.~~ **Closed
   2026-12-07**: a bare value is a rule in `.agents/dsl.md` and `.agents/coding-style.md`, an `on:`
   event takes its kebab name, `redundant-braces` and `prop-separator` report a copy that drifts back,
   and the shape inventory is `tests/attr_value_probe.rs` (eighteen shapes, each with its braced
   twin). The tree also produced the rule the traversal needed: a struct literal takes braces,
   because an eager brace is what makes `fill=tone {..paint}` read as the struct literal
   `tone { ..paint }` — `refuse_unbraced_struct_literal` errors and names `x={Foo { a: 1 }}`.
   The page work is the second item of `documentation.md`'s queue.
4. **`grammars.md` — one parser, one grammar, and the spelling audit.** *(Owner's call, 2026-12-07:
   the audit leads the file. Eleven macros and twenty-odd attribute grammars landed in a short
   window; none has been checked against the rule that earned it — a shorthand may not be narrower
   than the method it stands for, and it may not be a hack. `p` takes a box, `px` does not; `m`
   takes a box, `mx` does not. Those asymmetries have to be decisions.)* Every attribute grammar is
   now build-time (2026-12-07), and four of the seven compile-vs-runtime divergences are closed.
5. **`signatures.md` — what a call site may look like.** *(Owner's call, 2026-12-07: a constructor
   takes the minimum argument, so `Transition::ease(1.0)` replaces `Transition::ease(1.0,
   Ease::Linear)`. It is the same rule as the audit, one level down: a default spelled out is a
   decision the reader has to un-read.)* The hook half of that call is now its own feature and leads
   this list; what remains here is the constructor sweep and the arity baseline: 84 public functions
   over the arity rule, 114 carrying a bare flag, `ScrollView` at 17 arguments.

Then the existing list, in this order and for these reasons:

6. `audit.md` — still the only Critical finding: `ElementNode::reconcile` hands `&mut TreeArena` and
   `&mut SubscriberRouter` to arbitrary downstream code, so any element or component author can rewrite
   the style, dirty flags and presence signals of nodes they do not own. Re-audited 2026-12-05:
   `dsl/element.rs:19-25` still passes both, `:75` still writes `component_owner` through
   `arena.get_mut`, `ReconcileCtx` appears nowhere outside the roadmap, and `dsl/` still carries 24
   `&mut TreeArena` parameters across 11 files. It falls from first to sixth only because nothing
   outside this repository can exploit it yet, while item 1 is paid for by every app written today.
7. `seams.md` — the child seam is the surface users write every day; three of its ten items are
   asymmetries that make the documented rule false in practice.
8. `glass-renderer.md` — the engine still owns a `Pass::wgsl()` in core (the paint-ABI leak), which
   contradicts the Zero-GPU contract that AGENTS.md calls invariant 1.
9. `scroll.md` — Stage 4 is half-built (`VirtualList` shipped, `Sheet` and `Tiles` did not), so the
   framework carries a component the plan says should have moved to `examples/`.
10. `documentation.md` — the docs are the product surface, and two of its open items are pages that do
   not exist while their nav entries do.

## Status

| File | Feature | Created | Open | `[?]` | `[!]` | Status |
| :--- | :--- | :--- | --: | --: | --: | :--- |
| `audit.md` | domain isolation — capability surfaces, gates, re-exports | 2026-12-02 | 32 | 0 | 0 | open, C1 still Critical |
| `audit-defensive.md` | defensive gates — the defensive half of the same audit | 2026-12-02 | 17 | 0 | 2 | open |
| `glass.md` | the four upstream glass ports, shader for shader | 2026-11-29 | 26 | 0 | 0 | open |
| `glass-renderer.md` | the effect execution model (capture → ordered pass chain) | 2026-12-04 | 16 | 0 | 5 | open |
| `architecture.md` | workspace and engine structure — retention, placement, paint ABI | 2026-11-27 | 14 | 1 | 0 | open |
| `architecture-text.md` | the glyph pipeline — atlas, bearing, shaping handoff | 2026-11-27 | 14 | 0 | 0 | open |
| `dsl.md` | the view macro, prop grammar and prop inventory | 2026-11-23 | 12 | 0 | 1 | open |
| `dsl-deferred.md` | parked DSL surface, each with its reason | 2026-11-23 | 0 | 1 | 28 | deferred |
| `dsl-control-flow.md` | Rust-style control flow (`if`/`match`/`for` as expressions) | 2026-11-23 | 15 | 0 | 0 | open |
| `grammars.md` | one grammar, one parser, callable from `view!` and from Rust | 2026-12-05 | 6 | 0 | 0 | open — every attribute grammar is build-time, 4 of 7 divergences closed; the shorthand audit leads |
| `signatures.md` | what a call site may look like — arity, flags, chains | 2026-12-05 | 6 | 0 | 0 | open — the constructor minimum leads |
| `toolkit.md` | `crates/toolkit/` — the platform and service crates | 2026-12-01 | 25 | 0 | 0 | open |
| `toolkit-system.md` | desktop/system integration — tray, notifications, polkit, store | 2026-12-02 | 5 | 0 | 10 | open, mostly deferred |
| `animation.md` | the motion API — springs, transitions, the declared phases, presence | 2026-12-03 | 11 | 0 | 2 | open |
| `gestures.md` | the named gesture — pinch, swipe, cancel, the press-and-hold family | 2026-12-07 | 0 | 0 | 1 | closed — every gesture landed; three/four-finger is the compositor's |
| `animation-triggers.md` | what starts a motion without a `set` — layout, gestures, scroll, stagger | 2026-12-03 | 1 | 0 | 0 | open — the declared scroll-driven timeline is the last item |
| `animation-engine.md` | the animation execution model — tracks, sampling, scheduling | 2026-12-03 | 5 | 0 | 1 | open |
| `documentation.md` | the end-user documentation site, and the queue features feed page work into | 2026-12-03 | 25 | 0 | 0 | open — four gesture pages plus reorder autoscroll queued this week |
| `scroll.md` | the viewport: publication, windowing, the components that leave | 2026-12-04 | 4 | 1 | 1 | open, Stage 4 half-built |
| `never-crash.md` | the panic policy — what may panic and what must not | 2026-12-05 | 3 | 0 | 0 | policy + 3 open |
| `seams.md` | the child-value boundary, doc pins, verification debt | 2026-12-05 | 9 | 1 | 0 | open |

Totals: **245 open, 4 unverified, 51 deferred**. Twenty-two features; five closed.

## Reading these numbers

- An open count is not a priority. `glass.md` has the most open items and is *not on the priority
  list at all*, because a port can wait and a leak cannot.
- There is no `[~]`. Landed work is asserted or written down before its item leaves the file; the
  documentation page states what a test pins and what a person should look at.
- `[?]` means a completion claim in the source could not be confirmed against the tree. Treat those
  items as open until someone reads the code.
- `[!]` is deferred with its reason at the item. A deferral without a reason is a bug in the file.

## Keeping it true

A change to a feature file updates its row here in the same edit: the counts, and `Status` when the
feature's state changes. A feature that reaches zero open items is deleted from both this table and
the folder — landed work is `documentation/`'s. The convention is written down in
`.agents/roadmap-process.md`.
