# dsl.md — how Riode actually behaves

> **Surface change (this revision).** A container owns its text: `<g text:fs=14 text:color="#fff">"run"</g>`
> lays the run out as an anonymous text child, with no inheritance into nested containers.
> A `{…}` child is decided by its *type*, not its spelling: a `String`, `&str`, `Prop<String>`,
> signal or number becomes that same run (`IntoSplice` in `riode_core::dsl::splice`, with the
> container supplying the run through `GroupElement::splice`), and an element tree or
> `Vec<Element>` is spliced in unchanged.
> Typography on a container is always namespaced (`text:fs`, `text:fw`, `text:color`, …); the
> text element speaks the bare names (`fs`, `fw`, …). The child-flow vocabulary (`gap`,
> `justify`, `items`, `place`, `cols`, `rows`, `content`, `wrap`, and the static `col`/`row` flags)
> belongs to `<col>`/`<row>` — a `<g>` is a content box and refuses it. §7.5 of
> `.agents/skills/riode-dsl.md` is the reference; this document describes the solver, which the
> rename did not change. Every snippet below is written in the current surface: `<text fs=…
> fw=…>`, `<g text:fs=…>`, and `<col>`/`<row>` for anything that flows.


The vocabulary in this document is generated, not remembered: `dsl-inventory.json` at the
repository root is every tag, every attribute and every namespace, rendered from the tables the
`view!` macro lowers through (`riode-macro-support/src/schema/inventory.rs`). Two tests keep it
honest — `cargo test -p riode-macro-support --lib inventory` fails when the document and the tables
disagree, `cargo test -p riode --test prop_reference_probe` fails when a tag or an attribute is
missing from the site. Regenerate after an intended change with
`RIODE_UPDATE_INVENTORY=1 cargo test -p riode-macro-support --lib inventory`.

Riode is a retained tree of boxes, solved by its own layout engine and painted by
its own renderer. There is no DOM, no CSS file and no cascade. The tags look like
JSX and the props look like Tailwind, but the behaviour underneath is a flex
solver with a very small vocabulary — so knowing *what the solver does* matters
more than knowing the prop names.

Start with §0 for a working skeleton, then §1 for the model everything is hung on.

- §0 a first screen, end to end
- §1 mental model
- §2 the elements
- §3 layout: what the solver does, every pass
- §4 layout: what HTML gets for free and Riode does not
- §5 paint: the five layers
- §6 reactivity: what re-runs and what freezes
- §7 pointer, keyboard, focus
- §8 scrolling
- §9 text, and the editable run that is the input element
- §10 pictures and icons
- §11 motion
- §12 app, build, debug, test
- §13 gotcha index
- §14 short answers to the questions that fit no section
- §15 extending the DSL: a new tag, a new paint stage, a new prop

The layout surface — sizes, tracks, packing, alignment, `@available`, placement on components — is
written code-first, with before/after pairs, in [`dsl-2.md`](../dsl-2.md). Where the two disagree about a
layout prop, `dsl-2.md` is the current spelling and §3 below is the solver's description of it.

Feature-parity gaps (things the web has and Riode does not) live in
[`html-gap.md`](../docs/research/html-gap.md); the plan for closing them in
[`roadmap/dsl.md`](../roadmap/dsl.md); the string spelling every concept should have in
[`roadmap/dsl.md`](../roadmap/dsl.md).

---

## 0. A first screen, end to end

Everything below is explained later; this is the shortest path to something on
screen that you can then read the rest against.

```rust
use riode::dsl::IntoElement;
use riode::prelude::*;
use riode_primitives::props::{fill, rounded};

#[component]
pub fn Page() -> impl IntoElement {
    let count = use_signal(0);
    view! {
        <col w="fill" h="fill" gap={12} p={24} fill="#101014">
            <text fs={20} fw={700} color="#ffffff">"Riode"</text>

            <row gap={8} items="center">
                <g rounded={10} p={10} fill="#1C1C22"
                   on:click={count.increment}>
                    <text fs={13} color="#E4E4E7">"Click me"</text>
                </g>
                <text fs={13} color="#9CA3AF">{count.map(|n| format!("{n} clicks"))}</text>
            </row>
        </col>
    }
}

fn main() {
    App::config().title("Riode").size(900, 600).run(Page);
}
```

What that skeleton already encodes, in the order you would get it wrong:

| Line | Why |
| :--- | :--- |
| `w="fill" h="fill"` on the root | boxes are `fit` by default, so a page states its size |
| `col` | children sit in a **row** by default |
| `s`, `weight`, `color` on every `<text>` | nothing is inherited |
| `{count.map(...)}` | a derived value bound to a prop stays live, where `{count.get()}` would freeze |
| `on:click={count.increment}` | handlers are stored as closures; a `Copy` signal moves in |
| `rounded`/`fill` imported | layout props are built in, paint props are imported (`riode_primitives::props`) |

### The order to read this document

If you are writing your first screen: **§1 → §3.1–3.3 → §5 → §6 → §7**. That
covers defaults, how space is divided, where paint goes, what stays live, and
clicks. §4 and §13 are the same material as a checklist of surprises.

If you are porting a CSS layout: read **§3 and §4** together — §3 says what the
solver does, §4 says which CSS reflexes to drop.

If you are debugging: **§13** first.

---

## 1. The mental model

A `<g>` is a **flex container**. Five rules describe almost everything:

1. **Children go in a row by default.** `col` stacks them.
2. **A box is as big as its content by default** (`w`/`h` = `fit`). Nothing is
   block-level and nothing stretches to its parent unless you say `fill`.
3. **Nothing clips.** A child larger than its parent paints outside it and stays
   clickable out there. `clip` is a decision, not a default.
4. **Nothing is inherited.** Every `<text>` states its own colour and size; every
   box states its own paint.
5. **A component body runs once.** What stays live is props bound to signals and
   the three control-flow tags. Everything else is captured at build time.

```
<col w="fill" h="fill">…</col>
<div class="flex h-screen w-screen flex-col">…</div>
```

Sizes are logical pixels everywhere; the platform scale factor is applied once,
at the window, and never shows up in your numbers.

### 1.1 How an attribute is written

A prop value is written **bare**, and there are exactly two shapes that keep
their braces:

```rust
<col gap=8 p=24 text:fs=14 fill="#101014">          // a literal, a path, a call
<g w={ if wide { 320.0 } else { 180.0 } } />         // a block needs its braces
<g ratio={ let half = 0.375; half } />               // several statements: braces
<g x={Point { a: 1.0 }} />                           // a struct literal: braces
```

`={8}` and `=8` reach the setter as the same tokens (`strip_braces` unwraps a
block of one expression), so nothing fails when the rule is broken — it holds
because it is written here and because `riode-lint`'s `redundant-braces` rule
reports the braced form.

