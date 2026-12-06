// Responsibility: A stored event handler — the closure a view declared, and what it answered when it
// ran.

use std::rc::Rc;

use super::handlers::Propagation;

/// One event handler, or the absence of one.
///
/// This is the type a namespace record names its members with
/// (`#[props(default_namespace = "on")] struct Listener { click: Option<Handler<ClickInfo>> }`) and
/// the type a node stores them in, deliberately: a record that a component takes whole is the same
/// shape as the set the router fires, so there is no translation between "what the view declared" and
/// "what the node holds".
///
/// A closure becomes a `Handler` through [`new`](Self::new), and its **return type** decides whether
/// the event continues: nothing bubbles (every ordinary handler), [`Propagation::Stop`] stops the
/// walk. That is the whole reason an event is one member and not two — there is no
/// `pointer_down_handled` twin when the closure can say it.
/// The one closure shape a stored handler has: the event it reads, and whether it stops the walk.
type Slot<T> = Option<Rc<dyn Fn(&T) -> Propagation>>;

#[derive(Clone)]
pub struct Handler<T>(Slot<T>);

/// No handler at all, and no bound on `T`: a slot is empty whether or not its event can be
/// constructed, which is what lets the set derive its own default.
impl<T> Default for Handler<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T> Handler<T> {
    /// Stores a closure; what it returns decides whether the event continues.
    pub fn new<R: Into<Propagation> + 'static>(f: impl Fn(&T) -> R + 'static) -> Self {
        Self(Some(Rc::new(move |event| f(event).into())))
    }

    /// Runs the handler, or bubbles when this node declared none.
    ///
    /// "No handler" is [`Propagation::Bubble`] rather than an `Option` at every call site because
    /// the router's walk reads the same either way: a slot nobody filled is a slot that lets the
    /// event through.
    #[inline]
    pub fn invoke(&self, event: &T) -> Propagation {
        match &self.0 {
            Some(f) => f(event),
            None => Propagation::Bubble,
        }
    }

    /// Whether this node declared one at all — what hit testing and dispatch ask before walking.
    #[inline]
    #[must_use]
    pub fn is_some(&self) -> bool {
        self.0.is_some()
    }
}
