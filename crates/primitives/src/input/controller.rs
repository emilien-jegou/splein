// Responsibility: The input controller: the focus signals, the tab walk's entry points, and the root key handler.
//
// One controller per runtime, created once at the app root and handed down — the same shape as
// `use_scroll()` handing a `ScrollHandle` to a scroll view. It is not ambient because a riode
// component body cannot read a context eagerly (`reactive::context`), and inventing a global to
// work around that would cost test isolation and multi-window.

mod keys;

/// The pieces the key surface names but the controller itself does not.
mod imports {
    pub(super) use super::super::binding_edit::BindingEdit;
    pub(super) use super::super::chord::ChordError;
    pub(super) use super::super::key_dispatch::Outcome;
    pub(super) use riode_core::input::handlers::Propagation;
    pub(super) use riode_core::input::keyboard::KeyEvent;
}

use super::super::scroll::ScrollHandle;
use super::control::ControlKey;
use super::defaults;
use super::focus::{Entry, FocusMode};
use super::key_dispatch::KeyDispatcher;
use super::keymap::{Keymap, ScopeId};
use super::reveal::RevealQueue;
use super::roving::Roving;
use super::scope::ScopeStack;
use super::tab_order::Registry;
use super::theme::FocusTheme;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::input::keyboard::{KeyCode, KeyEvent};
use riode_core::reactive::hooks::{use_effect_post_layout, use_signal_keyed};
use riode_core::reactive::{use_signal, Signal};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The hook key the root component recalls its controller under.
const CONTROLLER_KEY: &str = "riode::input::controller";

/// How many frames an autofocus may wait for its scope's stops to register.
///
/// Two is enough for the build that pushed the scope plus one layout pass; unbounded would let a
/// scope with no stops grab focus minutes later.
pub(crate) const AUTOFOCUS_FRAMES: u8 = 2;

/// Client-side focus state and the registry behind it.
pub struct InputController {
    pub(crate) order: Registry,
    /// Crate-visible so the scope and reveal modules can consult it without a getter round-trip.
    pub(crate) focused: Signal<Option<ControlKey>>,
    mode: Signal<FocusMode>,
    revision: Signal<u64>,
    /// The stop still waiting to be scrolled into view.
    reveal: RevealQueue,
    /// The key table, including the defaults. Data: an app mutates it at build time, never mid-dispatch.
    keymap: RefCell<Keymap>,
    /// The sequence conversation, and the typing-suppression flag.
    dispatcher: KeyDispatcher,
    /// The scope stack, outermost first, with each scope's modality policy.
    pub(crate) scopes: RefCell<ScopeStack>,
    /// A scope whose autofocus has not landed yet, with the frames left to try.
    pub(crate) pending_autofocus: Cell<Option<(ScopeId, u8)>>,
    /// The appearance theme. A signal, because the ring reads it inside a per-frame computation.
    theme: Signal<FocusTheme>,
    /// Whether this window has the OS keyboard focus.
    active: Signal<bool>,
}

/// Creates (or recalls) the controller for this runtime.
///
/// Call once, in the root component. The root is built with `Cx::enter_keyed("root")`, so the
/// recall survives a rebuild — including a hot reload — without any global state.
pub fn use_input() -> Rc<InputController> {
    let cell = use_signal_keyed::<Option<Rc<InputController>>>(CONTROLLER_KEY, None);
    // Allocated unconditionally: a hook that only runs on the first build would shift every
    // later hook's ordinal slot on the second.
    let focused = use_signal::<Option<ControlKey>>(None);
    let mode = use_signal(FocusMode::Pointer);
    let revision = use_signal(0u64);
    let theme = use_signal(FocusTheme::default());
    let active = use_signal(true);
    let controller = match cell() {
        Some(existing) => existing,
        None => {
            let fresh = Rc::new(InputController {
                order: Registry::default(),
                focused,
                mode,
                revision,
                reveal: RevealQueue::from_platform(),
                keymap: RefCell::new(Keymap::new()),
                dispatcher: KeyDispatcher::new(),
                scopes: RefCell::new(ScopeStack::new()),
                pending_autofocus: Cell::new(None),
                theme,
                active,
            });
            cell.set(Some(Rc::clone(&fresh)));
            defaults::install(&fresh);
            fresh
        }
    };
    // One post-layout pass per frame, installed by the root that owns this controller: geometry
    // and `max` are only final after layout, so this is the only place a reveal can be computed.
    {
        let controller = Rc::clone(&controller);
        use_effect_post_layout(move |_dt| controller.frame());
    }
    controller
}

