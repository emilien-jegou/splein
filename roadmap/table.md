# table.md — a data grid: the layout is already there, and the only gap is a live track list

**Re-read against the tree on 2026-12-21, after the owner asked what a table looks like in this DSL and
whether `<row cols>` already does it.** The answer to the second question is **yes, mostly**: `<row>` *is*
a grid once it states a column list, and auto-placement already fills it row by row. The answer to the
first closed the file's oldest question: **there is no table component and none is planned** — the
concept is documented, the prop it needs is generic. The one thing that cannot be written today is a
track list the view can *rewrite*, which is what a frozen header needs (its columns live in a different
container from the body's) and what column resize needs.

## A table, today, in full

```rust
view! {
    <row w="fill" cols="220 | fill | 120" auto-rows=44>
        for heading in ["Name", "Email", "Age"] {
            <text p=12 text:fw=600>{heading}</text>
        }
        for record in records {
            <text p=12>{record.name}</text>
            <text p=12>{record.email}</text>
            <text p=12>{record.age}</text>
        }
    </row>
}
```

That is a table. The columns line up because **one container owns the tracks** and every cell is its
child — nothing coordinates rows with each other:

- the stated list is the main axis and the cross axis grows freely, so placement fills a line and then
  wraps to the next (`layout/grid.rs`, rule 2: "the main axis is bounded, the cross axis is not");
- `auto-rows=44` is the extent of every cross track the author did not state (`layout/engine.rs:993`,
  `auto_rows` → `place_wrapped`);
- a heading is a cell like any other, so nothing is special-cased for a header row;
- a cell is an **element**, not a string — `<row gap=4>` holding an avatar and a name is one cell. That
  is the sentence that decides the component question: a `Table(columns, rows)` whose cells are `String`s
  serves a settings panel and not a dashboard.

Pinning is there for the cases that need it, and it is **physical**: column then row, whichever way the
parent flows (`foundation/slot.rs`).

```rust
// a row that expands into a detail band — the span starts a fresh line by itself
<row cols="220 | fill | 120" auto-rows=44>
    …
    <g span=(3, 1)>…the record's detail, across every column…</g>
</row>

// a cell pinned where the author wants it
<g at=(0, 2) span=(2, 1)>…</g>
```

`Board::scan` slides along the line and starts the next one when the span no longer fits
(`layout/grid.rs::Board::scan`), so a full-width band needs no coordinate arithmetic. `pack="dense"`
fills the hole when the author wants that instead.

The frozen half is not layout at all: a corner that never moves, a header that follows the body sideways,
a first column that follows it down and a body that follows both is **one `ScrollHandle` cloned into
three viewports** — proven out-of-crate (`crates/riode/tests/linked_scroll_probe.rs`, four probes) and
taught in `08Scroll.mdx`. The header may also simply be the viewport's pinned row (`sticky={…}`,
`primitives/src/group/viewport.rs:91`).

## The one real gap: `cols` is a static list

A track list can be written two ways today, and both are resolved before the view runs:

- `cols="220 | fill | 120"` — `impl IntoProp<TrackList> for &'static str`, which is
  `TrackList::from(str)` (`dsl/prop.rs:183`, `From<String>` beside it);
- `cols=3` — `TrackList::from(u32)` (`dsl/prop.rs:397`).

There is **no `IntoProp<TrackList> for Signal<TrackList>`**. `Size` and `Sizing` have one
(`dsl/prop.rs:119,148`), `TrackList` does not, so `cols={columns}` does not compile. Everything that must
*change* a partition is therefore unwritable — and two of those things are the table's whole remaining
feature list:

```rust
// today — a frozen header retypes the body's columns, and the two drift
<col>
    <scroll axis="x" h=40 handle={body.x.clone()}>
        <row cols="220 | fill | 120">…headings…</row>
    </scroll>
    <col>                                  // the body's rows live in another container
        <row cols="220 | fill | 120">…cells…</row>
    </col>
</col>

// after — one list, in a signal both containers read
let columns = use_signal(|| TrackList::from("220 | fill | 120"));
view! {
    <col>
        <scroll axis="x" h=40 handle={body.x.clone()}>
            <row cols={columns.clone()}>…headings…</row>
        </scroll>
        <col>
            <row cols={columns.clone()}>…cells…</row>
        </col>
    </col>
}
```

