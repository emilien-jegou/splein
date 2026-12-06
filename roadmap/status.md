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
**Owner's call, 2026-12-09 — highest priority: `hardening.md`.** Close every confirmed critical/high
review finding, with external-interface inputs and bounded resource use first. None of its findings
is considered resolved without a regression gate. Split 2026-12-06 into three files when the set
outgrew one: `hardening.md` (the boundary; its two criticals closed 2026-12-09), `hardening-lifecycle.md` (who
owns the thread, the collector and the pump) and `hardening-state.md` (state machines and arithmetic
that must not report a wrong answer as true). Every finding was re-verified against the tree first:
three are already repaired in code and survive only as their gate, their type, and one assertion
that proves nothing. Every repair takes `never-crash.md`'s order — a type that makes the defect
unwritable first, a guard at the boundary last — and a class that repeats earns a `riode-lint` row so
its next instance is a build failure. That row is its own file, `lint-guidelines.md`, and its filter
is that a rule must be a sentence true in any Rust codebase: a silenced error, an unbounded read, an
assertion that cannot fail, an identity taken from a rendering, a lossy cast. Ten of the fifty-eight
findings are one of those shapes outright; the other forty-eight are type work, and a rule that needs
a crate or module name to state is a finding wearing a rule's clothes, not a guideline.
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
2. ~~`animation-triggers.md` — the motion that follows a gesture, not a `set`.~~ **Closed
   2026-12-08**, the file is gone. The last item, and the reason it was still open, was the declared
   scroll-driven timeline: `from=` plus `timeline=` is the enter's twin with scroll position where
   the clock was — the phases are the CSS view-timeline words (`cover`, `entry`, `contain`, `exit`,
   each with the percentage into it, and a phase named alone meaning its whole extent), and the
   engine seeks the pose from the box's own crossing every frame. The design decision worth keeping
   is the one that made it small: the pose is *paint* only, and the crossing is measured through the
   node's layout slot (`TreeArena::node_slot_rect`) rather than through the box it draws, because a
   measurement that reads its own answer chases itself one frame behind forever. The hook the file
   had been asking for turned out to exist already as `ElementRef::viewport_progress()` — the item's
   own note was looking for a free function the `hook-subject` lint had already retired. Before it:
   FLIP (the layout pass seeds the offset, the engine decays it), the layout transaction
   (`layout::transaction`, `layout::forget`), `drag=` on the box, `Computed::once()`,
   `snap_to_nearest_label`, and both stagger dimensions. `ReorderAutoscroll` closed the reorder edge
   cases the day before. The page work is `documentation.md`'s queue.
3. ~~`lint.md` — the best-practice lint.~~ **Closed 2026-12-07**; the file is gone and the catalogue
   is `docs/riode-lint.md` R17. Nineteen rules, warnings only. The last two were `manual-layout-motion`
   (a `use_layout(` site, because the engine glides a moved box itself) and the arity rule's `->`
   blind spot, which turned out to be two flat bracket counts rather than one. The lint now gates no
   spelling it has not learned, so the obligation passed to grammar work: a new grammar arrives
   with its rule.
   ~~`props.md` — the value on the right of the `=`, and the name on the left.~~ **Closed
   2026-12-07**: a bare value is a rule in `.agents/dsl.md` and `.agents/coding-style.md`, an `on:`
   event takes its kebab name, `redundant-braces` and `prop-separator` report a copy that drifts back,
   and the shape inventory is `tests/attr_value_probe.rs` (eighteen shapes, each with its braced
   twin). The tree also produced the rule the traversal needed: a struct literal takes braces,
   because an eager brace is what makes `fill=tone {..paint}` read as the struct literal
   `tone { ..paint }` — `refuse_unbraced_struct_literal` errors and names `x={Foo { a: 1 }}`.
   The page work is the second item of `documentation.md`'s queue.
