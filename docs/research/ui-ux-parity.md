# ui-ux-parity.md — what the UI/UX roadmap shipped, and what is still wrong

An independent audit of `ui-ux-roadmap.md`, run 2026-11-30 against the working tree, in two
passes: **parity** (does the code do what the spec says, claim by claim) and **defects** (read
the implementation adversarially and find what is broken).

Method: read the spec's normative sections, then check each checkable claim against source.
No cargo, no screenshots — the project forbids visual verification and the developer owns the
build tree. Every row cites a `file:line` that was read. Anything not read is listed in §5 as
unverified rather than guessed.

**Headline.** The algorithms are faithful; the *wiring* is not. The motion model, the eleven
selection gaps, cross-node selection, copy/cut/paste, undo/redo and inline IME are all present
and, where the spec gave closed-form acceptance values, asserted numerically. What is missing
is mostly state that exists and nothing feeds, plus a handful of engine paths the spec names
and no code implements.

---

## 1. Verified present (the audit's positive half)

Not a summary of the spec — a list of what was checked and found correct, so the next audit
does not re-derive it.

| Area | Evidence |
| :--- | :--- |
| §15 motion: every constant in §15.12 (`λ` 10/12/8/10/30, caps 4/0.9/6 × V, `ε_x` 0.05, `ε_v` 2, `MAX_STEP_SECS` 0.1, `c` 0.55, `ω_rb` 20) | `scroll/motion.rs:14-41` |
| §15.13 acceptance values asserted, not eyeballed (63.2121, 367.879, 100.000, 31.674, 49.787, 2800 cap, 0.5 px rate independence, 250 ms ≡ 15 frames) | `scroll/motion_tests.rs:1,16-108` |
| §15.14 migrations: `FLING_DECAY`, `FLING_STOP`, `FLING_MAX`, `RUBBER_BAND`, `SPRING_K`, `SPRING_C`, `SPRING_X_EPS`, `SPRING_V_EPS`, `MAX_SPEED`, `target_cell` | grep each → 0 hits in `scroll/` |
| §15.9 autoscroll saturation and its three acceptance values (114.2 / 398.2 / 598.6) | `riode-input/src/autoscroll.rs:76-90`, asserted at `:160-170` |
| §4.3 reveal: 8 px margin, depth 8, one scroller per frame innermost-first, cancel on unmount/no-rect, clamp to `[0, max]` each frame | `riode-input/src/reveal.rs:15,21,57-68`; `scroll/handle.rs:180-206` |
| §13.1 all eleven selection gaps, incl. document-wide Ctrl+A before the content gate and the `join_parts` inline/block separator | `input/selection.rs:691-720`; `input/clipboard.rs:19-30` |
| §13.5 click ladder 0/1/2/3+ = char/word/paragraph/document, granularity held through a drag | `input/selection.rs:89-99,166,260-264` |
| Cluster-accurate band edges, edges in either order (reversed runs paint) | `text/selection.rs:564-590` |
| Editable path: `edit_content`, `editable ⇒ selectable`, grapheme Backspace/Delete, `single_line`, `max_chars` in chars with the replaced span counted as freed, `changed:false` for inert keys, `HISTORY_LIMIT` 100, `Restore` keeps the redo future, Ctrl+Z consumed with an empty stack | `text/leaf.rs:826-1000` |
| Caret: 530/530 ms, reset on keystroke, hidden for a non-collapsed span, `None` by default on readonly | `text/caret.rs:33-35`; `text/leaf.rs:831,733,744`; `text/paint.rs:87-95` |
| Selection survival: append keeps the span, rewrite drops it; keyed unmount memory is take-not-read and gesture-scoped | `text/leaf.rs:1156-1162`; `input/selection_memory.rs` |
| Engine default band: one `Solid` stage, 30 % accent, one `unwrap_or_else` in paint | `foundation/solid.rs:35-39,92-94`; `text/paint.rs:62-63` |
| Roof keys: one normalisation, `Primary` resolved at parse, 19 cursor icons, `OutsetStroke` ring with its own WGSL and naga test | `chord.rs:191-205`; `cursor.rs:11-31`; `primitives/stroke/outset.rs` |

---

## 2. Parity deltas

Severity here means "how much of the promised behaviour a user cannot get", not code risk.

