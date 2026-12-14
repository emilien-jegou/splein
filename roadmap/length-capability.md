# length-capability.md — one length value, and each property says what it may state

Raised by the owner 2026-12-22 as **critical**, after the `clamp(…)` work exposed that four unrelated
representations of "a length" decide, between them, what an author may write. The goal is not more
units: it is that *every* distance property accepts the same shape, and that a property refuses a unit
because it **cannot honour it**, never because its field happens to be an `f32`.

## The state today, counted

| Representation | Holds | Accepts |
| :--- | :--- | :--- |
| bare `f32` via `Px` (`dsl/prop.rs:228`) | `p`, `m`, `px`, `py`, `min-w`, `max-w`, `min-h`, `max-h` (`group/props.rs:165-172`), plus the one text prop | a number only — the trait is `fn px(self) -> f32`, so no string reaches it |
| `f32` of points from a grammar | `gap`, `box_spacing` (`"10pt 20pt"`), `geometry` (`absolute`/`left`/`top`/…) | a written length states `pt`, `px` is refused, `_` skips a side |
| `Measure` (`Points` \| `Pixels`, `points(dsf)`) | stroke width, path stroke width, dash offset | bare = px, both units |
| `Sizing` / `Track` | `w`/`h`, `cols`/`rows` | keywords, ratios, viewport units, `min`/`max`/`clamp`, and a bare number is points |

Two of the four rows now say the same thing about a written length, because steps 1 and 2 landed. What
is left of the inconsistency is the **storage**: the eight `f32` props cannot take a string at all, and
no distance property can hold a ratio, so `p="10%"` still has nowhere to go even though the grammar
could read it. `min-w` and `gap` disagree about `pt` for one reason only — one is typed `f32` and the
other reads a grammar.

## The target

`Length` — `Measure` grown a ratio axis — stored by every distance property and resolved in exactly one
place, where style becomes geometry. Each property declares a **capability**, and the refusal names it:

```rust
enum Capability { Layout, Paint, Ratio, Viewport }   // what a property can honour
```

```text
gap=12          gap="12pt"      gap="12px"      gap="10%"     // the last two once Ratio is declared
p=(10, 20)      p="10pt 20pt"   p="1px 0"                     // per-side, mixed units
w="clamp(240, fill, 480)"       // unchanged: a size is allocation, not a distance
stroke="1px #fff"               // unchanged: a device pixel, resolved at paint
p="10%"                         // refused only while Ratio is undeclared, and the message says so
```

## The census, counted

Every property whose value is a number, one row each: what it is stored in today, and which of the
three domains it belongs to. The domain is a fact about the property and lives on its vocabulary row
(`props::Extent`), so `dsl-inventory.json` carries it and the probe below keeps this table equal to
it. Sizes, bounds and the two `w`/`h` names are the exception the table names: not rows, because
every tag speaks them.

Three domains, and the fourth answer — *not a measurement* — is the majority, which is why it is
written by omission on the row rather than stated 88 times, which is how many of the table's 138
rows measure nothing:

- **allocation** — a size or a track, a share of the space. A bare number is points and a written one
  needs no unit, which is the exemption `length::allocation` exists for.
- **distance** — arranged. Resolved before geometry, so points, and `px` is refused rather than
  converted.
- **paint** — resolved when the surface paints it, so `px` is a real unit and `pt` is too.

