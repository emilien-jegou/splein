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
| **border** | `stroke={Stroke::new(2.0, Color::WHITE)}` | `stroke="2 #ffffff"` (alias `border=`) | new `stroke` |
| **corners** | `shape={RoundedRect::corners(4, 8, 16, 8)}` | `shape="rounded 4 8 16 8"` | new `shape` |
| superellipse | `shape={Squircle::with_exponent(24.0, 3.2)}` | `shape="squircle 24 3.2"` | new `shape` |
| **mask** | `mask={Mask::new(MaskBox::new(24.0).feather(8.0)).subtract(MaskBand::new(45.0, 40.0))}` | `mask="box(24, 8) minus band(45, 40)"` | new `mask_expr` |
| **transform** | `transform={Transform::from_rotation_degrees(12.0)}` | `transform="rotate 12 scale 1.2 translate 4 8"` | new `transform_list` |
| backdrop blur | `surface={[Blur::new(8.0)]}` | `blur={8}` | named prop |
| material stack | `surface={[Fill::solid(A), Glass::builder().build()]}` | `material="linear-gradient(…), frosted 8"` | `stage_list` + `paint` |
| selection/caret paint | `selection_fill={[Fill::solid(c)]}` | `selection="#3355ff55"` | reuse `paint` |
| font family | `font_family={name}` ✓ (string already works) | — | exists |
| font axes | `variations={vec![FontVariation::new(…)]}` | `variations="wght 600 opsz 20"` | new |
| glass settings | `glass={{ backend: Verbatim, frost: 20, … }}` ✓ | also `glass="frost 20 refraction 40"` for symmetry | exists + alias |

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

### 3.1 `paint` — `fill`, `selection`, `caret`, and the first stage of `material`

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
(`html-gap.md` §9).

### 3.3 `stroke` — `stroke=` / `border=`

```
stroke := number color?
```

```
stroke="1 #ffffff1a"
stroke="2"                    <!-- default colour -->
border="1 #00000014"          <!-- CSS-named alias -->
```

When `Stroke::align(inside|center|outside)` lands (`dsl-plan.md` T1.8), this grammar
grows a leading keyword: `stroke="outside 1 #fff"`.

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

1. **A slot prop sets the base; a named prop appends.** `material="…"` (or
   `surface=[…]`) is the base chain; `fill=`, `blend=`, `opacity=`, `stroke=`,
   `mask=`, `glass=` then merge into it.
2. **Named props apply in `ORDER`, not source order.** Today: shape `0`,
   fill `100`, glass_tint `200`, glass `600`, blend `700`, mask `750`,
   opacity `800`, stroke `900`. Source order never matters; the doc must say so.

Consequence to write down once, in both the guide and every prop table: *`fill` on a
box that also has `material=` is a tint over the material, not a replacement.*

---

## 5. `surface={…}` — keep the slot, change the spelling

**Verdict: do not remove it.** Rename it to `material`, give it a string form, and
demote it in the docs. The reason is not sentiment: the slot is the API.

### Why removing it is tempting

- Two spellings for one thing (`fill="#fff"` vs `surface={[Fill::solid(WHITE)]}`).
- `fill` covers 90 % of real boxes, so `surface` looks like ceremony.
- One way to do a thing is easier to teach.

### Why it should stay

1. **It is the only spelling for a multi-stage material.** Tint + frost, two tints
   under a gradient, glass over a gradient. Delete the slot and every new paint
   primitive needs its own named prop — a closed schema that grows forever.
2. **It is the honest representation of the paint model.** The five slots *are* the
   rendering pipeline. Hiding one makes paint order unexplainable and leaves the
   remaining four looking arbitrary.
3. **It is the escape hatch for third parties.** A `Pass` written outside the crate
   can only reach a box through a stage list; with `fill`-only, user stages would be
   unreachable, and the "no privileges" extension contract breaks.
4. **`fill` is a one-stage convenience, not a competitor.** Its own implementation
   appends to the surface chain — it *is* `surface` with one entry and a nicer name.

### The three moves that fix the real problem

| Move | Detail |
| :--- | :--- |
| **rename to `material`** | `material=` reads as "what this box is made of", which is the actual concept. Keep `surface=` as a deprecated alias. `prop_value.rs` already special-cases the key `material` (and `overlay`/`effect`) — the rename was started and left dead; finish it or delete the branch |
| **give it a string form** | `material="linear-gradient(90deg, #f00, #00f), frosted 8"` — one grammar, stages separated by `,` |
| **rename the other slots too** | `underlay` → `shadow`, `after_children` → `border`/`overlay`, `composite` → `effect`. These are engine-phase names, not user concepts. Aliases only; no removal |

```
<g material="linear-gradient(180deg, #1C1C22, #101014), frosted 12"
   shadow="0 8 24 0 #00000066"
   border="1 #ffffff14" />
```

That is a card in three lines, no imports, no Rust types. `fill` remains for the
single-colour case, and a lint can suggest it when `material` holds exactly one
`Fill::solid`.

### What not to do

Do not delete `surface` and later re-add it as `stages=` when someone needs glass
over a gradient. The slot is load-bearing; only its spelling is wrong.

---

## 6. Rollout order

| Phase | Contents | Why |
| :--- | :--- | :--- |
| 1 | `shadow=`, `stroke=`/`border=`, `paint` for `fill` (incl. gradients) | highest value, no engine change — `Shadow::from_str` already exists, fills are already a stage |
| 2 | `shape=` string | removes the per-corner cliff |
| 3 | `material=` rename + aliases (`surface`, `underlay`, `after_children`, `composite`), `blur={n}` | vocabulary, then removal of the dead `overlay`/`effect` branches |
| 4 | `mask=`, `transform=` | smaller audiences |
| 5 | text `selection`/`caret` paint, `variations=` | polish |

Each phase is additive: no phase requires the next, and every old spelling keeps
working.

---

## 7. Principles to hold the line

- **Compile-time only.** A shorthand is a grammar, not a `FromStr` at runtime.
  Typos must be compile errors, and the error must quote the accepted forms.
- **Never degrade silently.** The three current offenders (`Color::from(u32)` alpha,
  `Shadow::from` `px`, `Fill::linear_gradient`) are the anti-pattern: they accept
  input and paint something else.
- **Full words for new props.** `s` and `lh` are existing tax; new paint props are
  `shadow`, `stroke`, `material`, `mask`, `transform`.
- **One keyword per kind.** No polymorphic parse ("it's a gradient because it has
  commas"). Local errors, local fixes.
- **Strings are for statics; expressions remain first-class.** `fill={computed}`
  must stay as easy as `fill="#fff"`, and every shorthand needs its expression twin.
- **Document the ORDER.** Every shorthand table says where its slot sits relative to
  the others, or paint order becomes folklore again.