| # | Spec | Verdict | Evidence | Consequence |
| :-- | :--- | :--- | :--- | :--- |
| P1 | §3.4 / §3.6 / §4.9 `window_active`: no ring in a background window, band drops to 0.12 | **MISSING** | `controller.rs:230` (setter, zero callers), `:80` (starts `true`); `runner/pointer.rs:87` sends `Focused(false)` only to gesture cancel | both behaviours are unreachable in-tree; two spec rows and a demo signal (`scroll_demo/selection.rs:15`) read a value nothing writes |
| P2 | §3.3 / §4.4 press on empty space blurs | **MISSING** | `.blur()` → 0 callers; §3.3's `pressed_this_frame` does not exist | a focused control stays focused and ringed after clicking the page background |
| P3 | §3.4 focused entry unmounts → next / previous / clear | **MISSING** | `controller.rs:283-287`; `tab_order.rs:41-46` tombstones only | see D4 |
| P4 | §3.2 tier is `Value(n > 0)` | **DIFFERENT** | `tab_order.rs:73-76` | see D5 |
| P5 | §3.2 / §4.2 `enabled` prop | **MISSING** | `focusable.rs:58` hardcodes `None`; the predicate at `focus.rs:78-83` is dead | a disabled control cannot exist, so "skipped by Tab, unfocusable by click, disable behaves like unmount" are all unreachable |
| P6 | §4.5 conflicts detected at install, warn + debug panic | **MISSING** | `keymap.rs:239-262`; only callers are `keymap/tests.rs:50,66,76` | a double binding is silently first-wins |
| P7 | §4.5 sequence state cleared on click / focus change | **MISSING** | `key_dispatch.rs:96-98` documents it; no external caller | Ctrl+K, click, C completes the sequence |
| P8 | §4.7 cursor recomputed on layout change and after wheel | **DIFFERENT** | `update_hover` only from pointer move/release (`router.rs:213,278,420`); `dispatch_wheel` never refreshes | content scrolling under a stationary pointer keeps the old icon |
| P9 | §4.6 ring radius follows the target's `rounded` | **DIFFERENT** | `focusable.rs:42,86`; no caller passes it | every ring is square |
| P10 | §4.8 / §13.2 caret hidden while the window is not key | **MISSING** | `text/leaf.rs:744`; no window value reaches `riode-elements` | the caret blinks in an unfocused window (table stakes on desktop) |
| P11 | §4.8 caret width `max(1, ceil(dpr))` | **MISSING** | `text/selection.rs:17`, `text/paint.rs:96` | a 1-physical-px hairline on a 2× display |
| P12 | §13.2 / §13.5 caret paused during a pointer drag | **MISSING** | `caret.rs:56,67`; `set_paused` has no caller | dead field, unimplemented rule |
| P13 | §13.5 band alpha `0.18` (focused control in an unfocused window) | **UNREACHABLE** | `selection_theme.rs:70,94` — nothing passes `focused: false` | a tested constant, not a behaviour |
| P14 | §4.3 a wheel or drag mid-reveal cancels the reveal | **MISSING** | `reveal.rs:38-68`; `cancel` only called from inside `resolve` | a Tab reveal fights a wheel for up to 8 frames |
| P15 | §4.9 bidi/RTL bands need a `level` on the shaped glyph | **MISSING** (precondition) | `text/glyph.rs:11-19` has no `level` | the row cannot be satisfied as specified |
| P16 | §3.1 editable text asks `Engine::focus_selection` | **MISSING** | no such symbol | reported, not re-derived by this audit |

---

## 3. Defects

Numbers are stable: refer to them as `ui-ux-parity.md` D*n*.

