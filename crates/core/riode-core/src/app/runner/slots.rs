// Responsibility: The windows on screen, keyed by declaration and by the surface each one routes by.

use super::slot::WindowSlot;
use crate::app::window::WindowId;

/// The windows on screen, and the platform handle each one routes by.
///
/// Two maps, not one: a platform event names the *surface* (`winit::WindowId`), a view names the
/// *declaration* ([`WindowId`]), and the only place that knows both is the loop.
pub(crate) struct Slots {
    by_decl: rustc_hash::FxHashMap<WindowId, WindowSlot>,
    by_route: rustc_hash::FxHashMap<winit::window::WindowId, WindowId>,
}

impl Slots {
    pub(crate) fn new() -> Self {
        Self {
            by_decl: rustc_hash::FxHashMap::default(),
            by_route: rustc_hash::FxHashMap::default(),
        }
    }

    /// Inserts a freshly opened window.
    pub(crate) fn insert(&mut self, slot: WindowSlot) {
        self.by_route.insert(slot.window.id(), slot.id);
        self.by_decl.insert(slot.id, slot);
    }

    /// The declaration a platform event names.
    pub(crate) fn resolve(&self, route: winit::window::WindowId) -> Option<WindowId> {
        self.by_route.get(&route).copied()
    }

    /// The slot a declaration names.
    pub(crate) fn get_mut(&mut self, id: WindowId) -> Option<&mut WindowSlot> {
        self.by_decl.get_mut(&id)
    }

    /// Whether a declaration is currently on screen.
    pub(crate) fn contains(&self, id: WindowId) -> bool {
        self.by_decl.contains_key(&id)
    }

    /// Closes a window, answering whether there was one to close.
    ///
    /// The slot is dropped whole, which is what makes a reopened window start fresh: its engine owns
    /// its runtime, so the hook state, the tickers and the signals go with it.
    pub(crate) fn close(&mut self, id: WindowId) -> bool {
        let Some(slot) = self.by_decl.remove(&id) else {
            return false;
        };
        self.by_route.remove(&slot.window.id());
        true
    }

    /// Whether no window is open, which ends the loop.
    pub(crate) fn is_empty(&self) -> bool {
        self.by_decl.is_empty()
    }

    /// Every open window's handle, in declaration order.
    ///
    /// Sorted because an `FxHashMap` is not: pacing and the idle pull have to be reproducible, and a
    /// frame budget that changed hand every run would be a bug nobody could reproduce.
    pub(crate) fn ordered(&self) -> Vec<WindowId> {
        let mut ids: Vec<WindowId> = self.by_decl.keys().copied().collect();
        ids.sort_unstable();
        ids
    }
}
