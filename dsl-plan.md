# dsl-plan.md — improving the DSL

A plan, not a changelog. It is ordered the way the decisions actually get made: from
changes that impose nothing (fix a silent wrong answer) to changes that impose
everything (a different authoring model). Read the top third as cleanup, the middle
as additions, the bottom as decisions that need agreement before anyone writes code.

> **Design record, not the current surface.** The snippets below were written against the DSL of their day
> and are kept as the record of each decision. The surface that ships today is: `<text fs=… fw=…>`, a
> container's own runs styled `text:fs`/`text:color` (no inheritance into nested containers), and
> `<col>`/`<row>` for anything that flows its children — `<g>` is a content box and refuses the flow
> vocabulary. See `.agents/skills/riode-dsl.md` §7.5.

Every item shows what a component looks like with it. An example settles in five
seconds what a paragraph of description argues for two minutes.

Two sections go deeper than the list. **§10** is the other half of the question: *where
each item lands*, and whether the plan keeps `riode-core` as lean as it is today — with
the five things currently on the wrong side of a crate boundary and the seven rules that
keep them from coming back. **§11** is the one item that changes who owns a value:
`@hovered`/`@pressed`/`@focused` as engine-owned state an editor can enumerate, which is a
different thing from a prop and needs its own staging — and where the elegant answer turned
out to be *no new table at all*.

Companion documents: `.agents/dsl.md` (how it behaves today), `docs/research/html-gap.md` (parity
gaps with a proposed spelling each), `dsl-shorthands.md` (the string form every
concept should get, and why `fill` absorbs the `surface` slot rather than `material`
being introduced as a third name for it).

The plan applies seven rules rather than listing wishes (§0.1), and every example is
written the way `examples/` writes it: a literal takes no braces (`w=240`,
`fill=0x101014`), a value that has a grammar is a string (`fill="#18181BCC"`), and a
Rust constructor appears only where the DSL has no spelling for the thing yet.

---

## 0. The ladder

"Opinionated" here means one thing: **how much it changes what you already write.**
A fix to a colour parser asks nothing of you. A rename asks you to relearn a word. A
new authoring mode asks you to relearn what a tag is.

| Tier | Kind | Who feels it | Risk |
| :--- | :--- | :--- | :--- |
| **0** | the engine quietly does the wrong thing | anyone who hit it, silently | none: behaviour only becomes *correct*, or loud |
| **1** | additive prop, engine support already there | nobody unless they opt in | none: existing views are untouched |
| **2** | a rename: the old word is removed in the same change | whoever wrote the old word | none: the compiler names every site |
| **3** | new engine state or a new concept on an existing element | anyone writing interaction | low: new surface, no removed surface |
| **4** | a new element or subsystem | anyone building a real app | medium: new code paths, new tests |
| **5** | the shape of the API changes | everyone, at the next touch | high: renames, grammars, a new meaning for a tag |
| **6** | researched, not justified | — | unknown, which is why it is last |

The tiers are also a shipping order: 0 and 1 can land in a week without breaking a
single example, and each one makes the next tier cheaper to argue about.

Why a rename is tier 2 and not tier 5, despite breaking every view: **the compiler performs
the migration.** A removed prop fails at every call site with a name, and the fix is a
mechanical edit. A tier-5 item changes what an existing spelling *means*, which no compiler
can find — that is the expensive kind of break, and it belongs at the bottom.

### 0.1 The rules every item obeys

This is not a list of wishes. Almost every item below is one of seven rules applied to one
prop, and naming the rules is what stops the document from reading like thirty unrelated
opinions.

| Rule | What it means | Where it bites |
| :--- | :--- | :--- |
| **A value, not a constructor** | if a prop needs a type name, a `::new` and a bracket to say one thing, it has no spelling | T0.1–T0.3, T1.8, T1.18, T5.1, T5.2 |
| **One prop per visual concept** | the phase a paint lands in is the pipeline's business, not the author's | T0.5, T5.1 |
| **One prop per axis** | a prop that changes layout *and* paint at once is read wrong, always | T0.6, T1.9, T5.4 |
| **CSS already named it** | where CSS has a word for the concept, that word is the answer: `outline`, `justify`/`items`, `gap`, `position` | T1.8, T2.1, T2.2, T5.4 |
| **A literal is a literal** | `fill="#F00"` and `w=240` need no braces; braces are for expressions | every example below |
| **Alias an opaque name; remove a lying one** | `surface` teaches nothing, `align_h` teaches something false. An alias keeps a wrong mental model alive in code that still compiles; a removal forces the fix at a compile error | T2.1, T2.3, T5.1 |
| **A grammar parses; a function computes** | a string form earns its place when the value is a constant a designer pastes. A value that is computed, bounded or live is a Rust function returning the prop value — never a grammar that evaluates | T1.19, and the `calc()` refusal in §9 |

An eighth rule is about the build: **a mistake is a warning and a loud fallback in dev, never
a blocking error.** A build that stops on a mistyped asset path costs a full recompile of
the view crate; a magenta box in the corner costs a glance. Nothing in this plan adds a
compile error to a correct-looking view.

---

## 1. Diagnosis

Three separate problems, often mistaken for one:

**(a) Names that lie.** `align_h`/`align_v` are main/cross, not horizontal/
vertical — and `PhysAlign` accepts `between` for both, silently resolving to `start` on the
axis where it means nothing. `gap_x`/`gap_y` are main/cross. `x`/`y` are a translate on `<g>` and a
silently-dropped offset on leaves. `visible={false}` removes the space.
`fold` means "fill without a floor". `underlay`/`surface`/`after_children` are
pipeline phase names where the reader expects a thing they can see. Every one of
these is a sentence the docs have to
spend to undo an impression the name created.

**(b) Silent divergences.** Row default, `fit` default, no clipping, absolute
against the direct parent, margins-as-insets, min-content shrink floors. None is
wrong; all are invisible until they bite. Docs can fix the surprise, not the
underlying need to read a manual. Three of these are not surprises but outright
lies, and they are the first three Tier 0 items: a colour literal that drops its
alpha, a shadow string that parses to zero, a gradient that paints one stop. A
fourth is worse — `layout_presence="placeholder"` is accepted, documented, and
**does nothing at all** (T0.6).

**(c) One-way surface.** You can express things in CSS that have no spelling here,
and the absence is not discoverable: no `min_w`, no grow weights, no per-leaf
clip/shape, no `letter-spacing`, no `:hover` state, no gradient string. A
reader concludes "unsupported" only after failing to find it.

Fixing (c) buys more than fixing (a): a missing prop sends people to a shader;
a lying name sends them to the docs once.

---

## 2. Deliberate — keep, document, do not "fix"

| Difference | Why it exists | Cost of keeping | Cost of changing |
| :--- | :--- | :--- | :--- |
| No DOM, no cascade, no inheritance | one place to look for a value; no specificity bugs; the paint pipeline is data | style repetition (mitigated by components) | a style system, a new engine layer, and the very bug class CSS has |
| Paint slots, not a box model | analytic AA: no seams, no 1px gaps, borders/glass/gradients as first-class stages | a mental model to learn | buffers, box model, MSAA, and the seams return |
| Flex only, no block flow | one layout algorithm to reason about | `col` on every stacking box | a second solver |
| `fit` as the default size | content-driven graphics; a page opts into `fill` at the root | "my box is tiny" once | every existing view changes size |
| Nothing clips by default | no implicit offscreen cost; damage tracking stays honest | one `clip` to remember | performance cliff and a silent change in hit testing |
| Absolute against the direct parent | no positioned-ancestor chains, deterministic, cheap damage | one level of nesting matters | a containing-block concept and a tree walk |
| Margins as insets for absolute | one offset mechanism instead of two | `ml` meaning differs by context | a new `inset` prop family |
| `x`/`y` = translate | animation without relayout — a performance contract, not an accident | users expect `left`/`top` | every drag/animation re-lays-out |
| Min-content shrink floors | content can't be crushed to zero | no `flex-shrink` knob | silently disappearing content |
| Logical px everywhere | one DPR conversion at the window | nothing | DPR bugs in every shader |

`align_h`/`align_v` sit awkwardly between "deliberate" and "accidental": the model
(main/cross) is deliberate, the *names* are not — and because the names are the only way to
reach the model, T2.1 replaces rather than aliases them.

"Paint slots, not a box model" needs one qualification, because the plan changes half of
it. The **pipeline** keeps its phases — `underlay`, `surface`, `after_children`,
`composite`, `mask` are what makes AA-free borders and glass cheap. Those phase *names*
should never have been attributes. `riode-primitives/src/props.rs` already has the right
mechanism: a named prop declares its phase and its order
(`#[prop(name = stroke, order = 900)]` → `after_children`), and inserts itself. So the
slots stay and the slot-named attributes go (T5.1). Same distinction as `Pass`/`Chain`
being core vocabulary while `Fill` is not: the machinery is deliberate, the vocabulary it
leaked into the DSL is not.

---

## 3. Tier 0 — no API change: stop lying

Nothing here adds a prop. Each is a case where the engine accepts something and does
something other than what it says, which is the only failure mode a UI DSL cannot
afford: it costs a debugging session and produces no error.

#### T0.1 A colour literal must not drop its alpha — LANDED

```rust
#[component]
fn Scrim() -> impl IntoElement {
    view! {
        // today: opaque rgb(0x18, 0x1B, 0xCC) — the CC is read as BLUE, not alpha
        <g absolute w="fill" h="fill" fill=0x18181BCC />
        // the spelling that works, and the only one the guide should teach
        <g absolute w="fill" h="fill" fill="#18181BCC" />
    }
}
```

`view!` sends a *string* through the compile-time colour grammar, which understands
`#RRGGBB` and `#RRGGBBAA` and keeps the alpha; every other expression goes to the setter
as a plain `Color`, and `Color::hex` reads the low 24 bits and hard-codes `a = 1.0`. So
alpha cannot be written as an integer at all. `examples/images-demo/view.rs:33` writes
exactly the first line, today, and gets a blue scrim.

The fix is one screen in `macros/src/engine/prop_value.rs`: when a colour prop receives an
integer literal above `0xFFFFFF`, refuse it at compile time — *"8-digit hex colours are
written as a string: `fill="#18181BCC"`"*. Values up to `0xFFFFFF` are unambiguous and
keep working, so the forty-odd `fill=0x101014` call sites in `examples/` are untouched, and
`Color::from(u32)` stays a low-level API for code, not for attributes. The lie is in the
attribute, so the attribute is where it gets caught.

Two conventions fall out and are applied to every example in this document: **a literal
takes no braces** (`w=240`, not `w=240` — `examples/` already writes it this way, braces
are for expressions), and **the guide teaches the string form only**, because a string is
the one spelling that can also carry a named colour and a gradient (T5.2).

#### T0.2 `Shadow::from("0 4px 12px …")` must strip units — LANDED

```rust
#[component]
fn Card() -> impl IntoElement {
    view! {
        // today: every dimension parses to 0.0 — `8px` is not a number — so this draws a hard edge
        <g w=240 h=120 underlay={Shadow::from("0 8px 24px 0 #00000040")} />
        // the form that works today, because there are no units to strip
        <g w=240 h=120 underlay={Shadow::from("0 8 24 0 #00000040")} />
    }
}
```

A CSS-shaped string is what everyone writes first; it must either work or fail. Today it
does neither: `Shadow::from_str` splits on whitespace and commas and then `unwrap_or(0.0)`
each token, so `8px` and `24px` both become `0.0` and the shadow collapses to a hard edge
with no blur — and `From<&str>` swallows a total parse failure into
`Shadow::elevation(0.0)`, i.e. no shadow.

Strip `px` (and accept `em` as px with a warning), and stop partially parsing: a token
that is not a number after unit stripping is a loud dev failure — panic in debug, no
shadow in release — never a silent zero.

The spelling this is working toward is `shadow="0 8 24 0 #00000040"`, same string, no
wrapper: T5.1. So this item is the parser half of that, and it is worth doing first
because it is where the wrong answer currently lives.

#### T0.3 `Fill::linear_gradient` must paint its stops — **DONE**

Landed as `Gradient::linear(angle, stops)` (`primitives/fill/gradient.rs`): up to
`MAX_STOPS` (8) sorted stops, all written to uniform lanes; naga tests assert both stops
reach the shader. The old `Fill::linear_gradient` the "today" example named is deleted —
that example no longer compiles and is kept only as the record of why the item existed
(a gradient that rendered as one flat colour, because the shader collapsed it to
`stops.next()`).

What remains of this item is only the string grammar half, which belongs to **T5.2**
(`fill="linear-gradient(90deg, #101014, #1C1C22)"`) and waits there.

#### T0.4 Spacing: zero means "unset", and declaration order decides — LANDED

```rust
#[component]
fn Field() -> impl IntoElement {
    view! {
        // today: 16 on all four sides. px=0 is not a value, it is "no value"
        <g p=16 px=0 clip>
            <text s=14>"the input never reaches the edge"</text>
        </g>
    }
}
```

`Padding::merged` keeps the receiver wherever the incoming side is `0.0`, so a zero can
never win, and the *last non-zero* value wins by write order rather than by specificity
(side > axis > all). Fix by carrying "specified" alongside the value, so `px=0` is
expressible and precedence matches what a CSS developer predicts.

Two related facts worth a doc line while in here: padding sits inside the box, but the
clip is at the border box, so padding never buys a gutter against a clip edge. And the
one-argument form is already CSS: `p="10 20"` is top/bottom then left/right, up to four
values, parsed at compile time (`value_parser/layout.rs`) — that grammar is the precedent
T5.2 reuses for `gap` and `stroke`.

#### T0.5 `fill` and `surface` are the same slot: there must be one of them — LANDED

```rust
#[component]
fn Badge() -> impl IntoElement {
    view! {
        // both append to the surface chain; `fill` is applied after `surface`, so it is on top
        <g surface={[Fill::solid(0x22C55E)]} fill=0x16A34A rounded=999 p=4>
            <text s=11>"new"</text>
        </g>
    }
}
```

Two names, one slot. NB (mechanism corrected): the interaction is no longer "which
setter ran last" inside one list — `fill` landed as a sorted **named prop**
(`#[prop(name = fill, order = 100, ctor = solid, args = Color)]`, `Fill::apply_group`
appends to `paint.surface`), while `surface` is a direct builder field
(`group/mod.rs`); the winner is now decided between prop order and attribute position,
which is still invisible to the reader. Documenting it would be documenting an accident.

The answer is not a table. It is **T5.1**: `fill` becomes the single prop for "what paints
this surface", accepting a colour *or* a gradient *or* a named stage, and
`surface`/`underlay`/`after_children`/`composite` stop being taught on `<g>`. Until that
lands, one row in `.agents/dsl.md` §5.1 states the order, and every example in this
document uses `fill` alone.

#### T0.6 Three ways to hide, and one of them does nothing — **MOSTLY DONE, folded into T1.9/T5.4**

Status: `Placeholder` is deleted; `foundation/presence.rs` is two-valued
(`Present`/`Absent`); `visible` is the independent paint fact (`NodeStyle.visible`,
`contributes_paint()` in `tree/node.rs`, read by the compile cull and the hit chain).
The item's findings about `layout_presence="placeholder"` describe a deleted API. The one
open piece — a `display="none"`-style spelling for the footprint reading — is **T5.4**'s
item, not this one. Kept as the record of the bug.

```rust
#[component]
fn Tabs() -> impl IntoElement {
    let editing = use_signal(false);
    view! {
        // today: a NO-OP. The box lays out and paints exactly like the default
        <g layout_presence="placeholder" />
        // today: no footprint, and therefore nothing to paint — the box is measured to 0x0
        <g visible={false} />
        // destroys the node and its state
        <if {editing.get()}>
            <text s=13>"editing"</text>
        </if>
    }
}
```

Four findings from the code, and the first two contradict the guide:

1. **`layout_presence="placeholder"` is unread.** `LayoutPresence::Placeholder` exists, is
   reachable from a literal grammar (`group/syntax/flow.rs`), and is consulted by exactly
   one predicate — `occupies_space()`, which answers `true` for both `Present` and
   `Placeholder`. No paint, scene or pipeline path looks at presence at all. So the
   attribute is accepted, documented in `.agents/dsl.md` §3.9 as "draws nothing", and
   changes nothing. That row is wrong and gets corrected with this item.
2. **`visible={false}` sets `Absent`, which is one thing with two effects.** It removes the
   footprint, and because the box is measured away its subtree never gets a rect, so it
   also stops painting. The name covers the second effect and not the first.
3. **`layout_presence="hidden"` is a third spelling whose value means *absent*** — the
   opposite of what `hidden` means in CSS.
4. **Even `Placeholder`'s own doc comment describes something the solver cannot do.** It
   reads *"holds its footprint while its visuals are rendered elsewhere"* — which reads as
   the useful thing: an element placed out of flow whose size still counts towards its
   parent. The layout engine cannot produce that either: `classify_children`,
   `measure_group_intrinsic` and `compute_min_size` all test `is_absolute` *first*, so an
   absolute child is dropped from every measurement before presence is consulted, and
   `place_absolute` runs after the content box is already decided. The value therefore has
   two coherent readings and implements neither.

So the value has two documented meanings, one plausible user reading, and no
implementation of any of them — which is what a field carrying two facts looks like from
the outside. The cause is structural, not a missing prop: **`LayoutPresence` is a layout
enum trying to carry a paint fact.** The fix is a deletion plus two homes, not an
addition:

| want | today | after T1.9 + T5.4 |
| :--- | :--- | :--- |
| paints, occupies space | default | default |
| **paints nothing, keeps its space** | **impossible** | `visible={false}` — the word finally means it |
| paints nothing, no space | `visible={false}` | `display="none"` |
| no node, no state | `<if>` | `<if>` |

`LayoutPresence` keeps the one question it answers honestly — does this box take space —
loses `Placeholder`, and stops being the home of a paint decision. T1.9 is two lines in
the paint walk; T5.4 names the two axes with CSS's own two props (`display`, `position`).
No `hidden`, no `placeholder`, no third value anywhere.

#### T0.7 `w={320}` is a desire, not a floor — LANDED

```rust
#[component]
fn Sidebar() -> impl IntoElement {
    view! {
        // today: 320 is what it ASKS for; in a cramped row it shrinks to min-content
        <g w=320 shrink=0 />
        // until shrink exists, the only honest way to hold the width is to not be in the row
    }
}
```

Not fixable by naming: a fixed size that ignores content is the wrong default for a
content-driven engine. Fixed by T1.1/T1.3 plus one honest sentence in the guide.

#### T0.8 A missing asset is a warning and a magenta box, never an error — LANDED (the debug fallback paints magenta; release stays transparent)

```rust
#[component]
fn Logo() -> impl IntoElement {
    view! {
        // today: a compile WARNING and a fully transparent box at the size you asked for
        <svg src="assets/logo.svgg" w=24 h=24 />
        // proposed: the same warning, plus a magenta box at the same size, in dev only
    }
}
```

The typo costs a rebuild and then shows nothing: `placeholder()` in `preshape/image.rs`
already builds a transparent source at `fit_within((1,1), (w, h))`, so the box is exactly
the size you asked for and completely invisible. You notice it in a screenshot review or
not at all.

The instinct is to make it a compile error. Resist it: a blocking error on a path typo
stops the build for something fixed in one keystroke, and the whole view crate recompiles
to find out. This is the one place the DSL should be loud rather than strict.

So: keep the `warn` that `preshape/image.rs` and `preshape/svg.rs` already emit, and change
the fallback from a transparent source to an opaque magenta one, behind
`cfg!(debug_assertions)` — a release binary keeps the invisible placeholder so debug paint
can never ship. The size is already right, so this is a one-line change plus the colour.

The same principle is already true, and is worth one line of the guide rather than any
work: **fonts are loaded at runtime** (`load_font_file` returns `io::Result`), so a missing
font file is a loggable result, never a compile error. `src=` is the only build-time
resolution in the DSL.

#### T0.9 `scrollable` alone scrolls nothing — LANDED

```rust
#[component]
fn List() -> impl IntoElement {
    view! {
        // today: compiles, looks like it scrolls, and does nothing
        <g w="fill" h=320 clip scrollable>
            <g col>{/* rows */}</g>
        </g>
        // scroll="vertical" is the prop that actually sets clip + viewport + direction
        <g w="fill" h=320 scroll="vertical">
            <g col>{/* rows */}</g>
        </g>
    }
}
```

`scrollable` is a damage/compile hint — it says "keep the preload band, apply the scroll
damage rule" — and it needs `clip` plus a child carrying `scroll_offset_y`. Either make
it imply the rest, or reject it without `clip` and point at `scroll=`.

---

## 4. Tier 1 — additive props: nothing you write today changes

Each of these is a prop over an engine capability that already works, or one predicate
away from working. No existing view compiles differently. This is the tier to ship first,
because it is where "unsupported" turns into "supported" at the lowest price, and because
five of the items are things the engine already has and nothing can reach: `shrink`'s field,
`OutsetStroke`, `TextConfig::variations`, `LeafProps::x`, `AppConfig::fullscreen`.

Two items deserve naming as the cheap end of the tier: **T1.8** is a re-export plus a
grammar over a stage that already renders, and **T1.9** is two lines beside a cull the
compiler already performs. One item is the exception to "nothing you write changes": T1.9
makes `visible` mean paint, so a view using it as `display: none` gains a gap — two sites
in `examples/`, and it is the only reason this tier needs a release note.

#### T1.1 `shrink={0}` — a child that refuses to give way — LANDED

```rust
#[component]
fn Toolbar() -> impl IntoElement {
    view! {
        <g row w="fill" gap=8 p=12>
            <g shrink=0 w=180 fill="#1C1C22" p=8>
                <text s=13>"project name, never truncated"</text>
            </g>
            <g w="fill" fill="#15151A" p=8>
                <text s=13 overflow="ellipsis">"the long description"</text>
            </g>
        </g>
    }
}
```

**Today** `NodeStyle.shrink` already defaults to `1.0` and `layout/engine.rs` already
pushes it into `MainAxisItems` — only the prop, the schema row and the setter are
missing. Without it, the only way to protect a width is to take the box out of the row.
**Breaking** no.

#### T1.2 `grow={n}` — weights instead of an equal split — LANDED

```rust
#[component]
fn SplitPane() -> impl IntoElement {
    view! {
        <g row w="fill" h="fill">
            <g grow=2 h="fill" fill="#101014" />
            <g w=1 h="fill" fill="#27272A" />
            <g grow=1 h="fill" fill="#15151A" />
        </g>
    }
}
```

**Today** `allocate_main` computes `per_fill = remaining / fill_count`: every `fill`
child gets exactly the same share, so a 70/30 pane is impossible. Weighted split with
`fill` = weight 1 keeps today's behaviour byte-for-byte. **Breaking** no.

#### T1.3 `min_w` / `max_w` / `min_h` / `max_h` — a capped column that still shrinks — LANDED

```rust
#[component]
fn Article() -> impl IntoElement {
    view! {
        <g w="fill" col items="center" p=24>
            <g w="fill" max_w=600 min_w=280 col gap=12>
                <text s=15 lh="1.5">"reads at 600, keeps shrinking below 600"</text>
            </g>
        </g>
    }
}
```

**Today** there is no cap: `w=600` is a request that neither shrinks nor grows, and
`w="fill"` has no ceiling. This is the single most-requested parity item and the only
way to write the most ordinary page in the world. **Cost** four `NodeStyle` fields and
a clamp after desired size, before shrink; min wins over max. **Breaking** no.

NB (premise corrected by the landing): the setters take **plain values** —
`pub fn min_w(mut self, px: impl Px)` (`group/shorthands.rs`), and `Px` is implemented
for numbers only, so `min_w={sig}` **cannot type-check**; the item's original
"the props are the live spelling" premise is false. A bound that moves does not live on
`min_w`: it rides `clamp()` through `w`/`h`, where `IntoProp<Sizing>` is implemented for
`Signal<f32>`/`Computed<f32>` (T1.19). Static bounds are props; live bounds are one
`Sizing` value.

#### T1.4 `ls` — letter-spacing — LANDED

```rust
#[component]
fn Wordmark() -> impl IntoElement {
    view! {
        <text s=12 weight=700 ls=1.6 color="#E4E4E7">"R I O D E"</text>
    }
}
```

**Today** `TextConfig::letter_spacing` exists and `shape.rs` already applies it through
Parley — there is simply no prop and no literal parser. Accept `ls=1.6` and
`ls="0.05em"`. **Breaking** no.

#### T1.5 `italic`, `variations`, `features` — the rest of the font — LANDED

```rust
#[component]
fn Quote() -> impl IntoElement {
    view! {
        <text s=17 italic lh="1.5" color="#A1A1AA">"quoted"</text>
        <text s=15 decoration="underline">"a link"</text>
        <text s=28 weight=300 variations="opsz 32, wght 320">"display"</text>
        <text s=13 features="ss01, tnum">"tabular figures"</text>
    }
}
```

**Today** `TextConfig.style: FontStyle`, `TextConfig.variations: Vec<FontVariation>` and
`TextConfig.decoration: TextDecoration` are all passed straight into shaping — the
`decoration="underline line-through overline"` prop already exists
(`text/syntax.rs`, a `flags` grammar), and `italic`/`variations` have no prop at all.
Italic needs an italic face loaded with `load_font` — Parley picks the face, so the prop
selects, it does not slant. `features` (`ss01`, `tnum`, ligatures) is CSS
`font-feature-settings` and has no field yet. **Breaking** no.

