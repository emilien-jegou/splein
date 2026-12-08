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
///
/// A handler is a value, not an attribute value: an `on:` slot takes a closure, so a stored handler
/// is forwarded as the call [`Callback::callback`] spells — `on:click={on.click.callback()}` — and
/// read as [`invoke`](Self::invoke) where the caller wants to add its own work around it.
/// The one closure shape a stored handler has: the event it reads, and whether it stops the walk.
type Slot<T> = Option<Rc<dyn Fn(&T) -> Propagation>>;

pub struct Handler<T>(Slot<T>);

/// Two handlers are the same handler — a clone shares the one closure, like the `Rc` it is.
///
/// Written out rather than derived: a derive would demand `T: Clone`, which is a property of the
/// *event* and has nothing to do with copying a pointer to a closure.
impl<T> Clone for Handler<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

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

/// The bridge from a stored handler to the closure an `on:` slot takes.
///
/// An `on:` slot takes **a closure** — `|event| …` — and nothing else. That is the whole rule, and it
/// is the same rule at every door: an element's `on:click`, a component's `on_click` argument, a
/// text run's `on_input`. What the closure *returns* decides whether the event continues
/// ([`Propagation`]), which is why an event is one member and not two.
///
/// A [`Handler`] is not a closure — it stores one — so forwarding one is a call, and this trait is
/// that call spelled once: `on:click={state.on_close.callback()}` reads as "the callback this handler
/// is". It covers an `Option<Handler>` too, where absent means a closure that lets the event through
/// — which is exactly what an unfilled slot does, so a component that may or may not have been
/// handed a handler forwards it unconditionally:
///
/// ```ignore
/// #[component]
/// fn Chip(#[set] on_click: Option<Handler<ClickInfo>>, label: String) -> impl IntoElement {
///     view! { <g on:click={on_click.callback()}>{label}</g> }
/// }
/// ```
///
/// The closure this returns is `'static` (it holds a clone) and keeps the stored handler's own
/// answer, so a `Propagation::Stop` inside it still stops the walk.
pub trait Callback<E> {
    /// This handler as the closure an `on:` slot takes.
    fn callback(&self) -> impl Fn(&E) -> Propagation + 'static;
}

impl<E: 'static> Callback<E> for Handler<E> {
    fn callback(&self) -> impl Fn(&E) -> Propagation + 'static {
        let handler = Handler::clone(self);
        move |event| handler.invoke(event)
    }
}

impl<E: 'static> Callback<E> for Option<Handler<E>> {
    fn callback(&self) -> impl Fn(&E) -> Propagation + 'static {
        let handler = Option::clone(self).unwrap_or_default();
        move |event| handler.invoke(event)
    }
}
