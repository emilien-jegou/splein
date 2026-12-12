# Riode UI Framework: Declarative DSL Specification (`dsl.md`)

This is the definitive reference for the Riode declarative UI language (RSX and builder API). Riode is an analytic Signed Distance Field (SDF) framework targeting WebGPU (`wgpu`). It does not wrap HTML/DOM.

---

## 1. Module Imports & Crate Structure

In Riode, visual primitives (`Fill`, `Shape`, `Glass`, `Blur`, `Shadow`, `Blend`) are imported from **`riode_primitives`**. Foundation types and layout spacing (`Color`, `Padding`, `Margin`, `BlendMode`, `Effect`, `Anchor`, `Size`) are imported from **`riode::prelude::*`**.

```rust
use riode::dsl::IntoElement;
use riode::prelude::*;
use riode_primitives::{Fill, Shape, Glass, Blur, Shadow, Effect, Blend};
```

---

## 2. Returning & Storing Elements in Variables

The `view!` macro translates RSX into nested builder method chains (`GroupDef`, `TextDef`, component builders, etc.).

### Storing Fragments
Every `view!` block evaluates to an **`Element`** enum variant (`Element::Group`, `Element::Text`, etc.), which implements **`IntoElement`**.
```rust
let custom_header = view! {
    <Group padding={Padding::all(8.0)}>
        <g>"Header Title"</g>
    </Group>
};

view! {
    <Group direction="vertical">
        {custom_header}
        <g>"Body Content"</g>
    </Group>
}
```

---

## 3. Reactive Prop System & Binding Rules

All properties in Riode accept literals, static values, reactive signals (`Signal<T>`), derived computations (`Computed<T>`), or closures.

### Prop Value Matrix
| Syntax in `view!` | Resolved Type | Observer Trigger |
| :--- | :--- | :--- |
| `width={100.0}` | `Prop::Static(Size::Fixed(100.0))` | None |
| `width="fill"` | `Prop::Static(Size::fill())` | None |
| `surface={Fill::solid(0xFFFFFF)}` | `Prop::Static(Material)` | None |
| `surface={my_signal}` | `Prop::Dynamic(Rc<dyn Fn() -> T>)` | Subscribes **Paint Observer** |
| `width={my_width_signal}` | `Prop::Dynamic(Rc<dyn Fn() -> T>)` | Subscribes **Layout Observer** |

*Optimization*: Layout observers invalidate measurement/geometry. Paint observers invalidate shaders/colors/uniforms. Changing a button's color or material never triggers layout recalculation.

---

## 4. Components & Control Flow

### Components (`#[component]`)
Components are ordinary Rust functions annotated with `#[component]`. They generate a builder struct (`{Name}Props`) used by RSX:
```rust
#[component(name = "my_app::Card")]
pub fn Card(title: String, children: Vec<Element>) -> impl IntoElement {
    view! {
<Group shape={Shape::rounded(12.0)} surface={Fill::solid(0x313244)}>
            <g>{title}</g>
            {children}
        </Group>
    }
}
```

### Control Flow (`if`, `match`, `for`)

Control flow splices directly into parent layouts with zero carrier wrapper nodes. The bare forms are
Rust's grammar, and each one lowers to the *same* node its tag form builds — one runtime
representation, no second system.

#### Branching (`if` / `else if` / `else`)

```rust
view! {
    <col>
        if is_active.get() {
            <text>"Active"</text>
        } else if pending.get() {
            <text>"Waiting"</text>
        } else {
            <text>"Inactive"</text>
        }
    </col>
}
```

The condition is Rust's: `if let Some(x) = row.get() { … }` and `if { let n = count(); n > 0 } { … }`
both work, and an unbraced struct literal does not — its braces would be the body's. The tag form
`<if COND> … <else> … </else> </if>` still works, and it is the only spelling that takes
`presence=` (`presence="wait" | "pop"`) on the header.

#### Pattern matching (`match`)

```rust
view! {
    <col>
        match auth_state.get() {
            AuthState::LoggedOut => { <text>"Please sign in"</text> }
            AuthState::LoggedIn(id) => { <text>{format!("User #{id}")}</text> }
        }
    </col>
}
```