**The one member of this family that is not a pass-through: `uppercase`.** CSS
`text-transform: uppercase | capitalize | lowercase` has the shape of everything above —
one axis, one enum, CSS's name — and it is the only one that changes the *glyph run*. Case
mapping can change the character count (`ß` → `SS`), so a selection or caret offset that
`content()` owns in source bytes stops matching the shaped run. If Parley exposes a case
feature it is a fourth field and this is free; if it does not, the leaf shapes a transformed
copy while keeping the original offsets, which is a mapping table, not a prop. **Verify
before promising it**: `selection`/caret correctness is the gate, not the glyphs.

**Why not one `font="italic underline ss01"` prop.** It is tempting — it reads like a
CSS `font` shorthand, and it collapses four names into one — and it is wrong here, for
three reasons:

| Reason | Detail |
| :--- | :--- |
| The axes are independent | style, decoration and OpenType features are three CSS properties (`font-style`, `text-decoration`, `font-feature-settings`) with three value types. One bundle means three parsers anyway, sharing a tokenizer |
| A bundle cannot be live per axis | `italic={sig}` is a `Prop<FontStyle>`; a string prop can only be recomputed as a whole, so toggling italic would re-parse decoration and features too |
| It reads as its opposite | `decoration` already exists and is already CSS-named; renaming a working prop to a union slot is churn for a shorter line |

The `font-italic`-style prefix idea lands in the same place: those prefixes are Tailwind
utility *class* names, invented because CSS has no prop-per-utility authoring surface.
This DSL already has one prop per axis, so a prefix adds a parsing convention to save no
keystrokes. Use the axe names.

#### T1.6 `tint=` — a picture that takes the theme colour — LANDED

```rust
#[component]
fn NavItem(hovered: Signal<bool>) -> impl IntoElement {
    view! {
        <g row gap=8 items="center">
            <svg src="assets/icon-home.svg" w=18 h=18
                 tint={hovered.map(|h| if h { 0xF4F4F5 } else { 0x9CA3AF })} />
            <text s=14>"Home"</text>
        </g>
    }
}
```

**Today** the image shader's vertex-colour slot *is* a tint — it computes
`s.rgb * tint.rgb, s.a * tint.a` — but `DrawImage` carries no colour, so nothing can set
it. This is the difference between "icons are files in one colour" and "icons are
content". A multiply tint suits a white-on-transparent icon; anything else wants an
alpha-as-coverage mode, which is the second half of the same work. **Breaking** no.

#### T1.7 Leaf `rounded` / `shape` / `clip` / `opacity` — an avatar can be a circle — LANDED

```rust
#[component]
fn Avatar(name: String) -> impl IntoElement {
    view! {
        <g row gap=10 items="center">
            <img src="assets/me.jpg" w=36 h=36 rounded=999 />
            <svg src="assets/logo.svg" w=28 h=28 rounded=8 />
            <text s=13 clip max_lines=1 overflow="ellipsis">"a long label"</text>
            // a faded picture: today `<g opacity={0.5}><img …/></g>` — a box and a layer per image
            <img src="assets/old.jpg" w=36 h=36 rounded=999 opacity=0.5 />
        </g>
    }
}
```

**Today** a leaf has `padding` but no `clip`, no `shape`, no `rounded`, and **no
`opacity`** (`LeafProps` carries key, size, `x`/`y`, padding, anchor and the absolute flags
— the group path has `opacity`, the leaf path does not), so a round or faded avatar means
wrapping the image in a `<g>` — one box and one layer per avatar. The four are one item
because they are one omission: a leaf's paint is as capable as a box's *minus* what needs a
subtree, and none of these do. **Cost** `LeafProps` fields, `apply_leaf_style`, and a
rounded clip on the leaf's paint; the group path already does all four. **Breaking** no.

#### T1.8 `outline=` — a ring that grows outward — LANDED

```rust
#[component]
fn FocusRing() -> impl IntoElement {
    view! {
        // today: 2px of stroke eats 2px of the box, so the inner layout shifts
        <g w=120 h=40 stroke="2 #6366F1" />
        // proposed: an outline of the same width, drawn outside the box, floating by a gap
        <g w=120 h=40 outline="2 #6366F1" />
        // and the CSS word for the distance, which is what makes a focus ring read as a ring
        <g w=120 h=40 outline="2 #6366F1 2" />
    }
}
```

The capability already exists and is reachable from nothing:
`primitives/stroke/outset.rs` implements `OutsetStroke { width, color, gap, radius }`,
with its own WGSL, its own `reach()` and a doc comment explaining that it exists to do
what `outline-offset` does. It is exported by no prelude and named by no prop — search the
tree and the only hits are its own file. So this item is **not** new engine work, which is
what the earlier draft assumed.

Two decisions, both from CSS:

- **The word is `outline`, not `align="outside"`.** "Outside" is a value the author has to
  invent; `outline` is the noun CSS already gave the concept, and `OutsetStroke` in the
  stage library already matches it.
- **The value is a string, not a constructor.** `Stroke::new(2.0, C).align(StrokeAlign::Outside)`
  says the same thing as `outline="2 #6366F1"` in four times the tokens and two imports.
  Three positional values: width, colour, optional `outline-offset` gap (the CSS default is
  `0`, which reproduces the outward half of a centred stroke).
  NB (premise corrected by the landing): the landed prop is
  `#[prop(name = outline, order = 900, args = (f32, Color, f32))]` — a tuple constructor
  (`OutlineProp::new(2.0, c, 2.0)` works; `outline="2 #6366F1"` **does not compile**,
  because there is no `IntoPropValue<(f32, Color, f32)> for &str` and no grammar arm).
  The remaining work of this item is exactly that grammar arm, or re-spelling the
  examples with the constructor form.

`Stroke::align(Inside/Center/Outside)` is the Rust spelling and stays available for the
centre case, which has no shorthand. **Breaking** no. **Lands in** `riode-primitives`
(re-export `OutsetStroke`, one named prop `#[prop(name = outline, order = 900)]` →
`after_children`), `elements` (grammar), zero core.

#### T1.9 `visible` means visible: one cull, no new state — LANDED

```rust
#[component]
fn Step() -> impl IntoElement {
    let done = use_signal(false);
    view! {
        // today: this removes the box from the layout AND its space
        <g visible={!done.get()} w=24 h=24 fill="#22C55E" />
        // proposed: the same prop, meaning what the word says — nothing of it is drawn,
        // its 24x24 slot stays reserved
        <g visible={done.map(|d| !d)} w=24 h=24 fill="#22C55E" />
        // and the box axis gets its own word, because it is a different fact
        <g display="none" w=24 h=24 fill="#22C55E" />
    }
}
```

**Today** none of these three lines does the middle one's job. The previous draft of this item added a
`hidden` prop and implemented it by making `LayoutPresence::Placeholder` mean something;
that was the wrong repair, and it is worth saying why, because the wrongness is the design
lesson: `LayoutPresence` is a *layout* enum, `Placeholder` was an attempt to smuggle a
*paint* fact into it, and the reason the value is unread today is that the paint pipeline is
the only place that could read it and the paint pipeline does not know the enum exists. Two
facts in one field produce exactly one liar. So: delete `Placeholder`, keep the enum
one-dimensional, and put the paint fact where paint is decided.

Nothing is lost by the deletion, because neither of its two readings was implemented and
both have a better home: *paint nothing, keep the flow slot* is `visible` (this item), and
*out of flow, still counted by the parent* is a **placement** question, which is T3.5. That
split is also the answer to "why not tie `placeholder` to `position`": the half that belongs
to `position` is exactly T3.5, and the half that does not is paint.

**The implementation is a cull, and the compiler already has one.**
`compile_node_hierarchy` opens with an early return that says *"compile nothing for this
node or its subtree, and mark the chunk incomplete so a later reveal replays it"*
(`should_cull(...)` → `chunk.content_complete = false; return;`). Viewport culling is that
rule for offscreen boxes; visibility is the same rule for invisible ones. So the change is:

1. one `bool` on `NodeStyle` (`visible`, default `true`) and one predicate on the node —
   `contributes_paint() = style.visible && presence.occupies_space()`;
2. the guard beside `should_cull`, plus the same term at the chunk-root selection in
   `build_stacking_tree`, because a clip/absolute child is compiled from its own context
   loop and would otherwise paint — the two walkers already have to mirror each other
   (there is a comment in the tree saying so);
3. the same predicate in `input/hit.rs::hit_chain` and in the focus walk, so a box that is
   not drawn cannot be clicked or tabbed to — CSS `visibility: hidden` behaves the same,
   and "can the user see and reach it" is one question with four readers.

No new enum value, no new scene command, no stage, no per-node state beyond a bool that
`NodeStyle` was already missing. `LayoutPresence::Placeholder` is **deleted** — the plan
removes a concept rather than implementing it.

Semantics worth one line of the guide: visibility hides the subtree, not just the box
(the guard is at the node, and children compile inside it), and no *value* flows down, so
the "no inheritance" rule is intact — the fact is about that box's pixels, which includes
everything drawn in it. A subtree that should stop existing, state and all, is still `<if>`.

**Breaking** yes, cheaply: `visible={false}` stops removing the space. Two sites in
`examples/` say `visible=` (`demo1/view.rs:226`, `:232`); the one that wants the gap gone
becomes `display="none"`. Nothing loses state either way, and the compiler cannot warn,
because both spellings stay valid — so this one needs a release note, not a deprecation.

#### T1.10 Leaves honour `x` / `y` — LANDED

```rust
#[component]
fn Compass() -> impl IntoElement {
    let offset = use_signal(0.0f32);
    view! {
        <g w=200 h=200 clip>
            <svg src="assets/needle.svg" w=8 h=40 x={offset.get()} y=-20 />
        </g>
    }
}
```