4. ~~`grammars.md` — one parser, one grammar.~~ **Closed 2026-12-09**; the file is gone. The
   spelling audit led it and closed first — every shorthand family has a verdict and five rows found
   real defects (the gap pair's direction, the per-prop colour copies, the missing `scale` axis, a
   `translate` that panicked the proc macro, two holes in the `text:` namespace). Then the migration
   finished: every attribute grammar is build-time, each lives in `riode-grammar` as a `Spec`, and
   each value type reads it through `FromStr` (or an inherent `parse` where the stages belong to
   another crate). The last ones each paid for themselves — `cols` and `place` had been the *looser*
   of a pair, `w="100px"` compiled while `Size::from("100px")` panicked, and `paint` had no run-time
   door at all, so `Paint::from_str` is new surface rather than a duplicate deleted. The property
   table moved to `riode-elements-schema`, so the registry the call-site macros read is reachable
   from outside the proc-macro crate, and `tests/syntax_table_probe.rs` pins it against the grammar
   wrappers in both directions. `riode-facade/tests/grammar_docs_probe.rs` holds the six-section
   doc block every `grammar::` re-export owes its reader. The last item, `riode_grammar!`, shipped as
   its own crate (`riode-grammar-macros`): a word table declared once emits the build-time dispatch a
   `#[prop]` bundle names and the `&str` twin that reads the same table, which is the half of
   "a prop can own its grammar" that needs no parser. The half that does — a grammar with a shape —
   is `dsl.md`'s `riode-macro-grammar`, because a proc macro can only call a parser it links.
5. ~~`signatures.md` — what a call site may look like.~~ **Deferred 2026-12-09**: every redesign item
   landed (the positional component constructors demoted to the generated builder, the bool sweep so
   every flag setter names its parameter `on`, `Transition::ease(d)` plus a curve chain, the record
   arguments, and the last two values — `Segment` for a timeline entry, `Release` for a scroll
   release). The file now holds the two calls an agent cannot make alone: the D-Bus triple and the
   marker methods for generated `bool` setters, both needing the owner to choose a spelling. The
   lint's practices rule baselines the 115 remaining wide signatures and refuses new ones.

Then the existing list, in this order and for these reasons:

