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
| position | `x`, `y`, `scroll-offset-x`, `-y` | **.** | no |
| radius | `rounded`, `squircle` | **.** | no (nothing to share of) |
| padding / margin sides | `px`, `py`, `pt`, `pr`, `pb`, `pl`, `mx`, `my`, `mt`, `mr`, `mb`, `ml` | **.** | **.** |
| padding / margin box | `p`, `m` | **.** | . |
| size | `w`, `h` | no | . |
| bounds | `min-w`, `max-w`, `min-h`, `max-h` | no | **no** |
| gap | `gap`, `gap-x`, `gap-y` | **.** | **no** (asked) |
| tracks | `cols`, `rows`, `auto-cols`, `auto-rows` | no | . |
| text | `fs` | **.** | no (nothing to share of) |
| text | `ls` | **.** (and `em`) | no (nothing to share of) |
| text | `lh` | no | . |
| paint | `stroke`, `stroke-t`…, `outline` | **.** | — |
| paint | `shadow`, `shape` | . | — |
| placement | `left`, `right`, `top`, `bottom`, `center-x`, `center-y` | *not a written length at all* | *ditto* |

Three findings, each one a real gap:

1. ~~**A side is not the box.**~~ **Closed 2026-12-23.** A side and the box form now lower the same
   `Inset`: `pl="10%"`, `px="2px"`, `mt=12` are one field. The shortcut was `length_props!` keeping a
   bare `f32` on the twelve sides while `p` wore the grammar — the rank merge was already there, so
   the fix was the door, not the model.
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

The type now exists: `foundation::Length` (points or device pixels, resolved once against the ambient
scale), and `Inset` and `Gap` both hold it. A property joins the rule by taking `Length` at its setter
and the `length_value` literal door at its grammar, which is what `gap_x`/`gap_y` now do. What is
missing is not a design, it is the same swap on nine more families.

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

`px` used to be the one uniform refusal; the owner made it uniform the other way. **`px` is accepted
wherever a length is written**, and it is resolved once, at style→geometry, against the ambient scale
(`1px = 1/scale pt`) — the same read `Measure::points(dsf)` and paint already do, so a device pixel
travels unresolved to the one place that knows the display. `Inset` carries it as a third variant, so
no spacing is a float that quietly lost its unit.

The remaining work is the *other* families still holding a bare `f32` or a `Sizing` without a `Pixel`
arm — each one is the same door swap the twelve sides just had.

## Items

- [x] **The twelve spacing sides and axes take a share and a device pixel.** Landed 2026-12-23:
  `box_side_props!` replaces `length_props!` on the twelve names, the setters take `IntoProp<Inset>`,
  and `Inset` gained `Pixel`. Gate met — `spacing_share_probe` has 7 probes including
  `a_side_takes_the_share_the_box_takes` and `a_device_pixel_follows_the_surface` (8px is 8pt at 1x,
  4pt at 2x).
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
- [x] **May a padding state a device pixel?** Decided by the owner 2026-12-23: **accepted
  everywhere.** `pl="12px"` is legal, and `Inset::Pixel` rides unresolved to layout, where
  `foundation::scale_factor()` turns it into points. The engine publishes that scale, republishes it
  when the surface moves to another monitor, and invalidates the caches that read it.

- [x] **A gap takes the two units, and the parts take them too.** Landed 2026-12-23: `Gap` holds a
  `Length` per axis instead of a `Px`, so a device pixel reaches layout unresolved and the physical
  axes (`gap_x`/`gap_y`) stopped being the bare-`f32` twins of `gap`. A share is refused **by name**
  (`"a gap takes `pt` or `px`, not a share: … the box a share would be of is the container's own"`),
  which is the sentence this file asked for in place of "not a length". Gate met: `spacing_share_probe`
  has `a_gap_axis_takes_a_device_pixel_and_follows_the_surface` (8px is 18 below a ten-point sibling at
  1x, 14 at 2x) and `the_physical_axis_agrees_with_the_pair`.

