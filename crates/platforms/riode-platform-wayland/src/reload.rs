// Responsibility: The hot-reload image as an engine root — the placeholder, the factory, and adoption.
//
// Hot reload and the host are two subjects that meet in one place: a dylib swap has to reach *every*
// surface's engine, and a surface opened after a swap has to be told what it missed. That is all this
// file is — a placeholder before the first image, a factory that re-runs whichever image the
// supervisor last adopted, and the one line that points an engine at it.
//
// The image lives in a `Cell` outside any engine because it is the one thing the surfaces share: the
// contract resolves to a `ComponentRootFn` — a plain function pointer into the loaded library — and
// every engine calls the same one. Hook state still survives a swap, because a factory that is
// installed once re-runs the *current* image on each rebuild.

use std::cell::Cell;
use std::rc::Rc;

use riode_shared::hot_reload::{ComponentRootFn, SharedFactory};
use riode_shared::prelude::*;

use crate::session::SurfaceSession;

/// The shape of the shared cell, named so the two functions below cannot disagree about it.
pub(crate) type RootCell = Rc<Cell<Option<ComponentRootFn>>>;

/// The placeholder a surface shows until the first hot image is adopted.
fn placeholder() -> impl IntoElement {
    group()
        .w(400.0)
        .h(100.0)
        .child([text("building hot-ui…").into_element()])
        .into_element()
}

/// A factory that always answers the placeholder: what a fresh engine starts on.
pub(crate) fn placeholder_factory() -> SharedFactory {
    Rc::new(|| placeholder().into_element())
}

/// A factory that re-runs whichever image the supervisor last adopted, on every rebuild.
pub(crate) fn root_factory(shared: &RootCell) -> SharedFactory {
    let shared = Rc::clone(shared);
    Rc::new(move || match shared.get() {
        Some(root) => root(),
        None => placeholder().into_element(),
    })
}

/// Points one session's engine at the adopted image, if it is not already pointed there.
///
/// Idempotent on purpose: adoption runs for every reload and for every new surface, and an engine
/// that already has the factory must not be handed a second one — the installed factory reads the
/// cell, so a later image reaches it without any further call.
pub(crate) fn install(session: &mut SurfaceSession, shared: &RootCell) {
    if session.root_installed {
        return;
    }
    session.root_installed = true;
    session.engine.set_root_factory(root_factory(shared));
}
