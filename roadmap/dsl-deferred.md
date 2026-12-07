# dsl-deferred.md — DSL work deliberately parked, with the reason it waits

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

Companion to `roadmap/dsl.md`. Every entry here is a real gap that has been *judged* and
parked; none is a "someday" wish. Open work is in `roadmap/dsl.md`, not here.

One thing is deliberately **not** parked here: external theme files, the `.rio` format. The
item that stood here was deleted on 2026-12-07 to be re-thought whole rather than carried as a
deferral — it presumes a file format, a selection syntax and a loading story that nothing else
in the tree asks for yet. Do not resurrect it from the log; if theme files come back, they come
back as a design, with a user.

## Parked because the engine half does not exist

- [!] 🧭 **Per-element `sticky`** (`position="sticky" top=0`) — `ScrollView` already pins one
  element; per-child sticky is the general case and needs the clamp to own child geometry.
  `foundation/positioning.rs:85` records that it lands with the containing-block work.

  ```rust
  // before — one pinned Element for the whole viewport, so only that one thing can stick
  <ScrollView width="fill" height={400} sticky={view! { <row>"Header"</row> }}>
      <for row in rows key={|r| r.id}>{row.title}</for>
  </ScrollView>

  // after — per child: each header pins as it reaches the edge, no viewport-wide choice
  <ScrollView width="fill" height={400}>
      <for row in rows key={|r| r.id}>
          <g position="sticky">{row.title}</g>
      </for>
  </ScrollView>
  ```

- [!] 🧭 **Baseline alignment** (`items="baseline"`) — needs text ascent exposed to the solver,
  a real coupling between layout and shaping.

  ```rust
  // before — `items` aligns box edges, so mixed sizes sit off the baseline
  <row items="end" gap={8}>
      <text fs={24}>"Heading"</text> <text fs={12}>"caption"</text>
  </row>

  // after — the same boxes, lined up on their text baselines
  <row items="baseline" gap={8}>
      <text fs={24}>"Heading"</text> <text fs={12}>"caption"</text>
  </row>
  ```

- [!] 🧭 **`order` / `align_self`** — per-child flexbox overrides; the solver is small on purpose
  and `grow`/`shrink` cover the common cases. Neither name exists in the group table today.

  ```rust
  // before — nothing: order is source order, so a promoted child means two arrangements
  <if {*pinned}> <PinRow /> <Rows /> </if>
  <else> <Rows /> <PinRow /> </else>

  // after — the child says where it goes and how it aligns in the line
  <row gap={8}>
      <PinRow order={0} />
      <g align_self="end">"footer"</g>
  </row>
  ```
- [!] 🧭 **Container queries** — needs a per-node size signal readable during evaluation. Watch
  it: `Viewport` (T1.13) is ~80% of the machinery already.
- [!] 🧭 **Column spans / named tracks** — needs tracks and a second constraint solver; `cols=`
  covers the reflowing grid and a span is expressible as a nested `row`.
- [!] 🧭 **Percent padding and gap** (`p="5%"`) — `parse_box_spacing` takes 1–4 pixel numbers and
  `Padding` has no parent-size input; a percentage inset has to be resolved twice. `gap` is
  flow vocabulary, so the pair belongs on `<col>`/`<row>` (`macros/src/schema/group.rs:71`).

  ```rust
  // before — pixels only, so "5% of the parent" is a number the author guesses once
  <col p={24} gap={12}>       // right at this width, wrong the moment the card resizes

  // after — the percentage resolves against the parent box, on both axes
  <col p="5%" gap="2%">
  ```

- [!] 🧭 **`em` / `rem` units** — `<g text:fs=14>` sizes a container's own text runs, but nothing
  inherits that size and layout never reads it, so a spacing `em` has no base to resolve against;
  text-relative spacing would be a `<text>` prop with its own rules.
- [!] 🧭 **RTL and writing modes** (`dir="rtl"`, `writing_mode="vertical"`) — the solver is
  LTR/TTB throughout; this is a solver change, not a prop.

  ```rust
  // before — nothing: the flow is LTR, so the mirror is child order rewritten by hand
  <row gap={8}> <text fs={13}>"back"</text> <text fs={13}>"title"</text> </row>

  // after — the container states the direction; the children keep their order
  <row gap={8} dir="rtl"> <text fs={13}>"back"</text> <text fs={13}>"title"</text> </row>
  ```

