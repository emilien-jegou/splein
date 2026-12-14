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
w="clamp(240pt, fill, 480pt)"   // a size, written: its bounds state their unit too
stroke="1px #fff"               // unchanged: a device pixel, resolved at paint
p="10%"                         // refused only while Ratio is undeclared, and the message says so
```

## The census, counted

Every property whose value is a number, one row each: what it is stored in today, and which of the
three domains it belongs to. The domain is a fact about the property and lives on its vocabulary row
(`props::Extent`), so `dsl-inventory.json` carries it and the probe below keeps this table equal to
it. `w` and `h` are the one exception the table names: not rows, because every tag speaks them. The
four refinements are rows, which is what makes `min-w="120pt"` reachable at all.

Three domains, and the fourth answer — *not a measurement* — is the majority, which is why it is
written by omission on the row rather than stated 88 times, which is how many of the table's 138
rows measure nothing:

- **allocation** — a size or a track, a share of the space rather than a distance. Arranged like a
  distance, so its written unit is `pt` too; the domain is a fact for a reader, never a licence for a
  number to arrive without a unit.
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
| `text-lh` | `LineHeight` — a percentage, or points | distance |
| `stroke` | `Measure` — keeps `pt` or `px` | paint |
| `stroke-t` | `Measure` — keeps `pt` or `px` | paint |
| `stroke-r` | `Measure` — keeps `pt` or `px` | paint |
| `stroke-b` | `Measure` — keeps `pt` or `px` | paint |
| `stroke-l` | `Measure` — keeps `pt` or `px` | paint |
| `stroke-x` | `Measure` — keeps `pt` or `px` | paint |
| `stroke-y` | `Measure` — keeps `pt` or `px` | paint |
| `outline` | `Measure` — keeps `pt` or `px` | paint |
<!-- END CENSUS -->

56 rows: 54 vocabulary rows and the two size names. What it says about the step that is left: **25 of the 38 distances are a number at the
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

- [ ] 🧱 **`Length` as the one value, and the ratio axis with it** — `Measure` grows `Percent`, keeps
  `points(dsf)`, gains the resolve that a ratio needs, and becomes the type every distance property
  stores. **This is the wide step and it may not be split**: while `Padding` holds a `Px` per side,
  no amount of grammar work makes `gap="10%"` expressible.
  - Why: this is the mechanism, and it is not a substitution. `Padding::horizontal()` is an `f32`
    today and the layout arithmetic adds it to a size, so a ratio means the resolved inset is a *sum*
    of a percentage and a point, computed where style becomes geometry — which changes the signature
    every one of the **76** resolution call sites uses (`.horizontal()`, `.vertical()`, `.to_array()`,
    `.along()`; `layout/group_measure.rs`, `layout/min_size.rs`, `layout/measure.rs`,
    `foundation/arranger.rs`, `text/leaf.rs`, `baseline.rs`).
  - Where: `crates/core/grammar/src/length.rs` (`Measure`), `foundation/spacing.rs` and `units.rs` for
    storage, `layout/` for the one resolve.
  - The reference, decided with the item: **a percentage resolves against the containing block's
    inline size**, as CSS resolves `padding: 10%`, and an *indefinite* reference resolves to zero
    rather than to a guess. The engine already hands the parent's content width down as
    `constraints.max_width` (`group_measure.rs` subtracts a parent's own padding before measuring a
    child), so the reference is the constraint the box was measured in and no new plumbing is needed.
  - Gate: `gap=12` and `gap="12pt"` are one gap at any `dsf` (a 2.0-scale probe with two boxes), a
    `p="10%"` inset is `0.1 ×` the containing block's width on three widths, an indefinite parent
    gives zero, and `gap="12px"` keeps refusing because a gap is arranged. The refusal already names
    the property and what it may state — `invalid value for \`gap\`: …` — and a negative inset stays
    refused at the door that consumes the length, because a ratio is not a licence for one.
