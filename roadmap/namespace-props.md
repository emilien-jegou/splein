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
> **What the tree already gives us (read 2026-12-08, before starting):** a component argument
> already has a wholesale form — `#[expand]` takes a **bundle** struct, `Props::builder().__bundle(f)`
> collects into it, and `props.rs::attr_dispatch` emits a `{Component}_attr!` macro with three
> relevant arms: `__spread = $v` (`__bundle(|p| v.gather_into(p))`), `$key = $v` (routed to
> `{Type}_attrs!($key = $v, syntax = …)`, the derive-emitted per-bundle dispatcher), and a catch-all
> that is a `compile_error!`. Each `*_attr!` is `#[macro_export]`ed and `pub(crate) use`d, so it
> expands **in the component's own module**, where the argument's type and its generated macro are in
> scope. That is the seam this feature lives in: the call site does not need to know a namespace's
> members, because the member is resolved inside the component's `*_attr!` expansion.
>
> **So the shape is: a namespace is a bundle whose dispatch is keyed by `namespace:member` instead of
> by `key`.** `#[props(default_namespace = "on")] struct Listener { click, drag, … }` emits the bundle the
> `#[expand]` path already consumes plus `NS_NAME`/`NS_MEMBERS` and a member-keyed dispatcher;
> `#[expand] on: Listener` (with `#[expand(ns = "onv2")] on: Listener` renaming the namespace at the
> component) tells `attr_dispatch` to emit the `on_click`-style arms as `ns_member` arms.
>
> **One convention to keep (owner's call 2026-12-08).** The *argument* is written `on: Listener` — the
> namespace is the argument's name, and `#[props(ns = …)]` declares which namespace its members
> belong to. When the two disagree the `#[expand(ns = …)]` spelling wins at the call site, which is the
> rename: one `Listener` type can be served under `on` on one component and `onv2` on another.

> **The settled spelling (owner's call 2026-12-08).** One argument form, one word: `#[expand]` means
> "this argument takes the record whole", and whether the record also answers to a namespace is the
> record's own business — `#[props(default_namespace = "on")]` on the type declares the default,
> `#[expand(ns = "onv2")]` on the argument overrides it for that component. There is no
> `#[namespace]` argument form: a `Paint` bundle and a `Listener` namespace are expanded the same way
> and differ only in whether a namespace was declared. The declaration is inert until an `#[expand]`
> argument of that type exists, which is what makes it a default rather than a switch.

> **The design constraint that decides everything below.** A component's namespace must resolve
> through the *same* function as the engine's, and the member set must come from a declaration — a
> `#[props(ns = "…")]` struct — not from a list in the macro crate. Nothing below may add a second
> lookup path, or the engine keeps one rule and components get another.

- [ ] 🧭 **`#[props(ns = "…")]` — a props struct that declares a namespace.** An attribute macro on a
    struct marks every field as a member of the namespace and generates, in one shot: `NS_NAME`, the
    kebab-normalized `NS_MEMBERS` list, the bundle impl the `#[expand]` path already calls
    (`gather_into`, `__bundle`), and a **member-keyed** dispatcher
    (`Listener_member!(click, $b, $v)` → `$b.click($v)`) whose last arm is a `compile_error!` naming
    the members. The last arm is what makes a typo a build error with the member list in it.
  - Why: the member list is the part `schema/namespace.rs` currently hard-codes for `on`; without a
    declaration form, every component namespace would be a match arm in the macro crate.
  - Where: a new `riode-core/macros` attribute macro, `crates/core/riode-core/src/dsl/props.rs`
    (the `ViewProps` derive lives beside it), and the registry a proc macro can consult — the same
    mechanism the element schemas use today.
  - Gate: a unit test expands a `Listener` and asserts the generated member table; a compile-fail
    probe proves a duplicate member (kebab and snake spelling of one name) is refused.
  - Needs: the settle on how a proc macro learns a *user's* struct fields at another site's
    expansion — a registry populated by the derive, or an attribute the component macro re-reads.

- [ ] 🧭 **`#[expand]` on a component argument — a namespace handed to a component, renamable.**
    `fn Card(#[expand] on: Listener)` takes the whole namespace at the call site, and
    `#[expand(ns = "onv2")] on: Listener` serves the same type under a different namespace on that
    component. The parsing lives in `strip_prop_attrs`/`parse_scope_arg`'s neighbourhood
    (`crates/core/riode-core/macros/src/lib.rs:39`, `scope_args.rs`), the routing in
    `engine/props.rs::attr_dispatch` — a namespaced call-site attribute must reach it as
    `ns_member` rather than as the flattened `on_member` `attr_method` yields today.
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
