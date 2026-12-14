// Responsibility: `use_callback` — one lifecycle-owned closure a component shares with its children.
//
// The shape an application wants is "this operation, handed to three children, still meaning this
// build's capture". A plain closure cannot be shared without cloning it by hand (`Rc` at every
// call site), a fresh `Handler` per rebuild silently gives each child an obsolete capture, and a
// stored `Handler` in a signal needs `mut` on the binding to replace.
//
// So the callback is split in two: a *cell* the instance owns, whose body is replaced on every
// rebuild, and a *handle* (`Handler<T>`, the type every `on:` slot and every namespace record
// already takes) that reads whatever the cell holds at the moment it is called. A child that
// captured a handle from an earlier build therefore invokes the current closure — no re-mount, no
// re-generation — and a call already in flight keeps the closure it started with, because the body
// is cloned out of the cell before it runs.

use std::cell::RefCell;
use std::rc::Rc;

use super::hooks::{current_scope, next_slot, no_scope, recall_value, remember_value};
use super::imports::{Handler, Propagation};

/// The closure shape, named once: the cell stores one and the handle reads one.
type Body<T> = Rc<dyn Fn(&T) -> Propagation>;

/// The instance-owned half: the body this build installed.
struct CallbackCell<T: 'static> {
    body: RefCell<Body<T>>,
}

/// Builds one callback per component instance and hands it back as a [`Handler`], re-armed with
/// this build's closure.
///
/// ```ignore
/// let reset = use_callback(move |_: &ClickInfo| count.set(0));
/// view! {
///     <g on:click={reset}>"Reset"</g>
///     <g on:click={reset}>"And again"</g>
/// }
/// ```
///
/// One call, one handle, any number of children: `Handler<T>` is `Clone` for the price of an `Rc`,
/// so no `mut` binding and no hand-written clone sit between the declaration and the second use.
///
/// *Replacement* is the point of the cell. A retained child that keeps a handle from an earlier
/// build calls the closure this build supplied, because the handle reads the cell rather than
/// capturing the body. A call already running finishes with the body it started with — the body is
/// cloned out of the cell before it runs, so a rebuild triggered from inside a handler cannot
/// change the handler that is running.
///
/// What this is *not*: a way to change event semantics. The returned value is an ordinary
/// [`Handler`], so returning [`Propagation::Stop`] stops the walk, an empty slot still bubbles, and
/// `on:` forwarding (`on:click={on.close}`) keeps working exactly as before.
#[track_caller]
pub fn use_callback<T: 'static, R: Into<Propagation> + 'static>(
    f: impl Fn(&T) -> R + 'static,
) -> Handler<T> {
    let Some(scope) = current_scope() else {
        no_scope()
    };
    let slot = next_slot(&scope);
    let body: Body<T> = Rc::new(move |event| f(event).into());

    // The slot holds the `Rc`, not the cell: recalling shares the one cell, which is the whole
    // mechanism — a handle a child kept from an earlier build has to read *this* build's body.
    if scope.is_stable() {
        if let Some(cell) = recall_value::<Rc<CallbackCell<T>>>(&scope, slot) {
            *cell.body.borrow_mut() = body;
            return handle_for(cell);
        }
    }

    let cell = Rc::new(CallbackCell {
        body: RefCell::new(body),
    });
    let handle = handle_for(Rc::clone(&cell));
    if scope.is_stable() {
        remember_value(&scope, slot, &cell);
    }
    handle
}

/// The handle over a cell: clone the body out, then call it.
///
/// The clone is what keeps a running call safe from a replacement, and it is one refcount in the
/// common case — a handler that does not rebuild itself pays nothing for the guarantee.
fn handle_for<T: 'static>(cell: Rc<CallbackCell<T>>) -> Handler<T> {
    Handler::from_shared(Rc::new(move |event: &T| {
        let body = Rc::clone(&cell.body.borrow());
        body(event)
    }))
}