Arms are Rust's, so bindings, `|` alternatives, guards (`PAT if cond => { … }`) and exhaustiveness are
checked by the compiler. The tag form `<match SCRUT> <case PAT> … </case> </match>` still works.

#### Keyed collections (`for`)

```rust
view! {
    <col>
        for item in items.get() key={|item: &Item| item.id} {
            <text>{item.title.clone()}</text>
        }
    </col>
}
```

This is a keyed, reactive list, **not** a Rust iterator loop: `key=` is each item's identity, and
reconciliation matches rows by it, so a reorder moves rows instead of rebuilding them and component
hook state survives. Key forms: `key={|item: &T| expr}`, `key={.id}` (a field chain on the item),
`key={fn_path}`, and `key=_` for index identity on a list whose order never changes. The closure form
needs its parameter type written, because it sits inside the closure the expansion generates.

The tag form `<for item in items key={…}> … </for>` still works.

*Rule*: always provide a stable, position-independent `key` so reconciliation diffing preserves component hook state across list reorders.

---

## 5. Container Visual Model: Paint Phases

Every layout container (`<Group>`) exposes paint by when it runs in the layer cycle. Draw phases accept a single item or a collection list (`[...]`).

```rust
<Group
    shape={Shape::squircle(24.0)}
    underlay=[
        // Drawn before the surface; a shadow renderer can use this phase.
    ]
    surface=[
        Glass::frosted(12.0),
        Fill::solid(0xFF8800).blend(BlendMode::ColorDodge),
    ]
    after-children=[
        GoldBorderOverlay,
    ]
    composite={[
        Effect::wave(10.0, 5.0),
        BlendMode::Screen,
    ]}
>
    <g>"Content"</g>
</Group>
```

### Execution Pipeline & Differences

| Prop | Execution Phase | Reads | Purpose & Operational Details |
| :--- | :--- | :--- | :--- |
| **`shape`** | Setup | Geometry / SDF | Defines mathematical boundaries as analytic Signed Distance Fields (SDF) with unit gradient ($|\nabla d| = 1$). Writes scalar distance to `FragmentPayload.dist` (`dist < 0` inside, `dist > 0` outside). Anti-aliasing is subpixel algebraic filtering (`clamp(0.5 - dist, 0.0, 1.0)`). Allocates 0 MSAA buffers. <br>• `Shape::rect()`<br>• `Shape::rounded(16.0)`<br>• `Shape::squircle(24.0)` |
| **`underlay`** | Before Surface | Node shape | Draws before the node's own surface and children. Intended for content behind the node; outward shadows additionally need expanded bounds and a dedicated renderer. |
| **`surface`** | Before Children | Backdrop + Shape | Renders what the container is *made of*. Evaluates `payload.dist` and accumulates **premultiplied linear RGBA** color into `payload.color`. Can sample underlying backdrop for glass/refraction. |
| **`after_children`** | After Children | Children + Shape | Renders after children have drawn and is clipped to the node's shape. Useful for inner borders or sheens. |
| **`composite`** | Layer Composite | Flattened Subtree / Backdrop | Runs post-processing and layer blend work as the isolated layer is composited back into its parent. |

---

## 6. Shader-Level Blending (`BlendMode`)

Blending is computed in WGSL shaders, enabling non-linear modes (Overlay, SoftLight, ColorDodge, ColorBurn, HardLight, etc.) without fixed-function GPU blend state permutations.

### Supported Modes
`Normal`, `Multiply`, `Screen`, `Overlay`, `Darken`, `Lighten`, `ColorDodge`, `ColorBurn`, `HardLight`, `SoftLight`, `Difference`, `Exclusion`, `Hue`, `Saturation`, `Color`, `Luminosity`, `Additive`.

### Usage Contexts
1. **Surface Blending**: Attach `.blend(BlendMode::...)` to a surface or after-children stage. Blends against the accumulated result of earlier stages in the stack (`payload.color`), falling back to backdrop if empty.
   ```rust
   Fill::solid(0xFF8800).blend(BlendMode::ColorDodge)
   ```