<!-- BEGIN CENSUS -->
| Property | Stored as today | Extent |
| :--- | :--- | :--- |
| `w` | `Sizing` — `foundation::Sizing` | allocation |
| `h` | `Sizing` — `foundation::Sizing` | allocation |
| `min-w` | `f32` bound through the `Px` trait | allocation |
| `max-w` | `f32` bound through the `Px` trait | allocation |
| `min-h` | `f32` bound through the `Px` trait | allocation |
| `max-h` | `f32` bound through the `Px` trait | allocation |
| `cols` | `Track` — the track list | allocation |
| `rows` | `Track` — the track list | allocation |
| `auto-cols` | `Track` — the track list | allocation |
| `auto-rows` | `Track` — the track list | allocation |
| `p` | `Padding`/`Margin` over `Px` (box-spacing grammar) | distance |
| `m` | `Padding`/`Margin` over `Px` (box-spacing grammar) | distance |
| `px` | `f32` of points (scalar length grammar) | distance |
| `py` | `f32` of points (scalar length grammar) | distance |
| `pt` | `f32` of points (scalar length grammar) | distance |
| `pb` | `f32` of points (scalar length grammar) | distance |
| `pl` | `f32` of points (scalar length grammar) | distance |
| `pr` | `f32` of points (scalar length grammar) | distance |
| `mx` | `f32` of points (scalar length grammar) | distance |
| `my` | `f32` of points (scalar length grammar) | distance |
| `mt` | `f32` of points (scalar length grammar) | distance |
| `mb` | `f32` of points (scalar length grammar) | distance |
| `ml` | `f32` of points (scalar length grammar) | distance |
| `mr` | `f32` of points (scalar length grammar) | distance |
| `gap` | `Gap` over `Px` (gap grammar) | distance |
| `gap-x` | `f32` of points (scalar length grammar) | distance |
| `gap-y` | `f32` of points (scalar length grammar) | distance |
| `left` | `Coord` — a placed value, or a handle | distance |
| `right` | `Coord` — a placed value, or a handle | distance |
| `top` | `Coord` — a placed value, or a handle | distance |
| `bottom` | `Coord` — a placed value, or a handle | distance |
| `center-x` | `Coord` — a placed value, or a handle | distance |
| `center-y` | `Coord` — a placed value, or a handle | distance |
| `x` | `f32` of points (scalar length grammar) | distance |
| `y` | `f32` of points (scalar length grammar) | distance |
| `scroll-offset-x` | `f32` of points (scalar length grammar) | distance |
| `scroll-offset-y` | `f32` of points (scalar length grammar) | distance |
| `overscroll` | `f32` of points (scalar length grammar) | distance |
| `rounded` | `f32` of points (scalar length grammar) | distance |
| `squircle` | `f32` of points (scalar length grammar) | distance |
| `shape` | `f32` radius inside the shape grammar (laid out) | distance |
| `shadow` | `f32` offsets and blur (laid out) | distance |
| `text-glyph-shadow` | `f32` offsets and blur (laid out) | distance |
| `glyph-shadow` | `f32` offsets and blur (laid out) | distance |
| `transform` | points inside a translate (laid out) | distance |
| `text-fs` | `f32` of points (scalar length grammar) | distance |
| `text-ls` | `LetterSpacing` — points, or `em` | distance |
| `text-lh` | `LineHeight` — a multiplier, or points | distance |
| `stroke` | `Measure` — keeps `pt` or `px` | paint |
| `stroke-t` | `Measure` — keeps `pt` or `px` | paint |
| `stroke-r` | `Measure` — keeps `pt` or `px` | paint |
| `stroke-b` | `Measure` — keeps `pt` or `px` | paint |
| `stroke-l` | `Measure` — keeps `pt` or `px` | paint |
| `stroke-x` | `Measure` — keeps `pt` or `px` | paint |
| `stroke-y` | `Measure` — keeps `pt` or `px` | paint |
| `outline` | `Measure` — keeps `pt` or `px` | paint |
<!-- END CENSUS -->

56 rows. What it says about the step that is left: **25 of the 38 distances are a number at the
root** — 22 a plain `f32` of points (the twelve axis/side offsets, `gap-x`/`gap-y`, `x`/`y`,
`scroll-offset-x`/`-y`, `overscroll`, `rounded`, `squircle`, `fs`) and three `Px`-backed (`p`, `m`,
`gap`). The other 13 are grammars that already read a length — the six placement coordinates,
`shape`, the three shadow spellings, `transform`, `ls`, `lh` — and they inherit whatever the storage
becomes. Two corrections this pass made to the plan: **`shadow` is a distance**, not paint, because
its offsets and blur read `length::laid_out` and so refuse `px`; and **`outline` is paint**, like the
seven `stroke` spellings. Both are now facts on the rows rather than guesses in prose.

The gate that keeps the table honest is `props/length_census_tests.rs`: it reads this file with
`include_str!`, takes the fenced table, and asserts it is the same census as the rows, name for name
and domain for domain. It closes when the table moves to `documentation/40PropReference` and the
storage migration makes `Extent` the door rather than a record.

`drag`'s `snap=0,110,220` is the one number list that states no unit and is not in the table above,
because it is a *spec* rather than a length: the offsets are points, and the vocabulary that decides
that is the drag grammar's, not a length's. `aspect-ratio`, `tab-index`, `z` and `opacity` are
numbers too, and none of them is a length; the squircle exponent inside `shape` is a ratio, and takes
no unit at all.

## Items

- [ ] 🧱 **`Length` as the one value** — `Measure` grows `Percent` (and `Viewport` if the census shows a
  property that can honour one), keeps `points(dsf)`, and becomes the type every distance property
  stores.
  - Why: this is the mechanism. While a property's field is `f32`, no amount of grammar work makes
    `gap="10%"` expressible.
  - Where: `crates/core/grammar/src/length.rs` (`Measure`), `foundation/*` for storage,
    `layout/` for the resolve.
  - Gate: `gap=12`, `gap="12pt"` and `gap="12px"` differ by exactly the scale factor and nothing else,
    which is a probe with a 2.0 dsf and three boxes.
