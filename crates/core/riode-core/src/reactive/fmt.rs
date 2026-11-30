// Responsibility: Tracked display reads (`FmtRead`) and the computed template behind `use_format!`.

use crate::reactive::computed::Computed;
use crate::reactive::hooks::current_scope;
use crate::reactive::Signal;
use std::fmt::Display;
use std::rc::Rc;

/// Reads a value for formatting, tracking reactive sources.
///
/// This is the piece `use_format!` lowers its holes to. The autoref
/// specialization is the point: a hole may be a [`Signal`], a [`Computed`],
/// or a plain value, and one spelling — `(&hole).fmt_read()` — covers all
/// three. Method resolution picks the specific impl for the reactive types
/// (whose `.get()` registers the read under the ambient observer, so the
/// template recomputes when the source changes) and falls back to the
/// blanket reference impl for everything `Display`.
pub trait FmtRead {
    /// The displayable value this source yields per read.
    type Out<'a>: Display
    where
        Self: 'a;
    /// Reads the current value; reactive sources track the read.
    fn fmt_read(&self) -> Self::Out<'_>;
}

impl<T: Display + Clone + 'static> FmtRead for Signal<T> {
    type Out<'a> = T where Self: 'a;

    fn fmt_read(&self) -> T {
        self.get()
    }
}

impl<T: Display + Clone + 'static> FmtRead for Computed<T> {
    type Out<'a> = T where Self: 'a;

    fn fmt_read(&self) -> T {
        self.get()
    }
}

/// The fallback: every plain `Display` value, reached through a reference.
///
/// Call sites pass `(&hole)`, so a literal, a local, or an expression lands
/// here without ceremony. The blanket impl is safe next to the specific ones
/// because neither `Signal` nor `Computed` implements `Display`.
impl<T: Display + ?Sized> FmtRead for &T {
    type Out<'a> = &'a T where Self: 'a;

    fn fmt_read(&self) -> &T {
        *self
    }
}

/// Allocates the computed string a `use_format!` invocation evaluates.
///
/// A hook-shaped free function rather than a hook: the template owns no
/// state worth recalling across rebuilds, so it claims no slot. Each build
/// that evaluates the interpolation allocates a fresh [`Computed`], which
/// drops with the props that held it — the same lifecycle `signal.map(…)`
/// already has.
pub fn use_format_computed(template: impl Fn() -> String + 'static) -> Computed<String> {
    let Some(scope) = current_scope() else {
        crate::reactive::hooks::no_scope()
    };
    let runtime = Rc::clone(&scope.inner.borrow().runtime);
    Computed::new(runtime, template)
}
