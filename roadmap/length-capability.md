# length-capability.md — one length value, and each property says what it may state

Raised by the owner 2026-12-22 as **critical**, after the `clamp(…)` work exposed that four unrelated
representations of "a length" decide, between them, what an author may write. The goal is not more
units: it is that *every* distance property accepts the same shape, and that a property refuses a unit
because it **cannot honour it**, never because its field happens to be an `f32`.

## The state today, counted

| Representation | Holds | Accepts |
| :--- | :--- | :--- |
| bare `f32` via `Px` (`dsl/prop.rs:228`) | `p`, `m`, `px`, `py`, `min-w`, `max-w`, `min-h`, `max-h` (`group/props.rs:165-172`), plus the one text prop | a number only — the trait is `fn px(self) -> f32`, so no string reaches it |
| `f32` of points from a grammar | `gap`, `box_spacing` (`"10 20"`), `geometry` (`absolute`/`left`/`top`/…) | bare = pt, `pt` same, `px` refused |
| `Measure` (`Layout` \| `Pixels`, `points(dsf)`) | stroke width, path stroke width, dash offset | bare = px, both units |
| `Sizing` / `Track` | `w`/`h`, `cols`/`rows` | keywords, ratios, viewport units, `min`/`max`/`clamp` |

So `gap="12px"` and `p="10px"` are refused for the same accidental reason, and `p="10%"` has nowhere
to go even if the grammar read it.

## The target

`Length` — `Measure` grown a ratio axis — stored by every distance property and resolved in exactly one
place, where style becomes geometry. Each property declares a **capability**, and the refusal names it:

```rust
enum Capability { Layout, Paint, Ratio, Viewport }   // what a property can honour
```

```text
gap="12"        gap="12pt"      gap="12px"      gap="10%"     // when Ratio is declared
p="10 20"       p="10pt 20"     p="1px 0"                     // per-side, mixed units
w="clamp(240, fill, 480)"       // unchanged: a size is allocation, not a distance
stroke="1px #fff"               // unchanged: a device pixel, resolved at paint
p="10%"                         // refused only while Ratio is undeclared, and the message says so
```

## Items

- [ ] 📊 **Census of every numeric length prop** — enumerate each prop whose value is a distance across
  the group, leaf, text, scroll and drag records, with its current representation and its door.
  - Why: the migration is sized by this count and nothing else. The first pass found 12 `f32` props in
    the group record alone and one in text; that is a sample, not the census.
  - Where: `crates/primitives/src/group/props.rs`, `text/props.rs`, `src/primitives/*/props.rs`, and the
    leaf records; the vocabulary's property table is the place the result should be readable from.
  - Gate: a table in this file, one row per prop, and a probe walking the vocabulary table asserting
    every property with a distance category has a representation recorded.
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
- [ ] 🧱 **A unit is required in a string, and only in a string** — *the owner decided 2026-12-22: this
  is the rule, so the two options below collapse to the first.* — an unquoted number is the
  property's own unit (`gap=12`, `w=240`, `stroke=1`); a quoted token must say which unit it means
  (`"12pt"`, `"12px"`, and `"10%"` once `Ratio` is declared).
  - Why: today `Measure::parse` takes a bare token and reads it as the property's `Bare`, so `"240"`,
    `"8 16"` and `"10 20"` are all legal *inside strings* — three spellings of one number, and the one
    place a reader cannot tell whether `"8"` is points or pixels without knowing the property. Enforcing
    the unit at the string door makes the quoted form self-describing and leaves the unquoted literal as
    the short form.
  - **The migration is counted.** A sweep for `attr="<digit>…"` over `crates/`, `documentation/src/`
    and `examples/` finds **roughly 220 sites**, and they are not one shape: a single value
    (`p="12"`), a list (`p="10 20 30"`, `gap="8 16"`, `cols="220 | fill | 120"`), a bound inside a word
    (`min(100%, 600)`, `clamp(180, fill, 320)`), and a paint length (`stroke="1 #fff"` — which *does*
    stay unitless, because a painted bare number is a device pixel and the two doors differ). Landing
    the rule is therefore one change at the door plus a scripted pass over those sites, with the test
    targets as the gate — not a hand edit.
  - The order matters: the door first (so nothing new is written the old way), then the sweep, then the
    pages. A door change with the sweep half-done is a red tree.
  - Where: `crates/core/grammar/src/length.rs` (`Bare`, `Measure::parse`), and then nothing else — every
    grammar already reads through that door, which is why the rule belongs there and not in each parser.
  - Gate: `gap="12"` and `w="240"` refuse with a message naming the two spellings (`12`, `"12pt"`);
    `gap=12`, `gap="12pt"` and `p="10pt 20pt"` compile.
