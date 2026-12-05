# scroll-plan.md — the viewport publishes, the content windows itself

Status: **implemented — stages 1-4 landed, `cargo lint` green.** Supersedes the `<grid>`/`<plane>` proposal (deleted
`desired-dsl-infinite-xy.md`); nothing of that document's tag surface survives.

## The verdict this plan rests on

Virtualisation does **not** get a primitive. Three facts decided it, all visible in today's code:

1. `scroll/frame.rs::viewport_frame` already documents the split: *"what they differ in is the
   content group they hand over — a child list, or a windowed row segment with an explicit
   extent — and that stays with each caller."* `virtual_view.rs` re-implements that content group
   (the four-way `match` on `axes`, `absolute`, `isolate_children`, `scroll_offset_*`) only to add
   `h={total_extent}`. That is a missing size, not a missing primitive.
2. The **up** channel is measurement. `clamp.rs::resolve` derives `max` from `content.rect()`, so a
   virtualiser that sizes its own box to the track total hands the viewport its `max` with no
   wiring. There is no cycle to break.
3. The **down** channel already exists and is unused: `reactive::context` provides
   `Context<T>::provide(Signal<T>)`, `get() -> Ctx<T>`, and `Prop::Context` (whose `is_dynamic()`
   is true, so a node carrying it subscribes and rebuilds at drain time — the same-frame landing
   II.18.24 established survives). It has no production user; `view.rs` and `virtual_view.rs` take
   `handle: Option<ScrollHandle>` instead. That prop *is* the manual context.

So: one new fact on `<scroll>`, one library (`Tracks` + `Window`), and components on top. The
concept taken is **"the viewport publishes where it is looking, and the content states how big it
is."**

## Model

```
<scroll>      owns the clip, the offsets, the physics, the thumbs     → publishes ScrollArea   [elements]
Tracks        owns track geometry (size, start, index_at, edit log)   → app-owned, written on resize [helper]
Window        owns the index range                                    → reads ScrollArea + Tracks [helper]
component     owns semantics (list, sheet, canvas, headers, cursors)  → sizes its box; that IS the extent [example]
```

**Scope boundary.** `riode-elements` grows **one element fact** — the `ScrollArea` its viewport already
owns — plus two non-element helper modules. `Sheet`, `VirtualList` and `Tiles` are *example-level*
concepts: they are ordinary app code written against the published area, and they live in
`examples/scroll_demo/` next to the current `VirtualTableRow` / `TwoAxisRow`. Nothing of them ships as
a tag, an element, a `_attr` macro, or a prelude export.

The helper modules are the one judgement call, and the reason is tests: `Tracks` is precision-critical
arithmetic (an inverse over sparse overrides, with hidden-track tie rules) and this workspace's
examples are `cdylib` UI modules with no test harness at all. Shipping that as example code would ship
it untested. `crates/core/riode-elements/src/` already carries non-element modules in exactly this
role — `drag_value.rs`, `gesture.rs`, `config.rs` — so `tracks/` and `window/` sit beside them, not
among the elements.

One rule the whole plan hangs on: **the area is read inside a segment builder, never in a component
body.** A body read is per-rebuild and a frame late — the II.18.24 defect, relocated. `Window::segment`
exists so the correct usage is the only usage.

## Surface

```rust
/// What a `<scroll>` publishes to its content subtree.
#[derive(Clone)]
pub struct ScrollArea {
    pub axes: ScrollAxes,
    /// Content-space rect in view: origin is `(offset.x, offset.y)`.
    pub visible: Signal<ResolvedRect>,
    /// The clipped viewport box, in window space.
    pub viewport: Signal<ResolvedRect>,
    pub offset: Signal<ScrollOffsets>,
    pub max: Signal<ScrollOffsets>,
    pub reveal: Rc<dyn Fn(ResolvedRect, f32) -> bool>,
    pub scroll_to: Rc<dyn Fn(ScrollOffsets)>,
}

pub fn use_scroll_area() -> ScrollArea;          // nearest enclosing <scroll>; panics with its identity
pub fn try_use_scroll_area() -> Option<ScrollArea>;

/// Sparse track geometry: a default plus sorted overrides. O(log k) both directions.
#[derive(Clone)]
pub struct Tracks { /* default, overrides, edit log, epoch */ }
pub fn use_tracks(init: Tracks) -> Tracks;       // retained across rebuilds; `init` wins once

pub enum TrackEdit { Insert { at: usize, n: usize }, Remove { at: usize, n: usize } }

/// The index range a window covers, and the extent it states.
pub struct Window { /* … */ }
impl Window {
    pub fn rows(tracks: Tracks) -> Self;         // one axis, open
    pub fn columns(tracks: Tracks) -> Self;
    pub fn cells(rows: Tracks, cols: Tracks) -> Self;
    pub fn span(self, rows: impl Into<Span>, cols: impl Into<Span>) -> Self;   // bounded; open by default
    pub fn overscan(self, cells: usize) -> Self;
    pub fn grow(self, how: Grow) -> Self;        // open-axis ratchet quantum
    pub fn lead(self, viewports: f32) -> Self;   // prefetch band for on_reach
    pub fn on_reach(self, f: impl Fn(Reach) + 'static);
    pub fn width(&self) -> Prop<f32>;            // ratcheted extent — the box sizes itself with these
    pub fn height(&self) -> Prop<f32>;
    pub fn visible(&self) -> Computed<CoordRange>;
    pub fn segment(&self, build: impl Fn(usize, usize) -> Element + 'static) -> ChildSegment;
}

pub struct Coord { pub row: usize, pub col: usize }
pub struct CoordRange { pub rows: Range<usize>, pub cols: Range<usize> }
pub enum Edge { Top, Bottom, Left, Right }
pub struct Reach { pub edge: Edge, pub cells: CoordRange }
pub enum Grow { Page, Cell, Px(f32), None }
```

