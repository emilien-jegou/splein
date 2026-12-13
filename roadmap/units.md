# units.md — `pt` by default, `px` where a hairline needs it, and the pixel grid underneath

**The row this answers (2026-12-21).** `missing-features.md` asked for `em`/`rem`. It does not get them:
there is no cascade to inherit from, so a relative unit has nothing to be relative *to*. (`em` does exist
in exactly one place, and it is the exception that proves the rule: `LetterSpacing::{Px, Em}` resolves the
`em` against **the run's own font size** at shaping time — `primitives/src/text/axes.rs:16`. Its reference
is unambiguous because a run has a size; a box's reference would be a cascade the tree does not have.
That is the precedent for how a unit that needs context should resolve: late, against a fact that is
local.) What is wanted
is macOS's split — **`pt` is a layout unit, `px` is a device unit** — plus the snapping that makes a
one-pixel line actually one pixel. This file is the investigation: what the tree does today, where a
unit would have to be carried, and what breaks if it is carried badly. **No code has been changed.**

## What is true today

| Fact | Where |
| :--- | :--- |
| A length is an `f32` in logical px, and the suffix is thrown away: `w="8"` and `w="8px"` are the same value | `crates/primitives/macros/src/value_parser/scalar.rs:35` (`parse_px` strips `px`) |
| A size is `Size::{Fixed, Percent, Vw, Vh, Vmin, Vmax, Fit, FitMin, FitMax, Auto, Fill{weight}, Fold}` — no unit variant | `crates/core/riode-core/src/foundation/sizing.rs:6` |
| A stroke width is a logical `f32` too, triangulated at sink time and scaled with the geometry | `foundation/path/mod.rs:40` (`PathStroke::width`), `engines/…/command/sink.rs:219` |
| Scale enters once, as an `Engine` property | `runtime/engine/mod.rs:201` `set_scale_factor`, fed from the backend's dsf |
| The renderer multiplies **dsf × render_scale** into one number and applies it to every coordinate once | `renderer/init.rs:193` (`self.scale = density * render_scale`), `command/batch.rs:211` (`device_tx`) |
| **No geometry is snapped**, though the rounding *policy* is already written down in the engine: `Rounding::{Floor, Ceil, Nearest}` exists for "a near edge rounds out, a far edge rounds in, a size rounds to nearest" — and is `pub(crate)`, applied only to texel offsets | `engines/…/texel.rs:1` (the doc comment states exactly the AppKit rule), `command/sink.rs` (no geometry rounding) |
| Glyph rasters are keyed on `size × 64` and `scale × 16`, both rounded | `glyph/raster.rs:63,71` — this is the precision floor a decimal `pt` already lives with |

So "px" today means "a number", the layout is a continuous space, and a 1-unit border is crisp only
when the box it sits on happens to land on integers at the current scale.

## The three spaces, plus the one macOS does not have

macOS separates logical layout (pt), the backing store (px), and the physical display. riode has a
fourth multiplier that changes the answer:

```
layout pt  ──× dsf──►  surface px  ──× render_scale──►  target texels  ──downsample──►  display px
```

`render_scale` is the supersample dial (`options.rs:86`, `RIODE_RENDER_SCALE`, clamped `0.25..=4`): at 2
the whole frame is drawn at twice the surface and resampled on present. That matters here because
`Batch::scale` folds dsf **and** render_scale into one number, so anything expressed in that space
silently follows the dial.

**The finding that decides the design:** `px` must mean one *surface* (backing-store) pixel, not one
target texel — a user asking for a 1px separator means "one pixel of my display", not "half a pixel of
the supersample buffer". One surface pixel is `1/dsf` pt, which needs **only the dsf** — the same number
`Engine::scale_factor()` already holds. So a px value is resolvable without touching `render_scale`, and
turning the dial does not invalidate a layout. That is what keeps this change out of the layout hot
path.

## The model proposed

- **`pt` is the default unit of every layout length and every type size.** Unchanged behaviour: today's
  numbers were always pt-in-all-but-name, `1pt = 1 logical px at @1x`.
- **`px` is a device unit, and it is only meaningful on properties that are painted.** A stroke width, a
  separator, a focus ring's edge, a dash length: things that do not participate in layout, so resolving
  them at paint time cannot move a box.