| # | Sev | Symptom | Cause | Fix | Gate |
| :-- | :--- | :--- | :--- | :--- | :--- |
| D1 | high | **The edit path can panic.** `String::replace_range` panics off a char boundary; the offsets are clamped to `len` but never snapped | `text/leaf.rs:927` then `:953,960,965`; same shape `:835,847,874,884`. Reachable exactly as the code's own comment anticipates ("the app may have rewritten the content underneath it"): compose at 4, app rewrites content to `"日本"`, next IME update runs `replace_range(0..4)` | snap every offset with `snap_to_boundary` before any slice, in `publish`'s callers and in both edit paths | a test that rewrites a leaf's content to a 3-byte-per-char string mid-composition, then composes again: no panic |
| D2 | high | **Clicking the page background never blurs** — the "1998 form" failure §3.3 exists to prevent | no `pressed_this_frame`, no `blur()` caller (`controller.rs:142`) | add the flag + a root press hook to `InputController`; blur in the post-layout reset | press a chip then press empty space: `focused()` is `None` and no ring is painted |
| D3 | high | **Ring paints in a background window; alt-tab does not leave `Keyboard` mode** | `ring.rs:16-18` × `controller.rs:80,230` | forward `WindowEvent::Focused` from the runner to `set_window_active`, and `set_mode(Pointer)` when it goes false | with the window unfocused: no ring, and the first key after refocus does not retro-ring |
| D4 | high | **Focus leaks when the focused node unmounts**: `is_focused` stays true, `activate()` no-ops silently, `focus_within` lies, and the next Tab restarts at an end | `controller.rs:283-287` never reconciles; `tab_order.rs:95` returns `stops[0]` when the key is gone | in `frame`, if the key is no longer reachable, `commit(None, None)` (or step to the neighbour) | remove the focused chip with a branch: focus moves off it, and Tab continues from the neighbour |
| D5 | high | **A negative `tabindex` becomes the first tab stop** | `tab_order.rs:73-76` has no sign test | `if value > 0 { (0, value, …) } else { (1, 0, …) }` | `Value(-1)` and `Value(0)` are not hoisted above `Auto` |
| D6 | high | **The router's caret mirror goes stale on every keystroke**, so `Engine::selection_caret_rect()` — the IME candidate window and any client autoscroller — follows a caret N bytes behind | `publish` stores the new span before returning it (`text/leaf.rs:332-333`), so `apply_edit`'s guard (`text_input.rs:64-66`) is always false; `engine.rs:960-966` prefers the stale mirror over the leaf | always call `apply_key_selection` from `apply_edit` | type 5 chars after a click: `selection_caret_rect()` moves with each one |
| D7 | med | **Caret invisible for up to 530 ms after a refocus.** `reset()` restarts the phase but keeps the clock reading, which charges the whole unfocused interval to the fresh cycle (`&&` short-circuits, so `at` only ticks while focused) | `caret.rs:62-64` vs `:82-90`; `leaf.rs:744` | `self.at.set(None)` in `reset()` (`visible_at` already treats `None` as step 0) | click into a field after 0.7 s idle: the caret is drawn on the next frame |
| D8 | med | **Backspace can split a grapheme cluster**, orphaning a combining mark | `move_grapheme` snaps to a *char* boundary while its doc claims the cluster edge (`text/selection.rs:124-141`); from `e`+U+0301 at offset 1 it deletes `0..1` | snap with `cluster_floor`/`cluster_ceil` | caret mid-cluster, Backspace: the whole cluster goes and nothing orphaned remains |
| D9 | med | **Paste merges into the typing-run undo step**, so one Ctrl+Z removes the paste and the word before it | paste arrives as `KeyCode::Text` and `start == end` coalesces (`text/leaf.rs:892-895`); the existing test only pastes with no preceding typing | `Text` with more than one scalar, or anything via `dispatch_paste`, is `Push` | type a word, paste, undo once: only the paste goes |
| D10 | med | **Enter/Space are swallowed with nothing focused**, so an app's global binding for them never fires | `defaults.rs:36-45` calls `activate()` and `feed` reports handled regardless (`key_dispatch.rs:136-146`) | bind with `.when(focused.is_some())`, and decline when `activate()` returns false | with no focus, Enter reaches an app-level `on_key` |
| D11 | med | **Drag autoscroll can crawl a scroller the pointer is not in** — in a two-pane layout the wrong pane moves | `autoscroll.rs:96-133` picks the smallest *area* among all handles and never tests containment | skip handles whose viewport does not contain the pointer | two side-by-side scroll areas, drag in one: the other never moves |
| D12 | med | **Reveal bottom-aligns a target taller than the viewport**, scrolling its top (and the ring) out of view; §4.3 rule 2 says align the start | `handle.rs:196-202` only distinguishes "before lead" and "past trail" | when `size > extent - 2*margin`, aim `pos - lead` | focus a card taller than its list: its top edge lands at the margin |
| D13 | med | **A rewritten keyed leaf gets its old span back**, so a band lands on characters nobody selected | `dsl/leaf_def.rs:138-160`: `clear_selection` and `!same_type` wipe the state, then the memory restore runs unconditionally | skip the restore when `change.clear_selection` | a keyed row whose text is replaced comes back with no band |
| D14 | med | **`selection_memory::forget(&key)` is dead**, so a span remembers itself into a selection that later shrank away from it — and by the span-membership copy rule it is then copied | `selection_memory.rs:67` is called only by its own test; only `forget_all` is used (`input/selection.rs:136,578,589,604,692`) | forget keys outside the new `cross_ranges` set | drag rows 1→5, back to 2, remount row 3: no band, and the copy does not contain it |
| D15 | low | Ring always square | `focusable.rs:42` | inherit `rounded` from the bound `ElementRef`'s style | a rounded chip's ring is concentric |
| D16 | low | Cursor stale after a wheel and after a layout change | `router.rs:293-317` | refresh hover from the last pointer position once per frame | scroll under a stationary pointer onto a selectable row: I-beam |
| D17 | low | Caret width ignores the device pixel ratio | `selection.rs:17` | resolve against the paint context's scale | 2× display: a 2-physical-px caret |
| D18 | low | No band culling: one `DrawSurface` per *layout* line, so Ctrl+A on a 10 000-line run emits 10 000 commands per paint | `text/selection.rs:601-627` | pass the visible line range and skip outside it | a long select-all frame's command count is bounded by the viewport |
| D19 | low | `Entry::order` and `CaretBlink::paused` are fields nothing writes; `MAX_STEP_SECS` is defined twice (0.1 in `scroll/motion.rs:37` and again in `riode-input/src/autoscroll.rs:43`, both exported) | — | expose or delete; import the one | `cargo lint` has no duplicate-constant rule, so this needs a human |
| D20 | low | Docs contradict code in two places: `move_grapheme` claims cluster snapping (D8), `TextConfig::selection_fill` says `None` highlights nothing while paint substitutes the engine default (`text/config.rs:153-156` vs `text/paint.rs:62-63`) | — | fix the comments; the behaviour is the one §11 P11 chose | — |