Call-site shape it buys:

```rust
<scroll axis="both" w="fill" h="fill">
    <VirtualGrid cell={|r, c| view! { <SheetCell row={r} col={c} /> }} />
</scroll>
```

No `handle=`. No `<grid>`. `<VirtualScrollView>` and `RowFn` are deleted at the end of stage 4.

## What landed

| Stage | Where | Verified |
| :--- | :--- | :--- |
| 1 · `ScrollTrack` | `riode-elements/src/scroll/tracks/{mod,geometry,hook,tracks_tests}.rs` | 12 unit tests |
| 2 · `ScrollArea` | `scroll/area.rs` + `GroupDef.providers` (core) + `GroupElement::provider` | `ScrollView` publishes; `use_effect_post_layout` reader |
| 3 · `ScrollWindow` | `scroll/window/{mod,units,range,segment,range_tests}.rs` | 6 unit tests |
| 4 · components are examples | `examples/scroll_demo/windowed.rs` (`VirtualList`, `VirtualTable`) | demo + bench check clean |
| 4 · removal | `VirtualScrollView`, `RowFn`, `VirtualScrollView_attr`, `virtual_scroll_probe.rs` deleted (−585 lines of framework) | — |

`riode-core` 322 tests, `riode-elements` 22 test binaries, `cargo lint` no new violations and 0
clippy warnings, all in `/tmp/riode-check` (never the developer's warm tree).

**One runtime assumption left for the visual check.** A consumer reads the area with
`scroll_area().evaluate()` in its own body, which resolves because the component body runs while the
viewport's `reconcile_children` holds the provider descent. If a body read ever turns out to be too
early, the fix is local: evaluate inside the segment closure instead — `ScrollWindow` already takes
the value, not the marker.

## Stages

### Stage 0 — settle the resolution question (blocking, 20 min)

`Context::get()` documents that a component body has no node yet, so the area may only resolve where
an ambient evaluation node exists (reconcile, scheduler rebuild, handler dispatch). The probe:

- provide a `Context<ScrollArea>` above a component, read it as `Prop<ScrollArea>` **inside a
  `Window::segment` closure**, and assert the segment sees the value in the same frame the offset
  changes;
- read it in the component *body* and record what happens (panic, stale, or live).

Outcome decides one thing: whether `use_scroll_area()` is a hook (body-readable) or only a
`Prop` fallback (`resolve_area(Option<Prop<ScrollArea>>)`). The architecture does not change either
way. Test goes in `crates/core/riode-elements/tests/scroll_area_probe.rs`.

### Stage 1 — `ScrollTrack` (landed, verified)

`crates/core/riode-elements/src/tracks/{mod.rs,geometry.rs,hook.rs,tracks_tests.rs}` — a helper
module beside `drag_value.rs`, registered in `lib.rs` as `pub mod tracks`, with no tag, no element and
no prelude export.

- `mod.rs` — the `Tracks` handle: reads, writes that bump the epoch, the edit log, `remap`.
- `geometry.rs` — the arithmetic: default + sorted sparse overrides, `O(log k)` starts, the inverse
  `index_at` over the index (with the hidden-track tie rule), and the lazy prefix array.
- `hook.rs` — `use_tracks`: retains one axis across rebuilds, allocates the epoch signal
  unconditionally so the hook order never depends on `init`.
- `tracks_tests.rs` — 12 tests over uniform / sparse / hidden / insert / remove / replay / 10⁶ rows.

The epoch is bumped only when a write actually changed something, so a no-op `set` cannot re-place a
window that did not move.

Verified green in a throwaway check tree (never the developer's warm tree):

```
CARGO_TARGET_DIR=/tmp/riode-check direnv exec . env CARGO_HOME=$HOME/.cargo \
  cargo test -p riode-elements --lib tracks
# 16 passed (12 of them ScrollTrack), 0 failed
```

`/tmp/riode-check` is still on disk and safe to delete (`rm -rf /tmp/riode-check`); it carries unit
metadata only.

### Stage 2 — what it actually needs first (found, not yet written)

`<scroll>` has to publish on the **viewport node itself**, and `GroupDef` cannot carry providers yet:
the `Provider` component in `riode-core::dsl::component` inserts a *new* `LayoutNode`, which would
re-parent the absolutely positioned content group. `w={Percent(1.0)}` would then resolve against a
0×0 wrapper and the horizontal channel would collapse.

So stage 2 opens with a small core change, then the publication:

1. `GroupDef.providers: Vec<Provided>` + in `GroupDef::reconcile`, set `state.core.provided` after the
   node exists and wrap `reconcile_children` in `context::enter_descent` (the exact three lines
   `ProviderElement::reconcile` already performs — `dsl/component.rs:80`).
2. `GroupElement::provider(Provided)` in elements, threaded through `into_def`, and four `GroupDef { .. }`
   literal sites updated (`group/mod.rs:1019`, `group_def.rs:370`, `:452`, `:525`).
3. `scroll/area.rs`: `ScrollArea`, the `SCROLL_AREA` context, `install_scroll_area` (a post-layout
   reader turns `viewport.rect()` + the channel offsets into signals), `scroll_area() -> Prop<ScrollArea>`
   for consumers. `Ctx::resolve` is `pub(crate)`, so a body-readable `use_scroll_area()` is not
   expressible — the `Prop` marker *is* the API, and that settles stage 0. Pure geometry, no
reactive dependency except the optional epoch signal. Acceptance: sizes/starts/inverse agree for
uniform, sparse, hidden, and after `insert`/`remove`; `remap` maps an index across the pending edit
log and returns `None` inside a removed range; `hide`→`show` leaves `k` back at zero.

### Stage 2 — `<scroll>` publishes `ScrollArea`

`scroll/area.rs` (the type + hooks) and a provider installed in `view.rs` / `virtual_view.rs`.
Acceptance: a plain `<scroll>` publishes; `area.visible` tracks the offset; `area.reveal` moves the
nearest channel; no existing caller changes.

### Stage 3 — `Window`

`scroll/window.rs` (helper, not an element). Pure math over `ScrollArea` + `Tracks` (offset → index range, ratchet, reach with
re-entry hysteresis, `segment` returning a drain-time `ChildSegment`). Acceptance: the window lands
in the frame that moved (trace `grid.window`-shaped event renamed `window.update`), and `segment` is
the only path that reads the area.

### Stage 4 — the components are examples, and elements gets smaller

Written in `examples/scroll_demo/` as ordinary app code, against `ScrollArea` + `Window`:

`VirtualList` (1 axis) → `Sheet` (2 axes, header band driven by `area.offset`, frozen prefix) →
`Tiles` (canvas). Each sizes its own box; that is the extent.

The same stage **deletes** from `riode-elements`: `VirtualScrollView`, `RowFn`,
`VirtualScrollView_attr`, the `prelude` exports, and the `RIODE_VIRTUAL_*` reproduction arms in
`virtual_view.rs` (the `ReproWheel`/`TrackerTicker` instruments). Net effect on the framework: one
published fact added, ~600 lines and one component removed.

### Stage 5 — the engine question this leaves open

`ScrollAxisChannel.offset`/`max` are `Signal<f32>`. `Tracks` is `f64`, so the *table* resolves
exactly, but `max` and the landed offset still quantise at ~2 px around 3 × 10⁷ px. Not this plan's
blocker (cells are placed viewport-relative in `f32` anyway), but it is the ceiling for a
million-row sheet and it should be a recorded decision, not a surprise.

## Gates

```bash
direnv exec . env CARGO_HOME=$HOME/.cargo cargo test -p riode-elements
direnv exec . env CARGO_HOME=$HOME/.cargo cargo lint        # blocking, before every commit
```

Never mutate `LD_LIBRARY_PATH`/`CARGO_HOME` to make a command run, and never build a second target
tree.

## Risks carried

- **The slot has no enforcement.** Cells size themselves via the consumer (or a wrapper `<g>`). A
  wrapper costs one node per mounted cell (~544 on a 1080p pane at 120×32) — measure before deciding
  the engine should know about slots.
- **A virtualiser wrapped in a sized `<g>` silently breaks `max`**, because the extent wire is
  measurement. One documented rule plus a trace assertion.
- **Merges, cross-cell selection, and cell-level keyboard nav** are component features now; they are
  out of this plan and belong in `Sheet`.
- **`Span` stays `usize`.** Negative-coordinate canvases translate in the builder and open with
  `offset=`.