2. **Subtree / Composite Blending**: Pass a `BlendMode` directly into `composite[...]` to set how a flattened subtree mixes into its parent backdrop. Evaluated in authored order.
   ```rust
    <Group composite={BlendMode::Multiply}> ... </Group>
    <Group composite={[Effect::wave(10.0, 5.0), BlendMode::Screen]}> ... </Group>
   ```
3. **Leaf Element Blending**: Text, Images, and SVGs accept a `blend` property.
   ```rust
   <g blend={BlendMode::Additive}>"120 FPS"</g>
   <Svg graphic={icon} blend={BlendMode::Overlay} />
   ```

---

## 7. Leaf Elements & Event Handlers

- **`<g>`** with a string child: a typography run with wrapping, selection, and decoration,
  styled by the tag's `text:` attributes (see §7.5).
- **`<Image>`**: Raster bitmap asset.
- **`<Svg>`**: Scalable vector graphic. Supports `.blend(BlendMode::...)`.

### Event Handlers (`on:`)
```rust
<Group
    on:click={|info| println!("Clicked at {:?}", info.point)}
    on:pointer-down={|e| press.set(true)}
    on:drag-start={|info| ...}
    on:wheel={|info| ...}
>
    <g>"Interactive"</g>
</Group>
```
*Method reference sugar*: `on:click={state.increment}` expands to `move |_| (state).increment()`.

---


Here is the rewritten and expanded **Section 8** for `dsl.md`. It explicitly covers custom **`Material`** stage authoring alongside `Overlay` and `EffectStage`, and details exactly how `Geo` is used to pack runtime measurements into GPU uniform buffers.

---

## 7.5. Containers Own Their Text

A container's text is **content**, not a child element you have to wrap, and not a style it
passes down. Every raw run a container holds becomes an anonymous text leaf laid out beside
its other children, carrying *that container's* `text:` typography:

```rust
<row gap=8 text:fs=14 text:color="#ffffff" text:fw=700 on:click={count.increment}>
    "+1"                               // this row's run, at this row's type
    "again"                            // same type: one `text:` set, every run it owns
    <g text:fs=11 text:color="#888888">"a nested box styles its own"</g>
    {icon}                             // element children keep their own order
</row>
```

Three rules, all of them checkable:

1. **`text:` namespaces the typography.** `text:fs`, `text:fw`, `text:color`, `text:lh`,
   `text:ls`, `text:align`, `text:wrap`, `text:overflow`, `text:decoration`,
   `text:font_family`, `text:variations`, `text:features`, `text:italic`, `text:selectable`,
   `text:editable`, `text:single_line`, `text:max_chars`, `text:max_lines`,
   `text:selection_fill`, `text:caret_fill`, `text:caret_theme`, `text:split`, `text:mask`,
   `text:inline`, `text:blend`, `text:text_shadow`, `text:on_input`. Each one lowers to the
   text element's own parser and setter, so `<g text:color="#fff">` and `<text color="#fff">`
   cannot drift. A bare `color=`, `s=`, or `weight=` on a container is a compile error that
   names the namespaced spelling.
2. **Nothing is inherited.** `<g text:fs=9><g>"Hello"</g></g>` leaves `"Hello"` at the default
   size: the outer container has no run of its own, and the inner one resolves its own
   typography from its own defaults.
3. **Runs keep source order.** Text children and element children interleave in the order they
   are written, so `"Hello" <g>"Why"</g> "World"` lays out as three siblings.
4. **A `{…}` child is decided by its type.** A `String`, `&'static str`, `Prop<String>`,
   `Signal<String>`, `Computed<String>` or a number becomes one of *that container's* runs —
   the same run the literal beside it would produce — and an element tree or `Vec<Element>` is
   spliced in unchanged. `{message}` and `"message"` therefore cannot diverge, and the
   container supplies the typography because only it knows what it declared. A run inside
   an `<if>`/`<for>` body is written in the control node, not directly in the container, so
   it starts from the text element's defaults — the same rule as a nested box.

### `<col>` and `<row>`: the flow tags

`<col>` and `<row>` are `<g>` with a declared main axis — same element, same props, same
`text:` payload. State the flow instead of inheriting it:

