# namespace-props.md — a namespace is a prop group, and a component may own one

> **The feature.** `on:click` is not a prefix on a prop name: the attribute name splits at the colon
> into a **namespace** and a **member**, and the namespace owns the list of members it accepts. The
> engine's `on` happens to be the group schema's event list; the point of the split is that a
> component can declare its own, and a caller writes `on:click` against *that component* the same way
> it writes it against a box. The target surface:
>
> ```rust
> #[props(ns = "on")]
> struct Listener {
>     click: Option<Handler<ClickInfo>>,
>     drag: Option<Handler<DragInfo>>,
>     mouse_down: Option<Handler<PointerEvent>>,
>     …
> }
>
> #[component]
> fn MyComponent(#[expand] on: Listener) -> impl IntoElement { … }
> ```
>
> **What is already in place (2026-12-08):** `schema/namespace.rs` holds the table — `Namespace {
> name, members }`, `ON_MEMBERS`, `resolve`, `flattened`, `normalize`. `attr_method` splits a name at
> the colon and asks the table, instead of `strip_prefix("on:")` plus a string splice, so the
> resolution point a component-owned namespace will plug into exists and is the only one. The `on`
> members are declared once; a test proves the group's `on_*` property entries are exactly that list,
> and the eleven `_handled` twins are gone (the handler's return type decides propagation). The page
> work is queued in `roadmap/documentation.md`.
>
> **The design constraint that decides everything below.** A component's namespace must resolve
> through the *same* function as the engine's, and the member set must come from a declaration — a
> `#[props(ns = "…")]` struct — not from a list in the macro crate. Nothing below may add a second
> lookup path, or the engine keeps one rule and components get another.

- [ ] 🧭 **`#[props(ns = "…")]` — a props struct that declares a namespace.** An attribute macro on a
    struct marks every field as a member of the namespace and generates the resolution the macro
    crate can read at expansion: member name (kebab-normalized) → the field's type, so a `spread` of
    it into a component knows which members exist and what each one takes.
  - Why: the member list is the part `schema/namespace.rs` currently hard-codes for `on`; without a
    declaration form, every component namespace would be a match arm in the macro crate.
  - Where: a new `riode-core/macros` attribute macro, `crates/core/riode-core/src/dsl/props.rs`
    (the `ViewProps` derive lives beside it), and the registry a proc macro can consult — the same
    mechanism the element schemas use today.
  - Gate: a unit test expands a `Listener` and asserts the generated member table; a compile-fail
    probe proves a duplicate member (kebab and snake spelling of one name) is refused.
  - Needs: the settle on how a proc macro learns a *user's* struct fields at another site's
    expansion — a registry populated by the derive, or an attribute the component macro re-reads.

- [ ] 🧭 **`#[expand]` on a component argument — a namespace handed to a component.** A component
    argument marked `#[expand]` takes the whole namespace at the call site: `on:click={…}` on
    `<MyComponent>` routes to that member without the component listing a prop per event.
  - Why: this is the entire payoff. A component that wraps a pressable surface must not re-declare
    eleven event props to forward what it already owns.
  - Where: `crates/core/riode-core/macros/src/engine/ast.rs` (component attribute lowering), the
    `component` macro's argument parsing, and `schema/namespace.rs` for the resolve call.
  - Gate: a component with `#[expand] on: Listener` receives `on:click` from a `view!` and its
    handler fires; an undeclared member is a build error naming the members the struct declares.
  - Needs: the previous item.

- [ ] 🧭 **The element's `on` namespace is one `Listener`, not eleven table rows.**
    `GROUP_PROPERTIES`' eleven `on_*` entries become a `Listener`-shaped declaration the schema
    reads, so the engine's own namespace is expressed in the same form a component's is.
  - Why: today the same list exists twice — `ON_MEMBERS` in `schema/namespace.rs` and the property
    table — held together by a test. A test is a good gate but a worse single source of truth.
  - Where: `crates/core/riode-elements/macros/src/schema/group.rs`,
    `crates/core/riode-elements/src/group/handlers.rs`.
  - Gate: `GROUP_PROPERTIES` carries no `on_*` row; the drift test is deleted because there is
    nothing left to drift; `event_name_probe.rs` and `handler_propagation_probe.rs` still pass.
  - Needs: the first two items — it is the same mechanism applied to the engine's own namespace.

- [ ] 🧭 **A namespaced attribute the namespace does not own is a build error that names the members.**
    Today an unknown member flattens to `on_<member>` and the element reports an unknown property,
    which names the flattened spelling and not the namespace it came from.
  - Why: the error is the documentation for a namespace nobody can enumerate from the call site —
    `on:clik` should say `on:click`, `on:pointer-down`, … and stop.
  - Where: `schema/namespace.rs` (`resolve` grows the failing case) and the dispatch in
    `engine/generic.rs`, which owns the message shape today.
  - Gate: a compile-fail probe pins the message, including the member list, for an unknown member of
    a known namespace and for a namespace that exists nowhere.
