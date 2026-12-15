// Responsibility: Tracked display reads (`FmtRead`) — the per-hole read a `use_format!` template
// lowers to, so a `Signal`, a `Computed` and a plain value spell one hole.

use super::Computed;
use super::Signal;
use std::fmt::Display;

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
    type Out<'a>
        = T
    where
        Self: 'a;

    fn fmt_read(&self) -> T {
        self()
    }
}

impl<T: Display + Clone + 'static> FmtRead for Computed<T> {
    type Out<'a>
        = T
    where
        Self: 'a;

    fn fmt_read(&self) -> T {
        self()
    }
}

/// The fallback: every plain `Display` value, reached through a reference.
///
/// Call sites pass `(&hole)`, so a literal, a local, or an expression lands
/// here without ceremony. The blanket impl is safe next to the specific ones
/// because neither `Signal` nor `Computed` implements `Display`.
impl<T: Display + ?Sized> FmtRead for &T {
    type Out<'a>
        = &'a T
    where
        Self: 'a;

    fn fmt_read(&self) -> &T {
        self
    }
}
