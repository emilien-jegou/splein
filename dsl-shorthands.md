# dsl-shorthands.md — a CSS-shaped literal for every concept

Rule: **every concept gets a string spelling.** The string is the discoverable,
greppable, reviewable form. A Rust expression stays as the escape hatch — for
dynamic values, computed stages, and third-party `Pass` impls — but it is never the
only way to say something.

A concept that can only be spelled `fill={Fill::linear_gradient(90.0, [(0.0, A),
(1.0, B)])}` is invisible: it does not appear in a doc table, a search, or a diff.
That is the problem this document fixes.

Two sub-rules:

1. **If CSS has a syntax, copy it.** Gradients, shadows, borders, transforms.
   Muscle memory transfers and pasted CSS works.
2. **If CSS has nothing, invent the smallest syntax that names its kind.**
   The value says what it is (`linear-gradient(…)`, `box 24`), so errors stay local
   and a grammar stays one production per keyword.

---

## 1. Why this is cheap: the machinery already exists

`view!` does not parse strings at runtime. Each attribute is lowered to a
**compile-time grammar** (`parse_prop!`), so a typo is a compile error that quotes
the prop and its accepted forms — an advantage CSS does not have.

```
__riode_define_literal_prop!(fill, __riode_group_fill_prop, color { "fill", … })
```

Three touch points per shorthand, no engine change:

| Piece | Where |
| :--- | :--- |
| macro + module | `riode-elements/src/group/syntax/*.rs` (or `text/syntax.rs` for text) |
| routing of the attribute to that module | `macros/src/engine/prop_value.rs::lower` |
| the value the grammar expands to | the property's setter (`GroupElement::fill`, or `.prop::<name>()` for a named prop) |

Existing grammar kinds: `enum`, `size`, `box_spacing` (margin/padding), `px`,
`number`, `bool`, `integer`, `color`, `numeric_unit` (`lh`), `ratio`,
`flags` (`decoration="underline | overline"`), `stage_list`.
This document adds six: **`paint`, `shadows`, `stroke`, `shape`, `mask_expr`,
`transform_list`**.

`prop_value::lower` currently routes a string literal to a parser only when the key
is a builtin/literal prop. Named props (`fill`, `stroke`, `mask`, `glass`…) therefore
need either a schema row or an explicit case in `lower`. A `shadow` named prop and a
`stroke` string form both need that one-line addition.

---

## 2. Inventory — what has no string form today

| Concept | Today | Proposed | Kind |
| :--- | :--- | :--- | :--- |
| solid fill | `fill="#336699"` ✓ | — | exists |
| **gradient** | `fill={Fill::linear_gradient(90.0, [(0.0, A), (1.0, B)])}` (which today also collapses to one stop) | `fill="linear-gradient(90deg, #f00, #00f 60%)"` | new `paint` |
| radial gradient | none | `fill="radial-gradient(circle at 30% 40%, #fff, #000)"` | new `paint` |
| **shadow** | `underlay={Shadow::drop((0, 8), 24, "#00000066")}` | `shadow="0 8 24 #00000066"` | new `shadows` |
| shadow stack | `.drops(&[(0,2,4),(0,8,16)])` | `shadow="0 2 4 #0002, 0 8 16 #0003"` | new `shadows` |
| inset shadow | `after_children={Shadow::web_like(…).inset()}` | `shadow="inset 0 1 2 #ffffff20"` | new `shadows` |
| elevation | `underlay={Shadow::elevation(8)}` | `shadow="elevation 8"` | new `shadows` |
| **border** | `stroke={Stroke::new(2.0, Color::WHITE)}` | `stroke="2 #ffffff"` | new `stroke` |
| **outer ring** | `after_children={[OutsetStroke::new(2.0, C, 0.0)]}` (unexported) | `outline="2 #6366F1 2"` | new `stroke`, same grammar |
| **corners** | `shape={RoundedRect::corners(4, 8, 16, 8)}` | `shape="rounded 4 8 16 8"` | new `shape` |
| superellipse | `shape={Squircle::with_exponent(24.0, 3.2)}` | `shape="squircle 24 3.2"` | new `shape` |
| **mask** | `mask={Mask::new(MaskBox::new(24.0).feather(8.0)).subtract(MaskBand::new(45.0, 40.0))}` | `mask="box(24, 8) minus band(45, 40)"` | new `mask_expr` |
| **transform** | `transform={Transform::from_rotation_degrees(12.0)}` | `transform="rotate 12 scale 1.2 translate 4 8"` | new `transform_list` |
| backdrop blur | `composite={Blur::new(8.0)}` (`Blur` reads the backdrop: `Needs::backdrop(true)`) | `blur={8}` | named prop |
| material stack | `surface={[Fill::solid(A), Glass::builder().build()]}` | `fill="linear-gradient(…), frosted 8"` | `stage_list` + `paint` |
| selection/caret paint | `selection_fill={[Fill::solid(c)]}` | `selection="#3355ff55"` | reuse `paint` |
| font family | `font_family={name}` ✓ (string already works) | — | exists |
| font axes | `variations={vec![FontVariation::new(…)]}` | `variations="wght 600 opsz 20"` | new |
| glass settings | `glass={{ backend: Verbatim, frost: 20, … }}` ✓ | also `glass="frost 20 refraction 40"` for symmetry | exists + alias |