---

## 4. Reported by the audit, not reproduced

Listed so they are not re-reported as new, and so nobody acts on them without a second look.

| Claim | Why it does not hold |
| :--- | :--- |
| "An ancestor scroll viewport eats `Space` before the client keymap, so a focused chip does not activate" | `fire_key_chain` starts at the engine's *text-selection* focus, or at `root` (`router.rs:317-321`). A `Focusable` chip is neither, so the scroll viewport is not on that walk at all. The narrower true statement: when a *selectable run* inside a scroll viewport has focus, ancestor handlers do run before the root keymap — which is the design the spec asks for. |
| "`Tab` being in `dispatch_key`'s route-first list is a defect" | §3.2 does ask for its removal, but the walk above makes it inert for the chip case. Worth cleaning up, not a bug. |
| "A `ß` press compares equal to an `S` binding, and the `+` key cannot round-trip" | Plausible from `chord.rs:52-58` and `keyboard.rs:52-58`, not reproduced end to end; treat as a hypothesis with a cheap test. |

---

## 5. Unverified

- Test counts and `cargo check`/`cargo test` totals quoted in the roadmap's phase log — the audit
  was not permitted to build. Counts were not re-derived.
- Whether the pacer paints the frame after a keystroke (D7's "visibly restarts" half), and the
  real IME behaviour on Linux: `Ime::Preedit("")` → `Cancel` (`runner/pointer.rs:219-221`) is
  plausible for winit but platform-untested here.
- Whether `scope={DIALOG}` (a bare `u32` at the call site vs `Option<ScopeId>` in the prop)
  makes the demo's trap work — the component macro was not read.
- `text/syntax.rs`, `settle.rs`, `runs.rs`, `shape.rs`, `keymap/*`, `scope/*` beyond what the
  rows above cite; `app/runner/clipboard.rs`.
- Whether a scope pop can leave `InputController::focused` and the leaf's `slot.focused`
  disagreeing (needs the scheduler's rebuild path).

---

## 6. What this changes in the roadmap

Four corrections were applied to `ui-ux-roadmap.md` while writing this document, because it is the
spec and nobody should read a stale status:

1. The status banner no longer says "landed in full" — every specified behaviour is implemented,
   but the audit found wiring gaps and defects, now enumerated here.
2. §6's phase table no longer says Phases 5, 8 and 9 are "partly landed": §12 had already recorded
   their blockers closed, so the table was stale rather than the work.
3. §12's paragraph claiming `clipboard_content_for` "still filters on the routed node ids" was
   obsolete — the function decides membership by span (`input/selection.rs:633-659`).
4. §12's opening line said "nothing is open", which reads as "the tree is clean". It now says the
   *spec* has nothing open and points here for the tree, so the two statements cannot be confused
   again.

What was **not** changed: the spec itself. Every row in §2 is a place the *code* is behind the
spec, not a place the spec was wrong, and D19's duplicated constant is the only rule the plan
did not already cover.
