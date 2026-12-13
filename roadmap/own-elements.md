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

- [x] 🧭 **A children-layout hook** — done 2026-12-22. A container that measures and arranges its
      children by a rule the **app** supplies: `Arranger` in `foundation/arranger.rs`, stated on a box
      with `arrange={rule}`, executed by `layout/custom.rs`. A radial menu, a tree view or a canvas of
      positioned elements is now a layout rather than one leaf drawing everything itself.
  - The decision the item asked for: neither a fifth `LayoutRule` variant nor a `Box<dyn>` on the
    `Primitive` node, but a field on `LayoutConfig` (`arranger: Option<ArrangerRef>`). That is the
    container's own flow record, so it travels exactly as `gap` and `cols` do — through the style, the
    dynamic-layout fold and the reconcile comparison — and the node kind stays untouched. `ArrangerRef`
    is a newtype over `Arc<dyn Arranger>` compared by **identity**, which is the right answer anyway: a
    different rule *is* a different arrangement, and a value comparison would freeze a stateful one.
  - What the app is handed: `Room` (the content box, `INFINITY` where unbounded) and `ChildBox` per
    child (its measured size, margins excluded, plus the margins). What it answers: `arrange` (one rect
    per child) and `measure` (the size the container asks for when its author stated none; the default
    is the children's bounding box).
  - Three questions the pass had to answer, and the answers it gives: children are measured under the
    *offer* rather than a rect the rule has not chosen yet, so a `fill` child reports what it would
    take; a returned rect is a slot, so `w`/`h`/`min-*`/`max-*` still clamp the child; and a short rect
    list places the unnamed children empty rather than panicking, which is how a rule shows a subset.
  - Two rules that follow from ownership: `arrange=` **replaces** the flow vocabulary on that box
    (`gap`, `justify`, `items`, `cols`, `rows`, `auto-*`, `pack` have no rule to state), and the
    container's content floor becomes the widest/tallest child rather than a sum, because an arrangement
    may overlap (`layout/min_size.rs`).
  - Gate: `crates/riode/tests/custom_layout_probe.rs`, from outside the crates — six probes. Three
    children on a circle land at the trigonometry's coordinates; `Stair` places children at their
    siblings' *measured* widths (so an empty `ChildBox` would stack them all at 0); a `<row>` with
    `gap=100` and `justify="end"` still puts the children where the rule said; a container with no
    stated size takes the room its rule asks for; a rule naming one child of two leaves the other empty;
    and padding shifts the arrangement once rather than into its arithmetic.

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
