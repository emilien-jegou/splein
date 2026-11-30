# html-gap.md — HTML/CSS features Riode does not have

A parity list with a proposal per row: what the web has, what Riode does instead
today, and the spelling it should get. Sequencing and rationale live in
`dsl-plan.md`; behaviour today lives in `.agents/dsl.md`.

Status: **absent** = no API · **partial** = an API covers part of it · **different**
= deliberate model change, listed so nobody "fixes" it.

---

## 1. Layout

| HTML/CSS | Status | Today | Proposed |
| :--- | :--- | :--- | :--- |
| `min-width`/`max-width`/`min-height`/`max-height` | absent | clamp the number in Rust (`w={width.min(600)}`), or nest a fixed box | `min_w={320} max_w={600} min_h max_h` as real layout floors/ceilings, applied before shrink |
| `flex-grow` with weights | absent | `w="fill"` splits the leftover **equally** | `grow={2}` weights; `fill` remains shorthand for `grow={1}` |
| `flex-shrink` | absent | every child shrinks toward its min-content floor; `clip` and `fold` floor at 0 | `shrink={0}` veto; the floor stays the default |
| `flex-basis` | absent | `w` is the only starting size | none — `w` + `grow`/`shrink` cover the useful half |
| `order` | absent | document order | none (reorder the children; it is a `Vec`) |
| `align-self` | absent | cross alignment is per container | `align_v="center"` per child, overriding the parent |
| `align-content` for multi-line | partial | wrapped lines stack with the cross gap; alignment applies within a line | align wrapped lines as a block |
| `display: grid` | absent | `<AutoGrid width min_child gap>` computes a column count and builds rows | `cols={3}` / `cols="auto-fit,180"` on `<g>`, or a real container with tracks |
| `position: sticky` | partial | `<ScrollView sticky={element}>` pins exactly one row | per-element `sticky="top"` with an inset, inside any scroll viewport |
| `position: fixed` | absent | `is_overlay` inside a root-sized box | `fixed` (+ optional `layer="overlay"`) |
| `overflow-x`/`overflow-y` independently | partial | `clip` clips both; `scroll` picks one axis or both | `clip_x` / `clip_y` |
| `vw`/`vh`/`vmin`/`vmax` | absent | root `w="fill" h="fill"`; window size is not exposed | `use_window_size() -> Signal<Size>` first, then `"100vw"` sugar |
| Container queries | absent | — | none; a width signal is the idiomatic equivalent |
| Percentage of an indefinite size | different | resolves to **0** where CSS falls back to content | keep; document loudly (guide §3.5) |
| `aspect-ratio` height→width | absent | only width→height, only when height is `fit` | `ratio_axis="height"` or derive both ways |
| Margin collapsing | different | never collapses | keep |
| Negative margins in the shrink floor | partial | used raw, clamped to 0 in the floor maths | honour negative margins in floors |
| Writing modes, RTL, vertical text | absent | LTR, top-to-bottom | `dir="rtl"` at minimum; full writing modes later |
| Baseline alignment | absent | — | low value for an SDF engine; skip |
| `display: contents` | different | `<if>`/`<for>`/`<match>` already add no box | keep |
| `z-index: auto` semantics | different | per-box integer; non-zero creates a stacking level | keep, document |
| `box-sizing` | different | `w` is the outer box, `p` inside | keep |

---

## 2. Borders and shapes

| HTML/CSS | Status | Today | Proposed |
| :--- | :--- | :--- | :--- |
| `border-width` per side | absent | `Stroke::new(w, color)` is uniform | `border={top: 1, bottom: 2, …}` |
| Outer border, `outline`, `outline-offset` | absent | `Stroke` paints **inside**; a ring is a spread shadow | `Stroke::align(Inside/Center/Outside)` + `outline={…} offset={4}` |
| Per-corner `border-radius` | partial | only `shape={RoundedRect::corners(tl, tr, br, bl)}` | also accept `rounded="8 8 0 0"` on the prop |
| `clip-path` (paths, polygons) | absent | SDF rect / rounded / superellipse; masks add box, ellipse, band | a polygon path stage; keep SDF as the fast path |
| `border-image` | absent | — | skip |

---

## 3. Backgrounds, effects, filters