```rust
<col gap=12>                       // vertical main axis
    <row gap=6 items="center">     // horizontal
        <img src={icon} w=16 h=16 />
        <g text:fs=14>"Label"</g>
    </row>
</col>
```

The split is enforced, not conventional. A `<g>` is a content box: it lays its children out
(they sit in a row, adjacent, with no spacing vocabulary of its own) but `gap`, `gap_x`,
`gap_y`, `justify`, `items`, `place`, `cols`, `rows`, `content` and `wrap` are refused on it with
a compile error naming `<col>`/`<row>`. The static axis flags `col=`/`row=` are refused the
same way. What stays on every container: sizing (`w`/`h`/`min_w`/`min_h`/`shrink`/`aspect_ratio`),
spacing (`p`/`m` and their sides), placement (`absolute`/`position`/`anchor`/`x`/`y`/`z`/
`transform`), paint (`fill`/`shape`/`rounded`/`stroke`/`outline`/`shadow`/`mask`/`opacity`/
`blend`/`filter`), `clip`, `scroll`, events, a11y, transitions — and the `text:` payload.

`self-align` is the one alignment word that escapes that list, and the distinction is the whole point:
it describes the box itself rather than its children, so `<g self-align="end">` moves one item inside
the band its container gave it, overriding the container's `items=`. Sizing still wins — a `h="fill"`
box has nothing left to align against.

The one exception is the axis *chosen at runtime*: `if @dense == "dense" { col }` is still
accepted on a `<g>`, because the condition names the axis. A bare `col` on a `<g>` remains an
error.

### `<scroll>`: the viewport tag

A scroll viewport is a *mode*, not a tune: it clips, keeps a preload band either side, applies
the scroll damage rule, owns an offset and a rubber band. So it is a tag, and the axis is the
first thing it says:

```rust
<scroll axis="vertical" w="fill" h={400} gap={8}>
    <for i in 0..40><text fs={13}>{…}</text></for>
</scroll>
```

`axis=` is **required** (`"vertical"`, `"horizontal"`, `"both"`, `"none"`) and it is the content's
main axis too: `axis="vertical"` is a column that scrolls. One word, four facts — the clip, the
scrollable flag, the rubber band, the flow — which is why it cannot live on a content box.

The four words are the four corners of one grid: `both` pans two ways (and flows as a page,
vertically), `none` clips without scrolling (`overflow: hidden`). A two-axis viewport is two
`ScrollAxisChannel`s — the physics was already per-axis — so a wheel uses both deltas, a drag
pans both offsets at once, and ↑/↓ vs ←/→ each name their own channel. A channel with nothing
to give bubbles its event instead of consuming it.

The viewport vocabulary is refused elsewhere: `axis`, `overscroll` and `scrollable` are compile
errors on `<g>`/`<col>`/`<row>`, and `scroll=` is gone (`use axis= on <scroll>`). That retires
T0.9's trap in the only way that works — `<g scrollable>` was a box that looked like it scrolled
and did not, and a *static* `scroll=` never finalized anything at all.

`scroll_offset_x`/`scroll_offset_y` stay general: they are a paint translation (`-x`, `-y`) that
the viewport's content wrapper uses, and `transform` is the general form.

A viewport also **publishes where it is looking**, so windowed content can be an ordinary child
instead of a sibling holding the viewport's handle:

```rust
// Inside a viewport, any descendant:
let area = scroll_area().evaluate();          // ScrollArea: visible, viewport, offset, max, reveal, scroll_to
let window = ScrollWindow::rows(area, ScrollTrack::uniform(36.0)).span(0..len);
view! { <g w="fill" h={window.height()} /> }
    .child_segments(vec![window.segment(|row, _| view! { <Row index={row} /> })])
```

Rules that keep it sound: `ScrollTrack` is one axis of geometry (a default size plus sparse
overrides — never a dense `Vec`); the box a `ScrollWindow` sizes **is** the scroll extent, because the
viewport measures the content and derives `max` from it; and `window.segment(…)` is the only way to
turn a window into children — reading the window in a component body makes the cells a rebuild
dependency, a frame late (the II.18.24 defect). Fully worked in
`examples/scroll_demo/windowed.rs`.