- [x] **A type size and a tracking take the two units.** Landed 2026-12-23: `fs` is a `Length` in the
  prop and in the leaf, and `LetterSpacing::Absolute` holds one too, so `"1px"` of tracking and
  `"13px"` of type are resolved where the run is *shaped* — the one place that knows the surface.
  Gate met: `crates/primitives/tests/device_length_probe.rs` shapes the same run twice and proves
  `13px` measures as `13pt` at @1x and as `6.5pt` at @2x.
  - It costs no spelling, and the first attempt wrongly said it did. `IntoProp<Length>` cannot take a
    closure — the blanket `impl<T, F: Fn() -> T> IntoProp<T> for F` keys the prop type to the
    closure's *output*, so `move || x * 0.6` becomes a `Prop<f32>`, and a second blanket over the same
    `F` would overlap it. `IntoLength` asks a different question — *what distance is this?* — so one
    blanket answers for every callable whose output converts, `f32` and `Length` alike, and
    `Signal<f32>`/`Computed<f32>` ride it because both are callable. `length_closure_probe` is the
    gate.

- [x] **A corner radius takes the two units.** Landed 2026-12-23: `RoundedRect` holds `[Length; 4]`
  and `Squircle` a `Length` plus its exponent, so `rounded="1px"` is a hairline corner that stays one
  pixel on any display. The resolve happens in `Pass::params`/`resolve_geo` — paint time, the caller
  that knows the surface — and the WGSL still multiplies by `dpr`, so one physical pixel stays one.
  Gate met: `device_length_probe` proves `2px` is 2 points at @1x and 1 at @2x, for both shapes.

- [x] **The placement offsets take the two units.** Landed 2026-12-23: `x`, `y` and the two scroll
  offsets hold a `Length`, and the binding resolves it *inside the closure it hands the pose*, so a
  written `px` follows the surface a frame at a time rather than being frozen at build.
  Gate met: `crates/riode/tests/pose_unit_probe.rs` — `x="10px"` is 10 points at @1x and 5 at @2x.
  - The one place the unit is resolved early, and why: `x`/`y` are also the surfaces a **gated
    transition** interpolates, and a transition's domain is a number of points per frame. That chain
    is therefore built in points — `in_points` maps the fallback and every gate, `bind()` yields a
    follower, and it is mapped back to a length. A `px` coordinate under `transition=` is resolved
    when the chain is built, which is the honest reading of "animate this coordinate"; the pose path
    without a transition keeps the unit all the way to the read. `x`, `y`, `scroll-offset-x/-y`,
  `rounded`, `squircle`, `fs`, `ls`, `gap`/`gap-x`/`gap-y` and the four bounds still take a number and
  refuse `"12px"` — measured, not assumed (`40PropReference` has the rows). Each is the swap the
  twelve sides just had: a grammar that builds a length instead of a float, and a type that can carry
  the device unit. Why: the owner's rule is *one length, and every property says what a share is of* —
  a property that refuses `px` while its sibling accepts it is the shortcut this file exists to
  remove. Ordered by how wrong the current answer is: the bounds and `gap` argue about `%` first
  (below), because refusing a unit nobody asked for is quieter than refusing the one the docs
  recommend.
- [PENDING] **What is a gap a share of?** `gap="5%"` — the container's own content size on the axis
  the gap runs along, or refused by name as CSS does.

## Decided, so it is not re-argued

- **`px` is accepted everywhere, and it is still the one spelling that follows the display.** It is
  one pixel of the surface, resolved late, so `p="8px"` is 8 points at 1x and 4 at 2x. That is a
  feature for the values that describe the pixel grid (a hairline, a 1px rule) and a mistake for the
  values that describe the design — the docs say which to reach for, and the type keeps the unit
  instead of resolving it early.
- **The unquoted spelling is the short form.** `p=16` is points, `stroke=1` is a device pixel, and
  neither is a licence to write `"16"`.
- **A share is a different kind of answer, not an unresolved distance** — `Inset` carries it, and
  `resolve(against)` is the one place it becomes a number (`length-capability.md` landed that).