6. `audit.md` — the tree is a closed domain now; what is left is the crates around it. Landed
   2026-12-09: C1 (`ElementNode::reconcile` takes a `ReconcileCtx`, so no public signature in `dsl/`
   takes `&mut TreeArena`), H2 (`TreeArena::get_mut` is crate-only; an outside crate edits a node's
   *style* through `edit_style`), H1 (the damage list, the presence lists, the dirty outbox, the
   transform epoch and the window are crate-only, read through `window_size` / `is_settling_presence`),
   H3 (`NodeState`'s domain groups are crate-only; `leaf_state` stays public because it is the leaf
   extension point, and `axes_of` answers the one question a probe or inspector asks), plus H5, H6 and
   H9. What keeps this at sixth is what `H4` still owes — the facade globs core, and `hot_reload` is
   not behind a feature — plus the remaining 🔒 row (H10's raw GPU chain) and the M tier below them. Nothing outside this repository exploits any of it today, while the spellings ahead of it are
   paid for by every app written now.
7. `seams.md` — the child seam is the surface users write every day. Landed 2026-12-09: `.child()`
   and `.splice()` take the same trait (`IntoSplice`), so text is a child through either name and
   `IntoChildList` — the elements-only twin — is gone; the tuple and array impls moved across, so
   nothing that compiled before stopped. Two of its five remaining items are asymmetries that make
   the documented rule false in practice.
8. `scroll.md` — Stage 4 is half-built (`VirtualList` shipped, `Sheet` and `Tiles` did not), so the
   framework carries a component the plan says should have moved to `examples/`.
9. `documentation.md` — the docs are the product surface, and three of its open items are pages the
   plan maps and the site does not have yet.

### Medium priority

`glass-renderer.md` sits here for now — *(owner's call, demoted from the list above)*. Its headline
item, the `Pass::wgsl()` still living in core (the paint-ABI leak against the Zero-GPU contract), is
a structure fix nothing outside the engine observes; the thirteen ⚡ items under it want a frame-time
baseline that `animation-engine.md`'s measurement has not produced yet, so landing them now would be
guessing. It keeps its 16 open items and its `[!]` five; nothing about it became unreachable, it just
stopped competing with the spelling work an app author pays for today.

## Status

| File | Feature | Created | Open | `[?]` | `[!]` | Status |
| :--- | :--- | :--- | --: | --: | --: | :--- |
| `hardening.md` | the boundary — untrusted bytes and fields | 2026-12-09 | 15 | 0 | 0 | open — highest priority; carries the shared path (five primitives, four commit constraints). No critical is open: the store pair landed 2026-12-06 (one queue, one `published`/`deleted`/`retained` report) and the wire pair 2026-12-09 (`header.rs` — a name and a value that cannot hold a CRLF; `body.rs` — one `Framing`/`decode` that no truncation can pass) |
| `hardening-lifecycle.md` | one owner per thread, collector and pump | 2026-12-09 | 1 | 0 | 0 | open — highest priority; the `Subscription` guard and the executor come before the eight removal paths. `Storage::open` landed with the store queue: a directory that cannot be created says so (`is_persisted`), and a flusher that cannot start writes inline. The executor landed 2026-12-09 (`common::executor` — one queue, one refusal, one slot); the three daemons that still spawn per command are their own items. `Subscription` landed 2026-12-09 with the dbus pair converted (a registration leased per head, released by `Drop`, so one clone's dispose no longer unregisters what its siblings still drain); all thirteen heads now lease their pump (`_lease: Subscription`, released by `Drop`), `PumpId` is out of the public surface, and `dbus::GroupSet` makes a service loss one call — remove disposes, so logind's and UPower's `Gone` cannot be half-written. `Subscription::cancellable` + `Cancel::waiter` give a backend loop the head's death: the monitor and the MPRIS watcher stop instead of sleeping through it. `net`'s transport installs the interrupt on the socket it opened, so an abandoned exchange returns `Cancelled` at once instead of waiting out its read deadline, and `parse_dump` answers with an outcome so an idle PipeWire graph is not reported as a missing daemon. The monitor's `Gone` clears the readings *and* the retention baseline, so no CPU rate spans an outage, and its first sample sets `ready`. BlueZ's five one-shot command threads are jobs on the runtime's executor 2026-12-09, so a burst is a logged refusal instead of a thread per call. `common::answer::ask` gives a blocking backend call the shape a view needs — the question is a job, the answer lands on a signal from the pump, and the registration ends with the answer — and logind's sleep inhibitor is its first caller, so taking one no longer blocks the reactive thread on a bus round trip. MPRIS commands are jobs too, and `common::Latest` makes a volume drag one submission: the caller overwrites the value it wants and a single drain walks it forward, so a slider is not a thread (or a bus write) per pixel. An MPRIS player disposes both of its groups when the last clone of the player drops — the `PlayerGroups` guard, because the player's own computeds capture group clones and the runtime keeps them, so dropping the player never disposed anything; `PropertyGroup::stop_watch` is the half a `Drop` may call, since a drop that runs inside a listing's signal write cannot clear another signal |
| `hardening-state.md` | state machines and arithmetic that must not lie | 2026-12-06 | 21 | 0 | 0 | open — highest priority; four items are one surgery on the cache `Entry`, and two (counter, single-flight) are prerequisites |
| `lint-guidelines.md` | the general rules the audit earned — five shapes, no package names | 2026-12-06 | 1 | 0 | 0 | open — highest priority; the escape, `vacuous-assertion`, `unbounded-read` and `display-as-identity` landed 2026-12-06 (docs/riode-lint.md R18-R20), six findings now fail the build; only the workspace `cast_*` lints remain, and they need one `--update` |
| `audit.md` | domain isolation — capability surfaces, gates, re-exports | 2026-12-02 | 4 | 0 | 2 | open — C1, H1, H2, H3, H5, H6, H7, H8, H9, M1, M2 and M7 landed 2026-12-09 (the reconciler takes a ctx; `get_mut` is crate-only and outside code edits style through `edit_style`; the PAM stub is an argv argument, not an environment variable; an `AssetId` is minted only by `hash()` or `FromStr`; the keymap has one writer, `input.bind`; the tree's plumbing fields and `NodeState` groups are crate-only, read through `window_size`/`is_settling_presence`/`axes_of`; the polkit flow is read through `flow()` and its `handle` door is crate-only; a `Storage` is reached only through `use_storage`, its byte verbs are crate-only, and `namespace(name)` gives a crate its own key space; the prelude globs `foundation::authoring` rather than `foundation::*`, and `hot_reload` left it; the `internal` module is gone, its emitted paths now aim at the doc-hidden `__contract`; a macro that cannot resolve the runtime crate now says so instead of guessing `::riode`; and the renderer's ten `RIODE_*` dials are a `RenderOptions` value read once by the host, so two arms live in one process; the motion preference has one writer, `input.set_reduced_motion`, which sets its own window's reveals and publishes the engine's copy, the free setter gone; the scheduler's runtime handle is crate-only behind `Engine::runtime()`, with `Signal::new` doc-hidden as the head-and-probe door the views never take; the hot-reload image names its rasterizer as `backend` with an allow-list instead of aliasing the engine to `wgpu`; `riode-input` no longer re-exports the DSL or `view!`; identity is written only by the reconciler (`Key`'s field and `LayoutNode.key` are closed, read through `key()`); the online probe is `OnlineProbe` so it stops sharing a name with NetworkManager's enum; a PAM conversation names an installed stack instead of taking a `pam.d` directory, answers stop carrying the dead `consumed` flag and no-op unless a prompt is awaited, and a failed password stops re-prompting at the third attempt; the device chain is a `probe` feature and `WgpuRenderer::gpu()` is behind it; the dead XDG resolver and the SIMD swizzle kernels are deleted; `ChildHandle` is no longer `Clone`; and `riode-toolkit-io` fakes processes through a `Spawner` port instead of shelling out) L1, L4, L5, M3, M4, M8, M9, M10, M11, M12, M15, M16 and half of M13/H10 landed with it; M14 and L3 are deferred with reasons, H4's `hot_reload` feature and M13's typed proxy factory stay open; H1/H3 stay the amplifier |
| `audit-defensive.md` | defensive gates — the defensive half of the same audit | 2026-12-02 | 17 | 0 | 2 | open |
| `glass.md` | the four upstream glass ports, shader for shader | 2026-11-29 | 26 | 0 | 0 | open |
| `glass-renderer.md` | the effect execution model (capture → ordered pass chain) | 2026-12-04 | 16 | 0 | 5 | open, medium priority — below `documentation.md` until a frame-time baseline exists |
| `architecture.md` | workspace and engine structure — retention, placement, paint ABI | 2026-11-27 | 14 | 1 | 0 | open |
| `architecture-text.md` | the glyph pipeline — atlas, bearing, shaping handoff | 2026-11-27 | 14 | 0 | 0 | open |
| `dsl.md` | the view macro, prop grammar and prop inventory | 2026-11-23 | 12 | 0 | 1 | open |
| `dsl-deferred.md` | parked DSL surface, each with its reason | 2026-11-23 | 0 | 1 | 28 | deferred |
| `dsl-control-flow.md` | Rust-style control flow (`if`/`match`/`for` as expressions) | 2026-11-23 | 15 | 0 | 0 | open |
| `grammars.md` | one grammar, one parser, callable from `view!` and from Rust | 2026-12-05 | 0 | 0 | 0 | closed — every attribute grammar is build-time and lives in `riode-grammar` with its `FromStr`/`parse` twin, all seven divergences are closed, the spelling audit is closed, every `grammar::` re-export carries its six-section doc under a probe, and `riode_grammar!` lets a prop outside the framework own a keyword table. Left the framework by design: a *shaped* third-party grammar is `dsl.md`'s `riode-macro-grammar` |
| `signatures.md` | what a call site may look like — arity, flags, chains | 2026-12-05 | 0 | 0 | 2 | deferred — the redesign landed (the value the arguments belong to is the value the function takes: `Segment` for a timeline entry, `Release` for a scroll release); the baseline is 115 wide signatures, and the two left need an owner's call |
| `toolkit.md` | `crates/toolkit/` — the platform and service crates | 2026-12-01 | 25 | 0 | 0 | open |
| `toolkit-system.md` | desktop/system integration — tray, notifications, polkit, store | 2026-12-02 | 5 | 0 | 10 | open, mostly deferred |
| `animation.md` | the motion API — springs, transitions, the declared phases, presence | 2026-12-03 | 12 | 0 | 2 | open |
| `gestures.md` | the named gesture — pinch, swipe, cancel, the press-and-hold family | 2026-12-07 | 0 | 0 | 1 | closed — every gesture landed; three/four-finger is the compositor's |
| `animation-engine.md` | the animation execution model — tracks, sampling, scheduling | 2026-12-03 | 5 | 0 | 1 | open |
| `documentation.md` | the end-user documentation site, and the queue features feed page work into | 2026-12-03 | 7 | 0 | 0 | open — three pages that do not exist yet, the generated prop reference, the grammar-door sweep, the kit page, and the drifted `path:line` citations |
| `scroll.md` | the viewport: publication, windowing, the components that leave | 2026-12-04 | 4 | 1 | 1 | open, Stage 4 half-built |
| `never-crash.md` | the panic policy — what may panic and what must not | 2026-12-05 | 3 | 0 | 0 | policy + 3 open |
| `seams.md` | the child-value boundary, doc pins, verification debt | 2026-12-05 | 4 | 1 | 2 | open |

Totals: **237 open, 4 unverified, 54 deferred**. Twenty-five features; seven closed.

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
