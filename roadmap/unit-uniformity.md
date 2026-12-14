# unit-uniformity.md — one length, four units, and each property says what a share is of

Raised by the owner 2026-12-23, after `p="10%"` landed: *"Wait you understand that it should accept
px/pt/%? sizing value should be generally uniform nomenclature. Can I do `pl="12px"`, `pl="12pt"`? this
is confusing to me, it looks like you are taking shortcuts."*

The answer, measured rather than remembered, is that the model is uniform in **naming** and not in
**acceptance**: `px` is a device pixel everywhere and refused wherever the value is laid out (one rule,
no exceptions), but **`%` is granted property by property**, by whichever grammar the property happens
to use. `p="10%"` compiles and `pl="10%"` does not; `w="min(50%, 600pt)"` compiles and
`max-w="50%"` does not; `w="clamp(240pt, fill, 50%)"` is refused while `w="min(50%, 600pt)"` is
accepted — inside one grammar.

## The matrix, measured

One prop per compile, `cargo check`, on the tag the prop belongs to. `.` = accepted, `no` = a compile
error. The two columns are the two in doubt; the unquoted short form and `"8pt"` are accepted
everywhere in the table, and are held by the probes already.

| Family | Props | `"12px"` | `"12%"` |
| :--- | :--- | :--- | :--- |
| position | `x`, `y`, `scroll-offset-x`, `-y` | no | no |
| radius | `rounded`, `squircle` | no | no |
| padding / margin sides | `px`, `py`, `pt`, `pr`, `pb`, `pl`, `mx`, `my`, `mt`, `mr`, `mb`, `ml` | no | **no** |
| padding / margin box | `p`, `m` | no | . |
| size | `w`, `h` | no | . |
| bounds | `min-w`, `max-w`, `min-h`, `max-h` | no | **no** |
| gap | `gap`, `gap-x`, `gap-y` | no | no |
| tracks | `cols`, `rows`, `auto-cols`, `auto-rows` | no | . |
| text | `fs` | no | no |
| text | `ls` | no | no |
| text | `lh` | no | . |
| paint | `stroke`, `stroke-t`…, `outline` | **.** | — |
| paint | `shadow`, `shape` | . | — |
| placement | `left`, `right`, `top`, `bottom`, `center-x`, `center-y` | *not a written length at all* | *ditto* |

Three findings, each one a real gap:

1. **A side is not the box.** `p="10%"` is a share; `pl="10%"` is a refusal, from the same field,
   through a different door (`length_props!` keeps a bare `f32`). My own feature, my own shortcut.
2. **A bound is not a size.** `w="min(50%, 600pt)"` and `w="50%"` are legal and `max-w="50%"` is not,
   so the one spelling the prop reference recommends (`w="clamp(…)"`) cannot express the share it
   invites. `clamp` refuses a `%` and `min`/`max` accept one — the same grammar disagreeing with
   itself.
3. **A placement is not a length.** `left="12pt"` is a type error: `left`/`top`/`center-x` take a Rust
   `Coord` (a number or a handle) and have no written form to state a unit in, so the unit rule has a
   hole exactly where a coordinate lives.

`gap` is the honest exception: a gap is the space between children, so the only box a share could be
taken of is the container's own, and CSS does not define a percentage `gap` either. That is a decision
this file asks for rather than assumes.

## The target

One length type, four answers, and a property says which of them it honours — the vocabulary already
has the column (`props::Extent`), so what is missing is the second column: **what a share is of**.

```text
pt   a layout unit — arranged, and identical on every display
px   a device unit — painted, resolved against the surface's scale
%    a share of one named reference (below), resolved once at layout
keywords  fill / fit / fold on a size, em on a letter spacing, vw… on a size or a track
```

