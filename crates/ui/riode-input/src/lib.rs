// Responsibility: The client-side input layer — focus ownership, tab order, and what a focused control does with a key.
//
// Nothing here is an engine feature. A tab stop is a key, a policy and an `ElementRef`; focus is a
// signal; the only thing this layer asks of the engine is that a key with no focus owner still
// rises from the root, which the engine now does. Install it once:
//
// ```ignore
// let input = riode_input::use_input();
// g()
//     .on_key_handled(input.key_handler())
//     .children(view! { <Focusable input={input.clone()} name="save">{"Save"}</Focusable> })
// ```

// `#[component]` expansions emit absolute `::riode::` paths, so this crate answers to that name
// from inside itself — the same trick `riode-core` and `riode-elements` use.
extern crate self as riode;

pub use riode_core::dsl;
pub use riode_core::foundation;
pub use riode_core::input;
pub use riode_core::internal;
pub use riode_core::prelude;
pub use riode_core::reactive;
pub use riode_elements::{g, group, GroupElement};
pub use riode_elements_macros::view;

mod autoscroll;
mod chord;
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

pub use autoscroll::{drag_autoscroll, overshoot, velocity, EDGE_BAND, FLOOR, MAX_STEP_SECS, RAMP};
pub use chord::{parse_sequence, Chord, ChordError};
pub use controller::{use_input, InputController};
pub use focus::{FocusMode, TabIndex};
pub use focus_scope::{FocusScope, FocusScopeProps};
pub use focusable::{Focusable, FocusableProps};
pub use key_dispatch::{KeyDispatcher, Outcome, DEFAULT_SEQUENCE_TIMEOUT_MS};
pub use keymap::{Action, Binding, Conflict, Keymap, ScopeId};
pub use motion::{prefers_reduced_motion, set_prefers_reduced_motion, use_reduced_motion};
pub use roving::Roving;
pub use scope::{ScopeEntry, ScopePolicy, ScopeStack};
pub use ring::{ring_material, shows as ring_shows};
pub use selection_theme::SelectionTheme;
pub use theme::{FocusTheme, DEFAULT_ACCENT};
