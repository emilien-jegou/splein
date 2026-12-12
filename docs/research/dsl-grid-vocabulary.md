# dsl-grid-vocabulary.md — tracks, allocation and the property-exclusivity question

**What this is.** The design record for the flexbox/grid/masonry vocabulary proposed for `view!`:
the model that replaced the first "one sizing vocabulary for items and tracks" sketch, the decisions
the owner settled in review, the items those decisions leave open, and the proposal that a mutual
exclusion like `wrap` versus `cols` be unrepresentable in the type system rather than a diagnostic in
the macro.

**What this is not.** Not a roadmap file, and not documentation. Nothing here is landed; no item has
a gate yet, and no code was compiled to write it. The tree claims below were read on 2026-12-12 and
carry a locator; the locator is a hint, the symbol is the claim. When this becomes work, it is split
into roadmap files by the rules in `.agents/roadmap-process.md` (see §7).

**Provenance.** The first proposal (unified sizing vocabulary, `cols`/`rows` track lists,
`pack`, `span`, `at`, `if @compact`) was reviewed against `.agents/dsl.md`, `roadmap/dsl.md`,
`roadmap/axes.md` and `roadmap/layout.md`, and the review collapsed it: the vocabulary was unified
but the *responsibilities* were not separated, which produced questions the proposal could not
answer and spellings that contradicted decisions already written down. The owner then resolved the
responsibilities (accepted here, §1–§2) and raised the exclusivity question (§4).

---

## 1. The model

Five responsibilities, one property family each:

| Responsibility | Question it answers | Vocabulary |
| --- | --- | --- |
| **Traversal** | in what order are items visited? | the tag: `<row>` / `<col>` |
| **Structure** | which boundaries are shared? | `cols=` / `rows=` (tracks, or a mode) |
| **Allocation** | how much space does a unit get? | `120`, `fit`, `fill`, `fill(2)`, `fold`, `clamp(…)` |
| **Placement** | which cell does an item land in? | automatic order, `pack=`, `at=`, `span=` |
| **Distribution** | where does unused space go? | `justify`, `content`, `items`, `self-align` |

Two allocation mechanisms exist and they are different algorithms:

- **item allocation** — items compete for space within one line (`<row>` with no tracks);
- **track allocation** — tracks compete for space and items occupy the tracks (`<row cols=3>`).

They do not need different public tags. The presence of an explicit track definition selects the
mechanism; the tag selects the direction. That is the whole of "no dedicated `<grid>`".

**The consequence worth stating plainly:** with both axes tracked, `<row cols=2 rows=3>` and
`<col cols=2 rows=3>` describe the same matrix and differ only in placement order. A "change the
axis" conditional therefore rarely needs to re-derive structure, only traversal.

---

## 2. Settled in review

These are decisions, not options. §5 lists what they leave open.

1. **No dedicated `<grid>`.** `row`, `col` and `g` remain the only containers.
2. **Implicit tracks are content-sized, and items in a track share its boundaries.** The default is
   not CSS's implicit stretching.
3. **`"shared"` leaves the public vocabulary.** An explicit track list already establishes shared
   boundaries; there is nothing left for the word to say.
4. **`wrap` and main-axis tracks are mutually exclusive.** Neither silently overrides the other. A
   tracked axis continues onto the next line when its capacity is exhausted, without a `wrap`
   declaration.
5. **`fill` is pure.** No implicit content floor, ever. Content floors are stated:
   `clamp(fit, fill, 400)` for an intrinsic minimum, `clamp(200, fill, 400)` for a numeric one.
   CSS's automatic minimum sizing is named as the behaviour deliberately not reproduced.
6. **`fold` survives, reinterpreted as a content-derived ceiling** rather than a floor: available
   space capped by natural content size.
7. **Responsive counts are explicit about their policy** (`repeat(auto, …)` maximizes the count;
   larger/fewer is a separate spelling if it ships at all).
8. **`content` and `justify` are axis words, not container words.** Whether the unit being
   distributed is a line, a band or a track is not the property's business.
9. **Spans and coordinates are always physical**: `span=(cols, rows)`, `at=(col, row)`. The scalar
   `span` is removed; flow-relative scalars beside physical tuples were the cognitive overhead that
   justified removing them.