A container's typography is the `text:` namespace (`text:fs`, `text:fw`, `text:color`,
`text:lh`, `text:ls`, `text:align`, …), one row per attribute after the colon, each routed to
the text element's own grammar — the same parser, two tags. The flow vocabulary (`gap`,
`justify`, `items`, `place`, `cols`, `content`, `flow_wrap`) belongs to `<col>`/`<row>`.

Everything else already has a literal form (`w`/`h`/`p`/`m`/`gap`/`z`/`opacity`/
`rounded`/`squircle`/`aspect_ratio`/`scroll`/`lh`/`s`/`align`/`wrap`/`overflow`/
`decoration`/`hit_test`/`cursor`/`layout_presence`/`blend`/`fit`).

---

## 3. The grammars

Shared lexical rules, so the languages stay one family:

- **Numbers are logical px.** No other unit is accepted, ever. `%` only where a
  fraction is meaningful (gradient stops).
- **`,` separates layers/stages.** `shadow="a, b"` is two shadows.
- **`|` is reserved** for flag sets (`decoration`); never for composition.
- **A keyword names the kind.** `linear-gradient(…)` is a gradient; `0 8 24 #000`
  is a shadow. No value is polymorphic on shape.
- **Colours use the prop-literal rules** (`#rrggbb`, `#rrggbbaa`, named). Not the
  integer form, which silently drops alpha.

### 3.1 `paint` — `fill`, `selection`, `caret`

```
paint        := color
              | "linear-gradient(" angle? stop ("," stop)+ ")"
              | "radial-gradient(" "circle"? "at"? x y ("," stop)+ ")"
              | "frosted" number
stop         := color offset?          offset := number "%"?
angle        := number "deg"?
```

Accepted spellings for the short form, since it is what people type:

```
fill="linear-gradient(90deg, #ff0000, #0000ff 60%)"
fill="linear-gradient(#ff0000, #0000ff)"        <!-- 180deg, top to bottom -->
fill="radial-gradient(circle at 30% 40%, #ffffff, #000000)"
fill="frosted 8"                                <!-- one-stage frosted surface -->
```

Degrees follow CSS: `0deg` points up, `90deg` to the right.

### 3.2 `shadows` — `shadow=` (and still `underlay=`)

```
shadows      := shadow ("," shadow)*
shadow       := "none" | "elevation" number | "inset"? x y blur? spread? color?
```

```
shadow="0 8 24 0 #00000066"
shadow="0 2 4 #00000033, 0 8 24 #00000026"   <!-- CSS-ish layering -->
shadow="inset 0 1 1 #ffffff1a"                <!-- inner highlight -->
shadow="elevation 8"                          <!-- token-friendly -->
```

Matches the existing `Shadow::from_str` shape, so this is grammar + a named prop, not
new math. Note it also **fixes the current parser**, which silently reads `px` as 0
(`docs/research/html-gap.md` §9).

### 3.3 `stroke` — `stroke=` / `border=`

```
stroke := number color?
```

```
stroke="1 #ffffff1a"
stroke="2"                    <!-- default colour -->
```

