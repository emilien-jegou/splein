// Responsibility: The controller's key surface — the table's only writers (`bind`, `unbind_in`) and
// the root handler that consults it.

use std::rc::Rc;

// A child of `controller`, so it reads the parent's fields and needs no `crate::` path at all.
use super::imports::*;
use super::*;

impl InputController {
    /// The key table, for introspection — menus, tooltips and a command palette read this rather
    /// than a second list of shortcuts.
    pub fn keymap(&self) -> std::cell::Ref<'_, Keymap> {
        self.keymap.borrow()
    }

    /// Binds a sequence spelling — `"Primary+A"`, `"Ctrl+K Ctrl+C"` — to an action label.
    ///
    /// The controller is the table's only writer (`roadmap/audit.md` H5): an earlier
    /// `keymap_mut()` handed out a `RefMut<Keymap>`, which reaches every binding, can be held across
    /// a dispatch, and skips the chord parse and the conflict check `bind` performs. This returns
    /// the one row it created, chainable through the flags `Binding` names.
    /// Fallible for the same reason the table is: an unreadable spelling is the caller's error,
    /// and nothing is installed until it is read ([`Keymap::bind`]).
    pub fn bind(
        &self,
        sequence: &str,
        action: &'static str,
        handler: impl Fn() + 'static,
    ) -> Result<BindingEdit<'_>, ChordError> {
        let index = {
            let mut keymap = self.keymap.borrow_mut();
            keymap.bind(sequence, action, handler)?;
            keymap.len().saturating_sub(1)
        };
        Ok(BindingEdit::new(&self.keymap, index))
    }

    /// Removes every binding of `action` filed under `scope`. A scope that added one on mount calls
    /// this on unmount, so a closed dialog's `Escape` cannot outlive it.
    pub fn unbind_in(&self, action: &str, scope: ScopeId) -> bool {
        self.keymap.borrow_mut().unbind_in(action, scope)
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

}