### `<portal>`: content that lands elsewhere

`<portal on={handle}>` routes its children into the element bound to the same `PortalRef` with
`ref={…}`. The portal is the *authoring* site for reactivity and the anchor is the *tree* site for
layout, paint, hits and inherited style — that split is the whole feature.

```rust
let layer = use_portal();
view! {
    <col w="fill" h="fill">
        // …a card declaring <portal on={layer.clone()}>…</portal>…
        <g absolute x={0.0} y={0.0} ref={layer} />   // childless: the anchor
    </col>
}
```

Rules, all enforced at runtime with a log rather than a silent miss: an anchor declares **no**
children (the portal owns that child list); **one** `<portal>` per anchor, and an anchor inside its
own content is refused; a `<portal>` unmounted by `<if>`/`<for>` **takes its content with it** on the
next drain, through the anchor's child diff, so `exit=` on the portaled box runs (declare it there — the
marker has none); a `<portal>` claims **no layout slot** (absolute, zero-size), so it never adds a gap.
`handle.mount(view! { … })` takes anything `IntoElement` and composes with a declared portal on the same
handle, buffering until the first bind. Carry the
handle with `Context<PortalRef>` over a `Signal<PortalRef>`; a reader whose prop is the anchor
declares `Prop<PortalRef>` and calls `.evaluate()` — a `Ctx<T>` converts into `Prop<T>`, never into
`T`. Worked in `examples/portal_demo/`.

### The text element

`<text>` is still the element for what a container's runs cannot express: the styled paragraph
grammar (`append`/`<span fw=600>`), a run that must be an element in its own right (a `ref=`,
`selectable`, `editable`, `split`), and a run whose typography differs from every other run in
its container. A dynamic body is *not* a reason to reach for it — `{message}` is a run like any
other. Its typography props are the bare names — `fs` (size), `fw` (weight), `color`, `lh`, `ls`,
`align`, `wrap`, `overflow`, `decoration`, `font_family`, `variations`, `features`,
`italic`, `selectable`, `editable`, `max_lines`, `text_shadow`, `blend`.

---

### Typed events

Anything that is not a built-in event rides the typed channel, and the type is the channel:

```rust
let board = use_ref();
let done = board.subscribe::<TaskDone>();   // EventStream<TaskDone>: count(), latest(), epoch(), on(f)
board.on::<TaskDone>(|e| Propagation::Stop); // intercept: Stop claims it and skips the handler
child_ref.emit(TaskDone { id: 1 });          // queued, delivered up the parent chain by the frame
```

`subscribe` observes (always bubbles), `on` intercepts, `emit` sends upward from that element —
reaching the element and its ancestors, never a sibling. `KeyEvent` is a typed event like any other,
and the typed walk runs before the handler chain, so an ancestor can claim a key first.

## 8. Custom Stage Authoring

Developers can define custom shaders without touching core engine internals. Riode supports three stage interfaces: **Material Stages**, **Overlay Stages**, and **Effect Stages**.

### General Rules
- WGSL snippets can declare private helper functions, structs, and constants (automatically scoped/prefixed by the compiler to prevent namespace collisions).
- Uniform buffers must be **16-byte aligned** (`vec4<f32>` chunks).
- Use **`Geo`** inside `write_uniforms` to compute geometry-dependent parameters (like dynamic stroke widths, border radii proportional to element size, or retina pixel scaling via `geo.dpr`).

---