- **A bare number takes the property's own default**; a suffix overrides it. `stroke="1"` and
  `stroke="1pt"` are the same; `stroke="1px"` is one surface pixel at every scale.
- **A `px` on a layout property is refused**, not silently converted: `w="8px"` would make the box's size
  a function of the display, and the layout is authored once per viewport. The diagnostic says to use
  `pt` (or `rounded`'s paint-time cousin). This is the one place the model must say no.

The per-property defaults, from the owner's table:

| Property | Default | Why |
| :--- | :--- | :--- |
| `p`, `m`, `gap`, `w`, `h`, `min-*`, `max-*` | pt | layout: a box's size must not depend on the display |
| `fs`, `lh`, `ls`, `rounded`, icon size, control height | pt | type and shape: AppKit's own table |
| `stroke` (outline), and every per-side spelling of it | **px** | decided 2026-12-22, against this file's own first proposal: a border is a line on the grid, and `stroke="1"` reading as one pixel is what a design system asks for; a 1pt border is then the explicit `stroke="1pt"` |
| a separate hairline / `separator` / `border` property | — | **none.** `stroke` is the only spelling; "one pixel" is `stroke="1"` and needs no second concept |
| dash lengths | pt | they follow the stroke's geometry, not the grid |
| `shadow` offset/blur, `border-radius` insets | pt | perspective- and size-like, never hairlines |

**The property-name overlap is settled: not a conflict.** `pt` and `px` are also property names (`pt` =
padding-top, `px` = horizontal padding, `crates/primitives/src/group/syntax/spacing.rs:18`), and the owner's
read is that this costs nothing: a unit is only ever a suffix **after a number**, so `px=8` is a padding
and `p="8px"` is a value, and a reader never has to disambiguate. The two can even appear in one string
(`p="12pt 8px"`), which is the case that proves the rule.

## Every numeric shorthand has to become typed

The larger cost is not the unit itself, it is that **every value grammar currently parses a bare `f32`**
and would have to parse a length. The sites that strip a `px` today, and are therefore exactly the sites
that need a unit:

| Grammar | Site | Written as |
| :--- | :--- | :--- |
| the generic length prop (`p`, `gap`, `rounded`, `overscroll`, …) | `macros/src/value_parser/scalar.rs:39` | `p="8"`, `gap="8 16"` |
| the size grammar (`w`, `h`, `min-*`, `max-*`) | `riode_grammar::sizing` (parsed once, read by `macros/src/value_parser/layout.rs:14` and by `Size::from_str`) | `w="200"`, `w="clamp(180, fill, 320)"` — the grammar's own `Spec::Min { size, bound }` carries the bound as a bare `f32` |
| the track grammar (`cols`, `rows`, `auto-*`) | `value_parser/track.rs` | `cols="220 | fill"`, `auto-rows="160 | 80"` |
| gradient stops and radius | `grammar/src/paint.rs:281` | `linear 90 #fff 0 #000 100` |
| stroke and outline | `grammar/src/stroke.rs:111` | `stroke="1 #fff"`, `outline="2 #c00 2"` |
| shadow offset, blur, spread | `grammar/src/shadow.rs:180` | `shadow="0 8 24 #00000066"` |
| letter-spacing and line-height | `primitives/src/text/config.rs:135`, `text/axes.rs:78` | `ls="0.5px"`, `lh="18"` |

So `clamp(12, fit, 320)` becomes `clamp(12pt, fit, 320pt)` **in the grammar's own arguments**, not only
in the outer value: the size expression's numeric arguments are lengths, and a `Length` is the only
numeric type any of these grammars may produce. `p="8pt 12px"` and a `stroke`'s `dash(4pt 2pt)` are the same
requirement in three grammars — all of them have to accept the suffix and carry it.

What stays a bare number, and why: a **count** (a `fill` weight, `span=(2, 1)`, `repeat(3, …)`,
`max-lines`), a **multiplier** (`opacity`, `scale 1.2`, a filter's `saturate 0.5`), an **angle**
(`rotate 12`, `linear 90`), a **ratio** (`16:9`, a gradient stop's `0.5` meaning "halfway"). The rule is
one sentence and the grammar can enforce it: *a number that describes a length takes a unit; a number
that describes anything else does not.*

This is why p1 is a type-system change and not a parser tweak — and why it lands in one change across
every grammar rather than property by property, since a half-typed DSL is worse than today's uniform one.

## Snapping — the half that makes `px` mean anything

A 1px line is sharp only if both of its edges land on the device grid. AppKit's answer is
`backingAlignedRect(_:options:.alignAllEdgesNearest)` rather than multiplying by the scale factor, and
the equivalent here is one function in core, used by everything that turns a logical rect into a device
one:

```rust
// Not written yet. The shape the investigation arrived at:
pub fn align_to_device(rect: ResolvedRect, dsf: f32) -> ResolvedRect  // nearest edge, per axis
```

Rules it has to obey, each with a reason found in the tree:

1. **Layout never snaps.** `ResolvedRect`s, glyph positions and hit-testing stay continuous; only the
   sink's device geometry is aligned. Snapping layout would move text off its bearings and make a
   fractional animation (`layout_motion`, FLIP) stutter.
2. **Paint snaps at the sink**, where `Batch::scale` is already known — one place, so a clipped and an
   unclipped copy of the same box cannot disagree.
3. **Damage must use the same rounding.** `pipeline/damage.rs` works in logical rects; a snapped edge
   that paints one device pixel outside its damage band leaves the ghost this project already has a
   file for (`roadmap/frame-integrity.md`'s fixed-box case is the precedent).
4. **A stroke is snapped as an edge pair, not a width**: an odd device width on a half-pixel centre is
   the only sharp spelling, so the function takes the width and the centre and decides both.
5. **`px` is not snapped at all** — it is already one pixel; it is the *position* that gets aligned.

## What a change like this touches

| Layer | File | What it gains |
| :--- | :--- | :--- |
| Value grammar | `macros/src/value_parser/scalar.rs` | `parse_length` that keeps the suffix instead of stripping it, and refuses `px` on a layout prop |
| Type | `foundation/sizing.rs`, `foundation/spacing.rs` | `Length::{Pt(f32), Px(f32)}` — no `Length` exists in the tree today, so the name is free; `Size::Fixed(Length)` and a `Px` that never reaches the solver |
| Paint payload | `foundation/path/mod.rs` (`PathStroke`), `scene/command.rs` | a stroke carries its unit, so the sink can resolve it |
| Sink | `engines/…/command/sink.rs`, `command/batch.rs` | resolve `Px` against `batch`'s dsf, then `align_to_device` on rects, clips and stroke quads |
| Damage | `pipeline/damage.rs` | the same rounding, so a repaint covers a snapped edge |
| Docs | `40PropReference.mdx`, `202Layout`-family pages, `03Text.mdx` | the one sentence: a bare number is pt, `px` is a device pixel and only paint accepts it |

The inventory gate (`dsl-inventory.json`) is unaffected: a unit is a value, not a property.

## Re-verified 2026-12-21

| First read | The tree | Evidence |
| :--- | :--- | :--- |
| "nothing rounds anywhere" | no *geometry* is snapped, but the rounding policy is already written: `Floor`/`Ceil`/`Nearest` for near edge, far edge and size, `pub(crate)` and used for texel offsets only | `engines/…/texel.rs:1` |
| "no `em`, there is no reference" | `em` exists for letter-spacing and resolves against the run's own font size at shaping time — the model for a late-resolved unit | `primitives/src/text/axes.rs:16` |
| the size grammar is a macro-side parser | it is `riode_grammar::sizing`, shared by the attribute and `Size::from_str`, and its bounds are bare `f32` | `value_parser/layout.rs:14` |
| — | no `Length` type exists, so the name is free | `grep 'pub enum Length'` in core and primitives |

## Decisions, answered 2026-12-22

- **`stroke` defaults to px**, and this file's own pt proposal is overturned. A border is a line on the
  device grid; `stroke="1"` meaning one pixel is what the reader expects, and a design system that wants
  a 1pt border says `stroke="1pt"`. Every property that is painted rather than laid out keeps the same
  rule, so the table above is the list.
- **There is no hairline property.** The `separator` / `border` idea is dropped: `stroke` and its side
  spellings are the whole vocabulary, and `stroke="1"` is "one pixel, please". One concept, not two.
- **Per-side strokes are wanted, spelled like CSS `border-top`**: `stroke-t`, `stroke-r`, `stroke-b`,
  `stroke-l`, `stroke-x`, `stroke-y`, each taking the same grammar as `stroke` (width, colour, dash). A
  side writes only its own rule; the all-sides form stays `stroke`. Each side is an independent quad on
  its box's edge, so the p2 gate must include a *single-side* rule and not only a full outline.
- **A fractional dsf behaves as AppKit does**: `1px` is one *surface* pixel, which is `1/dsf` pt. At 1.5 a
  `1px` rule is 0.6667pt of layout and exactly one texel of the surface; nothing about the layout changes
  when the dsf does.
- **Snapping applies to every painted rect, not only to strokes** — and the reason is the per-side
  decision above. A bottom rule is a one-pixel-tall rect sitting on its box's bottom edge; if the stroke
  snapped and the fill did not, the two would separate by up to half a device pixel and the border would
  float or double up. So a box aligns **its own paint rect** once, nearest edge per axis, and its fill,
  its four side rules and its clip are all derived from that aligned rect. Two adjacent boxes align the
  same shared logical edge with the same function, so they land on the same device pixel and the seam
  closes for free. Layout is still untouched — `ResolvedRect`, glyph positions and hit-testing stay
  continuous, which is what keeps `layout_motion` smooth and text on its bearings.

## Staged plan

- [ ] 🧭 **p1 — every value grammar reads a length, not a bare `f32`.** The type and the door are in:
      `riode_grammar::length` holds `Measure::{Points, Pixels}`, `Bare::{Layout, Paint}`,
      `Measure::parse` and the two resolutions, `parse(token, bare, what)` for a grammar's message and
      `layout(token, what)` as the refusal door; core re-exports the three names, so
      `riode_core::foundation::Measure` is the same type. It lives in the grammar crate because it is a
      *spelling* — a number and the unit it was written in — and the crate below core is the only one
      every grammar can link. Gated by `length_tests.rs`, 9 probes.
      What remains is the wiring, one grammar at a time; the stroke family is done
      (`stroke=`/`outline=` carry a `Measure` and prove `1pt` ≠ `1` at the parse), and these are not:
      - the size grammar (`w`, `h`, `min-*`, `max-*`, and the bound inside `min`/`max`) — `Bare::Layout`,
        and `px` refused with the sentence `layout()` writes. **This one is breaking**: `h="120px"`,
        `gap="8px"`, `p="2px"`, `rounded="8px"` appear in `examples/demo1/view.rs` and in the site's
        snippets, so the refusal lands with a migration of those, not before it.
      - the macro's scalar door (`p`, `m`, `gap`, `rounded`, `overscroll`), the track grammar
        (`cols`/`rows`/`auto-*`), `shadow`'s offset/blur/spread, gradient stops, and `ls`/`lh`.
      - the two resolutions currently collapse at `dsf = 1` (the stroke's `FromStr` doors and the macro's
        render step), which is exact at `@1x` and is what p2 replaces with the surface's scale.
  - Gate: `w="8"` and `w="8pt"` lower to the same value, `stroke="1"` and `stroke="1px"` are one
    painted band while `stroke="1pt"` is a different value, and `w="8px"` is an error naming the
    reason — the stroke half is met today, the sizing half is not.
- [ ] 🎨 **p2 — the sink resolves `px` and aligns what it paints.** `align_to_device` in core, used by
      the sink for stroke quads and rect geometry; damage rounded with the same function.
  - Gate: a probe paints a 1px bottom rule at dsf 1, 1.5 and 2 and asserts the device quad is exactly one
    surface pixel tall and centred on a half pixel; a second asserts the damage rect covers it; a third
    asserts that two boxes flush against each other share one device edge with no background between.
  - Only a person can judge the picture (`DESIGN.md` owns that).
- [ ] 🧭 **p3 — the per-side spellings**, `stroke-t/r/b/l/x/y`, once p1 and p2 exist: the grammar accepts
    them with `stroke`'s own value grammar, and the p2 alignment is proven on a single-side rule as well
    as on a full outline. The only spelling, since no `separator`/`border` property was wanted.

## Open question this file cannot answer

Whether the *type* scale should also become resolution-aware — a 13pt label at 1.5 dsf rasterizes at
19.5px and the glyph cache keys on that (`glyph/raster.rs:63`), so text is already fractional-pixel and
correct to be. That is `roadmap/architecture-text.md`'s subpixel-phase question, and it stays there.