- [!] 🧭 **Per-property `transition=` lists and `animation=` keyframes** — the box-level
  `transition=` shipped: a box declares one transition and every animatable prop's change rides
  it (`documentation/src/components/sections/10Transitions.mdx`). What still has no spelling is
  naming *which* props animate — a 300 ms fade that must not also slow a 180 ms resize — and a
  declared keyframe sequence. One state machine per named attribute is why it waits; the
  imperative `Transition::playback`/`Transition::bind` path remains the tool.

  ```rust
  // before — one transition for the whole box, so the slow fade also slows the resize
  <g w={w.get()} opacity={shown} transition="ease-out 300ms" fill="#3b82f6" />

  // after — the props that move name their own timing, in the same prop
  <g w={w.get()} opacity={shown} transition="w 180 ease-out, opacity 300 ease-in-out" />
  ```

- [!] 🧭 **Multi-window** (`App::config().window(…)` per window) — nothing in the runtime is
  per-window.

  ```rust
  // before — one window per process, so a second surface means a second `App`
  App::config().title("Aurora").size(800, 600).run(|| Page(PropsWhen::new()));

  // after — one config, one entry per window
  App::config()
      .window(AppConfig::new().title("Aurora").size(800, 600))
      .window(AppConfig::new().title("Palette").size(320, 200))
      .run(|| Page(PropsWhen::new()));
  ```

- [!] 🧱 **Window decorations, icon, min size** — platform layer, not DSL; worth it only when a
  shipping app asks.
- [!] 🧱 **Web / wasm target** — no story for the GPU path.
- [!] 📊 **A test harness with click simulation** (`harness.click(key)`,
  `harness.assert_rect(key, r)`) — today: pixel tests plus `NodeQuery` geometry; a real
  harness is a router-level feature.

  ```rust
  // before — the test reads the box, then aims the pointer at its arithmetic centre
  let r = engine.rect("save").expect("mounted");
  engine.queue_pointer_down(r.x + r.width / 2.0, r.y + r.height / 2.0);
  engine.queue_pointer_up(r.x + r.width / 2.0, r.y + r.height / 2.0);

  // after — the harness names the target and asserts the box it should occupy
  harness.click("save");
  harness.assert_rect("save", ResolvedRect::new(0.0, 0.0, 120.0, 32.0));
  ```

## Parked because a name decision is needed first

- [!] 🧭 **Per-side stroke width** (`stroke="1 2 1 2 #000"`) — `Stroke` is one width; four widths
  are four SDFs on one box. The outline pipeline can do it; nothing has asked for it. Revisit
  now that `stroke=`/`outline=` grammars exist.

  ```rust
  // before — one width for the whole outline, so a per-side hairline is a second box
  <g stroke="1 #ffffff14" />

  // after — four widths in the same grammar, clockwise from the top
  <g stroke="1 2 1 2 #ffffff14" />
  ```

