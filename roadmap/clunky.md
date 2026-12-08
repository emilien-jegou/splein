# clunky.md — the DSL and external API, as a reader meets it

What a person writing an app hits: spellings that mislead, capabilities the framework should have and
does not, and errors that name the wrong thing. Each item is small enough to land alone; the ones
marked `[PENDING]` need the owner's call before they can be written.

The axes half of the DSL has its own file: `axes.md`, in this folder. Items here that depend on it say
so under `Needs`.

Flags: `[ ]` open · `[?]` unverified · `[!]` deferred · `[PENDING]` awaiting an owner decision. Each
item carries a priority: `p1` is "an app author meets this today".

## Decisions that bind

- **A retired spelling is deleted, not deprecated.** The tree is in alpha; `material`/`overlay`/`effect`
  already hard-error, and every other survivor follows them.
- **A prop is a binding.** A raw value is a `Prop::Static`; a handle carries reactivity. A component
  body passes, it does not read.
- **Conditionality belongs to the binding, not the assignment.** `if @x { p=v }` must lower to a
  conditional *value*, so an optional prop becomes `Some`, not "never written".
- **One slot, one trait.** A prop slot takes one type and every source converts into it through a `From`
  the type already has; no per-slot impl list, no source×handle matrix.
- **Kebab is the attribute spelling,** including for named props and `@` names.
- **An element and a component are one concept.** A tag is a builder with a props type; liveness and
  hook scope belong to the props type, not to the casing.
- **`src` is the only image source name.**

## p1 — an app author meets it now

- [ ] 🧭 **`computed` means one thing** — the prelude exports the macro `computed!` and the function
  `computed` from `reactive`, so one word names two types (`Prop<T>` from one, and the read that
  `signal.map()` returns from the other), and neither says which a prop wants.
  - Why: it is the whole of the `computed`-vs-`map` trap; a reader has one word for the two spellings
    that a prop's bound distinguishes.
  - Where: `riode-core/src/prelude.rs:10` and `:44`, `reactive/prop.rs`.
  - Gate: the rustdoc for one of the two names says which slot takes it, or one of them is renamed.

- [ ] 🐛 **A conditional write reaches a component prop** — `if @x { p=v }` on a component tag packs into a
  `PropsWhen` bag applied to the box, so a required prop panics and an optional one stays `None`.
  - Why: the spelling promises `Some("hi")` and delivers a panic or silence.
  - Where: `engine/component_arms.rs`, `riode-core/macros/src/engine/props.rs` (`takes`), `dsl/props_when.rs`.
  - Gate: `<Comp if @x { optional_prop="hi" } />` yields `Some("hi")` when true and `None` when false;
    a required prop written only conditionally is a compile error.
  - Needs: `axes.md`'s `Prop<T>` item (the same lowering change) and its interface item.

- [PENDING] 🧭 **The paint slots are five attributes with no taught spelling** — `surface`,
  `underlay`, `after_children`, `composite` are `Chain` slots the schema exposes as attributes, and
  `surface_opt` is a reconciler internal (`Option<Chain>`) that is an attribute only because it has a
  row. `surface=` is a second door to `fill=`: both write the surface chain, and `fill=` already
  takes a stage list (`<g fill="#101014, linear-gradient(…)" />`).
  - Why: an author who finds these rows in the schema has no way to tell which is *the* door, and
    `documentation/` teaches none of the five. `surface_opt` is not paint surface at all.
  - Where: `schema/src/lib.rs:84,99,153,154,163`; `group/mod.rs:520-535` (four builders),
    `:1007` (`surface_opt`); `primitives/fill/mod.rs:97` (where `fill=` writes `paint.surface`).
  - Gate: `grep` for `<g … surface=` in `examples/` and `documentation/` is empty, and each surviving
    slot has exactly one taught spelling.
  - Options: **(a)** delete the four public rows and `surface_opt`, keep `underlay`/`after_children`/
    `composite` as builders only (the six examples that write `after_children={Stroke::new(…)}` call
    the builder instead) — `fill=` becomes the only paint spelling in a view; **(b)** keep them as
    attributes and teach each one as a *layer position* (`underlay` below, `surface` at, `after-children`
    above, `composite` blended), naming the row `paint` rather than `surface` so it stops reading as a
    second `fill`. (a) is the smaller surface and matches one door per slot; (b) keeps a chained paint
    expressible inside the view, which is the only thing (a) costs.

  ```rust
  // today — two doors to the surface chain, one of them untaught
  <g fill={Solid::new(0x1C1C22)} />            // the taught spelling
  <g surface={Chain::from(Solid::new(0x1C1C22))} />   // the same slot, from the schema
  // after (a) — the attributes are gone, the builders stay
  <g fill={Solid::new(0x1C1C22)} />
  ```