10. **Sizing wins over alignment.** `stretch` supplies a `fill` size only where the dimension is
    unspecified; alignment operates on what is left; an item occupying all of it has nothing to
    align against.
11. **Masonry placement is a skyline search**: for an `N`-lane span, evaluate every contiguous
    `N`-lane group, take the lowest maximum occupied height, break ties in traversal order, and
    resume every covered lane at the spanning item's bottom. No general rectangle packer.
12. **Explicit placement collisions are errors**, reported at compile time where statically
    detectable. `at=` is prohibited in masonry: independent lanes have no shared row coordinate.
13. **`@compact` is not an element state.** Responsive layout reads its own source (`@available`,
    the space the parent offers before this element's own layout), and application conditions stay
    ordinary Rust expressions.
14. **Physical properties stay physical across a conditional.** `cols=3` never silently becomes
    three rows because the axis changed.
15. **`grow`/`shrink` leave the public model.** Weight belongs to the sizing value, on one axis,
    spelled `w="fill(2)"` / `h="fill"`.
16. **Fragments are transparent.** A fragment generates no box; its children are the parent's items.
    An opaque boundary must be written as one (`<col>` occupying one cell).
17. **Components exposing a single root box get a layout-item surface** (`w`, `h`, `m`, `span`,
    `at`, `self-align`) without declaring or forwarding anything.
18. **Gap resolution order matches padding and margin**, and responsive counting operates on the
    content box, after padding and after reserving explicit neighbours' tracks and gaps.

---

## 3. What the tree says today

Facts the rest of this document depends on. Read, not built.

**Sizing.** `Size` is `Fixed | Percent | Vw | Vh | Vmin | Vmax | Fit | Fill | Fold`
(`crates/core/riode-core/src/foundation/sizing.rs:6`), parsed once by
`riode_grammar::sizing::parse` (`crates/core/grammar/src/sizing.rs`). The grammar accepts the three
keywords and four viewport units plus a number/percentage — it does **not** accept `fill(2)` and does
not parse a quoted `"clamp(a, fill, b)"`. `clamp(min, size, max)` exists as a Rust function in value
position: `riode_core::dsl::prop::clamp(min: impl Px, size: impl Into<Size>, max: impl Px) -> Sizing`
(`dsl/prop.rs:226`), with `Size::clamp` beside it (`foundation/sizing.rs:206`).

**Tracks.** `GridCols` is `Count(u32) | Fit { min } | Fill { min }`
(`foundation/alignment.rs:71`), accepted as `cols="3"` or `cols="repeat(auto-fit|auto-fill, 180)"`
by its own literal grammar (`crates/core/grammar/src/grid.rs`,
`crates/primitives/macros/src/value_parser/grid.rs`), and also by `FromStr` for theme files. The
count rule is `max(1, floor((avail + gap) / (min + gap)))` (`GridCols::column_count`). `cols` is the
only track prop: **there is no `rows=`, no `pack=`, no `span=`, no `at=`, no `self-align=`.**

**Flow.** `LayoutConfig` carries `direction`, `distribution`, `alignment`, `gap`, `gap_x`, `gap_y`,
`cols`, `content`, `flow_wrap` (`foundation/alignment.rs`). The wrap prop is `flow_wrap`
(`wrap | nowrap | no | none`, `crates/primitives/src/group/syntax/flow.rs`) — note `<text wrap>`
already owns the bare word `wrap`.

**Liveness.** `FlowOverrides` holds one `Option<Prop<T>>` per statable field and folds them over the
static `LayoutConfig` (`crates/primitives/src/group/flow_overrides.rs:24`). `None` is "unstated";
`fold` is the only reader. This is the existing representation of a partially stated layout.

**Stretch already promotes `fit`.** `promote_flex_fit(Size::Fit, growing) == Size::Fill`
(`crates/core/riode-core/src/layout/engine.rs:902`): a `fit` item with `grow` set is promoted to
`fill`. Decision 10 and decision 15 both touch this function directly. *(Landed: the promotion and
`grow` itself are gone — `w="fill(2)"` states the share in the size, so there is nothing to
promote.)*

**Exclusive families already exist — for paint, resolved at runtime.** `#[prop(exclusive =
"shape")]` on a marker derives `PaintSlot::EXCLUSIVE` (`crates/primitives/macros/src/view_props.rs:49`,
`dsl/view_prop.rs:70`); `rounded`, `squircle` and `shape` all declare the family
(`crates/primitives/src/props.rs:117`, `primitives/shapes/rounded_rect.rs:28`, `squircle.rs:31`).
`PaintArm` carries the family (`dsl/painted_arms.rs:28`) and `apply_arms` resolves a conflict the
only way paint can: *a later arm wins over the same name or the same exclusive family*
(`painted_arms.rs:72`). Silent, by write order, at runtime.

**Props groups.** `#[props]` (`crates/primitives/macros/src/props_bundle.rs`) is an attribute macro
over a struct of named fields, each `Option<T>` (unstated) or `T`, with per-field
`#[prop(grammar = …)]` and `#[prop(set)]`. It generates the spread/apply path for a component tag. It
has no notion of "at most one of these fields".

**Solver.** `crates/core/riode-core/src/layout/` is a walk over retained nodes split by
responsibility — `allocate_main`, `allocate_cross`, `wrap`, `min_size`, `desired`, `measure`,
`group_measure`, `allocate_absolute`, `transaction`, `report`, with `purity_tests` asserting
idempotence and history-independence (`roadmap/layout.md`).

---

## 4. The exclusivity question: can `wrap` versus `cols` be a type error?

First proposal was:

```rust
enum Mode {
    Wrap(FlowWrap),
    Cols(GridCols),
}

#[derive(Props)]
struct MyProps { /* … */ }
```

with `#[component]` reading those declarations to produce a clear diagnostic, so that the accepted
attribute set is a union: `{ wrap: … } | { cols: … }`.

The instinct is right and the tree already has half of it. What follows is the shape it can take
without inventing a language feature.

### 4.1 There are two exclusivity problems, and only one is between props

**(a) Between props.** `wrap` and the main-axis track prop (`cols` on `<row>`, `rows` on `<col>`)
partition items by two different mechanisms. Which prop names the main axis depends on the tag —
`Direction` already tells layout which is which (`LayoutConfig.direction`) — so the pair is
`(flow_wrap, main-axis tracks)` in every case, but the spelling changes with the tag. A macro check
must therefore key on the tag, which it knows at expansion.

**(b) Inside one prop's grammar.** `cols=3` (count), `cols="repeat(auto, …)"` (count policy),
`cols="independent"` (a mode), `cols="auto"` (a reset sentinel, if it survives), `cols="200 | fill"`
(a list) are five domains in one slot. This is `roadmap/dsl.md`'s "One keyword per kind: no
polymorphic parse" being violated by a *value* grammar rather than by the prop. It is not solved by a
sum type over props.

Both are solved by the same technique, applied at different levels: **make the accepted value a
`enum`, and make the parse total.** For (b) the enum is `GridCols` itself, which already is one — the
new grammar adds variants rather than adding domains to an untyped slot. For (a) the enum is new.

### 4.2 The shape

```rust
// The main axis: either items compete for the space, or tracks do. Not both, ever.
pub enum Partition {
    Items { wrap: FlowWrap },     // <row wrap="auto"> / <row wrap="balanced">
    Tracks(TrackList),            // <row cols="fit | fill(2) | fill">
}

// The second axis: content-sized implicit tracks, independent lanes, or stated tracks.
pub enum CrossTracks {
    Implicit,                     // the default; content-sized, boundaries shared per track
    Lanes { pack: Pack },         // rows="independent" pack="shortest"
    Stated(TrackList),            // rows="64 | fill | 48"
}
```

`LayoutConfig` then carries `partition: Partition`, `cross: CrossTracks`, `justify`, `content`,
`items`, `gap_x`, `gap_y` — and the two fields `flow_wrap` and `cols` disappear into one. Consequences
that matter more than the ergonomics:

- **the impossible state cannot be written in Rust either.** A builder that takes `Partition` cannot
  be handed both. Today `FlowOverrides` can hold `flow_wrap: Some(…)` and `cols: Some(…)`
  simultaneously and `fold` silently produces whichever the reader looks at last.
- **`fold` becomes exhaustive.** Every reader of the partition matches two arms; a new mechanism is a
  new variant and every reader fails to compile until it says what it does. That is the property the
  first proposal asserted ("parsed at compile time") but could not enforce.
- **the inspector reports a fact rather than two field values.** `Axes::report`/`InspectedBox` get an
  answer instead of a possible contradiction.

### 4.3 Making the DSL surface produce that value

The author still writes attributes; the macro lowers the written set into the enum:

```rust
<row wrap="auto">{items}</row>          // Partition::Items { wrap: Auto }
<row cols=3>{items}</row>               // Partition::Tracks(count(3))
<row cols=3 wrap="auto">{items}</row>   // error: two partition mechanisms
```

The check is a set comparison over attribute keys the lowering already holds — the same shape as the
direct-loop refusal in `roadmap/axes.md` ("one comparison of two names the lowering already holds"),
so there is no second table to keep in sync.

Declaring it on a props bundle is the generalization, and it fits the existing field-attribute
grammar that `#[props]` already parses:

```rust
#[props]
struct PartitionProps {
    #[prop(one_of = "partition")]
    wrap: Option<Prop<FlowWrap>>,
    #[prop(one_of = "partition")]
    cols: Option<Prop<TrackList>>,
}
```

where `#[prop(one_of = family)]` means: *at most one field of this family may be `Some`*. The macro
then (1) emits the call-site diagnostic naming both attributes and their spans when two are written,
and (2) generates `enum Partition { Wrap(…), Cols(…) }` plus a `From<PartitionProps>` that is total
**because** the check ran — the union the proposal asks for, named and exhaustive.

Two corrections to the sketch as written:

- `#[derive(Props)]` should be the existing attribute spelling. Today the macro is `#[props]` over a
  struct whose fields are `Option<T>` (`props_bundle.rs`); a derive that also reinterprets the
  struct's fields would be a second way to declare the same thing.
- The generated type is a named enum, not an anonymous union. Rust has no anonymous sum types; the
  union shape `{ wrap: … } | { cols: … }` can only be realized as a named `enum` (checked by the
  macro), as a struct of `Option`s plus an unchecked invariant (today), or as sealed marker traits
  (cost without benefit). The named enum is the one that is both expressible and exhaustive.

The mechanics behind those two corrections — where a set of attributes can become a value, the
`one_of` field rule, the gating consequence (`Prop<Partition>`, not per-field props), and the three
credible designs with their costs — are in **`dsl-union-props.md`** (same folder). That document supersedes
the sketch below and keeps its conclusion.

### 4.4 What the macro can and cannot check

| Written at the call site | Checkable |
| --- | --- |
| `wrap="auto"` and `cols=3`, both literal | yes |
| either one inside a conditional arm (`if @available.w < 640 { cols=2 }`) | yes — the arm is in the same attribute list |
| `{..bundle}` spread, or a bundle assembled in Rust | no — the two fields can both be `Some` at runtime |
| a component's own props record assembled by its body | no |

So the rule cannot be "exclusivity is always a compile error". It is: **the macro refuses what it can
see, and the value type refuses the rest by construction.** A spread that sets both must resolve in
favour of one and say so once — the tree's established answer for a runtime nonsense is a
`warn_once` (`foundation/conversions.rs`) or a `debug_assert`, not silence.

### 4.5 What it buys, what it costs

Buys: the exclusivity is auditable by reading a type; `wrap`-and-`cols` stops being a layout bug that
only a pixel diff reveals; the partition becomes one field in the inspector, the snapshot and the
dirty path; and `roadmap/layout.md`'s idempotence/history-independence probes get a shape that cannot
hold two partitions at once.

Costs, in order of size:

1. `LayoutConfig` is a core type shared with `tree/style.rs`; splitting `flow_wrap`/`cols` into a
   variant changes every construction site and the style's serialization. This is the real cost.
2. `#[props]` gains its first cross-field rule, so the macro grows a second pass (collect families,
   then check) and a diagnostic that has to name spans from two different fields.
3. A conditional arm now has to be *folded into* a variant rather than overriding a field, so
   `if @available.w < 640 { cols=2 }` on a tracked row is `Partition::Tracks(…)` under a gate, which
   is what `flow_overrides::flow_field` does today for a single field — that helper generalizes rather
   than disappears.
4. `fold` is one function today; after the split it becomes one match per axis, and every
   `matches!(size, …)` in `layout/` that reasons about `Size::Fit` versus `Fill` is unaffected but
   every reader of `cols`/`flow_wrap` in `allocate_main`/`wrap` is not.

### 4.6 Migration order

Cheapest first, and each step is independently useful:

1. `GridCols` absorbs the new track grammar as variants (`Count`, `Repeat`, `Tracks(Vec<Track>)`,
   `Auto`, and — only if it survives review — the mode and reset words). Value type only; `cols`
   stays one prop. This alone kills the polymorphic-slot objection.
2. `rows=` lands as a second `Option<Prop<CrossTracks>>` beside `cols`, with `CrossTracks` already an
   enum, so the axis structure is unrepresentable-but-for-two-states from its first commit.
3. The `Partition` split: `flow_wrap` + main-axis tracks become one field. This is the step that
   needs `LayoutConfig`'s construction sites and the style touched, and it is the only step that
   changes a core type's shape.
4. `#[prop(one_of = …)]` and the generated union, which by then have one caller and a settled
   grammar to describe.

Step 4 is last because it is the one whose design depends on how 1–3 actually spell things.

---

## 5. Still open

Each of these is a decision, not a task. Ordered by how much they move.

**O1 — the cross-axis mode's spelling.** `rows="independent"` survived the removal of `"shared"`,
which leaves a slot holding a track list, a mode and (in one proposal) a reset sentinel. Two
spellings for one layout remain:

```rust
<row cols=3 rows="independent" pack="sequential">{items}</row>   // == <row cols=3>
<row cols=3 rows="independent" pack="shortest">{items}</row>     // masonry
```

Options: require `pack="shortest"` with `independent` and drop `sequential` as a mode; or spell
masonry as one word (`cols=3 masonry`); or keep the pair and accept that one combination is a
synonym for the default.

**O2 — how many meanings `auto` carries.** `wrap="auto"`, `cols="auto"`, `repeat(auto, …)`,
`repeat(auto-large, …)`, plus the legacy `auto-fit`/`auto-fill` that `crates/core/grammar/src/grid.rs`
already accepts. Deciding this is the first step of migration 4.6(1).

**O3 — omitted versus explicit `fit`.** Decision 10 needs the two to differ; the tree defaults an
absent `h` to `Size::Fit` and `promote_flex_fit` promotes `Fit` when `grow` is set
(`layout/engine.rs:902`). So either `LayoutConfig`/`GroupLayout` carries `Option<Size>` (and every
`Size::Fit` default becomes "unspecified, stretchable"), or decision 10 is restated as "`stretch`
promotes `fit`, and an author who does not want stretching states a size". These are different
languages for the same pixel and existing `items="stretch"` views change under the first.

**O4 — the asymmetric axis.** `<col rows=3>` gets implicit *content-sized columns*, so a `fill` item
in one has nothing to fill:

```rust
<col rows=3 gap=12>
    <g w="fill" />     // fill of what?
</col>
```

Options: implicit cross tracks are `fit`-only and a `fill` item there is an error; or the container
must state its cross size when an item asks for `fill`.

**O5 — a `fit` track's ceiling.** Decision 5 settles the floor and leaves two `fit` tracks wanting
more than exists:

```rust
<row w=300 cols="fit | fit"><g w=250 /><g w=250 /></row>   // 500 wanted, 300 offered
```

Overflow who, or shrink whose `fit`? Same question for `fold` tracks, which also need an allocation
pass and a stated weight (`fold(2)`?).

**O6 — a span that exceeds the explicit bound in the continuation direction.**

```rust
<col rows=3 gap=12>
    <g /><g /><g />
    <g span=(1, 2) />     // rows 2..3; row 3 does not exist
</col>
```

Shift to the next column, or error? Decision 9 says implicit tracks may be created along the
continuation axis and may not extend the bounded one — this is the case where those two rules meet.

**O7 — `@available`'s declaration and its mediated cycle.** It is not one of the five axes a group tag
declares (`roadmap/axes.md`), and a typed comparison needs a declared accessor. Reading the *offered*
size prevents self-reference but not a two-element loop through a sibling's height. Per `axes.md` that
is a runtime `unstable` incident, not a compile error — worth saying so in the design rather than
discovering it.

**O8 — the single-root rule is not statically checkable.** A component tag's return is opaque
(`impl IntoElement`), so `span=`/`at=` on a component whose body returns a fragment cannot be refused
at the call site. Either the signature marks the shape (`-> impl SingleRoot`, `#[root]`) or the
diagnostic is runtime-only and should be filed as such rather than promised as a compile error.

**O9 — `wrap="balanced"`'s cost function.** Still undefined while still in the vocabulary. It is the
only non-greedy algorithm proposed, it needs every item measured before the first placement, and that
constrains whatever makes `<for cols="repeat(auto, …)">` cheap today (`AutoGrid` builds one row per
chunk at construction from a width signal — `.agents/dsl.md` §grid).

**O10 — the legacy spellings.** `cols="repeat(auto-fit|auto-fill, 180)"` is accepted today by the
value parser *and* by `GridCols::from_str` for theme files, and three tests use it. Either the new
grammar keeps those words with their CSS meanings (then the count policy is spelled in CSS's
vocabulary, not `auto`/`auto-large`) or they are retired deliberately, with the parser, the theme
path and the tests moving in one commit.

**O11 — what a fragment's items are for placement.** Decision 16 makes a fragment transparent, so
`{items}` yields items that can carry `span`/`at`. That has to hold through `<for>`, whose children
are re-merged on a signal — worth pinning, since the whole per-band chunking story depends on where
the boundaries are.

---

## 6. What syntax cannot settle

Named by the review and confirmed here; these are engineering, not vocabulary:

- intrinsic measurement under indefinite constraints (a `fit` track whose items also ask for `fill`);
- how a spanning item's intrinsic contribution distributes among the `fit` tracks it covers;
- overflow policy when the sum of minima exceeds the container — the tree's answer elsewhere is
  never a silent zero (`Size::from` warns once and falls back), so this needs the same treatment;
- runtime validation of placements that only exist when children are dynamic;
- whether the retained-state walk can host skyline packing, spanning and per-line track resolution
  without the snapshot boundary that `roadmap/layout.md` dropped as speculative. Tracks are the first
  feature that wants per-axis state across a pass, so this is the item that decides whether A20's
  dismissal survives.

---

## 7. Where this becomes work

- **`roadmap/layout-dsl.md`** (new) — the vocabulary and the exclusivity type split (§4), split by
  domain from `roadmap/layout.md`, which stays the solver contract and its single item.
- **`roadmap/layout.md`** — gains one question, not a section: whether A20 (layout as a
  snapshot-to-snapshot solver) is re-opened by tracks and packing. The file's existing argument
  ("nothing in this tree wants off-thread layout") is untouched by the vocabulary.
- **`roadmap/documentation.md`** — the page work, queued once the spelling is settled, per the
  process rule that a feature file does not hold its own docs item.
- **`roadmap/status.md`** — the ledger row for the new file, in the same commit.

`dsl-change.md` gets the section when the spelling settles, because that file is regenerated from the
roadmap rather than written first.

---

## 8. Questions for the owner

1. **O3** is the fork that changes existing pixels: `Option<Size>` with "omitted means stretchable",
   or `stretch` promoting `fit` and no absent-versus-explicit distinction? Everything in decision 10
   reads differently under each.
2. **O1 and O2** are one decision in practice — how many words the cross-axis mode and the `auto`
   policy are allowed to spend. Two words (`independent`, `auto`) or three (adding `masonry`,
   `auto-large`)?
3. **4.6(3)**, the `LayoutConfig` split, is the only part of the exclusivity proposal that touches a
   core type shared with the style. Is that paid now, while the layout grammar is being written, or
   after `cols`/`rows` land as two enums and the split has a proven shape?
