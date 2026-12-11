# props.md — the declaration surface of a prop, and the namespace it can join

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · `[PENDING]` awaiting the owner's decision · there is no `[~]` — see `.agents/roadmap-process.md`

A component argument is declared three times over today: as a bracket (`#[expand]`, `#[grammar(…)]`,
`#[set]`), as a name (`on_scroll`), and — when it is a bundle — as a fourth thing again
(`#[props(default_namespace = "…")]` on the record). The three findings of this file are one
argument: an argument's declaration should say what it *is*, once, and the namespace a component
answers should be a list of declarations rather than a record that must contain every member.

## p1 — an app author meets this today

- [ ] 🧭 **`#[prop(...)]`: one attribute family for an argument, and for a bundle field.** `#[expand]`,
  `#[expand(ns = "…")]`, `#[grammar(…)]` and `#[set]` are four brackets answering one question —
  what is this declaration? — and a reader has to learn which brackets each fact lives in, on two
  different items (an argument, a record field).
  - Why: the surface is taught from the pages, so four spellings is four things an author must know
    before they can declare one prop; and a new option has to invent a bracket instead of extending
    one.
  - Where: `riode-core/macros/src/engine/props.rs` (`parse_fields`, `attr_dispatch`),
    `riode-elements/macros/src/props_bundle.rs` (the derive's field parse). Migration: 41 `#[expand`
    and 15 `#[grammar(` sites across `crates/`, `examples/`, `documentation/snippets/`.
  - Gate: no `#[expand`, `#[grammar(` or `#[set]` remains outside this file's snapshots;
    `namespace_probe.rs`, `marker_props_tests.rs`, `position_props_tests.rs` and the two
    `#[props(default_ns)]` probes compile unchanged in behaviour; `cargo lint` exit 0.
  ```rust
  // before — one question, four brackets, two kinds of item
  #[derive(Clone, Props)]
  struct CardPaint { #[grammar(paint)] fill: Option<Paint> }
  #[derive(Clone, Props)]
  struct GroupPositionProps { #[set] w: Option<Prop<Sizing>> }
  #[component]
  fn Card(#[expand] paint: CardPaint, #[expand(ns = "onv2")] on: Listener) { … }

  // after — one attribute, one option per fact, the same on both
  #[derive(Clone, Props)]
  struct CardPaint { #[prop(grammar = paint)] fill: Option<Paint> }
  #[derive(Clone, Props)]
  struct GroupPositionProps { #[prop(set)] w: Option<Prop<Sizing>> }
  #[component]
  fn Card(#[prop(expand)] paint: CardPaint, #[prop(expand, ns = "onv2")] on: Listener) { … }
  ```

- [ ] 🧭 **A prop can join a namespace without a record — `#[prop(ns = "on", name = "scroll")]`.**
  A member of a component's namespace is only expressible by a bundle record today, so one callback
  costs a struct with every listener it might ever want, and a component that wants two unrelated
  callbacks declares two records.
  - Why: the record's purpose is "forward the whole vocabulary to my box". Using it for one member
    is why `ScrollView` has no `on:scroll` at all, and why `<Panel on:click>` needs a `PanelEvents`
    struct that exists only to be one field long.
  - Where: `props.rs` (`attr_dispatch`: one concrete `(ns : member = …)` arm per annotated prop,
    emitted *before* a record's generic `(ns : member = …)` arm), `props_bundle.rs` (only the consts
    below). `name` defaults to the prop's name with the namespace and its underscore stripped, so
    `#[prop(ns = "on")] on_scroll` is `on:scroll`.
  - Gate: a probe mounts a component with a record *and* an annotated member and reads both
    callbacks firing; `<ScrollView on-scroll={…}>` is refused with "write `on:scroll`".
  - Needs: the collision item below — without it an annotated prop silently shadows a record member.
  ```rust
  // before — one callback, one record, and no `on:scroll` anywhere
  #[props(default_ns = "on")]
  struct ViewportEvents { wheel: Option<Callback<WheelInfo>> }
  #[component]
  pub fn ScrollView(#[prop(expand)] on: ViewportEvents, on_scroll: Option<OnScroll>) { … }
  // <ScrollView on-scroll={cb} />          — the only spelling there is

  // after — the member is declared where the prop is, beside the record
  #[component]
  pub fn ScrollView(
      #[prop(expand)] on: ViewportEvents,
      #[prop(ns = "on", name = "scroll")] on_scroll: Option<OnScroll>,
  ) { … }
  // <ScrollView on:scroll={cb} on:wheel={forward} />
  ```

- [ ] 🧭 **One member, one declaration: a record member and an annotated prop colliding is a
  compile error.** The component's dispatch must place a concrete arm before the record's generic
  one, so without a check the recorded member would be shadowed *silently* — the call site's handler
  lands in the prop, and the record's field is never written.
  - Why: two declarations of one member is a question with two answers; the compiler is the only
    place that can see both lists.
  - Where: `props_bundle.rs` emits `impl {Record} { pub const NS: Option<&'static str>;
    pub const MEMBERS: &'static [&'static str]; }`; the component's expansion emits one `const _:
    () = assert!(…)` per annotated prop, resolved through the *effective* namespace so
    `#[prop(expand, ns = "on2")]` against a `#[prop(ns = "on")]` prop is not a false positive.
  - Gate: two probes — distinct members compile; the same member fails with a message naming both
    declarations ("`on:scroll` is claimed twice — `ViewportEvents` declares a `scroll` member and
    the argument `on_scroll` claims it too").
  ```rust
  // a compile error, not a runtime surprise
  #[props(default_ns = "on")]
  struct ViewportEvents { scroll: Option<Callback<ScrollOffsets>> }
  #[component]
  pub fn ScrollView(
      #[prop(expand)] on: ViewportEvents,
      #[prop(ns = "on", name = "scroll")] on_scroll: Option<OnScroll>,
  ) { … }   // error: `on:scroll` is claimed twice
  ```

- [ ] 🧭 **An attribute name is kebab, and an underscore is refused.** `thumb_fill=`, `on_scroll=`,
  `clip_x=` and `snap_offset=` all compile today and are the snake spelling of a property the pages
  teach in kebab; `removed_longhand` refuses `width`/`align` but not the separator itself.
  - Why: two spellings that differ by one character and mean the same thing is a rule nobody can
    state — and the lenient one is the one a generator or a Rust-minded author produces.
  - Where: the lowering, where the raw key still exists (`macros/src/engine/ast.rs` for component
    tags, `generic.rs` for elements), before the key becomes an identifier. Migration: the 9
    `thumb_fill=` sites in `examples/scroll_demo/` and `tests/open_extent_probe.rs`, plus whatever
    `cargo lint`'s `prop-separator` rule counts.
  - Gate: `<g clip_x>` and `<ScrollView thumb_fill>` fail with "write `clip-x`"; every migrated view
    compiles; `cargo lint` exit 0.
  ```rust
  // before — both are accepted, and only one is taught
  <ScrollView w="fill" h="fill" thumb_fill={ink} on_scroll={cb} />

  // after — one spelling
  <ScrollView w="fill" h="fill" thumb-fill={ink} on-scroll={cb} />
  ```