- [ ] 🐛 **An `@name == "literal"` arm does not compile at HEAD** — `<g @vertical={vertical.clone()} if @vertical == "vertical" { col }>` fails with `E0283: type annotations needed … the type must implement PartialEq<&str>` in
  `crates/core/riode-facade/tests/group_page_snippets.rs`, which is a documentation page's own
  example. It is not the kebab work's: it fails the same way with the macro crate reverted, so it has
  been broken since the `IntoProp` sweep and nothing compiled that target.
  - Why: the predicate wraps the binding in `IntoProp::into_prop(...).evaluate()` and lets the
    comparison infer the prop's type; a bare `@x` (whose type comes from `bool`) is fine, and a
    comparison against a literal has nothing to pin `T` to.
  - Where: `riode-elements/macros/src/engine/ast.rs` (`predicate`, the comparison arm),
    `riode-core/src/reactive/prop.rs` (`IntoProp` impl surface).
  - Gate: `-p riode --all-targets` compiles and `group_page_snippets` passes.

- [PENDING] 🐛 **`on:click={self.close}` is a call, and the spelling has to be chosen** — the lowering
  rewrites a *field access* on an `on:` attribute into `move |_| (self).close()`, so a value reads as a
  call and a field holding a closure is called instead of forwarded.
  - Why: the sugar fires on syntax shape; nothing about the source says "this will be invoked".
  - Where: `riode-elements/macros/src/primitives/attr.rs` (`attr_value`).
  - Gate: one rule with one meaning, documented on `01ViewMacro.mdx`.
  - The owner's call: **A** braces always mean "this expression is the handler" (delete the rewrite, cost
    is one closure per method handler), or **B** a bare value means "call this method with the event"
    (`on:click=self.close`), keeping braces unambiguous.

  ```rust
  // A (predictable, verbose)
  <g on:click={move |_| self.close()} />   <g on:click={close} />
  // B (predictable, one new grammar rule)
  <g on:click={move |_| self.close()} />   <g on:click=self.close />
  ```

- [ ] 🧭 **A text leaf's own attribute has no conditional form** — `color`, `fs`, `wrap`,
  `max_lines` and the rest are *setters* on the run builder: they take a value once, at build. Only
  the named properties (`text:color`, `text:text_shadow`) are deferred entries that re-apply, so a
  conditional write on a run only exists for those two, and `if @active { color=… }` is refused with
  a message naming the spelling it wanted.
  - Why: this is the axis lane in one tag. `<text color={sig}>` reads as live and is not — `color`
    takes a value, not a `Prop` — while `text:color` is. Two spellings that look like the same
    attribute differ in reactivity, which is exactly the trap `clunky.md` exists to close.
  - Where: `elements/src/text/setters.rs` (25 setters, `impl Into<T>`), `text/mod.rs:266`
    (`prop`), `text/props.rs` (the two `TextViewProp` impls).
  - Gate: a leaf attribute written with a signal re-paints, and `if @x { color=… }` compiles.
  - Needs: a decision on the end state — leaf properties become markers carrying a `Prop` value
    (`TextViewProp` gaining the value type, the setters becoming sugar over `prop::<…>`), which is
    what `axes.md`'s `Prop<T>` unification does for the group and component lanes. **The namespaced
    half landed 2026-12-16** (`text:color` inside `if` compiles and re-applies, pinned by
    `a_conditional_run_prop_is_the_named_spelling`); the setters are what remains.

## p2 — the shape is wrong, the work is larger

- [ ] 🧭 **One `Child`, one `IntoSplice`** — the child slot has five doors (`IntoSplice` for elements, a
  hand-enumerated text list, `Vec<Element>`, `child_segments`, `children_of`) because the element blanket
  cannot be proven disjoint from a blanket over `IntoProp<String>`.
  - Why: `{label}` works for `String`, `Prop<String>`, `Signal<T: Display>` and not for `Ctx<T>`, and the
    list is maintained by hand.
  - Where: `riode-core/src/dsl/splice.rs`.
  - Gate: `{ctx}` is a child, and the enumeration is one `From` impl per source.

- [ ] 🧭 **A component's dispatch macro leaves crate-root scope** — `#[macro_export] macro_rules! Card_attr`
  means two components named `Card` in two modules collide crate-wide, and `<module::Card>` is refused, so
  there is no workaround.
  - Why: a per-module `Card` is not a hypothetical; a documentation gate cannot compile sixty pages that
    each open with `Page` without renaming every item.
  - Where: `riode-core/macros/src/engine/props.rs`, `engine/ast.rs`.
  - Gate: two `Card`s in one crate compile.

