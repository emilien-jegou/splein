// Responsibility: What revalidates a cached read besides a mount — focus, an interval, or a trigger of
// the caller's own.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use riode_core::reactive::hooks::{use_effect, use_window_focused, Teardown};
use riode_toolkit_common::use_interval_once;

/// When a read that nobody asked for revalidates.
///
/// A mount always fetches (that is `stale_after`'s job). This is the other half of a live app: the value
/// is already on screen and the world may have moved — the window came back, the connection came back, a
/// poll interval passed.
///
/// The three are one mechanism with three spellings, because each is an edge or a period over a signal
/// the caller does not own. None of them *cancels* anything: a policy that fires while a fetch is in
/// flight joins the entry's single flight rather than starting a second request.
#[derive(Clone)]
pub enum Refetch {
    /// Revalidate when the window regains focus.
    ///
    /// The canonical "it is stale because I was away" trigger. It fires on the *edge* — the signal
    /// turning true — so a window that is already focused when the component mounts does not fetch
    /// twice on its first frame.
    OnFocus,
    /// Revalidate every `window`, while the component is mounted.
    ///
    /// A clock the reader's own scope owns, so it stops with the component. Prefer `stale_after` for a
    /// value that changes slowly: a poll is a request per tick whether or not anything happened.
    Every(Duration),
    /// Revalidate when `trigger` turns true after being false.
    ///
    /// The general door, for a fact this crate has no business knowing: connectivity is
    /// `riode-toolkit-net`'s `use_online()`, and a theme or a config flag is the app's own signal.
    ///
    /// ```rust,no_run
    /// # use riode_toolkit_query::use_query;
    /// # fn panel(online: impl Fn() -> bool + 'static) {
    /// use_query("mail.unread")
    ///     .fetch(|_key, _cancel| Ok::<u32, riode_toolkit_common::HookError>(3))
    ///     .refetch_when(move || online())
    ///     .call();
    /// # }
    /// ```
    When(Rc<dyn Fn() -> bool>),
}

impl std::fmt::Debug for Refetch {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::OnFocus => formatter.write_str("Refetch::OnFocus"),
            Self::Every(window) => write!(formatter, "Refetch::Every({window:?})"),
            Self::When(_) => formatter.write_str("Refetch::When(..)"),
        }
    }
}

impl Refetch {
    /// Arms the policy, returning the effect's teardown so the caller's build stays one expression.
    ///
    /// The fire is deferred to the pump, exactly as the `when` gate's is: reading a signal *inside* the
    /// effect and firing from there would subscribe the effect to what the fetch writes, and a landed
    /// fetch would re-arm it.
    pub(crate) fn arm(&self, fire: Rc<dyn Fn()>) {
        match self {
            // Focus is an edge, so the effect holds the previous answer. Seeded with the current one:
            // mounting into a focused window is not a focus change.
            Self::OnFocus => {
                let focused = use_window_focused();
                let was = Rc::new(RefCell::new(focused.get()));
                use_effect(move || {
                    let now = focused.get();
                    let changed = now && !*was.borrow();
                    *was.borrow_mut() = now;
                    if changed {
                        defer(&fire);
                    }
                    Box::new(|| {}) as Teardown
                });
            }
            Self::Every(window) => {
                use_interval_once(window.as_secs_f32(), move || fire());
            }
            Self::When(trigger) => {
                let trigger = Rc::clone(trigger);
                let was = Rc::new(RefCell::new(trigger()));
                use_effect(move || {
                    let now = trigger();
                    let changed = now && !*was.borrow();
                    *was.borrow_mut() = now;
                    if changed {
                        defer(&fire);
                    }
                    Box::new(|| {}) as Teardown
                });
            }
        }
    }
}

/// Fires `fire` on the next pump.
///
/// A task rather than a direct call: the call site is an effect body, and a fetch started there would
/// write the very signals the effect just read.
pub(crate) fn defer(fire: &Rc<dyn Fn()>) {
    let fire = Rc::clone(fire);
    riode_core::reactive::spawn_task(
        || (),
        move |()| {
            (fire)();
        },
    );
}