- [!] 🧭 **Font fallback chains** (`font_family="Inter, system-ui"`) — `load_font` registers faces
  and `font_family` names one; a comma list is a grammar plus a resolver rule ("first loaded
  family wins"). One line once a second font actually ships.

  ```rust
  // before — one family, so a glyph the face lacks renders as a fallback tofu box
  <text fs={15} font_family="Inter">"日本語 label"</text>

  // after — the list resolves left to right against the registered faces
  <text fs={15} font_family="Inter, Commit Mono">"日本語 label"</text>
  ```

- [!] 🧭 **`text-transform`** (`<text uppercase>`) — same shaping axis as `italic`/`features`,
  but it is the one whose selection offsets move. The glyphs are free, the offsets are not.

  ```rust
  // before — uppercase is a string transform, so the copied text is the shouted one
  <text fs={13}>{label.to_uppercase()}</text>

  // after — the glyphs are transformed, the source string and its offsets are not
  <text fs={13} uppercase>{label}</text>
  ```

- [!] 🧭 **`#rgb` / `#rgba` shorthand** (`fill="#fff"`) — three digits is a parsing nicety; the
  8-digit form exists and the real problem (an alpha-dropping colour literal) is fixed. Strings
  are the taught colour form, so this is a grammar line, not a prop.

  ```rust
  // before — six or eight digits only, so a tinted white is written out in full
  <g fill="#ffffff66" />

  // after — the same colour and alpha, four digits
  <g fill="#fff6" />
  ```

- [!] 🧭 **`@hover` boolean shorthand** (`if @hover`) — never shipped, still undecided; the axis
  vocabulary is `hovered`/`pressed`/`focused`/`disabled`/`selected`, and a second spelling for
  a condition is how `@hovered` and `hovered=` start to diverge.

  ```rust
  // before — the axis vocabulary's long form, at every call site that wants it
  <g if @hovered { fill="#3b82f6" } if @pressed { fill="#2563eb" } />

  // after — the CSS word for the same axis, and `@hovered` still the canonical name
  <g if @hover { fill="#3b82f6" } if @pressed { fill="#2563eb" } />
  ```

## Parked on a rule, not on effort

- [!] 🧭 **`material` / `overlay` / `effect` as spellings** — rejected: `fill` is the name for the
  painted slot, and a second name for one slot is the bug. `surface`/`underlay`/
  `after_children`/`composite` survive only as aliases and builder paths.
- [!] 🧭 **`calc()`** (`w="calc(100% - 24)"`) — refused: a value is a number or a signal;
  arithmetic belongs in Rust where it is typed and testable. `let w = parent - 24.0` says it
  better, and `w=clamp(280, "fill", 600)` covers the bounded case as a *function*.
- [!] 🧭 **A `rounded=` / `shape=` shorthand on a leaf** — `riode-elements` cannot depend on
  `riode-primitives` (cycle), so a leaf reaches paint through `LeafProps.clip` /
  `LeafProps.paint` and `LeafBuilder::mask`/`paint`. Write `Shape::rounded(12.0)` or clip a
  parent `<g>`.
- [!] 🧭 **The `<g absolute>`-with-no-`w`/`h` lint** — the setter-audit lint shipped
  (`tests/conditional_setters_probe.rs`), the warning did not: a stable proc macro cannot emit
  warnings on today's Rust, and adding a compile *error* for code that works today violates the
  plan's eighth rule. One visitor away when `proc_macro_diagnostic` stabilises or the schema
  becomes a build-time generator.
- [!] 🧱 **`text_shadow` on the layer chain** — glyphs are quads in a vertex buffer sampling the
  atlas, not painted through the layer chain; the shadow had to land as its own subsystem.
- [!] 🧭 **`#[component(variant = …)]` syntax** — decide once an editor exists to prove the shape;
  an enum-typed prop is already the variant dimension, and what would list its values is the
  component `MANIFEST`, still an open item in `roadmap/dsl.md`.

  ```rust
  // before — the variant is a string prop the body matches on; nothing lists its values
  #[component]
  fn Badge(tone: &'static str) -> impl IntoElement {
      view! { <g fill={if tone == "ok" { 0x22C55E } else { 0xEF4444 }} /> }
  }

  // after — the same body over an enum, the dimension declared once on the component
  #[component(variant = Tone)]
  fn Badge(tone: Tone) -> impl IntoElement {
      view! { <g fill={if tone == Tone::Ok { 0x22C55E } else { 0xEF4444 }} /> }
  }
  ```

## Parked behind another epic

- [!] 🧭 **A real theming story** (variant selection, light/dark switching, per-widget token
  resolution, a studio that edits tokens) — it wants the component manifest
  (`roadmap/dsl.md`) underneath it, or it gets replaced. Today's answer is "inject a struct
  through `Provider` and stop" (`docs/design-tokens.md`); a length token cannot ride a context
  because `Px` is a number, not a prop.
- [!] 🐛 **`tab_index` honoured by the focus walk** — it reaches the accessibility tree but the
  walk ignores it; that is the focus epic's territory, not a silent no-op to patch here.

  ```rust
  // before — the attribute reaches the a11y tree but the walk ignores it, so the stated
  // order is a promise the runtime does not keep
  <g role="button" label="Close dialog" tab_index={0} />

  // after — identical spelling: the walk reads the value it already parses
  <g role="button" label="Close dialog" tab_index={0} />
  ```

- [!] 🧱 **A media element** (`<video src=… />`) — not a DSL gap: `examples/fixture_video` proves
  a third-party element resolves through `tag::build()`, so media is a crate, not a prop.

## Unverified

- [?] 🔬 **`if @x={expr}` exposed-attribute arms re-evaluate at runtime** — `dsl-plan.md` §8
  claims they ride the `PropsWhen` bag and now re-resolve per frame instead of polling at build
  time. The bag and the call-site lowering exist (`dsl/props_when.rs`,
  `component_arms.rs`), but no probe was found that exercises an exposed-attribute arm
  specifically; only named-prop arms are covered by
  `component_axes_probe.rs::a_call_site_arm_reaches_the_body_box_through_the_bag`.
