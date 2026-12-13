# own-elements.md — an element an application defines, and the layout it still cannot own

**What landed (2026-12-21).** An app can write its own leaf: `#[derive(LeafElement)]` with
`#[leaf_element(core = riode)]` turns a `PrimitiveShape` plus a config struct into a `PrimitiveDef`,
which the app places as an interpolated element (`view! { <row>{ spark::build() }</row> }`). The leaf
measures itself (`measure -> IntrinsicSize`) and paints itself (`paint -> SceneCommand`s into the box
the solver gave it). The door is proven from *outside* the crates that define it:
`crates/riode/tests/custom_leaf_probe.rs` is an application — one `use riode::prelude::*;`, nothing
from `riode_primitives` or `riode_core` — and its four probes assert the derive is exported, the
generated plumbing names only public items, `measure` decides the box, and `paint` reaches the scene
positioned in that box. `72Primitives.mdx` teaches it under "Your own leaf".

What that door is *not* is a layout door. Three facts bound it, and they are the work below:

- **A leaf has no children.** This tree has no node kind that both holds children and decides their
  positions, so "free-form layout" today means "the app draws its own shapes", not "the app places
  elements".
- **The tag vocabulary is closed.** An app's element enters as a *value*, never as `<spark>`. That is
  a deliberate ceiling — an open vocabulary would make the macro's namespace a runtime question — but
  it means an app's elements do not appear in completion, hover or the inventories.
- **The derive is one free function per module.** `build()` is emitted free because that is what the
  `view!` lowering calls for a built-in tag, so two leaves in one module collide.

## p1

- [ ] 🧭 **A children-layout hook** — the missing node kind: a container that measures and arranges
      its children by a rule the *app* supplies, so a radial menu, a tree view or a canvas of
      positioned elements is expressible as a layout and not as one big leaf that draws everything.
  - Why: every app-defined layout in `missing-features.md` §4 is this one absence. Today the
    workaround is a leaf that re-implements text, interaction and accessibility for its children,
    which is not a workaround but a second UI toolkit.
  - Where: a trait beside `LayoutRule` in `crates/core/riode-core/src/layout/` — `fn arrange(children:
    &[SolvedBox], area: ResolvedRect) -> Vec<ResolvedRect>` plus `fn measure(...) -> IntrinsicSize` —
    and a `Primitive` variant that carries it. The arranger is the app's; the solver still owns the
    passes, the dependency order and the diagnostics.
  - Gate: a probe in `crates/riode/tests/` arranges three children on a circle and asserts their
    resolved rects; a second arranges them at coordinates it computes from their intrinsic sizes.
  - Needs: a decision on whether the hook is a fifth `LayoutRule` variant or a `Box<dyn>` on the node,
    because `Primitive` is `PartialEq` and a boxed trait is not.

- [ ] 🧱 **The derive's ergonomics** — `build()` becomes an associated function (`SparkElement::build()`
      or `Spark::build()`), and the generated child-element fields get fluent setters the way the
      built-in tags have.
  - Why: the free function makes "one leaf per module" a rule an author discovers by compiler error,
    and plain public fields make an app's element configure differently from every shipped one.
  - Where: `crates/primitives/macro-support/src/` — the `LeafElement` derive.
  - Gate: two leaves in one module compile; a leaf configured with `spark::build().bars(..).gap(2.0)`
    compiles; the existing probe keeps passing with the new spelling.

## p3 — decided, recorded

- **A leaf paints; it does not lay out.** The distinction is what keeps the default mode honest: an
  app that wants custom geometry is writing a *renderer* for content the framework does not model
  (a chart's bars, a graph's edges), not a competing flexbox.
- **Custom elements do not get tags.** Completion, hover and the two committed inventories stay a
  closed, checkable list. An app's own components are `roadmap/editor.md`'s p1 for the same reason —
  the vocabulary would have to be read out of the app's own build, which is a different tool.
- **Nothing about the door is crate-private.** The probe is an integration test precisely so that
  "exported" is a compile-time fact rather than a reading of `pub use` lines.
