# dsl-plan.md — improving the DSL

A plan, not a changelog. It is ordered the way the decisions actually get made: from
changes that impose nothing (fix a silent wrong answer) to changes that impose
everything (a different authoring model). Read the top third as cleanup, the middle
as additions, the bottom as decisions that need agreement before anyone writes code.

Every item shows what a component looks like with it. An example settles in five
seconds what a paragraph of description argues for two minutes.

Two sections go deeper than the list. **§10** is the other half of the question: *where
each item lands*, and whether the plan keeps `riode-core` as lean as it is today — with
the five things currently on the wrong side of a crate boundary and the six rules that
keep them from coming back. **§11** is the one item that changes who owns a value:
`@hovered`/`@pressed`/`@focused` as engine-owned state an editor can enumerate, which is a
different thing from a prop and needs its own staging — and where the elegant answer turned
out to be *no new table at all*.

Companion documents: `.agents/dsl.md` (how it behaves today), `html-gap.md` (parity
gaps with a proposed spelling each), `dsl-shorthands.md` (the string form every
concept should get, and why `surface` becomes `material` rather than disappearing).

---

## 0. The ladder

"Opinionated" here means one thing: **how much it changes what you already write.**
A fix to a colour parser asks nothing of you. A rename asks you to relearn a word. A
new authoring mode asks you to relearn what a tag is.

| Tier | Kind | Who feels it | Risk |
| :--- | :--- | :--- | :--- |
| **0** | the engine quietly does the wrong thing | anyone who hit it, silently | none: behaviour only becomes *correct*, or loud |
| **1** | additive prop, engine support already there | nobody unless they opt in | none: existing views are untouched |
| **2** | alias: additive, but the old name stops being taught | anyone reading new docs | none at compile, some at review |
| **3** | new engine state or a new concept on an existing element | anyone writing interaction | low: new surface, no removed surface |
| **4** | a new element or subsystem | anyone building a real app | medium: new code paths, new tests |
| **5** | the shape of the API changes | everyone, at the next touch | high: renames, grammars, a new meaning for a tag |
| **6** | researched, not justified | — | unknown, which is why it is last |

The tiers are also a shipping order: 0 and 1 can land in a week without breaking a
single example, and each one makes the next tier cheaper to argue about.

---

## 1. Diagnosis

Three separate problems, often mistaken for one:

**(a) Names that lie.** `align_h`/`align_v` are main/cross, not horizontal/
vertical. `gap_x`/`gap_y` are main/cross. `x`/`y` are a translate on `<g>` and a
silently-dropped offset on leaves. `visible={false}` removes the space. `fold`
means "fill without a floor". Every one of these is a sentence the docs have to
spend to undo an impression the name created.

**(b) Silent divergences.** Row default, `fit` default, no clipping, absolute
against the direct parent, margins-as-insets, min-content shrink floors. None is
wrong; all are invisible until they bite. Docs can fix the surprise, not the
underlying need to read a manual.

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
(main/cross) is deliberate, the *names* are not.

---

## 3. Tier 0 — no API change: stop lying

Nothing here adds a prop. Each is a case where the engine accepts something and does
something other than what it says, which is the only failure mode a UI DSL cannot
afford: it costs a debugging session and produces no error.

#### T0.1 `Color::from(u32)` must not drop alpha

```rust
#[component]
fn Scrim() -> impl IntoElement {
    view! {
        // today: opaque rgb(0x18, 0x1B, 0xCC) — the CC is read as BLUE, not alpha
        <g absolute w="fill" h="fill" fill={0x18181BCC} />
        // workaround, and the only one: a string
        <g absolute w="fill" h="fill" fill="#18181BCC" />
    }
}
```

Eight hex digits read as though alpha were included and then throw it away. Either
honour `0xRRGGBBAA` in `From<u32>`, or make an 8-digit integer a compile error whose
message names `"#rrggbbaa"`. The second is cheaper and honest.

#### T0.2 `Shadow::from("0 4px 12px …")` must strip units

```rust
#[component]
fn Card() -> impl IntoElement {
    view! {
        // today: every dimension parses to 0.0, so this draws a hard edge
        <g w={240} h={120} underlay={Shadow::from("0 8px 24px 0 #00000040")} />
        // the form that works today, because there are no units to strip
        <g w={240} h={120} underlay={Shadow::from("0 8 24 0 #00000040")} />
    }
}
```

A CSS-shaped string is what everyone writes first; it must either work or fail. Strip
`px`, and reject the string when it cannot be parsed rather than silently flattening
the shadow.

#### T0.3 `Fill::linear_gradient` must paint its stops

```rust
#[component]
fn Panel() -> impl IntoElement {
    view! {
        // today: paints ONE flat colour — the first stop — and drops the rest
        <g w="fill" h={160}
           surface={[Fill::linear_gradient(90.0, [(0.0, 0x101014), (1.0, 0x1C1C22)])]} />
    }
}
```

The signature already takes an angle and a stop list, so the API is not in question;
the shader currently collapses it to `stops.next()`. A gradient that renders as a
solid is worse than no gradient function at all, because the call site looks right.

#### T0.4 Spacing: zero means "unset", and declaration order decides

```rust
#[component]
fn Field() -> impl IntoElement {
    view! {
        // today: 16 on all four sides. px={0} is not a value, it is "no value"
        <g p={16} px={0} clip>
            <text s={14}>"the input never reaches the edge"</text>
        </g>
    }
}
```

`Padding::merged` keeps the receiver wherever the incoming side is `0.0`, so a zero can
never win, and the *last non-zero* value wins by write order rather than by specificity
(side > axis > all). Fix by carrying "specified" alongside the value, so `px={0}` is
expressible and precedence matches what a CSS developer predicts.

Two related facts worth a doc line while in here: padding sits inside the box, but the
clip is at the border box, so padding never buys a gutter against a clip edge.

#### T0.5 Two spellings for one slot: say which wins

```rust
#[component]
fn Badge() -> impl IntoElement {
    view! {
        // both go to the surface chain; fill is appended after surface, so fill is on top
        <g surface={[Fill::solid(0x22C55E)]} fill={0x16A34A} rounded={999} p={4}>
            <text s={11}>"new"</text>
        </g>
    }
}
```