`stroke` is the border that hugs the box edge, which is what a CSS developer means by a
border. The ring that floats *outside* is a different CSS concept and gets the CSS word:
`outline="2 #6366F1"`, plus an optional third value for the gap (`outline-offset`):
`outline="2 #6366F1 2"` (`dsl-plan.md` T1.8 — the stage already exists, unexported).
Do not spell it `stroke="outside 1 #fff"`: then the same prop names two different paint
regions, which is the mistake `surface`/`fill` already made.

### 3.4 `shape` — `shape=`

```
shape := "rect" | "rounded" r+ | "squircle" r exponent?
```

```
shape="rounded 12"
shape="rounded 4 8 16 8"      <!-- tl tr br bl -->
shape="squircle 24"           <!-- exponent 4 -->
shape="squircle 24 3.2"
```

`rounded={12}` and `squircle={24}` stay as the one-value sugar; `shape=` is the
general form. This removes the only place where a common need (two different corner
radii) required reaching into Rust types.

### 3.5 `mask_expr` — `mask=`

```
mask := term (("plus" | "minus" | "and") term)*
term := "box(" r "," feather? ")" | "ellipse(" feather? ")" | "band(" angle "," width "," feather? ")"
```

```
mask="box(24, 8)"
mask="box(24) minus band(45, 40)"
mask="ellipse(6) and band(0, 12)"
```

`plus` ≡ union, `and` ≡ intersect, `minus` ≡ subtract — spelled as words because
`|` is taken and precedence between `+`/`-` would need parentheses.

### 3.6 `transform_list` — `transform=`

```
transform := (op number+)*
op        := "translate" | "scale" | "rotate" | "skew"
```

```
transform="rotate 12"
transform="scale 1.2 translate 4 8"     <!-- applied left to right -->
```

`x`/`y` stay the cheap translate channel; `transform=` is the full matrix.

---

## 4. Precedence and stacking — the part that must be documented

The five paint slots accumulate stages. Two rules decide order:

1. **A slot prop sets the base; a named prop appends.** `surface=[…]` is the base
   chain; `fill=`, `blend=`, `opacity=`, `stroke=`, `mask=`, `glass=` then merge into
   it. Once `fill=` accepts a list (T5.1 / §5), the base and the append are the same
   spelling and the distinction is internal.
2. **Named props apply in `ORDER`, not source order.** Today: shape `0`,
   fill `100`, glass_tint `200`, glass `600`, blend `700`, mask `750`,
   opacity `800`, stroke `900`. Source order never matters; the doc must say so.

Consequence to write down once, in both the guide and every prop table: *`fill` on a
box that also has `surface=[…]` appends to that chain; it is a layer over the material,
not a replacement.* (Once `fill=` itself takes a list, T5.1, the two are one prop and the
question disappears.)

---

## 5. `surface={…}` — `fill` absorbs the slot, and `material` is not a name

**Verdict: `fill` becomes the spelling for the whole slot, and the slot itself stays.**
`material` is rejected. `surface`, `underlay`, `after_children` and `composite` survive
as aliases and as the Rust builder path; they stop being taught on `<g>`.

### Why removing the slot is tempting — and wrong

- Two spellings for one thing (`fill="#fff"` vs `surface={[Fill::solid(WHITE)]}`).
- `fill` covers 90 % of real boxes, so `surface` looks like ceremony.
- One way to do a thing is easier to teach.

All true, and none of them argues for deleting the *slot*: a box genuinely can carry
tint + frost, glass over a gradient, two tints under one shadow. What those arguments
argue for is deleting a second *name* for the slot.

### Why `fill` is the right name, and `material` is not

1. **`fill` already is the slot.** Its implementation appends a `Fill` to the surface
   chain, so `fill="…"` and `surface={[…]}` are the same code path with a nicer word.
   Absorbing is a widening of the value grammar, not a merge of two mechanisms.
2. **`material` is a third word for the same thing,** and the one the codebase already
   has a dead branch for (`prop_value.rs` special-cases `material`, `overlay`, `effect`
   while `riode-property-schema` has no rows for them, so none can compile). Finishing
   that rename means every doc, every example and every muscle memory changes to say
   something `fill` already said. That is the mistake T0.5 in `dsl-plan.md` exists to
   stop.