impl InputController {
    /// The identity of the control that owns focus, if any.
    pub fn focused(&self) -> Option<ControlKey> {
        self.focused.get()
    }

    /// Whether this control owns focus.
    ///
    /// Identity, not a name: two controls declared `name="save"` are two controls, and focusing one
    /// leaves the other's ring down.
    pub fn is_focused(&self, key: ControlKey) -> bool {
        self.focused.get() == Some(key)
    }

    /// Which modality last moved focus.
    pub fn mode(&self) -> FocusMode {
        self.mode.get()
    }

    /// A counter bumped on every focus change, for bindings that want to re-evaluate without
    /// subscribing to the key itself.
    pub fn revision(&self) -> u64 {
        self.revision.get()
    }

    /// Registered stop count, for diagnostics.
    pub fn len(&self) -> usize {
        self.order.len()
    }

    /// Whether no stop is registered.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Moves focus to a registered stop. Returns false when the control is not a live stop.
    ///
    /// A key is minted, never spelled, so this cannot reach a control by the name it was declared
    /// under: a caller focuses the handle it holds ([`ControlRef::focus`]).
    pub fn focus(&self, key: ControlKey) -> bool {
        if !self.order.contains(key) {
            return false;
        }
        self.commit(Some(key), None);
        true
    }

    /// Clears focus.
    pub fn blur(&self) {
        if self.focused.get().is_some() {
            self.commit(None, None);
        }
    }

    /// Focuses the next stop, wrapping — what Tab does.
    pub fn focus_next(&self) -> bool {
        self.step(true)
    }

    /// Focuses the previous stop, wrapping — what Shift+Tab does.
    pub fn focus_prev(&self) -> bool {
        self.step(false)
    }

    /// Moves focus within a roving group, updating its cursor.
    ///
    /// From outside the group the cursor's stop takes focus; from inside it, focus moves one stop and
    /// the cursor follows. Returns whether focus moved, so a caller can decline the key when the
    /// group had nowhere to go.
    pub fn focus_roving(&self, roving: &Roving, keys: &[ControlKey], forward: bool) -> bool {
        if keys.is_empty() {
            return false;
        }
        // The cursor is the memory of a group, and the group can be rebuilt between two frames:
        // re-state the membership from the list in hand before reading the cursor, so the nominal
        // stop it names is always one of these keys. Without this, a cursor built for a longer
        // group answered "no focus" for a stop that simply was not in this one.
        roving.reshape(keys.len());
        let inside = self
            .focused
            .get()
            .and_then(|key| keys.iter().position(|candidate| *candidate == key));
        let index = match inside {
            Some(current) => {
                roving.set(current);
                roving.step(forward)
            }
            None => roving.active(),
        };
        let nominal = roving.set(index);
        keys.get(nominal)
            .map(|key| self.focus(*key))
            .unwrap_or(false)
    }

    /// Runs the focused control's activation (Enter, Space).
    pub fn activate(&self) -> bool {
        let Some(key) = self.focused.get() else {
            return false;
        };
        let Some(entry) = self.order.entry(key) else {
            return false;
        };
        let Some(on_activate) = entry.on_activate.as_ref() else {
            return false;
        };
        let activate = Rc::clone(on_activate);
        activate();
        true
    }

    /// Registers a stop. Called by the [`Focusable`](super::Focusable) wrapper.
    ///
    /// Crate-private for now: handing out the entry type would freeze its shape before the
    /// scopes and roving phases settle it. Apps register through the wrapper.
    pub(crate) fn register(&self, entry: Entry) {
        self.order.register(entry);
    }

    /// Removes a stop, keeping its position for a rebuild that re-registers it.
    pub(crate) fn unregister(&self, key: ControlKey) {
        self.order.unregister(key);
    }

    /// The appearance theme.
    pub fn theme(&self) -> FocusTheme {
        self.theme.get()
    }

    /// Replaces the appearance theme. The ring repaints on the next frame, not on the next focus move.
    pub fn set_theme(&self, theme: FocusTheme) {
        self.theme.set(theme);
    }

    /// Whether this window has the OS keyboard focus.
    pub fn window_active(&self) -> bool {
        self.active.get()
    }

    /// Tells the layer that the window gained or lost the OS keyboard focus.
    ///
    /// The engine knows when the window loses focus, but only the client decides what that means for
    /// its own paint — a ring in a background window would claim keystrokes it cannot receive.
    pub fn set_window_active(&self, active: bool) {
        self.active.set_if_changed(active);
    }