Deliberate — the spellings are sugar for the same slot — but undocumented, so a reader
cannot predict the order. One table in `.agents/dsl.md` §5.1 settles `fill`/`surface`,
`stroke`/`after_children`, `rounded`/`squircle`/`superellipse`. No code.

#### T0.6 Three ways to hide: put the triage first

```rust
#[component]
fn Tabs() -> impl IntoElement {
    let editing = use_signal(false);
    view! {
        // keeps the node, keeps the space, paints nothing
        <g layout_presence="placeholder" />
        // keeps the node, gives the space back
        <g visible={false} />
        // destroys the node and its state
        <if {editing.get()}>
            <text s={13}>"editing"</text>
        </if>
    }
}
```

All three are needed; the problem is that the guide explains them in three places and
the reader meets them in the wrong order. Make the triage table the first answer.
No code.

#### T0.7 `w={320}` is a desire, not a floor

```rust
#[component]
fn Sidebar() -> impl IntoElement {
    view! {
        // today: 320 is what it ASKS for; in a cramped row it shrinks to min-content
        <g w={320} shrink={0} />
        // until shrink exists, the only honest way to hold the width is to not be in the row
    }
}
```

Not fixable by naming: a fixed size that ignores content is the wrong default for a
content-driven engine. Fixed by T1.1/T1.3 plus one honest sentence in the guide.

#### T0.8 A missing asset must not pass silently

```rust
#[component]
fn Logo() -> impl IntoElement {
    view! {
        // today: a compile WARNING and a transparent placeholder sized 0x0
        <svg src="assets/logo.svgg" w={24} h={24} />
    }
}
```

The typo costs a rebuild and shows nothing. Make it an error, or make the placeholder
a visible magenta box so it cannot survive a screenshot review. Error is better: the
macro already knows the file is absent.

#### T0.9 `scrollable={true}` alone scrolls nothing

