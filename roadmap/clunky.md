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

- [ ] 🐛 **One prop slot: `IntoProp<T>` everywhere, and `IntoPropValue` deleted** — the two traits are the
  same trait written twice (29 impls against 23, both over the four handles), which is why `w` accepts a
  signal and `fill` does not; the domain conversions become the `From` impls the types already carry.
  - Why: 3 props of one inspector row need 3 spellings, and the cells that bridge a source to a slot type
    are hand-written, so `w={f32_signal}` works and `w={size_signal}` does not.
  - Where: `reactive/prop.rs`, `dsl/prop.rs`, every `GroupElement` setter, `riode-primitives` stages.
  - Gate: a test crate that depends on `riode` alone compiles every prop with a signal; `grep
    IntoPropValue` is empty.
  - Needs: item 2 (the component side) for one commit series.

  ```rust
  // before — five families, three answers
  <g w={width} min_w={width} p={pad} gap={gap} fill={bg} hit_test={ht} disabled={off} />
  //   ✓ Signal     ✗ Px         ✗ Into   ✗ Into   ✗/✓        ✗ bare     ✗ bool
  // after — one bound
  <g w={width} min_w={width} p={pad} gap={gap} fill={bg} hit_test={ht} disabled={off} />
  ```

- [ ] 🐛 **A component prop is a `Prop<T>`, so a change is visible** — the generated setters take
  `impl Into<T>` and evaluate immediately, and the body is a `FnOnce` run once, so a prop is a snapshot;
  the solver is the one the rest of the tree already uses.
  - Why: `<Card label={name} />` does not compile and `<Card w={live} />` compiles and freezes.
  - Where: `riode-core/macros/src/engine/props.rs` (setters, `takes`), `riode-core/src/dsl/component.rs`.
  - Gate: a test whose component re-reads a prop after the signal changes shows the new value.
  - Needs: item 1.

  A brace is the getter: `label={expr}` lowers to `Prop::Dynamic`, an unbraced literal to
  `Prop::Static`, so the read happens where the value is consumed and a prop line stops being a caller
  rebuild (`axes.md`, "`Prop<T>` reads, and `@name` becomes a value").

  ```rust
  // before — the read is in the caller, so the caller subscribes and the subtree is re-derived
  <Card label={format!("{}", count.get())} />   // frozen if `.get()` is missing
  // after — the read is inside the prop
  <Card label={format!("{}", count)} />         // count: Signal<i32>
  ```

- [ ] 🐛 **A `{expr}` child of `<text>` accepts anything `Display`** — the leaf's child slot requires
  exactly `String`, while the container's `IntoSplice` already takes numbers, `bool`, `Option`,
  `Prop<String>` and `Signal<T: Display>`.
  - Why: nine documentation pages wrote a signal or an `Option` and got "expected `String`"; the error
    pushes readers toward the `<text>` wrapper the passthrough exists to remove.
  - Where: `riode-elements/src/text/leaf.rs`, `text/props.rs`.
  - Gate: `<text>{option}</text>` and `<text>{count}</text>` compile and update.

- [ ] 🐛 **A primitive-owned marker resolves absolutely, not through the call site's scope** — the
  expander emits `prop::<fill>(…)` with the author's own name (`engine/generic.rs:521`), so the marker
  *type* has to be imported in every module that writes the attribute; the text path already resolves
  `#elements::text::props::#prop` for exactly this reason (`generic.rs:531`).
  - Why: `use riode::paint::props::{fill, rounded};` is an import an author cannot derive from the
    attribute they wrote, and it is the only reason app code still touches the primitives crate — the
    facade's `paint::props` namespace exists so the path is at least public. An attribute should name
    its own type.
  - Where: `riode-elements/macros/src/engine/generic.rs` (the `prop::<#prop>` arm), plus the ownership
    list it needs: which names belong to `riode_primitives::props` rather than to the element.
  - Gate: a module with no marker import compiles `<g fill=… rounded=… mask=…>`, and
    `grep "paint::props" examples` finds nothing.

  ```rust
  // before — the attribute does not compile without an import it never mentions
  use riode::paint::props::fill;
  view! { <g fill={Paint::solid(0x1C1C22)} /> }
  // after
  view! { <g fill={Paint::solid(0x1C1C22)} /> }
  ```

