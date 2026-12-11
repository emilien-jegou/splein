// Responsibility: Focus scopes — the policy stack that makes a subtree modal, and the rules a push/pop applies to focus.
//
// A scope is app state, not tree-derived: only the app knows a dialog is open. Keeping the stack in
// the controller means a *stale* scope cannot outlive the thing it modelled — popping is one call,
// and resolution reads the stack on every event rather than caching a membership.

use super::control::ControlKey;
use super::controller::{InputController, AUTOFOCUS_FRAMES};
use super::focus::Entry;
use super::keymap::ScopeId;

/// What a scope does to focus while it is on the stack.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScopePolicy {
    /// Tab wraps inside this scope, and stops outside it are not visited.
    pub trap: bool,
    /// Remember who owned focus when the scope was pushed, and give it back on pop.
    pub restore: bool,
    /// Move focus to the first stop inside the scope when it is pushed and focus is elsewhere.
    pub autofocus: bool,
    /// The scope models an opaque overlay: pointer input behind it must not reach the page.
    ///
    /// The pointer half is the engine's (`HitTest::Opaque`); this flag is the client's record that
    /// the same fact applies to what the client itself does with a press — it is what a press
    /// outside a trapped scope is checked against.
    pub opaque: bool,
}

impl ScopePolicy {
    /// A modal dialog: traps Tab, restores on close, focuses itself, blocks the page behind.
    pub fn modal() -> Self {
        Self {
            trap: true,
            restore: true,
            autofocus: true,
            opaque: true,
        }
    }

    /// A non-modal popover: keeps focus where it is, but its own bindings still outrank the page.
    pub fn passive() -> Self {
        Self::default()
    }
}

/// One scope on the stack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopeEntry {
    pub id: ScopeId,
    pub policy: ScopePolicy,
    /// Who owned focus when the scope was pushed. Only meaningful with [`ScopePolicy::restore`].
    pub restore_to: Option<ControlKey>,
}

/// The scope stack, outermost first.
///
/// A vector, not a map: scopes are strictly nested (a dialog inside a dialog), and the order *is*
/// the modality order. Pushing the same id twice is a no-op, because a rebuilt component pushes on
/// every build and a double entry would double its rank.
#[derive(Default)]
pub struct ScopeStack {
    entries: Vec<ScopeEntry>,
}

impl ScopeStack {
    pub fn new() -> Self {
        Self::default()
    }

    /// Pushes `id` on top, remembering `focus` for a restoring scope.
    ///
    /// Returns whether the scope was actually pushed — a rebuild re-pushes, and the caller must not
    /// treat that as "autofocus again".
    pub fn push(&mut self, id: ScopeId, policy: ScopePolicy, focus: Option<ControlKey>) -> bool {
        if self.entries.iter().any(|entry| entry.id == id) {
            return false;
        }
        self.entries.push(ScopeEntry {
            id,
            policy,
            restore_to: policy.restore.then_some(focus).flatten(),
        });
        true
    }

    /// Pops `id`, returning its entry so the caller can restore focus.
    pub fn pop(&mut self, id: ScopeId) -> Option<ScopeEntry> {
        let index = self.entries.iter().position(|entry| entry.id == id)?;
        Some(self.entries.remove(index))
    }

