// Responsibility: One binding a controller just made, chainable in place — the replacement for a
// mutable borrow of the whole key table.

use std::cell::RefCell;

use super::keymap::{Binding, Keymap, ScopeId};

/// A binding the controller just made.
///
/// Each chain method takes the table's write lock for exactly one edit, then gives it back. That is
/// the difference from the retired `keymap_mut()` (`roadmap/audit.md` H5): a `RefMut<Keymap>` reaches
/// every binding in the table, can be held across a dispatch (which panics), and skips the
/// validation `bind` performs. Here the only thing an author can touch is the binding their own
/// `bind` call created, and only through verbs that name what they change.
pub struct BindingEdit<'a> {
    table: &'a RefCell<Keymap>,
    index: usize,
}

impl<'a> BindingEdit<'a> {
    /// The handle a controller hands back from `bind`.
    pub(crate) fn new(table: &'a RefCell<Keymap>, index: usize) -> Self {
        Self { table, index }
    }

    /// Restricts the binding to a condition; absent means always.
    pub fn when(self, condition: impl Fn() -> bool + 'static) -> Self {
        self.edit(|binding| {
            binding.when(condition);
        })
    }

    /// Whether an auto-repeat press fires this again. Off by default: the bindings that hurt when
    /// repeated are the ones that mutate or open something.
    pub fn allow_repeat(self, on: bool) -> Self {
        self.edit(|binding| {
            binding.allow_repeat(on);
        })
    }

    /// Resolves before the scopes, while the event is still on its way down — what a dialog uses to
    /// claim `Escape` regardless of who has focus.
    pub fn capture(self) -> Self {
        self.edit(|binding| {
            binding.capture();
        })
    }

    /// Restricts the binding to one scope.
    pub fn in_scope(self, scope: ScopeId) -> Self {
        self.edit(|binding| {
            binding.in_scope(scope);
        })
    }

    /// Restricts the binding to the root scope, undoing [`BindingEdit::in_scope`].
    pub fn at_root(self) -> Self {
        self.edit(|binding| {
            binding.at_root();
        })
    }

    fn edit(self, edit: impl FnOnce(&mut Binding)) -> Self {
        if let Some(binding) = self.table.borrow_mut().binding_mut(self.index) {
            edit(binding);
        }
        self
    }
}