| HTML/CSS | Status | Today | Proposed |
| :--- | :--- | :--- | :--- |
| `linear-gradient` | partial | `Fill::linear_gradient` paints **only its first stop** | real stops and angle in the fill stage |
| `radial-gradient`, `conic-gradient`, mesh | absent | — | radial next; conic/mesh only on demand |
| Multiple backgrounds | different | a `surface` chain draws stage over stage | keep |
| `background-image` from a URL | absent | paint stages only | via async media (see 4) |
| `box-shadow` outer | partial | `Shadow::drop`, `web_like`, `from("x y blur spread #hex")`, `.drops()` | ✓ enough; add CSS string parity tests |
| `box-shadow` inner | partial | `Shadow … .inset()` in `after_children` | ✓ |
| `filter: blur()` on own content | absent | `Blur` blurs the **backdrop** | `filter={[Blur::new(8)]}` on the composite slot |
| Other `filter` functions | absent | custom `Pass` in `composite` | ship brightness/contrast/saturate, or a shader-sugar helper |
| `backdrop-filter` | partial | `Blur` + `Glass` | ✓ |
| `text-shadow` | absent | — | a text-paint stage |
| `mix-blend-mode` | present | `blend`, `BlendMode::…` on stages | ✓ |
| `opacity` | present | subtree alpha | ✓ |

---

## 4. Text and fonts

| HTML/CSS | Status | Today | Proposed |
| :--- | :--- | :--- | :--- |
| Inheritance / cascade | different | every `<text>` is explicit | keep; ship a `Label` component recipe |
| `letter-spacing` | absent | `TextConfig` has the field, no prop | `ls={0.5}` |
| `font-style: italic` | absent | `FontStyle` exists internally | `italic` / `style="italic"` |
| Variable-font axes | absent | Rust-side `FontVariation` only | `variations=[("wght", 600.0)]` |
| `text-transform` | absent | transform the string | `transform_text="upper"` (optional) |
| `text-shadow` | absent | — | see 3 |
| `text-overflow: ellipsis` | present | `overflow="ellipsis"` + `max_lines` | ✓ |
| `::selection` | present | `selection_fill` | ✓ |
| `caret-color` | present | `caret_fill` on a `selectable`/`editable` run | ✓ |
| `:disabled`, `:focus-visible`, `::placeholder` | absent | state is signal-driven | `disabled` prop that also dims and blocks hits |
| Font fallback chains | partial | family name resolution over loaded faces | explicit fallback list |

---

## 5. Forms and editing

| HTML/CSS | Status | Today | Proposed |
| :--- | :--- | :--- | :--- |
| `<input>`, `<textarea>`, `contenteditable` | partial | `editable` on a `<text>` run: typing, Enter, Backspace/Delete, paste, IME, `on_input`. It is a leaf capability, not a widget | an `<Input>`/`<TextArea>` component over the same leaf: placeholder, validation, masking, a form protocol |
| IME composition | present | inline composition: preedit lands in the leaf's content and the covered range is remembered, so selection/caret/hit-test keep speaking content offsets (`input/text_input.rs`) | ✓ |
| `:focus`, tab order | partial | `<Focusable>` + `use_input` (riode-input) | ✓ |
| Form submission, validation, `name`/`value` | absent | plain state | none; state is the form |
| `cursor: pointer` | **present** (landed; working tree) | `cursor="pointer"` on any group, with inheritance; I-beam still wins over selectable text unless a node declares one | — |

---

## 6. Media and assets

| HTML/CSS | Status | Today | Proposed |
| :--- | :--- | :--- | :--- |
| Images from the network | absent | `src` is baked at build time | `src={url}` with pending/ready states |
| `srcset`, DPI variants | absent | pick one asset, scale with `w`/`h` | a `srcset` list keyed on scale factor |
| Animated images | absent | first frame as a still | frame ticker + atlas |
| `alt` / accessible names | absent | — | covered by accessibility work (§8) |
| SVG as live vector, per-path recolour | absent | `<svg>` is build-time pixels | not planned: paint here is SDF-shaped, so a live vector would be a second geometry pipeline (`dsl-plan.md` §4.6). `tint=` below covers the icon case |
| Inline SVG markup | absent | `<svg>` is an `<img>` alias, so `<svg><path …/></svg>` does not compile — the icon must be a file | author the markup inline: `dsl-plan.md` T4.1 (raw-text children + build-time raster). Per-path recolour stays absent; `currentColor` has no inheritance to resolve against |
| Icon tinting | absent | the image shader's vertex-colour slot is already `s.rgb * tint.rgb, s.a * tint.a`, but `DrawImage` carries no colour | `tint={color}` on `<img>`/`<svg>`: `dsl-plan.md` T1.6 |
| Rounded/clipped images | absent | clip a parent `<g>` | T1.7 in the plan: `shape` + `clip` on leaves |
| `<video>`, `<audio>`, `<canvas>` | absent | the `Primitive` + `tag::build()` contract is the door | `video` is the natural next leaf; `canvas` is a paint escape hatch |

---

## 7. Composition and app surface