### A. Custom Material Stage (`Stage`)
Renders before children, reading backdrop and shape distance (`payload.dist`).
```rust
use riode::foundation::{Color, Geo, Stage};

#[derive(Clone, Copy, Debug)]
pub struct DynamicBorderStage {
    pub color: Color,
}

pub const BORDER_WGSL: &str = r#"
fn stage_apply(payload: ptr<function, FragmentPayload>, uniforms: vec4<f32>) {
    let thickness = uniforms.x;
    let dist_stroke = abs((*payload).dist) - (thickness * 0.5);
    let cov = clamp(0.5 - dist_stroke, 0.0, 1.0) * clamp(0.5 - (*payload).dist, 0.0, 1.0);
    
    let col = vec4<f32>(uniforms.y, uniforms.z, uniforms.w, uniforms.x); // color payload
    let src = col * cov;
    (*payload).color = src + (*payload).color * (1.0 - src.a);
}
"#;

impl Stage for DynamicBorderStage {
    fn wgsl_source(&self) -> &'static str { BORDER_WGSL }
    fn uniform_size(&self) -> usize { 16 } // 16-byte aligned vec4<f32>
    
    fn write_uniforms(&self, geo: &Geo, buffer: &mut [u8]) {
        // Compute thickness proportional to box dimensions using Geo
        let thickness = geo.width.min(geo.height) * 0.05;
        buffer[0..4].copy_from_slice(&thickness.to_ne_bytes());
        buffer[4..8].copy_from_slice(&self.color.r.to_ne_bytes());
        buffer[8..12].copy_from_slice(&self.color.g.to_ne_bytes());
        buffer[12..16].copy_from_slice(&self.color.b.to_ne_bytes());
    }
}
```

---

### B. Custom Overlay Stage (`Stage`)
Renders after children have drawn, strictly clipped to the container's `shape`. Shares the exact `Stage` trait as material stages.
```rust
#[derive(Clone, Copy, Debug)]
pub struct GoldBorderOverlay;

impl Stage for GoldBorderOverlay {
    fn wgsl_source(&self) -> &'static str {
        r#"
        fn stage_apply(payload: ptr<function, FragmentPayload>) {
            // Guard exterior pixels (using > 0.5 to preserve the 1px subpixel AA band)
            if ((*payload).dist > 0.5) { return; }
            let border_dist = abs((*payload).dist) - 2.0;
            let cov = clamp(0.5 - border_dist, 0.0, 1.0) * clamp(0.5 - (*payload).dist, 0.0, 1.0);
            let src = vec4<f32>(1.0, 0.84, 0.0, 1.0) * cov;
            (*payload).color = src + (*payload).color * (1.0 - src.a);
        }
        "#
    }
    fn uniform_size(&self) -> usize { 0 }
    fn write_uniforms(&self, _geo: &Geo, _buffer: &mut [u8]) {}
}
```

---

### C. Custom Effect Stage (`EffectStage`)
Post-processes the flattened subtree layer when composited to the parent.
```rust
#[derive(Clone, Copy, Debug)]
pub struct InvertEffect;

impl EffectStage for InvertEffect {
    fn wgsl_source(&self) -> &'static str {
        r#"
        fn effect_apply_color(src_col: vec4<f32>, px: vec2<f32>, geo: ElementGeo) -> vec4<f32> {
            if (src_col.a <= 0.0) { return src_col; }
            let rgb = src_col.rgb / src_col.a;
            return vec4<f32>((vec3<f32>(1.0) - rgb) * src_col.a, src_col.a);
        }
        "#
    }
    fn uniform_size(&self) -> usize { 0 }
    fn write_uniforms(&self, _geo: &Geo, _buffer: &mut [u8]) {}
}

---

## 9. Advanced Reactive State & Memory Hooks

To manage component lifecycles, local variables, and animation without rebuilding components on every frame, Riode provides a fine-grained reactive runtime.

### Signals (`Signal<T>`)
Mutable reactive cells. Reading a signal (`sig.get()`) registers the current observer; writing to it (`sig.set(val)`) marks downstream computations and observers dirty and schedules a frame tick.
```rust
let count = use_signal(|| 0);
// Read: count.get()
// Write: count.set(count.get() + 1);
```

### Computed Values (`Computed<T>`)
Derived reactive values. Lazily evaluated, memoized, and auto-invalidating when dependency signals fire.
```rust
let double = use_computed(move || count.get() * 2);
```

### Component Local Hooks (`use_ref`, `use_signal`)
Component bodies run **exactly once per mount**—never on every animation frame. Reactive bindings push live values directly to the GPU or layout engine every tick.
- **`use_signal(|| initial)`**: Allocates state scoped to the component instance.
- **`use_ref()`**: Binds an `ElementRef` handle to a node so you can poll its physical window rect (`ref.rect()`, `ref.center()`, `ref.size()`) in a non-reactive pull manner without triggering layout invalidation loops.

---

## 10. Motion & Physics Gestures

Riode includes built-in spring physics and gesture handlers that decouple event mechanics from view layouts.

### FLIP Animation (`use_flip`)
Animates elements between layout position changes smoothly using spring physics.
```rust
let target_ref = use_ref();
let (transform_sig, flip_handle) = use_flip(
    target_ref.clone(),
    trigger_signal,
    Spring::stiff(),
);