    /// One frame of client state: sequence expiry, a deferred autofocus, then any reveal still
    /// settling.
    ///
    /// No frame delta: the dispatcher reads its own clock (a [`Clock`](super::Clock)), so a
    /// sequence expires at the deadline rather than at whatever the frame loop accumulated.
    pub(crate) fn frame(&self) {
        self.dispatcher.tick();
        self.resolve_autofocus();
        self.reveal.resolve(&self.order);
    }

    /// Makes this window's reveals jump instead of gliding — the one writer of the preference.
    ///
    /// Two destinations, and both are necessary. This controller's reveal queue is its own state,
    /// so a second window (or a second test) can disagree about what its reveals do. The engine's
    /// copy is published because the animation primitives in `riode-primitives` are built from props:
    /// at the moment one decides whether to glide, no controller handle exists for it to ask.
    ///
    /// Nothing else writes the flag — there is no free setter — so a preference cannot be set in a
    /// way that reaches half the animations.
    pub fn set_reduced_motion(&self, reduced: bool) {
        self.reveal.set_reduced_motion(reduced);
        riode_core::foundation::set_reduced_motion(reduced);
    }

    /// Whether this controller's own reveals jump rather than glide.
    ///
    /// The per-window answer, as opposed to [`prefers_reduced_motion`](super::prefers_reduced_motion),
    /// which is the process-wide value the motion primitives read.
    pub fn prefers_reduced_motion(&self) -> bool {
        self.reveal.reduced_motion()
    }

    /// Scrolls an element into view exactly as a Tab reveal does, without moving focus.
    ///
    /// The policy is the controller's — the 8 px band, one scroller per frame, instant under
    /// reduced motion, cancelled by the next wheel — and the *scrollers* are the caller's, because
    /// which views enclose a row is knowledge the view has: a geometric search cannot tell an
    /// enclosing viewport from an adjacent one, which is the same reason `focusable` registers the
    /// chain instead of finding it.
    pub fn reveal(&self, element: &ElementRef, scrollers: &[ScrollHandle]) {
        self.reveal
            .request_element(element.clone(), scrollers.to_vec());
    }

    /// Cancels a pending reveal, for a caller that wants a scroll position left alone.
    pub fn cancel_reveal(&self) {
        self.reveal.cancel();
    }

    /// Switches the modality flag, without moving focus.
    pub fn set_mode(&self, mode: Option<FocusMode>) {
        if let Some(mode) = mode {
            self.mode.set_if_changed(mode);
        }
    }

    fn step(&self, forward: bool) -> bool {
        let trap = self.scopes.borrow().trap_scope();
        let next = {
            let current = self.focused.get();
            self.order.step(current, forward, |entry| {
                entry.is_reachable() && trap.is_none_or(|scope| entry.scope == Some(scope))
            })
        };
        let Some(entry) = next else {
            return false;
        };
        self.commit(Some(entry.key), Some(FocusMode::Keyboard));
        true
    }

    fn commit(&self, next: Option<ControlKey>, mode: Option<FocusMode>) {
        let changed = self.focused.get() != next;
        self.focused.set_if_changed(next);
        self.set_mode(mode);
        if !changed {
            return;
        }
        self.revision.set(self.revision.get().wrapping_add(1));
        // Publish into the accessibility record, which is the one place focus can be read from
        // outside this crate: a node cannot declare that it has focus (it does not know), so the
        // router that moves focus is the only thing that can say so. `next` is a `ControlKey`, and
        // the tree is indexed by `NodeId`, so the stop's bound element is the join — a stop that is
        // registered but not yet reconciled names no node and publishes `None`, which is the truth:
        // nothing on screen is focused yet.
        riode_core::a11y::publish_focus(
            next.and_then(|key| self.order.entry(key))
                .and_then(|entry| entry.node.node_id()),
        );
        // A focus move asks for a reveal; the next post-layout pass does the measuring.
        if let Some(key) = next {
            self.reveal.request(key);
        }
    }
}

#[cfg(test)]
mod tests;

/// Whether this key means the keyboard is driving, even when no binding claims it.
fn signals_keyboard(key: &KeyEvent) -> bool {
    key.code.is_printable()
        || matches!(
            key.code,
            KeyCode::Tab
                | KeyCode::Enter
                | KeyCode::Left
                | KeyCode::Right
                | KeyCode::Up
                | KeyCode::Down
                | KeyCode::Home
                | KeyCode::End
                | KeyCode::PageUp
                | KeyCode::PageDown
        )
}
