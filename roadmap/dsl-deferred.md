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

- [!] 🧭 **Per-element `sticky`** (`position="sticky" top=0`) — the viewport already pins one
  element; per-child sticky is the general case and needs the clamp to own child geometry.
  `foundation/positioning.rs:238` records that it lands with the containing-block work.

  ```rust
  // before — one pinned Element for the whole viewport, so only that one thing can stick
  <scroll axis="y" w="fill" h={400} sticky={view! { <row>"Header"</row> }}>
      <for row in rows key={|r| r.id}>{row.title}</for>
  </scroll>

  // after — per child: each header pins as it reaches the edge, no viewport-wide choice
  <scroll axis="y" w="fill" h={400}>
      <for row in rows key={|r| r.id}>
          <g position="sticky">{row.title}</g>
      </for>
  </scroll>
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
  and `grow`/`shrink` cover the common cases. `align_self` has since landed as `self_align` (`schema/props.rs`); only `order` is still
  absent.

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

- [!] 🧭 **The `<g absolute>`-with-no-`w`/`h` lint** — the setter-audit lint shipped
  (`tests/conditional_setters_probe.rs`), the warning did not: a stable proc macro cannot emit
  warnings on today's Rust, and adding a compile *error* for code that works today violates the
  plan's eighth rule. One visitor away when `proc_macro_diagnostic` stabilises or the schema
  becomes a build-time generator.

## Parked because it was refused, not postponed

These were *decided against* while the placement surface was designed
(`roadmap/spatial-refs.md`, which left the folder on 2026-12-19 when `within=` landed), so they are
kept as decisions rather than as work: the first two do not reopen unless a user brings a case their
answers cannot serve, and the third is the one edge the placement model deliberately does not cross.

- [!] 🧭 **`ref="name"` and `ref("name").left` — local symbolic references to a sibling** — the
  owner dropped it on 2026-12-19 as too much machinery for the gain. It needed a token pass over
  every prop value, a hoist per `view!` body and a name table per component, and it turned absence
  into a *value* in the DSL, which then wanted its own word (`pending=`) to say what absence means.
  A handle plus the existing live `IntoProp` does the same job in plain Rust.

  ```rust
  // refused — a name in a string, resolved by a token pass over every prop value
  <row gap=12>
      <g ref="trigger" absolute />
      <g left={ref("trigger").right + 8.0} absolute />
  </row>

  // written instead — a handle; the read is already live, and the layout pass knows the edge
  let trigger = use_ref();

  view! {
      <row gap=12>
          <g bind-ref={trigger} absolute />
          <g left={trigger.right() + 8.0} absolute />
      </row>
  }

  // and the word the names would have forced into the DSL, because an absent target had to
  // become a value rather than an unread edge
  <Tooltip left={ref("trigger").right} pending="hold" />
  ```

  What was lost: with names the graph was lexically closed, so a dependency cycle was a compile
  error. With handles only the engine sees an edge, which is why the ordering walk
  (`layout/placement_order.rs`) is load-bearing rather than decorative.

- [!] 🧭 **`attach={ left: …; bottom: …; fallback { … } }` as a statement block** — dropped, not
  deferred. One prop value would carry three roles (a keyword, a block, an assignment), which is a
  small language inside a string, and `self.width` readable inside the box's own constraint is a
  recursion the design spends its whole shape avoiding.

  ```rust
  // refused — one prop value doing three jobs: a keyword (`within`), a block (`fallback`) and an
  // assignment
  <Tooltip
      attach={
          within: viewport;
          center-x: trigger.center_x();
          bottom: trigger.top() - 8.0;
          fallback { top: trigger.bottom() + 8.0 }
      }
  />

  // written instead — each fact is a prop, so each is conditional on its own
  <Tooltip
      position="fixed"
      within={Boundary::WINDOW}
      center-x={trigger.center_x()}
      bottom={trigger.top() - 8.0}
  />
  ```

  What the block was also reaching for — *"above, else below"*, ordered placement candidates — has
  no spelling today. `within` clamps; it does not choose between candidates, and it is not the same
  feature in disguise.

- [!] 🧭 **A box sized from another box's measured edge (`w={trigger.width()}`)** — the reading
  exists (`Extent`, answered by `handle.width()`/`height()`) but no size prop takes one, and that is
  deliberate for now: a box whose width came from another box's *measured* width feeds a layout
  output back into the pass that computes it, which is the cycle class the placement design removes
  statically rather than detecting. Placement is one-way today — a reading decides *where* a box is,
  never *how big*. What a user does instead: state the number, or let a track size both boxes
  (`cols="fit | fill"`, `share-rows=`).

  ```rust
  // today — the reading is arithmetic in your own code, then a stated size
  let trigger = use_ref();
  let width = use_signal(0.0_f32);
  // ... sampled from a post-layout effect: width.set(trigger.width().value().unwrap_or(0.0))
  <g absolute left={trigger.left()} w={width} h=64 />

  // refused for now — the size itself is a dependency
  <g absolute left={trigger.left()} w={trigger.width()} h=64 />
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
