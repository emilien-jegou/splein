// Responsibility: `__contract` — every path generated code names, in one place.

// The macros cannot spell a user's imports: `#[component]` and the element
// macros emit absolute paths into whichever runtime they resolved, so those
// names are a *contract*, not a suggestion. Routing them through the prelude
// made that contract indistinguishable from the authoring namespace — a type
// could enter an app author's glob by being needed by generated code
// (`roadmap/audit.md` H4).
//
// This module is that contract's single address. It is `#[doc(hidden)]` because
// nothing here is meant to be written by hand, and it is deliberately small:
// every name below is emitted by a macro in `riode-core/macros` or
// `riode-elements/macros`, and a name that is not emitted does not belong here.
// Renaming or moving one is a macro-version change, which is why the module is
// documented as unstable rather than as API.

/// The unstable macro contract: the paths generated code emits.
///
/// **Not API.** Every item is reachable because a macro expansion names it;
/// nothing here is promised to a hand-written call site, and items are added and
/// removed with the macros that emit them.
///
/// | Path | Emitted by |
/// | :--- | :--- |
/// | `Element` | every `<tag>` builder's return type, and `Element::with_key` for a keyed child |
/// | `IntoElement`, `IntoSplice` | a child expression's lowering (`into_element`, `splice_into`) |
/// | `ChildSegment`, `flatten_segments` | a box's child list, static and dynamic segments alike |
/// | `view_child` | an `<if>`/`<for>` arm's child slot |
/// | `presence_wrap`, `PresenceMode` | a `<transition>`'s exit bookkeeping |
/// | `component_scope_named` | `#[component]`'s body wrapper |
/// | `Margin`, `Sizing` | the surface-setter table (`m`/`mx`/…/`w`/`h`) |
/// | `Propagation` | a handled event setter (`on:click` returning `Propagation`) |
/// | `ClickInfo`, `DragInfo`, `HoverInfo`, `KeyEvent`, `PointerEvent`, `WheelInfo` | the typed event setters, which bound a closure's parameter |
#[doc(hidden)]
pub mod __contract {
    pub use crate::dsl::presence::{presence_wrap, PresenceMode};
    pub use crate::dsl::{
        component_scope_named, flatten_segments, view_child, ChildSegment, Element, IntoElement,
        IntoSplice,
    };
    pub use crate::foundation::authoring::{Margin, Sizing};
    pub use crate::input::{
        ClickInfo, DragInfo, HoverInfo, KeyEvent, PointerEvent, Propagation, WheelInfo,
    };
}
