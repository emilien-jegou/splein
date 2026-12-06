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
/// | `Margin`, `Sizing` | the surface-setter table (`m`/`mx`/…/`w`/`h`) |
/// | `Propagation` | a handled event setter (`on:click` returning `Propagation`) |
/// | `ClickInfo`, `DragInfo`, `HoverInfo`, `KeyEvent`, `PointerEvent`, `WheelInfo` | the typed event setters, which bound a closure's parameter |
#[doc(hidden)]
pub mod __contract {
    pub use crate::foundation::authoring::{Margin, Sizing};
    pub use crate::input::{
        ClickInfo, DragInfo, HoverInfo, KeyEvent, PointerEvent, Propagation, WheelInfo,
    };
}