- [ ] 🧭 **An element and a component are one concept** (owner's call, 2026-12-16) — both end at `Element`,
  and what differs — liveness and hook scope — is decided by which macro built the builder; the casing
  rule, the crate-root macro, the refused path-qualified tag and the component-only `*Props` all follow.
  - Why: the split is invisible at a call site and costs four constraints.
  - Where: `engine/ast.rs` (`element_expr`), `engine/generic.rs`, `riode-core/src/dsl/component.rs`.
  - Gate: a hand-written builder and a `#[component]` are interchangeable at a tag.
  - Needs: items 1 and 2.

- [ ] 🧭 **`text_shadow` becomes `glyph-shadow`** — the row is `text_text_shadow`, so the attribute is
  `<text text_shadow=…>` and the container's is `<g text:text_shadow=…>`, the only member of its own
  namespace that doubles the word.
  - Why: a rename also deletes the doubled member, because `text:glyph-shadow` flattens to one row.
  - Where: `schema/lib.rs`, `text/props.rs`, `prop-macros` (`text_shadow!`), `18Shadows.mdx`.
  - Gate: `<text glyph-shadow="0 4 8 #000" />` and `<g text:glyph-shadow=… />` compile; the old spelling is
    refused with a message naming the new one.

- [ ] 🧭 **The toolkit's hooks take nothing** — eleven take `Rc<RefCell<ReactiveRuntime>>` and nine take
  nothing, while `use_runtime()` exists and returns the ambient one.
  - Why: the runtime-taking half is exactly the half that cannot be copied out of a page, which is why
    those pages drifted furthest.
  - Where: `crates/toolkit/*/src/lib.rs`.
  - Gate: a prelude-only test calls `use_monitor()` with no runtime.

- [ ] 🧭 **One handler type** — an `on:` setter takes `impl Fn(&Event) -> impl Into<Propagation>`,
  `Handler<T>` exists in `input` and no setter takes it, and the text element's `on_input` takes
  `impl Fn(&str)` and cannot cancel.
  - Why: the editable control has the weaker contract of the three.
  - Where: `riode-elements/src/group/handlers.rs`, `text/setters.rs`, `riode-core/src/input`.
  - Gate: `on_input` can stop a byte, and a handler can be a value.

- [ ] 🧭 **`_at` means one thing, or the four hooks are renamed** — `use_desktop_entries_at(dir)`,
  `use_icon_theme_at(root, name)`, `use_display_at(runtime, index)`, `use_monitor_at(runtime, source)`.
  - Where: `crates/toolkit/{desktop,display,monitor}/src/lib.rs`.
  - Gate: one suffix, one meaning.

- [ ] 🧭 **Five types for one length collapse into one** — `Sizing` for `w`/`h`, `Padding`/`Margin`/`Gap` for
  the shorthands, and `impl Px` for every side, min/max and `gap_x`/`gap_y`, which is the only one with
  neither grammar nor liveness.
  - Where: `foundation/{sizing,spacing}.rs`, `dsl/prop.rs` (`Px`).
  - Gate: `p=8`, `pt=4` and `w=8` take one type, and every one of them accepts a binding.
  - Needs: item 1.

- [ ] 🧭 **The reserved names are documented and named** — `when`, `axes`, `key`, `attach` and `surface_opt`
  are read before the prop path, so an app cannot use any of them as a prop name, and nothing says so.
  - Where: `engine/generic.rs` (`scan_attributes`), `roadmap` → `documentation/`.
  - Gate: the error for a colliding name says which reservation it hit.

## p3 — worth doing, nothing blocks on it

- [ ] 🧭 **`<vec fill>` is a `Paint`, not a `Color`** — the same attribute name is a different type per tag,
  so `fill="linear-gradient(…)"` is a container spelling and a vector error.
  - Where: `riode-elements/src/vector.rs:108`.
  - Gate: one `fill` grammar on every tag that paints.

- [ ] 🧭 **`fw` is a newtype like every other scalar** — `<text fs=13>` reaches `impl Into<Px>` and
  `<text fw=600>` reaches `u16`; a weight is the one number with no unit and no grammar.
  - Where: `riode-elements/src/text/setters.rs:23`.
  - Gate: `fw="semibold"` and `fw=600` both read.

- [ ] 🧭 **`attach` is named as the third door** — an element takes props, children, and a `Behavior`; only
  the first two are described anywhere.
  - Where: `riode-elements/src/group/mod.rs` (`attach`), `01ViewMacro.mdx`.
  - Gate: the page names the three entry points and shows one of each.