```rust
#[component]
fn List() -> impl IntoElement {
    view! {
        // today: compiles, looks like it scrolls, and does nothing
        <g w="fill" h={320} clip scrollable>
            <g col>{/* rows */}</g>
        </g>
        // scroll="vertical" is the prop that actually sets clip + viewport + direction
        <g w="fill" h={320} scroll="vertical">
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

Each of these is a prop over an engine capability that already works. No existing view
compiles differently, and no existing view renders differently. This is the tier to
ship first, because it is where "unsupported" turns into "supported" at the lowest
price.

#### T1.1 `shrink={0}` — a child that refuses to give way

```rust
#[component]
fn Toolbar() -> impl IntoElement {
    view! {
        <g row w="fill" gap={8} p={12}>
            <g shrink={0} w={180} fill="#1C1C22" p={8}>
                <text s={13}>"project name, never truncated"</text>
            </g>
            <g w="fill" fill="#15151A" p={8}>
                <text s={13} overflow="ellipsis">"the long description"</text>
            </g>
        </g>
    }
}
```

**Today** `NodeStyle.shrink` already defaults to `1.0` and `layout/engine.rs` already
pushes it into `MainAxisItems` — only the prop, the schema row and the setter are
missing. Without it, the only way to protect a width is to take the box out of the row.
**Breaking** no.

#### T1.2 `grow={n}` — weights instead of an equal split

```rust
#[component]
fn SplitPane() -> impl IntoElement {
    view! {
        <g row w="fill" h="fill">
            <g grow={2} h="fill" fill="#101014" />
            <g w={1} h="fill" fill="#27272A" />
            <g grow={1} h="fill" fill="#15151A" />
        </g>
    }
}
```

**Today** `allocate_main` computes `per_fill = remaining / fill_count`: every `fill`
child gets exactly the same share, so a 70/30 pane is impossible. Weighted split with
`fill` = weight 1 keeps today's behaviour byte-for-byte. **Breaking** no.

#### T1.3 `min_w` / `max_w` / `min_h` / `max_h` — a capped column that still shrinks

```rust
#[component]
fn Article() -> impl IntoElement {
    view! {
        <g w="fill" col align_v="center" p={24}>
            <g w="fill" max_w={600} min_w={280} col gap={12}>
                <text s={15} lh="1.5">"reads at 600, keeps shrinking below 600"</text>
            </g>
        </g>
    }
}
```

**Today** there is no cap: `w={600}` is a request that neither shrinks nor grows, and
`w="fill"` has no ceiling. This is the single most-requested parity item and the only
way to write the most ordinary page in the world. **Cost** four `NodeStyle` fields and
a clamp after desired size, before shrink; min wins over max. **Breaking** no.

#### T1.4 `ls` — letter-spacing

```rust
#[component]
fn Wordmark() -> impl IntoElement {
    view! {
        <text s={12} weight={700} ls={1.6} color="#E4E4E7">"R I O D E"</text>
    }
}
```

**Today** `TextConfig::letter_spacing` exists and `shape.rs` already applies it through
Parley — there is simply no prop and no literal parser. Accept `ls={1.6}` and
`ls="0.05em"`. **Breaking** no.

#### T1.5 `italic` and `variations` — the rest of the font

```rust
#[component]
fn Quote() -> impl IntoElement {
    view! {
        <text s={17} italic lh="1.5" color="#A1A1AA">"quoted"</text>
        <text s={28} weight={300} variations="opsz 32, wght 320">"display"</text>
    }
}
```

**Today** `TextConfig.style: FontStyle` and `TextConfig.variations: Vec<FontVariation>`
are both passed straight into shaping; nothing exposes them. Italic needs an italic
face loaded with `load_font` — Parley picks the face, so the prop selects, it does not
slant. **Breaking** no.

#### T1.6 `tint=` — a picture that takes the theme colour

```rust
#[component]
fn NavItem(hovered: Signal<bool>) -> impl IntoElement {
    view! {
        <g row gap={8} align_v="center">
            <svg src="assets/icon-home.svg" w={18} h={18}
                 tint={hovered.map(|h| if h { 0xF4F4F5 } else { 0x9CA3AF })} />
            <text s={14}>"Home"</text>
        </g>
    }
}
```

**Today** the image shader's vertex-colour slot *is* a tint — it computes
`s.rgb * tint.rgb, s.a * tint.a` — but `DrawImage` carries no colour, so nothing can set
it. This is the difference between "icons are files in one colour" and "icons are
content". A multiply tint suits a white-on-transparent icon; anything else wants an
alpha-as-coverage mode, which is the second half of the same work. **Breaking** no.

#### T1.7 Leaf `rounded` / `shape` / `clip` — an avatar can be a circle

```rust
#[component]
fn Avatar(name: String) -> impl IntoElement {
    view! {
        <g row gap={10} align_v="center">
            <img src="assets/me.jpg" w={36} h={36} rounded={999} />
            <svg src="assets/logo.svg" w={28} h={28} rounded={8} />
            <text s={13} clip max_lines={1} overflow="ellipsis">"a long label"</text>
        </g>
    }
}
```

**Today** a leaf has `padding` but no `clip`, no `shape`, no `rounded`, so a round
avatar means wrapping the image in a clipping `<g>` — one box and one layer per avatar.
**Cost** `LeafProps` fields, `apply_leaf_style`, and a rounded clip on the leaf's paint;
the group path already does this. **Breaking** no.

#### T1.8 `Stroke::align` — a ring that grows outward

```rust
#[component]
fn FocusRing() -> impl IntoElement {
    view! {
        // today: 2px of stroke eats 2px of the box, so the inner layout shifts
        <g w={120} h={40} stroke={(2.0, 0x6366F1)} />
        // proposed: an outline of the same width that paints outside the box
        <g w={120} h={40} stroke={Stroke::new(2.0, 0x6366F1).align(StrokeAlign::Outside)} />
    }
}
```

**Today** `Stroke` paints inside the outline, so a border is subtracted from the content
box, unlike CSS. `align(Inside/Center/Outside)` is outset math in one stage; per-side
`border` sugar rides the same change. **Breaking** no.

#### T1.9 `hidden` — invisible but still in the layout

```rust
#[component]
fn Step() -> impl IntoElement {
    let done = use_signal(false);
    view! {
        // today: this removes the box from the layout AND its space
        <g visible={!done.get()} w={24} h={24} fill="#22C55E" />
        // proposed: paints nothing, keeps its footprint — what visibility:hidden does
        <g hidden={done.map(|d| !d)} w={24} h={24} fill="#22C55E" />
    }
}
```

**Today** the "keep the footprint" behaviour exists under `layout_presence="placeholder"`,
which nobody guesses. `hidden` is an alias for it and a better name. **Breaking** no.

#### T1.10 Leaves honour `x` / `y`

```rust
#[component]
fn Compass() -> impl IntoElement {
    let offset = use_signal(0.0f32);
    view! {
        <g w={200} h={200} clip>
            <svg src="assets/needle.svg" w={8} h={40} x={offset.get()} y={-20} />
        </g>
    }
}
```

**Today** `LeafProps::x` and `::y` are written by the builders and read by nothing; on a
leaf they only flip `absolute` and the offset is dropped. Either honour them as a
paint-time translate like `<g>`, or reject them at compile time. Honouring is the
smaller surprise. **Breaking** no (today's behaviour is a no-op).

#### T1.11 `.fullscreen()` and `.visible()`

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

**Today** both are `pub(crate)` fields of `AppConfig` and unreachable from any builder,
so a kiosk build has to fork the crate. Two methods. **Breaking** no.

#### T1.12 `use_clipboard()` — copy without a selection

```rust
#[component]
fn InviteLink() -> impl IntoElement {
    let clip = use_clipboard();
    view! {
        <g row gap={8} align_v="center" cursor="pointer"
           on:click={move |_| clip.write("https://…/invite/abc")}>
            <text s={13}>"Copy invite link"</text>
        </g>
    }
}
```

**Today** the router owns a clipboard synced to the OS, with `clipboard()` /
`set_clipboard()`, but nothing hands it to a view — only Ctrl+C on selected text reaches
it. Expose it on `use_input()`. **Breaking** no.

#### T1.13 `use_window_size()` — a layout that knows how wide it is

```rust
#[component]
fn Header() -> impl IntoElement {
    let win = use_window_size();
    let wide = win.map(|v| v.w >= 900.0);
    view! {
        <g row={wide.get()} gap={16} p={16}>
            <text s={16} weight={600}>"Riode"</text>
        </g>
    }
}
```

**Today** `Engine::logical_size()`, `scale_factor()` and `resize()` know all of this, and
no view can reach it, so `100vh` layouts and any responsive decision are impossible.
Needs a `Viewport { w, h }` — not `Size`, which is already the sizing-intent enum — and a
signal the engine writes on resize. **Breaking** no.

#### T1.14 `use_reduced_motion()` — respect the platform setting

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

**Today** only `riode-input`'s reveal honours it internally; view code cannot ask.
One signal from the platform layer. **Breaking** no.

#### T1.15 A design-token recipe, as documentation

```rust
static THEME: Context<Theme> = initContext!();

#[derive(Clone, Copy)]
struct Theme { ink: Color, muted: Color, accent: Color, gap: f32 }