    pub fn contains(&self, id: ScopeId) -> bool {
        self.entries.iter().any(|entry| entry.id == id)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The innermost scope that traps, which is the one Tab is confined to.
    ///
    /// Innermost, not outermost: a dialog opened over a dialog owns Tab, and the page under both
    /// never sees it.
    pub fn trap_scope(&self) -> Option<ScopeId> {
        self.entries
            .iter()
            .rev()
            .find(|entry| entry.policy.trap)
            .map(|entry| entry.id)
    }

    /// Whether a press outside `scope` must be ignored.
    ///
    /// Any *opaque* scope above `scope` claims the press: that is what an overlay means. The check
    /// walks from the top down, so the innermost opaque scope answers first.
    pub fn blocks_press_from(&self, scope: Option<ScopeId>) -> bool {
        let depth = match scope {
            None => 0,
            Some(id) => self
                .entries
                .iter()
                .position(|entry| entry.id == id)
                .map(|index| index + 1)
                .unwrap_or(0),
        };
        self.entries[depth.min(self.entries.len())..]
            .iter()
            .any(|entry| entry.policy.opaque)
    }

    /// The ids, outermost first — the order [`super::Keymap::candidates`] ranks against.
    pub fn ids(&self) -> Vec<ScopeId> {
        self.entries.iter().map(|entry| entry.id).collect()
    }

    /// Every entry, outermost first.
    pub fn entries(&self) -> &[ScopeEntry] {
        &self.entries
    }
}

impl InputController {
    /// Pushes a scope, with its modality policy. Bindings in `scope` outrank everything below it.
    ///
    /// A second push of the same id is a no-op — a rebuilt component pushes on every build, and a
    /// doubled entry would double its rank and re-run autofocus. Returns whether it was pushed.
    pub fn push_scope(&self, scope: ScopeId, policy: ScopePolicy) -> bool {
        let pushed = self
            .scopes
            .borrow_mut()
            .push(scope, policy, self.focused.get());
        if pushed && policy.autofocus {
            // Deferred: the scope's children register while the tree builds, which is after this
            // call and before the next post-layout pass.
            self.pending_autofocus.set(Some((scope, AUTOFOCUS_FRAMES)));
        }
        pushed
    }

    /// Pops a scope, restoring focus if the scope asked to and still owns it.
    ///
    /// "Still owns it" is the rule that stops a pop from stealing focus back from somewhere the
    /// user has since clicked: a dialog that closed itself while the user was already typing in the
    /// page behind must not yank focus out of it.
    pub fn pop_scope(&self, scope: ScopeId) {
        let Some(entry) = self.scopes.borrow_mut().pop(scope) else {
            return;
        };
        if !entry.policy.restore {
            return;
        }
        let Some(restore_to) = entry.restore_to else {
            return;
        };
        let focus_still_inside = match self.focused.get() {
            Some(key) => self
                .order
                .entry(key)
                .is_some_and(|focused| focused.scope == Some(scope)),
            None => true,
        };
        if focus_still_inside {
            self.focus(restore_to);
        }
    }

    /// The active scope stack, outermost first.
    pub fn scopes(&self) -> Vec<ScopeId> {
        self.scopes.borrow().ids()
    }

    /// Whether focus is inside `scope` — the query a dialog asks before handling its own Escape.
    pub fn focus_within(&self, scope: ScopeId) -> bool {
        match self.focused_entry() {
            Some(entry) => entry.scope == Some(scope),
            None => false,
        }
    }

    /// Whether a press outside `scope` must be ignored, because an opaque scope above it claims it.
    pub fn press_blocked_from(&self, scope: Option<ScopeId>) -> bool {
        self.scopes.borrow().blocks_press_from(scope)
    }

    /// The live entry that owns focus, if any.
    fn focused_entry(&self) -> Option<Entry> {
        self.order.entry(self.focused.get()?)
    }

    /// Lands a scope's autofocus once its children have registered.
    ///
    /// Bounded by a frame budget rather than retried forever: a scope that has no stops at all must
    /// not keep a request alive that would fire later, after the user has moved somewhere else.
    pub(crate) fn resolve_autofocus(&self) {
        let Some((scope, budget)) = self.pending_autofocus.get() else {
            return;
        };
        if self.scopes.borrow().contains(scope) && !self.focus_within(scope) {
            if let Some(first) = self.order.first_in(scope) {
                self.focus(first.key);
                self.pending_autofocus.set(None);
                return;
            }
        } else {
            self.pending_autofocus.set(None);
            return;
        }
        if budget > 1 {
            self.pending_autofocus.set(Some((scope, budget - 1)));
        } else {
            self.pending_autofocus.set(None);
        }
    }
}

#[cfg(test)]
mod tests;
