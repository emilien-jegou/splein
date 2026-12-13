// Responsibility: The windows on screen, keyed by declaration and by the surface each one routes by — and the popups they own.

use super::imports::SurfaceId;
use super::slot::WindowSlot;
use crate::app::window::WindowId;

/// The windows on screen, and the surface handle each one routes by.
///
/// Two maps, not one: a host event names the *surface* ([`SurfaceId`]), a view names the
/// *declaration* ([`WindowId`]), and the only place that knows both is the loop.
///
/// Popups live here too, in a list of their own. They are surfaces the loop draws, routes input to and
/// tears down, which is the whole of what this table is; what they are not is windows: they have no
/// declaration, they are not published in the open set, and the last one to close cannot end the app.
pub(crate) struct Slots {
    by_decl: rustc_hash::FxHashMap<WindowId, WindowSlot>,
    by_route: rustc_hash::FxHashMap<SurfaceId, WindowId>,
    /// The popups on screen, oldest first — a menu opened from a menu paints over its opener.
    ///
    /// A list rather than a map by surface, because there are a handful at most and every dismissal
    /// would renumber a map's indices: a scan of three entries is cheaper than the bookkeeping that
    /// keeps three indices true.
    popups: Vec<WindowSlot>,
}

impl Slots {
    pub(crate) fn new() -> Self {
        Self {
            by_decl: rustc_hash::FxHashMap::default(),
            by_route: rustc_hash::FxHashMap::default(),
            popups: Vec::new(),
        }
    }

    /// Inserts a freshly opened window.
    pub(crate) fn insert(&mut self, slot: WindowSlot) {
        self.by_route.insert(slot.surface.id(), slot.window());
        self.by_decl.insert(slot.window(), slot);
    }

    /// Inserts a freshly opened popup, over the window it belongs to.
    ///
    /// A marker is asked for once: if the node that declared this popup already has a surface, the
    /// second ask is dropped rather than stacking a twin. An imperative ask (`marker == 0`) has
    /// nothing to compare and is always admitted.
    pub(crate) fn insert_popup(&mut self, slot: WindowSlot) {
        if let Some(marker) = slot.marker() {
            let twin = self
                .popups
                .iter()
                .any(|popup| popup.marker() == Some(marker) && popup.window() == slot.window());
            if twin {
                return;
            }
        }
        self.popups.push(slot);
    }

    /// The window a host event names, or the popup it names.
    ///
    /// One lookup for both, because a host event does not say which kind of surface it is about: it
    /// names a surface, and the loop is the only thing that knows what it made.
    pub(crate) fn route(&self, surface: SurfaceId) -> Option<Route> {
        if let Some(parent) = self.by_route.get(&surface).copied() {
            return Some(Route::Window(parent));
        }
        self.popups
            .iter()
            .position(|slot| slot.surface.id() == surface)
            .map(Route::Popup)
    }

    /// The slot a route names.
    pub(crate) fn slot_mut(&mut self, route: Route) -> Option<&mut WindowSlot> {
        match route {
            Route::Window(id) => self.by_decl.get_mut(&id),
            Route::Popup(index) => self.popups.get_mut(index),
        }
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
    /// its runtime, so the hook state, the tickers and the signals go with it. Its popups go first:
    /// they share that runtime, and a menu left over a closed window would be a surface drawing from
    /// a tree nobody can reach.
    pub(crate) fn close(&mut self, id: WindowId) -> bool {
        let Some(slot) = self.by_decl.remove(&id) else {
            return false;
        };
        self.by_route.remove(&slot.surface.id());
        self.popups.retain(|popup| popup.window() != id);
        true
    }

    /// Closes one popup, answering whether there was one to close.
    pub(crate) fn close_popup(&mut self, index: usize) -> bool {
        if index >= self.popups.len() {
            return false;
        }
        self.popups.remove(index);
        true
    }

    /// Whether every popup is closed and no window is open, which ends the loop.
    ///
    /// Popups are not counted: a popup outlives nothing, so an app whose last window closed has ended
    /// even while a tooltip is still fading.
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

    /// Every popup that is tied to a node: its position, its window, and the marker to ask about.
    pub(crate) fn tied_popups(&self) -> Vec<(usize, WindowId, u64)> {
        self.popups
            .iter()
            .enumerate()
            .filter_map(|(index, popup)| {
                popup.marker().map(|marker| (index, popup.window(), marker))
            })
            .collect()
    }

    /// Every surface the loop is drawing: every window in declaration order, then every popup.
    pub(crate) fn all_routes(&self) -> Vec<Route> {
        let mut routes: Vec<Route> = self.ordered().into_iter().map(Route::Window).collect();
        routes.extend(self.popup_routes());
        routes
    }

    /// Every popup, oldest first, as the route that names it.
    pub(crate) fn popup_routes(&self) -> Vec<Route> {
        (0..self.popups.len()).map(Route::Popup).collect()
    }
}

/// Which surface a host event is about, as the loop sees it.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) enum Route {
    /// A declared window.
    Window(WindowId),
    /// The popup at this position in the popup list.
    Popup(usize),
}
