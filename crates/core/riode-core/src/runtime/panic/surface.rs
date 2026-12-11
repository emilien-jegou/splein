// Responsibility: The panic surface seam — what a failed slot mounts instead of nothing, and the
// one indirection that keeps the framework from choosing its own visual language.

use super::super::incident::Incident;
use super::super::super::dsl::Element;
use parking_lot::RwLock;
use std::sync::{Arc, OnceLock};

/// What to mount in place of an element whose body panicked.
///
/// A boundary that catches keeps the app alive and files the incident, and then it
/// has a hole where the failed element was. Filling that hole is a *visual*
/// decision — a red box, a component name, a collapsed row — and this crate has no
/// vocabulary for it: `riode-core` owns the tree, not the paint, and cannot shape
/// the text that names the bug. So the decision is a seam, exactly like the
/// incident [`Sink`](super::super::incident::Sink): core asks, something that can
/// draw answers.
///
/// `riode-primitives` (or an application) installs the implementation; a debug build
/// installs a visible one and a release build installs none. Returning `None` — the
/// default — mounts the empty element these sites used before, so nothing changes
/// until something is installed.
///
/// **`render` must not panic.** It runs while the boundary is unwinding a failed
/// component, so a panic here costs the *parent* as well. It also runs outside the
/// component's `Cx` scope: an implementation that needs a reactive scope must enter
/// one itself, and must not assume hooks are available.
pub trait PanicSurface: Send + Sync {
    /// The element to mount in the failed slot, or `None` for nothing.
    fn render(&self, incident: &Incident) -> Option<Element>;
}

/// The surface in force when nothing is installed: mount nothing.
struct Blank;

impl PanicSurface for Blank {
    fn render(&self, _incident: &Incident) -> Option<Element> {
        None
    }
}

static INSTALLED: OnceLock<RwLock<Arc<dyn PanicSurface>>> = OnceLock::new();

fn slot() -> &'static RwLock<Arc<dyn PanicSurface>> {
    INSTALLED.get_or_init(|| RwLock::new(Arc::new(Blank)))
}

/// Installs the surface a failed slot mounts, returning the one it replaced.
///
/// Meant to be called once, at startup, by whatever layer can draw — the facade
/// installs a debug-mode box, an application may install its own. Nothing else
/// needs to know it exists.
pub fn install_surface(surface: Arc<dyn PanicSurface>) -> Arc<dyn PanicSurface> {
    std::mem::replace(&mut *slot().write(), surface)
}

/// The element to mount for `incident`: the installed surface's, or empty.
///
/// Used by every boundary that replaces a failed element — a component body, a
/// named component, a per-child reconcile. The empty element stays the default
/// because mounting *something* is a choice with a visual contract, and core is not
/// the crate that owns those.
pub fn placeholder(incident: &Incident) -> Element {
    let surface = slot().read().clone();
    // The lock is released before the surface runs: a `render` that blocks or
    // panics must not hold the seam hostage for the next failure.
    surface.render(incident).unwrap_or_else(Element::empty)
}