| Family | A `%` is a share of | Note |
| :--- | :--- | :--- |
| padding, margin (`p`, `pl`, …) | the containing block's inline size | landed for `p`/`m`; the twelve sides and axes are the item |
| size (`w`, `h`) | the containing block's size on that axis | landed |
| bounds (`min-w`, …) | the same reference the size uses | missing, and the reason `clamp` disagrees with `min` |
| tracks (`cols`, `rows`) | the axis extent the tracks divide | landed |
| position (`x`, `y`) | the parent's size on that axis | missing; what `left`/`top` would need a written form for |
| gap | *undecided*: the container's own share of the axis, or refused by name | the item asks the owner |
| radius, type size, letter spacing | nothing — there is no box to take a share of | stays refused, and the message must say *that*, not "not a length" |

`px` is the one uniform thing, and the goal is to keep it that way: **refused wherever the value is
arranged, accepted wherever it is painted**, with the refusal naming `pt`. Whether a padding may state
a device pixel is the owner's decision and the one item that changes the type — see below.

## Items

- [ ] 🧱 **The twelve spacing sides and axes take a share.** `pl="10%"`, `mx="10%"`, `mt="1em"`-style
  uniformity with `p`: the same `Inset` the box form already lowers, so a side and a box cannot
  disagree. Why: today `p="10%"` compiles and `pl="10%"` refuses, which is the shortcut that raised
  this file. Where: `group/syntax/spacing.rs` (`length_props!` → the box-spacing side door),
  `foundation::Padding`'s side setters, the vocabulary rows. Gate: `p="10%"` and
  `p="10% 10% 10% 10%"` are one box, `pl="10%"` equals the left of that, and `pl=12` is still points.
- [ ] 🧱 **A bound takes what a size takes.** `min-w="50%"`, `max-w="clamp(160pt, 50%, 400pt)"`, and
  `w="clamp(240pt, fill, 50%)"` accepted — the bound inside `clamp` already is. Why: the reference is
  the same number, so a parser cannot be right about one spelling and wrong about the other. Where:
  `sizing.rs` and `track.rs` (the `min`/`max`/`clamp` bound door), the four bound props, `Flex`'s
  floor and ceiling. Gate: `max-w="50%"` is 50% of the parent on three widths, `clamp`'s floor and
  ceiling accept every spelling its middle does, and a `px` is still refused.
- [ ] **A placement states its unit, or says it cannot.** `left="12pt"` and `x="50%"` should have a
  written form like every other length, or the docs and the refusal must say that a coordinate is
  Rust-only. Why: the unit rule currently has a hole where a coordinate lives, and a hole is how the
  next property gets a private spelling.
- [ ] **A refusal says which of the four it is refusing.** `"12%"` on `rounded` currently answers "the
  units are `pt` and `px`", which is the wrong sentence: the property takes no share because a radius
  has no box to take it of. Three sentences, one per answer, and the message names the property.
- [PENDING] **May a padding state a device pixel?** `pl="12px"`. Today: no, on every arranged
  property, because a box that grew with the display is a layout authored against one machine. The
  alternative is to accept it and resolve at the style→geometry boundary, which makes `px` legal
  everywhere and makes every prop's size a function of the monitor. The owner's call; it decides
  whether `Inset` gains a third variant.
- [PENDING] **What is a gap a share of?** `gap="5%"` — the container's own content size on the axis
  the gap runs along, or refused by name as CSS does.

## Decided, so it is not re-argued

- **`px` is not a length that happens to be small.** It is one pixel of the surface, resolved late,
  and its meaning depends on the display. That is why it is refused where the value is arranged: not
  because the field is an `f32`, but because a padding of "three pixels" is a different layout at
  every scale. The refusal names `pt` and the place `px` does belong — a stroke's width.
- **The unquoted spelling is the short form.** `p=16` is points, `stroke=1` is a device pixel, and
  neither is a licence to write `"16"`.
- **A share is a different kind of answer, not an unresolved distance** — `Inset` carries it, and
  `resolve(against)` is the one place it becomes a number (`length-capability.md` landed that).
