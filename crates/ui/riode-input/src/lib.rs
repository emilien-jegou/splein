// Responsibility: The client-side input layer — focus ownership, tab order, and what a focused control does with a key.
//
// Nothing here is an engine feature. A tab stop is a key, a policy and an `ElementRef`; focus is a
// signal; the only thing this layer asks of the engine is that a key with no focus owner still
// rises from the root, which the engine now does. Install it once:
//
// ```ignore
// let input = riode_input::use_input();
// riode::g()
//     .on_key(input.key_handler())
//     .children(riode::view! { <Focusable input={input.clone()} name="save">{"Save"}</Focusable> })
// ```
//
// The DSL is *named*, not re-exported: an app that wants `g`, `GroupElement` or `view!` gets them
// from `riode`, so it has one version pin and one place where the surface is defined. Re-exporting
// them here made every consumer of focus handling depend on two upstream crates it never chose, and
// a crate whose surface is "the focus layer" has no business also being a second door to the DSL.
// What this crate names is its own: `Focusable`, `FocusScope`, `use_input`, the keymap, the ring.

mod autoscroll;
mod binding_edit;
mod chord;
mod clock;
mod control;
mod controller;
mod defaults;
mod focus;
mod focus_scope;
mod focusable;
mod key_dispatch;
mod keymap;
mod motion;
mod reveal;
mod ring;
mod roving;
mod selection_theme;
mod scope;
mod tab_order;
mod theme;

pub use autoscroll::{drag_autoscroll, ReorderAutoscroll, MAX_STEP_SECS};
pub use chord::{parse_sequence, Chord, ChordError};
pub use clock::{Clock, ManualClock, SystemClock};
pub use control::{use_control, ControlKey, ControlRef};
pub use controller::{use_input, InputController};
pub use focus::{FocusMode, TabIndex};
pub use focus_scope::{FocusScope, FocusScopeProps};
pub use focusable::{Focusable, FocusableProps};
pub use key_dispatch::{KeyDispatcher, Outcome, DEFAULT_SEQUENCE_TIMEOUT_MS};
pub use keymap::{Action, Binding, Conflict, Keymap, ScopeId};
pub use motion::{prefers_reduced_motion, use_reduced_motion};
pub use roving::Roving;
pub use scope::{ScopeEntry, ScopePolicy, ScopeStack};
pub use ring::{ring_material, shows as ring_shows};
pub use selection_theme::SelectionTheme;
pub use theme::{FocusTheme, DEFAULT_ACCENT};