- [ ] 🧭 **`computed` means one thing** — the prelude exports the macro `computed!` and the function
  `computed` from `reactive`, so one word names two types (`Prop<T>` from one, and the read that
  `signal.map()` returns from the other), and neither says which a prop wants.
  - Why: it is the whole of the `computed`-vs-`map` trap; a reader has one word for the two spellings
    that a prop's bound distinguishes.
  - Where: `riode-core/src/prelude.rs:10` and `:44`, `reactive/prop.rs`.
  - Gate: the rustdoc for one of the two names says which slot takes it, or one of them is renamed.
  - Needs: item 1 (the slot that makes both spellings acceptable deletes the question).

- [ ] 🐛 **A conditional write reaches a component prop** — `if @x { p=v }` on a component tag packs into a
  `PropsWhen` bag applied to the box, so a required prop panics and an optional one stays `None`.
  - Why: the spelling promises `Some("hi")` and delivers a panic or silence.
  - Where: `engine/component_arms.rs`, `riode-core/macros/src/engine/props.rs` (`takes`), `dsl/props_when.rs`.
  - Gate: `<Comp if @x { optional_prop="hi" } />` yields `Some("hi")` when true and `None` when false;
    a required prop written only conditionally is a compile error.
  - Needs: `axes.md`'s `Prop<T>` item (the same lowering change) and its interface item.

- [ ] 🧭 **The legacy batch is deleted** (owner's call, 2026-12-16) — every survivor of an old spelling
  goes in one series, with the removal list's counts as the gate.
  - Why: `on_click` is legal forever while `material` hard-errors; `<g col>` is a second door to `<col>`;
    `source`/`graphic` are aliases nothing uses; `surface`/`underlay`/`composite`/`after_children` are
    "aliases and builder paths, untaught" that the schema still accepts as attributes, and `surface_opt`
    is a reconciler internal exposed as one.
  - Where: `macro-support/src/schema/namespace.rs` (`is_flat_member`), `schema/lib.rs` (rows),
    `engine/generic.rs` (`src`/`source`/`graphic`), 14 `on_*=` sites.
  - Gate: `grep` for each retired spelling is empty and `cargo lint` is green.

  ```rust
  // before — two doors each
  <g on_click={…} col fill="x" surface={chain} />
  <img source="./a.png" />
  // after
  <g on:click={…} />
  <col fill="x" />
  <img src="./a.png" />
  ```

- [ ] 🧭 **Attribute names are kebab, everywhere, enforced** — builtin props accept both spellings
  (`plain_method` maps `-` to `_`), named props and `@` names refuse a hyphen on one path and accept it on
  another, and only the `on:` namespace is linted.
  - Why: the schema states the kebab doctrine and applies it to 19 names out of 100; the docs teach the
    snake form everywhere, so the taught spelling and the enforced spelling disagree.
  - Where: `primitives/attr.rs` (`plain_method`, `is_prop_name`), `engine/generic.rs`, `riode-lint/src/elements.rs`.
  - Gate: a lint rule fails `max_lines=` the way it fails `on:pointer_down`; the docs' fences are renamed.
  - Needs: the rename touches ~20 names and hundreds of fences; do it after item 1 so the setters move once.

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

- [ ] 🧱 **A static prop has a spelling** — `Prop::from(100.0)` is what the axes design's examples write,
  and it does not exist: a blanket `impl<T> From<T> for Prop<T>` collides with `From<Ctx<T>>`, and
  nothing replaced it, so the honest spelling is `Prop::Static(100.0)` — the enum's own constructor,
  which is not what an app author should have to know.
  - Why: every example of `Prop::when` starts by naming a `Prop`, and the first thing an author tries is
    `Prop::from(value)`.
  - Where: `riode-core/src/reactive/prop.rs` (beside `PropDefault`).
  - Gate: `Prop::from(100.0).when(|| hovered, 320.0)` compiles in a doc example and in
    `prop_read_tests`, and no page writes `Prop::Static`.

  ```rust
  // before — the enum's constructor, in every example that needs a base value
  let w = Prop::Static(100.0).when(move || hovered.get(), 320.0);
  // after
  let w = Prop::from(100.0).when(move || hovered.get(), 320.0);
  ```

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

- [ ] 🧭 **`ScrollView`'s own props spell `w`/`h`** — its builder uses `width`/`height` where every element
  uses `w`/`h`, in one line of any page that shows both.
  - Where: `riode-elements/src/scroll`.
  - Gate: the page's snippet shows the same letters on both.