| HTML/CSS | Status | Today | Proposed |
| :--- | :--- | :--- | :--- |
| Portals / teleport | absent | `is_overlay` raises paint order only | `layer="overlay"` on a fixed box |
| Named slots | absent | `children: Vec<Element>` is the only slot | `slot="header"` on a component child |
| Routing / URL state | absent | app-level signal | a `Router` component over a signal; URLs per platform |
| Design tokens / CSS variables | absent | constants, or `Context` + `Provider` (a `Theme` context recipe is in dsl.md §6.4). The only engine-level theming is the focus ring: `input.set_theme(FocusTheme { accent, contrast, width })` | document the `Theme` context recipe; no engine feature for the rest |
| Accessibility tree (roles, labels, live regions) | absent | semantic markers exist internally, nothing exposed | `role=`/`label=` on boxes + a platform bridge |
| `<details>`, `<dialog>`, `<select>` | absent | compose by hand | `<dialog>` is a good first packaged component |
| `prefers-reduced-motion` | partial | `InputController` tracks it; scroll reveals honour it | expose as a signal for view code |
| Web / wasm target | absent | Wayland, Windows, macOS, iOS, Android | out of scope until the engine's GPU path has a wasm story |

---

## 8. Tooling

| Browser | Status | Today | Proposed |
| :--- | :--- | :--- | :--- |
| Element inspector, computed styles | absent | `NodeQuery` rects by key; `FrameDiagnostics` counters | an overlay mode that outlines boxes and reports size/role/fill on hover |
| Live style editing | absent | hot reload swaps component bodies | inspector → jump to the prop in source |
| Click/input simulation in tests | absent | pixel assertions via `WgpuRenderer`, geometry via `NodeQuery` | a `Harness` that feeds synthetic pointer/key events into the router |
| Screenshot diffing | partial | hand-written pixel assertions | golden-image pipeline |

---

## 9. Gaps found in existing behaviour (not parity)

These are not missing features; the current code does something surprising.

| Where | What happens | Proposal |
| :--- | :--- | :--- |
| `Fill::linear_gradient` | takes an angle and stops, uses **only the first stop** | implement it or delete it — a silent no-op gradient is worse than none |
| `Color::from(u32)` | reads only the low three bytes and forces `a = 1.0`, so `fill=0x18181BCC` is opaque `rgb(0x18,0x1B,0xCC)`, not an 80 % colour | either honour `0xAARRGGBB`/`0xRRGGBBAA` in `From<u32>`, or make the 8-digit integer a compile error that suggests `"#rrggbbaa"` |
| `Shadow::from("0 4px 12px …")` | the CSS-string parser does not strip `px`; each dimension falls back to `0.0` | strip units, or reject the string instead of drawing a flat shadow |
| `Color` string shorthand | no `#rgb`/`#rgba`; a bad string is magenta in debug, transparent in release | make `From<&str>` panic in debug with the offending literal, or accept the 3/4-digit forms |
| `LeafProps::x` / `y` | written by the builders, read by nothing; only flips `absolute` | honour them as translate (plan A3) or reject them at compile time |
| `Glass::frosted(n)` style helpers | do not exist; only `Glass::builder()` and the `glass={{…}}` shorthand | add `Glass::frosted(sigma)` as sugar |
| `Stroke` inside-only | "border" grows inward, unlike CSS | document, then add `align()` (plan A6) |
| `label`/`name` on components | unused in some component signatures (`AppConfig::font` ignores its name argument) | wire the name into the font DB |
| `p`/`px`/`pt` accumulation | a side value of `0.0` means "unset" (`Padding::merged`), so `p={16} px={0}` keeps 16 left and right, and the *last non-zero* value wins by declaration order, not by specificity | give the spacing setters an `Option<f32>`-shaped or a "specified" mask so zero is expressible, and make precedence match CSS (side > axis > all) |
| `scrollable={true}` | compiles, looks like it should scroll, and does nothing on its own — it is a damage/compile hint | either make it imply `scroll` or reject it without `clip` |
| literal `src=` | the asset is rasterized at the element's declared size, so a later CSS-style enlargement is a scaled bitmap | allow a max-edge hint, or document the bake size as the contract (done in dsl.md §10) |
| missing asset at build time | a compile **warning** and a transparent placeholder, not an error | an error, or a visible "missing asset" placeholder so it cannot pass review |
| editable `<text>` vs "an input" | the capability exists and is complete (typing, IME, paste) but there is no element to reach for, so nobody finds it | the `<Input>` component in dsl-plan T4.2; until then, dsl.md §9.1 is the only pointer |

---

## 10. Behaviour that differs but is not a gap

No margin collapsing; `fill` splitting equally; main/cross naming
(`align_h`/`align_v`); `x`/`y` as translate; absolute against the direct parent;
margins as insets; `fit` by default; nothing clipping. Each is coherent once the
model is known — see `.agents/dsl.md` §3–§4, and `dsl-plan.md` §2 for why they stay.