**Today** `LeafProps::x` and `::y` are written by the builders and read by nothing; on a
leaf they only flip `absolute` and the offset is dropped. Either honour them as a
paint-time translate like `<g>`, or reject them at compile time. Honouring is the
smaller surprise. **Breaking** no (today's behaviour is a no-op).

#### T1.11 `.fullscreen()` and `.visible()` — LANDED

```rust
fn main() {
    App::config()
        .title("Riode")
        .size(1200, 800)
        .fullscreen(false)   // AppConfig::fullscreen exists, with no setter
        .visible(true)       // AppConfig::visible exists, with no setter
        .run(Page);
}
```

**Status: DONE.** `app/config.rs:82,88` exposes `.fullscreen()`/`.visible()` as builder
methods. (The item's premise — "`pub(crate)` fields, unreachable, a kiosk build forks
the crate" — described the pre-landing tree.) **Breaking** no.

#### T1.12 `use_clipboard()` — copy without a selection — LANDED

```rust
#[component]
fn InviteLink() -> impl IntoElement {
    let clip = use_clipboard();
    view! {
        <g row gap=8 items="center" cursor="pointer"
           on:click={move |_| clip.write("https://…/invite/abc")}>
            <text s=13>"Copy invite link"</text>
        </g>
    }
}
```

**Status: DONE.** `use_clipboard()` exists as a standalone hook
(`reactive/hooks.rs:530`), not on `use_input()` as the item proposed — the standalone
hook is the better route anyway, since clipboard access has nothing to do with input
policy. **Breaking** no.

#### T1.13 `use_window_size()` — a layout that knows how wide it is — LANDED

```rust
#[component]
fn Header() -> impl IntoElement {
    let win = use_window_size();
    let wide = win.map(|v| v.w >= 900.0);
    view! {
        <g row={wide.get()} gap=16 p=16>
            <text s=16 weight=600>"Riode"</text>
        </g>
        // the same signal read as a number: the notch band becomes a padding
        <g p={win.map(|v| v.safe.top)} />
    }
}
```

**Today** `Engine::logical_size()`, `scale_factor()` and `resize()` know all of this, and
no view can reach it, so `100vh` layouts and any responsive decision are impossible.
Needs a `Viewport { w, h, scale, safe }` — not `Size`, which is already the sizing-intent
enum — and a signal the engine writes on resize. The struct carries all four because they
are read at the same moment and from the same fact: `scale` is the DPI factor (so a view can
say 1 px is not 1 physical pixel, which is the answer to "are pixels logical or physical" —
they are logical, and this is the ratio), and `safe` is the inset band a notched phone
reserves. One struct, one signal, one hook. **Breaking** no.

#### T1.14 `use_reduced_motion()` — respect the platform setting — LANDED

```rust
#[component]
fn Toast(open: Signal<bool>) -> impl IntoElement {
    let reduced = use_reduced_motion();
    let target = open.map(|o| if o { 0.0 } else { 24.0 });
    let y = use_transition(Transition::spring(Spring::snappy()), target);
    view! {
        // the setting changes the destination, it does not add a second code path
        <g absolute y={if reduced.get() { target.get() } else { y.get() }} />
    }
}
```

**Status: DONE.** `use_reduced_motion()` exists (`riode-input/src/motion.rs:27`, plus
`MotionConfig::reduced_motion`); it reads the app-level config flag, not the OS setting
— the OS query is the open piece. **Breaking** no.

#### T1.15 A design-token recipe, as documentation — LANDED (docs/design-tokens.md)

```rust
static THEME: Context<Theme> = initContext!();

#[derive(Clone, Copy)]
struct Theme { ink: Color, muted: Color, accent: Color }

const GAP: f32 = 12.0;   // a `Px` is a number, not a prop: lengths cannot ride a context

#[component]
fn App_() -> impl IntoElement {
    let theme = use_signal(Theme {
        ink: Color::hex(0xF4F4F5), muted: Color::hex(0x9CA3AF),
        accent: Color::hex(0x6366F1),
    });
    view! {
        <Provider grant={THEME.provide(theme)}>
            <g col gap={GAP} fill={THEME.get().map(|t| t.accent)}>
                <text s={14} text_color={THEME.get().map(|t| t.ink)}>"themed"</text>
            </g>
        </Provider>
    }
}
```

The read is `THEME.get().map(..)` — a marker bound to a prop, never a value a component
body could inspect — and only props with a prop-shaped surface (`Color`, `Size`,
`Mask`, `Chain`, strings, flags) can carry a token. A spacing token is a `const`
today; `gap_when(move || dense.get(), 8.0)` is the live form.

**Today** it works — `Context`/`Provider`/`initContext!` are all there — but it is
discoverable only by reading the source. A worked recipe in the guide costs nothing and
answers "is there theming?" without an engine feature. **Breaking** no.

**Scope, explicitly: this item is a paragraph, not a subsystem.** Do not grow it into
`Theme`/`ThemeExt`/token tables here. A real theming story — variant selection, light/dark
switching, per-widget token resolution, a studio that can edit tokens — is its own epic,
and it wants the manifest work in §11.7 (component properties) underneath it. Anything
built now would be replaced by that, so the plan's job is to say "inject a struct through
`Provider` and stop" and to leave the word *theme* out of the DSL until then.

#### T1.16 Two lints that catch silent layout mistakes — HALF (lint 2 shipped; lint 1 deferred)

```rust
#[component]
fn Broken() -> impl IntoElement {
    view! {
        // lint: `absolute` with no w/h and no fixed-size content collapses to 0x0
        <g absolute anchor="center"><text s=13>"are you sure"</text></g>
    }
}
```

The second lint is an audit, not a rule: every layout prop that can change should have a
`*_when` / `if @` path (`w_when`, `gap_when`, `p_when`, `items_when`, `visible_when`,
`z_when`, `transform_when`, `col_when`, `row_when` exist — confirm nothing else is
missing; T2.1 renames the three alignment ones). NB (premise corrected): "a new rule is
one visitor" does not hold — Rust has no stable proc-macro warning mechanism (§15.1),
and rule 8 forbids the compile-error form, so the `absolute` lint stays deferred; the
setter-audit half of this item **shipped** (`tests/conditional_setters_probe.rs`).
**Breaking** no.

#### T1.17 `clip_x` / `clip_y` — one axis, not both — LANDED

```rust
#[component]
fn Marquee() -> impl IntoElement {
    view! {
        <g w=240 h=40 clip_x={true} clip_y={false}>
            <g row w="fit">{/* slides horizontally, overflows vertically on purpose */}</g>
        </g>
    }
}
```

**Today** `clip` is a single bool for both axes, so a horizontally scrolling strip that
wants a drop shadow to escape vertically cannot be written. Two booleans in `NodeStyle`
plus the clip command carrying a mask instead of a rect. **Breaking** no.

#### T1.18 `text_shadow=` — LANDED (engine blur stage landed; visual pass pending with the developer)

```rust
#[component]
fn Hero() -> impl IntoElement {
    view! {
        // the constructor says the same thing in three times the tokens
        <text s=48 weight=800 color="#FFFFFF"
              text_shadow={Shadow::from("0 2 12 0 #00000080")}>"Riode"</text>
        // proposed: the same grammar `shadow=` takes on a box (T5.1, T0.2)
        <text s=48 weight=800 color="#FFFFFF" text_shadow="0 2 12 0 #00000080">"Riode"</text>
    }
}
```

**Today** glyphs have no shadow stage, so legibility over a busy image means painting a
blurred copy of the text yourself. A stage over the glyph run, reusing `Shadow`. The
one item in this tier that touches a shader. **Breaking** no.

Note the string is the *same* string `shadow=` takes, which is the point: one grammar for
one concept, whether the silhouette is a box or a glyph run. If only one of the two ends up
with a string spelling, the pair is worse than neither.

#### T1.19 `w=clamp(280, "fill", 600)` — bounds are a value, not a grammar — LANDED

```rust
#[component]
fn Page() -> impl IntoElement {
    let win = use_window_size();
    // a live width, as a prop: `IntoProp<Sizing>` is implemented for `Signal<f32>` and
    // `Computed<f32>`, so the signal carries the number, not a `Size`
    let rail = win.map(|v| v.w * 0.2);
    view! {
        <g w="fill" min_w={280} max_w={600} />
        // the same box as one value: numbers and words, no `Size::…` in sight
        <g w=clamp(280, "fill", 600) />
        <g h=clamp(120, "fit", 320) />
        <g w=clamp(45, "fit", 720) />
        // and a bound that moves: `clamp` takes the same `Px` a spacing prop takes
        // NB (corrected): min_w/max_w take plain values only (Px); the moving bound
        // is the Sizing signal itself, clamped in the closure:
        <g w={rail.map(|v| v.clamp(v * 0.5, 600.0).into_sizing())} />  // sketch
    }
}
```

**Today** the size grammar is five values and no bounds —
`fill | fit | fold | <px> | <pct>` (`foundation/sizing.rs`, `value_parser/layout.rs`) — and
`Size` has no min or max at all, so the *only* way to cap a box is to clamp the number in
Rust before it reaches the prop. T1.3 gives the box its two bounds as props; this item gives
the three numbers a **value type**, `Sizing { min, size, max }`, and makes `clamp` a plain
function over it.

**Is the live form reactive?** Yes — but only through `w`/`h`, and that is the
design, not a limitation: `w={rail}` is a live prop, so the bound updates every
frame the signal moves. `min_w`/`max_w` are static by the same rule T1.19
states for `clamp`: a prop that both bounds and moves is two concepts in one
name. The moving bound is the `Sizing` signal itself:

```rust
<g w={rail.map(|v| sizing(v.clamp(v * 0.5, 600.0)))} />   // live, bounded, one prop
<g min_w={280} max_w={600} />                              // static, plain props
```

**Why not `w="clamp(280, fill, 600)"`, the string.** It was the first draft of this item and
it is wrong, for three reasons in order of weight:

| | |
| :--- | :--- |
| **It cannot be live** | a string prop is `Prop::Static` by construction, so the moving-bound case above — the one a real page hits first, because "no wider than 60 % of the window" is the whole reason to want bounds — stays three props. A grammar that covers half a concept leaves the other half on the old spelling |
| **It puts a computation in the parser** | `parse_prop!` is a *parser*: tokens in, a value out. A clamp arm would be the first grammar in the tree that evaluates, and it would be untestable without expanding a `view!`. As a function it is a line of Rust with a unit test, and §9 already refuses `calc()` with exactly this argument — "arithmetic belongs in Rust where it is typed and testable". A `clamp` grammar takes that back on the one concept whose whole content is arithmetic |
| **It costs more, not less** | the size grammar returns one `Size`; bounds are three values. The arm has to return a compound anyway — so it needs `Sizing` *and* a parser arm. The function needs `Sizing` and no arm |

**No macro work at all**, which is the part worth knowing: an attribute value that is not a
string literal already falls through to a plain builder call
(`elements/macros/src/engine/prop_value.rs`), so `w=clamp(…)` is just
`pub fn w<P: IntoProp<Sizing>>(p: P)`. The diff is the *type of the field*, and
`Sizing: From<f32>` / `From<&str>` / `From<Size>` keeps `w=240`, `w="fill"` and `w={sig}`
compiling untouched. **The DSL surface does not change; the crate types do** — which is why
this is Tier 1 and not Tier 5.

Two boundaries, so the type does not spread: **only `w` and `h` take a `Sizing`**;
`min_w`/`max_w`/`min_h`/`max_h` keep taking a plain `Size`, because a bound is a size and
`min_w=clamp(…)` says nothing. They write into the same three fields, so the four props and
the one function are two spellings of one value. And `clamp`/`pct`/`fill`/`fit`/`fold` sit in
the prelude beside `use_signal` — a prop function a reader has to import by path is a prop
function nobody finds.

**The family, and the rule it sets.** `clamp` is the first *stateful prop function* — a free
function returning a value a prop accepts — and the pattern outlives the function. Anything
whose value is a computation rather than a literal gets one:

| Function | Returns | What it replaces |
| :--- | :--- | :--- |
| `clamp(min, base, max)` | `Sizing` | two extra props, or a `.min().max()` in the caller |
| `pct(45.0)` | `Size` | `"45%"` inside a Rust expression, which parses at mount and panics on a typo |
| `fill()` / `fit()` / `fold()` | `Size` | `Size::Fill` — so a computed base reads `clamp(280, fill(), max)` |

`Size` for the arguments and `Sizing` for the result is the whole shape: a bound and a base
are plain sizes, and only the combination carries bounds.

The rule this establishes, now in §0.1: **a grammar parses, a function computes.** A string
earns its place when the value is a constant a designer pastes (`fill="#18181BCC"`,
`shadow="0 8 24 #00000040"`, `p="12 16"`); a function earns its place when the value is
computed or live. No concept gets both spellings *for the same computation* (T0.5) —
`w="45%"` stays the taught form because a constant percentage is a pasted literal, and
`pct(x)` exists for the computed one.

**Rules** `min` wins over `max` when they cross (T1.3); a percentage bound resolves against
the parent's content box like any other percentage, and against an indefinite parent it is
`0` (the deliberate behaviour, `dsl.md` §3.5). **Cost** one struct, three constructors and
their `From` impls in `foundation/sizing.rs`; `IntoProp<Size> for &'static str` (one line, so
a bound can be written `"fill"` — it goes through `From<&str>`, which panics on a typo, and
a panic at mount is the loud dev failure the eighth rule asks for); `Option<Size>` →
`Option<Sizing>` on the group and leaf props (mechanical); and one diagnostic — a size string
that begins `clamp(` must say *"`clamp` is a function: `w=clamp(280, \"fill\", 600)`"* rather
than "invalid size". **Order** land together with T1.3: they share the storage. **Breaking**
no.

#### T1.20 `use_input().reveal(&ref)` — a reveal that is not a focus change — LANDED (mechanism in keep_dont_delete Phase 3)

```rust
#[component]
fn Find(results: Signal<Vec<Row>>) -> impl IntoElement {
    let input = use_input();
    let hit = use_element_ref();
    view! {
        <ScrollView handle={scroll} width="fill" height="fill">
            <g col>
                <for each={results.get()} key={|r| r.id}>
                    <g ref={hit} w="fill" />
                </for>
            </g>
        </ScrollView>
        // today: reach for the scroll handle, unwrap the rect, pick a margin, read the
        //        reduced-motion policy yourself, and you still have not registered the
        //        nested chain the focus reveal uses
        // proposed: the same path Tab already takes, one call
        // NB (corrected): the landed entry point keeps the scroller chain on the
        // caller — "which views enclose a row is knowledge the view has":
        <g on:click={move |_| input.reveal(&hit, &scrollers)} />
    }
}
```

**The mechanism has landed** (`keep_dont_delete/archive/ui-ux-roadmap.md` Phase 3) and it is more than a scroll call:
`ScrollHandle::reveal(rect, margin, smooth)`, `animate_to` with a retargetable spring,
`viewport_rect`, a pure `reveal_goal(rect, viewport, axis, offset, max, margin)`, a
nearest-first scroller chain registered by `Focusable::scrollers([...])`, `resolve_reveal`
run in `use_effect_post_layout` (geometry and `max` are only final after layout), one
scroller per frame innermost first, at most eight levels outward, cancellation when the
user wheels or drags, and an instant jump when reduced motion is set. So "press Tab and
land on the thing" works today, and **none of this is engine work**.

What is missing is the *non-focus* caller. The three values a reveal needs are split
across two objects a view holds neither of: geometry on the `ScrollHandle`
(`reveal(rect, …)`, `viewport_rect`, `axis`), and *policy* on the input controller — the
`scroll-margin` default of 8 px and `InputPolicy::reduced_motion`. So a view that reveals
a row because a filter changed reassembles the policy by hand, and it cannot register the
nested chain at all, because `scrollers` is a property of a focusable, not of a click
handler.

`InputController::reveal(&ElementRef, &[ScrollHandle])` (with `reveal_when` for the `if @`
path) closes that: it takes the rect from the ref and pushes it through `resolve_reveal`,
so the — NB (corrected): the landed signature (`riode-input/src/controller.rs:306`)
deliberately keeps the scrollers on the caller, so the original one-argument
`reveal(&hit)` spelling cannot compile; the item's remaining work is the `use_input()`
exposure, not the controller entry point, which exists. So the
margin, the reduced-motion jump, the spring, the cancellation and the nested chain are the
ones the Tab path already uses. `&ElementRef` rather than a rect so the caller cannot pass
a stale rect it computed itself.

**Cost** one entry point on the controller plus one on `use_input()`, reusing the reveal
queue that exists; no engine, no scene, no new state. **Breaking** no. **Not in scope**:
`ScrollScope`'s ambient chain lookup, which the roadmap deliberately left out.

NB (the two-arg stopgap is not the destination). The landed
`reveal(&ElementRef, &[ScrollHandle])` forces every caller to name the
enclosing scrollers — capture noise for the common case, and wrong the day a
row moves under a new scroller. The target API is **zero captures**: each
`ScrollView` grants its `ScrollHandle` through a context stack (the same
nearest-first chain the focus path already resolves, minus the registration
ceremony), and `reveal` walks it from the ref:

```rust
<g on:click={move |_| input.reveal(&hit)} />        // the hit is the only capture
// mechanism: <ScrollView> grants its ScrollHandle in a context; reveal
// resolves the enclosing chain nearest-first — the knowledge moves from the
// caller (who holds it by accident) to the view that encloses the row
// (which holds it by construction). The explicit-chain argument stays as the
// escape hatch for a chain context cannot see.
```

#### T1.21 `blur={8}` — a frosted pane without naming a pass — LANDED

```rust
#[component]
fn Sheet() -> impl IntoElement {
    view! {
        // today: the only spelling, and it is the pipeline's word for it
        <g composite={Blur::new(8.0)} fill="#18181BCC" rounded=16 />
        // proposed: the effect, not the stage that implements it
        <g blur=8 fill="#18181BCC" rounded=16 />
    }
}
```

**Today** `Blur` exists, works, and has its own WGSL — but `Blur` is a *backdrop* pass
(`Needs::backdrop(true)`: it samples what is behind the box), so it was reachable only
through `composite` — a stage chain named after nothing a reader can recognise. NB
(corrected): `blur=` **shipped** (`#[prop(name = blur, order = 850, args = f32)]`,
`props.rs:137`) and the pass was rewritten as a `pass_apply` body; the paragraph above
describes the pre-landing tree. The rule it applied stands: the author says the effect,
the pipeline keeps the phase.

**Cost** one `#[prop(name = blur, order = …)]` on the group that appends `Blur` to the
composite chain, one schema entry, no engine change and no new pass. **Breaking** no.

**Not in scope, and worth recording**: CSS's `backdrop-filter` is a *chain* —
`blur(8px) saturate(1.2)` — and this tree has no colour-matrix pass, so a
`backdrop="blur 8 saturate 1.2"` grammar would ship with one member. §9 keeps the chain
until a second effect exists; `blur=` is the one that has a shader today. (`filter:` on the
box's *own* paint is a different chain and is also §9.)

### 4.5 Layout management — the model, and a cookbook

The layout items are scattered across four tiers because they cost different amounts, but a
reader needs the *model* in one place. It is four sentences, and everything else in this
document is a consequence:

1. **A box has one size and two bounds.** `w`, `min_w`, `max_w` — never a fourth concept
   (T1.3, T1.19), and the three of them are one value, so `w=clamp(280, "fill", 600)` is the
   same box written once. `fit` is content, `fill` is the parent, `fold` is fill without the
   floor.
2. **A box has one direction, two distributions and one content distribution.** `row`/`col`,
   `justify="between"` for the main axis, `items="center"` for the cross axis, `content=`
   for the lines of a wrapped box (T2.1, T3.6).
3. **A grid is that same flow with a column count.** Not a second algorithm (T4.3).
4. **Nothing else exists, and that is the design.** No `display` (a box flows or it does
   not), no `float`, no `position: relative` nudges (that is `x`/`y`), no `calc`, no
   container queries (a signal is the idiom). §2 states why each is deliberate.

A cookbook, so the model is checkable against real pages:

| What a page needs | Spelling after this plan | Needs |
| :--- | :--- | :--- |
| a centred column, capped at 600 | `<g w="fill" max_w={600}>` inside `place="center"` | T1.3, T2.1 |
| at least 280, prefer the room, at most 600 | `<g w=clamp(280, "fill", 600)>` | T1.19 |
| a 70/30 split | `<g grow={7}>` `<g grow={3}>` | T1.2 |
| a sidebar that never gives way | `<g w={280} shrink={0}>` | T1.1 |
| a toolbar row: title fixed, description ellipsised | `shrink={0}` + `overflow="ellipsis"` | T1.1 |
| a grid of cards that reflows | `<g cols="repeat(auto-fit, 180)" gap={12}>` | T4.3 |
| a hero at the window's size | `<g w="100vw" h="100vh">` | T3.3 |
| a 16:9 media box filling its column | `<g w="fill" aspect_ratio="16/9">` | ✓ today |
| a header pinned while the list scrolls | `<g position="sticky" top={0}>` | T6 |
| a corner badge that still grows the card | `<g position="absolute reserve" anchor="top-right">` | T3.5 |
| a dialog over everything | `<g position="fixed" layer="overlay">` | T3.2 |
| jump a row into view | `input.reveal(&row)` | T1.20 |
| hide a step but keep its slot | `<g visible={false}>` | T1.9 |
| drop a panel's space, keep its state | `<g display="none">` | T5.4 |
| a heading that wraps with a ceiling | `<text max_lines={2} overflow="ellipsis">` | ✓ today |

Three questions this table leans on, answered once: a percentage of an indefinite parent is
`0`, not content (`dsl.md` §3.5); `min` beats `max` when a clamp is inverted; and an
absolute box measures against its **direct** parent's content box, which is why
`w="fill" h="fill"` on an absolute child is `inset: 0` and needs no new prop.

---

## 5. Tier 2 — renames: the old word is removed

Four props whose name contradicts what they do. Each is *removed* rather than aliased, and
the distinction from T5 is the one from §0.1: an alias keeps a wrong mental model alive in
code that still compiles. `surface` teaches nothing, so it can live on as an alias; `align_h`
teaches "horizontal" for a main axis, so every view that keeps compiling keeps the bug.

The migration is a compiler's job, which is what makes this tier cheap despite touching
~131 call sites in `examples/`: three `sed`s, then the compiler names whatever a regex
missed. Two of the four also add a *grammar* (`gap="8 16"`, `position="absolute reserve"`).

#### T2.1 `justify` / `items` / `place` — and `align_h`/`align_v` are deleted — LANDED

```rust
#[component]
fn Bar() -> impl IntoElement {
    view! {
        // today: align_h is the MAIN axis, so in a col it is vertical; align_v is CROSS
        <g row align_h="between" align_v="center" />
        <g col align="center" />                  // both axes, one value
        // proposed: the names the web already taught, one prop per CSS property
        <g row justify="between" items="center" />
        <g col place="center" />                  // both axes, one value
        <g row place="center between" />          // <cross> then <main>, as in place-*
    }
}
```

Three names replace three, and their value sets stop being one enum pretending to be two:

| prop | CSS | values | today |
| :--- | :--- | :--- | :--- |
| `justify` | `justify-content` | `start` `center` `end` `between` **`around`** **`evenly`** | `align_h`, minus the two bold values |
| `items` | `align-items` | `start` `center` `end` `stretch` (`baseline` when T6 lands) | `align_v` |
| `place` | `place-items` / `place-content` | `<cross>` or `<cross> <main>` | `align` (both axes, one value) |

**What that fixes beyond the names.** `PhysAlign` is one enum with `Between` and `Stretch`
in it, and `Between` only means anything on a main axis — so `<g row align_v="between">`
is accepted today and silently resolves to `Start` (`resolved_layout`). Typing the props to
the enum each axis actually uses turns that into a parse error at compile time, and lets
`PhysAlign`, `as_distribution()`, `as_alignment()` and the fall-back doc delete. The rename
is the occasion; the type split is the win.

**Two values are genuinely missing, and they are arithmetic in the function that already
distributes.** `Distribution` is `Start | Center | End | SpaceBetween`
(`foundation/alignment.rs`), so `justify="around"` and `justify="evenly"` are two variants
plus the space division in `allocate_main` next to `SpaceBetween`'s. There is no CSS
alignment capability other than these left out: `baseline` needs text ascent (T6), and
`align-content` for wrapped lines needs line bands distributed on the cross axis (T3.6).

**The rename also removes a collision.** `align` on `<text>` is `text-align`; `align` on
`<g>` was "both axes". One word, two meanings, one tag apart. After this item `align` means
text alignment only, and a box uses `justify`/`items`/`place`.

**Migration** `align_h="x"` → `justify="x"`, `align_v="y"` → `items="y"`,
`align="z"` → `place="z"`; 131 sites in `examples/`, 16 in `crates/`, all mechanical, and
`align_h_when`/`align_v_when`/`align_when` become `justify_when`/`items_when`/`place_when`.
**Cost** three schema rows, six shorthand methods, two `Distribution` variants, one pair
grammar, and the deletion of `PhysAlign` and its two mapping functions. **Breaking** yes, by
design — and it is the only item in this tier that removes a name.

#### T2.2 `gap=` takes two values — and the axis names stop lying — LANDED

```rust
#[component]
fn List() -> impl IntoElement {
    view! {
        // today: in a col, gap_x spaces the rows VERTICALLY
        <g col gap_x=8 gap_y=16 />
        // proposed: the CSS pair, positional, same order as `p="10 20"`
        <g col gap="8 16" />
        // and where only one axis is set, a name that says which
        <g col gap_main=8 />
    }
}
```

`gap="<main> <cross>"`, one to two values, parsed at compile time by the same grammar
`p="10 20"` uses (`value_parser/layout.rs`). Reusing the existing positional convention is
the whole change: no new parser, no new concepts. `gap_main`/`gap_cross` alias the two
existing setters. **Breaking** no.

The renames above do not fix the underlying complaint from §1 (a) — that `gap_x` means
*main* and therefore vertical inside a `col`. Naming the main/cross pair honestly is the
additive half; making `gap_x` mean x is a behaviour change and lives in T5.5.

#### T2.3 `layer` — a paint order, not a position — LANDED (`layer="overlay"` lowers through the group syntax; the builder owns the grammar)

```rust
#[component]
fn Dropdown() -> impl IntoElement {
    view! {
        // today: is_overlay is a paint-order clamp, named as though it were a position
        <g absolute anchor="top" is_overlay={true} />
        // proposed: one word for the paint layer, shared with T3.2's window-anchored boxes
        <g absolute anchor="top" layer="overlay" />
    }
}
```

`is_overlay` raises paint order and clamps against siblings; it is not `position: fixed`,
and the attribute name teaches the opposite. `layer="overlay"` says what it does, and it is
the same prop T3.2 needs for a box anchored to the window — one vocabulary for one concept
instead of `is_overlay` here and `layer` there. **Breaking** no (alias).

#### T2.4 `w="fill-min"` — `fold` inside the size grammar — LANDED

```rust
#[component]
fn Scroller() -> impl IntoElement {
    view! {
        // today: "fold" is the scroll-child idiom — fills the room, asks for none of it
        <g w="fold" h="fold" />
        // proposed: same grammar, a value that says what it does
        <g w="fill-min" h="fill-min" />
    }
}
```

This is one line in `parse_size` (`value_parser/layout.rs`), not a new prop: the size
grammar already has `fill`, `fit`, `fold`, px and `%`, and `fill-min` is a fourth
spelling for the second one. Keeping `fold` working costs nothing. **Breaking** no.

Note what is *not* here: no `fill_min={}` prop. A size is already a one-slot grammar;
adding a second prop name for a variant of that slot is the mistake T0.5 and T5.1 exist to
undo.

#### T2.5 A container owns its text — and the axis belongs to the tag — LANDED

```rust
#[component]
fn Counter() -> impl IntoElement {
    view! {
        // today: a text element per run, and the flow stated as an attribute
        <g col gap={8}>
            <text s={14} weight={700} color="#ffffff">"+1"</text>
        </g>
        // now: the container's own runs, styled by the namespaced text: props
        <col gap={8} text:fs={14} text:fw={700} text:color="#ffffff">"+1"</col>
    }
}
```

Two changes, one idea: a container is where content lives, so it should not need a child
element to hold a string, and it should not need an attribute to say which way it flows.

**Text runs.** A raw string child of `<g>`/`<col>`/`<row>` lowers to an anonymous text
leaf — an ordinary child of that container, built from the container's typography
template. The template is addressed through the `text:` namespace (`text:fs`, `text:fw`,
`text:color`, … 27 attributes) because `color` and `fill` already mean paint on a box,
and because a namespace is what makes "this styles *my* runs, not my descendants"
sayable. The text element's own props lose their short-of-a-word spellings: `s` → `fs`,
`weight` → `fw`.

**Nothing is inherited.** `<g text:fs={9}><g>"Hello"</g></g>` leaves `"Hello"` at 14 px:
the outer box has no run of its own, and the inner one resolves from its own defaults.
That is the point of the template living on the container rather than in a cascade —
there is no cascade to design, and none to debug.

**The axis is the tag.** The flow vocabulary (`gap`, `gap_x`, `gap_y`, `justify`, `items`,
`place`, `cols`, `content`, `flow_wrap`, and the static `col`/`row` flags) moves off
`<g>` and onto `<col>` and `<row>`, which are `<g>` with a main axis baked in — same
element, same props, one preset line each. `<g>` becomes a content box and *refuses* the
vocabulary at the gate, naming the two tags: an axis you cannot state is an axis you
cannot be wrong about. The one exception is an axis chosen at runtime —
`if @vertical == "vertical" { col }` stays legal on a `<g>` — because a scroll viewport
genuinely picks its axis from a signal.

**Cost** one arena node per run, exactly what the `<text>` it replaces cost — the snippet
above is one line shorter, not one node lighter. Plus a 27-row `text:` table that delegates to
the existing text setters so the two tags cannot drift, and a `FLOW` flag on the property
table. No engine change: `NodeKind` is `Group | Leaf`, and the run is a leaf.
**Breaking** yes, deliberately: `s=`, `weight=`, `<g col>`, `<g gap={8}>` are compile
errors with a hint. 85 corpus files migrated in one pass. Reference: `.agents/skills/riode-dsl.md` §7.5.

---

## 6. Tier 3 — new engine state and concepts on existing elements

These do not add an element or change the shape of the API, but they do add a thing to
learn. Each is only worth it if the ergonomic return is large, which is why there are five
of them and not fifteen — and why two of the five (T3.4, T3.5) are *reuses* of a mechanism
the solver already runs rather than new machinery.

#### T3.1 `@hovered` / `@pressed` / `@focused` — state without a handler — LANDED

```rust
#[component]
fn Button(label: String) -> impl IntoElement {
    view! {
        <g row justify="center" items="center"
           p=10 rounded=10 cursor="pointer" fill=0x1C1C22 on:click={|_| go()}
           if @hovered { fill=0x27272A }
           if @pressed { fill=0x3F3F46 }>
            <text s=13>{label}</text>
        </g>
    }
}
```

**Today** every interactive box pays four lines (`on:pointer_enter`, `on:pointer_leave`,
a signal, a `.map`) to express what every UI on earth does — and `if @hovered` will not
even compile without a sibling `@hovered={…}` declaration, because an axis is currently
something the view writes. Making it intrinsic is a change of *ownership*, not of
syntax, so it has its own design: **§11**. **Cost** hover and press tracking already
exist in the router; the core addition is one handle type and a dirty flag, and the
element's part is a three-line `impl HasAxes`. **Breaking** no.

#### T3.2 `fixed` + `layer="overlay"` — LANDED (clip exemption already covered by the own-window compile rule)

Landed: `Position::Fixed` measures and anchors against the WINDOW surface —
`place_absolute` resolves `fixed` children with the window dims from
`arena.window` (seeded each pass by the scheduler from the root constraints)
and stores their rect in window coordinates, so a fixed box ignores the
parent's content box and padding entirely. The `fixed` keyword parses on
`<g>` (and any `position=` enum prop). Open: the scene must exempt a fixed
box's chunk from inherited ancestor clips/scroll so a window-anchored box
escapes a clipped ancestor (placement is already correct; only painting
follows the ancestor's clip today).


```rust
#[component]
fn Shell() -> impl IntoElement {
    view! {
        <g w="fill" h="fill" col>
            <g w="fill" h="fill" clip>{/* the page, scrolls */}</g>
            // today: is_overlay inside a root-sized box, one per layer, by hand
            // proposed: anchored to the window, painted last
            <g fixed bottom=0 left=0 right=0 h=56 layer="overlay"
               fill=0x18181B p=12>
                <text s=12>"status bar"</text>
            </g>
        </g>
    }
}
```

`is_overlay` is paint order only, so a tooltip or a toast must live inside a root-sized
box to be positioned against the window. `fixed` is a new containing block (the window)
and `layer="overlay"` is the paint layer — the same `layer` T2.3 introduces, which is the
argument for one word rather than two. **Breaking** no.

T5.4 turns `fixed` into `position="fixed"`, so if these land together the prop is written
once. **Lands in** core `foundation/sizing`-adjacent layout (`Position::Fixed`) plus
`pipeline/compile`, the only item in this tier that asks the solver for a concept it does
not have.

#### T3.3 `vw` / `vh` — sizes relative to the window — LANDED (all four units; `vmin`/`vmax` added to `Size`, resolved at layout against the fresh window)

```rust
#[component]
fn Hero() -> impl IntoElement {
    view! {
        // today: impossible; the window size is not a number a view can see
        <g w="100vw" h="60vh" />
        // today, the honest version: a root `fill` box and hope
        <g w="fill" h="fill" />
    }
}
```

Only meaningful after T1.13. The unit is sugar over "the window signal, resolved once";
the value is that `h="50vh"` is one prop instead of a signal plus a hook. The grammar takes
all four units while it is being written — `vw`, `vh`, `vmin`, `vmax` — because `vmin` is
one `min()` over two numbers already resolved, and "a square that fits the window" is the
one layout the other three cannot say.

#### T3.4 `disabled` — a state, not a convention — LANDED

```rust
#[component]
fn Submit(valid: Signal<bool>) -> impl IntoElement {
    view! {
        <g disabled={valid.map(|v| !v)} cursor="pointer"
           p=10 rounded=10 fill=0x6366F1
           // the engine owns the dim and the hit block; the view owns nothing
           if @disabled { opacity=0.45 }>
            <text s=13 color="#FFFFFF">"Save"</text>
        </g>
    }
}
```

**Today** "disabled" is `opacity` + not registering a handler + remembering to change the
cursor, repeated per control. This is a state flag the engine understands: it blocks
hits, refuses focus, and exposes `@disabled` for the view to style. **Breaking** no.

#### T3.5 `position="absolute reserve"` — placed by anchor, sized by the flow — LANDED

```rust
#[component]
fn Card(title: String) -> impl IntoElement {
    view! {
        // the badge hangs off the corner, and the card is still as tall as it needs to be
        <g col p=16 gap=8 w=280 fill=0x1C1C22 rounded=12>
            <g position="absolute reserve" anchor="top-right" mt=-8 mr=-8
               p=4 rounded=999 fill=0xEF4444>
                <text s=11 color="#FFFFFF">"3"</text>
            </g>
            <text s=15 weight=600>"{title}"</text>
            <text s=13 color="#A1A1AA">"body copy"</text>
        </g>
        // without the keyword: out of flow AND out of the measurement, which is CSS
        <g position="absolute" anchor="top-right" mt=-8 mr=-8 />
    }
}
```

**Today this is impossible, and it is the useful half of what `layout_presence="placeholder"`
was reaching for** (T0.6). An absolute child is dropped from every measurement — the
`is_absolute` test in `classify_children`, `measure_group_intrinsic` and `compute_min_size`
comes before anything else — so a badge anchored to a corner cannot make its card one line
taller. The workaround is a spacer sibling, which then has to be kept in sync by hand.

The mechanism is a third bucket, and the two passes already disagree in the right way:
**the measure pass decides contribution, the place pass decides position.** So
`ChildBuckets` gains `reserved`, measured *with* `normal` (main-axis sum, cross-axis max,
inclusive of its margins) and placed *with* `absolute` (`resolve_absolute_child` against the
finished content box). It is the same idea as `grow`, applied to placement: one number the
solver reads in a second place.

Semantics, stated once because there is no CSS precedent to lean on: a reserved child
contributes **as if it were in the flow at its measured size**, and is then placed by its
anchor. So in a `col` it adds its height to the parent's content height; its margins still
count; it never takes a gap slot. If that is not what a view wants, `position="absolute"`
is the CSS behaviour and one word shorter.

**Cost** one `Position` variant carrying a `reserve` flag, one extra bucket, one extra term
in two measure loops. **Breaking** no (a new value on a new prop). Grammar rides T5.4:
`position="absolute reserve"` is a positional value plus a keyword, the same shape as
`stroke="2 #6366F1 2"`.

#### T3.6 `content=` — distributing the lines of a wrapped box — LANDED

```rust
#[component]
fn Tags(items: Vec<Element>) -> impl IntoElement {
    view! {
        <g row flow_wrap="wrap" gap="8 8" w=280 h=200
           items="start" content="between">
            {items}
        </g>
    }
}
```

**Today** `flow_wrap="wrap"` buckets children into lines and stacks them from the cross
start with the cross gap; `items` positions children *within* their line band. There is no
way to spread the bands themselves, which is CSS `align-content` — the third alignment
property, and the one a wrapped row of chips in a fixed-height card is missing.

`content` takes the `align-content` set (`start` `center` `end` `between` `around`
`stretch`), where `stretch` grows each band to fill the cross axis. The line bands already
exist as a computed structure in the solver (`FlowWrap`'s doc names them), so this is
distribution arithmetic over a `Vec` the layout pass already builds — the same function
T2.1 extends for `around`/`evenly`, applied to bands instead of children.

**Cost** one `Distribution`-shaped field on `LayoutConfig`, one distribution call over the
line bands. **Breaking** no.

## 7. Tier 4 — new elements and subsystems

Bigger surface, real code paths, and each one is only worth building once the tier above
is in place: a grid is not much use before `min_w`, and an input widget is not much use
before `@focused`.

#### T4.1 Inline `<svg>` markup — LANDED

```rust
#[component]
fn Bell() -> impl IntoElement {
    view! {
        <svg w=20 h=20 tint=0xE4E4E7>
            <path d="M12 2a6 6 0 0 0-6 6v4l-2 4h16l-2-4V8a6 6 0 0 0-6-6Z"
                  fill="none" stroke="#fff" stroke-width="1.6"/>
            <circle cx="12" cy="19" r="1.5" fill="#fff"/>
        </svg>
    }
}
```

**Today** this does not compile: `svg::build()` returns the same `ImageElement` as
`<img>`, so `view!` tries `path::build()` and fails. The design is already settled and
written down — `rstml`'s `raw_text_elements` makes the body one `RawText` node,
`to_source_text(true)` recovers the markup verbatim, and `bake_svg` already knows how to
rasterize a string. It stays a build-time raster; `tint=` (T1.6) is what makes a baked
icon usable. **Cost** one config line, one function split, one macro branch.
**Breaking** no.

#### T4.2 `Input` / `TextArea` — the widget over the editable run — LANDED

Landed as the `riode-widgets` crate. One shared `field` wrapper; `Input` pins
`single_line`, `TextArea` leaves it off. Pass-throughs carry the run's own names
(`s`, `lh`, `weight`, `color`, `caret_fill`, `selection_fill`, `max_chars`); the callback is
`on_input`, relayed verbatim; `value` is initial-content-only — the run owns the string
after mount. Defaults come from one `defaults.rs` (`ACCENT`, `FOCUS_RING_WIDTH`,
`PLACEHOLDER_MUTED`) so the ring and the selection band cannot drift apart.

Two deviations from the first plan entry, both earned:
- **The placeholder is an overlay, not a swap — and the run is always mounted.** The plan
  entry said "instead of", but a swapped-out run cannot take a press: the empty field's
  pointer-down had nothing to focus. The run is the box's only flow child, always alive;
  the placeholder is a dynamic-visibility absolute overlay that cannot take focus or
  selection (no handlers, not selectable) — the invariant survives, the mechanism changed.
- **Focus-within.** The router wrote the `focused` bit only on the focused leaf, which
  carries no axes mask, so a wrapper's `if @focused` ring could never light. `set_focus`
  now walks the ancestor chain on both transitions (the `update_hover` pattern), one write
  path, dirty-mark on flip — proven in `focus_within_tests.rs`. An empty field's press takes
  focus through a minimal `input/focus_request.rs` (a queued request drained at dispatch
  end, resolving through the field's `ElementRef` to its first editable leaf).

```rust
#[component]
fn Search() -> impl IntoElement {
    let q = use_signal(String::new());
    view! {
        <Input value={q} placeholder="Search" s=14 w=280 h=36
               rounded=8 p=10 fill=0x18181B
               single_line max_chars=64
               on_input={|next: &str| q.set(next.to_owned())} />
    }
}
```

**Today** the hard part already exists and is documented nowhere: an `editable` `<text>`
run takes typing, Enter, Backspace/Delete, paste and inline IME, and reports through
`on_input`. What is missing is the box around it — placeholder, padding, focus ring,
shrink-to-fit, a caret colour default. **Breaking** no (a new component).

**The plan entry (written before code, as this item demands):**

`Input` and `TextArea` are one component each in a new **`riode-widgets` crate** (§10.5's
home for composed-element widgets), and both are *nothing but* a box around the editable
run. The contract, in order of importance:

1. **Nothing invented.** The widget forwards the run's own surface — `s`, `lh`, `weight`,
   `color`, `caret_fill`, `selection_fill`, `max_chars`, `single_line` — as pass-through
   props with the same names. A widget prop that renames a run prop is a T0.5 violation.
2. **`on_input`, never `on_change`.** The plan's example renamed the callback; the NB below
   kills that. The widget's callback IS the run's callback, forwarded verbatim.
3. **Placeholder** is the one new idea: the widget renders a second, non-editable, muted
   run *instead of* the editable run while `value` is empty — not layered under it, so a
   placeholder never takes focus or selection.
4. **Focus ring**: `if @focused` on the wrapper box with a default ring (`stroke`), which
   the T5.8 mask machinery already evaluates; the wrapper declares `focused` and the run
   takes focus on press.
5. **Defaults**: `caret_fill` and `selection_fill` to the accent the toolkit uses elsewhere;
   `single_line` on `Input`, off on `TextArea`; `max_chars` unset.
6. **Shrink-to-fit** is the run's own sizing — the wrapper is `fit` in the text axis.

What it refuses: no `on_change`, no value/`on_input` split (the signal IS the value), no
built-in validation, no label/field wrapper (composition's job). `Input` = the wrapper with
`single_line`; `TextArea` = the wrapper without it. The crate depends on `riode-elements`
only, never on an engine.

The widget is a *wrapper*, so everything the run already takes must be passed through and
nothing invented: NB (corrected) `max_chars` and `single_line` are **text-element
fields** (`text/setters.rs:138-145`), not `LeafProps` fields — the original claim was
wrong about where they live, though the conclusion (pass them through, invent nothing)
stands, `s`, `lh`, `weight`, `color`, `caret_fill` and `selection_fill` come
from the text path, and `on_input` (not `on_change`) is the existing callback name — the
`on_change` above is the widget's own rename of it, and worth taking only because a form
reads `on_change`. Two names for one callback is a T0.5 violation, so: **keep `on_input`,
do not add `on_change`.**

#### T4.3 `cols=` — the flow with a column count — LANDED

```rust
#[component]
fn Gallery(cards: Vec<Element>) -> impl IntoElement {
    view! {
        // today: a component that needs a width number it cannot obtain
        <AutoGrid width={win.map(|v| v.w)} min_child=180.0 gap=12.0>{cards}</AutoGrid>
        // proposed: the container computes its own columns, every frame
        <g cols="repeat(auto-fit, 180)" gap={12}>{cards}</g>
        <g cols={3} gap=12>{cards}</g>
        <g cols="repeat(auto-fill, 120)" gap=8>{chips}</g>
    }
}
```

`AutoGrid` is a component with three defects that are all the same defect — it computes
layout in a place that has no layout:

- **it needs a width number it cannot obtain.** `width: Signal<f32>` must be supplied from
  outside, so it only works when the caller already knows the container's width; inside a
  `fill` parent of unknown width — exactly where a grid is wanted — there is nothing to pass.
- **it is frozen at mount.** The body reads `width.get()` once and builds rows from it, and
  a component body runs once (`.agents/dsl.md` §6). So resizing the window leaves the
  column count at whatever it was on the first frame. This is the same shape as the
  virtual-scroll bug `roadmap.md` II.18.24 records: a build-time `.get()` is a constant.
- **it invents boxes.** Every cell becomes a `<g w={child_w} h="fit">`, so the children's
  own sizing intent is overridden and their identities are rebuilt on each pass.

Nothing in `examples/` references it; `columns_for` has no other caller.

So the column count moves to the solver, where it is recomputed every layout like every
other number. `cols` is a **mode on the existing flow**, not a second layout algorithm:

| value | meaning |
| :--- | :--- |
| `cols={3}` | exactly three columns, cells share the width |
| `cols="repeat(auto-fit, 180)"` | as many 180-wide columns as fit; the last row's cells stretch to fill the row |
| `cols="repeat(auto-fill, 120)"` | as many as fit, cells keep 120 and the row keeps its leftover space |

The work is the arithmetic `columns_for` already has (`floor((avail + gap) / (min + gap))`,
then `(avail - gaps) / cols`), moved into the measure pass so the column count is an input
to sizing rather than a constant: cells are measured with a tight cross bound and placed in
row bands, which is the placement pass `flow_wrap` already runs.

**What it refuses, and why it stops there**: no column spans, no named tracks, no
`minmax()`/`fr` weights beyond equal, no explicit row heights, no 2D placement. Those need
tracks and a second constraint solver, which is what §2 calls deliberate to avoid; a page
that needs them wants a nested `row`/`col` or `cols` with a different minimum. Roadmap
II.10's rule applies — a capability is added with the thing that needs it, not before.

**Cost** one mode on `LayoutConfig`, the column arithmetic moved into `measure`, and cells
placed by the existing wrap band code. **Breaking** no (and `AutoGrid` is retired, not
deprecated — nothing uses it).

#### T4.4 Accessibility that is more than a marker — LANDED (tree + bridge + live AT-SPI socket)

Landed: `riode-a11y` plus the semantic fields. Core carries one `Accessibility` record
(role: an eight-variant `Role` enum with AT-SPI names; label: `Option<String>`; tab_index)
on `NodeStyle`, written at reconcile like every other group fact; `<g role="button"
label="Close" tab_index={0}>` lowers through the group schema. The new crate keeps the
accessible tree in sync (`AccessibilityExtension`: re-sample per frame, `Change` callback on
actual difference) and maps it to AT-SPI's shape — paths, role names, depth-first flattening
— as a pure, tested function. The remaining socket work (a zbus connection publishing
`GetItems` over `org.a11y.atspi.Registry`) has LANDED as `a11y/src/socket.rs`:
`AtspiSocket::register` walks session bus → `org.a11y.Bus.GetAddress` → a11y-bus connection
→ `RegisterApplication`, serves `/org/a11y/atspi/accessible/root` with `GetItems` over the
pure mapping, and `publish(tree)` swaps the snapshot in place. Feature-gated `atspi`
(default on); every failure degrades to a `None` socket, never a crash. Verified headless
only (the tests cover `GetItems` serving and the no-bus degrade); a screen-reader pass on a
real desktop is the developer's visual-verification item. Known limit, flagged rather than hidden: `tab_index`
reaches the tree but the focus walk does not honour it yet — that is the focus epic's
territory, not a silent no-op.

```rust
#[component]
fn IconButton() -> impl IntoElement {
    view! {
        <g role="button" label="Close dialog" tab_index=0
           on:click={|_| close()} on:key={|k| if k.code == KeyCode::Enter { close() }}>
            <svg src="assets/close.svg" w=16 h=16 tint=0xE4E4E7 />
        </g>
    }
}
```

Semantic markers exist internally and are exposed to nothing, so a screen reader sees an
unlabelled window. `role`/`label` on a box plus a platform bridge is the minimum honest
version. **Breaking** no.

#### T4.5 Scroll snapping — LANDED

Landed: `scroll/snap.rs` (`// Responsibility: Snap points — the offsets a snapping viewport
settles on after a gesture`). `ScrollSnap` is `none | start | end | center` — CSS
`scroll-snap-align`'s names, `snap_offset` playing `scroll-padding` (a `start`/`end` point
keeps that gap; `center` ignores it). The points are pure arithmetic over the content's
laid-out children (`SnapGeometry::offsets`, from `ElementRef::child_rects` — the same read
`VirtualScrollView` already depends on), clamped to `[0, max]` and deduped. The settle
decision is the snap point nearest where the motion lands on its own — for a fling, its
closed-form asymptote, so the snap and the natural stop agree about "here" — and the settle
glides at the brake rate. Hooked at the drag release only (`bindings.rs::snap_release`;
wheel/keys keep their own semantics this iteration); `VirtualScrollView` does not snap.
`scroll/snap_tests.rs`: nine tests. Unhooked deliberately: `proximity` (nothing asked for it;
`mandatory` semantics ship first), per-child `scroll-snap-align` overrides.

#### T4.5 Scroll snapping — original write-up

```rust
#[component]
fn Carousel() -> impl IntoElement {
    let sc = use_scroll(0.0);
    view! {
        <ScrollView width="fill" height=320 handle={sc} direction={Direction::Horizontal}
                    snap="start" snap_offset=16.0>
            {/* slides at 320 wide each */}
        </ScrollView>
    }
}
```

Requires the clamp to expose its geometry, so it is larger than the two props suggest.
**Breaking** no.

#### T4.6 Remote and async pictures — LANDED

```rust
#[component]
fn Profile(url: String) -> impl IntoElement {
    let img = use_async(move || fetch_image(&url));   // Signal<AsyncValue<ImageSource>>
    view! {
        <match {img.get()}>
            <case AsyncValue::Ready(src)>
                <img src={src} w=64 h=64 rounded=32 />
            </case>
            <case _>
                <g w=64 h=64 rounded=32 fill=0x27272A />
            </case>
        </match>
    }
}
```

LANDED (this iteration), exactly on that seam. `riode-image-assets/src/remote.rs`:
`fetch_image(url)` (and `fetch_image_with` against any `Transport` — the seam tests
and a TLS/pooling backend use) fetches bytes over the toolkit transport and
`decode_image` decodes to the shared premultiplied RGBA8 source — the same byte
convention the build-time pipeline produces, so a remote picture and a baked asset
are indistinguishable downstream. The network lives in the caller's dependency tree,
never in the engine; the state machine is `use_async` (riode-toolkit-util), and the
composition is the example above, unchanged. The platform question stands answered:
a fetch is a caller concern behind the `Transport` trait.

#### T4.7 An inspector overlay — LANDED

Landed as the `riode-devtools` crate (`crates/core/riode-devtools`): `Inspector` implements
`AppExtension` and is a pure consumer of the three existing surfaces — it samples every
non-empty box from the retained arena in `on_update`, picks the topmost box under the cursor,
and paints 1px outlines plus a hover badge (size · role · first `Solid` fill) through
`render_overlay`. `Ctrl/Cmd+I` or `F12` toggles it (the clipboard-chord precedent). The one
core addition is a read-only `Pass::solid_color()` hook (default `None`, overridden by
`Solid`) so a tool can read a chain's flat colour without reaching into the engine. Nine
unit tests over synthetic arenas. Visual behaviour (outlines on a real window) is the
developer's to confirm.

```rust
// .dev_console(...) draws logs today; the proposal is a mode that outlines every box
// and reports size/role/fill on hover, built on what already exists:
let ext = Inspector::new();          // impl AppExtension
App::config().extension(ext).run(Page);
```

`NodeQuery` gives rects by key, `FrameDiagnostics` gives counters, and
`AppExtension::render_overlay(&mut OverlayPainter, &OverlayCaps)` gives a painter bound to
the window. The inspector is a consumer of those three, not a new subsystem. **Breaking**
no.

---

## 8. Tier 5 — API-shape changes: this is where the DSL changes

The bottom of the ladder. Each of these changes something a reader already knows, so each
needs agreement, a deprecation path, and a reason worth the churn.

#### T5.1 The paint slots stop being attributes — DONE (this iteration)

```rust
#[component]
fn GlassPanel() -> impl IntoElement {
    view! {
        // today: four phase names, three constructors, one array literal
        <g w=320 p=16 rounded=16
           surface={[Fill::solid(0x1C1C2299), Glass::builder().sigma(12.0).build()]}
           underlay={Shadow::from("0 8 32 0 #00000060")}
           after_children={[Stroke::new(1.0, 0xFFFFFF1A)]} />
        // proposed: one prop per thing you can see, no phase, no constructor
        <g w=320 p=16 rounded=16
           fill="linear-gradient(#1C1C2299, #18181B99), frosted 12"
           shadow="0 8 32 0 #00000060"
           outline="1 #FFFFFF1A" />
    }
}
```

`underlay`, `surface`, `after_children`, `composite` are the five slots of `LayerPaint`.
They are a good pipeline and a bad vocabulary: `underlay` says nothing about a shadow,
`after_children` says nothing about a border, and splitting one visual result across two
attributes is why T0.5 exists at all.

**This is a rename of the authoring surface, not a change to the pipeline.** The
mechanism is already in the tree and already used: `riode-primitives/src/props.rs` declares
named props that carry their own phase and order —

```rust
#[derive(Clone, ViewProps)]
#[prop(name = stroke, order = 900, ctor = new, args = (f32, Color))]
pub struct StrokeProp(Stroke);
impl_chain_group_prop!(StrokeProp, after_children);
```

— so the phase is a constant in the prop's definition, one file, next to the stage it
belongs to. A new visual concept is one `ViewProps` struct and one grammar; it never
touches `view!`, `riode-core`, or the author's mental model.

| today | proposed | phase (internal) |
| :--- | :--- | :--- |
| `underlay={Shadow::from(…)}` | `shadow="0 8 24 0 #00000040"` | `underlay` |
| `surface={[Fill::solid(c)]}` | `fill="#RRGGBBAA"` | `surface` |
| `surface={[Fill::linear_gradient(…)]}` | `fill="linear-gradient(90deg, #a, #b)"` | `surface` |
| `surface={[Glass::builder()…]}` | `fill="… , frosted 12"` (a material list) | `surface` |
| `after_children={[Stroke::new(…)]}` | `stroke="1 #FFFFFF14"` | `after_children` |
| `after_children={[OutsetStroke…]}` | `outline="2 #6366F1 2"` | `after_children` (T1.8) |
| `composite={[Blend::new(…)]}` | `blend="overlay"` | `composite` |
| `composite={[Opacity::new(v)]}` | `opacity=0.6` | `composite` |

`fill` grows from "a colour" to "the material painted on this box": a colour, a gradient,
or an ordered list, which is exactly what `dsl-shorthands.md` §5 argues and why the answer
is neither "keep `surface`" nor "rename it to `material`". NB (corrected): the landed
`fill` is **colour-only** (`args = Color`, `define_color_prop`), so landing this row means
changing `Fill`'s `Args` — the gradient and material-list rows are new value shapes, not
aliases; and the table's `shadow="…"` row has **no target type anywhere** (there is no
shadow named prop, only `underlay=`), so a `ShadowProp` must be created, not renamed.

NB (the grammars are BUILD-TIME, not runtime): the view! macro already parses
literal props at compile time (`parse_prop!` → constructor tokens), so every
string row in the table lowers to the constructor at macro expansion — the
props machinery IS the well-integrated shorthand, and no runtime grammar
parser is ever built:

```rust
<g fill="linear-gradient(90deg, #101014, #1C1C22)"
   shadow="0 8 32 0 #00000060"
   outline="2 #6366F1 2" />
// lowered by the macro to:
//   .fill(Gradient::linear(90.0, [(0.0, 0x101014), (1.0, 0x1C1C22)]))
//   .shadow(Shadow::from("0 8 32 0 #00000060"))
//   .outline(OutlineProp::new(2.0, 0x6366F1, 2.0))
// a non-literal (a signal, an expression) keeps the constructor form — the
// same static/live split every other prop already has.
```
Keep the four old names as aliases forever; the dead `material`/`overlay`/`effect`
branches in `prop_value.rs` are still present (`prop_value.rs:60-70`) — they are dead
arms that never match, not code that "cannot compile today".

Landed: the named props exist and route on `<g>` — `fill` takes the paint
grammar (every colour spelling plus `linear-gradient(...)`), `shadow` the CSS
box-shadow grammar, `outline` width/colour/offset, `blend` and `opacity` and
`blur` and `mask` their own; the four old slot names (`underlay`, `surface`,
`after_children`, `composite`) remain as the escape hatch for multi-stage
chains. Grammars are build-time: `parse_prop!` lowers each literal to its
constructor at macro expansion; a non-literal keeps the constructor form. This
iteration added the missing table row: `stroke="1 #FFFFFF14"` — a new
`stroke` grammar arm (width, optional colour, black default) lowering to
`StrokeProp::new`, registered in the group schema, covered by
`props_tests::literal_grammars_lower_to_constructors_at_macro_expansion`.

The material list landed too: `fill="#101014, linear-gradient(...)"` parses
at macro expansion — top-level commas split the materials (paren-aware, so a
gradient's stops stay within theirs) — into `Paint::List(Vec<Paint>)`, which
`apply_group` flattens into ordered surface stages (the list never compiles
as one pass). One deviation from the table: `frosted <sigma>` is NOT a fill
arm, because glass is a composite-stage optical model over the finished box,
not a surface material — the frosted look keeps its own spelling (`blur=`
for the backdrop, `glass={...}` for the model) unless T3.2's containing-block
work revisits that. Proven by
`props_tests::a_fill_material_list_lands_as_ordered_surface_stages` and
`a_single_material_fill_is_not_wrapped_in_a_list`.

**What happens to the escape hatch.** A view that needs two stages in the *same* phase, or
an arbitrary chain, still needs the array form. Do not grow it back onto `<g>`: give it a
separate element (`<layer>` — a box whose children are stages, or `.surface(chain)` as a
Rust builder call for the rare case). `<g>` then has one prop per visible thing and no
forwarding slot, which is the whole point. **Breaking** no (aliases), **churn** high.

#### T5.2 A string form for every concept — LANDED (geometry + full shadow + radial + material list; frosted closed by ruling)

```rust
#[component]
fn Card() -> impl IntoElement {
    view! {
        <g w="fill" p=16
           fill="linear-gradient(180deg, #1C1C22, #101014)"
           shape="rounded 16, tl 24"
           mask="box 24, subtract band 60% 40"
           shadow="inset 0 1 2 #FFFFFF20"
           opacity=0.6
           transform="translate(0, -2) scale(1.01)" />
    }
}
```

Today a gradient needs `surface={[…]}`, a per-corner shape needs `Shape::corners(…)`, and
a mask needs `Mask::new(MaskBox::new(24.0)).subtract(MaskBand::new(0.6, 40.0))`. The
grammars are specified in `dsl-shorthands.md` §4 and the machinery exists (`parse_prop!`
is a compile-time grammar, and there are three touch points per prop). The opinion here
is real: it makes the DSL a small CSS and makes the Rust constructors the escape hatch
rather than the default. NB (ruling, from the T5.1 review): these grammars are
**build-time only** — the macro parses the literal and emits the constructor call; there
is no runtime grammar parser, and a non-literal value keeps the constructor form. The
static/live split is the same one every other prop already has. **Breaking** no, **churn** high.

Landed (this iteration): the three geometry grammars, as build-time
`parse_prop!` arms in the elements macros — `shape="rounded 4 8 16 8"` /
`squircle 24 3.2` / `rect` (to `Shape::*`), `mask="box(24) minus band(45,
40)"` with `plus`/`minus`/`and` combinators and optional feathers (to
`Mask::new(..).subtract(..)`), and `transform="translate 4 8 scale 1.2"`
(ops compose left to right, one number is a uniform scale, `skew` refused by
name until `Transform` grows it). `shape`/`transform` joined the LITERAL
schema flags, `mask` joined the group schema. Proven in
`props_tests::shape_mask_and_transform_takes_their_string_grammars` plus
parser unit tests in the macros crate. `w="fill"` and the size grammar were
already wired.

The shadow grammar grew the rest of its §3.2 spec: `inset`, `none`, the
one-number `elevation` form, and layered shadows (`"0 2 4 #a, 0 8 24 #b"` —
later layers take lengths only, because the stage is one shadow per node with
one colour; a colour or spread on a later layer is refused by name). The prop
now takes `args = Shadow` — the grammar emits the whole `Shadow` expression
(`web_like(..).add_layer(..).inset()`) instead of the args tuple.

`frosted` in the fill grammar: CLOSED by the documented deviation — glass is a
composite-stage optical model over the finished box, not a surface material, so the
fill list refuses it by design and the frosted look keeps its own spelling
(`blur=` for the backdrop, `glass={...}` for the model; see the material-list
ruling above). T5.2 is fully landed.

Radial-gradient: LANDED (this iteration). `Gradient` grew a kind
(`Linear { angle_deg } | Radial { center, radius }`) — `Gradient::radial(radius, (cx, cy),
stops)`, same stop table, same linear-light handling, same uniform lane layout
(`params = (count, center.x, center.y, radius)`, the center as a box fraction). The WGSL
moved to `fill/gradient_wgsl.rs` verbatim and a radial stage joined it (`t =
distance(uv·box, center·box) / radius`). The grammar arm parses
`radial-gradient(circle <radius> at <x> <y>, stops…)` (circle optional; fraction or percent
center; the shared stop grammar) in the same build-time parser; `ellipse`/`farthest-*` and
an implicit radius are refused by name — the GPU stage has no box-corner computation, so a
defaulted radius would be a silent lie. Naga-validated in all three phases
(`gradient_naga_tests.rs`); proven in `paint_grammar_probe.rs` and the macros parser tests.
The live split is untouched: a non-literal `fill` keeps the constructor form.

#### T5.3 Rich text: a paragraph with more than one style — LANDED (styled runs + interactive spans landed; per-span selection colours open)

```rust
#[component]
fn Terms(on_open: Rc<dyn Fn()>) -> impl IntoElement {
    view! {
        // today: impossible — one <text> is one TextConfig, one style
        <text s=14 lh="1.6">
            "By continuing you agree to the "
            <span weight=600>"Terms"</span>
            " and the "
            <span weight=600 color=0x6366F1 on:click={move |_| on_open()}>"Privacy Policy"</span>
            "."
        </text>
    }
}
```

The largest of the three, because it changes what `<text>` *is*: from a leaf to a
container with runs, and selection, caret and `on_input` then have to mean something
across runs. `runs.rs` currently merges a Parley line's runs into one sequence, so the
line-level machinery assumes one style. Do not start this without a decision about what
a selection offset means. **Breaking** no, **churn** high.

Landed (this iteration), with the decision made: **selection, caret and
`on_input` keep speaking byte offsets into the concatenated content; spans are
byte ranges of that same string.** Nothing in the offset machinery moves, and
a span never shifts an offset.

- `TextSpan` (`text/config.rs`): a range plus `weight`/`size`/`style`/
  `color` overrides; `TextConfig.spans` carries them; they join the shaping
  cache key (`SpanKey`), so two runs with different spans never share a
  layout.
- The builder: `append` / `append_span` — static content only, because a
  dynamic piece inside styled runs would shift every range after it.
- The shaper: one ranged `StyleProperty` push per override; Parley splits
  its glyph runs at style boundaries, so extraction needed no new work.
- Per-span colour: extraction stamps each glyph with its span's colour; the
  layout carries one glyph run per distinct colour (`runs_by_color`, built
  at shape time where the engine lives), and the paint walk emits one
  `DrawGlyphs` per colour. The renderer and scene format are untouched.
- The view grammar: `<text>` with children is one paragraph — string
  children concatenate in source order (which also fixes the old
  last-child-wins behaviour), and `<span weight= s= color= italic=>`
  contributes its text with a style scoped to exactly the bytes it adds.
  Dynamic pieces inside a styled paragraph are a compile error, named as
  such.

Proven end to end in `rich_text_probe.rs` (the plan's Terms paragraph: two
inks, one `DrawGlyphs` per colour) and three shaping/builder unit tests.

Interactive spans: LANDED — `on:click` on a `<span>` hit-tests the click's byte
(`caret_at_point` applied by the router through the `Primitive` content protocol, with the
caret's own window→leaf localization) and fires innermost-first, before the text node's own
handler (`LeafProps` now carries a `HandlerSet`, which also gives `<text>` its own
`on:click`). Handlers join neither `SpanKey` nor any style comparison; drag semantics
untouched. Proven in `rich_text_probe.rs` (six tests). Per-span colours inside selection
highlight bands: LANDED — `TextSpan.selection_fill` (excluded from `SpanKey` identity via
its own `PartialEq`), `selection_bands` overlays a coloured span's bytes on the base
highlight (`text/selection.rs`, three tests), `paint::emit` fills each band with the
span's chain or the run's fill; `selection=` attribute on `<span>` in `SPAN_ATTRS`.

#### T5.4 `display` and `position` — two facts, two props, no `placeholder` — DONE (this iteration)

```rust
#[component]
fn Toolbar() -> impl IntoElement {
    view! {
        // today: four spellings for two facts, one of which does nothing
        <g absolute w="fill" h=56 />
        <g visible={false} />
        <g layout_presence="absent" />
        <g layout_presence="placeholder" />   // a no-op (T0.6)
        // proposed: CSS's own three properties, one fact each
        <g position="absolute" w="fill" h=56 />
        <g display="none" />
        <g visible={false} />                 // T1.9: paint only
        <g position="fixed" bottom=0 layer="overlay" />   // T3.2
        <g position="sticky" top=0 />                     // T6, when it lands
    }
}
```

Three questions, and CSS already separated them: *is it in the flow* (`display`), *what is
it measured against* (`position`), *is it drawn* (`visibility`). The DSL has one prop per
question and a new one to learn, and two of the three answers are crammed into a third:

| Question | Prop after this item | Values | Today |
| :--- | :--- | :--- | :--- |
| is it in the flow / does it take space? | `display` | `flow` (default), `none` | `layout_presence="absent"`, `visible={false}` |
| what is it measured against? | `position` | `flow`, `absolute` (+ `reserve`), `fixed`, `sticky` | the `absolute` bool, `fixed` in T3.2, nothing for sticky |
| is it drawn? | `visible` | `true`, `false` | mapped onto `layout_presence`, so it also moved the box (T1.9) |

`position` carries one keyword beyond its value, `reserve` — `position="absolute reserve"`
is anchored like an absolute box and still counted by its parent's measurement (T3.5). It is
the placement half of what `layout_presence="placeholder"` was documented as doing, which is
why "tie `placeholder` to `position`" was half right: the placement half lands here, the paint
half is `visible` (T1.9) and nothing is left over.

The first draft of this item tried to fold all three into one `position` prop including
`placeholder` and `none`. That was the same mistake as the enum it replaced — a position
value that means "invisible" — and it is dropped. `LayoutPresence` survives internally as
the two-valued answer to the first question; `Placeholder` is gone (T1.9).

**Cost** one `Position` enum replacing `style.is_absolute`, one `Display`-shaped
two-valued field replacing `LayoutPresence` at the prop boundary, and alias mappers for
`absolute`, `layout_presence` and `visible`-as-space-removal. **Breaking** yes, with the
same release-note treatment as T1.9: `absolute` and `layout_presence` keep working forever;
`visible={false}` changes meaning once, and that is the point.

Implemented: `Position` (`foundation/positioning.rs`: `Flow`/`Absolute`) and `Display`
(`foundation/display.rs`: `Flow`/`None`, converting to `LayoutPresence`) are the prop
words; `NodeStyle.is_absolute` is now `NodeStyle.position: Position`, renamed through
the solver, compile, hit-test, DSL, and bindings. `display`/`position` accept static
values, signals, and closures (`Prop::map`); `position_when` joins `absolute_when`.
`fixed`/`sticky` wait for T3.2/T6 and `reserve` for T3.5 — the enums leave room for
them. `absolute` and `layout_presence` keep working as aliases; `visible` was already
paint-only (T1.9). Proven in `display_position_probe.rs`: `display="none"` frees the
slot, `position="absolute"` excludes the box from the flow and anchors it, the aliases
agree with the new spellings, and the builder takes the enums directly.

#### T5.5 `gap_x` / `gap_y` mean x and y — DONE (this iteration)

```rust
#[component]
fn Grid() -> impl IntoElement {
    view! {
        // today: in a col, gap_x is the VERTICAL gap and gap_y does nothing
        <g col gap_x=8 gap_y=16 />
        // proposed: x is horizontal, y is vertical, in every direction
        <g col gap_x=16 gap_y=8 />
    }
}
```

The last of the §1 (a) name lies, and the only one that cannot be fixed by adding a better
name: `gap_x`/`gap_y` are wired to main/cross, so inside a `col` they swap meaning, and a
wrapped `row` uses them for row-gap/column-gap — which is correct there and inverted
everywhere else. Adding `gap_main`/`gap_cross` (T2.2) gives the concept an honest name;
this item makes the *physical* names honest too, by pointing them at the physical fields
and letting `gap_main`/`gap_cross` keep the flow-relative meaning.

**Breaking** yes: a `col` that says `gap_x=8` today gets vertical spacing and would get
horizontal spacing after. That is why it is at the bottom of the ladder and not in T2 —
the compiler cannot warn, because both spellings are valid, so this needs a release note
and a grep of `examples/` (there are few) rather than a deprecation cycle.

Implemented: `LayoutConfig` carries the physical axes (`gap_x: Option<f32>`,
`gap_y: Option<f32>`) and folds them into the flow-relative `Gap` at the three solver
read sites (`effective_gap()`: measure, allocate, min-size) — an undeclared axis falls
back to `gap`, a declared one overrides it on that physical axis in every direction,
including wrapped flows. The shorthands stopped consulting `direction` at build time,
which also makes `gap_x_when`/`gap_y_when` correct for a conditionally-flipped
direction. Proven in `gap_axes_probe.rs`: `gap_y` stacks a col, `gap_x` in a col does
nothing vertically, `gap_x` spaces a row. `gap_main`/`gap_cross` (T2.2) keep the
flow-relative meaning for when they land.

#### T5.6 Explicit passthrough props — `props: GroupPositionProps` — DONE (this iteration)

Implemented: `GroupPositionProps` (`riode-elements/src/group/position_props.rs`)
carries strictly positional ops (w/h/x/y/z, the margins through `Px`, absolute)
as the same op-list shape as `GroupProps`. The `#[component]` props macro
detects an argument named `props` typed `*PositionProps`: the builder holds the
bundle directly, generates exactly the positional setters (forwarding into the
bundle), skips the surface geometry setters for those names (events and refs
stay on the surface), and passes the bundle to the body, which spreads it via
`<g {..props}>`. Facade re-exports it as `riode::GroupPositionProps`. Tests:
`group/position_props_tests.rs` (bundle lands on the box; bundle ==
attribute surface). The rejection closed: the component dispatch's fallback
arm is now `compile_error!` — an attribute the component (or the universal
surface table) does not carry is a compile-time error at the call site, not a
runtime panic. Layout props stay valid on bundle-less components by the
universal surface-setter table's design.

Original design:

```rust
#[component]
fn Arena(props: GroupPositionProps) -> impl IntoElement {
    view! {
        <g {..props} row clip>
            <text>"the arena"</text>
        </g>
    }
}

// the call site — positional props only: the box's size, margins, and self
// alignment. col/row, gap, and p are LAYOUT props: they modify how the
// component arranges its own children, so they never ride this bundle.
// fill/shadow/etc. are T5.7's marker forwarding.
<Arena w="fill" mx=8 align_self="end" />
```

**Today** the passthrough from a tag to a component's rendered box is an accident of the
component's return type: a lowercase tag lowers to `tag::build()` chained with whatever
setters the tag names (§1 of the audit), so a component whose body returns a
`GroupElement` silently accepts the whole `<g>` vocabulary, and one returning anything
else accepts only that type's methods. The component's declared API and its usable tag
API are different sets, decided by the body's return type — a leaky, implicit contract
nobody can read off the component's signature.

**Proposed** the passthrough becomes a declaration: a component that wants callers to
reach its box takes a prop — `props: GroupPositionProps` — and spreads it onto its own
`<g>`. The bundle is strictly **positional** — facts about where the box sits in its
parent: `w`/`h`, the margins (`ml`/`mr`/`mt`/`mb`/`mx`/`my`), self alignment. It
deliberately excludes every prop that modifies the component's **layout** — `col`/`row`,
`gap`, `p`, `justify`/`items` — because those decide how the component arranges its own
children, and a caller must not reach into that; and it excludes paint and stage props
(`fill`, `shadow`, `outline`, …), which are T5.7's marker forwarding. At the call site,
the positional attributes written on the component tag are collected at macro expansion
into that bundle and passed as the argument, exactly like `{..p}` spreads do today (the
`GroupProps` op-list machinery in `group/props.rs` is the existing mechanism; whether
the positional type is a subset of that bundle or its own struct is part of the design).
Everything else on the tag resolves against the component's *declared* args, so the tag
API and the component API are the same set again — visible in the signature, checked by
the compiler.

**What this buys** the surface-table special case (`SurfaceProps`, stamped post-hoc by
the generated builder) mostly dissolves into this mechanism — its size/margin/handler
fields are positional; its `w`/`h` are too; the rest of its fields are T5.7 markers;
`<video>`-style third-party elements gain the same path; and the audit's return-type
accident becomes a compile error ("`<Arena col>`: `col` is not a declared prop and the
component does not take a passthrough bundle" — a caller never re-lays-out a component's
insides). **Breaking** yes: a component that silently accepted `<g>` props today rejects
them until it declares the `props` argument — which is the point, but it is a churn item
across every existing component call site.

#### T5.7 Component prop markers — primitives participate in components — DONE (this iteration)

Implemented, then simplified the same session: the first cut asked the author
to list markers twice — `#[component(paint(fill, shadow, ...))]` next to the
`paint: GroupMarkerProps` argument. That was noise: the type suffix is the
whole contract. Now a component takes `paint: GroupMarkerProps` and nothing
else — `GroupMarkerProps` (`riode-elements/src/group/marker_props.rs`) is the
paint-side bundle, the same op-list shape as the other two bundles, holding
one op per marker NAME with a loud duplicate collision. The macro detects the
bundle by its reserved argument name (`paint`, mirroring the reserved
`props` positional bundle; the type suffix only validates — a mistyped
`paint` argument fails in the generated setters with an ordinary type
error), generates one builder
setter per marker in the FIXED standard vocabulary — `fill`, `shadow`,
`stroke`, `outline`, `blend`, `opacity`, `blur`, `mask`, `glass`,
`glass_tint`, `rounded`, `squircle`, the same set `view!` resolves on a
`<g>` (bound `impl IntoPropValue<<marker as GroupViewProp>::Args>`, so
literals, signals, and computed all satisfy it and a signal stays live), each
referenced through `::riode_primitives::props` so the author imports nothing
— and the body spreads `<g {..paint}>`; application order is the element's
`(ORDER, NAME)` composition, the same stage a direct attribute would land
in. This mirrors T5.6's rule (the reserved `props` argument IS the
positional bundle) and the universal surface-setter table: detection by
reserved name, vocabulary fixed in the macro, no per-component annotation. A marker outside
the standard vocabulary still rides the bundle the way any `<g>` named prop
does — `.prop::<M>(args)` on the bundle itself.
Facade: `riode::GroupMarkerProps`. Tests: `group/marker_props_tests.rs`
(marker recorded; duplicate panics; bundle lands in the paint stage; the
macro wiring carries a caller's `.fill(...)` onto the component's box).
Note: `M::Args` needs `Clone` for the shared-op capture — every current
marker satisfies it; making `Args: Clone` a `GroupViewProp` requirement is
left to the T5.8 pass if a counterexample appears.

Original design:

```rust
#[component]
fn Card(props: GroupPositionProps) -> impl IntoElement {
    view! { <g {..props} rounded=16>{children}</g> }
}

// a caller adds a primitive prop by name, not by wrapping in a <g>:
<Card fill="#1C1C22" shadow="0 8 24 0 #00000040" />
```

T5.6 makes positional props explicit; this item opens the paint side. `GroupViewProp`
(`view_prop.rs`) is already an open contract — `NAME`/`ORDER`/`EXCLUSIVE`, applied to
the element sorted by `(ORDER, NAME)` — and `riode-primitives` already attaches
`fill`/`shadow`/`outline` to `<g>` through it with no registry. What is missing is the
component-side participation: a derive on component args that marks which forwarded
values ride the marker contract (so a caller's `shadow="…"` lands in the underlay slot
with the right order, and duplicate markers collide loudly instead of silently
overwriting). The marker channel is deliberately separate from T5.6's
`GroupPositionProps` bundle: position is layout, paint is stage order, and the two do
not mix. With this, "a value, not a constructor" (rule §0.1) holds at component
granularity, and wrapping a component in a `<g>` just to paint it stops being the
idiom. **Breaking** no: additive next to T5.6's bundle.

#### T5.8 Component tag states — `if @hovered` on a component tag — DONE

Landed (final piece, the `selected` axis): the vocabulary's last unwritten state got its
write path, mirroring T3.4's disabled latch. `AxisBits` resolves `@selected` against the
declaration and latches it through the shared handle (`set_selected`); `<g selected={bool}>`
is a schema property whose reconcile latches the bit — with `false` clearing it, unlike
disabled's one-way latch, because selection is a choice that can be unchosen. Sibling
exclusion deliberately stays with the owner: an element never touches its siblings' masks.
`<g>`'s `AXES` declares `selected`, so `if @selected` compiles on any group. Proven in
`axes_condition_probe.rs::selected_latches_through_the_prop_and_resolves_the_arm`
(latched bit resolves the fill; the unselected twin paints nothing).

#### T5.8 — original write-up (steps 1–3 + mask sharing, superseded above)


Implemented (this iteration): `#[component(axes(hovered, pressed))]` parses an
`axes(...)` list, restricted to the engine vocabulary (hovered, pressed,
focused, disabled, selected — anything else is a compile error naming the
vocabulary; a duplicate is a compile error), and generates the component's
`pub const AXES: &'static [AxisSpec]` plus the `HasAxes` impl, declaration
order = bit order. Probe: `riode-elements/tests/component_axes_probe.rs`
(the annotation is the whole vocabulary; `HasAxes` agrees; order holds; the
component still builds).

Landed (steps 1–4 of `docs/research/axes-writer.md`, element-owned masks —
the recommended option A): the router writes `hovered`/`pressed`/`focused`
bits on the node's stored `AxisBits` handle and dirties paint on a flip;
`if @name` on a `<g>` reads the tag's own handle (minted per tag, or the one
an explicit `axes={handle}` attribute supplies) with a `declares` assertion
naming the tag on an undeclared name; a component's mask flows from the
builder (`axes_handle()`/`with_axes()`) through the body's implicit `axes`
parameter into its `<g axes={axes}>`, so the call-site, the body's arms, and
the router share one mask — proven end-to-end in
`component_axes_probe.rs` (hover → the body's fill compiles; unhover → it
withdraws). Hover tracking widened: a node declaring a hovered axis is
tracked even without handlers. External writes (input/engine) now re-apply
their paint bindings in the post-layout drain — without that, a conditional
prop's first evaluation froze forever.

Call-site RUNTIME arms landed under T5.9 (see below) — the `__when_*`
build-time-poll lowering for component tags is gone; a call-site arm now
packs into a `PropsWhen` bag and re-resolves at runtime on the shared mask.

Original design:

```rust
#[component(axes(hovered, pressed))]
fn Button(label: String) -> impl IntoElement {
    view! {
        <g row p=10 rounded=10
           if @hovered { fill=0x27272A }
           if @pressed { fill=0x3F3F46 }>
            <text s=13>{label}</text>
        </g>
    }
}

<Button label="go" if @hovered { shadow="0 0 0 1 #6366F1" } />
```

The axis vocabulary (`dsl/axis.rs`) and the `if @name` lowering are element-machinery
today: `view!` resolves a condition against the tag's `AXES` const, and only builtin
elements export one. A component tag cannot receive `@`-conditions
(`conditional-api.md` records this as a deliberate non-goal — right at the time, wrong
after T5.6/T5.7 exist). **Proposed**: an `axes(...)` annotation on `#[component]`
generates the `AxisSpec` list, the `HasAxes` impl, and the `pub const AXES` export from
one declaration (the generator macro the axis vocabulary never had — five hand-written
consts today), and the component's bits are the rendered root's bits, so the router
writes through the element the component already builds. The inner `if @hovered` arms
and the call-site arms then read the same mask. The open design decision is ownership:
component-owned `Axes` (the component is the state) versus root-forwarded (the box is
the state) — T5.6's root contract is the natural answer, but it needs a decision before
the macro is written. **Breaking** no.

---

#### T5.9 Component prop-when pass-through — `if @hovered { prop=value }` on a component tag — DONE

The problem T5.8 left: a call-site arm lowered to `.__when_<name>(cond,
value)` on the component's props builder, and the `__when_*` setters evaluate
the condition at BUILD time — always false for a hover condition. The fix is
not more mask work; the mask sharing already exists. The arm has to reach the
body, where the runtime-conditional machinery lives.

Design — an explicit bag, mirroring the axes handle:

- `dsl/props_when.rs` (new): `PropsWhen`, a clone-shared bag of `WhenEntry` —
  each carries the prop's `(ORDER, NAME, EXCLUSIVE)` identity, a
  `Rc<dyn Fn() -> bool>` condition, and an `Rc<dyn Fn(&mut LayerPaint)>`
  apply step. `PropsWhen::of::<P>(condition, args)` builds the entry from the
  prop marker: a static value is constructed (grammar parsed) once and shared
  through an `Rc` (no `Clone` bound on the value type — `ApplyGroupProp:
  Clone` covers the per-apply copy); dynamic and context values re-build on
  every application, under the paint refresh that evaluates them.
- Call-site lowering (`component_arms.rs`): `lower_component_conditionals`
  (the `__when_*` emitter) is gone. `component_when_entries` walks the
  conditional attributes, composes nested conditions with
  `condition_expression` against the exposed map (which
  `component_axis_arms` already seeded with `__caxes` reads), and emits one
  push statement per attribute — each closing over its own clone of the
  component's axes handle. A non-named key inside a component arm (e.g. `w`)
  is a named compile error: conditional attributes on a component tag apply
  named props.
- Threading: every non-custom `#[component]` gains an implicit trailing
  `props_when: PropsWhen` parameter (before the implicit `axes` handle; an
  own argument named `props_when` is a named compile error). The generated
  props builder carries the bag (`props_when` field + setter); `build()`
  passes it into the body call ahead of the axes handle. The implicit names
  join the arg list, so a zero-prop component still gets a well-formed call.
- Body-side application: `GroupElement::when(bag)` pushes each entry as a
  `GroupPropEntry` with `dynamic: true` and the entry's condition — riding
  the dynamic paint path, applied in `(ORDER, NAME)` order like the box's
  own conditional props. The view grammar gained `when={bag}` on `<g>`
  (`generic.rs`), consumed before named-prop lowering, `when=` twice is a
  named error. The body opts in explicitly — `<g when={props_when}>` —
  exactly like `axes={axes}`: no silent application to a box the body never
  named.

Proven end-to-end in `component_axes_probe.rs`
(`a_call_site_arm_reaches_the_body_box_through_the_bag`): a host view writes
`<Button label=... if @hovered { fill=0x27272A } />`; before hover the scene
compiles no fill material, after hover the caller's fill appears — the
condition re-resolved at runtime on the mask the router wrote to the
button's box.

Still open in T5.9's wake: exposed-attribute arms (`if @x={expr}` where the
call site backs the exposure) ride the same bag and now re-evaluate at
runtime too — a behaviour change from the build-time poll, in the right
direction. Conditional SURFACE props on component tags (`if @hovered { w=… }`)
remain unsupported by design — layout is not a paint concern; condition those
in the body with `*_when` setters. One capability was retired deliberately:
conditioning a component's OWN FIELD prop from a call-site arm
(`<Probe if @active { alternate=... }>`) is no longer expressible — the
arm's key must be a named prop. The old path existed only through the
`__when_<field>` builders, which polled the condition at build time — for a
signal that is always the build-time value, i.e. broken in exactly the cases
that mattered. demo1's compile probe now arms a `paint(fill)` marker instead.

---

## 9. Tier 6 — researched, not justified yet

Real gaps, but each needs engine work whose payoff is unclear, or a decision nobody has
asked for. Listed so they stop being rediscovered, not because they are bad ideas.

| Item | What it would look like | Why it is here |
| :--- | :--- | :--- |
| A vector `<path>` element | `<path d="M0 0 L10 10" stroke={(2.0, 0xFF0000)} />` | paint here is SDF-shaped (rects, squircles, strokes); a general path is a second geometry pipeline, and T4.1 covers the icon case |
| `order` / `align-self` | `<g order=2 align_self="end" />` | per-child flexbox overrides; the solver is small on purpose and `grow`/`shrink` cover the common cases |
| Baseline alignment | `<g row items="baseline">` | needs text ascent exposed to the solver, which is a real coupling between layout and shaping |
| Per-element sticky | `<g position="sticky" top=0 />` | `ScrollView` already pins one element; per-child sticky is the general case and needs the clamp to own child geometry |
| `display: contents` | — | already unnecessary: `<if>`, `<for>` and `<match>` add no box |
| `calc()` | `w="calc(100% - 24)"` | a value here is a number or a signal; arithmetic belongs in Rust where it is typed and testable, and a `calc` grammar is a parser plus a runtime evaluator for something `let w = parent - 24.0` says better |
| `em` / `rem` units | `p="1.5em"` | no inheritance means a box has no font size, so `em` on a `<g>` has no base; text-relative spacing would be a `<text>` prop with its own rules (T5.3 territory) |
| Column spans, named tracks | `col_span={2}` | needs tracks and a second constraint solver; `cols=` (T4.3) covers the reflowing-grid case, and a span is expressible as a nested `row` |
| Container queries | `<g container>{/* children branch on this box's width */}</g>` | needs a per-node size signal readable during evaluation — a real feature, not a prop |
| RTL and writing modes | `dir="rtl"`, `writing_mode="vertical"` | the solver is LTR/TTB throughout; this is a solver change, not a prop |
| Multi-window | `App::config().window(...)` per window | nothing in the runtime is per-window |
| Window decorations, icon, min size | `.decorations(false).min_size(400, 300)` | platform layer, not DSL; only worth it when a shipping app asks |
| Web / wasm target | — | no story for the GPU path yet |
| A test harness with click simulation | `harness.click(key); harness.assert_rect(key, r);` | today: pixel tests plus `NodeQuery` geometry; a real harness is a router-level feature |
| `#rgb` / `#rgba` colour shorthand | `fill="#fff"` | three digits is a parsing nicety; the 8-digit form already exists and T0.1 is the real problem. Note the *decision* it implies: strings are the taught colour form, so this is a grammar line, not a prop |
| `pointer-events` | `<g hit="none" />` | a decorative overlay that must not swallow clicks has no spelling today, and no prop guards the hit chain. Cheap (a `NodeStyle` flag read in `input/hit.rs`), but it needs a name decision first: CSS's word is a compound that means the opposite of what it looks like |
| `transition` / `animation` | `<g transition="w 180 ease-out" />` | `anim/` already has `Ease`, `Spring`, `Tween`, `Transition` and `ScalarTrack`, and a view drives them imperatively through `use_playback`. An implicit per-prop transition is a *state machine per attribute* — which is what CSS `transition` is, and why the roadmap treats it as an epic, not a prop |
| Colour-matrix effects | `filter="grayscale 1"`, `backdrop="blur 8 saturate 1.2"` | no colour-matrix pass exists in `primitives/`, so a filter chain grammar would ship with exactly one member (= T1.21's `blur=`). The stage is the missing half; the spelling is trivial after it |
| Percentage padding and gap | `p="5%"`, `gap="2%"` | `parse_box_spacing` takes 1–4 pixel numbers, and `Padding` has no parent-size input. A percentage box is resolved at measure time; a percentage inset has to be resolved twice, so this waits for a reason to exist |
| Per-side stroke width | `stroke="1 2 1 2 #000"` | `Stroke` is one width; four widths are four SDFs on one box, which the outline pipeline can do but nothing has asked for. Revisit with T1.8's grammar in place |
| Font fallback chains | `font_family="Inter, system-ui"` | `load_font` registers faces and `font_family` names one; a comma list is a grammar plus a resolver rule ("first loaded family wins"). Worth a line once a second font actually ships, because until then every app has exactly one fallback: whatever the shaper picks |
| Video and audio | `<video src={url} />` | not a gap in the DSL: `examples/fixture_video` proves a third-party element resolves through `tag::build()`, so a media element is a crate, not a prop. Worth stating because the question comes up |
| `text-transform` | `<text uppercase>` | belongs in T1.5 — listed here only so the same idea is not re-proposed: the glyphs are free, the selection offsets are not |

Three of these are worth watching rather than planning: **container queries** because the
window-size signal (T1.13) is 80 % of the machinery; **per-element sticky** because
`ScrollView` already has the clamp that would have to generalise; and **the colour-matrix
pass** because T1.21 puts the first backdrop stage behind a named prop, so the second one
turns `blur=` into the chain grammar it is standing in for.

---

## 10. Layering — where every item lands, and why the core stays lean

The plan is worth nothing if it makes the engine harder to hold in one head. So each
item is placed by one rule, and the rule is testable:

> **core owns the vocabulary and the contracts; nothing else may be known there.**
> A stage library supplies stages. A view crate supplies elements. A macro crate
> supplies grammars. The engine supplies textures and draw calls.

The test of the rule, run today: `grep -rn "Glass\|Fill::\|Shadow::" crates/core/riode-core/src`
returns **one doc comment** and no code. Core does not depend on `riode-primitives`,
`riode-elements` or any engine. That is the property to protect, and the tables below
are the audit of whether this plan keeps it.

### 10.1 Who owns what, today

| Crate | Owns | May depend on | Must never know |
| :--- | :--- | :--- | :--- |
| `riode-core` | layout solver, tree, reactive runtime, input router, scene IR, `Pass`/`Chain`/`LayerPaint`/`Geo` vocabulary, `App` | `riode-macros` (`component!`), `maio-core` | any stage name, any element name, any GPU API |
| `riode-primitives` | the stage library (fill, glass, blur, shadow, stroke, mask shapes, rounded/squircle) **and** the WGSL group compiler | `riode-core` | the solver, the tree, the engine |
| `riode-elements` | the DSL's elements (`g`, `text`, `img`, `svg`, `ScrollView`, `AutoGrid`, `Focusable`) | `riode-core`, schema, macros | any stage (it speaks `Chain`, not `Fill`) |
| `riode-elements/macros` | `view!`, `parse_prop!`, `ViewProps`/`LeafElement` derives, asset baking, the per-element schema (prop names and their classification: builtin / literal / conditional — since the property-schema crate was deleted) | `rstml`, `resvg`, `image` | the runtime |
| `riode-facade` | `App`, prelude, font bootstrap | core, elements, input | — |
| `riode-input` | focus controller, keymap, `FocusTheme` | core, elements, primitives | — |
| `riode-engine-wgpu` | textures, passes, draw calls, glyph rasterization (swash) | core, primitives, wgpu | the element or DSL layer |
| `riode-shared` | the batteries-included bundle | facade, primitives, engine | — |

Two things are already right and worth saying out loud, because the rest of the plan
depends on them: **`riode-elements` never imports a stage** (a `fill=` is a `Chain` all
the way down), and **core never sees a glyph outline** (it positions `GlyphRun`s, the
engine rasterizes with swash). Both are the shape every new feature should copy.

### 10.2 The seams the plan is allowed to use

A seam is an injection point that already exists. Preferring a seam over a new
mechanism is what keeps the plan cheap.

| Seam | Owner | Lets you add | Used by |
| :--- | :--- | :--- | :--- |
| `Pass` + `Chain`, one slot per phase | core (vocabulary), primitive (stage) | a new paint effect | T0.3, T1.8, T1.18 |
| `Reach { inset, outset }` | core | a stage that paints or samples outside the box | T1.18 |
| `compose_group` → `ComposedGroup` (WGSL + uniform layout) | primitives today | any chain, any stage, no engine change | T0.3, every paint item |
| named prop (`ViewProps` + `order`) | macros + schema | a new attribute that lands in a chain slot in sorted order, with the phase declared in the prop's own definition | T1.8, T1.18, T5.1 — and it is the seam T5.1 is built on |
| `*_when` / `if @name` | core (conditional layout) + elements setter | a prop that changes without a re-render | T1.1–T1.3, T3.1 |
| exposed attributes (`@name={v}`) | core `GroupElement` | a value owned by the element, readable by `if @` | T3.1, T3.4 |
| `Behavior::attach` | elements | a gesture | already `Drag` |
| `LeafShape` + `LeafAdapter` + `LeafElement` derive | core trait, macros derive | a new leaf element | T4.1, T4.2 |
| `TextViewProp` | elements | a text attribute owned by a crate | T1.4, T1.5 |
| `HasAxes` (defaulted const) | core trait, element declares | an element offering an engine state to `if @…` | §11 |
| `Context` / `Provider` | core | app-level injection (tokens) | T1.15 |
| `AppExtension` | core | overlay, telemetry, devtools | T4.7 |
| `backend_factory` | core | a different renderer | T6 web target |
| `text-runtime` feature + stub engine | elements | a different shaper | — (template for "replaceable") |
| the `should_cull` early return in `compile_node_hierarchy` | core pipeline | "compile nothing for this node or its subtree, and mark the chunk so a reveal replays it" — already written for the viewport | T1.9 |
| `OutsetStroke` (stage exists, exported nowhere) | primitives | an outline drawn outside the box, no new WGSL | T1.8 |
| `maio-macro-support` | maio | build-time asset resolution and journalling | T0.8, T4.1 |

### 10.3 Item by item

"Core?" answers one question: **does this add a field, a variant or a concept to the
lean crate?** Every `no` is a win for the maintainer.

#### Tier 0

| Item | Lands in | Mechanism | Core? |
| :--- | :--- | :--- | :--- |
| T0.1 alpha in a colour literal | `elements/macros/engine/prop_value.rs` | reject an integer literal above `0xFFFFFF` at compile time; the string grammar already keeps alpha at compile time. Core's `Color::from(u32)` is left alone | no |
| T0.2 `Shadow::from` units | `primitives/shadow/types.rs` | parse in the stage's own type; core never sees a shadow string | no |
| T0.3 gradient stops | `primitives/fill/` + its WGSL | stops go in the stage's uniforms; `Geo` has no gradient slot and needs none | no |
| T0.4 spacing merge | `core/foundation/spacing.rs` | `Padding`/`Margin` carry "specified"; the setters in elements are untouched | one field each |
| T0.5/T0.7 | docs | — | no |
| T0.6 `placeholder` is unread | docs now, T1.9 for the behaviour | no paint path consults `LayoutPresence`; the doc row that claims otherwise gets corrected with the finding | no |
| T0.8 missing asset | `elements/macros/preshape/util.rs` | keep the existing `warn`; `empty_image_source` already receives the right `w`/`h`, so the fallback becomes magenta behind `cfg!(debug_assertions)` | no |
| T0.9 `scrollable` alone | `elements/group/syntax/flow.rs` | the `scrollable` setter also sets `clip`, or rejects; core's flag stays dumb | no |

#### Tier 1

| Item | Lands in | Mechanism | Core? |
| :--- | :--- | :--- | :--- |
| T1.1 `shrink` | core style + layout + schema + elements | the field already exists; add the prop | no (existing field) |
| T1.2 `grow` | core style + `layout/allocate_main` + schema | weighted split | one field |
| T1.3 `min/max` ×4 | core style + `layout/measure` + schema | clamp after desire | four fields |
| T1.4 `ls` | elements/text (config, setter, syntax) | text stays entirely out of core | no |
| T1.5 `italic`, `variations`, `features` | elements/text (config, setter, grammar) | same; `decoration` is already a `flags` grammar in `text/syntax.rs`, so the new axes copy it. No `font=` bundle | no |
| T1.6 `tint` | core IR + elements + **engine** | `DrawImage` gains a `Color`, the vertex write fills it | one IR field |
| T1.7 leaf `rounded`/`clip` | elements first, core only if needed | **prefer the seam**: append a `Shape`/`Mask` stage to the leaf's paint chain. If it proves impossible, then a leaf clip command | maybe none |
| T1.8 `outline=` | primitives only | `OutsetStroke` already exists and is exported by nothing: re-export it, add one `#[prop(name = outline, order = 900)]`, one grammar. `Reach::painting(outset)` is already in core | no |
| T1.9 `visible` = paint | core `NodeStyle` (one bool) + the two compile walkers + `input/hit.rs` | one predicate `contributes_paint()`, read by the cull guard, the chunk-root selection, the hit chain and the focus walk; `LayoutPresence::Placeholder` is deleted | one field, one predicate |
| T1.10 leaf `x`/`y` | core `LeafProps` + pose binding | one field pair, shared with the group path | two fields |
| T1.11 `fullscreen`/`visible` | core `app/config.rs` | two builder methods over fields that exist | no |
| T1.12 `use_clipboard` | core hook over the router | the router owns the clipboard already | no |
| T1.13 `use_window_size` | core runtime | the engine writes a `Viewport` signal on resize; one hook reads it | one signal |
| T1.14 `use_reduced_motion` | `riode-input` | it already tracks it; expose the flag | no |
| T1.15 tokens recipe | docs | `Context`/`Provider` exist | no |
| T1.16 lints | `cargo lint` rules + macro diagnostics | the AST is available in the macro for the `absolute` case | no |
| T1.17 `clip_x`/`clip_y` | core style + pipeline + **engine scissor** | the clip command carries a mask instead of a rect | one field, one command |
| T1.18 `text-shadow` | engine glyph path + primitives stage | glyphs are rasterized in the engine, so the shadow follows the glyph pipeline | no |
| T1.19 `clamp(a, b, c)` | `core/foundation/sizing.rs` + elements setters | a `Sizing { min, size, max }` value type with `From<f32>`/`From<&str>`/`From<Size>`, three constructor functions, and the existing `w<P: IntoProp<Size>>` becomes `IntoProp<Sizing>`. **No parser arm**: a non-literal attribute already lowers to a builder call | one struct |
| T1.20 `reveal(&ref)` | `riode-input` (controller) | one entry point into the reveal queue `keep_dont_delete/archive/ui-ux-roadmap.md` Phase 3 landed: rect from the ref, policy from the controller | no |
| T1.21 `blur=` | `elements/group` + schema | one `#[prop]` appending the existing `Blur` pass to the composite chain. The pass, its WGSL and `Needs::backdrop` are already there | no |

#### Tier 2 — all of it

| Item | Lands in | Mechanism | Core? |
| :--- | :--- | :--- | :--- |
| T2.1 `justify`/`items`/`place` | schema + elements setters + core `foundation/alignment.rs` | three rows, six methods, one pair grammar; `Distribution` gains `Around`/`Evenly`, and `PhysAlign` + its two mapping functions are **deleted**, so the setters address `Distribution`/`Alignment` directly | two variants, minus one enum |
| T2.2 `gap="main cross"` + `gap_main`/`gap_cross` | schema + elements + a `box_spacing`-style grammar | reuses the positional parser `p="10 20"` already has | no |
| T2.3 `layer` | schema + elements alias | maps onto `is_overlay`'s field; shared with T3.2 | no |
| T2.4 `w="fill-min"` | `elements/macros/value_parser/layout.rs` | one match arm in `parse_size`, next to `fold` | no |

T2.1 is the one rename that touches core, and it removes as much as it adds: `PhysAlign`
exists only to let one prop express two axes, so typing each prop to the enum its axis uses
deletes it. The other three never reach the solver.

#### Tier 3 — where core does grow, and by how little

| Item | Lands in | Mechanism | Core? |
| :--- | :--- | :--- | :--- |
| T3.1 `@hovered`/`@pressed`/`@focused` | core router + a per-box `Axes` handle + **one `impl HasAxes` per element** | the router already tracks hover and press; it writes the handle the existing `if @` path polls. No central table. Full design in **§11** | one handle type |
| T3.2 `fixed` + `layer` | core layout + `pipeline/compile` | a new containing block (the window) and a paint layer — the only item that asks the solver for a concept it does not have | `Position` variant |
| T3.3 `vw`/`vh` | core `foundation/sizing` + macros grammar | a `Size::Viewport(f32)` next to `Percent`, resolved against T1.13's signal | one variant |
| T3.4 `disabled` | elements first | **prefer the seam**: `hit_test="passthrough"` exists, `opacity` exists, `expose("disabled", …)` exists — a component-level convention is enough until proven otherwise | none |
| T3.5 `position="absolute reserve"` | core `layout` (a third child bucket) + `Position` | measured with `normal`, placed with `absolute`: the two passes disagree in exactly the way the feature needs, so no new pass exists to write | one bucket |

T3.4 is the one to watch: the tempting implementation is a core state, and the cheap one
is a setter that reuses three mechanisms core already has.

#### Tier 4 — new crates, not new core

| Item | Lands in | Mechanism | Core? |
| :--- | :--- | :--- | :--- |
| T4.1 inline `<svg>` | `elements/macros` + `elements/svg` | `raw_text_elements` + `bake_svg_source`; the result is an `ImageSource`, which core already carries | no |
| T4.2 `Input`/`TextArea` | **a new `riode-widgets` crate** | composes the editable `<text>` leaf; see §10.5 | no |
| T4.3 `cols=` | core `foundation::alignment` (`LayoutConfig`) + `layout/measure` + the wrap band placement; `elements/grid.rs` retired | a mode on the existing flow: the column arithmetic moves into measure, cells are placed by the bands `flow_wrap` already builds | one field, one mode |
| T4.4 accessibility | **a new `riode-a11y` crate** + a core `role`/`label` field | the tree is the data, the bridge is the platform | two fields |
| T4.5 scroll snap | `elements/scroll` | the clamp owns the geometry; snapping is arithmetic in the clamp | no |
| T4.6 async media | `elements/image/loader` | it already exists as a seam with a placeholder path | no |
| T4.7 inspector | **`riode-devtools`** | `AppExtension::render_overlay` + `NodeQuery` | no |

#### Tier 5

| Item | Lands in | Mechanism | Core? |
| :--- | :--- | :--- | :--- |
| T5.1 `fill` / `shadow` / `stroke` / `outline` / `blend` / `opacity` replace the phase slots | primitives `props.rs` (the `ViewProps` derive already carries phase + order) + scripts + elements setters + aliases for the four old names | the slots in `LayerPaint` are untouched; only the *attribute* names change, so aliases are pure surface. The one real decision is where the multi-stage escape hatch lives (`<layer>` element or a Rust builder), and both are outside core | no |
| T5.2 string grammars | `elements/macros` (`parse_prop!`) + schema + each stage's parser | three touch points per prop, all outside core | no |
| T5.3 rich text | elements/text + maybe core `Primitive` | if a run list is needed, the `Primitive` trait grows a "runs" concept — the one place this plan could leak into core's trait surface | maybe |
| T5.4 `display` + `position` | core `dsl` (`Position` replaces the `absolute` bool; `LayoutPresence` narrows to present/absent at the prop boundary) + elements aliases | the layout side already switches on `is_absolute`; `fixed`/`sticky` are match arms, and no paint fact enters the enum | one enum, one field replaced |
| T5.5 `gap_x`/`gap_y` point at x/y | elements setters only | two setter bodies change target field; `Gap` already carries both axes | no |

### 10.4 The core surface ledger

Total new core vocabulary the whole plan asks for, if every item lands:

| Where | Addition |
| :--- | :--- |
| `NodeStyle` | `grow`, `min_w`/`max_w`/`min_h`/`max_h`, `clip` split per axis |
| `foundation::spacing` | a "specified" mask on `Padding`/`Margin` |
| `foundation::sizing` | `Size::Viewport(f32)` |
| `foundation::sizing` | a `Sizing { min, size, max }` value type and its constructors (`clamp`, `pct`, `fill`, `fit`, `fold`) — the box's width becomes this instead of `Option<Size>` (T1.19) |
| `LeafProps` | `x`/`y` honoured (fields already exist) |
| `dsl/axes` | an `Axes` handle (`Rc<Cell<AxisMask>>` + a dev-only pinned cell) and `HasAxes` (§11) |
| `tree/node` | `role`, `label` |
| `scene::command` | `DrawImage { tint }`, clip-with-mask |
| `NodeStyle` | `visible` (one bool) and one predicate on the node, `contributes_paint()` (§T1.9) |
| `dsl` | a `Position` enum (`flow`/`absolute`/`fixed`/`sticky`, plus the `reserve` keyword on `absolute`) replacing the `absolute` bool |
| `layout` | a third child bucket, `reserved`: measured with the flow, placed with the absolutes (T3.5) |
| `layout` | a `cols` mode on `LayoutConfig` (T4.3), and a `content` distribution field for wrapped bands (T3.6) |
| `foundation::alignment` | `PhysAlign` **deleted** (T2.1): one enum per axis, two new `Distribution` variants, one `content` field (T3.6) |
| `foundation::presence` | `Placeholder` **deleted**: the enum goes back to two values, one fact |
| `runtime` | a `Viewport` signal |

That is **fifteen additions, no new trait, and no new dependency direction** — and the
state-axis row is a handle plus a trait *constant*, not a registry (§11). Everything
else in the plan — 30-plus items — lives in a stage crate, an element crate, a macro
crate, or a new leaf crate. That ratio is the argument that the plan is layered
correctly, and it is worth re-running after every tier ships.

### 10.5 What is currently out of place

Five things sit on the wrong side of a boundary today. None blocks the plan outright,
but the first two make each item more expensive than it needs to be, and the last is
free.

**1. The WGSL group compiler lives in the stage library.** `riode-engine-wgpu` imports
`riode-primitives` in 21 files, and what it uses is `compose_group`, `ComposedGroup`,
`GroupPhase`, `capture_group`, `CAPTURE_SIGMA`, `blur_lod`, `ELEMENT_GEO_LANES`,
`force_one_group_per_pass` — the *contract*, never a stage. So the engine cannot be
built without the fill/glass/shadow library, and `riode-primitives/src/lib.rs` flattens
both into one namespace (`pub use composition::*; pub use primitives::*;`). It also
carries `BLEND_LIBRARY_WGSL` from `primitives::blend` even though `BlendMode` is core
vocabulary. **Move `foundation/composition` + `capture` into a `riode-render-contract`
crate** that both primitives and the engine depend on; blend's WGSL goes with it. Then
"glass is replaceable by injection" becomes literally true: a different stage library
consumes the same contract and the engine never notices.

**2. `riode-primitives` depends on `riode-elements-macros`.** It needs `ViewProps` and
`parse_prop!`; that crate also contains `view!`, `LeafElement`, `include_svg!` and
therefore `resvg`, `tiny-skia`, `image` and `maio-macro-support`. Writing a paint stage
currently compiles an SVG rasterizer. **Split the macros into
`riode-prop-macros` (derives + `parse_prop!`) and `riode-view-macros` (`view!`,
`LeafElement`, asset baking).**

**3. Widgets have nowhere to live except `riode-elements`.** Tier 4 lands `Input`,
`TextArea`, a dialog, a tooltip. If they go into `elements`, that crate stops being
"the primitives of the DSL" and becomes a UI kit — the exact loss of identity the
`text`-behind-a-feature split was designed to avoid. **Create `riode-widgets` before
T4.2, not after.**

**4. Dev tooling is inside the lean crate.** `hot_reload`, `dev_console` and the
`DevConsole` type are in `riode-core/src/hot_reload`, compiled into every app, and
T4.7 adds an inspector. **A `riode-devtools` crate** (behind a feature) keeps core
downloadable and readable; `AppExtension` is already the seam it needs.

**5. Dead platform code inside core — the cheapest fix of the five.**
`render/swizzle.rs` (348 lines of `unsafe` AVX2/SSSE3/NEON pixel-format kernels) and
`render/damage.rs` (compositor damage rects) have **no consumer** in `riode-core` or in
the wgpu engine; their last callers are the tiny-skia engine and the wayland backend,
both already parked in `keep_dont_delete/`. Only `render::BackendError` from that module
is used. Delete the two files, or move them to a raster-helpers crate, and core loses a
third of `render/` plus a class of code a maintainer will otherwise feel obliged to
understand.

Two smaller notes, no action yet: `AppConfig::fonts: Vec<Vec<u8>>` is a font field in a
font-agnostic core (the *bootstrap* already moved to the facade — the storage should
follow), and the window/runner code (`winit`, `arboard`, `crossterm` behind the
`desktop` feature) is platform code inside core that would read better as
`riode-platform`.

### 10.6 The rules, and how to enforce them cheaply

1. **core never names a stage.** Today: zero references. Enforce with a test that greps
   the crate for stage names, next to the existing line-budget gate.
2. **A prop that needs shading puts the shading in primitives.** A prop that only needs
   a value puts the value in schema + a setter.
3. **Prefer an existing seam over a new IR command** — T1.7 and T3.4 are the two places
   the cheap answer is "reuse `Shape`/`Mask`" and "reuse `hit_test`".
4. **Any new core field must be needed by the solver or the hit tester.** "The view
   would find it convenient" is not a reason; that is what a signal and an exposed
   attribute are for.
5. **New user-facing component → `riode-widgets`. New paint → `riode-primitives`. New
   leaf → `riode-elements`. New grammar → macros.** Four destinations, one rule each.
6. **A feature that might be swapped gets a stub and a feature flag** — the
   `text-runtime` pattern, which is the precedent for "replaceable" everywhere else.

### 10.7 The decisions this analysis forces

- **Grid**: **decided — a solver mode (T4.3).** The component alternative was the plan's
  first answer and it cannot work: `AutoGrid` needs a width number it cannot obtain and
  freezes it at mount, and nothing in `examples/` uses it. `cols=` is a column count on the
  existing flow, not `display: grid` in the solver — no tracks, no spans, no second
  algorithm.
- **`@hovered`**: core-owned state (a handle per box, automatic everywhere) or an elements
  convention (a component, not a box). Recommending core ownership is the one vocabulary
  concession in this document; §11 shows the declarer stays in the element, so the cost is
  a bitfield and a `Cell`, not a model.
- **Rich text**: if it lands, does `Primitive` grow a run list, or does the text leaf
  become an element with children? The second keeps core's trait surface unchanged and
  belongs to T5.3; the first is a core change that should be resisted.
- **The paint escape hatch**: once `fill`/`shadow`/`stroke`/`outline` are named props
  (T5.1), a view that wants two stages in one phase needs somewhere to say so. A `<layer>`
  element is honest and costs one element; a `.surface(chain)` builder method is cheaper
  but only reachable from Rust. Do not answer this by leaving the four old slot attributes
  on `<g>` — that is how T0.5 happened.
- **`visible` changing meaning**: T1.9 makes `visible={false}` stop removing the space, so
  a view that used it as `display: none` gains a gap. The compiler cannot warn, because
  both spellings stay valid. Options: a one-release `rustc`-style note in `CHANGELOG` plus
  a `cargo lint` field-name check, or keeping `visible` as-is and adding `display` beside
  it, which preserves the wrong answer forever. Recommend the change: two example sites,
  and the alternative is a prop whose name contradicts its behaviour in every view that
  uses it.

---

## 11. State axes — one slot, two declarers

T3.1 changes *who owns a value*, which is why it needs its own section: a state axis is
not a prop and must never be implemented as one. The first draft of this section got that
wrong in two ways, and both are instructive.

### 11.1 What the first cut got wrong

| It proposed | Why it was wrong | What the codebase already does instead |
| :--- | :--- | :--- |
| a reserved axis table (the late `riode-property-schema` crate, since deleted) | a second copy of "what this element accepts", maintained by hand, far from the element | `view!` resolves a tag by **plain name lookup at the call site** (`tag::build()`), so `tag::AXES` costs nothing new and there is no registry to keep in sync |
| a `forced` mask on the node, plus a precedence rule in core | the tool's needs leaking into the lean crate, permanently | an `Rc<Cell<…>>` handle owned jointly by the def and the node — exactly `ElementRef` (`dsl/element_ref.rs`) |
| a reserved set of names, checked by the macro | a list to maintain, and a special case in every reader | the same rule as props: is this name declared by the thing in scope? |

The fix is not a better table. It is to notice that **`@` is already a slot with a
declarer, and the element can be a declarer too.**

### 11.2 The rule

```
if @name { … }     valid when `name` is declared by the view on that element,
                   or by the element itself.
```

Two declarers, one read path, one resolution rule — and no reserved vocabulary anywhere.

| | Declared by | Example | Tool calls it |
| :--- | :--- | :--- | :--- |
| **Intrinsic axis** | the element (`HasAxes`) | `@hovered` on `<g>` | a state / variant dimension |
| **Author axis** | the view (`@name={…}`) | `@busy={saving}` | author-defined state |
| **Plain prop** | the view | `hover={true}`, `variant="ghost"` | a property, opaque to the runtime |

`hover={true}` is data with a suggestive name. `@hovered` has an owner, a known set and a
reading order — which is the only reason a design tool can render a variant switcher for
one and not the other.

### 11.3 The element is the schema

```rust
// riode-core — the vocabulary, no per-element knowledge
pub struct AxisSpec { pub name: &'static str, pub kind: AxisKind }
pub enum AxisKind { Momentary, Toggle, Selection }

/// Defaulted, so a tag with no axes says nothing at all.
pub trait HasAxes { const AXES: &'static [AxisSpec] = &[]; }
```

```rust
// riode-elements/group — three lines, next to `build()`, no logic
impl HasAxes for GroupElement {
    const AXES: &'static [AxisSpec] = &[HOVERED, PRESSED, FOCUSED, DISABLED];
}
```

This mirrors `GroupViewProp`, which already carries a defaulted `const EXCLUSIVE:
Option<&'static str> = None` so a prop that has no family says nothing. Adding an axis to
a new element is one `impl HasAxes`; adding an *element* needs no table row anywhere.

Nothing in `riode-elements` reads a pointer, registers a handler or subscribes. If a
proposed axis needs code there beyond this impl, it is a component, not an axis — the same
test §10.6 applies to core.

### 11.4 One handle, and it *is* the state

```rust
// core/dsl/axes.rs — the same shape as ElementRef, deliberately
pub struct Axes {
    value: Rc<Cell<AxisMask>>,   // written by the engine
    pinned: Rc<Cell<AxisMask>>,  // written by a tool, dev-only
}
impl Axes {
    pub fn get(&self) -> AxisMask { self.value.get() | self.pinned.get() }
}
```

- The **router** writes `value` where it already writes hover (`update_hover`,
  `press_chain`); the **focus controller** writes `focused`/`selected`.
- A **tool** writes `pinned`. Precedence is one `|`, not a rule in core: nothing needs to
  know that forcing exists, and a shipped binary has an empty `pinned` forever.
- The closures read `get()`; so do `NodeQuery`, the tests and the devtools. **There is no second copy of the state to keep in sync** — no node field, no
  tooling accessor, no forced mask on `NodeStyle`.

I considered a `dyn AxisProvider` chain (router provider, focus provider, dev provider) and
rejected it: two writers and an OR beat a vtable in the resolve path, and the injection
seam that matters is the *handle*, not a trait object.

### 11.5 What `if @hovered` compiles to

The macro needs one new branch, and only when the name is not in the view's `@` map:

```rust
// emitted once, only if the element uses an intrinsic axis
{
    let mut __b = g::build().p(10) /* … */;
    let __ax = __b.axes_handle();          // creates the handle once
    __b.prop_when::<fill>(move || __ax.get().contains(Axis::HOVERED), 0x27272A)
}
// and, next to it, the whole validity check:
const { assert!(<g::Element as HasAxes>::declares("hovered"), "`@hovered` is not an axis of this element") }
```

Three consequences worth spelling out:

- **No table to consult.** Validity is a `const` assertion against the element's own
  `AXES`, so a typo fails at compile time with the element named. Author axes keep the
  path they have today, unchanged.
- **No `axes_touch_layout` flag.** The builder already knows: if it registered any
  conditional *layout* action, an axis write must escalate the dirty flag to layout;
  otherwise paint-only. That is `conditional_layout.is_empty()` at build time, not a macro
  decision.
- **Nothing new in the evaluation model.** Conditional props are closures polled at
  resolve time (`GroupPropEntry.active`, `ConditionalLayoutAction`), so the mask is read,
  not subscribed. The one obligation is invalidation: a write marks the node dirty.

### 11.6 Semantics, and where each rule lives

Five axes, closed set: `hovered`, `pressed`, `focused`, `disabled`, `selected`.

| Rule | Decision | Implemented in |
| :--- | :--- | :--- |
| `disabled` beats all | suppresses the other bits, blocks hits and focus | one resolver, `AxisMask::resolved()` |
| `pressed ⊃ hovered` | a press implies hover; `focused` independent | the router's write, once |
| `hovered` bubbles | an ancestor is hovered while a descendant is under the pointer | the router's hit chain, which it already walks |
| `pressed`, `focused` do not | local to the box that owns them | same |
| `@pressed` = down, held, released anywhere | clears on release or cancel | `press_chain` |
| `@focused` has one authority | the focus controller, not the router's text focus | unify **before** S1, or the bit lies |

**An active axis replaces the prop; it does not blend.** Not a new rule — it is what
`apply_prop_entries` already does: an entry is skipped when a later, active entry shares
its `name` or its exclusive group. Declaring the conditional after the base is what makes
it win, and `fill` + `if @hovered { stroke=… }` both apply because the identities differ.

### 11.7 The tool contract falls out

Because the element is the schema and the handle is the state, an editor needs nothing
new to *read*:

| Question a tool asks | Answer | Cost |
| :--- | :--- | :--- |
| which states does this element have? | `<Tag::Element as HasAxes>::AXES` | already public |
| which states is this node in? | the node's `Axes::get()` | already the state |
| can I show state X? | write `pinned`, dev-only | two bytes, one OR |

What does *not* fall out is the other half of a Figma panel: the component's own
properties. That needs a manifest emitted by `#[component]` (name, kind, default), which
is pure codegen and read only by tools. **An enum-typed prop is the variant dimension** —
its variants are what the panel offers — so a component gets a variant selector with no
new syntax.

### 11.8 Components: properties are props, states are axes

A `#[component]` owns no box, so it never "has" an axis; the axes belong to the elements in
its body. Three legitimate patterns, no forwarding protocol:

```rust
#[component]
fn Card(variant: Variant, on_click: Rc<dyn Fn()>) -> impl IntoElement {
    view! {
        <g p=16 rounded=12 on:click={on_click}
           // the component's own enum prop — a *property* in the panel
           fill={match variant { Variant::Quiet => 0x18181B, Variant::Loud => 0x6366F1 }}
           // engine state — a *variant switch* in the panel; replaces `fill` while active
           if @hovered { fill=0x1F1F23 }>
            <text s=14>"Card"</text>
        </g>
    }
}
```

- **(a) engine axis** — nothing to forward: an instance is a subtree, and a tool walks it
  to find which axes are in use.
- **(b) enum prop** — the component's variant dimension, from the manifest.
- **(c) author axis** — `@busy={sig}` + `if @busy`, for a state the engine cannot know;
  reported as author-defined, never as an engine variant.

Adding `#[component(variant = …)]` syntax now would be a decision better made once an
editor exists to prove the shape.

### 11.9 Staging

| Stage | Ships | Core | Elements | Macros | Why alone |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **S1** | engine-written bits; `if @hovered` with no sibling binding | `AxisMask`, `Axes`, write sites, dirty rule | one `impl HasAxes` per element | the intrinsic branch + const assert | the entire ergonomic win, four lines of boilerplate deleted per interactive box |
| **S2** | fixtures and tests | — | — | — | a test can assert "hovered looks like this" with no pointer |
| **S3** | pinned writes exposed | `engine.axes_mut(key)` | — | — | variant preview in the inspector |
| **S4** | property manifest | — | — | `#[component]` emits `MANIFEST` | the other half of the panel |
| **S5** | the editor | — | — | — | a `riode-devtools` consumer, no engine change |

S1 is the whole behavioural change and it is a bitfield plus a `Cell`. S2–S4 are additive
and each is useful without the next.

### 11.10 What to refuse

- **No axis creep.** Five, closed. `@loading`, `@drag`, `@open` are author axes until three
  applications need them in `AXES`.
- **No new table.** If a proposal adds a registry keyed by tag, the element already knows —
  put it in the `impl`.
- **Not a hook.** `use_hovered()` needs a component boundary and an element ref, cannot be
  automatic per box, and cannot be enumerated by a tool.
- **Not a stage selector.** `hover={[Fill::…]}` would only work for paint, would lose
  conditional *layout*, and would add a second way to write a condition.
- **No styling API.** `@hovered` is a condition source, never a value container:
  `@hovered="#f00"` must not exist.
- **No ambiguous focus.** Unify the two focus authorities before S1.
- **Pinning is dev-only** — behind the `devtools` feature, never persisted.

### 11.11 Where it lands

| Concern | Crate | Note |
| :--- | :--- | :--- |
| `AxisSpec`/`Axis`, `AxisMask`, `HasAxes`, the `Axes` handle, write sites, dirty rule | `riode-core` | vocabulary + one handle; no per-element knowledge |
| which axes each element offers | `riode-elements` | one `impl HasAxes`, next to `build()` |
| the intrinsic branch and the `const` assertion | `elements/macros` | replaces the sibling-binding error with an element-aware one |
| component manifest, variant enums | `riode-macros` (`component!`) | codegen, read only by tools |
| the panel, the switcher, the inspector | `riode-devtools` (§10.5) | a consumer of S2–S4 |

Compared with the first cut this design adds **no table**, **no forced field**, and **no
macro flag**, and it puts the "intrinsic knowledge" exactly where the phrase says it
belongs: in the element.

---

## 12. Answerability — every question has a home

Both review passes (57 answers) mapped to where the answer now lives. `dsl §n` is a
section of `.agents/dsl.md` (not of this document — plan items are `Tn.n`, stages `Sn`);
`G §n` is a section of `docs/research/html-gap.md`. Status: **✓** answered, **~**
answered thinly (now covered in `dsl §14`), **✗** gap, with the plan item that closes it.

### 12.1 Layout and sizing

| Question | Home | Plan |
| :--- | :--- | :--- |
| centred column, max 600 | dsl §4, G §1 | T1.3, T1.19 (`clamp`) |
| what is `fold` | dsl §3.2 | T2.4 |
| how `fill` children divide | dsl §3.2 | ✓ |
| shrink / flex-basis | dsl §3.3 | T1.1 |
| grid | dsl §4 AutoGrid (frozen at mount; nothing uses it) | T4.3 (`cols=`) |
| sticky | dsl §4, §8 | T6 |
| percentage with a `fit` parent | dsl §3.5 | ✓ |
| `stretch` vs own size | dsl §3.4 | ✓ |
| `justify`/`items` vs `align_h`/`align_v`, missing values | dsl §3.1 | T2.1 (`around`/`evenly`), T3.6 (`content=`) |
| safe areas / resize / DPI | dsl §14, §1 | T1.13 |
| real flexbox, or custom | dsl §3 opener | ✓ |
| `fill` inside a `fit` parent | dsl §3.2 | ✓ |
| `gap_x` in a `col` | dsl §3.1 | T2.2 |
| `aspect_ratio` conflicts | dsl §3.6 | T1.17, plus a doc note |
| margin model, negative, centre shift | dsl §3.7, §3.8 | ✓ |
| absolute box still counted by its parent | dsl §3.8 (workaround: a spacer sibling) | T3.5 |
| `between` with one child | dsl §3.1 | ✓ |
| `align-content` for wrapped lines | dsl §3.3 | T3.6 |
| `absent` vs `visible` vs `<if>` state | dsl §3.9 (corrected: `placeholder` is unread) | T0.6, T1.9 (paint cull), T5.4 (`display`) |
| `display: contents`, container queries, `vw`/`vh` | dsl §4 | T1.13, T3.3, T6 |

### 12.2 Styling and painting

| Question | Home | Plan |
| :--- | :--- | :--- |
| gradients, shadows, paint types | dsl §5, §5.2 | T0.2, T0.3, T5.1, T5.2 |
| hover / active / focus / disabled | dsl §7 | T3.1 / T3.4 |
| where imports come from, built-in vs not | dsl §14 | ✓ |
| theming / tokens | dsl §14, G §7 | T1.15 (recipe only; the system is its own epic) |
| text reuse without inheritance | dsl §14 | ✓ |
| custom fonts and fallbacks | dsl §9 | ✓ for loading; a fallback *list* is a §9 row |
| transitions, springs, animating props | dsl §11 | ✓; an implicit `transition=` is a §9 row |
| uppercase / `text-transform` | dsl §9 (absent), G §4 | T1.5, gated on selection offsets |
| how to spell a frosted pane | dsl §5.2 (`composite={Blur::new(8.0)}` — the only way) | T1.21 (`blur={8}`) |
| `pointer-events`, a box that ignores the mouse | dsl §7 (nothing does) | §9 |
| `fill` vs `surface` | dsl §5.1 | T0.5, T5.1 (one prop, one slot) |
| `underlay` vs `after_children` | dsl §5.2 | T5.1 (both become named props) |
| `stroke` vs `after_children` vs outer border | dsl §5.2 | T1.8 (`outline=`), T5.1 |
| composite cost on lists | dsl §5.5 | ✓ |
| what a `mask` is made of | dsl §5.4 | ✓ |
| `isolate_children` win / hazard | dsl §5.5 | ✓ |
| parent `opacity` + child `blend` | dsl §5.4 | ✓ |
| `squircle` units, clamp, per-corner | dsl §5.3 | ✓ (per-corner via `shape=`) |

### 12.3 State, reactivity, composition

| Question | Home | Plan |
| :--- | :--- | :--- |
| defining state, signal vs computed | dsl §6 | ✓ |
| `{*state.get()}` and the star | dsl §14 | ✓ |
| which `{expr}` stays live | dsl §6 | ✓ (spliced children freeze, `<text>` content does not) |
| component body runs once → stale locals | dsl §6 | ✓ |
| `ref={handle}`: when available, reacting | dsl §14, §12 | ✓ |
| `@level` scope, vs a signal | dsl §14, §6.3 | ✓ |
| props, children, slots | dsl §14 | T6 |
| `<Provider grant>` | dsl §6.4 | ✓ |
| `use_gesture` / `use_flip` returns | dsl §11 | ✓ |
| live size props, relayout scope, `w_when` | dsl §6.1 | ✓ |
| `<for>` keys, what is lost without one | dsl §6.2 | ✓ |
| `<for each>` vs `items.map()` | dsl §6.2 | ✓ |
| `<match>` exhaustiveness, guards, bindings | dsl §6.2 | ✓ |
| sharing state between siblings, `Copy` | dsl §6 | ✓ |
| effects: mount, unmount, cleanup | dsl §6.5 | ✓ |

### 12.4 Events, text, platform

| Question | Home | Plan |
| :--- | :--- | :--- |
| event payloads, modifiers, stopPropagation | dsl §7 | ✓ |
| keyboard focus, tab order, autofocus | dsl §7, §14 | T3.1 |
| text input | dsl §9.1, G §5 | T4.2 |
| scroll + wheel, `use_scroll`, into view, snap | dsl §8, §14 | ✓ for reveal (roadmap Phase 3); T1.20 for the non-focus caller; T4.5 for snap |
| file format, macros, closures, borrowing | dsl §14 | ✓ |
| debug layout, dump rects | dsl §12 | T4.7 |
| routing, async, network images | dsl §14 | T4.6 |
| build / run / hot reload, compile loop | dsl §12 | ✓ (mechanism; timing unmeasured) |
| window title/size/decorations, native vs web | dsl §12, §14 | T6 |
| testing a view | dsl §12 | T6 |

### 12.5 The sweep that came after the matrix

The matrix above was built from the two review passes. A third pass asked a
different question — *"is there anything the framework does that no document
mentions?"* — by diffing the property schema and the prelude against `dsl.md`.
It found real holes, now closed:

| Missed | Where it lives now |
| :--- | :--- |
| **editable `<text>`** — typing, Enter, Backspace/Delete, paste and inline IME composition, `on_input`. The doc had claimed "there is no input" | dsl §9.1, and T4.2 for the widget (G §5 was corrected: IME is *present*, not absent) |
| `Drag` / `attach=` behaviour API and `use_gesture()` | dsl §7 |
| the padding/margin accumulation rule: zero means unset, last non-zero wins | dsl §3.7 |
| `scrollable` is a damage hint, `scroll_offset_x/y` carry the offset | dsl §8 |
| a literal `src=` is baked at compile time; a missing asset is a warning plus a placeholder; `include_svg!`/`include_image!`/`ImageSource` | dsl §10 |
| `Shape::rect/rounded/corners/squircle/superellipse`, the stage catalog | dsl §5.3, §5 |
| extension: a new tag, a new paint stage, a new named prop | dsl §15 |
| `use_signal_keyed`, `use_interval_toggle`, `text_color`, `render_overlay` | dsl §6, §9, §12 |
| `AutoGrid`'s `Signal<f32>` width | dsl §4 |

The repeatable check is the one that produced this list: extract every name from
the element schemas (`riode-elements/macros/src/schema/`) and from the prelude, and
grep `.agents/dsl.md` for each.
A name that appears in neither is either an omission or an accident — both worth
knowing about.

### 12.6 The option sweep — running it a fourth way

A fourth pass asked a narrower question than the third: *for every prop we do have, is
every **option** of it reachable, and is every capability of the pipeline spellable at
all?* The method is the inverse of the one above: walk `primitives/`, `LeafProps`, the
sizing enums and the `anim/` module, and ask of each "what spells this?". What it found:

| Found | Where it went |
| :--- | :--- |
| `Blur` — a working backdrop pass with its own WGSL that **no RSX reaches** (only `composite={Blur::new(8.0)}` in engine tests) | T1.21 `blur=` |
| `opacity` exists on the group path and **nowhere on the leaf path**, so a faded `<img>` costs a wrapper and a layer | T1.7 (folded in: leaves get the same four) |
| `use_window_size()` was planned as `{ w, h }` while `scale_factor()` and safe-area insets are read from the same fact | T1.13 (`Viewport { w, h, scale, safe }`) |
| `vw`/`vh` were planned without `vmin`/`vmax`, i.e. without the one unit pair that says "a square that fits" | T3.3 |
| `max_chars` and `single_line` exist as setters on `<text>` and had no line in the `Input` widget | T4.2 |
| `text-transform` is a shaping axis like `italic`/`features`, and the only one whose offsets move | T1.5, with the caveat |
| `clamp` was specified as a **grammar** while §9 refuses `calc()` for doing exactly that | T1.19, rewritten as a function (§0.1's eighth rule comes from here) |
| `anim/` has `Ease`, `Spring`, `Tween`, `Transition`, `ScalarTrack` and **no prop** — a view drives them by hand | §9 (`transition`), and T1.14's reduced-motion hook already respects the setting |
| 1–4-number padding, one stroke width, no hit-test opt-out, no colour matrix, no `%` inset, no media element | §9, each with the reason it waits |

The lesson worth keeping: the third pass found *names with no documentation*; this one
found **capabilities with no name**. Both are one grep away from the code, and neither
document can be trusted until the other has been run.

Everything above is now answerable from the two documents. The remainder is work,
not writing.

---

## 13. What not to do

- **Do not add inheritance or a cascade.** It is the thing the model is designed
  without; components are the answer.
- **Do not keep `align_h`/`align_v` as aliases.** The name *is* the bug — it says horizontal
  and means main — so an alias preserves the bug in every view that still compiles. Remove
  them (T2.1). Opaque names like `surface` may live on as aliases; lying ones may not.
- **Do not make clipping implicit** to match `overflow: hidden` expectations —
  silent offscreen buffers are how HTML got its reputation.
- **Do not add block layout** to please muscle memory; `col` is one word.
- **Do not expose `min`/`max` as `auto` magic.** Explicit numbers only.
- **Do not put paint props back behind imports** into the elements crate to make
  imports uniform; "layout built in, paint imported" is a workable rule.
- **Do not let composite effects become the default styling path** — every one is
  an offscreen layer, and lists are where that shows.
- **Do not encode two facts in one enum value.** `LayoutPresence::Placeholder` is the
  cautionary case: a layout enum carrying a paint decision gained a value, the value has no
  reader, and the docs promised its behaviour for months. One fact per field, one field per
  fact (T0.6, T1.9).
- **Do not add a second attribute for a slot that already has one.** `surface` vs `fill`,
  `material` vs `surface`, `border` vs `stroke` — every one of these began as a
  convenience and ended as a precedent question no reader can answer (T0.5, T5.1).
- **Do not make a missing asset a compile error.** A warning plus a magenta box in dev is
  the loud-est non-blocking answer; a build that stops on a path typo costs more than the
  bug (T0.8).
- **Do not bundle independent axes into one prop** (`font="italic underline ss01"`).
  Independent axes stay independent, because a bundle cannot be live per axis and hides
  which axis changed (T1.5).
- **Do not grow T1.15 into a theme system.** Tokens are a recipe until the manifest work in
  §11.7 exists; anything built sooner is replaced by it.
- **Do not let `riode-widgets` become `riode-elements`.** T4.x is where that either stays
  true or quietly stops being true (§10.5, item 3).

---

## 14. Appendix — where each change lands

Enough detail that the three cheapest items can be picked up without re-deriving the
plan. Item ids match the tiers above. File paths are current as of this writing; line budgets mean several of these
need a new file rather than a bigger one (`cargo lint` enforces 250 code lines).

| Change | Landing zone | Mechanism | Acceptance |
| :--- | :--- | :--- | :--- |
| **T1.1** `shrink=0` | `NodeStyle` already has `shrink` (default 1.0) and `layout/engine.rs` already pushes `n.style.shrink` into `MainAxisItems` | only the prop + schema row + shorthand are missing | a row with `shrink=0` keeps its size while its sibling gives way |
| **T1.3** `min_w`/`max_w`/`min_h`/`max_h` | `tree/style.rs` (four fields), `layout/measure.rs::resolve_desired_dimension`, `layout/engine.rs::resolve_axis` | clamp after desired size, before shrink; min wins over max | centred column clamped at 600 stays 600 at 1200 wide and shrinks below |
| **T1.2** `grow={n}` | `layout/allocate_main.rs` (equal split today) + `NodeStyle.grow` | replace `per_fill = remaining / fill_count` with a weighted split, `fill` = weight 1 | `grow=1` + `grow=2` yields 1:2 |
| **T3.1** `@hovered` / `@pressed` / `@focused` | `input/router.rs` hover tracking, `tree/state.rs` per-node flags, `dsl/group` conditional plumbing | engine writes the flag, the existing `if @…` machinery reads it — no new evaluation path | `if @hovered { fill=… }` repaints on enter and reverts on leave, no handler written |
| ~~`cursor="pointer"`~~ (done) | done in the working tree: `NodeStyle.cursor`, `resolve_cursor` in `input/router.rs`, literal enum in `group/syntax/flow.rs` | — | `cursor="pointer"` beats the I-beam rule only when declared on the node |
| **T1.7** leaf `shape`/`clip` | `LeafProps`, `dsl/leaf_def.rs::apply_leaf_style`, `scene/context.rs` | the group path already clips to an SDF; a leaf needs a rounded clip command in the scene IR, or an image stage that takes the shape | a rounded image shows no corner pixels and clips its hit area the same way |
| **T0.3** real gradients | `primitives/fill/mod.rs` (`linear_gradient` collapsed to one stop), fill WGSL, vertex gradient slot | stops + angle in the stage's uniforms | a two-stop gradient shows a ramp, and the existing single-colour path is unchanged |
| **T1.19** `w=clamp(280, "fill", 600)` | `core/foundation/sizing.rs` (a `Sizing { min, size, max }` value type + `clamp`/`pct`/`fill`/`fit`/`fold`), `elements/group/mod.rs` + `dsl/leaf*` (the `IntoProp<Size>` bound becomes `IntoProp<Sizing>`), `elements/macros/value_parser/layout.rs` (the `clamp(` message only) | a `Sizing` and its `From` impls; the parser is *not* extended, because a non-literal attribute already lowers to a builder call | `w=240`, `w="fill"`, `w={sig}` and `w=clamp(280, "fill", 600)` all compile and the last equals `w="fill" min_w={280} max_w={600}`; a bound from a signal tracks; `min > max` yields `min` |
| **T1.21** `blur=` | `elements/group/mod.rs` (`ViewProps`), `elements/macros/src/schema/group.rs`, `elements/group/syntax/paint.rs` | append the existing `Blur` pass to the composite chain — the pass, its WGSL and `Needs::backdrop` are already in `primitives/blur` | `blur=8` frosts what is behind the box exactly as `composite={Blur::new(8.0)}` does today, and a box without the prop is pixel-identical |
| **T1.20** `reveal(&ref)` | `riode-input` (`InputController`): one entry point beside `resolve_reveal`, exposed on `use_input()` | rect from the `ElementRef`, margin and reduced-motion from the policy the controller already holds, then the existing reveal queue | a row revealed from a click lands like a Tab reveal: 8 px band, spring, cancelled by a wheel, instant under reduced motion |
| **T4.3** `cols=` | `foundation/alignment.rs` (`LayoutConfig.cols`), `layout/measure.rs` + `layout/engine.rs` (column arithmetic in measure, cells placed by the wrap bands), retire `elements/grid.rs` | the arithmetic `columns_for` already has, moved where the width is known | a `cols="repeat(auto-fit, 180)"` gallery reflows when the window resizes, which `AutoGrid` cannot do |
| **T1.4/T1.5** `ls` / `italic` / `variations` / `features` | `text/setters.rs`, `text/syntax.rs`, `TextConfig` (`style`, `variations` and `decoration` fields already exist; `features` does not) | three setters + three grammars, copying the existing `decoration` `flags` macro | tracking, italic and features render, defaults unchanged |
| **T0.1** colour literal alpha | **landed** | `riode_property_schema::color_property` names the colour props; `prop_value::refuse_alpha_digit_color` raises the compile error. `examples/images-demo/view.rs` moved to the string form |
| **T0.2** `Shadow::from` units | **landed** | the parser moved to `primitives/shadow/parse.rs`; `px` is stripped, a non-length is an `Err`, `From<&str>` panics in debug and paints nothing in release |
| **T0.3** gradients | **landed** | `primitives/fill/gradient.rs` — `Gradient::linear`, up to 8 stops walked in linear light, CSS's angle convention, `Fill::linear_gradient` deleted (no call sites outside a doc) |
| **T0.4** zero padding | **landed** | `foundation/spacing.rs` carries a per-side *rank* (`all` < `axis` < `side`), so `p=16 px=0` is a vertical-only box. Zero became a value; declaration order only breaks ties |
| **T0.5/T0.6b/T0.7** the doc corrections | **landed** | `.agents/dsl.md` §3.7, §3.9, §5.1, §8, §9, §10 and the cheat sheet now describe this tree, not the old one |
| **T0.8** missing asset fallback | **landed** | `preshape/util.rs::empty_image_source` emits magenta under `debug_assertions` and transparent otherwise, so a typo is visible and cannot ship as a paint |
| **T0.9** `scrollable` alone | **landed** | `GroupElement::scrollable(true)` implies `ClipAxes::BOTH` and takes the default `overscroll` band when unset, so the hint can no longer be a box that "looks like it scrolls" |
| **T1.1** `shrink` | **landed** | `foundation::Flex` on `CoreProps`, so every element has it |
| **T1.2** `grow` | **landed** | `Flex::weight`; the allocator splits by weight, `fill` is a weight of 1; `resolve_node_bounds` treats a growable `Fit` axis as `Fill` |
| **T1.3** `min_w`/`max_w`/`min_h`/`max_h` | **landed** | clamped in three places (desire, placement, own bounds); `min` beats `max` |
| **T1.4/T1.5** `ls`/`italic`/`variations`/`features` | **landed** | `text/setters.rs`; the shaping path already took the fields, so this was the spelling and nothing else. `LetterSpacing`, `Variations` are the grammars |
| **T1.6** `tint` | **landed** | `DrawImage.tint` in the scene IR, threaded through `PlacedImage` and `ImageVertex` to the image shader. `svg.rs`/`image/mod.rs` expose the prop |
| **T1.7** leaf `rounded`/`shape`/`clip` | **landed, at the seam** | `LeafProps.clip` + `LeafProps.paint: LayerPaint`; `clip`/`mask`/`paint` are on the `LeafBuilder` trait for every leaf. Not a `rounded=` shorthand — see the boundary note below |
| **T1.8** `outline` | **landed** | `primitives::props::OutlineProp` (`#[prop(name = outline, order = 850)]`) appends `OutsetStroke` to `after_children` |
| **T1.9** `visible` = paint | **landed** | `NodeStyle.visible`; `compile_node_hierarchy` skips a subtree that `!contributes_paint()`, so the cost is zero draw calls. `LayoutPresence::Placeholder` is gone — presence and paint are two props |
| **T1.10** leaf `x`/`y` | **landed** | `LeafProps` `x`/`y` fold into the paint transform, so the box *and* its hit area move; they no longer just switch `absolute` on |
| **T1.11** `.fullscreen()` / `.visible()` | **landed** | `app::config` carries both; `fullscreen` sizes to the viewport, `visible` is the paint fact on a surface element |
| **T1.12** `use_clipboard()` | **landed** | `reactive::Clipboard` — a runtime-carried signal plus a queued write drained at frame start, so a view can read and set it |
| **T1.13** `use_window_size()` | **landed** | `foundation::Viewport` published through `Engine::publish_viewport` and read as a signal |
| **T1.14** `use_reduced_motion` | **landed** | `riode_input::motion` — one flag, one writer, a pull for views |
| **T1.15** tokens recipe | **landed** | `.agents/dsl.md` §6.4 — a `Context<Struct>` plus `Provider`, with the limit stated: a length token cannot ride a context because `Px` is a number, not a prop |
| **T1.16** the two lints | **half** | lint 2 shipped: `riode-elements/tests/conditional_setters_probe.rs` calls every schema-CONDITIONAL `*_when` on one builder, so a deleted setter is a build failure, and asserts a `never`-conditioned clip pushes no scissor. Lint 1 is deferred — see the note below |
| **T1.17** `clip_x`/`clip_y` | **landed** | `foundation::ClipAxes`, `PushClip.axes`, `PlacedClip.axes`, a per-axis engine `ClipStack` and a per-axis hit chain: a horizontal marquee can keep a shadow above it |
| **T1.18** `text_shadow` | **open** | the one item that is a new glyph subsystem, not a prop — see the note below |
| **T1.19** `clamp(...)` | **landed** | `foundation::Sizing` + `dsl::prop::clamp`, folded by `dsl::prop::apply_sizing` in all four call sites |
| **T1.20** `input.reveal` | **landed** | `InputController::reveal(&ref, &scrollers)`; the reveal queue's target is `Stop` or `Element` |
| **T1.21** `blur=` | **landed** | `primitives::props::BlurProp` (`#[prop(name = blur, order = 850)]`) appends `Blur` to `composite`. The pass itself had never compiled — see the note below |

Three things the implementation taught that the plan did not predict, recorded because they change
how the rest should be built:

1. **A prop is not landed until a probe measures a *box*.** `shrink` had a style field and an
   allocator push and still could not be written from RSX; `grow` and the four bounds had neither.
   `riode-elements/tests/flex_layout_probe.rs` is the gate that would have caught all of that, and
   it caught two real defects: the shrink rounds shared the *running* overflow (two equal boxes
   settled at 180/220), and a size prop folded before `CoreProps::apply_to_node` had its `clamp`
   erased to `None`.
2. **`grow` needed a second half in `resolve_node_bounds`.** Allocation handing a box a share is not
   enough: a `Fit` box re-derives its own width from content, so the share was overwritten with
   zero. The rule is that a growable axis has no desire of its own — the same statement `Fill`
   makes — so it takes the bound the parent gave.
3. **`Sizing` wanted one home.** Four call sites (group, leaf, surface element, dynamic binding)
   each needed the same fold, and a bound written in three of them is a `max_w` that works in a
   builder and disappears in RSX. `dsl::prop::apply_sizing` is that home, and the dynamic binding
   takes the *style* rather than two size slots because a signal carrying `clamp(..)` has to move
   its bounds with it.

### 15.1 Three boundaries the implementation hit, and what was decided

**T1.7 stops at the seam: there is no `rounded=` on a leaf.** The plan preferred a shape
stage on the leaf's chain, but a *shorthand* cannot live on an element: `riode-elements`
does not depend on `riode-primitives`, and `riode-primitives` depends on the `riode`
facade, so a `rounded=` on `<img>` would be a cycle. What landed instead is the seam
`riode-core` can hold: `LeafProps.clip` (one bool, the same meaning as on a group) and
`LeafProps.paint: LayerPaint`, with `mask(Mask)` and `paint(LayerPaint)` on
`LeafBuilder`. A leaf has no surface for a mask or a shape to cut, so asking for either
also sets `has_layer` — otherwise the chains would compose and cut nothing, which is this
project's signature failure. A caller who wants rounded corners writes the stage
(`Shape::rounded(12.0)` from `riode-primitives`) or clips a parent `<g>`.

**T1.16's first lint is deliberately deferred, not forgotten.** The plan wanted a
compile-time warning for `<g absolute>` with no `w`/`h` (a box that `fit`s onto nothing).
A stable proc macro cannot emit warnings on today's Rust, and rule 8 forbids new compile
*errors* for code that works today, so there is no honest mechanism for it yet. The
second lint did ship, as an audit rather than a rule:
`riode-elements/tests/conditional_setters_probe.rs` calls every schema-CONDITIONAL
`*_when` setter on one builder — deleting a setter now fails the build instead of
quietly narrowing the DSL — and asserts that a `never`-conditioned `clip_when` pushes no
scissor, because a conditional setter that applied itself unconditionally would pass the
first half and still be wrong. When `proc_macro_diagnostic` stabilises, or when the
schema becomes a build-time code generator, the warning is one visitor away.

**`blur=` was not a missing prop, it was a pass that had never compiled.** Adding
`BlurProp` exposed `primitives/blur/blur.wgsl`: a legacy standalone module with its own
`vs_main` and `src_tex`, written before passes were composed into one group shader. Put
in a `composite` chain it produced a group with two vertex entry points — a shader that
cannot compile, and nothing referenced it, so nothing had ever asked. It is now a
`pass_apply` body that reads the capture level the radius names and puts what is behind
*under* the layer's own content: `fill` + `blur` is frosted glass, not a filter that
erases the panel. The separable tap kernel it used to carry was also the wrong tool once
the capture had a Gaussian pyramid — the taps were a hand-rolled substitute for a level
read.

### 15.2 The one item still open, and why it is not a prop

**T1.18 `text_shadow=`** is the only Tier 0/Tier 1 item left, and the reason is
structural rather than a matter of time. Everything else in this tier is a field, a
grammar, or a slot in an existing chain; a glyph shadow is a new *subsystem*:

- Glyphs are not painted through the layer chain. They are quads in a vertex buffer that
  sample the glyph atlas (`shaders/glyph.wgsl`), drawn straight into whatever target is
  bound. A `shadow=` today is a `Pass` over a node's `ShapeContainer` — an SDF of the
  box, accumulated per layer. There is no box to cast from here, and no chain to append
  to.
- A per-glyph blur cannot be the answer. Each glyph is a separate quad whose UVs are
  pinned to its own atlas rectangle, so a wide kernel samples clamped texels: every
  glyph gets a halo clipped to its own box, letters never merge into one silhouette, and
  the result is visibly wrong beside Firefox or Chrome, which gaussian the *union* of the
  run's coverage. The atlas is also packed, so reading wider would bleed neighbouring
  glyphs in.
- The correct shape of the feature is therefore: render the run's coverage into an
  offscreen target, blur it (two separable passes, or a level of a pyramid), composite it
  offset and tinted *under* the sharp run. That is a render-target lifetime, a blur
  pipeline, a composite step, and a cache keyed by run identity — a subsystem like the
  one `layers/` is, and one that cannot be reviewed by reading a diff alone.

It is left out deliberately rather than shipped as a lie. The DSL's worst failure mode —
a value that is accepted and painted as something else, the subject of commit `adf88eaf`
— is exactly what a half-glyph-shadow would be, and the alternative (drawing the run
offset a few times) is a blur that says `text-shadow` and means "smear". The spelling is
already reserved and unambiguous, `text_shadow="0 2 12 0 #00000080"`, because it is the
same grammar `shadow=` takes; what is missing is the stage, and the stage is the work.

**Status after this iteration.** The plumbing is landed end to end on a correctness-preserving
fallback: `GlyphShadow` (a core type, since `riode-elements` has no `riode-primitives`
dependency) carries the shared grammar's layers; `text_shadow=` on `<text>` lowers through the
*same* `parse_shadow` code as `shadow=`; `DrawGlyphs`/`PlacedGlyphs` carry it (hashed by
allocation identity like the run); the engine paints layers **under** the run, offset by
dpr-scaled `dx/dy`, through one shared `emit_run_pass`. Zero-sigma layers paint exactly (CSS
zero-blur text shadows work); a layer with sigma or spread is **skipped with a one-time
warning**, never smeared. Proven by tests in core, elements, and the engine (73 lib tests).
**Open: the offscreen blur stage** — coverage target, separable blur or a pyramid level,
composite, and the run-identity cache (the key convention is already in `emit_run_pass`). It
is a review-by-window subsystem per the note above, and lands with the developer's visual
pass.

When it lands, the invariants to keep are the ones above: one grammar for both
silhouettes, sigma in logical px scaled by `geo.dpr` (matching `blur=` and the rewritten
`Shadow`), the shadow painted under the run and clipped by the same clip stack, and a
cache keyed by run identity so a stationary label pays for the blur once.

---

## 15.3 Status after the build-time grammars landed — 2024-12-01

The four build-time literal grammars (`fill=` colour/gradient, `shadow=`,
`outline=`, and the paint value) are **SHIPPED**: `view!` parses the literal
and emits constructor tokens at macro expansion (commit `906e`, squashed into
the audit-fix commit; conflict resolution `tlur → tysp` took the parent side,
six files restored from `906e`, history linear). No runtime grammar parser
exists — the static/live split is unchanged.

| Tier | Before | Now | Basis |
| :--- | ---: | ---: | :--- |
| Tier 0 | 87 | 87 | T0.5 (fill/surface one slot) unchanged — the grammars landed as prop spellings, not as a slot merge; T0.6 still missing the `absolute reserve` placement reading |
| Tier 1 | 91 | 91 | T1.16 macro warning still deferred; T1.18 `text_shadow=` still open (§15.2 — a subsystem, not a prop) |
| Tier 2/T3/T4 | 0 | 0 | untouched this session |
| Tier 5 | 18 | 100 | T5.1 (paint slots as named props) and T5.2 (a string form for every concept) shipped with the grammars |
| **Overall** | **54** | **57** | +2.9 from the two Tier 5 items going 25 → 100 across the 52-item count |

Still parked: variants (§2.5–2.7), drag snap/inertia (§3.1), reorder
(§3.7), morph/path/filter (§9.6–9.7). The position grammar and the timeline
stagger (§1.5–1.6) are no longer parked — they landed as `anim/position.rs`
and `anim/stagger.rs`, and the timeline builder now reads a position literal
per entry (`<`, `>`, `+=`/`-=`, `label[+-=offset]`, seconds), resolved at
insertion so the engine only ever sees seconds.

The commit gate (`cargo lint`) has not been run since; the workspace gate is
still blocked by the toolkit WIP. Nothing in this section is measured: the new
`position_tests` and `stagger_tests` are written and unrun, because the build
belongs to the developer (AGENTS.md: no agent-driven cargo).

---

## 16. The props expansion — `#[props]`, `#[grammar]`, `#[expand]`, `#[axe]`

Research basis (this section's facts are verified against the tree, not
assumed): the grammar engine is `parse_prop!`
(`riode-elements/macros/src/primitives/value_parser/grammar.rs`), a
proc-macro dispatching on grammar NAMES hardcoded in its match arm —
`enum`, `size`, `box_spacing`, `px`/`number`/`bool`, `integer`, `color`,
`ratio`, `numeric_unit`, `flags`, `stage_list`, `shadow`, `outline`,
`stroke`, `shape`/`mask_expr`/`transform_list`, `paint`, `passthrough`.
Per-prop `macro_rules!` wrappers (`__riode_group_fill_prop!`,
`property_syntax.rs`, `g::syntax`) bind a grammar to a prop NAME; the
`riode-property-schema` name-tables decide which keys have literal syntax.
Consequences that shape everything below: a user **cannot author a grammar
without forking the value parser crate**; grammar output is **bare typed
values** (no `Prop`), so live signals cannot flow through a grammar today;
and a string literal can only meet its parser inside a macro expansion that
still holds the token — `view!` knows only tag + key + literal, so any
function boundary turns the parse into a runtime affair.

### T6.1 `#[props]` — a bundle struct owns its attribute surface — DONE (the `#[props]` derive in riode-elements/macros/src/props_bundle.rs)

```rust
#[props]
pub struct CardPaint {
    #[grammar(paint)]   pub fill:    Option<Paint>,
    #[grammar(shadow)]  pub shadow:  Option<Shadow>,
    #[grammar(rounded)] pub rounded: Option<f32>,
    pub opacity: Option<f32>,        // no grammar: typed values only
}
```

- Field name = attribute name; field type = the marker's `Args`; grammar
  declared per field, explicitly, or the field has NO string form.
- The derive generates (user never writes or reads this): the `BundleProp<T>`
  access impl (one global trait, core dsl), the `CardPaintAttrs` surface
  trait + blanket impl over `BundleProp<CardPaint>`, `apply_to` (field
  order, `extras` last), the open `prop::<M>()` tail, and the bundle's
  dispatch macro `CardPaint_attrs!` — arms ONLY for fields that declared a
  grammar; the terminal arm is a `compile_error!` naming the field, never a
  pass-through.
- Acceptance: `group/marker_props_tests.rs` rewritten against the field
  form; `opacity="0.9"` fails naming `opacity`; a duplicate marker via the
  open tail still collides loudly.

### T6.2 `#[expand]` — the call site's flat attributes gather into an argument — MOSTLY DONE (dispatch lives; import rule below)

```rust
#[component]
fn Card(#[expand] paint: CardPaint, props: GroupPositionProps, children: Children) -> impl IntoElement
```

- `#[expand]` on an argument = "call-site attributes for this bundle's field
  names route here". The component macro emits exactly one
  `impl BundleProp<CardPaint> for CardPropsBuilder`.
- Without `#[expand]`, the bundle is an ordinary value slot
  (`props={GroupPositionProps { … }}` wholesale).
- `{..paint}` on a component tag spreads one bundle into another's
  `#[expand]` argument (bundle-to-bundle forwarding, Badge→Card shape).
- Deleted: the `#[component(paint(...))]` annotation, the fixed
  marker-setter vocabulary table, the reserved-name detection
  (`props`/`paint` sniffing). The call-site ambiguity (field vs bundle
  attribute) resolves by Rust's inherent-over-trait method rule.
- Acceptance: the user example — `<Card fill="#1C1C22" shadow="…" w=280
  props={…} />` — compiles with zero annotations and zero reserved names;
  `frobnicate=3` is the named unknown-attribute error.

### T6.3 `#[grammar]` on component arguments + the `::riode::grammar` namespace — MOSTLY DONE (facade namespace live; component dispatch routes literals)

```rust
#[component]
fn Card(#[grammar(paint)] fill: Option<Paint>, …)
```

- The component argument case is the SIMPLE one: attr and macro share one
  expansion — no cross-crate metadata problem.
- The component macro generates the component's dispatch macro (`Card_attr!`)
  with one explicit arm per argument: `#[grammar(g)]` args invoke the
  grammar; `String`-typed args get `String::from($lit)` (generated
  per-argument from the declared type — the one string form without
  `#[grammar]`; vetoable); everything else has no arm, and the terminal arm
  is a named compile error.
- The grammar NAMES (`paint`, `shadow`, `rounded`, …) resolve through ONE
  framework namespace — `::riode::grammar::{paint, shadow, …}` — thin
  re-exports of the existing `g::syntax` parser macros. The namespace is the
  framework's own vocabulary (same status as `riode-primitives` itself);
  custom grammars pass a full macro path. The
  `riode-property-schema::group_literal_property` name-table KEEPS serving
  `<g>` (framework vocabulary, its own domain) but its role stops at `<g>` —
  bundles and components never read it.
- Import rule: a bundle's dispatch macro travels with the bundle
  (`use …::{CardPaint, CardPaint_attrs}`). One import per bundle, the same
  ceremony as a trait import.
- RESOLVED MECHANICS (established against rustc 2026-06 nightly, this batch):
  a component's dispatch macro is `#[macro_export] macro_rules! {Tag}_attr`
  plus a `#[doc(hidden)] pub(crate) use {Tag}_attr;` beside it — the hoist
  serves cross-crate re-exports (the facade prelude carries
  `Focusable_attr`/`FocusScope_attr`/`ScrollView_attr`/`VirtualScrollView_attr`),
  the re-export lets same-crate glob imports (`use super::chrome::*;`)
  carry it to consuming modules. Two rustc walls shaped this: a
  macro-expanded `#[macro_export]` macro cannot be referred to by path
  inside its own crate (so explicit `use crate::X_attr;` imports fail),
  and the same-module `pub use` of the hoisted name conflicts (E0255)
  when the component is defined at the crate root — wrap crate-root
  components in a module (the probes do). `view!` emits the attribute key
  as an IDENT, never a string: `quote!` renders a `String` key as a
  literal, and no dispatch arm matches a literal key.
- Acceptance: `<Card fill="#1C1C22">` parses at the call-site expansion with
  the literal surviving token-for-token into the grammar macro; T5.1/T5.2's
  grammars are reachable unchanged through the namespace.

### T6.4 `riode-macro-grammar` — a crate for authoring compile-time grammars — NOT STARTED

The gap the research exposed: today's grammar combinators are private to the
value-parser crate's match. This crate makes them a public authoring kit:

- The combinator layer extracted from `value_parser/model.rs` +
  `grammar.rs`: colour spellings, number/unit, keyword tables, sequences,
  flags, stage lists, passthrough — as `macro_rules!`-composable pieces plus
  one proc-macro entry
  (`riode_grammar! { my_format { … } }`) that emits a dispatch macro usable
  directly as `#[grammar(my_format)]`.
- Error reporting with real spans (the literal's span, the offending
  segment highlighted) — the property the current engine already has and
  the kit must not lose.
- The framework's own grammars (`::riode::grammar::*`) become clients of the
  kit — dogfooding is the acceptance test: if `grammar::shadow` cannot be
  written in the kit, the kit is not done.
- Loose coupling: the kit depends on nothing but `proc_macro2`/`syn`/`quote`
  and emits ordinary constructor expressions; the user's types stay plain
  structs. A user grammar is a leaf in the pipeline, composable into bundles
  via `#[grammar]` with no framework change.

### T6.5 `format!`-style holes in grammar values — NOT STARTED (researched: mechanism, below)

```rust
<Card shadow="0 8 {blur} 0 #00000040" />
<Card fill="linear-gradient(90deg, #101014, {tint})" />
```

- Mechanism (macro level): the literal splits on `{expr}` holes BEFORE the
  grammar parses; each fixed segment parses as today; hole contents splice
  into the emitted constructor as Rust expression tokens (`blur`,
  `blur * 2.0`). `format!`-style — the hole is an expression, not a name.
- The structural change this forces: grammar output becomes `Prop<T>`.
  Hole-free literals emit `Prop::Static(value)` (today's behaviour,
  unchanged); holed literals emit
  `Prop::Dynamic(Rc::new(move || Shadow::web_like(0.0, 8.0, (blur).into(), 0.0, color)))`
  — the closure re-evaluates under the paint refresh, the same dynamic path
  `prop_dynamic` rides. `#[grammar]` field types accept `Option<Prop<T>>`
  for this (the plain `Option<T>` form stays for static-only bundles).
- Rejected: `{val:.1}`-style format specifiers — holes are raw expressions;
  formatting is the expression's job (`{blur.round()}`). One documented
  deviation from `format!`, recorded here so it stays a decision.
- Acceptance: the holed shadow example compiles; mutating `blur`'s signal
  re-evaluates only the holed segment's contribution; the hole-free literal
  path emits byte-identical uniforms to today.

### T6.6 Signal support through grammars — NOT STARTED (same mechanism as T6.5)

- The hole expression may read a `Signal<f32>` etc.; the emitted
  `Prop::Dynamic` closure reads it under the ambient subscriber, so the
  bundle's value is live — the property T5.7 preserved for markers, now
  through string grammars.
- Rule recorded: a grammar's output is ALWAYS `Prop<T>`; "static" is the
  hole-free special case. No grammar returns a bare value anymore, so no
  call site has two paths.
- Acceptance: a bundle field driven by `shadow="0 8 {s.blur} 0 #a"`
  repaints when `s.blur` flips, and does NOT repaint when unrelated signals
  change (the closure reads exactly its holes).

### T6.7 `#[axe]` — per-argument axis declaration — DONE (component_axes_probe green)

```rust
#[axe] hovered: bool,
#[axe] pressed: bool,
```

- Replaces `#[component(axes(...))]`: the vocabulary is declared where it is
  read, per argument. The component macro collects the `#[axe]` args into
  the `AXES` const (names + kinds; kind from the argument type or an attr —
  settled at implementation, `Momentary` default preserved).
- The body keeps reading axes LIVE through the mask (`if @hovered { … }` on
  the `<g>`, bare `@hovered` exposure) — the `bool` in the signature is the
  declaration's vocabulary, NOT a value the body reads as a field (a plain
  `bool` would freeze at build time — the defect T5.9 removed). Recorded
  here so the rework does not reintroduce it.
- `props_when`/`axes` threading (T5.8 step 4, T5.9) is unchanged plumbing
  under the new spelling.
- Acceptance: `component_axes_probe.rs` passes with `#[axe]` spellings;
  `#[component(axes(...))]` is gone.

### T6.8 `GroupPositionProps` under `#[props]` — NOT STARTED

- The positional bundle becomes a `#[props]` struct (`w`, `h`, `ml`, `mr`,
  `mt`, `mb`, `mx`, `my`, `self_align`, … fields); its setters/`apply_to`
  come from the derive; the component macro's hand-written
  `passthrough_setters` table is deleted.
- Flat positional attributes on a component tag keep routing to the
  SURFACE (w=280 on `<Card>` is surface, not bundle) — the user example
  fixes this reading; a positional bundle is gathered only via `#[expand]`.
- Dependencies: T6.1. Acceptance: `group/position_props_tests.rs` passes
  against the derive; the component macro's positional table is gone.

### Sequencing and coupling

T6.1 → T6.2 → T6.3 form the spine (one bundle, one component, one call
site); T6.4 feeds T6.3's namespace and unlocks user grammars; T6.5 + T6.6
are one change (holes and signals share the `Prop<T>` grammar output) and
land AFTER the spine so the `Prop` unification touches the kit, not the
prototype; T6.7 and T6.8 are independent of each other, both after the
spine. Nothing in Tier 6 reuses the `__when_*` machinery (deleted in T5.9)
or the fixed vocabulary tables (deleted in T6.2/T6.8) — the deletions are
part of the acceptance, not cleanup after.

---

## 16. Animation roadmap — merged from `animation-roadmap.md` (deleted; this section is its home)

The execution view of `animation-desired.md` §10. One line per front, verdict-style; the
ordering rule that survives the merge is: **macros and props first, then gates, then the
cursor, then presence and scroll — everything else is sugar over those.**

### 16.1 Front status

| Front | State |
| :--- | :--- |
| Phases 0–4 (macro layer, props contract, gates, cursor, presence, scroll) | SHIPPED |
| Phase 5 sugar (`enter=`, `MotionConfig`, `use_layout`, `layout_id`, `use_observer`, dev-console scrubber) | SHIPPED — `dsl/observer.rs`, `dsl/layout_id.rs`, `dev/scrubber.rs` |
| Build-time paint grammars (`fill=`, `shadow=`, `outline=`, gradients) | SHIPPED — see T5.2 |
| Timeline position grammar (§1.5), stagger (§1.6) | SHIPPED — `anim/position.rs`, `anim/stagger.rs`; the grid stagger form stays parked |
| Conflict resolution / history shape | RESOLVED; one linear chain, `dev` at the tip |

### 16.2 Open tasks this section carries (priority in order)

| Task | Kind | Priority | Status |
| :--- | :--- | :--- | :--- |
| **A1** `SplitText` (`split=` + `mask=`) | the one new paint-stage piece | P1 — the only Phase 5 remainder | LANDED |
| **A2** `text_shadow=` blur stage | = T1.18's open half | P1 — blocked on the visual pass | LANDED (visual pass pending) |
| **A3** transition followers beyond x/y | engine half: scale compensation in `FlipCell` (size deltas render as a spring-settling scale); text half: run-ink fade via `text::props_settle::PropSettle` (size/spacing stay shape-time by ruling) | P2 | LANDED |
| **A4** timeline keyframes, `Ease::curve`, repeat-on-timeline, instant-transition scope | §7.1/§1.x remainder | P2 | LANDED (all four pieces) |
| **A5** `Scrub::Smooth` | GSAP `scrub: <seconds>` shape; `scrub_with(handle, progress, Scrub::Smooth(secs))` | P3 | LANDED |
| **A6** Variants / named states | `VariantMachine` + `use_variants` — named timelines, one active; base props are the resting state | P3 | LANDED |
| **A7** Drag snap/inertia | `DragValue` behavior + `use_drag_value` — 1:1 drag, hand-off release coast, snap lattice | P3 | LANDED |
| **A8** Reorder (`on:reorder`) | `ReorderState` — the demo's algorithm extracted; rows keep their own FLIP follow | P3 | LANDED |
| **A9** MorphSVG / DrawSVG / MotionPath | LANDED: `foundation/path/` (`PathData`, ear-clip fill + stroke-ribbon triangulation) + `SceneCommand::DrawPath` + the `<vec>` leaf + the wgpu raster (`Op::Path`, rect-shader pipeline over a path buffer, premultiplied; fill rules (nonzero/evenodd with keyhole bridging) and mitred stroke joints LANDED in `foundation/path/fill.rs`; visual pass pending). Features LANDED at the geometry: `morph` (same-shape per-segment lerp, mismatch holds), `sample` (arc-length track + tangent), dashed strokes (`PathStroke.dash` + `stroke_triangles_dashed`, `<vec>.dash`). Anim wiring LANDED (`<vec>.reveal(progress)` / `.morph(from, to, t)` / `.motion(track, t)`, build-time evaluation in the tracked view scope). A9's remainder is the user's visual pass on `<vec>` | P3 | LANDED (visual pass pending) |
| **A10** Filter chains (`filter=`) | `ColorMatrix` composite stage + CSS filter-function grammar, lists composed at macro time | P3 | LANDED (visual pass pending) |

### 16.3 Test baselines as recorded at merge time

core 141+, elements 104+, primitives 50 (+grammar probes), schema 3, devtools 9, a11y 4,
widgets 9. Pre-existing failures carried, not ours: 5 × `flex_layout_probe`, 2 × anim
(clock/timeline float asserts).