#[component]
fn App_() -> impl IntoElement {
    let theme = use_signal(Theme { ink: 0xF4F4F5, muted: 0x9CA3AF, accent: 0x6366F1, gap: 12.0 });
    view! {
        <Provider grant={THEME.provide(theme)}>
            <g col gap={theme.map(|t| t.gap)}>
                <text color={theme.map(|t| t.ink)} s={14}>"themed"</text>
            </g>
        </Provider>
    }
}
```

**Today** it works — `Context`/`Provider`/`initContext!` are all there — but it is
discoverable only by reading the source. A worked recipe in the guide costs nothing and
answers "is there theming?" without an engine feature. **Breaking** no.

#### T1.16 Two lints that catch silent layout mistakes

```rust
#[component]
fn Broken() -> impl IntoElement {
    view! {
        // lint: `absolute` with no w/h and no fixed-size content collapses to 0x0
        <g absolute anchor="center"><text s={13}>"are you sure"</text></g>
    }
}
```

The second lint is an audit, not a rule: every layout prop that can change should have a
`*_when` / `if @` path (`w_when`, `gap_when`, `p_when`, `align_v_when`, `visible_when`,
`z_when`, `transform_when`, `col_when`, `row_when` exist — confirm nothing else is
missing). `cargo lint` is already the gate, so a new rule is one visitor. **Breaking** no.

#### T1.17 `clip_x` / `clip_y` — one axis, not both

```rust
#[component]
fn Marquee() -> impl IntoElement {
    view! {
        <g w={240} h={40} clip_x={true} clip_y={false}>
            <g row w="fit">{/* slides horizontally, overflows vertically on purpose */}</g>
        </g>
    }
}
```

**Today** `clip` is a single bool for both axes, so a horizontally scrolling strip that
wants a drop shadow to escape vertically cannot be written. Two booleans in `NodeStyle`
plus the clip command carrying a mask instead of a rect. **Breaking** no.

#### T1.18 `text-shadow`

```rust
#[component]
fn Hero() -> impl IntoElement {
    view! {
        <text s={48} weight={800} color="#FFFFFF"
              text_shadow={Shadow::from("0 2 12 0 #00000080")}>"Riode"</text>
    }
}
```

**Today** glyphs have no shadow stage, so legibility over a busy image means painting a
blurred copy of the text yourself. A stage over the glyph run, reusing `Shadow`. The
one item in this tier that touches a shader. **Breaking** no.

---

## 5. Tier 2 — aliases: additive, but the old name stops being taught

An alias compiles alongside the old name forever; what changes is that the guide stops
using the old one. The cost is one more word to recognise, and the benefit is that the
first sentence a CSS developer reads is true.

#### T2.1 `justify` / `items` — the names flexbox already taught

```rust
#[component]
fn Bar() -> impl IntoElement {
    view! {
        // today: align_h is MAIN axis and align_v is CROSS, so in a col align_h is vertical
        <g row align_h="between" align_v="center" />
        // proposed: the words a CSS developer predicts
        <g row justify="between" items="center" />
    }
}
```

`align_h`/`align_v` are not wrong, they are *screen*-named for *flow*-meaning. Keep both
working; `justify` = main distribution, `items` = cross alignment. **Cost** two schema
rows, four shorthand methods. **Breaking** no.

#### T2.2 `gap_main` / `gap_cross` — same problem, same fix

```rust
#[component]
fn List() -> impl IntoElement {
    view! {
        // today: in a col, gap_x spaces the rows VERTICALLY
        <g col gap_x={8} />
        // proposed
        <g col gap_main={8} />
    }
}
```

**Cost** two rows, two methods. Note the existing `gap_x`/`gap_y` already change meaning
with direction, so the alias is a rename of the *concept*, not the behaviour.
**Breaking** no.

#### T2.3 `overlay` — a z clamp, not a position

```rust
#[component]
fn Dropdown() -> impl IntoElement {
    view! {
        // today: is_overlay is a paint-order clamp, named as though it were a position
        <g absolute anchor="top" is_overlay={true} />
        // proposed: reads as "paints above siblings", which is all it does
        <g absolute overlay={true} />
    }
}
```

`is_overlay` raises paint order and clamps against siblings; it is not `position: fixed`.
Alias plus one line of documentation, which is what stops the "my dropdown is clipped by
the window" afternoon. **Breaking** no.

#### T2.4 `fill_min` — `fold` by another name

```rust
#[component]
fn Scroller() -> impl IntoElement {
    view! {
        // today: "fold" is the scroll-child idiom — fills the room, asks for none of it
        <g w="fold" h="fold" />
        // proposed: the name says what it does
        <g w="fill_min" h="fill_min" />
    }
}
```

Keep the mechanism, keep the old spelling, teach the new one. **Breaking** no.

---

## 6. Tier 3 — new engine state and concepts on existing elements

These do not add an element or change the shape of the API, but they do add a thing to
learn. Each is only worth it if the ergonomic return is large, which is why there are
four of them and not fourteen.

#### T3.1 `@hovered` / `@pressed` / `@focused` — state without a handler

```rust
#[component]
fn Button(label: String) -> impl IntoElement {
    view! {
        <g row align_v="center" justify="center"
           p={10} rounded={10} cursor="pointer" fill={0x1C1C22} on:click={|_| go()}
           if @hovered { fill={0x27272A} }
           if @pressed { fill={0x3F3F46} }>
            <text s={13}>{label}</text>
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

#### T3.2 `fixed` + `layer="overlay"` — something outside its parent

```rust
#[component]
fn Shell() -> impl IntoElement {
    view! {
        <g w="fill" h="fill" col>
            <g w="fill" h="fill" clip>{/* the page, scrolls */}</g>
            // today: is_overlay inside a root-sized box, one per layer, by hand
            // proposed: anchored to the window, painted last
            <g fixed bottom={0} left={0} right={0} h={56} layer="overlay"
               fill={0x18181B} p={12}>
                <text s={12}>"status bar"</text>
            </g>
        </g>
    }
}
```

`is_overlay` is paint order only, so a tooltip or a toast must live inside a root-sized
box to be positioned against the window. `fixed` is a new containing block (the window)
and `layer="overlay"` is the paint layer. **Breaking** no.

#### T3.3 `vw` / `vh` — sizes relative to the window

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
the value is that `h="50vh"` is one prop instead of a signal plus a hook.

#### T3.4 `disabled` — a state, not a convention

```rust
#[component]
fn Submit(valid: Signal<bool>) -> impl IntoElement {
    view! {
        <g disabled={valid.map(|v| !v)} cursor="pointer"
           p={10} rounded={10} fill={0x6366F1}
           // the engine owns the dim and the hit block; the view owns nothing
           if @disabled { opacity={0.45} }>
            <text s={13} color="#FFFFFF">"Save"</text>
        </g>
    }
}
```

**Today** "disabled" is `opacity` + not registering a handler + remembering to change the
cursor, repeated per control. This is a state flag the engine understands: it blocks
hits, refuses focus, and exposes `@disabled` for the view to style. **Breaking** no.

---

## 7. Tier 4 — new elements and subsystems

Bigger surface, real code paths, and each one is only worth building once the tier above
is in place: a grid is not much use before `min_w`, and an input widget is not much use
before `@focused`.

#### T4.1 Inline `<svg>` markup

```rust
#[component]
fn Bell() -> impl IntoElement {
    view! {
        <svg w={20} h={20} tint={0xE4E4E7}>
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

#### T4.2 `Input` / `TextArea` — the widget over the editable run

```rust
#[component]
fn Search() -> impl IntoElement {
    let q = use_signal(String::new());
    view! {
        <Input value={q} placeholder="Search" s={14} w={280} h={36}
               rounded={8} p={10} fill={0x18181B}
               on_change={|next: &str| q.set(next.to_owned())} />
    }
}
```

**Today** the hard part already exists and is documented nowhere: an `editable` `<text>`
run takes typing, Enter, Backspace/Delete, paste and inline IME, and reports through
`on_input`. What is missing is the box around it — placeholder, padding, focus ring,
shrink-to-fit, a caret colour default. **Breaking** no (a new component).

#### T4.3 A grid, not a helper

```rust
#[component]
fn Gallery(cards: Vec<Element>) -> impl IntoElement {
    let win = use_window_size();
    view! {
        // today: AutoGrid takes a Signal<f32> width and wraps each cell by hand
        <AutoGrid width={win.map(|v| v.w)} min_child={180.0} gap={12.0}>
            {cards}
        </AutoGrid>
        // proposed: a container that computes its own columns
        <g cols="repeat(auto-fit, 180)" gap={12}>{cards}</g>
    }
}
```

`AutoGrid` is a component that reads a width signal it cannot obtain (T1.13) and wraps
children in boxes it invents. Promoting it to a container means the solver owns the
column count, and `cols={3}` / `cols="repeat(auto-fit,180)"` is the whole DSL. No spans,
no 2D placement — say so and stop. **Breaking** no.

#### T4.4 Accessibility that is more than a marker

```rust
#[component]
fn IconButton() -> impl IntoElement {
    view! {
        <g role="button" label="Close dialog" tab_index={0}
           on:click={|_| close()} on:key={|k| if k.code == KeyCode::Enter { close() }}>
            <svg src="assets/close.svg" w={16} h={16} tint={0xE4E4E7} />
        </g>
    }
}
```

Semantic markers exist internally and are exposed to nothing, so a screen reader sees an
unlabelled window. `role`/`label` on a box plus a platform bridge is the minimum honest
version. **Breaking** no.

#### T4.5 Scroll snapping

```rust
#[component]
fn Carousel() -> impl IntoElement {
    let sc = use_scroll(0.0);
    view! {
        <ScrollView width="fill" height={320} handle={sc} direction={Direction::Horizontal}
                    snap="start" snap_offset={16.0}>
            {/* slides at 320 wide each */}
        </ScrollView>
    }
}
```

Requires the clamp to expose its geometry, so it is larger than the two props suggest.
**Breaking** no.

#### T4.6 Remote and async pictures

```rust
#[component]
fn Profile(url: String) -> impl IntoElement {
    let img = use_async(move || fetch_image(&url));   // Signal<AsyncValue<ImageSource>>
    view! {
        <match {img.get()}>
            <case AsyncValue::Ready(src)>
                <img src={src} w={64} h={64} rounded={32} />
            </case>
            <case _>
                <g w={64} h={64} rounded={32} fill={0x27272A} />
            </case>
        </match>
    }
}
```

Everything is build-time today. The pieces exist — `ImageSource::from_rgba8`, `use_async`,
`AsyncValue` — so this is a loader with a state machine, not an engine change. Note the
platform question: a network fetch does not belong in the engine, and should not.

#### T4.7 An inspector overlay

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

#### T5.1 `surface` becomes `material`, and its siblings get real names

```rust
#[component]
fn GlassPanel() -> impl IntoElement {
    view! {
        // today
        <g w={320} p={16} rounded={16}
           surface={[Fill::solid(0x1C1C2299), Glass::builder().sigma(12.0).build()]}
           underlay={Shadow::from("0 8 32 0 #00000060")}
           after_children={[Stroke::new(1.0, 0xFFFFFF1A)]} />
        // proposed: what the box is made of, what it casts, what is drawn over it
        <g w={320} p={16} rounded={16}
           material="linear-gradient(#1C1C2299, #18181B99), frosted 12"
           shadow="0 8 32 0 #00000060"
           border="1 #FFFFFF1A" />
    }
}
```

`surface`, `underlay`, `after_children` and `composite` are engine phase names. Rename to
`material`, `shadow`, `border`/`overlay`, `effect`, keep every old name as an alias, and
delete the dead `material`/`overlay`/`effect` branches in `prop_value.rs` that a previous
rename left behind. Verdict and grammar are in `dsl-shorthands.md` §5. **Breaking** no
(aliases), **churn** high: every example and the guide.

#### T5.2 A string form for every concept

```rust
#[component]
fn Card() -> impl IntoElement {
    view! {
        <g w="fill" p={16}
           fill="linear-gradient(180deg, #1C1C22, #101014)"
           shape="rounded 16, tl 24"
           mask="box 24, subtract band 60% 40"
           stroke="1 #FFFFFF14"
           transform="translate(0, -2) scale(1.01)" />
    }
}
```

Today a gradient needs `surface={[…]}`, a per-corner shape needs `Shape::corners(…)`, and
a mask needs `Mask::new(MaskBox::new(24.0)).subtract(MaskBand::new(0.6, 40.0))`. The
grammars are specified in `dsl-shorthands.md` §4 and the machinery exists (`parse_prop!`
is a compile-time grammar, and there are three touch points per prop). The opinion here
is real: it makes the DSL a small CSS and makes the Rust constructors the escape hatch
rather than the default. **Breaking** no, **churn** high.

#### T5.3 Rich text: a paragraph with more than one style

```rust
#[component]
fn Terms(on_open: Rc<dyn Fn()>) -> impl IntoElement {
    view! {
        // today: impossible — one <text> is one TextConfig, one style
        <text s={14} lh="1.6">
            "By continuing you agree to the "
            <span weight={600}>"Terms"</span>
            " and the "
            <span weight={600} color={0x6366F1} on:click={move |_| on_open()}>"Privacy Policy"</span>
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

---

## 9. Tier 6 — researched, not justified yet

Real gaps, but each needs engine work whose payoff is unclear, or a decision nobody has
asked for. Listed so they stop being rediscovered, not because they are bad ideas.

| Item | What it would look like | Why it is here |
| :--- | :--- | :--- |
| A vector `<path>` element | `<path d="M0 0 L10 10" stroke={(2.0, 0xFF0000)} />` | paint here is SDF-shaped (rects, squircles, strokes); a general path is a second geometry pipeline, and T4.1 covers the icon case |
| `order` / `align-self` | `<g order={2} align_self="end" />` | per-child flexbox overrides; the solver is small on purpose and `grow`/`shrink` cover the common cases |
| Baseline alignment | `<g row items="baseline">` | needs text ascent exposed to the solver, which is a real coupling between layout and shaping |
| Per-element sticky | `<g sticky="top" />` | `ScrollView` already pins one element; per-child sticky is the general case and needs the clamp to own child geometry |
| `display: contents` | — | already unnecessary: `<if>`, `<for>` and `<match>` add no box |
| Container queries | `<g container>{/* children branch on this box's width */}</g>` | needs a per-node size signal readable during evaluation — a real feature, not a prop |
| RTL and writing modes | `dir="rtl"`, `writing_mode="vertical"` | the solver is LTR/TTB throughout; this is a solver change, not a prop |
| Multi-window | `App::config().window(...)` per window | nothing in the runtime is per-window |
| Window decorations, icon, min size | `.decorations(false).min_size(400, 300)` | platform layer, not DSL; only worth it when a shipping app asks |
| Web / wasm target | — | no story for the GPU path yet |
| A test harness with click simulation | `harness.click(key); harness.assert_rect(key, r);` | today: pixel tests plus `NodeQuery` geometry; a real harness is a router-level feature |
| `#rgb` / `#rgba` colour shorthand | `fill="#fff"` | three digits is a parsing nicety; the 8-digit form already exists and T0.1 is the real problem |

Two of these are worth watching rather than planning: **container queries** because the
window-size signal (T1.13) is 80 % of the machinery, and **per-element sticky** because
`ScrollView` already has the clamp that would have to generalise.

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
| `riode-elements/macros` | `view!`, `parse_prop!`, `ViewProps`/`LeafElement` derives, asset baking | schema, `rstml`, `resvg`, `image` | the runtime |
| `riode-property-schema` | prop names and their classification (builtin / literal / conditional) | nothing | everything else |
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
| named prop (`ViewProps` + `order`) | macros + schema | a new attribute that lands in a chain slot in sorted order | T1.8, T1.18, T5.1 |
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
| `maio-macro-support` | maio | build-time asset resolution and journalling | T0.8, T4.1 |

### 10.3 Item by item

"Core?" answers one question: **does this add a field, a variant or a concept to the
lean crate?** Every `no` is a win for the maintainer.

#### Tier 0

| Item | Lands in | Mechanism | Core? |
| :--- | :--- | :--- | :--- |
| T0.1 alpha in `Color::from(u32)` | `core/foundation/color.rs` | a `From` impl — the value is core vocabulary, so the fix is too | fix, no field |
| T0.2 `Shadow::from` units | `primitives/shadow/types.rs` | parse in the stage's own type; core never sees a shadow string | no |
| T0.3 gradient stops | `primitives/fill/` + its WGSL | stops go in the stage's uniforms; `Geo` has no gradient slot and needs none | no |
| T0.4 spacing merge | `core/foundation/spacing.rs` | `Padding`/`Margin` carry "specified"; the setters in elements are untouched | one field each |
| T0.5/T0.6/T0.7 | docs | — | no |
| T0.8 missing asset | `elements/macros/preshape` | the macro already knows the file is absent | no |
| T0.9 `scrollable` alone | `elements/group/syntax/flow.rs` | the `scrollable` setter also sets `clip`, or rejects; core's flag stays dumb | no |

#### Tier 1

| Item | Lands in | Mechanism | Core? |
| :--- | :--- | :--- | :--- |
| T1.1 `shrink` | core style + layout + schema + elements | the field already exists; add the prop | no (existing field) |
| T1.2 `grow` | core style + `layout/allocate_main` + schema | weighted split | one field |
| T1.3 `min/max` ×4 | core style + `layout/measure` + schema | clamp after desire | four fields |
| T1.4 `ls` | elements/text (config, setter, syntax) | text stays entirely out of core | no |
| T1.5 `italic`, `variations` | elements/text | same | no |
| T1.6 `tint` | core IR + elements + **engine** | `DrawImage` gains a `Color`, the vertex write fills it | one IR field |
| T1.7 leaf `rounded`/`clip` | elements first, core only if needed | **prefer the seam**: append a `Shape`/`Mask` stage to the leaf's paint chain. If it proves impossible, then a leaf clip command | maybe none |
| T1.8 `Stroke::align` | primitives only | `Reach::painting(outset)` already exists in core; the stage just reports it | no |
| T1.9 `hidden` | elements only | alias to the existing `LayoutPresence::Placeholder` | no |
| T1.10 leaf `x`/`y` | core `LeafProps` + pose binding | one field pair, shared with the group path | two fields |
| T1.11 `fullscreen`/`visible` | core `app/config.rs` | two builder methods over fields that exist | no |
| T1.12 `use_clipboard` | core hook over the router | the router owns the clipboard already | no |
| T1.13 `use_window_size` | core runtime | the engine writes a `Viewport` signal on resize; one hook reads it | one signal |
| T1.14 `use_reduced_motion` | `riode-input` | it already tracks it; expose the flag | no |
| T1.15 tokens recipe | docs | `Context`/`Provider` exist | no |
| T1.16 lints | `cargo lint` rules + macro diagnostics | the AST is available in the macro for the `absolute` case | no |
| T1.17 `clip_x`/`clip_y` | core style + pipeline + **engine scissor** | the clip command carries a mask instead of a rect | one field, one command |
| T1.18 `text-shadow` | engine glyph path + primitives stage | glyphs are rasterized in the engine, so the shadow follows the glyph pipeline | no |

#### Tier 2 — all of it

| Item | Lands in | Mechanism | Core? |
| :--- | :--- | :--- | :--- |
| T2.1 `justify`/`items` | schema + elements aliases | two rows, four methods, mapping onto existing fields | no |
| T2.2 `gap_main`/`gap_cross` | schema + elements aliases | same | no |
| T2.3 `overlay` | schema + elements alias | same | no |
| T2.4 `fill_min` | schema + elements alias | same | no |

Every alias is a mapping in a setter. Renaming the *teaching* never touches the solver.

#### Tier 3 — where core does grow, and by how little

| Item | Lands in | Mechanism | Core? |
| :--- | :--- | :--- | :--- |
| T3.1 `@hovered`/`@pressed`/`@focused` | core router + a per-box `Axes` handle + **one `impl HasAxes` per element** | the router already tracks hover and press; it writes the handle the existing `if @` path polls. No central table. Full design in **§11** | one handle type |
| T3.2 `fixed` + `layer` | core layout + `pipeline/compile` | a new containing block (the window) and a paint layer — the only item that asks the solver for a concept it does not have | `Position` variant |
| T3.3 `vw`/`vh` | core `foundation/sizing` + macros grammar | a `Size::Viewport(f32)` next to `Percent`, resolved against T1.13's signal | one variant |
| T3.4 `disabled` | elements first | **prefer the seam**: `hit_test="passthrough"` exists, `opacity` exists, `expose("disabled", …)` exists — a component-level convention is enough until proven otherwise | none |

T3.4 is the one to watch: the tempting implementation is a core state, and the cheap one
is a setter that reuses three mechanisms core already has.

#### Tier 4 — new crates, not new core

| Item | Lands in | Mechanism | Core? |
| :--- | :--- | :--- | :--- |
| T4.1 inline `<svg>` | `elements/macros` + `elements/svg` | `raw_text_elements` + `bake_svg_source`; the result is an `ImageSource`, which core already carries | no |
| T4.2 `Input`/`TextArea` | **a new `riode-widgets` crate** | composes the editable `<text>` leaf; see §10.5 | no |
| T4.3 grid | decision, see §10.4 | container in the solver, or `AutoGrid` fixed by T1.13 | maybe a layout mode |
| T4.4 accessibility | **a new `riode-a11y` crate** + a core `role`/`label` field | the tree is the data, the bridge is the platform | two fields |
| T4.5 scroll snap | `elements/scroll` | the clamp owns the geometry; snapping is arithmetic in the clamp | no |
| T4.6 async media | `elements/image/loader` | it already exists as a seam with a placeholder path | no |
| T4.7 inspector | **`riode-devtools`** | `AppExtension::render_overlay` + `NodeQuery` | no |

#### Tier 5

| Item | Lands in | Mechanism | Core? |
| :--- | :--- | :--- | :--- |
| T5.1 `material`/`shadow`/`border`/`effect` | schema + primitives `props.rs` + elements setters | the slots in `LayerPaint` are already phase-named; only the *attribute* names change, so aliases are pure surface | no |
| T5.2 string grammars | `elements/macros` (`parse_prop!`) + schema + each stage's parser | three touch points per prop, all outside core | no |
| T5.3 rich text | elements/text + maybe core `Primitive` | if a run list is needed, the `Primitive` trait grows a "runs" concept — the one place this plan could leak into core's trait surface | maybe |

### 10.4 The core surface ledger

Total new core vocabulary the whole plan asks for, if every item lands:

| Where | Addition |
| :--- | :--- |
| `NodeStyle` | `grow`, `min_w`/`max_w`/`min_h`/`max_h`, `clip` split per axis |
| `foundation::spacing` | a "specified" mask on `Padding`/`Margin` |
| `foundation::sizing` | `Size::Viewport(f32)` |
| `LeafProps` | `x`/`y` honoured (fields already exist) |
| `dsl/axes` | an `Axes` handle (`Rc<Cell<AxisMask>>` + a dev-only pinned cell) and `HasAxes` (§11) |
| `tree/node` | `role`, `label` |
| `scene::command` | `DrawImage { tint }`, clip-with-mask |
| `dsl` | `Position::Fixed` |
| `runtime` | a `Viewport` signal |

That is **nine additions, no new trait, and no new dependency direction** — and the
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

### 10.7 Three decisions this analysis forces

- **Grid**: a solver mode (core grows, `cols=` is one prop) or a component fixed by the
  window-size signal (no core growth, one component that lies less). Recommend the
  component until someone profiles it; `display: grid` in the solver is a second layout
  algorithm, which §2 calls deliberate to avoid.
- **`@hovered`**: core-owned state (a handle per box, automatic everywhere) or an elements
  convention (a component, not a box). Recommending core ownership is the one vocabulary
  concession in this document; §11 shows the declarer stays in the element, so the cost is
  a bitfield and a `Cell`, not a model.
- **Rich text**: if it lands, does `Primitive` grow a run list, or does the text leaf
  become an element with children? The second keeps core's trait surface unchanged and
  belongs to T5.3; the first is a core change that should be resisted.

---

## 11. State axes — one slot, two declarers

T3.1 changes *who owns a value*, which is why it needs its own section: a state axis is
not a prop and must never be implemented as one. The first draft of this section got that
wrong in two ways, and both are instructive.

### 11.1 What the first cut got wrong

| It proposed | Why it was wrong | What the codebase already does instead |
| :--- | :--- | :--- |
| a reserved axis table in `riode-property-schema`, keyed by tag | a second copy of "what this element accepts", maintained by hand, far from the element | `view!` resolves a tag by **plain name lookup at the call site** (`tag::build()`), so `tag::AXES` costs nothing new and there is no registry to keep in sync |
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
        <g p={16} rounded={12} on:click={on_click}
           // the component's own enum prop — a *property* in the panel
           fill={match variant { Variant::Quiet => 0x18181B, Variant::Loud => 0x6366F1 }}
           // engine state — a *variant switch* in the panel; replaces `fill` while active
           if @hovered { fill={0x1F1F23} }>
            <text s={14}>"Card"</text>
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
`G §n` is a section of `html-gap.md`. Status: **✓** answered, **~**
answered thinly (now covered in `dsl §14`), **✗** gap, with the plan item that closes it.

### 12.1 Layout and sizing

| Question | Home | Plan |
| :--- | :--- | :--- |
| centred column, max 600 | dsl §4, G §1 | T1.3 |
| what is `fold` | dsl §3.2 | T2.4 |
| how `fill` children divide | dsl §3.2 | ✓ |
| shrink / flex-basis | dsl §3.3 | T1.1 |
| grid | dsl §4 AutoGrid | T4.3 |
| sticky | dsl §4, §8 | T6 |
| percentage with a `fit` parent | dsl §3.5 | ✓ |
| `stretch` vs own size | dsl §3.4 | ✓ |
| safe areas / resize / DPI | dsl §14, §1 | T1.13 |
| real flexbox, or custom | dsl §3 opener | ✓ |
| `fill` inside a `fit` parent | dsl §3.2 | ✓ |
| `gap_x` in a `col` | dsl §3.1 | T2.2 |
| `aspect_ratio` conflicts | dsl §3.6 | T1.17, plus a doc note |
| margin model, negative, centre shift | dsl §3.7, §3.8 | ✓ |
| `between` with one child | dsl §3.1 | ✓ |
| `absent` vs `visible` vs `<if>` state | dsl §3.9 | T1.9 |
| `display: contents`, container queries, `vw`/`vh` | dsl §4 | T1.13, T3.3, T6 |

### 12.2 Styling and painting

| Question | Home | Plan |
| :--- | :--- | :--- |
| gradients, shadows, paint types | dsl §5, §5.2 | T0.3 |
| hover / active / focus / disabled | dsl §7 | T3.1 / T3.4 |
| where imports come from, built-in vs not | dsl §14 | ✓ |
| theming / tokens | dsl §14, G §7 | T1.15 |
| text reuse without inheritance | dsl §14 | ✓ |
| custom fonts and fallbacks | dsl §9 | ✓ |
| transitions, springs, animating props | dsl §11 | ✓ |
| `fill` vs `surface` | dsl §5.1 | ✓ |
| `underlay` vs `after_children` | dsl §5.2 | ✓ |
| `stroke` vs `after_children` vs outer border | dsl §5.2 | T1.8 |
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
| scroll + wheel, `use_scroll`, into view, snap | dsl §8, §14 | T4.5 |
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
`riode-property-schema` and from the prelude, and grep `.agents/dsl.md` for each.
A name that appears in neither is either an omission or an accident — both worth
knowing about.

Everything above is now answerable from the two documents. The remainder is work,
not writing.

---

## 13. What not to do

- **Do not add inheritance or a cascade.** It is the thing the model is designed
  without; components are the answer.
- **Do not rename `align_h`/`align_v` outright.** Alias, then stop teaching them.
- **Do not make clipping implicit** to match `overflow: hidden` expectations —
  silent offscreen buffers are how HTML got its reputation.
- **Do not add block layout** to please muscle memory; `col` is one word.
- **Do not expose `min`/`max` as `auto` magic.** Explicit numbers only.
- **Do not put paint props back behind imports** into the elements crate to make
  imports uniform; "layout built in, paint imported" is a workable rule.
- **Do not let composite effects become the default styling path** — every one is
  an offscreen layer, and lists are where that shows.

---

## 14. Appendix — where each change lands

Enough detail that the three cheapest items can be picked up without re-deriving the
plan. Item ids match the tiers above. File paths are current as of this writing; line budgets mean several of these
need a new file rather than a bigger one (`cargo lint` enforces 250 code lines).

| Change | Landing zone | Mechanism | Acceptance |
| :--- | :--- | :--- | :--- |
| **T1.1** `shrink={0}` | `NodeStyle` already has `shrink` (default 1.0) and `layout/engine.rs` already pushes `n.style.shrink` into `MainAxisItems` | only the prop + schema row + shorthand are missing | a row with `shrink={0}` keeps its size while its sibling gives way |
| **T1.3** `min_w`/`max_w`/`min_h`/`max_h` | `tree/style.rs` (four fields), `layout/measure.rs::resolve_desired_dimension`, `layout/engine.rs::resolve_axis` | clamp after desired size, before shrink; min wins over max | centred column clamped at 600 stays 600 at 1200 wide and shrinks below |
| **T1.2** `grow={n}` | `layout/allocate_main.rs` (equal split today) + `NodeStyle.grow` | replace `per_fill = remaining / fill_count` with a weighted split, `fill` = weight 1 | `grow={1}` + `grow={2}` yields 1:2 |
| **T3.1** `@hovered` / `@pressed` / `@focused` | `input/router.rs` hover tracking, `tree/state.rs` per-node flags, `dsl/group` conditional plumbing | engine writes the flag, the existing `if @…` machinery reads it — no new evaluation path | `if @hovered { fill=… }` repaints on enter and reverts on leave, no handler written |
| ~~`cursor="pointer"`~~ (done) | done in the working tree: `NodeStyle.cursor`, `resolve_cursor` in `input/router.rs`, literal enum in `group/syntax/flow.rs` | — | `cursor="pointer"` beats the I-beam rule only when declared on the node |
| **T1.7** leaf `shape`/`clip` | `LeafProps`, `dsl/leaf_def.rs::apply_leaf_style`, `scene/context.rs` | the group path already clips to an SDF; a leaf needs a rounded clip command in the scene IR, or an image stage that takes the shape | a rounded image shows no corner pixels and clips its hit area the same way |
| **T0.3** real gradients | `primitives/fill/mod.rs` (`linear_gradient` collapsed to one stop), fill WGSL, vertex gradient slot | stops + angle in the stage's uniforms | a two-stop gradient shows a ramp, and the existing single-colour path is unchanged |
| **T1.4/T1.5** `ls` / `italic` / `variations` | `text/setters.rs`, `text/syntax.rs`, `TextConfig` (fields already exist) | two setters + two literal parsers | tracking and italic render, defaults unchanged |

The first three are the same change viewed from three sides: **`shrink`** is a prop over
an engine field that already works, **`min/max`** is a clamp in one function, **`grow`**
is arithmetic in one function. Together they remove the "I cannot lay out a page"
blocker and touch no shader. `@hovered` is the highest ergonomic return but needs engine
state; leaf shape/clip is the one that needs scene-IR work.

Three engine surprises found while auditing, now T0.1–T0.3 and listed in `html-gap.md`
§9, worth fixing before the gap list grows: `Color::from(u32)` silently drops alpha,
`Shadow::from("…px…")` silently parses to zero, and `Fill::linear_gradient`
silently paints one stop. All three fail *quietly*, which is the worst failure
mode a UI DSL can have.
