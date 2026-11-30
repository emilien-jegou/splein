// Responsibility: The input controller: the focus signals, the tab walk's entry points, and the root key handler.
//
// One controller per runtime, created once at the app root and handed down — the same shape as
// `use_scroll()` handing a `ScrollHandle` to a scroll view. It is not ambient because a riode
// component body cannot read a context eagerly (`reactive::context`), and inventing a global to
// work around that would cost test isolation and multi-window.

use crate::defaults;
use crate::focus::{Entry, FocusMode};
use crate::key_dispatch::{KeyDispatcher, Outcome};
use crate::keymap::{Keymap, ScopeId};
use crate::reveal::RevealQueue;
use crate::roving::Roving;
use crate::scope::ScopeStack;
use crate::tab_order::Registry;
use riode_core::dsl::element_ref::ElementRef;
use riode_elements::scroll::ScrollHandle;
use crate::theme::FocusTheme;
use riode_core::foundation::Key;
use riode_core::input::handlers::Propagation;
use riode_core::input::keyboard::{KeyCode, KeyEvent};
use riode_core::reactive::hooks::{use_effect_post_layout, use_signal_keyed};
use riode_core::reactive::{use_signal, Signal};
use std::cell::{Cell, RefCell, RefMut};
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
    pub(crate) focused: Signal<Option<Key>>,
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
    let focused = use_signal::<Option<Key>>(None);
    let mode = use_signal(FocusMode::Pointer);
    let revision = use_signal(0u64);
    let theme = use_signal(FocusTheme::default());
    let active = use_signal(true);
    let controller = match cell.get() {
        Some(existing) => existing,
        None => {
            let fresh = Rc::new(InputController {
                order: Registry::default(),
                focused,
                mode,
                revision,
                reveal: RevealQueue::default(),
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
        use_effect_post_layout(move |dt| controller.frame(dt));
    }
    controller
}

impl InputController {
    /// The key of the control that owns focus, if any.
    pub fn focused(&self) -> Option<Key> {
        self.focused.get()
    }

    /// Whether the control with this key owns focus.
    pub fn is_focused(&self, key: &Key) -> bool {
        self.focused.get().as_ref() == Some(key)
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

    /// Moves focus to a registered stop. Returns false when the key is not a live stop.
    pub fn focus(&self, key: &Key) -> bool {
        if !self.order.contains(key) {
            return false;
        }
        self.commit(Some(key.clone()), None);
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
    pub fn focus_roving(&self, roving: &Roving, keys: &[Key], forward: bool) -> bool {
        if keys.is_empty() {
            return false;
        }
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
        keys.get(nominal).map(|key| self.focus(key)).unwrap_or(false)
    }

    /// Runs the focused control's activation (Enter, Space).
    pub fn activate(&self) -> bool {
        let Some(key) = self.focused.get() else {
            return false;
        };
        let Some(entry) = self.order.entry(&key) else {
            return false;
        };
        let Some(on_activate) = entry.on_activate.as_ref() else {
            return false;
        };
        let activate = Rc::clone(on_activate);
        activate();
        true
    }

    /// Registers a stop. Called by the [`Focusable`](crate::Focusable) wrapper.
    ///
    /// Crate-private for now: handing out the entry type would freeze its shape before the
    /// scopes and roving phases settle it. Apps register through the wrapper.
    pub(crate) fn register(&self, entry: Entry) {
        self.order.register(entry);
    }

    /// Removes a stop, keeping its position for a rebuild that re-registers it.
    pub(crate) fn unregister(&self, key: &Key) {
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

    /// The key table, for introspection — menus, tooltips and a command palette read this rather
    /// than a second list of shortcuts.
    pub fn keymap(&self) -> std::cell::Ref<'_, Keymap> {
        self.keymap.borrow()
    }

    /// The key table, for binding. Call at build time: a handler that rebinds while an event is
    /// being dispatched would find the table already borrowed.
    pub fn keymap_mut(&self) -> RefMut<'_, Keymap> {
        self.keymap.borrow_mut()
    }

    /// The sequence state — pending prefix, typing suppression, repeat clock.
    pub fn dispatcher(&self) -> &KeyDispatcher {
        &self.dispatcher
    }

    /// The root key handler: the keymap first, and only then the engine's own chains.
    ///
    /// Attach it once with `.on_key_handled(...)` on the root element. A press the table claims is
    /// `Stop`ped; everything else bubbles, so a focused text run still gets its arrows and a
    /// viewport still gets its PageUp.
    pub fn key_handler(self: &Rc<Self>) -> impl Fn(&KeyEvent) -> Propagation + 'static {
        let this = Rc::clone(self);
        move |key: &KeyEvent| this.handle_key(key)
    }

    fn handle_key(&self, key: &KeyEvent) -> Propagation {
        let scopes = self.scopes.borrow().ids();
        let outcome = {
            let keymap = self.keymap.borrow();
            self.dispatcher.dispatch(&keymap, key, &scopes)
        };
        match outcome {
            Outcome::Handled => Propagation::Stop,
            Outcome::Ignored => {
                // An unclaimed press still says how the user is driving: typing into a text run or
                // arrowing around a focused control is keyboard use, and the ring has to appear even
                // though no binding claimed the key.
                if self.focused.get().is_some() && signals_keyboard(key) {
                    self.set_mode(Some(FocusMode::Keyboard));
                }
                Propagation::Bubble
            }
        }
    }

    /// One frame of client state: the sequence clock, a deferred autofocus, then any reveal still
    /// settling.
    pub(crate) fn frame(&self, dt: f32) {
        self.dispatcher.tick(f64::from(dt) * 1000.0);
        self.resolve_autofocus();
        self.reveal.resolve(&self.order);
    }


    /// Makes reveals jump instead of gliding, and answers [`prefers_reduced_motion`] for every
    /// view that asks.
    pub fn set_reduced_motion(&self, reduced: bool) {
        crate::motion::set_prefers_reduced_motion(reduced);
        self.reveal.set_reduced_motion(reduced);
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
            self.order.step(current.as_ref(), forward, |entry| {
                entry.is_reachable() && trap.is_none_or(|scope| entry.scope == Some(scope))
            })
        };
        let Some(entry) = next else {
            return false;
        };
        self.commit(Some(entry.key), Some(FocusMode::Keyboard));
        true
    }

    fn commit(&self, next: Option<Key>, mode: Option<FocusMode>) {
        let changed = self.focused.get() != next;
        self.focused.set_if_changed(next.clone());
        self.set_mode(mode);
        if !changed {
            return;
        }
        self.revision.set(self.revision.get().wrapping_add(1));
        // A focus move asks for a reveal; the next post-layout pass does the measuring.
        if let Some(key) = next {
            self.reveal.request(key);
        }
    }
}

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