view! {
    <Group
        transform={transform_sig}
        bind-ref={target_ref}
    >
        <g>"Movable Row"</g>
    </Group>
}
```

### Drag Gestures (`Drag` / `use_gesture`)
Encapsulates press, hold, track, and release lifecycle into a single verb.
```rust
let drag_pos = use_gesture();
view! {
    <Group
        x={drag_pos.map(|p| p.map_or(0.0, |pt| pt.x))}
        y={drag_pos.map(|p| p.map_or(0.0, |pt| pt.y))}
        on:drag={Drag::start(drag_pos)
            .grab(|e| println!("Grabbed"))
            .step(|info| println!("Dragging delta: {:?}", info.delta))
            .end(|info| println!("Released with velocity: {:?}", info.velocity))}
    >
        <g>"Drag Me"</g>
    </Group>
}
```

---

## 11. Context Provision and Consumption

Contexts allow dependency injection down the view tree without prop-drilling.

### Providing Context (`Provider`)
```rust
let theme_signal = use_signal(|| Theme::Dark);

view! {
    <Provider grant={ThemeKey.provide(theme_signal)}>
        <ThemedCard />
    </Provider>
}
```

### Consuming Context
Inside any descendant component or builder:
```rust
let current_theme = ThemeKey.expect(); // reads nearest ancestor grant
```

---

## N. Extension contract: adding a leaf element with zero engine changes

Every leaf is a build-time component. `text`, `img` and `svg` are the components shipped in
**`riode-primitives`** — the crate of built-in tags, which depends on `riode-core` one-way — with no privileges
the engine or macro can see. A third party adds a new tag (say `video`) by doing exactly what
the built-ins do:

1. **Implement `Primitive`** (from `riode::tree`, re-exported by the prelude). Only three
   methods are usually needed; everything else defaults to a no-op mapped onto an engine
   phase: `measure(&self, style, state, ctx: &MeasureCtx) -> IntrinsicSize`,
   `paint(&self, style, state, ctx: &mut PaintContext, bounds)`, and
   `as_any(&self) -> &dyn Any` for same-type reconciliation. `reconcile(&self, next) ->
   Option<LeafChange>` returns the dirty flags a content change triggers.
2. **Expose a zero-arg `build()` entry point under a module named after the tag.** The
   `view!` macro emits `<tag>` as `tag::build()` plus one fluent setter call per attribute
   (`.w(...)`, `.src(...)`, …) and `.child(...)` per child. Data flows through setters;
   the macro cannot synthesize constructor arguments. Declare the leaf's own payload
   fields and accept `LeafProps` (the shared outer layout block) so the reconciler treats
   your leaf uniformly.
3. **Lower with `into_leaf()`**: wrap your primitive in `LeafDef::new(my_primitive)` and copy
   `props` in. `impl IntoElement for MyElement { fn into_element(self) -> Element {
   Element::Leaf(self.into_leaf()) } }` finishes it.
4. **`use` it.** `view!` resolves `<video>` by plain name lookup at the call site — no
   registration, no registry, no `TypeId` map, no change to `riode` core or
   `riode-macros` (which contains exactly one tag name: `g`, the flow-splicing group).

A crate can also **replace a built-in tag**: define your own `pub mod img { pub fn build() … }`
and import it — the import shadows the `riode::prelude::*` glob and your element wins.
`plain_text(content)` (in `riode-core`) is the string→leaf helper the orphan-bound
`IntoElement for &str/String/…` impls use.

Pre-rasterize what you can (`include_svg!` bakes SVG to pixels at build time); `PaintContext`
offers `draw_image` / `draw_text` / vector commands for everything else.