- [ ] 🧱 **One page, one unit table** — the split (strokes in device pixels, everything else in points)
  stated once where an author meets it, with the capability column beside it.
  - Why: `05FillStrokeRadius` and `40PropReference` each state half of it today.
  - Where: `05FillStrokeRadius.mdx`, `40PropReference.mdx`; queued rather than carried here — see
    `documentation.md`.
  - Gate: the page's table matches the vocabulary rows, and `doc-snippets.py --check` is current.

## Decided, so it is not re-argued

- **The capability is the door for a scalar length.** `parse_length` asks `props::Extent` rather than
  hardcoding `Bare::Stated`, and it refuses a length grammar declared on a row that says it measures
  nothing. One rule for `x="12"`, `min-w="12"` and `w="240"`: all three name their unit. The grammars
  that carry
  a sentence of their own (`box_spacing`, `gap`, `shadow`, `shape`) still pass their `what` name
  instead of asking, and that is not the same drift: every property they serve is a distance, so there
  is no answer to disagree about, and a block grammar's `what` is the type's own vocabulary (`a
  padding`) rather than a fact about one attribute.
- **The four refinements are rows.** `min-w`/`max-w`/`min-h`/`max-h` had a setter and no vocabulary
  row, so no grammar could reach them and `min-w="120pt"` was a type error while `gap="12pt"` was
  fine. They are `BUILTIN | LITERAL | Allocation` rows now, `length_props!` in
  `group/syntax/values.rs` gives them the one length door, and `length_bounds_probe.rs` holds that
  the string and the number are one bound. `Px` stays as the *expression* door and that is not a
  leftover: a computed number is always points — a device pixel is a spelling, never a value — so an
  `impl Px` signature is the honest one for a value that did not come from a string.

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
3. **The census.** **Landed** — the table above, `props::Extent` on the row, and the probe that keeps
   the two equal. It sized step 4 and corrected two facts on the way (`shadow` is arranged,
   `outline` is painted).
4. ~~**The vocabulary knows every bound.**~~ **Landed with the census.** `min-w`/`max-w`/`min-h`/`max-h`
   are rows, so a written length reaches them; the census shrank from six non-rows to two, and
   `length_bounds_probe.rs` holds the spelling.
5. **`Length` stored by the distance props, and the ratio axis with it.** The wide step, unsplittable,
   sized by the 25-of-38 count and the 76 resolution sites.
6. **The one unit table on the pages**, and the census table moving there as the closing gate.

Step 1 also grew a rule the item did not name, and then grew it wrong: an **exemption** for a size and
a track, on the argument that an allocation is not a distance, so `w="240"` and `cols="220 | fill"`
needed no unit. The owner rejected it, and the rejection is the better rule — **there is no exemption
anywhere**: a length written in a string names its unit, whether it is a padding, a size, a track, a
`clamp` bound, a line height or a letter spacing. What followed from removing it:

- `Bare` lost `Points`; `length::allocation` and `Extent::plain_bare` went with it, and the two doors
  left are the only two kinds of property there are — arranged (`pt`) and painted (`px`).
- `sizing` and `track` read the arranged door, and pass both of its refusals through unchanged, so
  `w="240"` says "states no unit" rather than "is not a size".
- a **percentage** reads its digits directly. `50` in `50%` is not a length: the unit *is* the ratio,
  which is why it was the one place a bare number belonged in the track grammar.
- `lh` lost its multiplier form (`1.5`); a multiplier is spelled `150%`. `ls` lost its bare form: it is
  `1.5pt` or `0.05em`, and `em` is the one suffix that is a fraction of the type size rather than a
  unit of the layout's.
- the sweep re-typed 38 files' worth of attribute strings — sizes, tracks, `clamp`/`min`/`max` bounds,
  `repeat` sequences, and the `lh`/`ls` spellings — across `crates/`, `examples/` and the site.