- [ ] 🧱 **`Capability` per property, and the refusal names it** — a property states the units and ratios
  it can honour; the grammar asks that property instead of choosing a door.
  - Why: today `Bare::Layout` versus `Bare::Paint` is chosen inside each grammar, so two properties that
    should agree can disagree silently. A capability is a fact about the property, declared once.
  - Where: `crates/primitives/vocabulary/src/props/` (the row gains the capability),
    `crates/core/grammar/src/length.rs` (the refusal reads it).
  - Gate: `w="12px"` and `p="12px"` both refuse, `stroke="12pt"` accepts, and each message names the
    property and what it may state.
- [ ] 🧱 **`Px` retires into the capability** — the eight `f32` props take the capability type; an `f32`
  stays accepted as an impl rather than as the signature.
  - Why: `min-w` and `gap` currently disagree about `pt` because one is typed `f32` and the other reads a
    grammar. That is the whole of the inconsistency an author meets.
  - Where: `crates/core/riode-core/src/dsl/prop.rs` (`Px`), `crates/primitives/src/group/props.rs`.
  - Gate: `min-w="120pt"`, `p="10pt"`, `gap="12"` all compile and agree with their numeric spelling.
- [ ] 🧱 **One page, one unit table** — the split (strokes in device pixels, everything else in points)
  stated once where an author meets it, with the capability column beside it.
  - Why: `05FillStrokeRadius` and `40PropReference` each state half of it today.
  - Where: `05FillStrokeRadius.mdx`, `40PropReference.mdx`; queued rather than carried here — see
    `documentation.md`.
  - Gate: the page's table matches the vocabulary rows, and `doc-snippets.py --check` is current.

## Decided, so it is not re-argued

- **A size keeps `Sizing`.** `w`/`h` feed allocation, so their vocabulary stays the keyword/ratio set;
  `clamp`/`min`/`max` are words in the string (2026-12-22).
- **No `calc()`.** A composed length is a Rust expression on a computed value; that stays the answer.
- **A percentage padding resolves against the parent's inline size**, matching CSS, if `Ratio` is
  declared for spacing at all — a decision for the third item, not a detail of it.

## The order it lands in

Four steps, each one green commit, because a door change and its sweep are the same commit or the
tree is red between them:

1. ~~**The door refuses a bare token in a string.**~~ **Landed.** `Measure::parse` reads three doors —
   `Bare::Stated` (a distance: a written length names its unit), `Bare::Points` (a size, which is
   allocation, and `Track` with it) and `Bare::Pixels` (a painted length) — and the refusal is
   `MeasureError::NoUnit`, whose sentence names both spellings. The sweep went with it: every
   `p=`/`m=`/`px`…/`gap`/`fs`/`overscroll`/`shadow`/`glyph-shadow`/`shape`/`transform` literal in
   `crates/`, `examples/` and `documentation/`, plus the run-time twins (`Gap::from`,
   `Padding::from`, `Shadow::from_str`, `Shape::parse`, `Transform::from_str`) and the call-site
   macros (`shadow!`, `shape!`, `transform!`, `glyph_shadow!`). The paint door was skipped on
   purpose: a painted bare number is a device pixel.
2. ~~**The `_` token and the tuple spelling.**~~ **Landed, together.** A side is an `Option` in
   `box_spacing::Spec`, `_` is the token that leaves it `None`, and `Padding`/`Margin` gained one
   constructor — `of(BoxForm, [Option<f32>; 4])` — so the string and the tuple lower through the same
   door and the *form* carries the rank. The tuple is `p`/`m`/`gap` (the `TUPLE` flag in the
   vocabulary table), read by `value_parser/box_tuple.rs` because `_` is a word rather than
   `Expr::Infer`; a value that is not a tuple passes through untouched. `gap` refuses `_` by name,
   pointing at `p`. Proved by `spacing_tuple_probe.rs` (5 tests).
3. **`Length` stored by the distance props, `Px` retired.** Its size is the census's count.
4. **The one unit table on the pages**, and the census as the closing gate that every distance
   property has a recorded representation.

Step 1 grew a rule the item did not name, because the sweep is where it showed up: a **size and a
track are the one exemption**, and they are exempt together — `w="240"` and `cols="220 | fill"` are
allocation, not distance, so a written number there needs no unit. They are also the two grammars that
cannot honour a device unit at all, so the number is unambiguous; two doors that are the same idea
must not disagree, and one exemption with one name (`length::allocation`) is what keeps them one.