3. **The phase names stay untaught.** `underlay`/`after_children`/`composite` are
   pipeline vocabulary. They leak into the DSL only because a stage list has to land in
   *some* slot; a named prop declaring its own phase (`#[prop(name = shadow, order = …)]`
   in `riode-primitives/src/props.rs`) removes the need for the author to know it.
4. **The escape hatch survives.** The value grammar accepts a stage value and a list, so
   a `Pass` written in another crate still reaches a box through `fill=`; and the Rust
   builder keeps the chain form for a view that needs two stages in one phase.

### The three moves that fix the real problem

| Move | Detail |
| :--- | :--- |
| **widen `fill` to a paint list** | `fill="#RRGGBBAA"`, `fill="linear-gradient(90deg, #f00, #00f 60%)"`, `fill="linear-gradient(…), frosted 8"` — one grammar, stages separated by `,`, exactly the `stage_list` kind that already exists |
| **one named prop per visible thing** | `shadow=` → `underlay`, `stroke=`/`outline=` → `after_children`, `blend=`/`opacity=` → `composite`. Phase and order live in each prop's definition, not in the attribute |
| **delete the dead branches** | `material`/`overlay`/`effect` in `prop_value::lower` are unreachable through the schema. Either delete them or make `material` a hard error that points at `fill` |

```
<g fill="linear-gradient(180deg, #1C1C22, #101014), frosted 12"
   shadow="0 8 24 0 #00000066"
   stroke="1 #ffffff14" />
```

That is a card in three lines, no imports, no Rust types. The four old names keep
compiling forever, because a rename in a UI DSL is a one-way door.

### What not to do

Do not delete the slot and later re-add it as `stages=` when someone needs glass over a
gradient, and do not re-introduce `material` as a "more honest" rename of `fill`: both
are the same mistake in opposite directions.

---

## 6. Rollout order

| Phase | Contents | Why |
| :--- | :--- | :--- |
| 1 | `shadow=`, `stroke=`/`border=`, `paint` for `fill` (incl. gradients) | highest value, no engine change — `Shadow::from_str` already exists, fills are already a stage |
| 2 | `shape=` string | removes the per-corner cliff |
| 3 | `fill=` absorbs the slot (paint list), `outline=`, aliases for the four phase names, `blur={n}` | vocabulary; then delete the dead `material`/`overlay`/`effect` branches |
| 4 | `mask=`, `transform=` | smaller audiences |
| 5 | text `selection`/`caret` paint, `variations=` | polish |

Each phase is additive: no phase requires the next, and every old spelling keeps
working.

---

## 7. Principles to hold the line

- **Compile-time only.** A shorthand is a grammar, not a `FromStr` at runtime.
  Typos must be compile errors, and the error must quote the accepted forms.
- **Never degrade silently.** The current offenders — a colour literal that drops alpha,
  `Shadow::from` swallowing `px`, `Fill::linear_gradient` painting one stop, and
  `layout_presence="placeholder"` doing nothing at all — are the anti-pattern: they
  accept input and paint something else. A grammar that cannot parse its input must say
  so at compile time; a runtime value that cannot parse must fail loudly in dev.
- **Full words for new props.** `s` and `lh` are existing tax; new paint props are
  `shadow`, `stroke`, `outline`, `fill`, `mask`, `transform`. (No `material`: `fill` is the
  name for what paints the surface, and a second name for the same slot is the bug, not the fix.)
- **One keyword per kind.** No polymorphic parse ("it's a gradient because it has
  commas"). Local errors, local fixes.
- **Strings are for statics; expressions remain first-class.** `fill={computed}`
  must stay as easy as `fill="#fff"`, and every shorthand needs its expression twin.
- **A grammar parses; a function computes.** A shorthand is for a constant a designer
  pastes. A value that is bounded, derived or live is a Rust function returning the prop
  value — `w=clamp(280, "fill", 600)`, not `w="clamp(280, fill, 600)"` — so the bound can
  read a signal and the logic is testable without expanding a `view!` (dsl-plan T1.19).
  This is also why there is no `calc()` grammar.
- **Document the ORDER.** Every shorthand table says where its slot sits relative to
  the others, or paint order becomes folklore again.
