// Responsibility: Navigation guards — allow, deny, confirm, redirect — decided before history moves.

// A guard implemented *inside* the destination view is the failure mode this
// file exists to avoid: by then the history entry exists, so a "cancelled"
// navigation has already displaced the one the user was on. Here the decision is
// made before anything is written, so a denial leaves the stack untouched.

use std::fmt::{self, Display};
use std::rc::Rc;

use crate::route::Route;

/// A registered guard: from, to, and what to do about it.
///
/// `Rc`, not `Box`: the router snapshots the guard list before running user
/// code (see `Router::navigate`), so the list must be cheaply cloneable.
pub type GuardFn<R> = Rc<dyn Fn(&R, &R) -> Guard<R>>;

/// What a guard decides about a navigation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Guard<R> {
    /// Go ahead.
    Allow,
    /// Stay where you are.
    Deny,
    /// Ask the user first; the navigation happens only if they agree.
    Confirm(Confirm),
    /// Go elsewhere instead.
    Redirect(R),
}

impl<R> Guard<R> {
    /// Whether the navigation proceeds as requested.
    pub fn is_allow(&self) -> bool {
        matches!(self, Self::Allow)
    }
}

/// The question a `Confirm` asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirm {
    /// The prompt, already a localized string (`riode-toolkit-intl`'s job at the
    /// call site, not this crate's).
    pub prompt: String,
    /// The label for the agreeing button. Empty means the host's default.
    pub accept: String,
    /// The label for the refusing button. Empty means the host's default.
    pub refuse: String,
}

impl Confirm {
    /// A prompt with default buttons.
    pub fn new(prompt: impl Into<String>) -> Self {
        Self {
            prompt: prompt.into(),
            accept: String::new(),
            refuse: String::new(),
        }
    }

    /// Sets the button labels.
    pub fn buttons(mut self, accept: impl Into<String>, refuse: impl Into<String>) -> Self {
        self.accept = accept.into();
        self.refuse = refuse.into();
        self
    }
}

impl Display for Confirm {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.prompt)
    }
}

/// The outcome of running every guard: what to do, and the prompt when the answer
/// is not yet known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision<R> {
    /// Navigate to this route (the requested one, or a redirect's target).
    Proceed(R),
    /// Do not navigate.
    Deny,
    /// Ask, and navigate to the target only on agreement.
    Ask {
        /// The route to go to on agreement.
        target: R,
        /// The question.
        confirm: Confirm,
    },
}

/// Runs guards in registration order; the last non-`Allow` wins.
///
/// Last-wins rather than first-wins because guards are registered by different
/// owners (the shell, then a view), and the more specific one registers later.
pub fn decide<R: Route>(guards: &[GuardFn<R>], from: &R, to: &R) -> Decision<R> {
    let mut decision = Decision::Proceed(to.clone());
    for guard in guards {
        match guard(from, to) {
            Guard::Allow => {}
            Guard::Deny => decision = Decision::Deny,
            Guard::Confirm(confirm) => {
                decision = Decision::Ask {
                    target: to.clone(),
                    confirm,
                }
            }
            Guard::Redirect(other) => decision = Decision::Proceed(other),
        }
    }
    decision
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::route::LinkError;

    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Test {
        A,
        B,
    }

    impl Route for Test {
        fn to_uri(&self) -> String {
            "riode://a".into()
        }

        fn from_uri(_uri: &str) -> Result<Self, LinkError> {
            Ok(Self::A)
        }
    }

    fn deny() -> GuardFn<Test> {
        Rc::new(|_, _| Guard::Deny)
    }

    fn redirect() -> GuardFn<Test> {
        Rc::new(|_, _| Guard::Redirect(Test::A))
    }

    #[test]
    fn the_last_non_allow_wins() {
        let guards = vec![deny(), redirect()];
        assert_eq!(
            decide(&guards, &Test::A, &Test::B),
            Decision::Proceed(Test::A)
        );
        assert_eq!(decide(&guards[..1], &Test::A, &Test::B), Decision::Deny);
    }

    #[test]
    fn no_guards_allows() {
        assert_eq!(
            decide(&[], &Test::A, &Test::B),
            Decision::Proceed(Test::B)
        );
    }
}
