// Responsibility: A stored event handler — the closure a view declared, and what it answered when it
// ran.

use std::rc::Rc;

use super::handlers::Propagation;

/// One event handler, or the absence of one.
///
/// This is the type a namespace record names its members with when the caller must declare them
/// (`#[props(default_ns = "on")] struct Listener { click: Handler<ClickInfo> }`), and the type
/// a node stores them in, deliberately: a record that a component takes whole is the same shape as the
/// set the router fires, so there is no translation between "what the view declared" and "what the node
/// holds". A member the caller may leave out is [`Callback`] — the same handler with the absence
/// folded in.
///
/// A closure becomes a `Handler` through [`new`](Self::new), and its **return type** decides whether
/// the event continues: nothing bubbles (every ordinary handler), [`Propagation::Stop`] stops the
/// walk. That is the whole reason an event is one member and not two — there is no
/// `pointer_down_handled` twin when the closure can say it.
///
/// A handler is a value an `on:` slot takes: `Handler<T>` implements `Fn(&T) -> Propagation` (see the
/// impls at the foot of this module), so `on:click={state.on_close}` passes the stored closure itself
/// and its answer — stop or bubble — survives. [`invoke`](Self::invoke) stays for the caller who wants
/// to wrap the call in its own work, and [`Callback`] is the same type with "may be absent" folded in,
/// which is what a record member needs.
/// The one closure shape a stored handler has: the event it reads, and whether it stops the walk.
type Slot<T> = Option<Shared<T>>;

/// That same closure, unboxed from its slot — what a caller that already shares one holds.
pub(crate) type Shared<T> = Rc<dyn Fn(&T) -> Propagation>;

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

    /// Wraps a closure the caller already shares, without re-boxing it.
    ///
    /// The door `use_callback` takes: it hands out one `Handler<T>` per build over a cell it owns,
    /// so every child holds the same stored closure and replacement happens under it. Crate-visible
    /// because a second public door to the same slot would let an app build a `Handler` that no
    /// view declared — the surface an app writes stays [`Handler::new`].
    pub(crate) fn from_shared(f: Shared<T>) -> Self {
        Self(Some(f))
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

/// A stored handler that is **always there**: the shape a component forwards when the caller may
/// not have declared the event at all.
///
/// A [`Handler`] answers `Bubble` when empty, so a component could forward one unconditionally — but
/// a record has to say whether the caller *named* the member, and `Option<Handler<T>>` says that and
/// nothing else: an `Option` is not a closure, so `on:click={on.click}` could not be written. `Callback`
/// is the same absence, stored where a closure is wanted: default is empty, empty bubbles, and it
/// **is** a closure.
///
/// ```ignore
/// #[derive(Props)]
/// #[props(default_ns = "on")]
/// struct Listener { click: Callback<ClickInfo> }
///
/// #[component]
/// fn Chip(#[prop(expand)] on: Listener, label: &'static str) -> impl IntoElement {
///     view! { <g on:click={on.click}>{label}</g> }
/// }
///
/// <Chip on:click={move |_: &ClickInfo| saved.increment()} label="Save" />
/// <Chip label="Empty" />                     // forwards a closure that bubbles
/// ```
pub struct Callback<T>(Option<Handler<T>>);

impl<T> Default for Callback<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T> Clone for Callback<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> From<Handler<T>> for Callback<T> {
    fn from(handler: Handler<T>) -> Self {
        Self(Some(handler))
    }
}

impl<T> From<Option<Handler<T>>> for Callback<T> {
    fn from(handler: Option<Handler<T>>) -> Self {
        Self(handler)
    }
}

impl<T> Callback<T> {
    /// Stores a closure, exactly as an `on:` slot would take it.
    pub fn new<R: Into<Propagation> + 'static>(f: impl Fn(&T) -> R + 'static) -> Self {
        Self(Some(Handler::new(f)))
    }

    /// Reads the handler, empty or not — `Bubble` when the caller declared nothing.
    #[inline]
    pub fn invoke(&self, event: &T) -> Propagation {
        match &self.0 {
            Some(handler) => handler.invoke(event),
            None => Propagation::Bubble,
        }
    }

    /// Whether the caller declared this member at all.
    #[inline]
    #[must_use]
    pub fn is_some(&self) -> bool {
        self.0.as_ref().is_some_and(Handler::is_some)
    }
}

/// The property this module exists for: **a handler is the closure an `on:` slot takes.**
///
/// `Fn`, `FnMut` and `FnOnce` are one answer here — reading a handler does not change it, so a
/// `Handler` can be called from an `&self`, an `&mut self` or by value and the router's walk never
/// has to care which it holds. Implementing `Fn` is what makes `on:click={state.on_close}` a value
/// rather than a bridge call, and it is why the slot keeps the plain `impl Fn` bound: a closure stays
/// a closure, a handler becomes one, and no parameter type has to choose between them.
macro_rules! callable {
    ($t:ident) => {
        impl<T> FnOnce<(&T,)> for $t<T> {
            type Output = Propagation;

            extern "rust-call" fn call_once(self, (event,): (&T,)) -> Propagation {
                $t::invoke(&self, event)
            }
        }

        impl<T> FnMut<(&T,)> for $t<T> {
            extern "rust-call" fn call_mut(&mut self, (event,): (&T,)) -> Propagation {
                $t::invoke(self, event)
            }
        }

        impl<T> Fn<(&T,)> for $t<T> {
            extern "rust-call" fn call(&self, (event,): (&T,)) -> Propagation {
                $t::invoke(self, event)
            }
        }
    };
}

callable!(Handler);
callable!(Callback);

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    /// A slot: what the element setters and the prop dispatches all take.
    fn slot<R: Into<Propagation>>(f: impl Fn(&u32) -> R) -> Propagation {
        f(&7).into()
    }

    #[test]
    fn a_handler_is_the_closure_a_slot_takes() {
        let seen = Rc::new(Cell::new(0));
        let recorder = Rc::clone(&seen);
        let handler: Handler<u32> = Handler::new(move |n: &u32| recorder.set(*n));

        assert!(matches!(slot(handler), Propagation::Bubble));
        assert_eq!(seen.get(), 7, "the handler ran as the slot's closure");
    }

    #[test]
    fn a_callback_is_one_whether_or_not_it_was_declared() {
        let seen = Rc::new(Cell::new(0));
        let recorder = Rc::clone(&seen);
        let absent: Callback<u32> = Callback::default();
        assert!(!absent.is_some(), "the caller declared nothing");
        assert!(matches!(slot(absent), Propagation::Bubble), "absent still bubbles");

        let declared = Callback::new(move |n: &u32| recorder.set(*n));
        assert!(declared.is_some());
        assert!(matches!(slot(declared), Propagation::Bubble));
        assert_eq!(seen.get(), 7);
    }

    #[test]
    fn a_stored_answer_survives_the_call() {
        let stopper: Handler<u32> = Handler::new(|_: &u32| Propagation::Stop);

        assert!(matches!(slot(stopper), Propagation::Stop));
    }
}