Note what this does **not** need: no cross-container resolution pass, no shared-geometry registry, no new
solver phase, and no change to the layout engine at all. A `Prop::Dynamic` is evaluated when the node
updates and its read subscribes, which is the path `w={signal}` already takes (`dsl/prop.rs:119`); the
folded list is then re-counted and re-widened every layout pass against the container's own content box
(`group/mod.rs:789`, `track_list.rs::count`). So one impl pair plus the existing `FromStr` is the whole
mechanism: a resize writes `columns.set(TrackList::from(format!("{} | fill | 120", px)))`, the read
subscribes, and both containers reflow — each resolving the same list against its own width, which is
exact for a length and correct for `fill`.

`share-cols` stays what it is, and deliberately: it agrees on **resolved extents** measured from content
(`layout/share.rs:161`) and refuses a member that states a list of its own (`share.rs:84`, the refusal `states_bands` at `:217` makes). "We agree on
the same partition" and "our bands are equally tall" are two different relations, and this file used to
conflate them.

## p1

- [x] 🧱 **A live track list** — done 2026-12-22, and the premise was half wrong: the lane already
      existed. `IntoProp<T>` has a **blanket** implementation for `Signal<T>` and `Computed<T>`
      (`reactive/prop.rs`), so `cols={columns}` with a `Signal<TrackList>` always compiled — what was
      missing was the *count* door (`cols={n}`, a `u32` into a `TrackList` slot) and any proof that the
      engine re-partitions rather than keeping the first list it resolved.
  - Landed: `impl IntoProp<TrackList> for Signal<u32>` / `Computed<u32>` beside the static `u32` door
    (`dsl/prop.rs`), and `crates/riode/tests/live_tracks_probe.rs`, which is the real answer — five
    probes. One signal partitioned by `100 | fill | 60` re-partitions to `fill | 100` on the next frame
    (and the third child starts a new line rather than inventing a track); a live *count* goes 2 → 4
    equal tracks; a wider first track moves its neighbours while the row's own box stays put; and the
    frozen-table case — one signal over a header and a body, `80 | clamp(120, fill, 200) | 40`, then
    `160 | …` — moves both containers together on the frame the list changed.
  - Recorded: a live **string** gets no door. It would have to answer what a malformed partition means
    at run time, and the answer an author gets at the literal (a debug panic naming the spelling) is not
    one a data-driven list can give. A caller with a string parses it once, where it can still refuse.

## p2

- [ ] 🧭 **Column resize** — a drag on a header divider that writes the shared `TrackList`.
  - Why: the one interaction a table has that a list does not.
  - Where: a component or a recipe over the item above, plus `share-cols` if the body's rows are separate
    containers.
  - Gate: dragging a divider moves the header and the body column together and the frozen first column
    keeps its width.
  - Needs: a decision on what the drag writes — a pixel track (`220px | fill | 120px`) survives a window
    resize and is what a table wants; a fractional one survives a column resize instead. Pixels.

## p3 — decided, recorded

- **There is no table component, decided 2026-12-21 by the owner.** Not a tag, not a
  `#[component] Table(columns, rows)`, not a hook. The concept is documented instead — **written
  2026-12-22** as `21AutoGrid.mdx` *"A table is a `<row>`"*, which is the page a reader arriving from
  `<table>` needed: the container, the header-as-first-line, `auto-rows=44`, `at`/`span` for a pinned
  cell and a detail band, and a table of the HTML tags that have no counterpart here — because a
  component would have to decide cell types for the author (a `String` cell serves a settings panel and
  not a dashboard), while `<row cols>` plus cells already says it. What the *framework* owes is one prop shape, which is p1 above, and it is
  filed as "a partition the view can rewrite" rather than as anything table-shaped.
- **Virtualisation stays the viewport's business.** `ScrollWindow` already renders a window of rows from
  an index range; a table component that measured its own rows would fork that.
- **Sorting, selection, editing and arrow-key navigation are app logic.** They read and write the app's
  data. The navigation sentence is written: focus follows declaration order, which for a table is
  left-to-right then top-to-bottom, and `pack="dense"` is the one thing that can move a cell off it
  (`Grid::displaced` files the divergence and the run reports it).
- **A tree is not a table.** Expand/collapse is a view of the app's data and shares nothing with the
  tracks above.