A **struct literal** is the exception the compiler refuses: the value parser
allows an eager brace (`syn`'s `AllowStruct(true)`), so `x=Foo { a: 1 }` parses —
and that eagerness is why it cannot be allowed. A bare value is meant to end
before the next brace, because the next brace is how a *block attribute* is
written; `fill=tone {..paint}` is read as the struct literal `tone { ..paint }`
and the attribute that was meant to follow disappears into it.
`refuse_unbraced_struct_literal` refuses the shape at expansion and names
`x={Foo { a: 1 }}`. `crates/primitives/tests/attr_value_probe.rs` is
the inventory: one prop per shape, with its braced twin.

**A colon is a namespace, not a prefix.** `on:pointer-down` is two words: the
namespace `on`, which owns a list of members, and the member `pointer-down`,
which the namespace must accept. `riode-grammar::namespace` is the one resolution
point (`split`, `normalize`, `flatten`) and both macro crates link it, so an
element and a component resolve a namespaced name the same way:

- `schema/namespace.rs` declares the element vocabulary: `on` states its members,
  `text` derives them from its own property rows.
- A component declares one with the record it takes whole:

  ```rust
  #[derive(Clone, Props)]
  #[props(default_namespace = "on")]
  struct Listener { click: Option<Handler<ClickInfo>>, … }

  #[component]
  fn Chip(#[expand] on: Listener, label: &str) -> impl IntoElement { … }

  view! { <Chip on:click={move |i: &ClickInfo| …} /> }
  ```

  The argument's name is the namespace it serves; `#[expand(ns = "onv2")]` serves
  the same record under another name; the first `#[expand]` argument keeps the
  flat surface (`{..bundle}` and a bare `key = value`).
- A member is hyphenated because an event name is not a Rust name — the
  vocabulary it belongs to (ARIA, CSS, DOM events) is hyphenated — and
  `normalize` maps `-` to `_` so the setter and the record's field are the same
  word. Every other prop stays `snake_case`, because its value is a Rust
  expression and `align_self=Align::End` should read as Rust on both sides of the
  `=`.
- An unknown member and an unknown namespace are **build errors that name what
  exists**: the members a record declares, or the namespaces the engine does.
  Nothing flattens into a property lookup that reports a name the author never
  wrote.

---

## 2. The elements

| Riode | Web | What it is |
| :--- | :--- | :--- |
| `<g>` / `<group>` | `<div class="flex">` | a box: layout, paint, events |
| `<text>` | `<span>` | one run of type, holds a string |
| `<img>` | `<img>` | a picture, `object-fit` via `fit` |
| `<svg>` | `<img>` | an icon, baked to pixels at build time |
| `<if>` / `<else>` | nothing | branch, adds no box, re-evaluates |
| `<for>` | nothing | list with keys, adds no box, re-evaluates |
| `<match>` / `<case>` | nothing | Rust `match`, adds no box, re-evaluates |
| `<Focusable>` | `<button tabindex>` | a tab stop (see §7) |
| `<scroll>` | `overflow-y-auto` (+ JS) | a scroll viewport (see §8) |
| `cols="repeat(auto, …)"` | `grid-template-columns:repeat(auto-fit,…)` | an attribute, not a tag — a responsive column count needs no component (§3.11) |

`"text"` or `{expr}` inside a box adds a child. `<if>`, `<for>` and `<match>`
splice into the parent's flex line, so a `<for>` in a row yields row items.

---

## 3. Layout: what the solver does

It is a **custom solver, not Taffy and not a browser**. The subset it implements
is standard flexbox — direction, gap, main-axis distribution, cross-axis
alignment, wrapping, fill-until-crowded, shrink-down-to-content, aspect ratio,
out-of-flow children — and that is the whole list. If a flexbox feature is not in
this section, assume it does not exist rather than assuming it works.

One pass does:

1. **measure** each child's intrinsic size (content-driven);
2. **allocate the main axis** — who gets space, who shrinks;
3. **allocate the cross axis** — placement across, or stretch to fill;
4. **wrap**, if `wrap="auto"`, bucketing children into lines;
5. **place absolute children** against the parent's content box;
6. **finalise**: rects, caches, damage.

### 3.1 Direction, gap, alignment

```
<col gap={8} items="center" justify="between">…</col>
<div class="flex flex-col gap-2 items-center justify-between">…</div>
```

The axis is the *tag*: `<col>` is the vertical main axis, `<row>` the horizontal one.
`<g>` states no axis, so this whole vocabulary is refused on it (see §7.5).

| Prop | Values | Flex equivalent |
| :--- | :--- | :--- |
| `<col>` / `<row>` | the tag itself | `flex-direction: column` / `row` |
| `gap` | px, or a pair `"8 16"` | CSS's `gap` — one value on both axes, or **rows first, then columns** |
| `gap_x` | px | **physical horizontal** gap → `column-gap`, whatever the flow |
| `gap_y` | px | **physical vertical** gap → `row-gap`, whatever the flow |
| `justify` | `start` `center` `end` `between` `around` `evenly` | **main** distribution = `justify-content` |
| `items` | `start` `center` `end` `stretch` `baseline` `baseline(last)` | **cross** alignment = `align-items` |
| `self-align` | the same words | one item's cross alignment = `align-self` |
| `self-justify` | `start` `center` `end` `stretch` | one item's **main** placement inside its share = `justify-self` |
| `self-place` | the four alignments | both per-item axes at once, a default the two axis props override |
| `place` | either vocabulary, one or two words | `place-content` over both axes |
| `wrap` | `auto` `none` | `flex-wrap` |

`baseline` and `baseline(last)` are the two typographic words and the only cross-axis values that
are not a position on the box: they align the *type* inside it, on the first line and the last. A leaf
publishes its baselines from its shaped content, a `<g>` forwards its first in-flow child's, and a box
that publishes none sits on its trailing margin edge. `items="baseline"` on a row of `<g text:fs=…>`
boxes is therefore the mixed-type case, not an edge case.

`self-align` is the one row written on the **child**, not on the container: it overrides the
container's `items=` for that box alone, and an arm that stops holding gives the container its say
back rather than freezing the value it last had. It is also the one row that `FLOW` does not gate, so
`<g self-align="end">` is legal where `<g items="center">` is refused.

```
<row h=120 items="center" gap=12>
    <g w=40 h=40 self-align="start" />
    <g w=40 h=40 />                    // the container's `center`
    <g w=40 h=40 self-align="end" />
</row>
```

Sizing wins over alignment, in both directions: a box that already fills the band has nothing left to
align against, so `h="fill" self-align="end"` is legal and `end` has no visible effect.

`self-justify` is the same row on the other axis, and it is the answer to "one of these buttons goes
on the right" — no spacer `<g w="fill" />` needed. A box that states it **claims its line's
leftover**: the free space of the line is handed to the boxes that asked for it (split evenly when
several did), so their siblings do not move. What the box then does inside that room is the alignment.

```
<row gap=8>
    <Button />                        // stays where the flow put it
    <Button self-justify="end" />    // claims the air and sits at the line's end
</row>
```

Inside a track the share is the **cell**, so `self-justify` places a box that is narrower than its
column without any claiming: a `w=200` box in a `fill` column is 200 wide, at the column's start by
default and at its end with `self-justify="end"`. A `fill` box owns every pixel of its share and
therefore never moves — the same reason `h="fill" self-align="end"` looks ignored.

`self-place` is one word for both axes (`self-place="center"`), written as a *default*:
`self-place=center self-align=end` is "centre along, end across" in either order, because the axis
prop is asked first. One word and not the container's two: a single box distributes nothing between,
so both of its axes take the four alignments — a corner is `self-align` beside `self-justify`.

`justify`/`items` are **flow-relative, not screen-relative** — in a `col`,
`justify="end"` pushes children *down* and `items="center"` centres them *across*.
That is exactly `justify-content`/`align-items`, so the mental model transfers;
the whole spacing family — `gap`, its pair, `gap_x`/`gap_y` — is **physical**, while
`justify`/`items` are flow-relative: the pair does not flip when the container does. For centring
both ways,
`place="center"` is direction-proof. The removed spellings (`align`, `align_h`,
`align_v`) are refused with a hint naming the replacement.

`between` is main-axis only and `stretch` is cross-axis only; each degrades to
`start` on the other axis. `between` with one child, or in a box with no leftover
room (a `fit` box), is identical to `start` — the gap simply becomes 0.

The names are the weak part of this table: one enum serves both axes, so the
cross-axis prop accepts `between` and silently resolves it to `start`. A rename to
`justify` (`justify-content`), `items` (`align-items`) and `place` (both, `align` then
meaning text alignment only) is planned, along with `justify="around"`/`"evenly"`, which
the solver does not have, and `content=` for the lines of a wrapped box.

### 3.1b Shared bands — `share-rows` / `share-cols`

Three cards in a row, and their buttons have to sit on one line whatever their titles do. That is a
fact about the *group*, so it is stated on the member and answered by the container:

```
<row cols=3 gap=12>
    <col share-rows="product"><Title /><Description /><Button /></col>
    <col share-rows="product"><Title /><Description /><Button /></col>
    <col share-rows="product"><Title /><Description /><Button /></col>
</row>
```

Each row of the group takes the tallest row any member has, so every `Button />` starts at the same
`y` — and every card ends up as tall as the tallest, which is what makes the row of cards line up at
the bottom too. Nothing new runs downstream: the resolved extents are handed to each member as if it
had written `rows="40 | 60 | 24"`, so `items` still aligns a child inside its row and `content` still
distributes the stack. A `span` on a member's child counts rows of that list like any other.

The two spellings are **physical**, like `gap_x`/`gap_y`: a `<col>` stacks rows and takes
`share-rows`, a `<row>` stacks columns and takes `share-cols`. Naming the axis the box does not stack
on is an incident and is ignored. A name beside a stated `rows=`/`cols=` is also an incident — the
author who wrote the extents has already answered for that box — and a group of one (a name no
sibling shares) behaves exactly like naming nothing.

### 3.2 Who gets the space

| Child | What it gets |
| :--- | :--- |
| `w="fill"`, `w="fill(2)"` | an **equal share** of what is left after the non-fill children — or `n` shares; in a track, the whole cell |
| `w="fold"` | an equal share too, but with no content floor — it may shrink to nothing |
| `w="auto"` (default) | its content, and a container's `items="stretch"` may fill it |
| `w="fit"` | its content, stated: a stretch leaves it alone |
| `w="fit(min)"` / `w="fit(max)"` | the same content at its narrowest (nothing broken) / its widest (nothing wrapped) |
| `w={320}` | 320, as a *desire*, see 3.3. Inside a **track** it is the width the box takes of its cell |
| `w="50%"` | half the parent's content width |

Two words bound a size without naming a track: `w="min(100%, 600)"` is that size **never above** 600,
and `w="max(30%, 200)"` is it **never below** 200. The two are symmetric, as they are in CSS, so the
pixel operand may sit on either side. The bound must be a **pixel length**: `%` and `fill` have no
value until the space is allocated, and a weighted size that is bounded is `clamp(floor, fill, …)` in
a track. A bound is written onto the same style field `max_w`/`min_w` writes, so a bounded size and
the two props are one box.

**`fit` has three readings.** Content does not have one natural width, so the word can name which one:
`fit(min)` is the narrowest the content can be without breaking (for a run of text, its longest
unbreakable word — the same number the shrink floor uses), `fit` is the size it settles at in the space
it is offered, and `fit(max)` is all of it with nothing wrapping it. A track names the same three
(§3.11), and the engine asks the size which reading it wants (`Size::intrinsic_kind`) rather than
matching on the enum at each site; a container measures the two extra readings only when a track or a
box names one. On an item the words decide *which measurement* the box takes; a box that states a
width is not affected by them, because a stated size beats a content one.

`auto` is the value every box starts from — it is *nobody stated a size* — and `fit` is the same
measurement written on purpose. They part ways in exactly one place: `items="stretch"` fills an
`auto` cross size and leaves a `fit` one at its content size, because `fit` is the author deciding
(§3.4). `w="auto"` is also how an arm gives a stated size back: `if @compact { w="auto" }`.

Three `fill` children split the leftover three ways, and the weight is part of the
size: `w="fill(2)"` takes two shares against `w="fill"`, which is `fill(1)`. One
attribute says the fact — there is no `grow=` beside it. A weight is a whole number
from 1, so `fill(0)` and `fill(2.5)` are refused. `w="50%"` is still how you express
a ratio that is not about leftover space.

**`fill` inside a `fit` parent** is not a cycle and not zero: the fill child asks
for the available width, which drags the fit parent out to that width. The pair
ends up as wide as the room they were given.

When the axis is genuinely unbounded there is no free space to divide, so `fill`
reads its **content** — `Size::resolves_from_content`, the same answer a `fill`
track gives on an indefinite axis. The other two readings are both wrong: zero
loses a box that asked to be as big as it could, and the bound is infinity, which
a parent that measured it would then adopt.

### 3.3 Who shrinks

When the row is too full, every child shrinks **toward its own content floor**.
The floor is the node's min-content size:

| Node | Min-content floor |
| :--- | :--- |
| text, `wrap` | the longest word |
| text, `nowrap` | the whole line — it never shrinks |
| image | its intrinsic pixel width |
| a group | the sum of its children's mains (0 if `clip`) |
| **any node with `clip`** | **0 — it can be squeezed to nothing** |
| `fold` | 0 |

The overflow is taken **in proportion to size**: a 300 px box gives three times what a
100 px box gives, which is CSS's own rule once `flex-shrink` has left the model. There
is no factor to write — `shrink=` is refused with the floor named — because how much
overflow a box takes is decided by how big it is.

Consequences worth internalising:

- `w={320}` is a **starting size, not a guarantee**. Under pressure the box
  shrinks toward its content, and a `clip` box shrinks all the way to 0.
- The real "don't shrink me" is a **floor**: `min_w`/`min_h` is a size the line may
  not cross, so a box that must keep its width states it there (or says `w="fit"`,
  or holds content that cannot shrink: `nowrap` text, a picture). A `clip` on the
  *parent* is the other answer — the row stops dividing and starts overflowing.
- Two knobs adjust it: `min_w`/`min_h` raise the floor and `max_w`/`max_h` cap the
  desire (`min` beats `max` when they cross). There is no `flex-basis` and no
  `order`; per-item cross alignment is `self-align` (§3.1).

### 3.4 Cross axis and stretch

Cross sizing is `fill` → parent's cross size; otherwise the child's own size. The
cross *placement* is `items`. `stretch` grows a child to the parent's cross size
**only when nobody stated one** — an unspecified size is `auto`, and `auto` is the
container's to fill, exactly as `align-items: stretch` treats a box with no
`height`. Any stated size stops it, and `h="fit"` is stated: it says the content
decides, so the stretch has nothing to add (`stretch_fills_the_unstated_size_and_
leaves_a_stated_fit`, `crates/core/riode-core/src/layout/allocate_cross.rs`).

### 3.5 Percentages, and the one place they die

A percentage resolves against the parent's **content box**. If the parent has no
finite size on that axis — an unbounded scroll axis, an intrinsic-only probe — a
percentage collapses to **0**, not to `auto`. Prefer `fill` when you mean "the
whole thing".

### 3.6 `aspect_ratio`

One-directional: it derives **height from width**, never width from height. It
applies only when **height is `fit`** and the width is known: a fixed px, a
percentage, a `fill`, or a `fit` width *inside a track cell* — a cell hands its
child an exact width, and inside one "as wide as the content" and "as wide as
the cell" are the same width. If both sides are set, it is ignored.

What it cannot do is derive a width: a `fit` width *is* the content's, so a box
with no content has no width to divide and stays 0 tall, and an intrinsic
measurement (no cell, no allocated line) has none either. That is the usual reason
"my aspect ratio does nothing" — the fix is to state a width (`w="fill"`) or put
the box in a track.

```
<g w="fill" aspect-ratio="16:9" />
<div class="aspect-video w-full">
```

### 3.7 Margins and padding

```
<g m={16} />          all sides          <div style="margin:16px">
<g mx={16} />         left + right       .mx
<g my={16} />         top + bottom       .my
<g mt={8} mb={12} />  one side each      .mt .mb .ml .mr
<g p={16} px={24} />  same set with `p`  .p .px .py .pt .pr .pb .pl
<g p="10 20" />       vertical 10, horizontal 20  (margin has the same forms)
<g p="8 16 24 32" />  top right bottom left        (one to four values)
```

`p` and `m` take a *box*: one number, or the CSS one-to-four shorthand. Each arity
lowers to the constructor that is that declaration — `Padding::all`,
`Padding::symmetric`, `Padding::sides` — so the precedence rank follows the arity:
`p="10 20"` is an axis declaration and a later `px=` still wins over it, while
`p="8 16 24 32"` states each side and does not.

Both sets exist on `<g>` and on every leaf, and they **merge by precedence, not by
write order**. Each declaration carries how specific it is — `p`/`m` are the broadest,
`px`/`py`/`mx`/`my` next, `pt`/`pl`/... the narrowest — and a more specific side wins
whatever the order, with an equally specific one winning because it came later. Zero is
a value.

```
<g p={16} px={4} />    left/right 4, top/bottom 16   (px is narrower than p)
<g px={4} p={16} />    left/right 4, top/bottom 16   (p is broad, and cannot overwrite px)
<g p={16} px={0} />    left/right 0, top/bottom 16   (0 is a value: it zeroes a side)
<g pt={8} p={16} />    top 8, the other three 16      (a side beats the broad form)
```

That is CSS's own rule, and it means a padding can be built outward-in as well as
inward-out: `p={16} px={0}` is the vertical-only box.

Margins are plain pixel offsets. They **do not collapse** (unlike CSS block
margins), they can be **negative** to pull or overlap, and the shrink floor treats
them as zero, so don't build critical layout on a negative margin.

Padding is **inside** the box: `w={100} p={10}` leaves 80 for the content, while
`w="fit"` grows to `content + 20`. It insets the content, the hit area's content
region and a scroll viewport's clamp, but **not the clip and not the fill** — a
`clip` box clips at its own border box, padding included, so padding never buys you
a gutter between the content and a scrollbar-less edge; use a margin on the children
if you want the content to stop short.

### 3.8 Absolute children

`absolute` takes a child out of the flow, so siblings close up. It is positioned
against **its direct parent's content box** — there is no "nearest positioned
ancestor" hunt, and the parent needs no `relative` flag. Move the node one level
deeper and it pins to a different rectangle.

Offsets come from the six **inset** coordinates — `left`, `right`, `top`, `bottom`, `center-x`,
`center-y` — each of which takes a `Coord`: a number, a handle's edge, or one shifted by a number.

```
<g absolute left={12} top={12} />
<g absolute left={start.right()} right={end.left()} h=2 />
<div class="absolute left-3 top-3">
```

A coordinate is stated **in the parent's content frame**, so `right=90` puts the box's trailing edge
at 90 and `left=10 right=90` is 80 px wide. These are not CSS insets measured in from each edge, and
the difference is load-bearing: a reading (`start.right()`) is a coordinate too, so the two spellings
have to mean the same thing.

`anchor` picks the edge pair and implies `absolute`. **An inset wins its own axis and `anchor`
supplies the axis no inset states** — a specific coordinate beating a default alignment, the way
`self-align` beats `items`:

```
<g absolute anchor="bottom-right" top={10} w=100 />   <!-- bottom-right across, 10 from the top -->
```

With `anchor="center"` a one-sided margin shifts the box by **half** its value, because the centring
maths uses `(m_start − m_end) / 2`:

```
<g absolute anchor="center" mr={20} />    <!-- 10px right of centre -->
<div class="absolute inset-0 m-auto translate-x-[10px]">
```

`anchor` is not a second placement path: it lowers to **one coordinate per axis** (the edge it
positions, with the overflow clamp baked in) and the same ladder resolves it, so `anchor="bottom-right"`
and `right={40}` are one question asked with a default and with a number. A box too big for its parent
with its margins keeps its leading edge on the start margin rather than hanging off both sides.

The ladder per axis, in order: two stated edges derive the extent between them; an edge plus a
centre derives it too (a centre is half the distance to the far edge); a single coordinate keeps the
box's own stated size. `center-x`/`center-y` are the spelling for a centre, and there is no `origin`
prop: the inset's name is which of the box's own edges it moves. An axis an inset states ignores that
box's **margins** on that axis — the coordinate is the answer, and a margin is only the anchor path's
way of nudging one.

A followed coordinate is read out of the tree **being placed** (`Insets::anchors_in` takes a
`place::Reads` reader; `place_absolute` hands it the arena), not out of the published snapshot
— `begin_geometry_frame` clears the snapshot before layout and `publish_geometry` fills it after, so a
snapshot read inside a pass answers `None` for every box. The absolute children of one parent are then
placed in **dependency order** (`layout/placement_order.rs`), so declaration order does not matter: a
box lands after the boxes its coordinates name. Two of them reading each other is a loop — neither is
placed for that pass and one incident names the loop, because a loop has no correct placement and
silence would leave a box standing wherever the last frame happened to put it.

### `within` — keep a box inside a region

`within=` takes a **region**: `impl Into<Boundary>`, where `Boundary` is `Boundary::WINDOW` or a box's
rectangle (`within={panel}` — a bare handle, because the prop takes `Into` rather than `IntoProp`: a
region is a fact about where a box is, not a value that moves). After placement, a box that fits its
region is moved back inside it on any axis it overflowed; a box **wider** than its region keeps its own
coordinate and files one layout incident naming both extents, because pinning it to the leading edge
would look placed.

```
<g position="fixed" w=300 left={x} top={y} within={Boundary::WINDOW} />   <!-- never past the edge -->
<g absolute left={340} top={12} within={panel} />                         <!-- pulled back inside -->
```

The window needs no handle and no `use_window()` hook: a handle is an identity (a generational
`NodeId`, listeners, axes) and the surface has none — it is a rectangle read off the engine each pass,
answering `WINDOW.right()` as a `Coord` in the same vocabulary as `panel.right()`. The clamp lives in
the engine because keeping a box inside a region needs its **measured** extent, which no coordinate
states. A `within=` naming a box is a dependency, so it joins the ordering walk; `WINDOW` names no
member. `within` on a box still in the flow is a macro refusal, the same one the insets get.

`Boundary` rides the prelude with every other prop value an author writes, because
`within={Boundary::WINDOW}` is app code.

**A reading places a box; it never sizes one.** `handle.width()`/`height()` answer an `Extent`, and
`value()` is the number — but no size prop takes an `Extent`, because a box whose width came from
another box's *measured* width feeds a layout result back into the pass that produces it. A one-line
`w={handle.width()}` does not compile; state the number, or let a track size both boxes. The gap is
parked in `roadmap/dsl-deferred.md`.

Two of those are compile errors rather than silent, and `engine/placement.rs` is where: an inset on a
box that is still in the **flow** needs `absolute`/`position="absolute"` on the same tag, and one axis
takes one answer — two coordinates set the extent between them, so a third coordinate or a stated
`w`/`h` beside the pair is refused. A value the macro cannot read (`absolute={sig}`) counts as placed,
because a refusal may only catch a fact.

Absolute children are excluded from the parent's own intrinsic size, so they never
widen or heighten it. They still need a `w`/`h` or they will `fit` onto their content,
unless the insets derive one.

That exclusion is unconditional: there is currently **no** way to anchor a box and
still have its size count towards its parent, so a corner badge cannot make its card
one line taller. The workaround is a spacer sibling. `position="absolute reserve"`
is planned for it.

`x`/`y` are different: a **paint-time translation** composed into the box's
transform. They move the painted box *and* its hit area, and move nothing else —
no reflow, no sibling change. Use them for animation, margins/`anchor` for
placement. Leaves take them too: `<text x="4">` and `<img y="-2">` translate the
painted glyph run / bitmap and its hit area, and (like a box) imply nothing about
`absolute`.

### 3.9 Hiding things: two questions, two props

| You write | Box keeps its space | Paints | Node stays mounted (state, refs, handlers alive) | CSS |
| :--- | :--- | :--- | :--- | :--- |
| `layout-presence="absent"` | no | no | **yes** | `display: none` |
| `visible={false}` | **yes** | no | **yes** | `visibility: hidden` |
| `<if false>…</if>` | no | no | **no** — the subtree is torn down | conditional render |

Whether a box takes room and whether it is drawn are separate questions, and each
has exactly one prop. `absent` answers the first (no footprint) and `visible`
answers the second (no paint), so the pair composes: `absent` keeps state without
taking a slot, and `visible={false}` keeps the slot without drawing into it — a
collapsed panel keeps its scroll offset, its signals and its refs in both cases,
while `<if>` destroys them (the branch's `use_signal`s are gone when it comes back).

`visible={false}` is enforced in the compiler, not the painter: the subtree is skipped
the same way an offscreen one is, so a hidden box costs no draw calls and no glyph
runs. `layout-presence="placeholder"` used to be a third value promising both at once
and delivering neither; it is gone, and the two props above are what replaced it.

### 3.10 `cols` and `rows`: partition by count

`cols` on a `<row>` — and `rows` on a `<col>` — states how many children share a
band. The children are cut into consecutive groups of that many, and each group
lays out as one line. The prop says *how many*, on the axis the tag flows.

| Written | Bands |
| :--- | :--- |
| `cols=3` | three equal tracks (`fill`, weight 1) |
| `cols="200 \| fill"` | two cells per band |
| `cols="repeat(auto, 180)"` | as many 180px tracks as the content box holds |
| `cols="min(25%, 280) \| fill"` | the smaller of a quarter and 280 px, then the rest |

The list states the cells, not just how many. `cols=3` is three equal columns
whatever the children measure; `cols="200 | fill"` is a 200px column beside one
that takes the rest; `fill(2)` takes two shares; `clamp(100, fill, 150)` stops
growing at 150 and the leftover goes to the tracks that can still move. A
weighted track has **no content floor** — a child wider than its track overflows
it rather than widening it, which is why `fit` exists. `fit` is the only size that
reads the children, and it reads the widest one in that column.

`min(a, b)` and `max(a, b)` bound one **length** by another, and both sides re-resolve every pass:
`min(25%, 280)` is a 280 px sidebar on a wide axis and a quarter of it on a narrow one, with no
breakpoint and no observer. They take px, percentages and viewport units only — `fill` and `fit`
already state a size of their own, and `clamp(floor, fill, ceiling)` is the spelling for a *weighted*
track that is bounded. A bound is a length for every other purpose too: it can state the floor of
`repeat(auto, min(180, 25%))`.

`repeat(auto, …)` recomputes from the content box every layout pass — the
container sizes itself, so a `fill` parent of unknown width works and a resize
reflows with no observer. The count is `floor((width + gap) / (minimum + gap))`,
so the repeated track must state a minimum (`repeat(auto, fill)` is refused).

The list is a flow field like `gap`, so it takes an arm: `cols=1 if @wide { cols=2 }`
repartitions the same children on the frame the condition flips, with no rebuild and
no re-mount — the layout drain re-resolves the tracks. `content` and `rows` take one
the same way.

The *other* axis takes the same list, and it sizes the bands: `rows` on a `<row>` (and `cols` on a
`<col>`) is resolved against the container's cross extent, so `rows="240px"` gives every band one
height and `h="fill"` inside a band reads *that* rather than the container. A band past the last
stated track is implicit and content-sized — `rows="40px"` over three bands sizes one. (The
**literal** is the count and a **string** is an expression: `rows=3` is three tracks, `rows="240"` is
one 240 px track — the same reading `w="240"` has, because a bare number inside a track expression is
a length. The two forms are two doors: `TrackList::from(u32)` and `TrackList::from_str`.)
`content=` distributes the bands on both axes, and with a cross list it is the track distribution
itself.

The implicit tracks are sized by `auto-rows` / `auto-cols`, the same tokens read **once**: one track,
not a list, because the number of them is however many bands the children make (`"160 | 80"` and
`repeat(…)` are compile errors here, not silent first entries). They are physical, like
`gap_x`/`gap_y` — `auto-rows` is the vertical size on either tag:

```
<row cols=3 auto-rows=160 gap=12>{products}</row>   // every row 160, filling or not
<col rows=2 auto-cols=240 gap=12>{products}</col>   // every column 240 wide
<row cols=2 auto-rows="clamp(100, fill, 240)">{..}</row>
```

`auto`/`fit` — the two content-sized readings, and `auto` is what nothing written means — is the
band's own content size. A weighted value is a *share*: `auto-rows="fill"` divides what the stated
tracks left over, so two implicit bands in a 400-tall box are 200 each. A `Percent` reads the
container's cross extent. Nothing sizes a single line: `auto-rows` on a `<row>` that neither wraps
nor states a track count has one band, and that band is the container's own height.

`pack="masonry"` keeps the lanes and drops the rows: each item goes into the lane that currently ends
furthest back (ties to the leading lane), so a gallery of unequal cards interlocks instead of leaving
holes under the short ones. The lanes are the same resolved tracks either packing uses — `pack`
decides *where* the next item goes, never how big a lane is — and an item's *cross* size is its own,
because a lane has no band to fill (`h="fill"` reads its content there, as `w="fill"` does on a
`<col>`). `sequential` is the default, and it also covers a statement with no track list: no lanes, so
nothing to choose between. `dense` is the third word: the same cells in the same order, with the
cursor restarted for every item so a cell a wide item skipped is reused (§3.10.1).

The two tags are the same algorithm transposed, and `pack` is physical in the way `cols`/`rows` are:
a `<row>` lays its lanes across the page and grows them **down**, a `<col>` stacks its lanes down the
page and grows them **across**, so the "shortest lane" means the lowest column edge in the first case
and the leftmost row edge in the second.

```
<row cols=3 pack="masonry">{cards}</row>     // three columns, each as tall as it needs
<col rows=2 pack="masonry">{cards}</col>     // two rows, each as wide as it needs
```

One thing it is not: a list and `wrap` are two partitioning rules for one main axis, so a tag that
states both is a compile error. `wrap` cuts a line by measured size and the list cuts it by stated
count, and neither silently overrides the other. A track list needs no `wrap` — a full line already
continues onto the next.

### 3.10.1 Where a box sits: `span` and `at`

A box states its place in its parent's tracks with two props, and both are **physical** — a column is
a column whichever way the container flows:

```
<row cols=3 gap=12>
    <Header span=(3, 1) />              // three columns, one row
    <Sidebar />                         // one cell, placed by the cursor
    <Content span=(2, 1) />             // two columns
</row>

<col rows=3 gap=12>
    <g span=(1, 2) />                   // still read (cols, rows): two *rows* here
</col>
```

`at=(col, row)` is the same pair in coordinates, zero-based and reserved *before* automatic
placement — a pinned cell is never taken by a box that came earlier in the traversal. Either side may
be `_`, which means "placement chooses":

```
<row cols=3 gap=12>
    <g at=(0, 0) span=(2, 1) />
    <g at=(0, 1) />
    <g at=(0, _) />                     // the first column, the next free line
</row>
```

`_` is placement's word and not Rust's, which is why the pair is read at macro time: `span=(2, 1)` and
`at=(0, _)` are tuples whose contents the grammar parses, not expressions the compiler type-checks. A
value the pair does not describe passes through untouched, so `at={coordinate}` hands the setter an
`At` built in Rust.

The rules that make it predictable:

* **Implicit tracks grow across the flow, never along the stated list.** `cols=3` is three columns: a
  span wider than that (`span=(4, 1)`) is trimmed to three and reported, and a coordinate past the
  end is refused. The cross axis is unbounded, so more children than cells simply make more lines.
* **A refused cell is not an overlap.** Two boxes at one cell, or a pinned line with no room, leaves
  the *later* box to the cursor and files one `parse` incident. `absolute` is how a view says "these
  two boxes are on top of each other".
* **A `fit` track reads what lands in it.** A child covering `n` tracks offers `(its own size − the
  gaps inside it) / n` to each track that reads its content, so a spanning box cannot inflate a track
  past its own contribution. The track names *which* reading it wants and the child answers with that
  one: `fit(min)` takes the floor the child would shrink to, `fit` the size it settles at in the room
  the container offered, `fit(max)` the size it would take with the axis unbounded. A stated
  `clamp(<px>, fill, <max>)` floor reads the middle one — a floor is a size, not an end of a
  measurement — and a list that names no end costs one measurement per child, not three
  (`layout/intrinsics.rs`).
* **`pack="dense"` changes what happens to a cell a wide item skipped.** `sequential` walks past it,
  `dense` restarts the cursor for every item so the hole is reused — the `masonry` value is the third
  placement policy and needs lanes.
* **A `wrap`ped flow with no track list has no cells**, so `span`/`at` need `cols=`/`rows=` on the
  parent; without one they are ignored and reported once.

---

## 4. What HTML gets for free and Riode does not

| You expect | Reality |
| :--- | :--- |
| block layout | everything is flex; use `col` for stacking |
| `min-width` / `max-width` | `min_w` / `max_w` / `min_h` / `max_h`, and `w=clamp(280, "fill", 600)` for one value. A bound is part of the division, not a trim: a `w="fill" max_w=150` beside another `fill` in 600 px is 150 + 450, not 300 + 300 with a hole. `min` wins over `max`. `mx="auto"` does not centre |
| `flex-grow` weights | `w="fill(n)"`: the weight is part of the size, not a prop beside it |
| `flex-shrink` | `shrink={0}` refuses to give way; the default is 1. There is no `flex-basis`, no `order` |
| `align-self` | `self-align="end"` on the child, beside the container's `items=` (§3.1) |
| `display: grid` | `cols` / `rows` (§3.10): `<row cols="repeat(auto, 180)">` cuts the children into bands and recomputes the count from the content box every pass, `span=(2, 1)` covers several tracks and `at=(0, _)` pins a coordinate (§3.10.1). There is no `<grid>` tag: the track list on the tag that names the axis *is* the grid |
| `position: sticky` | only through `<scroll sticky={element}>`, which pins one row above the content |
| `position: fixed` | none; use `is_overlay` inside a root-sized box |
| `display: contents` | not needed: `<if>`/`<for>`/`<match>` already add no box |
| `vw` / `vh` / container queries | `use_window_size()` gives the viewport as a live size; there is no `vw` unit and no container query |
| `overflow-x` / `overflow-y` separately | `clip` is both, `clip_x` / `clip_y` are one at a time; `<scroll axis=…>` picks the scroll axis and implies clipping it |
| margin collapsing | does not happen (a feature) |
| `box-sizing` | no box model to get wrong: `w` is the outer box, `p` is inside it |
| RTL, writing modes, vertical text | none; left-to-right, top-to-bottom |
| `z-index: auto` inheritance | `z` is per box; any non-zero `z` makes a stacking level; `is_overlay` clamps above siblings |

---

## 5. Paint: the five layers

A box is not a background+border+shadow; it is up to five paint slots, drawn in
this order. Everything CSS expresses with background/border/shadow/filter lands in
one of them.

| Slot | Drawn | CSS |
| :--- | :--- | :--- |
| `shape` | the outline everything is cut to | `border-radius`, `clip-path` |
| `underlay` | beneath the box | `box-shadow` (outer), glow |
| `surface` | the box, behind the children | `background`, `backdrop-filter` |
| `after_children` | over the children, cut to the outline | `border`, `::after`, sheen, inner shadow |
| `composite` | the finished box as one image | `mix-blend-mode`, `filter`, `opacity` |

```
<g fill="#18181bcc" squircle={16} />
<div class="bg-zinc-900/80 rounded-2xl">

<g surface={[Fill::solid(c), Blur::new(8)]} />
<div class="bg-… backdrop-blur-sm">

<g underlay={Shadow::drop((0, 8), 24, "#00000066")} />
<div class="shadow-[0_8px_24px_#0006]">

<g after-children={Stroke::new(1.0, c)} />
<div class="border border-…">

<g opacity={0.5} blend="multiply" />
<div class="opacity-50 mix-blend-multiply">
```

Values are **lists**: `surface={[Fill::solid(c), Glass::builder().build()]}` paints
one over the other in the order written.

### The stage catalog

These are the paint stages that ship. If a stage is not here, it does not exist —
in particular there is no generic `Effect::…` library.

| Stage | Goes in | What it draws |
| :--- | :--- | :--- |
| `Fill` | any slot | flat colour (`Fill::solid`, and the `fill=` prop) |
| `Glass` | `composite` | frosted/refracting glass, tuned with `glass={{ … }}` |
| `Blur` (`blur=`) | `composite` | blurs the backdrop behind the box, at a sigma in **logical px** (`blur={8}`). It reads the backdrop (`Needs::backdrop(true)`) and paints it *under* the box's own content, so `fill` + `blur` is frosted glass rather than a filter that erases the panel |
| `Shadow` | `underlay`/`after_children` | drop, inset, layered, elevation |
| `Stroke` | `after_children` | a border inside the outline |
| `Opacity` (`opacity=`) | `composite` | multiplies subtree alpha |
| `Blend` (`blend=`) | `composite` | mixes the subtree with what is behind it |
| `Mask` (`mask=`) | — | coverage that cuts the box (`MaskBox`, `MaskEllipse`, `MaskBand`) |
| `RoundedRect`, `Squircle` | `shape` | the outline (usually via `rounded=`/`squircle=`) |

Anything else in a slot is your own `Pass` impl — see §15.

### 5.1 `fill` versus `surface`

Same slot. `fill` is the short spelling: it appends a solid stage to the surface
chain, so if you write both, `surface` is painted first and `fill` on top of it.
Use `fill` for one flat colour, `surface` when you need more than one stage
(glass, blur, two tints).

> **Naming.** This document describes the vocabulary as it is today, so it says
> `surface`, `underlay`, `after_children`, `composite` — engine phase names.
> [`roadmap/dsl.md`](../roadmap/dsl.md) §5 proposes that `fill` absorbs the
> surface slot (one prop per visual concept, and `material` is explicitly *not* the
> name), with `shadow=`, `stroke=`, `outline=`, `blur=` and `opacity=` as named props
> that declare their own phase. When you read a proposal table and see `shadow=`, it
> means the slot this section calls `underlay`.

### 5.2 Shadows, rings, glows

| Want | Where | How |
| :--- | :--- | :--- |
| drop shadow | `underlay` | `Shadow::drop((0, 8), 24, "#00000066")` |
| CSS-shaped shadow | `underlay` | `Shadow::web_like(x, y, blur, spread, color)` |
| CSS-shaped string | `underlay` | `Shadow::from("0 4 12 0 #00000033")` — bare numbers, no `px`, or they parse as 0 |
| inner shadow | `after_children` | `Shadow::web_like(…).inset()` |
| ring / outline | `after_children` | `Stroke::new(2.0, c)` |
| glow | `underlay` | a shadow with no offset and a big blur |
| elevation stack | `underlay` | `Shadow::elevation(8)` / `.drops(&[(0,2,4),(0,8,16)])` |

`Stroke` paints **inside** the outline: the border eats into the box rather than
growing it. An outer ring is a shadow with spread and no offset — there is no
`outline-offset`, and there are no per-side border widths.

`stroke={Stroke::new(w, c)}` and `after-children={Stroke::new(w, c)}` are the same
thing; the prop is a shorthand for the slot.

### 5.2.1 How to write a colour

| Spelling | Alpha? | Notes |
| :--- | :--- | :--- |
| `"#rrggbb"` | no | the safest form |
| `"#rrggbbaa"` | yes | 8 digits, alpha last |
| `"white"`, `"black"`, `"red"`, `"green"`, `"blue"`, `"transparent"` | — | the whole named list |
| `Color::WHITE`, `Color::hex(0x336699)`, `Color::hex_alpha(0x18181B, 0.8)`, `Color::rgba(r, g, b, a)` | yes, on the last two | Rust-side |
| `0x336699` | **no** | a bare integer goes through `Color::hex`, which reads only the low three bytes and forces alpha to 1 |

That last row is a trap: `fill=0x18181BCC` is *not* an 80 % colour — it is read as
`rgb(0x18, 0x1B, 0xCC)` and fully opaque. There is no `#rgb` shorthand either. For
translucency write `"#18181bcc"` or `Color::hex_alpha(0x18181B, 0.8)`.

There is no `#rgb` shorthand and no `rgb()`/`hsl()` function syntax. A bad colour
fails two different ways: as a **prop literal** (`fill="#0006"`) it is a compile
error that lists the accepted forms; as a **Rust string** (`Shadow::drop(…, "#0006")`)
the conversion falls back to magenta in debug builds and transparent in release, so
prefer the literal form where you can.

### 5.3 Corners

| Prop | Unit | Notes |
| :--- | :--- | :--- |
| `rounded` | logical px | one radius, all four corners |
| `squircle` | logical px | superellipse, exponent 4; the radius is **clamped to half the short side**, so `999` is a pill |
| `shape` | any shape stage | the only way to get per-corner radii or a custom exponent |

```
<g shape={Shape::rounded(12.0)} />
<g shape={Shape::corners(4, 16, 4, 16)} />        <!-- tl tr br bl -->
<g shape={Shape::squircle(24.0)} />
<g shape={Shape::superellipse(24.0, 3.0)} />      <!-- radius, exponent -->
```

`Shape::…` builds the container; the individual stage types (`RoundedRect`,
`Squircle`) work too if you need to hold one in a variable.

`rounded`, `squircle` and `superellipse` are mutually exclusive on one box — using
two is a compile error, not a silent override.

### 5.4 Blend, opacity, masking

- A child's `blend` mixes its finished subtree with what is painted **beneath it
  in the same layer** — usually its parent's backdrop, not the window's.
- A parent's `opacity` multiplies its finished subtree afterwards, so a child
  cannot escape it.
- `mask` cuts the box with SDF coverage, built from `MaskBox` (rounded box),
  `MaskEllipse`, `MaskBand` (an angled strip), each with `.feather()`, combined
  with `.union()`, `.intersect()`, `.subtract()`. Not an image and not a path.

### 5.5 Cost

`composite` work (`blend`, `opacity`, `glass`, `mask`, any composite stage) makes
the box its own isolated layer: the subtree renders offscreen, then composites. On
one card that is nothing; on thousands of list rows it is the difference between
one pass and thousands. Put composite effects on the container, not the rows.

`isolate_children` is unrelated to looks: it compiles every child as its own scene
chunk, so a scroll tick replays unchanged rows instead of re-encoding them. It is
a straight win on long or churning lists and a bookkeeping cost on tiny ones; it
never changes pixels.

---

## 6. Reactivity: what re-runs and what freezes

| Written as | Live? |
| :--- | :--- |
| `w={sig}`, `fill={computed}` — any prop | yes, re-applied when its source changes |
| `if cond { … }`, `match expr { … }`, `for x in items { … }` (or their `<if>`/`<match>`/`<for>` tags) | yes, re-evaluated |
| `on:click={…}` handlers | yes, called on the event |
| `if @flag == 2 { col }` conditional props | yes, re-resolved |
| `{expr}` spliced as a **child of a `<g>`** | **no, captured at build** |
| `{expr}` as a **`<text>`'s content** | yes — it is the content prop, so `Computed<String>` stays live |

That row is the one that bites: `{count.get()}` between two boxes is evaluated
once, because a spliced child is an `Element` value, not a binding. The same
expression inside `<text>` is a **prop** (its content), so it does stay live. To
keep a spliced region live, use a prop, or a bare `if cond { … }`, or a keyed
`for x in items { … }`, or a component that takes the signal and re-binds it.

```
<g>{count.get()}</g>                                  <!-- frozen at build -->
<text>{count.map(|n| format!("{n}"))}</text>          <!-- live: it is a prop -->
```

A **component body runs once per mount**. Local variables inside it are constants;
state lives in `use_signal`.

```rust
let count = use_signal(0);           // Copy handle: free to move into any closure
count.set(count.get() + 1);
count.toggle(); count.increment(); count.update(|n| n += 2);
let label = count.map(|n| format!("{n} items"));   // derived, memoised
```

`Signal<T>` is `Copy` — pass it everywhere, no clone dance. There is no
`use_computed`: derive with `.map()` when the value is reused, or build a one-off
prop from a closure with `computed(move || …)`. `Signal::combine` merges handles.

```
let fill = computed(move || if dark.get() { 0x101014 } else { 0xFFFFFF });
<g fill={fill} />
```

**Sharing state between siblings** is plain Rust: create the signal in the parent
and hand the `Copy` handle to each child, either as a `#[component]` argument or
through `<Provider>` when the chain is deep. There is no store and no per-key
subscription — a handle passed down is the whole mechanism.

```
let open = use_signal(false);
<Sidebar open={open} />            // one value, two views, no plumbing
<Main open={open} />
```

### 6.1 Which props cost what

Changing `w`/`h`/`visible`/`layout_presence`/layout props re-measures and
re-lays-out. Changing paint (`fill`, `transform`, `z`, `surface`) only
re-encodes. This split is why animating a colour never causes a reflow.

Rust-side conditionals exist for the layout props: `w_when`, `h_when`, `gap_when`,
`justify_when`, `items_when`, `p_when`, `visible_when`, `z_when`, `transform_when` …
They chain like setters, and the last active condition wins. In `view!` the same thing
is a conditional attribute — `if @vertical == "vertical" { col }` — or a `_when` call
through the builder.

### 6.2 Control flow

```
<if {*on}>… <else>…</else> </if>
<if score.get() >= 90>… <else if score.get() >= 50>…</else> <else>…</else> </if>
```

The header is one Rust expression; `{*on}` is whatever you need to turn a handle
into a `bool`.

```
<for item in items.get() key={.id}>…</for>
<for (index, item) in items.get() key={|i| i.id}>…</for>
```

The header is `<for PATTERN in ITEMS key={…}>` — there is no `each=` — and the
pattern is a plain Rust pattern, so `(index, item)` is how the index arrives.
`key` is a stable identity: with it, a reorder keeps each row's state; without it
the diff falls back to position, so state follows the slot instead of the item.

```
<match {*state.get()}>
    <case Status::Loading>…</case>
    <case Ok(x) if x > 0>…</case>     <!-- `|` alternation and guards work -->
    <case _>…</case>                  <!-- required: this is a real Rust match -->
</match>
```

`items.map(|i| …)` in a component body is just Rust building a `Vec<Element>` once
— splicing it adds children but it never updates. `<for>` is the reactive version.

### 6.3 Exposed values and per-element conditions

`@name={value}` puts a value on the box; `if @name …` switches props on it. This is
a **prop switch on an existing node**, not a branch — the node stays mounted.

```
<col @hovered={hovered.clone()}
 fill={0xFFFFFF}
 if @hovered { fill={0xEEEEEE} }
 if @mode == 3 && !@disabled { gap={8} }>
```

Comparators: `==`, `!=`, `<`, `<=`, `>`, `>=`, combinable with `&&` and `||`.

`@available` is the one *layout* fact an axis carries: the room the parent offered this box, before
its own layout resolved, as `@available.w` / `@available.h`. It is written by the layout pass from the
parent's constraint minus this box's own padding, and only when it changes — so a box nobody has laid
out yet reads **unbounded**, not zero, and `if @available.w < 640.0` is false until a real width
exists. This is what a breakpoint is; reading the box's own resolved width instead would be the
feedback loop the axis exists to avoid.

```
<row cols=4 gap=12 if @available.w < 640.0 { cols=2 }>{items}</row>
```

Two things to know. The literal carries the type (`640.0`, because the axis is `f32`), and the write
lands one frame after the constraint — the offer is a product of the *parent's* pass, so the arm
re-resolves at the top of the next frame and the frame after that settles. A cycle between two boxes
(A's width decides B's height decides A's width) is possible and is reported as an unstable layout
rather than prevented.

### 6.4 Context

```rust
static THEME: Context<Theme> = initContext!();

<Provider grant={THEME.provide(theme_signal)}>…</Provider>
```

A context is read as a **prop value**, not as a function call in a body:

```
<text color={THEME.get().map(|t| t.ink)}>…</text>
```

`THEME.get()` is a marker; it resolves during evaluation against the nearest
`Provider`, so a component body (which has no node yet) cannot read it eagerly.
`Context::get_or(default)` supplies a fallback.

**Design tokens are this, not a theming system.** There is no `Theme`, no
`ThemeExt`, no token table and no light/dark switch — a context holding a plain
struct is the whole recipe, and the reason is that a real theming story (variant
selection, per-widget resolution, an editor for the tokens) needs component
properties underneath it, which is its own epic.

```rust
static TOKENS: Context<Tokens> = initContext!();

#[derive(Clone, Copy)]
struct Tokens { ink: Color, muted: Color, accent: Color }

const GAP: f32 = 12.0;   // a number is not a prop: spacing tokens are constants

#[component]
fn App_() -> impl IntoElement {
    let tokens = use_signal(Tokens {
        ink: Color::hex(0xF4F4F5), muted: Color::hex(0x9CA3AF),
        accent: Color::hex(0x6366F1),
    });
    view! {
        <Provider grant={TOKENS.provide(tokens)}>
            <col gap={GAP} fill={TOKENS.get().map(|t| t.accent)}>
                <text fs={14} text-color={TOKENS.get().map(|t| t.ink)}>"themed"</text>
            </col>
        </Provider>
    }
}
```

Three things to notice, and the third is the limit of the recipe:

- The provided value is a `Signal`, so writing it (a theme switch, a density
  setting) re-runs exactly the props that read it through `.map()`.
- Every read is a **marker bound to a prop**, so a token reaches a leaf without any
  component threading it through its parameters — that is the whole point, and it
  is why the read is `.map()` and not a function call: a component body has no node
  and cannot read a marker eagerly.
- A **number** prop (`gap`, `p`, `w`, `s`, `lh`) takes a number, not a prop, so a
  token that is a length cannot ride the context. It is a `const`, or a value you
  write at build time; a *live* length is a size prop fed an `f32` signal
  (`w={width}` — `IntoProp<Sizing>` is implemented for `Signal<f32>`,
  `Computed<f32>`, `f32` and `Sizing`) or a conditional setter
  (`gap_when(move || dense.get(), 8.0)`). Do not expect
  `gap={TOKENS.get().map(|t| t.gap)}` to compile: `gap`/`s`/`lh` take a `Px` and
  `p`/`m` take `impl Into<Padding>`/`Into<Margin>`, all of which are numbers, not
  props.

### 6.5 Effects

`use_signal_keyed("name", initial)` is the same as `use_signal`, but its identity is
a `&'static str` instead of the call order. Reach for it when a component's hooks
sit behind a branch and the usual "nth hook in the body" address could shift.

```rust
use_effect(move || {              // after mount, and when its reads change
    let id = start_timer();
    move || stop_timer(id)        // returned closure runs on teardown
});
use_interval(1.0 / 60.0, move || tick());
let blink = use_interval_toggle(0.5);   // Signal<bool> that flips every 0.5 s
use_timeout(0.3, move || close());
use_effect_post_layout(move |dt| { /* after layout, with frame delta */ });
```

For async work, `use_async(move || fetch()) -> Signal<AsyncValue<T>>` gives the
pending/ready/error states so a view can branch on them. `spawn_task(work, apply)`
is the lower-level form when you want to decide where the result lands;
`pump_tasks(&runtime)` is what drains them on the UI thread. `batch(&runtime, || …)`
coalesces several writes into one redraw instead of one per `set`.

---

## 7. Pointer, keyboard, focus

```
<g on:click={|info: &ClickInfo| go(info)} />
```

| Handler | Payload |
| :--- | :--- |
| `on:click` | `ClickInfo { position, click_count }` |
| `on:pointer-down` | `PointerEvent { position, button, phase, click_count, shift, alt, ctrl, meta }` |
| `on:pointer-up` | `PointerEvent` |
| `on:pointer-move` | `PointerEvent` |
| `on:pointer-enter` | `HoverInfo { position }` |
| `on:pointer-leave` | `HoverInfo` |
| `on:wheel` | `WheelInfo { position, delta_x, delta_y, … }` |
| `on:drag-start` | `DragInfo { position, delta, velocity, held }` |
| `on:drag-step` | `DragInfo` |
| `on:drag-end` | `DragInfo` |
| `on:key` | `KeyEvent { code, shift, alt, ctrl, meta, repeat }` |

One prop per event, and the handler's **return type** decides whether it continues:
return nothing and the event bubbles (`()` converts to `Propagation::Bubble`),
return `Propagation::Stop` and the walk ends there. There are no `_handled` twins —
`on:click_handled` was the same event under a second name, chosen before a return
type could say it.

`on:` is a **namespace**, not a prefix: the name splits at the colon into
namespace and member (`on` + `pointer_down`), and the namespace owns its members —
`schema/namespace.rs` declares them for the engine, and a component declares its
own with `#[props(default_namespace = "on")]` + `#[expand] on: Listener` (see §1).
`on:pointer-down` and `on:pointer_down` are one member; `ref={…}` is stored as
`bind_ref`. The kebab spelling is the canonical one, and the colon is what makes a
namespace a first-class name rather than a string prefix.

Stopping is the pointed case — a card whose inner chip should not also fire the
card's click:

```rust
<g on:pointer-down={move |_e: &PointerEvent| { chip.set(true); Propagation::Stop }} />
<g on:pointer-down={move |_e: &PointerEvent| card.set(true)} />
```

`hit_test` decides whether a box can be hit at all: `"auto"` (default — only
where it has a handler), `"opaque"` (swallows every click, for modal backdrops),
`"passthrough"` (invisible to the pointer).

`cursor="pointer"` asks for a pointer shape while the mouse is over the box, and it
inherits: `default`, `pointer`, `text`, `crosshair`, `move`, `grab`, `grabbing`,
`not_allowed`, `wait`, `progress`, `help`, `zoom_in`, `zoom_out`, `all_scroll`,
`resize_ew`, `resize_ns`, `resize_nwse`, `resize_nesw`, `copy`. An undeclared box
keeps the engine's own rule — I-beam over selectable text, arrow elsewhere — so
declaring one only overrides where you say it.

**Hover, active and focus are not pseudo-classes.** They are signals:

```
<g on:pointer-enter={move |_| hov.set(true)}
   on:pointer-leave={move |_| hov.set(false)}
   fill={hov.map(|h| if h { 0xEEEEEE } else { 0xFFFFFF })} />
```

**Focus and the keyboard live in `riode-input`**, not in the elements:

```rust
let input = use_input();                                  // once, at the root
let on_activate = Rc::new(move || save()) as Rc<dyn Fn()>;
view! {
    <g w="fill" h="fill" on:key={input.key_handler()}>
        <Focusable input={input.clone()} name="save" on_activate={on_activate}>
            <text>"Save"</text>
        </Focusable>
    </g>
}
```

Out of the box the controller already answers Tab (next stop), Shift+Tab (previous),
Enter and Space (activate) — all as ordinary keymap bindings, so an app can rebind
them with `input.bind("Ctrl+N", "focus-next", …)` without touching the
focus code. Held Tab repeats on purpose: crossing a long form is the feature.

The ring is themeable: `input.set_theme(FocusTheme { accent, contrast, width })`,
or `FocusTheme::plain(color)` for a single-colour ring.

`Focusable` registers a tab stop, routes press and Enter/Space, and paints a focus
ring (`focus_wash`). Its props: `input`, `name` (a stable `&'static str`
identity), `tab_index`, `on_activate`, `scrollers` (scroll views Tab should reveal
through), `scope` (which focus scope it belongs to — declared, not inherited).
`on_activate` is `Option<Rc<dyn Fn()>>`, so pass an `Rc<dyn Fn()>`, not a bare
closure.

Keys are not handled by `Focusable`: the controller's root handler owns
Tab/Shift+Tab/Enter/Space, which is why `on:key={input.key_handler()}` goes
on the root. A `on_key` handler elsewhere only sees what reaches it.

**Dragging has a builder.** Wiring `on:pointer-down` + `on:drag-step` +
`on:drag-end` by hand is the long way; `Drag` does the state for you:

```rust
let at = use_gesture();                       // Signal<Option<Point>>, None when not held
view! {
    <g w={80} h={80} attach={Drag::start(at).step(|d| log(d.velocity)).end(|d| snap())} />
}
```

`Drag::start(signal)` tracks the pointer into that signal and clears it on release.
`.grab(f)` fires on press, `.step(f)`, `.end(f)` on the `DragInfo`s. It is attached
with `attach=`, not with a prop — `attach` takes any `Behavior`, and `Drag` is the
only one the elements crate ships, so a custom gesture is `impl Behavior for
MyThing { fn attach(self, row: GroupElement) -> GroupElement { … } }` and then
`attach={MyThing}`.

`use_gesture()` and `use_flip()` are the two reactive helpers; §11 covers `use_flip`.

### 7.1 Typed events

Every event above is a built-in type with its own attribute. Anything else rides the **typed**
channel, and the type is the channel — no string name, no registry:

```rust
#[derive(Clone)]
struct TaskDone { id: u32 }

let board = use_ref();
let done = board.subscribe::<TaskDone>();   // EventStream<TaskDone>
view! {
    <col bind-ref={board}>…</col>
}
```

| Call | Does |
| :--- | :--- |
| `subscribe::<T>()` | an `EventStream<T>`: `count()`, `latest()`, `epoch()` (count as a `Signal`), `on(f)` |
| `on::<T>(f)` | intercepts; `f: Fn(&T) -> Propagation`, `Stop` claims the event |
| `emit(event)` | emits **up** from this element; returns whether it was queued |

The rules are the tree's:

1. **Up is the parent chain.** Emitted on this element or any descendant → reaches it; a sibling's
   does not. A subscription describes a subtree, not the page.
2. **`subscribe` observes, `on` intercepts.** A stream always bubbles; `Stop` ends the walk *and*
   suppresses the element's own handler for that dispatch.
3. **`emit` is queued**, delivered by the frame after the dispatch that queued it — so emitting from
   a handler or a listener is an "after this", never a re-entrant walk. The frame drains up to four
   rounds of listener-emits before it stops, so a cycle cannot hang it.

**Keys are a typed event too.** `KeyEvent` is `'static` and `Clone`, so `subscribe::<KeyEvent>()` is
the same call, and the typed walk runs *before* the handler chain: a listener on an ancestor can
claim a key before any `on:key` reaches it. That is also why a scroller no longer swallows
keys — see §8.

**Every event rides the channel, not just keys and customs.** The typed walk runs first on each
dispatch, and only what it leaves unconsumed reaches the handler slots:

| Dispatch | Typed event offered | Slot it pre-empts with `Stop` |
| :--- | :--- | :--- |
| press | `PointerEvent` (`PointerPhase::Down`) | `on:pointer-down` |
| release | `PointerEvent` (`Up`), then `ClickInfo` | `on:pointer-up`, `on:click` |
| move | `PointerEvent` (`Move`) | `on:pointer-move` |
| drag | `DragInfo` — started / step / ended | `on:drag-start`, `on:drag-step`, `on:drag-end` |
| wheel | `WheelInfo` (with `ScrollPhase`) | the viewport's wheel handling |
| hover | `HoverInfo` on the node entered | `on:pointer-enter` / `on:pointer-leave` |
| key | `KeyEvent` | `on:key` |

There is no separate `MouseDown`/`MouseUp` type: mousedown *is* `PointerEvent` with phase `Down`,
which is why `subscribe::<PointerEvent>()` sees the whole press-drag-release run and a listener filters
on `phase`. A press is `pointer_down` + `pointer_up` + `pointer_move` in one type, the way the platform
reports it.

**A subscription is enough to be a target.** A node with typed listeners installed absorbs the pointer
even with no handler slot filled, so `ref.subscribe::<ClickInfo>()` works on any box — including a
leaf. `ref=` binds leaves and containers alike: `bind_ref` installs the node id *and* the listener
table, and `<text ref={r}>`, `<img ref={r}>`, `<svg ref={r}>` and `<vec ref={r}>` all take the same
attribute as `<g>`.

`ElementRef::emit` on an unbound handle returns `false` and drops the event; an emission whose origin
unmounted before the drain is dropped too. An event is a fact about a live tree, not a message to
remember.

There is no `<input>` tag, but text entry is not missing: an **editable `<text>`**
run takes typing, Enter, Backspace/Delete, IME composition and paste, and reports
every change through `on_input`. §9.1 is the whole story.

---

## 8. Scrolling

The viewport is a tag. `<scroll axis="vertical">` states the axis, and `into_def`
finalizes everything that follows from it: `clip` on both axes, the scrollable flag,
the default preload band, and the content's main direction. `into_element` then assembles
the machine that axis implies — the two channels, the clamps, the fling, the rubber band,
the thumbs, the keys and the snap. One tag, one node, one surface: there is no second name
for a viewport.

```rust
<scroll axis="vertical" w="fill" h={400}>
    <col gap={8} scroll-offset-y={offset}>{rows}</col>
</scroll>
```

The viewport words, and what each one does **not** do:

| Attribute | What it actually does |
| :--- | :--- |
| `axis` | **required** on `<scroll>` — `"vertical"`, `"horizontal"`, `"both"` or `"none"`. It is the scroll axis *and* the content's main axis, so one word decides clip, viewport mode, band default and flow. `both` flows vertically (a page pans sideways); `none` clips like `overflow: hidden` and is not scrollable |
| `overscroll={px}` | the preload band kept encoded beyond each edge, so scrolling replays retained chunks instead of re-encoding entering rows. Explicit pixels; `0` means viewport-only |
| `scroll-offset-x={sig}` / `scroll-offset-y={sig}` | the live translation itself, and **not** a viewport word: it is `Transform::from_translation(-x, -y)` composed into the paint transform, so any box may use it. Put it on the content child of the viewport |

`axis`, `overscroll` and `scrollable` are refused on `<g>`/`<col>`/`<row>`, and `scroll=`
is gone (`use axis= on <scroll>`). That is T0.9 closed by construction: the old
`scrollable` hint implied its neighbours from a setter, and a *static* `scroll=` never
ran `finalize_scroll` at all — it was inert, which is why the viewport builder had to
spell `col`/`row` conditionally.

`scroll_offset_x`/`scroll_offset_y` are the *hand-rolled* door: a signal you move, put on the
content child of a viewport. The tag's own machinery is the one below.

```rust
let sc = use_scroll(0.0);
view! {
    <scroll axis="y" w="fill" h={320} handle={sc.clone()} sticky={header}>
        {rows}
    </scroll>
}
```

| viewport-only attribute | Meaning |
| :--- | :--- |
| `axis` | **required** to be a viewport — `"y"`/`"vertical"`, `"x"`/`"horizontal"`, `"both"`, `"none"`. One settling clamp and one thumb per enabled channel |
| `handle` | your `ScrollHandle`; omit and it makes its own |
| `offset` / `offsets` | drive the moving channel (`offsets=(x, y)` for both) yourself |
| `on:scroll` | callback with `ScrollOffsets { x, y }` — one call carries both channels |
| `sticky` | one element pinned above the content |
| `scrollbar` | `"auto"` (the default) / `"overlay"` / `"always"` / `"hidden"` |
| `thumb-fill` | the thumb's paint chain |
| `track-click` | `"page"` (default) or `"spot"`: what a click in the strip beside the thumb does. Alt/Option inverts it |
| `no-bounce` | takes the rubber band away — a bare flag |
| `no-keybinds` | registers no key table, so every key bubbles — a bare flag |
| `snap` / `snap-offset` | `"none"` / `"start"` / `"end"` / `"center"`, and the padding it is measured from |
| `overscroll` | preload band in px (default 512) |

The box vocabulary is still the box's: `w`, `h`, `p`, `gap`, `fill`, `text:color`, `role` and
`if @hovered { … }` mean on a viewport what they mean anywhere else. The flow words (`gap`,
`justify`, `items`, `place`) describe how the *content* flows — the content is one group inside the
box — while paint, run style and the accessibility record are the viewport's own.

The viewport's own gestures are the viewport's: `on:wheel`, `on:drag-*`, `on:key` and `on:click`
are refused on `<scroll>`, because the assembly writes those slots and a call-site handler would be
overwritten in silence. State one on a box *inside* the viewport (a child's handler runs first and
its propagation decides whether the viewport still sees the event), and observe the result with
`on:scroll`.

The viewport **publishes where it is looking** to its whole subtree as a `ScrollArea`
(`visible`, `viewport`, `offset`, `max`, `reveal`, `scroll_to`). A descendant reads it with
`scroll_area()`, which is a prop marker resolved against the nearest enclosing viewport — no handle is
threaded through components any more. Windowed lists and sheets are *app code* on top of it:
`ScrollTrack` (a default size plus sparse overrides, `O(log k)` both directions, f64) plus
`ScrollWindow` (`rows` / `columns` / `cells`, `.span(..)` / `.overscan(n)` / `.grow(Grow::Page)`, and
`segment(|row, col| …)` which materialises cells at drain time). The box a window sizes *is* the
extent: the viewport measures it and derives `max`. Worked example:
`examples/scroll_demo/windowed.rs`. `snap` settles every enabled channel, and `on_scroll` reports the
pair.

Wheel gestures carry a phase (`Started`, `Moved`, `Ended`, `Cancelled`): the bridge no longer drops
either the phase or a zero-delta `Ended`, so a viewport can tell a fresh two-finger streak from the
tail of the last one. `Started` rebases the aim on the live offset; `Ended` carries no intent and
bubbles. Momentum stays the platform's — it arrives as further `Moved` deltas, so the engine does not
synthesize a second one.

`ScrollHandle`: two channels, `x` and `y` (`ScrollAxisChannel`), each with its own
`offset`/`max`/`velocity` signals and motion. The handle's own `scroll_to`, `scroll_by`,
`scroll_to_index`, `scroll_into_view`, `animate_to` (glides, retargetable), `crawl`,
`stop`, `is_animating`, `viewport_rect`, `offset()`, `max()`, `velocity()` and `axis()`
speak for the **leading** channel — vertical when the viewport moves vertically — so
one-axis code keeps its meaning; `scroll_to_xy(x, y)` and `reveal` move both.

Input is two-channel end to end: a wheel uses `delta_x` **and** `delta_y`, a drag pans
both offsets in one gesture (no cross-axis veto), and the keys are Chrome's map —
↑/↓ for y, ←/→ for x when that axis moves, Page/Space/Home/End for the leading channel.
A channel that is pinned, empty, or absent bubbles the event instead of eating it, and a
key the viewport does not scroll with bubbles too, so typing and app shortcuts work
inside a scroller.

### 8.1 Scroll into view

Focus does this for you. A focused element is revealed on the frame after layout, through a
registered chain of scrollers, and the rules are worth knowing because they are what makes
Tab usable in a nested list:

| Rule | Behaviour |
| :--- | :--- |
| when | after layout, never at build time — `max` and the viewport rect are only final then |
| how far | the minimum distance, with a `scroll-margin` band (8 px) so the target is not flush against the edge |
| a target taller than the viewport | its start is aligned instead of centring something that cannot fit |
| nested scrollers | one per frame, innermost first, then outward up to 8 levels |
| motion | a spring, retargeted rather than restarted, so holding Tab glides |
| your wheel or drag mid-flight | the smooth scroll is cancelled: the user wins |
| reduced motion | instant jump |
| virtual list | the row is materialised first (`scroll_to_index`), then revealed |

The chain is **registered, not discovered**: `Focusable::scrollers([inner, outer])` takes
the handles of the containers that wrap it, nearest first. There is no ambient lookup — a
descendant cannot find a scroller it was not told about.

For a reveal that is *not* a focus change (a filter re-ran, a search jumped), call
`ScrollHandle::reveal(rect, margin, smooth)` yourself with `ref.rect()`. The margin and the
reduced-motion decision are then yours to repeat, which is why
`use_input().reveal(&ref)` is planned.

For a long list, build a `ScrollWindow::rows(scroll_area().evaluate(), ScrollTrack::uniform(h))`,
bind its `height()` onto the content box, and hand its `segment(|i, _| …)` to
`child_segments`. Only the visible window plus `overscan` is ever built, and the extent is whatever
the box states.

There is **no scroll snapping**. `animate_to` and the reveal spring are the smooth scrolls.

---

## 9. Text

```
<text fs={16} fw={700} color="#ffffff">"Title"</text>
<span class="text-base font-bold text-white">Title</span>

<text fs={14} lh="1.4" align="center" wrap="balance">…</text>
<p class="text-sm leading-snug text-center text-balance">…</p>

<text max_lines={2} overflow="ellipsis">…</text>
<p class="line-clamp-2">…</p>
```

| Prop | CSS | Notes |
| :--- | :--- | :--- |
| `s` | `font-size` | px |
| `weight` | `font-weight` | 100–900 |
| `font_family` | `font-family` | resolved against loaded fonts |
| `color` | `color` | hex, `"#rrggbb"`, named, `Color` |
| `lh` | `line-height` | `"1.5"`/`"120%"` multiple, `"24px"` absolute |
| `align` | `text-align` | `start` `center` `end` `justify` |
| `wrap` | `text-wrap` | `wrap` `nowrap` `balance` |
| `overflow` | `text-overflow` | `clip` `ellipsis` |
| `max_lines` | `-webkit-line-clamp` | |
| `decoration` | `text-decoration` | `underline`, `line-through`, `overline`, join with `\|` |
| `selectable` | `user-select:text` | drag-select, Ctrl+C |
| `selection_fill` | `::selection` | highlight chain |
| `caret_fill` | `caret-color` | paints the caret of a `selectable` or `editable` run |
| `editable` | `contenteditable` | see below |
| `on_input` | `oninput` | called with the new content after every edit |
| `blend` | `mix-blend-mode` | |

### 9.1 Editable text is the input element

There is no `<input>`, but there **is** an input: a `<text>` with `editable`. The
leaf owns the caret and the text; you mirror the result through `on_input`.

```rust
let value = use_signal(String::from("click and type"));
let sink = value.clone();
view! {
    <text fs={14} lh={20.0} w="fill"
          editable caret_fill={caret_ink()}
          on_input={move |next: &str| sink.set(next.to_string())}>
        {value.get()}
    </text>
}
```

What the run handles by itself, with no code from you:

- **Typing** — including `KeyCode::Text`, so multi-character input from a
  platform event is one edit, not one per grapheme.
- **Enter** — inserts `\n`. It is a single run with an internal line break, not a
  one-line field, so a multi-line composer is the same element.
- **Backspace / Delete** — selection-aware, and grapheme-aware at a collapsed
  caret, so a combining sequence never comes apart.
- **IME composition** — preedit text is written into the content inline and the
  leaf remembers the range it covers. Selection, caret geometry, hit testing and
  copy therefore keep speaking content offsets, with no display string and no
  mapping. The trade is that `content()` includes uncommitted text during a
  composition — which is what is on screen.
- **Paste, copy, and arrows/word-edges/select-all** — the router sends every
  non-edit key to the focused leaf as content navigation, and Ctrl/Cmd+C/V to the
  clipboard.

`editable` implies `selectable` (a caret needs a span). Clicking the run places
the caret; nothing else is required to focus it. What you still own: the visual
box around it (a `<g>` with a fill and padding), a placeholder when the value is
empty, and whatever `on_input` writes back to.

Note this is a **leaf capability**, not a widget: there is no `Input` component
with validation, masking, or a form protocol. Those are yours to compose.

`color={expr}` and `fw={expr}` take a runtime value, so a live colour needs no
extra machinery; the named form is `text_color` (a `TextViewProp`, exported from the
prelude) when you want to route the colour through `prop::<text_color>` the way a
library would.

**Nothing is inherited.** Defaults: 14px, weight 400, white, wrap, clip. What a run
*can* say about its own typography: `ls=` (letter spacing, a `LetterSpacing`: number =
px, `em`-relative, or `normal`), `italic=`, `variations={Variations::new().weight(…)}`
(the variable-font axes, which is how weight/optical size/slant are really asked for),
`features="smcp, tabular-nums"` (OpenType feature tags), and `tint` for a baked icon.
There is no `text-shadow` yet — legibility over a busy image means a blurred copy of
the run painted by you (`text-shadow=` landed with `GlyphShadow`; see the Text page).

Fonts: an Inter variable face is embedded and always available;
`font_family("…")` picks another once you load it with `load_font(bytes)` or
`load_font_file(path)` at startup.

---

## 10. Pictures and icons

```
<img src="assets/photo.jpg" w="fill" />
<img class="w-full" src="photo.jpg">

<img src="assets/a.png" fit="contain" w={64} h={64} />
<img class="h-16 w-16 object-contain" src="a.png">

<svg src="assets/icon.svg" />
<img src="icon.svg">
```

| Prop | CSS | Notes |
| :--- | :--- | :--- |
| `src` | `src` | a path literal, baked at build time |
| `fit` | `object-fit` | `cover` (default for `<img>`), `contain` (default for `<svg>`), `center-crop`, `fill`, `none` |

With neither `w` nor `h`, a picture takes its intrinsic pixel size; with only `w`,
its height follows its proportions. An `<svg>` is a picture of an icon — you cannot
recolour a single path, and there is no inline vector mode: the markup must live in a
file and be named by `src=` (writing `<svg><path …/></svg>` in a view does not
compile yet; `roadmap/dsl.md` T4.1 designs it). A baked icon is recoloured as a whole
with `tint=`, which multiplies the bitmap it was baked into.

**A literal `src=` is baked at compile time, at the size you declared.** `view!`
turns `src="icon.svg"` into a rasterized bitmap; `.svg` is rasterized at the
element's literal `w` and `h` (or its natural size when either is missing), and any
other extension is decoded and resampled. Two consequences:

- The asset must exist at build time, and changing it needs a rebuild. There is no
  network fetch, no lazy loading, no cache key.
- A **missing** asset is a compile *warning*, not an error: the element becomes a
  **magenta** block sized to what you asked for (transparent in a release build, so
  magenta can never ship as a paint). An icon that silently stops appearing is
  usually a path typo and a warning you did not read.
- **An icon baked at 24px and stretched to 96px is a blurry icon.** Bake at the
  largest size you will ever draw it, or use `fit` with an intrinsic-size element.

The explicit forms, when you want to pick the resolution by hand:

```rust
let icon = include_svg!("assets/icon.svg", 96, 96);   // rasterize at 96
let photo = include_image!("assets/photo.jpg", 512, 512);
```

A **runtime** image is `ImageSource { width, height, data }` — raw RGBA8:

```rust
let src = ImageSource::from_rgba8(w, h, rgba_bytes);   // you decode, the engine paints
view! { <img src={src} w={w} h={h} /> }
```

So "images from the network" is: fetch and decode wherever you like, hand the pixels
over. Everything stays synchronous and local to the paint; there is no loader in the
DSL.

Leaf placement props: `w` `h` `aspect_ratio` `absolute` `anchor` `m` `mx` `my` `x` `y`
`z` `padding` `key`. Paint props: `clip` (cut to the leaf's own box, same meaning as on
a `<g>`), `mask={Mask::…}` and `paint={…}` — the last two carry a paint bundle, which is
how a leaf gets rounded corners: the bundle names the stage, and asking for one also
asks for the isolated layer it runs on. There is no `rounded=` shorthand on a leaf,
because a number cannot say *which* stage it means:

```rust
let rounded = LayerPaint { shape: Some(Shape::rounded(12.0)), ..Default::default() };
view! { <img src="a.png" w={64} h={64} paint={rounded} /> }
```

or clip a parent `<g>` and let the group carry the corner.

---

## 11. Motion

Springs and transitions are hooks, not CSS transitions.

```rust
let t = use_transition(Transition::spring(Spring::snappy()), target_signal);
// t is a Signal<f32>; use it in any prop
```

| Tool | What it does |
| :--- | :--- |
| `Spring::snappy()` / `bouncy()` / `smooth()` / `Spring::new(k, c, m)` / `.with_velocity(v)` | spring feel |
| `Transition::ease(duration, Ease::…)` / `Transition::spring(spring)` | a value transition |
| `use_transition(transition, target)` | `Signal<f32>` following the target |
| `use_playback(transition, from, to)` | `(Signal<f32>, ControllerHandle)` to drive |
| `use_flip(ref, trigger, spring)` | layout-shift animation; returns a `Signal<Transform>` |
| `use_follow(ref, centre, grab_dy)` | a box that trails a target |
| `Drag::start(sig).grab(…).step(…).end(…)` | drag with velocity handoff |
| `use_gesture()` | `Signal<Option<Point>>` of the pointer |
| `use_frame_clock()` | frame time, for hand-rolled animation |

`x`/`y` are the cheap translate channel; `transform` is the full matrix; `w`/`h`/
`fill` are animatable but re-layout — animate transform or paint unless you
actually need to resize.

---

## 11.5 Portals: content that lands elsewhere

`<portal on={handle}>` renders its children into an element bound to the same
`PortalRef` with `ref={…}`, instead of where they are written. The anchor is
an ordinary, **childless** group; the portaled children become *its* children
for layout, paint and hits, while their signals, effects and hooks stay in the
scope that wrote them.

```rust
let layer = use_portal();

view! {
    <col w="fill" h="fill">
        <card_with_a_clipped_row />        // declares <portal on={layer.clone()}>
        <g absolute x={0.0} y={0.0} ref={layer} />   // where it lands
    </col>
}
```

Five rules, all enforced:

1. **The anchor owns the child list.** A group that declares `ref={portal}`
   *and* children binds no portal: the log says so and the content never
   mounts. Give the portal a dedicated childless `<g>`.
2. **One `<portal>` per anchor.** A second live portal on the same handle, or
   an anchor that ends up inside its own content, is refused with one console
   error (no panic): the rival renders nothing, the first owner keeps the
   anchor, and the surrounding tree is untouched.
3. **A portal's content dies with the portal.** `<if>`/`<for>` unmounting the
   `<portal>` detaches its content on the next drain, through the anchor's
   child diff — so `exit=` on the portaled box still runs and is purged when it
   lands; the marker itself has no exit, so `presence=` on the surrounding
   `<if>` animates nothing. The registry
   keeps a mounted portal's handle alive, so the last `on={handle}` may be the
   last reference you hold — but *nothing* else keeps an unmounted handle, so
   `use_portal()` remains the way to make one that outlives a single frame.
4. **`mount` is the imperative half.** `handle.mount(view! { … })` takes
   anything `IntoElement`, and composes with a declared `<portal>` on the same
   handle (one owner, two writers). `mount` before the anchor exists buffers
   until the first bind — and if nothing binds for ~120 drains the engine says
   so once, instead of buffering forever in silence. `replace(vec)` diffs by
   key; `unmount()` clears.
5. **Move the handle with context, not props.** `Context<PortalRef>` is a
   normal context; the carrier is `Signal<PortalRef>`, and the reader declares
   `Prop<PortalRef>` and calls `.evaluate()` in its body — a `Ctx<T>` is not a
   `T`, and a component argument's setter takes `From<Ctx<T>>` only into
   `Prop<T>`.

Positioning: content is authored in the *anchor's* coordinate space, so an
absolute `x`/`y` inside the portal is relative to the anchor, not the trigger.

---

## 12. App, build, debug, test

```rust
App::config()
    .title("Riode")
    .size(1200, 800)
    .background(0x101014)
    .resizable(true)                 // default
    .font("Inter", include_bytes!("path/to/font.ttf"))
    .fps_limit(FpsLimit::Auto)       // or a cap
    .hot_reload(true)                // default in debug builds
    .dev_console(DevConsole::Normal) // default in debug builds
    .parse_cli()                     // --width --height --fps --uncapped
    .run(Page);
```

`.parse_cli()` reads `--width`, `--height`, `--fps`, `--uncapped`, which is how the
examples are driven from a shell. `.extension(impl AppExtension)` and
`.backend_factory(…)` are the hooks for adding platform or renderer behaviour.

Build and run through devenv (`direnv exec . cargo run -p <example>`). Hot reload
is on by default in debug builds (`--no-hot` or `.hot_reload(false)` turns it off):
a watcher rebuilds the example as a dynamic library and swaps the component body
in place, keeping runtime state. So the loop for a view tweak is one incremental
cargo build of that example crate — I have not measured it on this machine, and it
is dominated by whatever in the crate graph changed. Targets: Wayland, Windows,
macOS, iOS, Android — no web or wasm. All layout is logical pixels; the window's
scale factor is applied by the platform layer.

Debugging:

| Need | How |
| :--- | :--- |
| where did a box land | `NodeQuery::flow_rect(key)` / `render_rect` / `absolute_rect` on the engine |
| a handle on one box | `use_ref()` + `ref={handle}`, then `handle.rect()` / `.size()` / `.center()` — pull, not reactive |
| frame timings | `FrameDiagnostics` (layout/spatial/compile/renderer counters) |
| drawing your own debug overlay | `AppExtension::render_overlay(&mut OverlayPainter, &OverlayCaps)` — `OverlayCaps` carries the backend tag, the viewport rect and the clear colour; this is how the FPS overlay is built |
| console overlay already there | `.dev_console(…)` draws a log/A-diagnostics panel without writing a painter |
| dev console | `.dev_console(DevConsole::Verbose \| Normal \| Off)` |
| frame trace | `RIODE_TRACE_FRAME=1`, events on stderr |
| runaway callbacks | `RIODE_CALLBACK_BUDGET_MS` sets the per-frame callback time budget |

Testing: there is no DOM inspector and no click-simulation API. What exists is
pixel testing — build a `Scene`, render with the wgpu renderer into a texture,
assert pixels (see `examples/demo1/tests/fps_overlay.rs`), plus geometry assertions
through `NodeQuery` and plain Rust tests over view-builder output.

---

## 13. Gotcha index

| Symptom | Cause | See |
| :--- | :--- | :--- |
| children stack vertically in HTML, not here | default is `row` | §1 |
| my box is tiny / hugs its text | default size is `fit` | §1, §3.2 |
| child paints outside the rounded card | nothing clips by default | §5.3 |
| `justify="end"` moved things down | main axis, not screen axis | §3.1 |
| `<g gap={8}>` will not compile | the flow vocabulary belongs to `<col>`/`<row>`; `<g>` is a content box | §7.5 |
| `gap="8 16"` spaced sideways | rows first, then columns, in every container — the pair is physical, never main/cross | §3.1 |
| `w={320}` shrank to nothing | fixed size is a desire; the floor is min-content, and `clip` floors at 0 | §3.3 |
| aspect ratio did nothing | height must be `fit` and the width known — a loose container states none | §3.6 |
| `w="50%"` became 0 | the parent had no finite size on that axis | §3.5 |
| `fill` inside `fit` looks wrong | `fill` claims the room and drags the `fit` parent | §3.2 |
| absolute pinned to the wrong box | it uses the *direct* parent, always | §3.8 |
| `mt` on an absolute child moved it right | margins are insets for absolute, and centre bias is half | §3.8 |
| animated `x` didn't move siblings | `x`/`y` are translate, not layout | §3.8 |
| `{sig.get()}` in a view froze | `{}` children are built once | §6 |
| my component's local variable is stale | bodies run once | §6 |
| `use_computed` doesn't exist | derive with `.map()` | §6 |
| two shape props failed to compile | `rounded`/`squircle`/`superellipse` are exclusive | §5.3 |
| border grew the box | `Stroke` paints inside the outline | §5.2 |
| `blend` looked wrong on a list | child blends with its parent's layer, not the window | §5.4 |
| list janked with shadows/blur | composite effects force a layer per row | §5.5 |
| hover styling did nothing | there are no pseudo-classes; drive a signal | §7 |
| `on:key` never fired | the key handler belongs on the root with `use_input` | §7 |
| no pointer hand on a clickable card | `cursor` is not implied by a handler; declare it | §7 |
| scroll area has no offset | you own the offset signal or the viewport's `handle` | §8 |
| text is white on white | text colour is not inherited | §9 |
| rounded image corners ignored | a leaf has no `rounded=`; hand it a shape stage with `paint=` | §10 |
| `fill=0x18181BCC` came out opaque | a bare integer hex drops alpha | §5.2.1 |
| a shadow string did nothing | `px` is accepted, and a non-length is a compile-time `Err` | §5.2 |
| `{sig.get()}` froze in one place and worked in another | spliced children freeze, `<text>` content is a prop | §6 |
| `wx={0}` zeroed nothing | it used to: `0` meant "unset"; now it is a value that wins on its axis | §3.7 |
| padding did not keep content off the clip edge | padding is inside; the clip is at the border box | §3.7 |
| `<g scrollable>` will not compile | the viewport is a tag: `<scroll axis="vertical">` states the axis, the clip and the band in one word | §8 |
| an icon looks soft when enlarged | a literal `src` was baked at its declared size | §10 |
| an icon silently vanished | a missing asset is a warning plus a magenta block (transparent in release) | §10 |
| no cursor appeared in my text field | `caret_fill` is required, and the run must be `selectable`/`editable` | §9.1 |
| `cols="auto"` counted the wrong number of columns | `repeat(auto, …)` derives the count from the content box and `gap`; a bare `"auto"` clears the track list instead | §3.11 |
| `<badge>` did not resolve | `view!` calls `tag::build()`, so the module must be named after the tag | §15.1 |

---

## 14. Questions the manual does not answer by accident

Short answers to the things a CSS reader asks that do not belong to one section.

**Which props need an import, and why are some built in?**
Built-in props are the ones the box itself owns — layout, clipping, presence,
scroll, events — and they cost no import. Paint materials are values, so they are
imported:

```rust
use riode_primitives::props::{fill, rounded, squircle, opacity, blend};
use riode_primitives::props::{stroke, mask, glass_tint};
```

The rule is "layout is built in, paint is imported".

**What is `view!`, and how do closures and borrowing behave?**
It is a macro that turns tags into builder calls: `<g w={x}>` becomes a group
builder with a width setter. Braces are ordinary Rust; quoted values are parsed as
prop literals at compile time. Handlers are stored as `Fn(&Event) + 'static`, so
capture `Copy` signals or `Rc` clones — never a `&mut` borrow of something that
outlives the frame.

**`{*state.get()}` — what is the star?**
`Signal<T>` does not implement `Deref`, so the star is dereferencing whatever your
own expression produced (an `Rc<bool>`, a `&bool`, a deref-wrapper). The form you
usually want is `<if on.get()>`. Inside `{}` you are writing Rust, so any
expression that yields a `bool` is fine.

**Can a child read the parent's `@name`?**
No. `@name` belongs to that one element: only that element's own `if @name`
conditions can test it. To share it, pass the signal down as an argument.

**Is `ref={handle}` ready on the first render?**
No. It is unbound until the node mounts, and `rect()` returns `None` before the
first layout and after unmount. It is a **pull** read: nothing re-runs when the box
changes, so sample it from a ticker, a gesture, or `use_effect_post_layout`.

**How do I pass props and children to a component?**
`#[component] fn Card(title: String, children: Vec<Element>)`, then
`<Card title="Hi">…</Card>`. `children` is the only slot — there are no named slots,
no `slot` attribute, no render props.

**How do I avoid repeating text styling with no inheritance?**
Wrap it: a `#[component] Label` that renders `<text fs={13} color={INK}>`, or a
`fn label(text: &str) -> impl IntoElement` helper. There is no style bundle and no
CSS variable to hang one on.

**Which props are cheap to animate?**
Paint-side ones: `fill`, `surface`, `opacity`, `transform`, `x`/`y`. `w`/`h`
animate too, but they re-measure and re-lay-out every frame.

**Safe areas, notches, dynamic scale factor?**
The window's scale factor is applied by the platform layer; layout numbers are
logical px. There is no safe-area inset API — pad the root by a constant on the
platforms that need it.

**Can I turn window decorations off?**
Not from `App::config()` today: it exposes title, size, resizable, background, fps
limit, fonts, hot reload and the dev console.

**Async data, routing, network images?**
`use_async(move || fetch())` returns `Signal<AsyncValue<T>>` you can branch on.
There is no router — own a signal and branch. Images are baked at build time, so a
remote picture means fetching bytes yourself and handing over an
`ImageSource::from_rgba8`.

**Does the wheel scroll the area under the pointer?**
The scroll viewport's clamp consumes wheel deltas while the pointer is over it, and
`on:wheel` handlers still see the event. No scroll snapping exists.

**Can I move focus from code?**
`input.focus(&Key::from("save"))`, `input.focus_next()`, `input.focus_prev()` on
the controller from `use_input()`.

---

## 15. Extending the DSL

The tags and stages that ship are not privileged. A new `<video>` or a new paint
stage is what `riode-primitives`' paint modules do — a third party does the
same thing, and `view!` resolves a tag by **plain name lookup at the call site**, so
there is no registry to touch.

### 15.1 A new leaf tag

Three pieces: a config, a shape, a builder.

```rust
// 1. what the leaf is made of (cheap to clone, compared for reconciliation)
#[derive(Clone, PartialEq)]
pub struct BadgeConfig { label: String, tint: Color }

// 2. how it measures and paints
pub struct BadgeShape;
impl LeafShape for BadgeShape {
    type Config = BadgeConfig;
    fn measure(&self, config: &BadgeConfig, _style: &NodeStyle, _state: &mut NodeState,
               ctx: &MeasureCtx) -> IntrinsicSize { /* text width + padding */ }
    fn paint(&self, config: &BadgeConfig, input: LeafPaint<'_, '_, '_, '_>) { /* draw */ }
}

// 3. the tag: `view!` calls `<badge>` → `badge::build()` plus one setter per attribute
pub mod badge {
    use super::*;
    #[derive(Clone, LeafElement)]
    #[leaf_element(core = riode)]
    pub struct Element {
        props: LeafProps,                        // w/h/anchor/absolute/margin/z/padding/key
        #[prop(default = None)]
        label: Option<String>,
    }
    // no `build()` here: the derive writes it from the `#[prop(default = ...)]` values
    impl Element {
        // you write this one: it is where config and live bindings are assembled
        pub fn into_leaf(self) -> LeafDef {
            let config = BadgeConfig { label: self.label.clone().unwrap_or_default(), .. };
            let mut def = LeafDef::new(LeafAdapter::new(BadgeShape, config));
            def.props = self.props;
            def
        }
        // one setter per attribute, or `view!` has nothing to call for `label="new"`
        pub fn label(mut self, label: impl Into<String>) -> Self {
            self.label = Some(label.into());
            self
        }
    }
}
```

Notes that save an hour:

- The derive writes `build()` (from the defaults) plus `HasCoreProps`, `LeafBuilder`
  and `IntoElement`, so every core prop — `w`, `h`, `anchor`, `absolute`, `margin`,
  `z`, `padding`, `key` — works with no code of yours. It does **not** write your
  element-specific setters; those are the hand-written `impl` above. Opt out of the
  generated `build()` with `#[leaf_element(core = riode, build = false)]`.
- `LeafBuilder` is what makes the core props fluent; the tag only needs to be a
  module named after the tag with a `build()` in it — `view!` emits `tag::build()`
  verbatim (`engine/generic.rs:301`).
- Implementing `LeafShape` + `LeafAdapter` gives you a typed `Config` and the
  reconcile/dirty plumbing for free; implement `Primitive` directly only if you need
  full control.
- A dynamic value (`label={sig}`) belongs in `LeafDef::bindings` — a content binding
  re-runs when its source changes, which is what keeps a leaf live the way §6
  describes. `child()` on a text leaf is the same mechanism.
- Look at `examples/primitive/hello.rs` for a complete one, including a custom
  attribute type with its own parser.
- A crate can also **replace** a built-in tag: define your own `pub mod img` and
  import it — the import shadows the prelude glob.

### 15.2 A new paint stage

A stage is a `Pass`: three required methods and seven optional ones.

```rust
impl Pass for Glow {
    // WGSL helpers plus the entry point the engine calls, by this exact name:
    //   fn pass_apply(payload: ptr<function, FragmentPayload>, u: …)
    fn wgsl(&self) -> &'static str { MY_WGSL }
    fn uniform_size(&self) -> usize { 16 }               // multiples of 16
    fn write_uniforms(&self, geo: &Geo, buffer: &mut [u8]) { /* geo in, bytes out */ }

    // optional, and the ones that are easy to get wrong:
    fn reach(&self, geo: &Geo) -> Reach {
        // how far it *samples* (grows the capture) vs how far it *paints*
        // (grows the layer rect, draw quads, scissor, damage). A glow paints out
        // and samples nothing: `Reach::painting(Outsets::all(radius))`.
        Reach::painting(Outsets::all(8.0))
    }
    fn needs(&self) -> Needs { Needs::NONE }             // Needs::backdrop(true) to read behind
    fn backdrop_sigma(&self, geo: &Geo) -> f32 { 0.0 }   // blur radius asked of the pyramid
    fn space(&self) -> Space { Space::Linear }           // Gamma if the shader is sRGB-shaped
    fn blend_mode(&self) -> BlendMode { BlendMode::Normal }
    fn resolve_geo(&self, geo: &mut Geo) {}              // shape-driven geo before uniforms
    fn approximations(&self) -> &'static [Approximation] { &[] }
}
```

`reach` is the one to think about: forgetting an `outset` clips the glow to the box,
and forgetting an `inset` makes a pass that samples outside read garbage at the edges.
`needs().backdrop` is a promise — a stage that samples behind without declaring it
still compiles and renders wrong.

Drop it in a slot — `material={[Fill::solid(c), Glow]}` — and it composes with the
shipped stages in list order.

### 15.3 A new named prop

When a stage deserves its own attribute, `#[derive(ViewProps)]` with
`#[prop(name = glow, order = 850, ctor = new, args = f32)]` plus `ApplyGroupProp` (or
`impl_chain_group_prop!` for the common "append to this slot" case) gives you
`glow={8}`, sorted into the paint order the same way the built-ins are. Adding a
string form for it is the grammar work in `roadmap/dsl.md` §1.

### 15.4 Where a prop belongs

| Kind | Crate | Why |
| :--- | :--- | :--- |
| changes the box (size, flow, presence, clipping) | `riode-core` | it must reach the solver |
| paints (colour, stage, blend, mask) | `riode-primitives` | it must only reach the paint chain |
| a new element | `riode-primitives` (or your own crate) | leaves depend on core one-way; core never learns about them |