- [ ] 🧱 **The tuple spelling and the `_` skip, for spacing** — the owner asked for these on
  2026-12-22, for `p`, `m` and `gap` alike:

  ```text
  gap=8                          // both axes (today)
  gap=(8, 16)                    // vertical, horizontal
  gap=(8, 16, 24, 36)            // left, top, right, bottom
  gap=(8, 16, _, 36)             // the `_` states "leave this side alone"
  gap="8pt 16pt _ 36pt"          // the same in a string, unit per token

  p=8          p=(8, 16)          p=(8, 16, 24, 36)      p=(8, 16, _, 36)
  m=8          m=(8, 16)          m=(8, 16, 24, 36)      m=(8, 16, _, 36)
  ```

  - Why: `p="10 20 30 40"` already means LTRB in a string, but the *unquoted* spelling is one number
    only, so the same idea has two shapes and one of them cannot skip a side. `_` is what makes a
    four-value form usable at all — an author who wants three sides should not have to restate the
    fourth — and the DSL already reads `_` as "unstated" in the one other place it appears
    (`at=(0, _)`, `span=(2, _)` in placement).
  All three properties take every form: `p` and `m` because four sides is what they are, and `gap`
  because the pair it already has is the two-value case of the same idea.

  - **One question blocks `gap`, and it is not a detail.** `p` and `m` have four sides; a gap has
    two — the distance between rows and between columns. So `gap=(8, 16, 24, 36)` has no meaning
    unless a gap is redefined as four insets, which is a different model (CSS `gap` is two values, and
    the four-side spelling there is `padding`). Either `gap` takes only the two-value tuple and refuses
    four with a message saying why, or gap becomes four-sided — decide before the parser is touched.
  - Where: `crates/primitives/macros/src/value_parser/` (`expand.rs` `Grammar`, the box-spacing and gap
    parsers), `crates/core/grammar/src/{box_spacing,gap}.rs` (the `_` token), and the `Padding`/`Margin`
    types for a per-side "unstated" — the placement pair grammar is the precedent for reading `_`.
  - Gate: the five spellings above compile; `gap=(8, 16, _, 36)` leaves the right gap at its
    inherited value rather than zero; `_` outside a list is refused by name; and a tuple and the
    equivalent string produce the same four values.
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

Six steps, each one green commit, because a door change and its sweep are the same commit or the tree
is red between them:

1. **The door refuses a bare token in a string.** `Measure::parse` with the layout/paint `Bare` no
   longer reads `"12"`; the refusal names both spellings (`12` and `"12pt"`). The compile errors are
   the checklist for step 2 — do not fix them by hand.
2. **The sweep, per shape.** Single value, then a list, then a bound inside `min`/`clamp`, then the
   pages; the paint door is skipped on purpose, because a painted bare number is a device pixel and
   stays legal. Tests are the gate for each shape, not the sweep's own output.
3. **The `_` token** in `box_spacing` and `gap`, plus the per-side "unstated" on `Padding`/`Margin`.
4. **The tuple attribute shape** in `value_parser`, reusing the placement pair grammar's `_` handling,
   for `p`, `m` and `gap` — with `gap`'s four-value behaviour decided first (see the item).
5. **`Length` stored by the distance props, `Px` retired.** Its size is the census's count.
6. **The one unit table on the pages**, and the census as the closing gate that every distance
   property has a recorded representation.

Steps 1 and 2 are one turn's work and must not be split. Steps 3 and 4 are the same door and land
together. 5 is the only wide one, and 6 is documentation.
