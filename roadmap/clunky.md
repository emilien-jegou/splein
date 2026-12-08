# clunky.md — the DSL and external API, as a reader meets it

What a person writing an app hits: spellings that mislead, capabilities the framework should have and
does not, and errors that name the wrong thing. Each item is small enough to land alone; the ones
marked `[PENDING]` need the owner's call before they can be written.

The axes half of the DSL has its own file: `axe.md` (root, under review 2026-12-16). Items here that
depend on it say so under `Needs`.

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

  ```rust
  // before — a value, captured at build
  fn Card(label: String, w: f32) -> impl IntoElement;
  // after — a binding, or a value, from one signature
  fn Card(label: Prop<String>, w: Prop<f32>) -> impl IntoElement {
      view! { <g w={w}>{label}</g> }
  }
  ```

- [ ] 🐛 **`Paint` and `Fill` are nameable, and `Solid` is renamed** — `fill` takes `IntoPropValue<Paint>`
  while the prelude exports `Solid`, which is the engine's selection fallback pass, not a paint; the two
  names a paint actually has are unreachable from `riode::`.
  - Why: `fill={Solid::new(0x1C1C22)}` reads correctly and is refused, and two documentation pages teach
    `Fill::solid(…)`, which cannot be named at all.
  - Where: `riode-facade/src/prelude.rs`, `riode-core/src/foundation/authoring.rs`.
  - Gate: `fill={…}` accepts every paint source with the prelude alone; no page teaches an unnameable path.

  ```rust
  // before
  <g fill="linear-gradient(90deg, #fff, #000)" />   // the only spelling
  <g fill={Solid::new(0x1C1C22)} />                  // `Solid` is a selection pass — refused
  // after
  <g fill={Paint::solid(0x1C1C22)} />                // Paint is in the prelude
  ```

- [ ] 🐛 **A `{expr}` child of `<text>` accepts anything `Display`** — the leaf's child slot requires
  exactly `String`, while the container's `IntoSplice` already takes numbers, `bool`, `Option`,
  `Prop<String>` and `Signal<T: Display>`.
  - Why: nine documentation pages wrote a signal or an `Option` and got "expected `String`"; the error
    pushes readers toward the `<text>` wrapper the passthrough exists to remove.
  - Where: `riode-elements/src/text/leaf.rs`, `text/props.rs`.
  - Gate: `<text>{option}</text>` and `<text>{count}</text>` compile and update.

- [ ] 🐛 **The grammar macros resolve the primitives crate through `runtime_paths`** — `shorthand.rs` and
  the prop-macros value parsers emit `::riode_primitives::…` directly, so the facade's `__primitives`
  re-export has no user and every app must depend on `riode-primitives` to write a literal paint.
  - Why: an app that depends on `riode` alone cannot compile `fill="#fff"`; `examples/demo1` carries the
    extra dependency as a workaround.
  - Where: `riode-elements/macros/src/engine/shorthand.rs:114`,
    `prop-macros/src/primitives/value_parser/{paint,geometry}.rs`.
  - Gate: a fixture crate depending only on `riode` compiles `fill="#fff" stroke="1 #fff" shape="squircle 12"`.

- [ ] 🐛 **Two diagnostics name the wrong thing** — the `<span>` message lists four of the six attributes
  `SPAN_ATTRS` accepts (`on:click` and `selection` are missing), and the `<for>` message says "style the
  parent `<Group>`", a tag that does not exist.
  - Why: both are the only place a reader learns the rule, and both are wrong.
  - Where: `engine/generic.rs` (`append_paragraph`), `engine/for_node.rs`.
  - Gate: the messages list the accepted set and name `<g>`/`<col>`/`<row>`.

- [ ] 🐛 **The prelude carries every hook and one `computed`** — `use_clipboard` and `use_window_size` are
  public and absent, and `computed` is exported twice (the macro and the function) so one word means two
  types.
  - Why: every other hook rides the prelude; these two need a module path, and the duplicated name is
    what makes `computed`/`map` look interchangeable.
  - Where: `riode-core/src/prelude.rs`, `reactive/mod.rs`.
  - Gate: a prelude-only test calls both hooks; `computed` has one documented meaning.

- [ ] 🐛 **A conditional write reaches a component prop** — `if @x { p=v }` on a component tag packs into a
  `PropsWhen` bag applied to the box, so a required prop panics and an optional one stays `None`.
  - Why: the spelling promises `Some("hi")` and delivers a panic or silence.
  - Where: `engine/component_arms.rs`, `riode-core/macros/src/engine/props.rs` (`takes`), `dsl/props_when.rs`.
  - Gate: `<Comp if @x { optional_prop="hi" } />` yields `Some("hi")` when true and `None` when false;
    a required prop written only conditionally is a compile error.
  - Needs: `axe.md` §6.4 (the same lowering change).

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

- [PENDING] 🐛 **`@name`'s publish is either wired or deleted** — `@name={expr}` is a working header-local
  binding, and it also pushes an `ExposedAttribute` into `GroupDef.exposed_attributes`, a vector with no
  reader (`read::<T>()` has no caller).
  - Why: a publish with a name, a boxed closure and a typed read door and no consumer reads as the
    child→parent channel, which is the question every newcomer asks.
  - Where: `riode-core/src/dsl/view_prop.rs`, `group_def.rs`, `engine/generic.rs` (`.expose` emission).
  - Gate: `grep exposed_attributes` empty (delete) or a test where a parent reads a child's value (wire).
  - Needs: owner's call; `axe.md` §6.5 argues delete-now.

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

- [ ] 🧭 **`ScrollView`'s own props spell `w`/`h`** — its builder uses `width`/`height` where every element
  uses `w`/`h`, in one line of any page that shows both.
  - Where: `riode-elements/src/scroll`.
  - Gate: the page's snippet shows the same letters on both.
