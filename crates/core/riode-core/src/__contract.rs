// Responsibility: `__contract` — every path generated code names, in one place.

//! The unstable macro contract: the paths a `view!` or `#[component]` expansion emits.
//!
//! The macros cannot spell a caller's imports, so they emit absolute paths into whichever
//! runtime they resolved, and those names are a *contract* rather than a suggestion.
//! Routing them through the prelude made that contract indistinguishable from the
//! authoring namespace — a type could enter every app author's glob by being needed by
//! generated code (`roadmap/audit.md` H4). This module is the contract's single address.
//!
//! **Not API.** Nothing here is promised to a hand-written call site, and the module is
//! `#[doc(hidden)]` for that reason. Every name is emitted by a macro in
//! `riode-core/macros` or `riode-primitives/macros`; a name no expansion emits does not
//! belong here.
//!
//! | Path | Emitted by |
//! | :--- | :--- |
//! | `Element` | every `<tag>` builder's return type, and `Element::with_key` for a keyed child |
//! | `IntoElement`, `IntoSplice` | a child expression's lowering (`into_element`, `splice_into`) |
//! | `ChildSegment`, `flatten_segments` | a box's child list, static and dynamic segments alike |
//! | `view_child` | an `<if>`/`<for>` arm's child slot |
//! | `presence_wrap`, `PresenceMode` | a `<transition>`'s exit bookkeeping |
//! | `component_scope_named` | `#[component]`'s body wrapper, which hands it the props type's `MANIFEST` |
//! | `ContextualElement` | a `#[context]` component's `build()`, whose body waits for the node |
//! | `Margin`, `Sizing` | the surface-setter table (`m`/`mx`/…/`w`/`h`) |
//! | `Propagation` | a handled event setter (`on:click` returning `Propagation`) |
//! | `ClickInfo`, `DragInfo`, `HoverInfo`, `KeyEvent`, `PointerEvent`, `WheelInfo` | the typed event setters, which bound a closure's parameter |
//!
//! # Versioning
//!
//! A hot-reloaded image can be built against a different framework version than the one
//! that loads it, so the discipline is explicit:
//!
//! - **Append-only.** A name may be added; nothing here is removed or renamed while the
//!   module is called `__contract`.
//! - **A removal is a new module.** Taking a name out ships `__contract_v2` beside this
//!   one, and a new expansion emits `v2` — so an image built against the old set fails to
//!   resolve instead of silently binding to something that now means less.
//! - **Never curated.** The facade's enumerated surface does not re-export this module
//!   under a friendly name: `riode::__contract::Element` exists for an expansion, not for
//!   a call site.

// The child and scope paths `view!` and `#[component]` write into.
pub use crate::dsl::component_manifest::ComponentArg;
pub use crate::dsl::presence::{presence_wrap, PresenceMode};
pub use crate::dsl::{
    component_scope_named, component_scope_named_in, flatten_segments, view_child, ChildSegment,
    ContextualElement, Element,
    IntoElement, IntoSplice,
};
// The surface-setter vocabulary: a `w`, `h` or `m` setter names its own types.
pub use crate::foundation::authoring::{Margin, Sizing};
// The typed event setters, which bound a closure's parameter and its return value.
pub use crate::input::{ClickInfo, DragInfo, HoverInfo, KeyEvent, PointerEvent, Propagation,
    WheelInfo};
